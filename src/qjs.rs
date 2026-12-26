//! Built-in QuickJS provider (`qjs` feature).
//!
//! This is the "wasm-only, no external JS host" path: `rquickjs` 0.14 builds
//! QuickJS for `wasm32-unknown-unknown` without an extra feature.  The same
//! provider runs natively.
//!
//! Every evaluation gets a fresh `Context` on a shared `Runtime`, so a script
//! that corrupts `Object.prototype` cannot influence the next field.  The
//! runtime enforces a memory cap, a stack cap and an evaluation deadline; the
//! context exposes no filesystem, network, DOM or loader.
//!
//! On `wasm32-unknown-unknown` the embedder must supply one import,
//! `env.__rquickjs_host_now_us` (see the rquickjs README).  wasm-bindgen
//! builds must patch module instantiation accordingly; this provider does not
//! add any other host requirement.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rquickjs::context::EvalOptions;
use rquickjs::{Context, Runtime, Value};

use crate::{ActionResult, JsError, JsProvider, JsRequest, JsValue};

/// Default QuickJS heap cap (bytes).
pub const DEFAULT_MEMORY_LIMIT: usize = 32 * 1024 * 1024;
/// Default call-stack cap (bytes).  rquickjs' wasm target needs this set
/// explicitly: the wasm shadow stack is 1 MiB and the default computation
/// wraps.
pub const DEFAULT_STACK_LIMIT: usize = 1024 * 1024;
/// Default wall-clock deadline for one field action.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug)]
pub struct QjsLimits {
    pub memory_bytes: usize,
    pub stack_bytes: usize,
    pub timeout: Duration,
}

impl Default for QjsLimits {
    fn default() -> Self {
        Self {
            memory_bytes: DEFAULT_MEMORY_LIMIT,
            stack_bytes: DEFAULT_STACK_LIMIT,
            timeout: DEFAULT_TIMEOUT,
        }
    }
}

pub struct QjsProvider {
    runtime: Runtime,
    limits: QjsLimits,
    /// Start of the current evaluation, read by the interrupt handler.
    started: Arc<Mutex<Instant>>,
}

impl QjsProvider {
    pub fn new() -> Result<Self, JsError> {
        Self::with_limits(QjsLimits::default())
    }

    pub fn with_limits(limits: QjsLimits) -> Result<Self, JsError> {
        let runtime = Runtime::new().map_err(|error| JsError::Runtime(error.to_string()))?;
        runtime.set_memory_limit(limits.memory_bytes);
        runtime.set_max_stack_size(limits.stack_bytes);

        let started = Arc::new(Mutex::new(Instant::now()));
        let deadline = started.clone();
        let timeout = limits.timeout;
        runtime.set_interrupt_handler(Some(Box::new(move || {
            // `Instant::now` is a monotonic clock; the handler is invoked
            // between bytecode instructions, so a tight loop is interrupted.
            deadline
                .lock()
                .map(|start| start.elapsed() >= timeout)
                .unwrap_or(true)
        })));

        Ok(Self {
            runtime,
            limits,
            started,
        })
    }

    pub fn limits(&self) -> QjsLimits {
        self.limits
    }

    fn evaluate(&self, code: &str) -> Result<JsValue, JsError> {
        if let Ok(mut started) = self.started.lock() {
            *started = Instant::now();
        }
        let context =
            Context::full(&self.runtime).map_err(|error| JsError::Runtime(error.to_string()))?;
        // Convert inside the context closure: `Value<'js>` borrows the
        // context and cannot escape it.
        let result: Result<JsValue, String> = context.with(|ctx| {
            // `global: true` selects sloppy global code.  The default is
            // module code, which is strict and would reject the implicit
            // globals Acrobat field scripts commonly create.
            let mut options = EvalOptions::default();
            options.global = true;
            // rquickjs defaults to strict; Acrobat runs field scripts sloppy.
            options.strict = false;
            match ctx.eval_with_options::<Value, _>(code, options) {
                Ok(value) => value_to_js(value).ok_or_else(|| "object".to_string()),
                Err(error) => {
                    // `Error::Exception` carries no text; the JavaScript
                    // exception is pending on the context.
                    if matches!(error, rquickjs::Error::Exception) {
                        let caught = ctx.catch();
                        let message = caught
                            .as_object()
                            .map(|object| {
                                let name = object
                                    .get::<_, Option<String>>("name")
                                    .ok()
                                    .flatten()
                                    .unwrap_or_default();
                                let message = object
                                    .get::<_, Option<String>>("message")
                                    .ok()
                                    .flatten()
                                    .unwrap_or_default();
                                if name.is_empty() {
                                    message
                                } else {
                                    format!("{name}: {message}")
                                }
                            })
                            .filter(|message| !message.is_empty())
                            .unwrap_or_else(|| error.to_string());
                        Err(message)
                    } else if matches!(error, rquickjs::Error::Allocation) {
                        Err("out of memory".to_string())
                    } else {
                        Err(error.to_string())
                    }
                }
            }
        });
        let timed_out = self
            .started
            .lock()
            .map(|start| start.elapsed() >= self.limits.timeout)
            .unwrap_or(false);
        match result {
            Ok(value) => Ok(value),
            Err(message) if message == "object" => Err(JsError::UnsupportedValue("object")),
            Err(message) => Err(classify(message, timed_out)),
        }
    }
}

impl JsProvider for QjsProvider {
    fn eval(&mut self, request: &JsRequest<'_>) -> Result<JsValue, JsError> {
        if request.code.len() > crate::MAX_SCRIPT_BYTES + (64 * 1024) {
            return Err(JsError::ScriptTooLarge {
                size: request.code.len(),
                limit: crate::MAX_SCRIPT_BYTES + (64 * 1024),
            });
        }
        self.evaluate(request.code)
    }
}

fn value_to_js(value: Value<'_>) -> Option<JsValue> {
    if value.is_undefined() {
        Some(JsValue::Undefined)
    } else if value.is_null() {
        Some(JsValue::Null)
    } else if let Some(value) = value.as_bool() {
        Some(JsValue::Bool(value))
    } else if let Some(value) = value.as_int() {
        Some(JsValue::Number(f64::from(value)))
    } else if let Some(value) = value.as_float() {
        Some(JsValue::Number(value))
    } else if let Some(value) = value.as_string() {
        value.to_string().ok().map(JsValue::String)
    } else {
        None
    }
}

fn classify(message: String, timed_out: bool) -> JsError {
    if timed_out || message.to_ascii_lowercase().contains("interrupted") {
        return JsError::Timeout;
    }
    let lower = message.to_ascii_lowercase();
    if lower.contains("out of memory") || lower.contains("memory limit") {
        JsError::MemoryLimit
    } else if lower.contains("syntaxerror")
        || lower.contains("unexpected token")
        || lower.contains("unexpected end")
    {
        JsError::Compile(message)
    } else {
        JsError::Runtime(message)
    }
}

/// Runs one action program with a fresh built-in engine.  Convenience for
/// callers that do not keep a provider alive between fields.
pub fn run_once(
    kind: crate::ActionKind,
    event: &crate::FieldEvent,
    script: &str,
    fields: &[crate::FieldEntry],
) -> Result<ActionResult, JsError> {
    let mut provider = QjsProvider::new()?;
    crate::run_action(&mut provider, kind, event, script, fields)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{action_program, ActionKind, FieldEntry, FieldEvent};

    fn eval_code(code: &str) -> Result<JsValue, JsError> {
        let mut provider = QjsProvider::new().unwrap();
        provider.eval(&JsRequest {
            code,
            action: ActionKind::Calculate,
            field_name: "test",
        })
    }

    #[test]
    fn evaluates_primitives() {
        assert_eq!(eval_code("1 + 1;").unwrap(), JsValue::Number(2.0));
        assert_eq!(
            eval_code("\"a\" + \"b\";").unwrap(),
            JsValue::String("ab".to_string())
        );
        assert_eq!(eval_code("true;").unwrap(), JsValue::Bool(true));
        assert_eq!(eval_code("null;").unwrap(), JsValue::Null);
        assert_eq!(eval_code("undefined;").unwrap(), JsValue::Undefined);
    }

    #[test]
    fn sloppy_assignments_create_globals_like_acrobat() {
        assert_eq!(
            eval_code("assigned = 1; assigned;").unwrap(),
            JsValue::Number(1.0)
        );
    }

    #[test]
    fn exposes_no_host_capabilities() {
        let value = eval_code(
            "typeof fetch + ',' + typeof require + ',' + typeof process + ',' + \
             typeof XMLHttpRequest + ',' + typeof importScripts",
        )
        .unwrap();
        assert_eq!(
            value,
            JsValue::String("undefined,undefined,undefined,undefined,undefined".to_string())
        );
    }

    #[test]
    fn reports_syntax_errors() {
        let error = eval_code("var ;").unwrap_err();
        assert!(matches!(error, JsError::Compile(_)), "{error:?}");
    }

    #[test]
    fn interrupts_an_infinite_loop() {
        let mut provider = QjsProvider::with_limits(QjsLimits {
            timeout: Duration::from_millis(40),
            ..QjsLimits::default()
        })
        .unwrap();
        let error = provider
            .eval(&JsRequest {
                code: "while (true) {}",
                action: ActionKind::Calculate,
                field_name: "loop",
            })
            .unwrap_err();
        assert_eq!(error, JsError::Timeout);
    }

    #[test]
    fn enforces_the_memory_limit() {
        let mut provider = QjsProvider::with_limits(QjsLimits {
            memory_bytes: 8 * 1024 * 1024,
            timeout: Duration::from_secs(5),
            ..QjsLimits::default()
        })
        .unwrap();
        let error = provider
            .eval(&JsRequest {
                code: "new ArrayBuffer(256 * 1024 * 1024);",
                action: ActionKind::Calculate,
                field_name: "memory",
            })
            .unwrap_err();
        assert!(
            matches!(error, JsError::MemoryLimit | JsError::Runtime(_)),
            "{error:?}"
        );
    }

    #[test]
    fn runs_af_simple_calculate() {
        let event = FieldEvent::new("total", JsValue::String(String::new()));
        let code = action_program(
            ActionKind::Calculate,
            &event,
            "AFSimple_Calculate(\"SUM\", new Array(\"a\", \"b\"));",
            &[
                FieldEntry::new("a", JsValue::String("2".to_string())),
                FieldEntry::new("b", JsValue::String("3.5".to_string())),
            ],
        )
        .unwrap();
        let mut provider = QjsProvider::new().unwrap();
        let value = provider
            .eval(&JsRequest {
                code: &code,
                action: ActionKind::Calculate,
                field_name: "total",
            })
            .unwrap();
        assert_eq!(value, JsValue::Number(5.5));
    }

    #[test]
    fn af_simple_calculate_accepts_comma_decimals_and_trims_names() {
        let code = action_program(
            ActionKind::Calculate,
            &FieldEvent::new("total", JsValue::Null),
            "AFSimple_Calculate(\"SUM\", \" a, b \");",
            &[
                FieldEntry::new("a", JsValue::String("1,5 units".to_string())),
                FieldEntry::new("b", JsValue::String("2".to_string())),
            ],
        )
        .unwrap();
        let value = QjsProvider::new()
            .unwrap()
            .eval(&JsRequest {
                code: &code,
                action: ActionKind::Calculate,
                field_name: "total",
            })
            .unwrap();
        assert_eq!(value, JsValue::Number(3.5));
    }

    #[test]
    fn af_simple_calculate_skips_push_buttons() {
        use crate::FieldKind;
        let code = action_program(
            ActionKind::Calculate,
            &FieldEvent::new("total", JsValue::Null),
            "AFSimple_Calculate(\"SUM\", new Array(\"push\", \"a\"));",
            &[
                FieldEntry::new("push", JsValue::String("40".to_string()))
                    .with_kind(FieldKind::PushButton),
                FieldEntry::new("a", JsValue::String("2".to_string())),
            ],
        )
        .unwrap();
        let value = QjsProvider::new()
            .unwrap()
            .eval(&JsRequest {
                code: &code,
                action: ActionKind::Calculate,
                field_name: "total",
            })
            .unwrap();
        assert_eq!(value, JsValue::Number(2.0));
    }

    #[test]
    fn af_merge_change_merges_inserted_text() {
        let event = FieldEvent::new("name", JsValue::String("ac".to_string()))
            .with_change("b")
            .with_selection(1, 1);
        let code = action_program(
            ActionKind::Format,
            &event,
            "event.value = AFMergeChange();",
            &[],
        )
        .unwrap();
        let value = QjsProvider::new()
            .unwrap()
            .eval(&JsRequest {
                code: &code,
                action: ActionKind::Format,
                field_name: "name",
            })
            .unwrap();
        assert_eq!(value, JsValue::String("abc".to_string()));
    }

    #[test]
    fn keystroke_can_reject_input() {
        let event = FieldEvent::new("amount", JsValue::String("12x".to_string()))
            .with_change("x")
            .with_selection(2, 3);
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Keystroke,
            &event,
            "if (!/^[0-9]*$/.test(event.value)) { event.rc = false; }",
            &[],
        )
        .unwrap();
        assert!(!result.accepted);
    }

    #[test]
    fn field_objects_are_live_and_carry_document_metadata() {
        use crate::FieldKind;
        let event = FieldEvent::new("total", JsValue::Number(1.0)).with_page(Some(0));
        let fields = [
            FieldEntry::new("a", JsValue::Number(2.0))
                .with_page(Some(0))
                .with_read_only(true),
            FieldEntry::new("b", JsValue::String("3".to_string()))
                .with_kind(FieldKind::ComboBox)
                .with_required(true),
        ];
        let script = r#"
var a = this.getField("a");
var b = doc.getField("b");
var metadata = b.kind === "combobox" && b.type === "combobox" && a.readonly === true &&
  b.required === true && a.type === "text" &&
  doc.getFieldNames().join(",") === "a,b" && this.name === "total";
a.value = 10;
b.value = "7";
var total = Number(doc.getField("a").value) + Number(this.getField("b").value) + a.page;
event.value = (metadata ? 1 : 0) + (total === 17 ? 1 : 0);
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(result.value, Some(JsValue::Number(2.0)));
        assert_eq!(result.update_string("a").as_deref(), Some("10"));
        assert_eq!(result.update_string("b").as_deref(), Some("7"));
    }

    #[test]
    fn validate_this_value_write_back_and_alerts_are_reported() {
        let event = FieldEvent::new("f", JsValue::String("x".to_string()));
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Validate,
            &event,
            "app.alert(\"normalising\", event.value); this.value = this.value + \"!\";",
            &[],
        )
        .unwrap();
        assert!(result.accepted);
        assert_eq!(result.value_string().as_deref(), Some("x!"));
        assert_eq!(result.update_string("f").as_deref(), Some("x!"));
        assert_eq!(result.alerts, ["normalising x"]);
    }

    #[test]
    fn af_range_validate_rejects_and_alerts() {
        let event = FieldEvent::new("n", JsValue::String("9".to_string()));
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Validate,
            &event,
            "AFRange_Validate(false, 0, true, 5);",
            &[],
        )
        .unwrap();
        assert!(!result.accepted);
        assert_eq!(result.value_string().as_deref(), Some("9"));
        assert!(result
            .alerts
            .iter()
            .any(|alert| alert.contains("less than 5")));
    }

    #[test]
    fn af_number_percent_and_simple_helpers_format_values() {
        let event = FieldEvent::new("n", JsValue::Number(1234.5));
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Format,
            &event,
            "AFNumber_Format(2, 0, 0, 0, \"$\", true);",
            &[],
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("$1,234.50"));

        let event = FieldEvent::new("p", JsValue::Number(0.125));
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Format,
            &event,
            "AFPercent_Format(1, 0, false);",
            &[],
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("12.5%"));

        let event = FieldEvent::new("sum", JsValue::Null);
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            "event.value = AFSimple(\"SUM\", \"2\", \"3\") + Number(AFMakeNumber(\"4,5\"));",
            &[],
        )
        .unwrap();
        assert_eq!(result.value, Some(JsValue::Number(9.5)));
    }
}
