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
                        let message = if let Some(text) =
                            caught.as_string().and_then(|value| value.to_string().ok())
                        {
                            text
                        } else {
                            caught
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
                                .unwrap_or_else(|| error.to_string())
                        };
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
                .with_rect([10.0, 20.0, 30.0, 40.0])
                .with_read_only(true),
            FieldEntry::new("b", JsValue::String("3".to_string()))
                .with_kind(FieldKind::ComboBox)
                .with_page(Some(1))
                .with_required(true),
        ];
        let script = r#"
var a = this.getField("a");
var b = doc.getField("b");
var metadata = b.kind === "combobox" && b.type === "combobox" && a.readonly === true &&
  b.required === true && a.type === "text" && a.page === 0 && b.page === 1 &&
  a.rect.join(":") === "10:20:30:40" && b.rect === null && a.doc === doc &&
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

    #[test]
    fn field_get_array_checkbox_and_choice_item_helpers() {
        use crate::{FieldEntry, FieldKind};
        let event = FieldEvent::new("total", JsValue::Null);
        let fields = [
            FieldEntry::new("group", JsValue::String("Off".to_string()))
                .with_kind(FieldKind::Button)
                .with_export_values(vec!["Yes".to_string()])
                .with_default_value(JsValue::String("Yes".to_string())),
            FieldEntry::new("choice", JsValue::String("a".to_string()))
                .with_kind(FieldKind::ComboBox)
                .with_items(
                    vec!["a".to_string(), "b".to_string()],
                    vec!["Alpha".to_string(), "Beta".to_string()],
                ),
            FieldEntry::new("tree", JsValue::Number(4.0)),
            FieldEntry::new("tree.a", JsValue::Number(5.0)),
            FieldEntry::new("tree.b", JsValue::Number(6.0)),
        ];
        let script = r#"
var box = getField("group");
var before = [box.isBoxChecked(0), box.isDefaultChecked(0)].join(",");
box.checkThisBox(0);
var checked = [box.value, box.isBoxChecked(0)].join(",");
box.checkThisBox(0, false);
var unchecked = [box.value, box.isBoxChecked(0)].join(",");
var list = getField("choice");
var initial = [list.numItems, list.getItemAt(0), list.getItemAt(0, true), list.currentValueIndices].join(",");
list.setItems([["One", "1"], ["Two", "2"], "Three"]);
var afterSet = [list.numItems, list.getItemAt(1), list.getItemAt(1, true), list.getItemAt(2), list.getItemAt(2, true)].join(",");
list.insertItemAt("Zero", "0", 0);
var afterInsert = [list.numItems, list.getItemAt(0), list.getItemAt(0, true)].join(",");
list.deleteItemAt(0);
var afterDelete = [list.numItems, list.getItemAt(0), list.getItemAt(0, true)].join(",");
list.currentValueIndices = 1;
var selected = [list.currentValueIndices, list.value].join(",");
list.clearItems();
var cleared = list.numItems;
var array = getField("tree").getArray().map(function (field) { return field.value; }).join(",");
event.value = [before, checked, unchecked, initial, afterSet, afterInsert, afterDelete, selected, cleared, array].join("|");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("false,true|Yes,true|Off,false|2,Alpha,a,0|3,Two,2,Three,Three|4,Zero,0|3,One,1|1,2|0|4,5,6")
        );
    }

    #[test]
    fn rich_text_event_and_field_properties() {
        use crate::FieldEntry;
        let event = FieldEvent::new("note", JsValue::String("plain".to_string()))
            .with_rich_value(["<p>rich</p>"])
            .with_rich_change(["ch"])
            .with_rich_change_ex(["ex"]);
        let fields = [
            FieldEntry::new("note", JsValue::String("plain".to_string()))
                .with_rich_text("<p>plain</p>")
                .with_flags(0x200_0000)
                .with_default_value(JsValue::String("plain".to_string())),
        ];
        let script = r#"
var field = getField("note");
var rich = [field.richText, field.richValue[0], field.defaultValue].join(",");
var eventRich = [event.richValue[0], event.richChange[0], event.richChangeEx[0]].join(",");
field.richValue = ["<b>new</b>"];
event.value = rich + "|" + eventRich + "|" + field.richValue[0];
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Validate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("true,<p>plain</p>,plain|<p>rich</p>,ch,ex|<b>new</b>")
        );
    }

    #[test]
    fn event_rich_value_assignment_tracks_mutation_and_plain_value() {
        use crate::FieldEntry;
        let event = FieldEvent::new("note", JsValue::String("plain".to_string()))
            .with_rich_value(["<p>plain</p>"]);
        let fields = [
            FieldEntry::new("note", JsValue::String("plain".to_string()))
                .with_rich_text("<p>plain</p>")
                .with_flags(0x200_0000),
        ];
        let script = r#"
var initial = [event.richValue[0], this.richValue[0]].join(",");
event.richValue = ["<b>event</b>"];
var afterEvent = [event.value, event.richValue[0], this.richValue[0], getField("note").value].join(",");
this.richValue = ["<i>field</i>"];
var afterField = [event.value, event.richValue[0], this.richValue[0], getField("note").value].join(",");
event.value = initial + "|" + afterEvent + "|" + afterField;
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Validate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("<p>plain</p>,<p>plain</p>|event,<b>event</b>,<b>event</b>,event|field,<i>field</i>,<i>field</i>,field")
        );
        assert_eq!(result.mutations.len(), 1);
        assert_eq!(result.mutations[0].name, "note");
        assert_eq!(
            result.mutations[0].rich_markup().as_deref(),
            Some("<i>field</i>")
        );
    }

    #[test]
    fn widget_rect_rotation_and_embedded_icon_artwork_mutate() {
        use crate::{FieldEntry, FieldKind, FieldWidget};
        let event = FieldEvent::new("button", JsValue::String("Off".to_string()));
        let fields = [
            FieldEntry::new("button", JsValue::String("Off".to_string()))
                .with_kind(FieldKind::Button)
                .with_flags(1 << 16)
                .with_widgets(vec![FieldWidget::new()
                    .with_page(Some(0))
                    .with_rect([1.0, 2.0, 3.0, 4.0])]),
        ];
        let script = r#"
var field = getField("button");
var widget = field.getWidget(0);
var before = widget.rect.join(":") + "/" + widget.rotation;
widget.rect = [100, 50, 20, 10];
widget.rotation = 450;
field.buttonSetIcon({name: "logo", format: "image/png", data: "data:image/png;base64,iVBORw0KGgo="}, 0);
event.value = before + "/" + widget.rect.join(":") + "/" + widget.rotation;
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("1:2:3:4/0/20:10:100:50/90")
        );
        let mutation = result
            .mutations
            .iter()
            .find(|mutation| mutation.name == "button")
            .unwrap();
        assert_eq!(mutation.widgets[0].rect, Some([20.0, 10.0, 100.0, 50.0]));
        assert_eq!(mutation.widgets[0].rotation, Some(90));
        assert_eq!(mutation.icon_artworks.len(), 1);
        assert_eq!(mutation.icon_artworks[0].face, 0);
        assert_eq!(mutation.icon_artworks[0].format, "png");
        assert_eq!(mutation.icon_artworks[0].name.as_deref(), Some("logo"));
        assert_eq!(
            mutation.icon_artworks[0].bytes,
            b"\x89PNG\r\n\x1a\n".to_vec()
        );
    }

    #[test]
    fn date_helpers_parse_format_and_validate() {
        let event = FieldEvent::new("d", JsValue::String("1/2/2024".to_string()));
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Format,
            &event,
            "AFDate_FormatEx(\"dd/mm/yyyy\");",
            &[],
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("01/02/2024"));

        let event = FieldEvent::new("d", JsValue::String("2021/09/01".to_string()));
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Format,
            &event,
            "var d = AFParseDateEx(\"2021/09/01\", \"yyyy/mm/dd\"); var e = AFParseDateEx(\"05\", \"dd\"); event.value = [d.getFullYear(), d.getMonth() + 1, d.getDate(), e.getFullYear(), e.getMonth() + 1, e.getDate()].join(\"-\");",
            &[],
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("2021-9-1-2000-1-5"));

        let event = FieldEvent::new("d", JsValue::String("Sun Apr 15 2007 03:14:15".to_string()));
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Format,
            &event,
            "AFDate_Format(0);",
            &[],
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("4/15"));

        let event = FieldEvent::new("d", JsValue::String("2.6.2023".to_string()));
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Format,
            &event,
            "AFDate_FormatEx(\"mm.dd.yyyy\");",
            &[],
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("02.06.2023"));

        let event = FieldEvent::new("d", JsValue::String("not a date".to_string()))
            .with_change("")
            .will_commit(true);
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Keystroke,
            &event,
            "AFDate_KeystrokeEx(\"mm/dd/yyyy\");",
            &[],
        )
        .unwrap();
        assert!(!result.accepted);
        assert!(result
            .alerts
            .iter()
            .any(|alert| alert.contains("Invalid date")));
    }

    #[test]
    fn app_and_doc_bulk_methods_reset_and_resolve_fields() {
        use crate::FieldEntry;
        let event = FieldEvent::new("a", JsValue::String("x".to_string()))
            .with_page(Some(1))
            .with_page_count(3);
        let fields = [
            FieldEntry::new("a", JsValue::String("x".to_string()))
                .with_default_value(JsValue::String("d".to_string())),
            FieldEntry::new("b", JsValue::String("y".to_string()))
                .with_default_value(JsValue::String(String::new())),
            FieldEntry::new("tree", JsValue::String("0".to_string())),
            FieldEntry::new("tree.a", JsValue::String("1".to_string())),
            FieldEntry::new("tree.b", JsValue::String("2".to_string())),
        ];
        let script = r#"
var names = doc.getFieldNames().join(",");
var fields = doc.getFields().map(function (field) { return field.name; }).join(",");
var pageInfo = [doc.numPages, doc.getPageNum(), doc.pageNum].join(",");
var resolved = doc.getField("tree.b").value + ":" + getField("tree.a").value;
getField("a").value = "changed";
doc.resetForm(["a"]);
var resetA = getField("a").value;
getField("b").value = "changed";
doc.resetForm();
var resetB = getField("b").value;
var timer = app.setTimeOut("1", 0) > 0 && app.setInterval("1", 0) > 0;
var cleared = app.clearTimeOut(1) === undefined && app.clearInterval(1) === undefined;
event.value = [names, fields, pageInfo, resolved, resetA, resetB, timer, cleared, app.getPath()].join("|");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(result.update_string("a").as_deref(), Some("d"));
        assert_eq!(result.update_string("b").as_deref(), Some(""));
        assert_eq!(
            result.value_string().as_deref(),
            Some("a,b,tree,tree.a,tree.b|a,b,tree,tree.a,tree.b|3,2,1|2:1|d||true|true|")
        );
    }

    #[test]
    fn document_and_page_actions_use_doc_and_page_targets() {
        use crate::FieldEntry;
        let fields = [FieldEntry::new("a", JsValue::String("1".to_string()))];
        let result = crate::run_document_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::OpenAction,
            "OpenAction",
            None,
            "event.value = [event.name, event.type, this === doc, event.target === doc, event.source === doc, this.getField(\"a\").value].join(\":\"); this.getField(\"a\").value = \"opened\";",
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("OpenAction:Doc:true:true:true:1")
        );
        assert_eq!(result.update_string("a").as_deref(), Some("opened"));

        let result = crate::run_document_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::PageOpen,
            "PageOpen",
            Some(1),
            "event.value = [event.name, event.type, page.pageNum, doc.getPageNum(), event.target === page, page.getField(\"a\").value].join(\":\"); getField(\"a\").value = \"page\"; doc.pageNum = 0;",
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("PageOpen:Page:1:2:true:1")
        );
        assert_eq!(result.update_string("a").as_deref(), Some("page"));
        assert!(result
            .effects
            .iter()
            .any(|effect| effect.kind == "pageNum" && effect.target.as_deref() == Some("0")));

        let result = crate::run_document_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::DocumentEvent,
            "WillSave",
            None,
            "app.alert(\"saving\"); event.rc = false;",
            &fields,
        )
        .unwrap();
        assert!(!result.accepted);
        assert_eq!(result.alerts, ["saving"]);
    }

    #[test]
    fn field_kind_predicates_follow_field_kind_and_flags() {
        use crate::{FieldEntry, FieldKind, FieldWidget};
        let event = FieldEvent::new("check", JsValue::String("Off".to_string()));
        let fields = [
            FieldEntry::new("check", JsValue::String("Off".to_string()))
                .with_kind(FieldKind::Button)
                .with_widgets(vec![FieldWidget::new()]),
            FieldEntry::new("radio", JsValue::String("A".to_string()))
                .with_kind(FieldKind::Button)
                .with_flags(1 << 15),
            FieldEntry::new("push", JsValue::String("".to_string())).with_kind(FieldKind::PushButton),
            FieldEntry::new("combo", JsValue::String("a".to_string())).with_kind(FieldKind::ComboBox),
            FieldEntry::new("list", JsValue::String("a".to_string())).with_kind(FieldKind::ListBox),
            FieldEntry::new("text", JsValue::String("a".to_string())).with_kind(FieldKind::Text),
            FieldEntry::new("sig", JsValue::String("".to_string())).with_kind(FieldKind::Signature),
        ];
        let script = r#"
var names = ["check", "radio", "push", "combo", "list", "text", "sig"];
var out = [];
for (var i = 0; i < names.length; i++) {
  var f = getField(names[i]);
  var bits = [f.isText, f.isButton, f.isPushButton, f.isRadioButton, f.isCheckBox, f.isCombo, f.isListBox, f.isSignature];
  var text = "";
  for (var b = 0; b < bits.length; b++) { text += bits[b] ? "1" : "0"; }
  out.push(text);
}
out.push(getField("check").getWidget(0).isCheckBox ? "1" : "0");
event.value = out.join("|");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("01001000|01010000|01100000|00000100|00000010|10000000|00000001|1")
        );
    }

    #[test]
    fn field_widget_export_and_rich_properties_mutate_live_objects() {
        use crate::{DocumentMeta, FieldWidget};
        let event = FieldEvent::new("total", JsValue::Null).with_document(DocumentMeta::default());
        let fields = [
            crate::FieldEntry::new("check", JsValue::String("Off".to_string()))
                .with_kind(crate::FieldKind::Button)
                .with_export_values(vec!["Yes".to_string(), "No".to_string()])
                .with_widgets(vec![FieldWidget::new()
                    .with_page(Some(0))
                    .with_rect([10.0, 20.0, 30.0, 40.0])
                    .with_export_value("Yes")]),
            crate::FieldEntry::new("radio", JsValue::String("A".to_string()))
                .with_kind(crate::FieldKind::Button)
                .with_flags(1 << 15)
                .with_export_values(vec!["A".to_string(), "B".to_string()])
                .with_widgets(vec![
                    FieldWidget::new().with_page(Some(0)).with_export_value("A"),
                    FieldWidget::new().with_page(Some(1)).with_export_value("B"),
                ]),
            crate::FieldEntry::new("note", JsValue::String("plain".to_string()))
                .with_rich_text("<p>plain</p>")
                .with_flags(0x200_0000)
                .with_max_len(5)
                .with_alignment(0),
            crate::FieldEntry::new("da", JsValue::String("x".to_string()))
                .with_default_appearance("/Helv 12 Tf 0 g"),
        ];
        let script = r#"
var check = getField("check");
var initialExports = check.exportValues.join(",");
check.exportValues = ["On", "Off2"];
check.value = "On";
var widget = check.getWidget(0);
var checked = [check.value, check.isBoxChecked(0), widget.value, widget.page,
  widget.rect.join(":"), widget.getField() === check, check.numWidgets].join(",");
widget.value = "Off";
var unchecked = check.value;
check.value = "Bogus";
var bogus = check.value;
var radio = getField("radio");
radio.value = "B";
var radioState = [radio.value, radio.isBoxChecked(0), radio.isBoxChecked(1),
  radio.getWidget(1).value, radio.getWidget(1).page, radio.numWidgets].join(",");
radio.value = "Off";
var toggled = radio.value;
var note = getField("note");
var richBefore = note.richText;
note.richText = false;
var richFalse = note.richText;
note.richText = true;
var richTrue = note.richText;
note.richValue = ["<b>new</b>"];
note.charLimit = 8;
note.alignment = "right";
note.multiline = true;
note.readonly = true;
note.password = true;
note.textSize = 14;
note.textFont = "F1";
note.lineWidth = 3.5;
note.borderStyle = "d";
var props = [richBefore, richFalse, richTrue, note.richValue[0], note.charLimit,
  note.alignment, note.multiline, note.readonly, note.password, note.textSize,
  note.textFont, note.lineWidth, note.borderStyle].join(",");
var da = getField("da");
var daProps = [da.textFont, da.textSize, da.lineWidth, da.borderStyle].join(",");
var caption = [check.buttonGetCaption(0)];
check.buttonSetCaption("Press", 1);
caption.push(check.buttonGetCaption(1));
check.buttonSetIcon("icon-data", 2);
caption.push(check.buttonGetIcon(2));
event.value = [initialExports, checked, unchecked, bogus, radioState, toggled, props, daProps, caption.join(":")].join("|");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("Yes,No|On,true,On,0,10:20:30:40,true,1|Off|Off|B,false,true,B,1,2|A|true,false,true,<b>new</b>,8,2,true,true,true,14,F1,3.5,dashed|Helv,12,1,solid|:Press:icon-data")
        );
        let note = result
            .mutations
            .iter()
            .find(|mutation| mutation.name == "note")
            .expect("note mutation");
        assert_eq!(note.line_width, Some(3.5));
        assert_eq!(note.border_style.as_deref(), Some("dashed"));
    }

    #[test]
    fn field_colors_initialize_from_entry_and_write_mutations() {
        use crate::{FieldEntry, FieldKind};
        let event = FieldEvent::new("note", JsValue::String("x".to_string()));
        let fields = [FieldEntry::new("note", JsValue::String("x".to_string()))
            .with_kind(FieldKind::Text)
            .with_text_color([0.25, 0.5, 0.75])
            .with_fill_color([0.125, 0.25, 0.5])
            .with_border_color([0.0, 0.25, 1.0])];
        let script = r#"
var note = getField("note");
var initial = [note.textColor.join(":"), note.fgColor.join(":"),
  note.fillColor.join(":"), note.backgroundColor.join(":"),
  note.borderColor.join(":"), note.strokeColor.join(":")].join(",");
note.textColor = [0.5, 0.25, 0.75];
note.fillColor = [0.25, 0.5, 0.75];
note.borderColor = [0.75, 0.5, 0.25];
event.value = initial;
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("0.25:0.5:0.75,0.25:0.5:0.75,0.125:0.25:0.5,0.125:0.25:0.5,0:0.25:1,0:0.25:1")
        );
        let mutation = &result.mutations[0];
        assert_eq!(mutation.text_color, Some(vec![0.5, 0.25, 0.75]));
        assert_eq!(mutation.fill_color, Some(vec![0.25, 0.5, 0.75]));
        assert_eq!(mutation.border_color, Some(vec![0.75, 0.5, 0.25]));
    }

    #[test]
    fn widget_colors_initialize_and_write_widget_mutations() {
        use crate::{FieldEntry, FieldKind, FieldWidget};
        let event = FieldEvent::new("note", JsValue::String("x".to_string()));
        let fields = [FieldEntry::new("note", JsValue::String("x".to_string()))
            .with_kind(FieldKind::Text)
            .with_widgets(vec![FieldWidget::new()
                .with_page(Some(0))
                .with_text_color([0.25, 0.5, 0.75])
                .with_fill_color([0.125, 0.25, 0.5])
                .with_border_color([0.0, 0.25, 1.0])
                .with_border_width(2.5)
                .with_border_style("dashed")
                .with_rotation(90)])];
        let script = r#"
var widget = getField("note").getWidget(0);
var initial = [widget.color.join(":"), widget.textColor.join(":"),
  widget.fillColor.join(":"), widget.backgroundColor.join(":"),
  widget.borderColor.join(":"), widget.strokeColor.join(":"),
  widget.lineWidth, widget.borderStyle, widget.rotation,
  getField("note").rotation].join(",");
widget.color = [0.5, 0.25, 0.75];
widget.fillColor = [0.25, 0.5, 0.75];
widget.borderColor = [0.75, 0.5, 0.25];
widget.lineWidth = 3.5;
widget.borderStyle = "B";
event.value = initial;
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("0.25:0.5:0.75,0.25:0.5:0.75,0.125:0.25:0.5,0.125:0.25:0.5,0:0.25:1,0:0.25:1,2.5,dashed,90,90")
        );
        let widget = &result.mutations[0].widgets[0];
        assert_eq!(widget.color, Some(vec![0.5, 0.25, 0.75]));
        assert_eq!(widget.background, Some(vec![0.25, 0.5, 0.75]));
        assert_eq!(widget.border_color, Some(vec![0.75, 0.5, 0.25]));
        assert_eq!(widget.line_width, Some(3.5));
        assert_eq!(widget.border_style.as_deref(), Some("beveled"));
    }

    #[test]
    fn doc_export_as_xfdf_str_serializes_current_field_values() {
        use crate::{FieldEntry, FieldKind};
        let event = FieldEvent::new("note", JsValue::String("x".to_string()));
        let fields = [
            FieldEntry::new("note", JsValue::String("a & <b>".to_string()))
                .with_kind(FieldKind::Text),
            FieldEntry::new("empty", JsValue::String("".to_string())),
            FieldEntry::new("check", JsValue::String("Yes".to_string()))
                .with_kind(FieldKind::Button),
            FieldEntry::new("off", JsValue::String("Off".to_string()))
                .with_kind(FieldKind::Button),
            FieldEntry::new("list", JsValue::String("One".to_string()))
                .with_kind(FieldKind::ListBox)
                .with_flags(1 << 21)
                .with_items(
                    vec!["One".to_string(), "Two".to_string()],
                    vec!["One".to_string(), "Two".to_string()],
                )
                .with_selected_indices(vec![0, 1]),
        ];
        let script = r#"
var list = getField("list");
list.currentValueIndices = [0, 1];
var xfdf = doc.exportAsXFDFStr();
var fdf = doc.exportAsFDFStr();
doc.exportAsXFDF("/tmp/out.xfdf", true);
doc.exportAsFDF("/tmp/out.fdf", true);
event.value = [xfdf, fdf].join("\n---\n");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        let output = result.value_string().expect("export output");
        let (xfdf, fdf) = output.split_once("\n---\n").expect("separator");
        assert_eq!(
            xfdf,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xfdf xmlns=\"http://ns.adobe.com/xfdf/\" xml:space=\"preserve\">\n<fields>\n<field name=\"note\"><value>a &amp; &lt;b&gt;</value></field>\n<field name=\"check\"><value>Yes</value></field>\n<field name=\"list\"><value>One</value><value>Two</value></field>\n</fields>\n</xfdf>\n"
        );
        assert!(fdf.starts_with("%FDF-1.2\n%\u{e2}\u{e3}\u{cf}\u{d3}\n"));
        assert!(fdf.contains("<< /T (note) /V (a & <b>) >>"), "{fdf}");
        assert!(fdf.contains("<< /T (check) /V (Yes) >>"), "{fdf}");
        assert!(
            fdf.contains("<< /T (list) /V [(One) (Two) ] >>"),
            "{fdf}"
        );
        assert!(fdf.ends_with("%%EOF\n"));
        assert_eq!(result.effects[0].kind, "exportAsXFDF");
        assert_eq!(result.effects[0].target.as_deref(), Some("/tmp/out.xfdf"));
        assert_eq!(result.effects[1].kind, "exportAsFDF");
        assert_eq!(result.effects[1].target.as_deref(), Some("/tmp/out.fdf"));
    }

    #[test]
    fn doc_delete_and_move_page_record_structural_edits() {
        let event = FieldEvent::new("a", JsValue::String("x".to_string())).with_page_count(4);
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var deleted = doc.deletePages(1, 2);
var moved = doc.movePage(3, 0);
var same = doc.movePage(0, 0);
var appended = doc.newPage(-1, 200, 300);
var before = doc.newPage(1);
var defaultPage = doc.newPage();
var badSize = doc.newPage(0, 0, 100);
var badIndex = doc.newPage(5);
var badDelete = doc.deletePages(2, 1);
var outOfRange = doc.deletePages(0, 4);
var badMove = doc.movePage(4, 0);
event.value = [deleted, moved, same, appended, before, defaultPage, badSize,
  badIndex, badDelete, outOfRange, badMove].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("true,true,true,4,1,4,-1,-1,false,false,false")
        );
        assert_eq!(result.page_edits.len(), 5);
        assert_eq!(result.page_edits[0], crate::PageEdit::Delete { start: 1, end: 2 });
        assert_eq!(
            result.page_edits[1],
            crate::PageEdit::Move {
                page: 3,
                new_index: 0
            }
        );
        assert_eq!(
            result.page_edits[2],
            crate::PageEdit::New {
                page: -1,
                width: 200.0,
                height: 300.0
            }
        );
        assert_eq!(
            result.page_edits[3],
            crate::PageEdit::New {
                page: 1,
                width: 612.0,
                height: 792.0
            }
        );
        assert_eq!(
            result.page_edits[4],
            crate::PageEdit::New {
                page: -1,
                width: 612.0,
                height: 792.0
            }
        );
    }


    #[test]
    fn doc_set_page_rotations_records_page_edits() {
        let event = FieldEvent::new("a", JsValue::String("x".to_string())).with_page_count(4);
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var first = doc.setPageRotations(1, 2, 450);
var second = doc.setPageRotations(0, 0, -90);
var third = doc.setPageRotations({ nStart: 3, nEnd: 3, nRot: 180 });
var invalidRotation = doc.setPageRotations(0, 1, 45);
var invalidRange = doc.setPageRotations(2, 1, 90);
var outOfRange = doc.setPageRotations(0, 4, 90);
var observedPage1 = doc.getPageRotation(1);
var observedPage0 = doc.getPageRotation(0);
event.value = [first, second, third, invalidRotation, invalidRange, outOfRange,
  observedPage1, observedPage0].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("true,true,true,false,false,false,90,270")
        );
        assert_eq!(
            result.page_edits,
            vec![
                crate::PageEdit::Rotate {
                    start: 1,
                    end: 2,
                    rotation: 90
                },
                crate::PageEdit::Rotate {
                    start: 0,
                    end: 0,
                    rotation: 270
                },
                crate::PageEdit::Rotate {
                    start: 3,
                    end: 3,
                    rotation: 180
                },
            ]
        );
    }

    #[test]
    fn initial_button_captions_are_visible_on_field_and_widget() {
        use crate::{FieldEntry, FieldKind, FieldWidget};
        let event = FieldEvent::new("button", JsValue::String("Off".to_string()));
        let mut widget = FieldWidget::new().with_page(Some(0));
        widget.caption = Some("Go".to_string());
        widget.rollover_caption = Some("Roll".to_string());
        widget.down_caption = Some("Down".to_string());
        widget.icon = Some("Icon".to_string());
        widget.rollover_icon = Some("IconRoll".to_string());
        widget.down_icon = Some("IconDown".to_string());
        let fields = [FieldEntry::new("button", JsValue::String("Off".to_string()))
            .with_kind(FieldKind::Button)
            .with_widgets(vec![widget])];
        let script = r#"
var button = getField("button");
var widget = button.getWidget(0);
widget.buttonSetCaption("W", 2);
event.value = [button.buttonGetCaption(0), button.buttonGetCaption(1),
  button.buttonGetCaption(2), widget.caption, button.buttonGetIcon(0),
  button.buttonGetIcon(1), button.buttonGetIcon(2), widget.icon,
  widget.buttonGetCaption(1), widget.buttonGetIcon(0)].join("|");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("Go|Roll|W|Go|Icon|IconRoll|IconDown|Icon|Roll|Icon")
        );
    }

    #[test]
    fn doc_add_field_creates_runtime_fields_and_mutations() {
        let event = FieldEvent::new("out", JsValue::Null);
        let script = r#"
var f = doc.addField("newText", "text", 0, { left: 10, bottom: 20, right: 110, top: 40 });
f.value = "Hello";
var cb = doc.addField({ cName: "agree", cFieldType: "checkbox", nPageNum: 0,
  oCoords: [10, 50, 26, 66] });
cb.checkThisBox(0, true);
var pb = doc.addField("go", "pushbutton", 0, [10, 70, 60, 90]);
var list = doc.addField("pick", "listbox", 0, [10, 100, 80, 160]);
list.setItems([["A", "a"], "B"]);
event.value = [doc.numFields, doc.getField("newText").value, cb.isBoxChecked(0),
  cb.value, pb.isPushButton, list.kind, list.numItems,
  doc.getNthFieldName(2)].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &[],
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("4,Hello,true,Yes,true,listbox,2,go")
        );
        let added = result
            .mutations
            .iter()
            .find(|mutation| mutation.name == "newText")
            .unwrap()
            .add_field
            .as_ref()
            .unwrap();
        assert_eq!(added.field_type, "text");
        assert_eq!(added.page, 0);
        assert_eq!(added.rect, [10.0, 20.0, 110.0, 40.0]);
        let push = result
            .mutations
            .iter()
            .find(|mutation| mutation.name == "go")
            .unwrap();
        assert_eq!(push.add_field.as_ref().unwrap().field_type, "pushbutton");
        assert_eq!(push.flags, Some(1 << 16));
        assert!(result
            .updates
            .iter()
            .any(|update| update.name == "newText" && update.value.as_field_string().as_deref() == Some("Hello")));
        assert!(result
            .updates
            .iter()
            .any(|update| update.name == "agree" && update.value.as_field_string().as_deref() == Some("Yes")));
    }

    #[test]
    fn doc_remove_field_marks_removal_and_hides_field() {
        let event = FieldEvent::new("b", JsValue::String("x".to_string()));
        let fields = [
            crate::FieldEntry::new("a", JsValue::String("x".to_string())),
            crate::FieldEntry::new("b", JsValue::String("x".to_string())),
        ];
        let script = r#"
var before = [doc.numFields, getField("a") !== null, getField("b") !== null].join(",");
doc.removeField("a");
var after = [doc.numFields, doc.getField("a") === null, getField("b") !== null,
  doc.getFieldNames().length].join(",");
event.value = before + "|" + after;
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("2,true,true|1,true,true,1")
        );
        let mutation = result.mutations.iter().find(|m| m.name == "a").unwrap();
        assert!(mutation.remove_field);
        assert!(result.mutations.iter().all(|m| m.name != "b"));
    }

    #[test]
    fn field_set_action_records_action_mutations() {
        let event = FieldEvent::new("note", JsValue::String("x".to_string()));
        let fields = [crate::FieldEntry::new("note", JsValue::String("x".to_string()))
            .with_action("Keystroke", "initial();")];
        let script = r#"
var note = getField("note");
var initial = note.getAction("K");
note.setAction("Keystroke", "AFNumber_Keystroke(2, 0, 0, 0, \"\", true);");
note.setAction("Validate", "event.rc = true;");
var beforeDelete = note.getAction("Validate");
note.deleteAction("Validate");
event.value = beforeDelete + "|" + initial + ":" + note.getAction("Validate");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("event.rc = true;|initial();:")
        );
        assert_eq!(result.mutations[0].actions.len(), 3);
        assert_eq!(result.mutations[0].actions[0].trigger, "Keystroke");
        assert_eq!(result.mutations[0].actions[1].trigger, "Validate");
        assert_eq!(result.mutations[0].actions[1].script, "event.rc = true;");
        assert_eq!(result.mutations[0].actions[2].trigger, "Validate");
        assert!(result.mutations[0].actions[2].remove);
    }

    #[test]
    fn doc_set_page_boxes_normalizes_and_records_edits() {
        let event = FieldEvent::new("a", JsValue::String("x".to_string())).with_page_count(3);
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var good = doc.setPageBoxes("Crop", 0, 1, [600, 20, 10, 780]);
var unnamed = doc.setPageBoxes(null, 0, 0, [0, 0, 100, 100]);
var badBox = doc.setPageBoxes("Nope", 0, 0, [0, 0, 100, 100]);
var badRange = doc.setPageBoxes("Crop", 2, 1, [0, 0, 100, 100]);
var empty = doc.setPageBoxes("Media", 0, 0, [10, 10, 10, 10]);
event.value = [good, unnamed, badBox, badRange, empty].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("true,true,false,false,false"));
        assert_eq!(result.page_box_edits.len(), 2);
        assert_eq!(result.page_box_edits[0].box_name, "Crop");
        assert_eq!(result.page_box_edits[0].start, 0);
        assert_eq!(result.page_box_edits[0].end, 1);
        assert_eq!(result.page_box_edits[0].rect, [10.0, 20.0, 600.0, 780.0]);
        assert_eq!(result.page_box_edits[1].box_name, "Crop");
    }

    #[test]
    fn doc_info_setters_record_metadata_edits() {
        use crate::DocumentMeta;
        let meta = DocumentMeta {
            title: "Old".to_string(),
            author: "Alice".to_string(),
            ..DocumentMeta::default()
        };
        let event = FieldEvent::new("a", JsValue::String("x".to_string())).with_document(meta);
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
doc.info.title = "New";
doc.info.author = "Bob";
doc.info.creationdate = "D:20260101000000Z";
doc.info.modDate = "D:20260102000000Z";
event.value = [doc.info.title, doc.info.author, doc.info.creationDate,
  doc.info.moddate, doc.title].join("|");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("New|Bob|D:20260101000000Z|D:20260102000000Z|New")
        );
        let edits: std::collections::BTreeMap<String, String> =
            result.info_edits.into_iter().collect();
        assert_eq!(edits.get("title").map(String::as_str), Some("New"));
        assert_eq!(edits.get("author").map(String::as_str), Some("Bob"));
        assert_eq!(
            edits.get("creationDate").map(String::as_str),
            Some("D:20260101000000Z")
        );
        assert_eq!(
            edits.get("modDate").map(String::as_str),
            Some("D:20260102000000Z")
        );
    }

    #[test]
    fn doc_get_print_params_returns_mutable_defaults() {
        let event = FieldEvent::new("a", JsValue::String("x".to_string())).with_page_count(3);
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var pp = doc.getPrintParams();
var before = [pp.printAll, pp.startPage, pp.endPage, pp.shrinkToFit,
  pp.imageDPI, typeof pp.printerName].join(",");
pp.printerName = "Printer";
doc.print(pp);
event.value = before + ":" + pp.printerName;
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("true,0,2,true,150,string:Printer")
        );
        assert_eq!(result.effects[0].kind, "print");
    }

    #[test]
    fn doc_file_import_and_export_apis_record_explicit_effects() {
        let event = FieldEvent::new("a", JsValue::String("x".to_string()));
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var saved = doc.saveAs("/tmp/out.pdf", { bCopy: true });
var imported = doc.importAnFDF("/tmp/in.fdf");
if (!doc.importAnXFDF("/tmp/in.xfdf")) { imported = false; }
if (!doc.importXFAData("/tmp/in.xfa")) { imported = false; }
if (!doc.importTextData("/tmp/in.txt")) { imported = false; }
var exported = doc.exportAsText("/tmp/out.txt");
doc.addWatermarkFromFile({ cDIPath: "/tmp/watermark.pdf" });
doc.addWatermarkFromText({ cText: "Draft" });
doc.importIcon({}, "/tmp/icon.png");
doc.extractPages(0, 1, "/tmp/extract.pdf");
doc.insertPages(0, "/tmp/insert.pdf", 0, 1, false);
doc.replacePages(0, "/tmp/replace.pdf", 1, false);
doc.importDataObject("data", "/tmp/data.bin");
doc.getIcon({ cName: "icon1" });
doc.getSound({ cName: "sound1" });
doc.importSound({ cName: "sound1" }, "/tmp/sound.wav");
doc.getTemplate();
app.openDoc("/tmp/other.pdf");
app.newDoc();
var contents = doc.getDataObjectContents("data");
app.browseForDoc({ bSave: false }, false);
app.openFDF("/tmp/in.fdf");
app.newFDF();
app.mailGetAddrs({ cTo: "a@b.test" });
app.loadPolicyFile("/tmp/policy.xml");
app.openDataObject("data");
event.value = [saved, imported, exported, contents === null].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("false,false,false,true"));
        let effects: Vec<(&str, Option<&str>)> = result
            .effects
            .iter()
            .map(|effect| (effect.kind.as_str(), effect.target.as_deref()))
            .collect();
        assert_eq!(
            effects,
            vec![
                ("saveAs", Some("/tmp/out.pdf")),
                ("importAnFDF", Some("/tmp/in.fdf")),
                ("importAnXFDF", Some("/tmp/in.xfdf")),
                ("importXFAData", Some("/tmp/in.xfa")),
                ("importTextData", Some("/tmp/in.txt")),
                ("exportAsText", Some("/tmp/out.txt")),
                ("addWatermarkFromFile", Some("/tmp/watermark.pdf")),
                ("importIcon", Some("/tmp/icon.png")),
                ("extractPages", Some("/tmp/extract.pdf")),
                ("insertPages", Some("/tmp/insert.pdf")),
                ("replacePages", Some("/tmp/replace.pdf")),
                ("importDataObject", Some("/tmp/data.bin")),
                ("getSound", Some("sound1")),
                ("importSound", Some("/tmp/sound.wav")),
                ("getTemplate", None),
                ("openDoc", Some("/tmp/other.pdf")),
                ("newDoc", None),
                ("getDataObjectContents", Some("data")),
                ("browseForDoc", None),
                ("openFDF", Some("/tmp/in.fdf")),
                ("newFDF", None),
                ("mailGetAddrs", Some("a@b.test")),
                ("loadPolicyFile", Some("/tmp/policy.xml")),
                ("openDataObject", Some("data")),
            ]
        );
    }

    #[test]
    fn doc_add_watermark_from_file_resolves_host_files() {
        use crate::HostFile;
        let event = FieldEvent::new("a", JsValue::String("x".to_string()))
            .with_page_count(2)
            .with_host_file(
                HostFile::new("/icons/logo.png", b"\x89PNG\r\n\x1a\n".to_vec())
                    .with_format("png"),
            )
            .with_host_file(
                HostFile::new("/docs/mark.pdf", b"%PDF-1.7\n".to_vec()).with_format("pdf"),
            );
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var first = doc.addWatermarkFromFile("/icons/logo.png");
var second = doc.addWatermarkFromFile({
  cDIPath: "/icons/logo.png", nStart: 1, nEnd: 1, bOnTop: false,
  nOpacity: 0.5, nRotation: 90, nScale: -1, nHorizValue: 5, bPercentage: true
});
var hidden = doc.addWatermarkFromFile({
  cDIPath: "/icons/logo.png", bOnScreen: false, bOnPrint: false
});
var pdf = doc.addWatermarkFromFile({ cDIPath: "/docs/mark.pdf", nSourcePage: 1 });
var fixed = doc.addWatermarkFromFile({
  cDIPath: "/icons/logo.png", bFixedPrint: true, bOnTop: false,
  bOnScreen: false, bOnPrint: true, nStart: 0, nEnd: 0
});
var badImagePage = doc.addWatermarkFromFile({ cDIPath: "/icons/logo.png", nSourcePage: 1 });
var badPdfPage = doc.addWatermarkFromFile({ cDIPath: "/docs/mark.pdf", nSourcePage: -1 });
var missing = doc.addWatermarkFromFile("/tmp/missing.pdf");
event.value = [first, second, hidden, pdf, fixed, badImagePage, badPdfPage, missing].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("true,true,true,true,true,false,false,false")
        );
        assert_eq!(result.image_watermarks.len(), 5);
        assert_eq!(result.image_watermarks[0].path, "/icons/logo.png");
        assert!(result.image_watermarks[0].on_top);
        assert!(!result.image_watermarks[0].fixed_print);
        assert_eq!(result.image_watermarks[1].start, Some(1));
        assert_eq!(result.image_watermarks[1].rotation, 90.0);
        assert_eq!(result.image_watermarks[1].opacity, 0.5);
        assert_eq!(result.image_watermarks[1].scale, -1.0);
        assert_eq!(result.image_watermarks[1].horiz_offset, 5.0);
        assert!(result.image_watermarks[1].percentage);
        assert!(result.image_watermarks[0].on_screen && result.image_watermarks[0].on_print);
        assert!(!result.image_watermarks[2].on_screen);
        assert!(!result.image_watermarks[2].on_print);
        assert_eq!(result.image_watermarks[3].path, "/docs/mark.pdf");
        assert_eq!(result.image_watermarks[3].source_page, 1);
        assert_eq!(result.image_watermarks[0].source_page, 0);
        let fixed = &result.image_watermarks[4];
        assert_eq!(fixed.path, "/icons/logo.png");
        assert!(fixed.fixed_print);
        assert!(!fixed.on_top);
        assert!(!fixed.on_screen);
        assert!(fixed.on_print);
        assert_eq!(fixed.start, Some(0));
        assert_eq!(fixed.end, Some(0));
        assert!(result.effects.iter().any(|effect| {
            effect.kind == "addWatermarkFromFile"
                && effect.target.as_deref() == Some("/tmp/missing.pdf")
                && effect.detail.is_none()
        }));
    }

    #[test]
    fn doc_add_watermark_from_text_records_edit_and_validates() {
        let event =
            FieldEvent::new("a", JsValue::String("x".to_string())).with_page_count(3);
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var first = doc.addWatermarkFromText({
  cText: "Draft", nFontSize: 48, nOpacity: 0.25, nRotation: 45,
  nHorizAlign: app.constants.align.center, nVertAlign: app.constants.align.center
});
var second = doc.addWatermarkFromText({
  cText: "Top", nStart: 1, nEnd: 2, bOnTop: false,
  aColor: [0, 1, 1, 0], nHorizValue: 10, nVertValue: -20, bPercentage: true
});
var third = doc.addWatermarkFromText("Plain");
var hidden = doc.addWatermarkFromText({ cText: "ScreenOnly", bOnPrint: false });
var fixed = doc.addWatermarkFromText({
  cText: "Fixed", bFixedPrint: true, bOnTop: false,
  bOnScreen: true, bOnPrint: false
});
var badRange = doc.addWatermarkFromText({ cText: "X", nStart: 3 });
event.value = [first, second, third, hidden, fixed, badRange].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("true,true,true,true,true,false")
        );
        assert_eq!(result.watermarks.len(), 5);
        let first = &result.watermarks[0];
        assert!(!first.fixed_print);
        assert_eq!(first.text, "Draft");
        assert_eq!(first.font_size, 48.0);
        assert_eq!(first.opacity, 0.25);
        assert_eq!(first.rotation, 45.0);
        assert!(first.on_top);
        assert_eq!(first.start, None);
        assert_eq!(first.end, None);
        let second = &result.watermarks[1];
        assert_eq!(second.text, "Top");
        assert!(!second.on_top);
        assert_eq!(second.start, Some(1));
        assert_eq!(second.end, Some(2));
        assert_eq!(second.color, [1.0, 0.0, 0.0]);
        assert_eq!(second.horiz_offset, 10.0);
        assert_eq!(second.vert_offset, -20.0);
        assert!(second.percentage);
        let third = &result.watermarks[2];
        assert_eq!(third.text, "Plain");
        let hidden = &result.watermarks[3];
        assert_eq!(hidden.text, "ScreenOnly");
        assert!(hidden.on_screen);
        assert!(!hidden.on_print);
        assert!(first.on_screen && first.on_print);
        let fixed = &result.watermarks[4];
        assert_eq!(fixed.text, "Fixed");
        assert!(fixed.fixed_print);
        assert!(!fixed.on_top);
        assert!(fixed.on_screen);
        assert!(!fixed.on_print);
        assert_eq!(third.font_size, 24.0);
        assert_eq!(third.color, [0.0, 0.0, 0.0]);
        assert!(!result
            .effects
            .iter()
            .any(|effect| effect.kind == "addWatermarkFromText"));
    }

    #[test]
    fn data_object_and_ui_methods_record_explicit_effects() {
        let event = FieldEvent::new("a", JsValue::String("x".to_string()));
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var created = app.createDataObject("payload");
var exported = doc.exportDataObject({ cName: "payload", cPath: "/tmp/payload.bin" });
var deleted = doc.deleteDataObject("payload");
doc.refresh();
doc.bringToFront();
doc.bringToBack();
doc.setTimeOuts(false);
event.value = [created, exported, deleted, doc.getLegalWarnings().length].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("false,false,false,0"));
        let effects: Vec<(&str, Option<&str>, Option<&str>)> = result
            .effects
            .iter()
            .map(|effect| {
                (
                    effect.kind.as_str(),
                    effect.target.as_deref(),
                    effect.detail.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            effects,
            vec![
                ("createDataObject", Some("payload"), None),
                ("exportDataObject", Some("/tmp/payload.bin"), Some("payload")),
                ("deleteDataObject", Some("payload"), None),
                ("refresh", None, None),
                ("bringToFront", None, None),
                ("bringToBack", None, None),
                ("setTimeOuts", None, Some("off")),
            ]
        );
    }

    #[test]
    fn acrobat_globals_constants_color_and_global_doc_scope() {
        let event = FieldEvent::new("a", JsValue::String("x".to_string())).with_page_count(2);
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var converted = color.convert(["CMYK", 0, 0, 1, 0], "RGB");
var convertedRed = ColorConvert(["RGB", 1, 0, 0], "G");
var values = [
  trans.dissolve, style.ch, border.s, cursor.hidden, highlight.p,
  position.overlay, scaleHow.anamorphic, scaleWhen.tooSmall, zoomtype.fitP,
  color.dkGray[1], color.ltGray[1], ADBE.Reader_Value_Asked,
  converted.join(":"), Number(convertedRed[1]).toFixed(1),
  ColorEqual(["RGB", 1, 0, 0], ["RGB", 1, 0, 0]),
  color.equal(["RGB", 0.5, 0.5, 0.5], ["G", 0.5]),
  app.constants.align.center, app.focusRect, app.fromPDFConverters.length,
  app.monitors.length, app.printColorProfiles.length, app.printerNames.length,
  app.openInPlace, app.runtimeHighlight, app.fs.cursor, app.fs.transitions.length,
  app.thermometer.duration, app.toolbar, app.toolbarHorizontal, app.toolbarVertical,
  GlobalConstants.IDS_AM,
  getField("a").value, getFieldNames().join("|"), getNthFieldName(0),
  numFields, numPages, doc.getField("a").value,
  doc.docID.join("-"), doc.metadata, doc.dynamicXFAForm, doc.numTemplates,
  doc.selectedAnnots.length, doc.securityHandler === null, doc.permStatusReady,
  doc.zoom, doc.zoomType, doc.XFAForeground, doc.pageWindowRect.join(":")
].join(",");
event.value = values;
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("Dissolve,check,solid,1,push,6,1,3,FitPage,0.25,0.75,true,RGB:1:1:0,0.3,true,true,1,true,0,0,0,0,false,false,1,18,100,false,false,false,am,x,a,a,1,2,x,-,,false,0,0,true,true,100,NoVary,false,0:0:0:0")
        );
    }

    #[test]
    fn missing_acrobat_doc_and_app_methods_record_explicit_effects() {
        let event = FieldEvent::new("a", JsValue::String("x".to_string()));
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var trusted = app.trustedFunction(function () { return 7; });
var values = [
  typeof doc.addAnnot, doc.addAnnot(),
  typeof doc.addIcon, doc.addIcon("icon"),
  typeof doc.addLink, doc.addLink(),
  typeof doc.addRecipientListCryptFilter, doc.addRecipientListCryptFilter(),
  typeof doc.addRequirement, doc.addRequirement(),
  typeof doc.addScript, doc.addScript("x", true),
  typeof doc.addThumbnails, doc.addThumbnails(),
  typeof doc.colorConvertPage, doc.colorConvertPage(),
  typeof doc.createDataObject, doc.createDataObject("d"),
  typeof doc.createTemplate, doc.createTemplate({ cName: "t" }),
  typeof doc.deleteSound, doc.deleteSound("s"),
  typeof doc.embedDocAsDataObject, doc.embedDocAsDataObject({ cName: "e" }),
  typeof doc.embedOutputIntent, doc.embedOutputIntent({ cName: "o" }),
  typeof doc.encryptForRecipients, doc.encryptForRecipients(),
  typeof doc.encryptUsingPolicy, doc.encryptUsingPolicy(),
  typeof doc.exportXFAData, doc.exportXFAData("/tmp/x.xml"),
  typeof doc.flattenPages, doc.flattenPages(0, 1),
  typeof doc.getAnnot, (function () { try { return doc.getAnnot(0, 0); } catch (error) { return "error"; } })(),
  typeof doc.getAnnot3D, doc.getAnnot3D(0, 0),
  typeof doc.getAnnots3D, doc.getAnnots3D(0).length,
  typeof doc.getColorConvertAction, doc.getColorConvertAction(),
  typeof doc.getDataObject, doc.getDataObject("d"),
  typeof doc.getLinks, (function () { try { return doc.getLinks().length; } catch (error) { return "error"; } })(),
  typeof doc.getNthTemplate, doc.getNthTemplate(0),
  typeof doc.getOCGOrder, (function () { try { return doc.getOCGOrder().length; } catch (error) { return "error"; } })(),
  typeof doc.getPageTransition, doc.getPageTransition(0)[0],
  typeof doc.removeDataObject, doc.removeDataObject("d"),
  typeof doc.removeIcon, doc.removeIcon("i"),
  typeof doc.removeLinks, (function () { try { return doc.removeLinks(); } catch (error) { return "error"; } })(),
  typeof doc.removeRequirement, doc.removeRequirement(),
  typeof doc.removeScript, doc.removeScript(),
  typeof doc.removeTemplate, doc.removeTemplate("t"),
  typeof doc.removeThumbnails, doc.removeThumbnails(),
  typeof doc.removeWeblinks, (function () { try { return doc.removeWeblinks(); } catch (error) { return "error"; } })(),
  typeof doc.scroll, doc.scroll(1, 2),
  typeof doc.selectPageNthWord, doc.selectPageNthWord(0, 0, true),
  typeof doc.setAction, doc.setAction("Mouse Up", "x"),
  typeof doc.setDataObjectContents, doc.setDataObjectContents("d", "abc"),
  typeof doc.setOCGOrder, (function () { try { return doc.setOCGOrder([]); } catch (error) { return "error"; } })(),
  typeof doc.setPageAction, doc.setPageAction(0, "Open", "x"),
  typeof doc.setPageLabels, doc.setPageLabels(0, ["p"]),
  typeof doc.setPageRotations, doc.setPageRotations(0, 1, 90),
  typeof doc.setPageTabOrder, doc.setPageTabOrder(0),
  typeof doc.setPageTransitions, doc.setPageTransitions(99, 99, [0, "Replace", 0]),
  typeof doc.spawnPageFromTemplate, doc.spawnPageFromTemplate("t"),
  typeof doc.syncAnnotScan, doc.syncAnnotScan(),
  typeof app.addMenuItem, app.addMenuItem({ cName: "m" }),
  typeof app.addSubMenu, app.addSubMenu({ cName: "s" }),
  typeof app.addToolButton, app.addToolButton({ cName: "b" }),
  typeof app.removeToolButton, app.removeToolButton({ cName: "b" }),
  typeof app.hideMenuItem, app.hideMenuItem("m"),
  typeof app.hideToolbarButton, app.hideToolbarButton("b"),
  typeof app.listMenuItems, app.listMenuItems().length,
  typeof app.listToolbarButtons, app.listToolbarButtons().length,
  typeof app.beginPriv, app.beginPriv() === undefined,
  typeof app.endPriv, app.endPriv() === undefined,
  typeof app.execDialog, app.execDialog({}) === null,
  typeof app.goBack, app.goBack(),
  typeof app.goForward, app.goForward(),
  typeof app.newCollection, app.newCollection(),
  typeof app.popUpMenu, app.popUpMenu(),
  typeof app.popUpMenuEx, app.popUpMenuEx(),
  typeof app.trustedFunction, trusted()
].join(",");
event.value = values;
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        let value = result.value_string().unwrap();
        let parts: Vec<&str> = value.split(',').collect();
        for chunk in parts.chunks(2) {
            assert_eq!(chunk.len(), 2);
            if chunk[0] != "function" {
                panic!("missing function in {:?}", chunk);
            }
        }
        let kinds: Vec<&str> = result.effects.iter().map(|effect| effect.kind.as_str()).collect();
        for expected in [
            "exportXFAData",
            "removeDataObject",
            "setDataObjectContents",
            "addMenuItem",
            "addToolButton",
            "execDialog",
        ] {
            assert!(kinds.contains(&expected), "missing effect {expected}");
        }
        let menu_effect = result.effects.iter().find(|effect| effect.kind == "addMenuItem").unwrap();
        assert_eq!(menu_effect.target.as_deref(), Some("m"));
    }

    #[test]
    fn button_import_icon_records_an_unsupported_effect() {
        use crate::{FieldEntry, FieldKind};
        let event = FieldEvent::new("button", JsValue::String("Off".to_string()));
        let fields = [
            FieldEntry::new("button", JsValue::String("Off".to_string()))
                .with_kind(FieldKind::Button),
        ];
        let script = r#"
var button = getField("button");
button.buttonImportIcon("/icons/logo.png", 1);
button.buttonImportIcon();
event.value = "ok";
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("ok"));
        assert!(result.mutations.is_empty());
        let effects: Vec<(&str, Option<&str>, Option<&str>)> = result
            .effects
            .iter()
            .map(|effect| {
                (
                    effect.kind.as_str(),
                    effect.target.as_deref(),
                    effect.detail.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            effects,
            vec![
                (
                    "buttonImportIcon",
                    Some("/icons/logo.png"),
                    Some("unsupported")
                ),
                ("buttonImportIcon", None, Some("unsupported")),
            ]
        );
    }

    #[test]
    fn document_metadata_effects_helpers_and_dirty_state() {
        use crate::DocumentMeta;
        let meta = DocumentMeta {
            title: "Doc Title".to_string(),
            author: "Alice".to_string(),
            subject: "Subject".to_string(),
            keywords: "one, two".to_string(),
            creator: "Writer".to_string(),
            producer: "Producer".to_string(),
            creation_date: "D:20260101000000Z".to_string(),
            modification_date: "D:20260102000000Z".to_string(),
            file_name: "doc.pdf".to_string(),
            file_size: 2048.0,
            url: "https://example.test/doc.pdf".to_string(),
            path: "/doc".to_string(),
            dirty: false,
            page_labels: vec!["intro".to_string(), "2".to_string()],
            page_rotations: vec![90, 0],
            page_media_boxes: vec![[0.0, 792.0, 612.0, 0.0]],
            page_crop_boxes: vec![[0.0, 792.0, 600.0, 0.0]],
            page_transitions: vec![(-1.0, "Replace".to_string(), 0.0)],
            icons: Vec::new(),
        };
        let event = FieldEvent::new("a", JsValue::String("x".to_string()))
            .with_document(meta)
            .with_page_count(2);
        let fields = [crate::FieldEntry::new(
            "a",
            JsValue::String("x".to_string()),
        )];
        let script = r#"
var info = [doc.title, doc.author, doc.subject, doc.keywords, doc.creator,
  doc.producer, doc.creationDate, doc.modDate, doc.documentFileName, doc.filesize,
  doc.URL, doc.path, doc.info.title, doc.info.authors.join(","), doc.dirty,
  doc.getPageLabel(0), doc.getPageLabel({ nPage: 1 }), doc.getPageLabel(9),
  doc.getPageRotation(0), doc.getPageRotation({ nPage: 1 }), doc.getPageRotation(9),
  doc.getPageBox("Media", 0).join(","), doc.getPageBox({ cBox: "Trim", nPage: 0 }).join(","),
  doc.getPageBox("Media", 9),
  doc.getPageBoxes("Media", 0, 1).map(function (b) { return b ? b.join(":") : "null"; }).join(";"),
  doc.getPageBoxes({ cBox: "Crop", nStart: 0, nEnd: 9 }).map(function (b) {
    return b ? b.join(":") : "null"; }).join(";"),
  doc.getPageBoxes("Media", 2, 3).length].join("|");
app.launchURL("https://example.test/go", true);
app.execMenuItem("SaveAs");
app.beep(1);
doc.submitForm({ cURL: "https://example.test/submit", cSubmitAs: "HTML" });
doc.mailDoc({ cTo: "a@b.test", cSubject: "Subject" });
doc.print({ bUI: false });
var timer = app.setTimeOut("x=1", 10);
var helpers = [util.MILLISECONDS_IN_DAY, util.MILLISECONDS_IN_WEEK,
  util.stringFromStream([72, 105]),
  util.spansToXML([{ text: "a" }, "b"]),
  util.xmlToSpans("<p>x</p>")[0].text,
  color.red.join(","), typeof console.println].join(",");
getField("a").value = "changed";
doc.calculateNow();
event.value = info + "||" + helpers + "||" + doc.dirty + ":" + timer;
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("Doc Title|Alice|Subject|one, two|Writer|Producer|D:20260101000000Z|D:20260102000000Z|doc.pdf|2048|https://example.test/doc.pdf|/doc|Doc Title|Alice|false|intro|2||90|0||0,792,612,0|0,792,600,0||0:792:612:0;null|0:792:600:0;null|0||86400000,604800000,Hi,ab,<p>x</p>,RGB,1,0,0,function||true:1")
        );
        assert!(result.calculate_now);
        assert_eq!(result.update_string("a").as_deref(), Some("changed"));
        let effects: Vec<(&str, Option<&str>, Option<&str>)> = result
            .effects
            .iter()
            .map(|effect| {
                (
                    effect.kind.as_str(),
                    effect.target.as_deref(),
                    effect.detail.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            effects,
            vec![
                (
                    "launchURL",
                    Some("https://example.test/go"),
                    Some("newWindow")
                ),
                ("menuItem", Some("SaveAs"), None),
                ("beep", Some("1"), None),
                (
                    "submitForm",
                    Some("https://example.test/submit"),
                    Some("HTML"),
                ),
                ("mailDoc", Some("a@b.test"), Some("Subject")),
                ("print", None, Some("silent")),
                ("timer", Some("x=1"), Some("timeout")),
            ]
        );
    }

    #[test]
    fn provider_errors_surface_typed_timeout_runtime_and_memory_kinds() {
        let event = FieldEvent::new("loop", JsValue::Null);
        let mut provider = QjsProvider::with_limits(QjsLimits {
            timeout: Duration::from_millis(30),
            ..QjsLimits::default()
        })
        .unwrap();
        let error = crate::run_action(
            &mut provider,
            ActionKind::Calculate,
            &event,
            "while (true) {}",
            &[],
        )
        .unwrap_err();
        assert_eq!(error, JsError::Timeout);
        assert_eq!(error.kind(), "timeout");
        assert!(error.to_string().contains("timed out"));
        assert_eq!(
            provider
                .eval(&JsRequest {
                    code: "1 + 1;",
                    action: ActionKind::Calculate,
                    field_name: "loop",
                })
                .unwrap(),
            JsValue::Number(2.0)
        );

        let error = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            "throw 'boom';",
            &[],
        )
        .unwrap_err();
        assert_eq!(error, JsError::Runtime("boom".to_string()));
        assert_eq!(error.kind(), "runtime");

        let mut limited = QjsProvider::with_limits(QjsLimits {
            memory_bytes: 4 * 1024 * 1024,
            timeout: Duration::from_secs(5),
            ..QjsLimits::default()
        })
        .unwrap();
        let error = crate::run_action(
            &mut limited,
            ActionKind::Calculate,
            &event,
            "var values = []; while (true) { values.push(new Array(65536).join('x')); }",
            &[],
        )
        .unwrap_err();
        assert!(
            matches!(
                error,
                JsError::MemoryLimit | JsError::Timeout | JsError::Runtime(_)
            ),
            "{error:?}"
        );
    }

    #[test]
    fn field_display_flags_aliases_rotation_and_widget_delegates() {
        use crate::{FieldEntry, FieldWidget};
        let event = FieldEvent::new("total", JsValue::Null);
        let fields = [FieldEntry::new("note", JsValue::String("x".to_string()))
            .with_max_len(5)
            .with_flags(1 << 25)
            .with_annotation_flags(4)
            .with_widgets(vec![FieldWidget::new()
                .with_page(Some(0))
                .with_rect([10.0, 20.0, 30.0, 40.0])])];
        let script = r#"
var note = getField("note");
var widget = note.getWidget(0);
var initial = [note.display, note.hidden, note.print, note.charLimit, note.maxLength,
  note.rotation, widget.viewRect.join(":"), note.radiosInUnison, note.commitOnSelChange].join(",");
note.display = display.hidden;
var hidden = [note.display, note.hidden, note.print].join(",");
note.display = display.noPrint;
var noPrint = [note.display, note.hidden, note.print].join(",");
note.display = display.noView;
var noView = [note.display, note.hidden, note.print].join(",");
note.hidden = true;
var hiddenAgain = [note.display, note.hidden, note.print].join(",");
note.print = true;
var printable = [note.display, note.hidden, note.print].join(",");
note.display = display.visible;
note.maxLength = 7;
note.rotation = 450;
note.bgColor = ["RGB", 0.1, 0.2, 0.3];
note.fgColor = ["G", 0.4];
note.radiosInUnison = true;
note.commitOnSelChange = true;
note.userName = "Friendly";
note.submitName = "friendly_name";
widget.print = false;
var afterWidget = [note.display, widget.display, widget.hidden, note.print].join(",");
widget.readonly = true;
widget.required = true;
widget.bgColor = ["G", 0.5];
widget.fgColor = ["RGB", 1, 0, 0];
widget.setFocus();
event.value = [initial, hidden, noPrint, noView, hiddenAgain, printable,
  note.maxLength, note.rotation, widget.viewRect.join(":"), widget.readonly,
  widget.required, afterWidget, note.bgColor.join(":"), note.fgColor.join(":"),
  widget.bgColor.join(":"), widget.fgColor.join(":")].join("|");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("0,false,true,5,5,0,10:20:30:40,true,false|1,true,false|2,false,false|3,true,true|1,true,false|3,true,true|7|90|10:20:30:40|true|true|0,2,false,true|0.1:0.2:0.3|0.4|0.5|1:0:0")
        );
        let mutation = result.mutations.iter().find(|m| m.name == "note").unwrap();
        assert_eq!(mutation.annotation_flags, Some(4));
        assert_eq!(mutation.widgets[0].annotation_flags, Some(0));
        assert_eq!(mutation.flags, Some((1 << 25) | (1 << 26) | 3));
        assert_eq!(mutation.max_len, Some(7));
        assert_eq!(mutation.fill_color, Some(vec![0.1, 0.2, 0.3]));
        assert_eq!(mutation.text_color, Some(vec![0.4]));
        assert_eq!(mutation.user_name.as_deref(), Some("Friendly"));
        assert_eq!(mutation.submit_name.as_deref(), Some("friendly_name"));
        assert_eq!(mutation.widgets[0].rotation, Some(90));
        assert_eq!(mutation.widgets[0].background, Some(vec![0.5]));
        assert_eq!(mutation.widgets[0].color, Some(vec![1.0, 0.0, 0.0]));
        assert!(result
            .effects
            .iter()
            .any(|effect| effect.kind == "focus" && effect.target.as_deref() == Some("note")));
    }

    #[test]
    fn doc_page_words_ocgs_app_constants_and_explicit_unsupported() {
        use crate::{OcgInfo, PageText, PageWord};
        let event = FieldEvent::new("out", JsValue::Null)
            .with_page_text(vec![PageText {
                words: vec![
                    PageWord {
                        text: "Hello".to_string(),
                        quads: vec![[1.0, 2.0, 3.0, 2.0, 1.0, 4.0, 3.0, 4.0]],
                    },
                    PageWord {
                        text: "world".to_string(),
                        quads: vec![[5.0, 6.0, 7.0, 6.0, 5.0, 8.0, 7.0, 8.0]],
                    },
                ],
            }])
            .with_ocgs(vec![
                OcgInfo {
                    name: "Layer A".to_string(),
                    state: true,
                },
                OcgInfo {
                    name: "Layer B".to_string(),
                    state: false,
                },
            ]);
        let script = r#"
var before = [doc.getPageNumWords(0), doc.getPageNthWord(0, 0),
  doc.getPageNthWord(0, 1), doc.getPageNthWord(0, 2),
  doc.getPageNthWordQuads(0, 0).length,
  doc.getPageNthWordQuads(0, 0)[0].join(":"),
  doc.getPageNthWordQuads(0, 9).length].join(",");
var ocgs = doc.getOCGs();
var ocgText = ocgs.map(function (o) { return o.name + "=" + o.state; }).join(",");
var byName = doc.getOCGByName("Layer B");
var beforeState = byName.state;
byName.state = true;
var afterState = byName.state;
var missing = doc.getOCGByName("Nope") === null;
var unsupported = [];
["extractPages", "insertPages", "replacePages"].forEach(function (name) {
  try { doc[name](); } catch (e) { unsupported.push(e.message); }
});
var unsupportedOk = unsupported.length === 0;
var appChecks = [app.plugins.length, app.numPlugins, app.getNthPlugInName(0) === null,
  app.viewerVariation, app.activeDocs.length === 1, app.activeDocs[0] === doc,
  display.hidden, display.noPrint, display.noView, font.Helv].join(",");
doc.mailForm({ cTo: "a@b.test", cSubject: "Sub" });
doc.print({ bUI: false, nStart: 1, nEnd: 2 });
doc.submitForm({ cURL: "https://example.invalid/f", cSubmitAs: "XFDF" });
doc.mailDoc({ cTo: "c@d.test", cSubject: "Hi" });
doc.closeDoc();
doc.gotoNamedDest("Here");
doc.calculate = false;
var calc = app.calculate;
app.calculate = true;
event.value = [before, ocgText, byName.name, beforeState, afterState, missing,
  unsupportedOk, appChecks, calc, doc.calculate].join("|");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &[],
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("2,Hello,world,,1,1:2:3:2:1:4:3:4,0|Layer A=true,Layer B=false|Layer B|false|true|true|true|0,0,true,Full,true,true,1,2,3,Helvetica|false|true")
        );
        assert_eq!(
            result.ocg_mutations,
            vec![crate::OcgStateMutation {
                name: "Layer B".to_string(),
                state: true,
            }]
        );
        assert!(result.effects.iter().any(|effect| {
            effect.kind == "mailForm"
                && effect.target.as_deref() == Some("a@b.test")
                && effect.detail.as_deref() == Some("Sub")
        }));
        assert!(result.effects.iter().any(|effect| {
            effect.kind == "gotoNamedDest" && effect.target.as_deref() == Some("Here")
        }));
        assert!(result.effects.iter().any(|effect| {
            effect.kind == "print" && effect.detail.as_deref() == Some("silent")
        }));
        assert!(result.effects.iter().any(|effect| {
            effect.kind == "submitForm"
                && effect.target.as_deref() == Some("https://example.invalid/f")
                && effect.detail.as_deref() == Some("XFDF")
        }));
        assert!(result.effects.iter().any(|effect| {
            effect.kind == "mailDoc"
                && effect.target.as_deref() == Some("c@d.test")
                && effect.detail.as_deref() == Some("Hi")
        }));
        assert!(result.effects.iter().any(|effect| effect.kind == "closeDoc"));
    }

    #[test]
    fn field_signature_info_exposes_signature_dictionary_metadata() {
        use crate::{FieldEntry, FieldKind, SignatureInfo};
        let event = FieldEvent::new("sig", JsValue::String(String::new()));
        let entry = FieldEntry::new("sig", JsValue::String(String::new()))
            .with_kind(FieldKind::Signature)
            .with_signature(SignatureInfo {
                signed: true,
                filter: Some("Adobe.PPKLite".to_string()),
                sub_filter: Some("adbe.pkcs7.detached".to_string()),
                signer_name: Some("Alice".to_string()),
                signing_time: Some("D:20261226010203Z".to_string()),
                reason: Some("Approved".to_string()),
                location: Some("Hangzhou".to_string()),
                contact_info: Some("alice@example.com".to_string()),
                byte_range: vec![0, 100, 200, 50],
                contents_len: 512,
            });
        let script = r#"
var field = getField("sig");
var info = field.signatureInfo();
var modifications = field.signatureGetModifications();
var seed = field.signatureGetSeedValue();
field.signatureSetSeedValue({ cFilter: "Adobe.PPKLite" });
field.signatureSign({ cReason: "Signed" });
var validated = field.signatureValidate();
event.value = [info.signed, info.status, info.filter, info.subFilter, info.signer,
  info.reason, info.location, info.contactInfo, info.byteRange.join(":"),
  info.contentsLength, modifications.length, seed === null, validated].join("|");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &[entry],
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("true|unknown|Adobe.PPKLite|adbe.pkcs7.detached|Alice|Approved|Hangzhou|alice@example.com|0:100:200:50|512|0|true|true")
        );
        assert!(result.effects.iter().any(|effect| {
            effect.kind == "signatureSetSeedValue" && effect.target.as_deref() == Some("sig")
        }));
        assert!(result.effects.iter().any(|effect| {
            effect.kind == "signatureSign" && effect.detail.as_deref() == Some("Signed")
        }));
        assert!(result.effects.iter().any(|effect| {
            effect.kind == "signatureValidate" && effect.target.as_deref() == Some("sig")
        }));
    }

    #[test]
    fn doc_get_annots_returns_page_filtered_metadata() {
        use crate::AnnotInfo;
        let event = FieldEvent::new("out", JsValue::Null).with_annotations(vec![
            AnnotInfo {
                page: 0,
                id: Some((7, 0)),
                subtype: "Highlight".to_string(),
                rect: Some([10.0, 20.0, 30.0, 40.0]),
                contents: Some("Note".to_string()),
                author: Some("Ann".to_string()),
                subject: Some("Initial".to_string()),
                name: Some("n1".to_string()),
                opacity: Some(0.8),
                flags: 2 | 4 | 64,
                has_appearance: true,
                color: Some([0.5, 0.25, 1.0]),
                fill_color: Some([0.1, 0.2, 0.3]),
                uri: None,
                border_width: Some(1.5),
                border_style: Some("dashed".to_string()),
                border_dash: vec![3.0, 1.0],
                border_radii: Some([4.0, 2.0]),
                modification_date: Some("D:20261226".to_string()),
                quad_points: vec![[1.0, 2.0], [3.0, 4.0]],
            },
            AnnotInfo {
                page: 1,
                subtype: "Link".to_string(),
                uri: Some("https://example.invalid".to_string()),
                flags: 0,
                ..AnnotInfo::default()
            },
        ]);
        let script = r#"
var all = doc.getAnnots();
var page0 = doc.getAnnots({ nPage: 0 });
var page1 = doc.getAnnots(1);
var first = all[0];
var looked = doc.getAnnot(0, "n1");
var lookedBefore = looked.contents;
first.setProps({ contents: "Edited", color: [0, 0.5, 1], flags: 2 });
first.setProps({ print: true, noView: true, author: "Bob", name: "n2", subject: "Sub", opacity: 0.4, borderWidth: 2.5, borderStyle: "s", fillColor: [0.9, 0.8, 0.7] });
var renamed = doc.getAnnot(0, "n2");
var missing = "none";
try { doc.getAnnot(0, "n1"); } catch (error) { missing = /Object no longer exists/.test(String(error.message || error)) ? "err" : "other"; }
var arity = "none";
try { doc.getAnnot(0); } catch (error) { arity = /Incorrect number of parameters/.test(String(error.message || error)) ? "arity" : "other"; }
var pageLinks = doc.getLinks(1);
var allLinks = doc.getLinks();
event.value = [
  all.length, first.type, first.rect.join(":"), first.contents, first.author,
  first.hidden, first.print, first.readOnly, first.hasAppearance,
  first.color.join(","), first.borderStyle, first.borderWidth,
  first.borderRadii.join(":"), first.quadPoints.length,
  page0.length, page1.length, page1[0].uri, page1[0].hidden,
  first.getProps().contents, first.id.join(":"), first.author, first.name,
  first.borderWidth, first.borderStyle, first.subject, first.opacity,
  first.fillColor.join(","), first.locked, first.noZoom, first.noRotate,
  first.toggleNoView, first.lockedContents,
  lookedBefore, renamed.contents, missing, arity,
  pageLinks.length, pageLinks[0].uri, allLinks.length
].join("|");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &[],
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("2|Highlight|10:20:30:40|Edited|Bob|true|true|false|true|0,0.5,1|solid|2.5|4:2|2|1|1|https://example.invalid|false|Edited|7:0|Bob|n2|2.5|solid|Sub|0.4|0.9,0.8,0.7|false|false|false|false|false|Note|Edited|err|arity|1|https://example.invalid|1")
        );
        let edit = result.annotation_edits.first().expect("annotation edit");
        assert_eq!(edit.page, 0);
        assert_eq!(edit.id, Some((7, 0)));
        assert_eq!(edit.contents.as_deref(), Some("Edited"));
        assert_eq!(edit.color, Some([0.0, 0.5, 1.0]));
        assert_eq!(edit.flags, Some(2));
        let flag_edit = result.annotation_edits.last().expect("flag annotation edit");
        assert_eq!(flag_edit.flags, Some(2 | 4 | 32));
        assert_eq!(flag_edit.author.as_deref(), Some("Bob"));
        assert_eq!(flag_edit.name.as_deref(), Some("n2"));
        assert_eq!(flag_edit.border_width, Some(2.5));
        assert_eq!(flag_edit.border_style.as_deref(), Some("solid"));
        assert_eq!(flag_edit.subject.as_deref(), Some("Sub"));
        assert_eq!(flag_edit.opacity, Some(0.4));
        assert_eq!(flag_edit.fill_color, Some([0.9, 0.8, 0.7]));
    }

    #[test]
    fn doc_add_annot_and_link_record_create_edits() {
        let event = FieldEvent::new("out", JsValue::Null).with_page_count(2);
        let script = r#"
var created = doc.addAnnot({
  page: 0, type: "Highlight", rect: [10, 20, 30, 40],
  quadPoints: [10, 40, 30, 40, 10, 20, 30, 20],
  author: "Ann", contents: "Note", name: "n1", subject: "Sub", opacity: 0.5,
  strokeColor: ["RGB", 1, 0, 0], borderWidth: 2, borderStyle: "dashed", flags: 4
});
var linked = doc.addLink({ page: 1, rect: [0, 0, 10, 10], URL: "https://example.invalid" });
var positional = doc.addLink(1, [20, 20, 30, 30], "https://example.invalid/2");
var line = doc.addAnnot({ page: 0, type: "Line", rect: [0, 0, 10, 10],
  line: [1, 2, 3, 4], lineEndings: ["OpenArrow", "None"] });
var ink = doc.addAnnot({ page: 0, type: "Ink", rect: [0, 0, 10, 10],
  inkList: [[[1, 2], [3, 4]]] });
var bad = doc.addAnnot({ page: 0, type: "Highlight", rect: [0, 0, 0] });
var visible = doc.getAnnot(0, "n1");
var pageLinks = doc.getLinks(1);
event.value = [created, linked, positional, line, ink, bad, visible.contents,
  pageLinks.length].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &[],
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("true,true,true,true,true,false,Note,2")
        );
        let creates: Vec<&crate::NewAnnotationEdit> = result
            .annotation_edits
            .iter()
            .filter_map(|edit| edit.create.as_ref())
            .collect();
        assert_eq!(creates.len(), 5);
        assert_eq!(creates[0].page, 0);
        assert_eq!(creates[0].subtype, "Highlight");
        assert_eq!(creates[0].rect, [10.0, 20.0, 30.0, 40.0]);
        assert_eq!(creates[0].rects, vec![[10.0, 20.0, 30.0, 40.0]]);
        assert_eq!(creates[0].color, Some([1.0, 0.0, 0.0]));
        assert_eq!(creates[0].opacity, Some(0.5));
        assert_eq!(creates[0].border_width, Some(2.0));
        assert_eq!(creates[0].border_style.as_deref(), Some("dashed"));
        assert_eq!(creates[0].flags, Some(4));
        assert_eq!(creates[0].contents.as_deref(), Some("Note"));
        assert_eq!(creates[0].author.as_deref(), Some("Ann"));
        assert_eq!(creates[0].name.as_deref(), Some("n1"));
        assert_eq!(creates[0].subject.as_deref(), Some("Sub"));
        assert_eq!(creates[1].subtype, "Link");
        assert_eq!(creates[1].page, 1);
        assert_eq!(creates[1].uri.as_deref(), Some("https://example.invalid"));
        assert_eq!(creates[2].subtype, "Link");
        assert_eq!(creates[2].rect, [20.0, 20.0, 30.0, 30.0]);
        assert_eq!(creates[2].uri.as_deref(), Some("https://example.invalid/2"));
        assert_eq!(creates[3].subtype, "Line");
        assert_eq!(creates[3].line, Some([1.0, 2.0, 3.0, 4.0]));
        assert_eq!(
            creates[3].line_endings.as_ref().map(|ending| ending.clone()),
            Some(["OpenArrow".to_string(), "None".to_string()])
        );
        assert_eq!(creates[4].subtype, "Ink");
        assert_eq!(creates[4].strokes, vec![vec![[1.0, 2.0], [3.0, 4.0]]]);
    }

    #[test]
    fn doc_add_and_remove_scripts_record_document_script_edits() {
        let event = FieldEvent::new("a", JsValue::String("x".to_string()));
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
doc.addScript("My Code", "app.beep(0);");
doc.addScript("Other", "app.alert(1);");
doc.addScript("My Code", "app.beep(1);");
doc.removeScript("Other");
doc.removeScript("");
event.value = "ok";
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("ok"));
        assert_eq!(
            result.document_scripts,
            vec![
                crate::DocumentScriptEdit {
                    name: "My Code".to_string(),
                    script: "app.beep(1);".to_string(),
                    remove: false,
                },
                crate::DocumentScriptEdit {
                    name: "Other".to_string(),
                    script: String::new(),
                    remove: true,
                },
            ]
        );
    }

    #[test]
    fn doc_set_action_records_document_actions() {
        let event = FieldEvent::new("a", JsValue::String("x".to_string()));
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var saved = doc.setAction("WillSave", "app.alert('saved');");
var printed = doc.setAction("dp", "app.alert('printed');");
var cleared = doc.setAction("wc", "");
var bad = doc.setAction("Open", "x");
event.value = [saved, printed, cleared, bad].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("true,true,true,false"));
        assert_eq!(
            result.document_actions,
            vec![
                crate::DocumentActionEdit {
                    trigger: "WillSave".to_string(),
                    script: "app.alert('saved');".to_string(),
                    remove: false,
                },
                crate::DocumentActionEdit {
                    trigger: "DidPrint".to_string(),
                    script: "app.alert('printed');".to_string(),
                    remove: false,
                },
                crate::DocumentActionEdit {
                    trigger: "WillClose".to_string(),
                    script: String::new(),
                    remove: true,
                },
            ]
        );
    }

    #[test]
    fn doc_set_page_action_records_page_edits() {
        let event = FieldEvent::new("a", JsValue::String("x".to_string())).with_page_count(2);
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var ok = doc.setPageAction(1, "Close", "app.alert('bye');");
var badTrigger = doc.setPageAction(0, "Save", "x");
var badPage = doc.setPageAction(2, "Open", "x");
var cleared = doc.setPageAction(1, "Close", "");
event.value = [ok, badTrigger, badPage, cleared].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("true,false,false,true"));
        assert_eq!(result.page_edits.len(), 2);
        assert_eq!(
            result.page_edits[0],
            crate::PageEdit::PageAction {
                page: 1,
                trigger: "Close".to_string(),
                script: "app.alert('bye');".to_string(),
                remove: false,
            }
        );
        assert_eq!(
            result.page_edits[1],
            crate::PageEdit::PageAction {
                page: 1,
                trigger: "Close".to_string(),
                script: String::new(),
                remove: true,
            }
        );
    }

    #[test]
    fn doc_page_transitions_round_trip() {
        let event = FieldEvent::new("a", JsValue::String("x".to_string())).with_page_count(3);
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var initial = doc.getPageTransition(0).join(":");
var set = doc.setPageTransitions(0, 1, [5, "WipeRight", 2]);
var page1 = doc.getPageTransition(1).join(":");
var removed = doc.setPageTransitions(1);
var page1After = doc.getPageTransition(1).join(":");
var bad = doc.setPageTransitions(0, 1, [1, "Bogus", 1]);
event.value = [initial, set, page1, removed, page1After, bad].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("-1:Replace:0,true,5:WipeRight:2,true,-1:Replace:0,false")
        );
        let edit = result.page_edits.first().expect("transition edit");
        let crate::PageEdit::Transitions {
            start,
            end,
            remove,
            duration,
            transition,
            trans_duration,
        } = edit
        else {
            panic!("expected transition edit");
        };
        assert_eq!((*start, *end, *remove), (0, 1, false));
        assert_eq!(*duration, 5.0);
        assert_eq!(transition, "WipeRight");
        assert_eq!(*trans_duration, 2.0);
    }

    #[test]
    fn doc_set_page_tab_order_records_page_edits() {
        let event = FieldEvent::new("a", JsValue::String("x".to_string())).with_page_count(3);
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var rows = doc.setPageTabOrder(0, "rows");
var columns = doc.setPageTabOrder(1, "columns");
var structure = doc.setPageTabOrder(2, "structure");
var bad = doc.setPageTabOrder(0, "diagonal");
event.value = [rows, columns, structure, bad].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("true,true,true,false"));
        assert_eq!(
            result.page_edits,
            vec![
                crate::PageEdit::TabOrder {
                    page: 0,
                    order: "R".to_string()
                },
                crate::PageEdit::TabOrder {
                    page: 1,
                    order: "C".to_string()
                },
                crate::PageEdit::TabOrder {
                    page: 2,
                    order: "S".to_string()
                },
            ]
        );
    }

    #[test]
    fn doc_flatten_pages_records_range_edit() {
        let event = FieldEvent::new("a", JsValue::String("x".to_string())).with_page_count(4);
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var all = doc.flattenPages();
var range = doc.flattenPages(1, 2);
var bad = doc.flattenPages(3, 2);
event.value = [all, range, bad].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("true,true,false"));
        assert_eq!(
            result.page_edits,
            vec![
                crate::PageEdit::Flatten { start: 0, end: 3 },
                crate::PageEdit::Flatten { start: 1, end: 2 },
            ]
        );
    }

    #[test]
    fn doc_set_page_labels_records_label_edits() {
        let event = FieldEvent::new("a", JsValue::String("x".to_string())).with_page_count(3);
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var array = doc.setPageLabels(0, ["r", "", 1]);
var numeric = doc.setPageLabels(1, ["D", "A-", 1]);
var badStyle = doc.setPageLabels(1, ["X", "", 1]);
event.value = [array, numeric, badStyle, doc.getPageLabel(0), doc.getPageLabel(1), doc.getPageLabel(2)].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("true,true,false,i,A-1,A-2")
        );
        let labels: Vec<&crate::PageEdit> = result
            .page_edits
            .iter()
            .filter(|edit| matches!(edit, crate::PageEdit::Labels { .. }))
            .collect();
        assert_eq!(labels.len(), 2);
        let crate::PageEdit::Labels { labels } = labels[1] else {
            unreachable!()
        };
        assert_eq!(labels.as_slice(), ["i", "A-1", "A-2"]);
    }

    #[test]
    fn doc_get_and_set_ocg_order_resolve_objects_labels_and_groups() {
        use crate::{OcgInfo, OcgOrderNode};
        let event = FieldEvent::new("out", JsValue::Null)
            .with_ocgs(vec![
                OcgInfo {
                    name: "Layer A".to_string(),
                    state: true,
                },
                OcgInfo {
                    name: "Layer B".to_string(),
                    state: false,
                },
                OcgInfo {
                    name: "Layer C".to_string(),
                    state: true,
                },
            ])
            .with_ocg_order(vec![
                OcgOrderNode::Group(vec![
                    OcgOrderNode::Object("Layer B".to_string()),
                    OcgOrderNode::Label("Folder".to_string()),
                ]),
                OcgOrderNode::Object("Layer A".to_string()),
                OcgOrderNode::Object("Layer C".to_string()),
            ]);
        let script = r#"
var order = doc.getOCGOrder();
var before = [order.length, order[0].length, order[0][0].name, order[0][1], order[1].name, order[2].name].join(",");
var accepted = doc.setOCGOrder([order[2], [order[1], "Section"], order[0][0]]);
var after = doc.getOCGOrder();
var value = [
  before, accepted, after.length, after[0].name, after[1].length,
  after[1][0].name, after[1][1], after[2].name
].join("|");
event.value = value;
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &[],
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("3,2,Layer B,Folder,Layer A,Layer C|true|3|Layer C|2|Layer A|Section|Layer B")
        );
        assert_eq!(
            result.ocg_order,
            Some(vec![
                OcgOrderNode::Object("Layer C".to_string()),
                OcgOrderNode::Group(vec![
                    OcgOrderNode::Object("Layer A".to_string()),
                    OcgOrderNode::Label("Section".to_string()),
                ]),
                OcgOrderNode::Object("Layer B".to_string()),
            ])
        );
    }

    #[test]
    fn doc_weblinks_scan_page_words_and_remove_uri_links() {
        use crate::{AnnotInfo, PageText, PageWord};
        let event = FieldEvent::new("out", JsValue::Null)
            .with_page_count(2)
            .with_page_text(vec![
                PageText {
                    words: vec![
                        PageWord {
                            text: "Visit".to_string(),
                            quads: vec![[10.0, 20.0, 30.0, 20.0, 10.0, 30.0, 30.0, 30.0]],
                        },
                        PageWord {
                            text: "https://example.invalid/a.".to_string(),
                            quads: vec![
                                [40.0, 50.0, 100.0, 50.0, 40.0, 60.0, 100.0, 60.0],
                                [100.0, 50.0, 160.0, 50.0, 100.0, 60.0, 160.0, 60.0],
                            ],
                        },
                    ],
                },
                PageText {
                    words: vec![PageWord {
                        text: "http://example.invalid/b".to_string(),
                        quads: vec![[5.0, 6.0, 105.0, 6.0, 5.0, 16.0, 105.0, 16.0]],
                    }],
                },
            ])
            .with_annotations(vec![AnnotInfo {
                page: 1,
                id: Some((9, 0)),
                subtype: "Link".to_string(),
                rect: Some([1.0, 2.0, 3.0, 4.0]),
                uri: Some("https://old.invalid".to_string()),
                ..AnnotInfo::default()
            }]);
        let script = r#"
var first = doc.addWeblinks(0);
var duplicate = doc.addWeblinks(0);
var all = doc.addWeblinks();
var links = doc.getLinks(0);
var removed = doc.removeWeblinks(1);
var again = doc.removeWeblinks(1);
event.value = [
  first, duplicate, all, links.length, links[0].uri, links[0].rect.join(":"),
  removed, again, doc.getAnnots(1).length, doc.getLinks(0).length
].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &[],
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("1,0,1,1,https://example.invalid/a,40:50:160:60,2,0,0,1")
        );
        assert_eq!(result.annotation_edits.len(), 2);
        let create = result
            .annotation_edits
            .iter()
            .find(|edit| edit.create.is_some())
            .expect("page 0 link create");
        assert_eq!(create.page, 0);
        assert_eq!(create.create.as_ref().unwrap().uri.as_deref(), Some("https://example.invalid/a"));
        assert_eq!(create.create.as_ref().unwrap().rect, [40.0, 50.0, 160.0, 60.0]);
        let removed = result
            .annotation_edits
            .iter()
            .find(|edit| edit.remove)
            .expect("existing link delete");
        assert_eq!(removed.id, Some((9, 0)));
        assert_eq!(removed.page, 1);
    }

    #[test]
    fn doc_remove_links_records_delete_edits_and_hides_annotations() {
        use crate::AnnotInfo;
        let event = FieldEvent::new("out", JsValue::Null).with_annotations(vec![
            AnnotInfo {
                page: 0,
                id: Some((7, 0)),
                subtype: "Link".to_string(),
                rect: Some([10.0, 20.0, 30.0, 40.0]),
                uri: Some("https://example.invalid/a".to_string()),
                ..AnnotInfo::default()
            },
            AnnotInfo {
                page: 0,
                id: Some((8, 0)),
                subtype: "Highlight".to_string(),
                rect: Some([10.0, 20.0, 30.0, 40.0]),
                ..AnnotInfo::default()
            },
        ]);
        let script = r#"
var removed = doc.removeLinks(0);
event.value = [removed, doc.getAnnots(0).length, doc.getLinks(0).length].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &[],
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("1,1,0"));
        let edit = result.annotation_edits.first().expect("delete edit");
        assert!(edit.remove);
        assert_eq!(edit.id, Some((7, 0)));
        assert_eq!(edit.page, 0);
    }

    #[test]
    fn doc_context_absent_reports_explicit_unsupported_errors() {
        let event = FieldEvent::new("out", JsValue::Null);
        let script = r#"
var messages = [];
try { doc.getPageNumWords(0); } catch (error) { messages.push(error.message); }
try { doc.getOCGs(); } catch (error) { messages.push(error.message); }
event.value = messages.join("|");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &[],
        )
        .unwrap();
        let value = result.value_string().unwrap_or_default();
        assert!(value.contains("page text is unavailable"), "{value}");
        assert!(value.contains("OCG data is unavailable"), "{value}");
    }

    #[test]
    fn button_import_icon_accepts_inline_artwork_and_keeps_paths_as_effects() {
        use crate::{FieldEntry, FieldKind};
        let event = FieldEvent::new("total", JsValue::Null);
        let fields = [FieldEntry::new("button", JsValue::String("Off".to_string()))
            .with_kind(FieldKind::PushButton)
            .with_widgets(vec![
                crate::FieldWidget::new(),
                crate::FieldWidget::new(),
            ])];
        let script = r#"
var button = getField("button");
button.buttonImportIcon({ name: "inline", format: "image/png", data: "data:image/png;base64,iVBORw0KGgo=" }, 1);
button.buttonImportIcon("data:image/png;base64,iVBORw0KGgo=", 2);
button.buttonImportIcon("/icons/logo.png", 0);
event.value = [button.buttonGetIcon(1) ? button.buttonGetIcon(1).name : "",
  button.buttonGetIcon(2)].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("inline,data:image/png;base64,iVBORw0KGgo=")
        );
        let mutation = result.mutations.iter().find(|m| m.name == "button").unwrap();
        assert_eq!(mutation.icon_artworks.len(), 2);
        assert_eq!(mutation.icon_artworks[0].face, 1);
        assert_eq!(mutation.icon_artworks[0].name.as_deref(), Some("inline"));
        assert_eq!(mutation.icon_artworks[1].face, 2);
        assert_eq!(mutation.icon_artworks[1].format, "png");
        assert!(result.effects.iter().any(|effect| {
            effect.kind == "buttonImportIcon"
                && effect.target.as_deref() == Some("/icons/logo.png")
                && effect.detail.as_deref() == Some("unsupported")
        }));
        assert_eq!(
            result
                .effects
                .iter()
                .filter(|effect| effect.kind == "buttonImportIcon")
                .count(),
            1
        );
    }

    #[test]
    fn button_import_icon_resolves_host_file_paths() {
        use crate::{FieldEntry, FieldKind, HostFile};
        let event = FieldEvent::new("total", JsValue::Null).with_host_file(
            HostFile::new("/icons/logo.png", b"\x89PNG\r\n\x1a\n".to_vec())
                .with_format("png"),
        );
        let fields = [FieldEntry::new("button", JsValue::String("Off".to_string()))
            .with_kind(FieldKind::PushButton)
            .with_widgets(vec![crate::FieldWidget::new()])];
        let script = r#"
var button = getField("button");
button.buttonImportIcon("/icons/logo.png", 1);
button.buttonImportIcon("/icons/missing.png", 2);
event.value = [button.buttonGetIcon(1), button.buttonGetIcon(2)].join(",");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("/icons/logo.png,"));
        let mutation = result.mutations.iter().find(|m| m.name == "button").unwrap();
        assert_eq!(mutation.icon_artworks.len(), 1);
        assert_eq!(mutation.icon_artworks[0].face, 1);
        assert_eq!(mutation.icon_artworks[0].bytes, b"\x89PNG\r\n\x1a\n");
        assert_eq!(mutation.icon_artworks[0].format, "png");
        assert_eq!(
            result
                .effects
                .iter()
                .map(|effect| (
                    effect.kind.as_str(),
                    effect.target.as_deref(),
                    effect.detail.as_deref()
                ))
                .collect::<Vec<_>>(),
            vec![("buttonImportIcon", Some("/icons/missing.png"), Some("unsupported"))]
        );
    }

    #[test]
    fn widget_display_flags_are_independent_of_the_field_flags() {
        use crate::{FieldEntry, FieldWidget};
        let event = FieldEvent::new("total", JsValue::Null);
        let fields = [FieldEntry::new("multi", JsValue::String("x".to_string()))
            .with_annotation_flags(4)
            .with_widgets(vec![
                FieldWidget::new().with_annotation_flags(2 | 32),
                FieldWidget::new(),
            ])];
        let script = r#"
var f = getField("multi");
var a = f.getWidget(0);
var b = f.getWidget(1);
var before = [f.display, f.print, a.display, a.hidden, a.print, b.display, b.print].join(",");
a.display = display.visible;
var after = [f.display, a.display, a.print, b.display].join(",");
event.value = before + "|" + after;
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("0,true,1,true,false,0,true|0,0,true,0")
        );
        let mutation = result.mutations.iter().find(|m| m.name == "multi").unwrap();
        assert!(mutation.annotation_flags.is_none());
        assert_eq!(mutation.widgets[0].annotation_flags, Some(4));
    }

    #[test]
    fn remaining_form_helpers_cover_extract_email_match_and_special() {
        let event = FieldEvent::new("p", JsValue::String("1234567890".to_string()));
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Format,
            &event,
            "AFSpecial_Format(2); event.value = event.value + \"|\" + AFExtractNums(\".123 456\").join(\",\") + \"|\" + eMailValidate(\"foo@bar.com\") + \":\" + eMailValidate(\"foo bar\") + \"|\" + AFExactMatch([/\\d+/, /[fo]*/], \"foo\");",
            &[],
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("(123) 456-7890|0,123,456|true:false|2")
        );

        let event = FieldEvent::new("p", JsValue::String("12".to_string()))
            .with_change("3")
            .with_selection(2, 2);
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Keystroke,
            &event,
            "AFSpecial_KeystrokeEx(\"999-999\");",
            &[],
        )
        .unwrap();
        assert!(result.accepted);

        let event = FieldEvent::new("p", JsValue::String("12a".to_string()))
            .with_change("a")
            .with_selection(3, 3)
            .will_commit(true);
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Keystroke,
            &event,
            "AFSpecial_Keystroke(2);",
            &[],
        )
        .unwrap();
        assert!(!result.accepted);
        assert!(!result.alerts.is_empty());
    }
    #[test]
    fn doc_named_icons_import_alias_remove_and_host_files() {
        use crate::{HostFile, IconInfo};
        let event = FieldEvent::new("a", JsValue::String("x".to_string()))
            .with_document(crate::DocumentMeta {
                icons: vec![IconInfo {
                    name: "preset".to_string(),
                    format: "png".to_string(),
                    width: Some(2),
                    height: Some(3),
                    data: None,
                }],
                ..Default::default()
            })
            .with_host_files(vec![HostFile::new(
                "/icons/logo.png",
                b"\x89PNG\r\n\x1a\n".to_vec(),
            )
            .with_format("png")]);
        let fields = [crate::FieldEntry::new("a", JsValue::String("x".to_string()))];
        let script = r#"
var before = doc.icons ? doc.icons.map(function (i) { return i.name; }).join(",") : "none";
var preset = doc.getIcon("preset");
var code = doc.importIcon("logo", "/icons/logo.png");
var imported = doc.getIcon("logo");
var aliasOk = doc.addIcon("logo2", imported);
var fromPathOk = doc.addIcon("logo3", "/icons/logo.png");
var inlineOk = doc.addIcon("inline", { format: "png", data: "data:image/png;base64,iVBORw0KGgo=" });
var presetAliasOk = doc.addIcon("preset2", doc.getIcon("preset"));
var missing = doc.importIcon("missing", "/icons/missing.png");
var badPage = doc.importIcon("logo", "/icons/logo.png", 1);
var removed = doc.removeIcon("logo2");
var missingRemove = doc.removeIcon("nope");
var names = [];
var list = doc.icons || [];
for (var index = 0; index < list.length; index++) {
  names.push(list[index].name + ":" + list[index].format + ":" + (list[index].data ? "data" : "none"));
}
event.value = [
  before, preset ? preset.name + ":" + preset.width + "x" + preset.height : "none",
  code, imported ? imported.name : "none", aliasOk, fromPathOk, inlineOk, presetAliasOk,
  missing, badPage, removed, missingRemove, names.sort().join(",")
].join("|");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("preset|preset:2x3|0|logo|true|true|true|true|-1|-2|true|false|inline:png:data,logo3:png:data,logo:png:data,preset2:png:none,preset:png:none")
        );
        assert_eq!(result.icon_edits.len(), 6);
        assert_eq!(result.icon_edits[0].name, "logo");
        let artwork = result.icon_edits[0].artwork.as_ref().expect("import artwork");
        assert_eq!(artwork.bytes, b"\x89PNG\r\n\x1a\n");
        assert_eq!(artwork.format, "png");
        assert_eq!(result.icon_edits[1].name, "logo2");
        assert_eq!(
            result.icon_edits[1].artwork.as_ref().unwrap().bytes,
            b"\x89PNG\r\n\x1a\n"
        );
        assert!(result.icon_edits[2].artwork.is_some(), "logo3 resolves host path");
        assert_eq!(result.icon_edits[2].name, "logo3");
        assert_eq!(
            result.icon_edits[3].artwork.as_ref().unwrap().bytes,
            b"\x89PNG\r\n\x1a\n"
        );
        assert_eq!(result.icon_edits[3].name, "inline");
        assert_eq!(result.icon_edits[4].name, "preset2");
        assert_eq!(result.icon_edits[4].source_icon.as_deref(), Some("preset"));
        assert!(result.icon_edits[4].artwork.is_none());
        assert_eq!(result.icon_edits[5].name, "logo2");
        assert!(result.icon_edits[5].remove);
        assert!(result.effects.iter().any(|effect| {
            effect.kind == "importIcon"
                && effect.target.as_deref() == Some("/icons/missing.png")
                && effect.detail.as_deref() == Some("unregistered")
        }));
    }

    #[test]
    fn doc_named_icon_context_preloads_and_add_icon_accepts_button_artwork() {
        let event = FieldEvent::new("btn", JsValue::String("x".to_string()));
        let fields = [crate::FieldEntry::new("btn", JsValue::String("x".to_string()))];
        let script = r#"
var b = getField("btn");
b.buttonSetIcon({ format: "png", data: "data:image/png;base64,iVBORw0KGgo=" }, 0);
var added = doc.addIcon("fromButton", b.buttonGetIcon(0));
var copy = doc.addIcon("copy", doc.getIcon("fromButton"));
var renamed = doc.addIcon("renamed", doc.getIcon("copy"));
doc.removeIcon("copy");
var names = [];
var list = doc.icons || [];
for (var index = 0; index < list.length; index++) { names.push(list[index].name); }
event.value = [added, copy, renamed, names.sort().join(",")].join("|");
"#;
        let result = crate::run_action(
            &mut QjsProvider::new().unwrap(),
            ActionKind::Calculate,
            &event,
            script,
            &fields,
        )
        .unwrap();
        assert_eq!(
            result.value_string().as_deref(),
            Some("true|true|true|fromButton,renamed")
        );
        assert_eq!(result.icon_edits.len(), 4);
        assert!(result.icon_edits[0].artwork.is_some());
        assert_eq!(result.icon_edits[1].name, "copy");
        assert!(result.icon_edits[1].artwork.is_some());
        assert_eq!(result.icon_edits[2].name, "renamed");
        assert!(result.icon_edits[2].artwork.is_some());
        assert_eq!(result.icon_edits[3].name, "copy");
        assert!(result.icon_edits[3].remove);
    }

}
