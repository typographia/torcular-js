//! PDF JavaScript execution behind a provider boundary.
//!
//! Torcular never links a JavaScript engine into the core.  PDF scripts are
//! run through a [`JsProvider`], and the provider is a build/host choice:
//!
//! * **Host-delegated** — the embedding application executes the program.
//!   On wasm this is the normal path: the browser page (or a worker, or the
//!   native host around a wasm runtime) owns the JS realm.  See
//!   [`CallbackProvider`].
//! * **Built-in QuickJS** — enable the `qjs` feature.  `rquickjs` 0.14
//!   supports `wasm32-unknown-unknown` out of the box, so this also covers a
//!   wasm-only environment that has no external JS host.  See [`qjs`].
//! * **No engine** — [`NoJsProvider`] reports [`JsError::Unavailable`];
//!   callers treat scripts as absent and keep the stored field values.
//!
//! ## One semantics, many engines
//!
//! Providers do not interpret PDF semantics.  [`action_program`] builds a
//! self-contained program: it defines the Acrobat field environment (`event`,
//! `this`, `getField`, `AFMakeNumber`, `AFSimple_Calculate`), appends the PDF
//! script, and ends with the value the action produces.  A provider only has
//! to evaluate the program and return its completion value.  That keeps a
//! browser-delegated realm and the built-in engine behaviourally identical,
//! and means the sandbox is defined in one place.
//!
//! ## Sandbox
//!
//! The generated program references only ECMAScript builtins and plain data.
//! It never exposes a filesystem, network, DOM, host object or require-like
//! loader.  Providers must still enforce resource limits: the built-in QJS
//! provider applies a memory cap and an evaluation deadline.  A host provider
//! should run the program in an isolated realm/worker with the same bounds.
//! PDF scripts are untrusted input; `eval` in a page realm is not a sandbox.

use std::fmt;

/// Longest PDF script accepted by [`action_program`].  Fields scripts are
/// small; the cap keeps a hostile document from turning formatting into a
/// multi-megabyte code generation exercise.
pub const MAX_SCRIPT_BYTES: usize = 256 * 1024;

/// A JavaScript completion value, restricted to the primitives PDF actions
/// return.  Objects and arrays are deliberately not part of the contract:
/// action results are field values (string/number/bool) or `rc` decisions.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum JsValue {
    #[default]
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    String(String),
}

impl JsValue {
    /// Best-effort conversion to the string a form field would store.
    /// Numbers use ECMAScript `String(number)` conventions for the ordinary
    /// cases (integers print without a trailing `.0`).
    pub fn as_field_string(&self) -> Option<String> {
        match self {
            Self::Undefined | Self::Null => None,
            Self::Bool(value) => Some(if *value { "true" } else { "false" }.to_string()),
            Self::Number(value) => {
                if value.is_finite() && value.fract() == 0.0 && value.abs() < 1e15 {
                    Some(format!("{}", *value as i64))
                } else {
                    Some(value.to_string())
                }
            }
            Self::String(value) => Some(value.clone()),
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            Self::Bool(value) => Some(if *value { 1.0 } else { 0.0 }),
            Self::String(value) => value.trim().parse().ok(),
            Self::Undefined | Self::Null => None,
        }
    }

    fn js_literal(&self) -> String {
        match self {
            Self::Undefined => "undefined".to_string(),
            Self::Null => "null".to_string(),
            Self::Bool(value) => value.to_string(),
            Self::Number(value) if value.is_nan() => "NaN".to_string(),
            Self::Number(value) if value.is_infinite() && value.is_sign_positive() => {
                "Infinity".to_string()
            }
            Self::Number(value) if value.is_infinite() => "-Infinity".to_string(),
            Self::Number(value) => value.to_string(),
            Self::String(value) => escape_js_string(value),
        }
    }
}

/// JSON/ECMAScript string literal escaping without a JSON dependency, so the
/// wasm bundle does not grow for a few generated programs.  U+2028/U+2029 are
/// escaped because they terminate a line in JavaScript source.
fn escape_js_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            character if (character as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", character as u32));
            }
            character => out.push(character),
        }
    }
    out.push('"');
    out
}

impl fmt::Display for JsValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Undefined => formatter.write_str("undefined"),
            Self::Null => formatter.write_str("null"),
            Self::Bool(value) => write!(formatter, "{value}"),
            Self::Number(value) => write!(formatter, "{value}"),
            Self::String(value) => formatter.write_str(value),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JsError {
    /// No provider is configured; scripts are not executed.
    Unavailable,
    /// The script exceeds [`MAX_SCRIPT_BYTES`].
    ScriptTooLarge { size: usize, limit: usize },
    /// The provider could not compile the program (syntax error).
    Compile(String),
    /// The program threw while running.
    Runtime(String),
    /// The evaluation deadline elapsed.
    Timeout,
    /// The engine hit its memory cap.
    MemoryLimit,
    /// The host returned a value of a type the action contract does not use.
    UnsupportedValue(&'static str),
}

impl fmt::Display for JsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable => formatter.write_str("no JavaScript provider is configured"),
            Self::ScriptTooLarge { size, limit } => {
                write!(formatter, "script is {size} bytes, limit is {limit}")
            }
            Self::Compile(message) => write!(formatter, "JavaScript compile error: {message}"),
            Self::Runtime(message) => write!(formatter, "JavaScript runtime error: {message}"),
            Self::Timeout => formatter.write_str("JavaScript evaluation timed out"),
            Self::MemoryLimit => formatter.write_str("JavaScript memory limit exceeded"),
            Self::UnsupportedValue(kind) => {
                write!(formatter, "JavaScript returned an unsupported {kind} value")
            }
        }
    }
}

impl std::error::Error for JsError {}

/// Which `/AA` entry is being run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Calculate,
    Format,
    Validate,
    Keystroke,
}

impl ActionKind {
    /// PDF `/AA` key.
    pub fn key(self) -> &'static str {
        match self {
            Self::Calculate => "C",
            Self::Format => "F",
            Self::Validate => "V",
            Self::Keystroke => "K",
        }
    }

    /// Acrobat's `event.name`.
    pub fn event_name(self) -> &'static str {
        match self {
            Self::Calculate => "Calculate",
            Self::Format => "Format",
            Self::Validate => "Validate",
            Self::Keystroke => "Keystroke",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Calculate => "calculate",
            Self::Format => "format",
            Self::Validate => "validate",
            Self::Keystroke => "keystroke",
        }
    }

    /// The action's observable result: value-producing actions report
    /// `event.value`, decision actions report `event.rc`.
    pub fn produces_value(self) -> bool {
        matches!(self, Self::Calculate | Self::Format)
    }
}

impl fmt::Display for ActionKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// The field environment handed to the script, mirroring the Acrobat event
/// object (`event.value`, `event.change`, `event.rc`, `event.willCommit`, …).
#[derive(Clone, Debug, PartialEq)]
pub struct FieldEvent {
    /// Fully qualified field name (`parent.child`).
    pub name: String,
    /// Field type as Acrobat spells it (`text`, `button`, `choice`, …).
    pub field_type: String,
    /// Current value (`event.value` / `this.value`).
    pub value: JsValue,
    /// Text inserted since the last event (keystroke/validate).
    pub change: String,
    /// Selection start, `-1` when not applicable.
    pub sel_start: i64,
    /// Selection end, `-1` when not applicable.
    pub sel_end: i64,
    /// True for the commit step of a keystroke/validate sequence.
    pub will_commit: bool,
    /// Name of the field that triggered a calculate (defaults to `name`).
    pub target_name: String,
    /// Zero-based page carrying the field, when known.
    pub page: Option<u32>,
}

impl FieldEvent {
    pub fn new(name: impl Into<String>, value: JsValue) -> Self {
        let name = name.into();
        Self {
            target_name: name.clone(),
            name,
            field_type: "text".to_string(),
            value,
            change: String::new(),
            sel_start: -1,
            sel_end: -1,
            will_commit: false,
            page: None,
        }
    }

    pub fn with_page(mut self, page: Option<u32>) -> Self {
        self.page = page;
        self
    }

    pub fn with_change(mut self, change: impl Into<String>) -> Self {
        self.change = change.into();
        self
    }

    pub fn with_selection(mut self, start: i64, end: i64) -> Self {
        self.sel_start = start;
        self.sel_end = end;
        self
    }

    pub fn will_commit(mut self, will_commit: bool) -> Self {
        self.will_commit = will_commit;
        self
    }

    pub fn with_target(mut self, target: impl Into<String>) -> Self {
        self.target_name = target.into();
        self
    }
}

/// The Acrobat field type visible to an AF helper.  `AFSimple_Calculate`
/// contributes `/V` for text and combo boxes, the checked export value for
/// buttons, one selection for list boxes and nothing for push buttons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldKind {
    #[default]
    Text,
    ComboBox,
    ListBox,
    Button,
    PushButton,
    Signature,
    Unknown,
}

impl FieldKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::ComboBox => "combobox",
            Self::ListBox => "listbox",
            Self::Button => "button",
            Self::PushButton => "pushbutton",
            Self::Signature => "signature",
            Self::Unknown => "unknown",
        }
    }
}

/// One `getField(name)` value available to a calculate script.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldEntry {
    pub name: String,
    pub value: JsValue,
    /// Field type, used by the AF helpers to pick the contributed value.
    pub kind: FieldKind,
    /// Zero-based page carrying the field, when known.
    pub page: Option<u32>,
}

impl FieldEntry {
    pub fn new(name: impl Into<String>, value: JsValue) -> Self {
        Self {
            name: name.into(),
            value,
            kind: FieldKind::Text,
            page: None,
        }
    }

    pub fn with_page(mut self, page: Option<u32>) -> Self {
        self.page = page;
        self
    }

    pub fn with_kind(mut self, kind: FieldKind) -> Self {
        self.kind = kind;
        self
    }
}

/// A program ready to be evaluated by a provider, plus the metadata a host
/// may want for logging or policy decisions.
#[derive(Clone, Debug, PartialEq)]
pub struct JsRequest<'a> {
    pub code: &'a str,
    pub action: ActionKind,
    pub field_name: &'a str,
}

/// Executes a self-contained JavaScript program and returns its completion
/// value.  Implementations choose the realm and enforce the resource policy;
/// they must not add host capabilities (filesystem, network, DOM, loaders).
pub trait JsProvider {
    fn eval(&mut self, request: &JsRequest<'_>) -> Result<JsValue, JsError>;
}

/// Provider used when JavaScript is disabled (the default).
#[derive(Clone, Copy, Debug, Default)]
pub struct NoJsProvider;

impl JsProvider for NoJsProvider {
    fn eval(&mut self, _request: &JsRequest<'_>) -> Result<JsValue, JsError> {
        Err(JsError::Unavailable)
    }
}

/// Host-delegated provider: the closure owns the execution environment.
/// In wasm this wraps a JavaScript callback that evaluates the program in a
/// worker/iframe realm; natively it can forward to an embedded engine owned
/// by the application.
pub struct CallbackProvider<F> {
    evaluate: F,
}

impl<F> CallbackProvider<F>
where
    F: FnMut(&JsRequest<'_>) -> Result<JsValue, JsError>,
{
    pub fn new(evaluate: F) -> Self {
        Self { evaluate }
    }
}

impl<F> JsProvider for CallbackProvider<F>
where
    F: FnMut(&JsRequest<'_>) -> Result<JsValue, JsError>,
{
    fn eval(&mut self, request: &JsRequest<'_>) -> Result<JsValue, JsError> {
        (self.evaluate)(request)
    }
}

/// Result of running one field action.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionResult {
    /// `Some` when the action produced `event.value` (calculate/format).
    pub value: Option<JsValue>,
    /// `false` when the script set `event.rc = false`.
    pub accepted: bool,
}

impl ActionResult {
    pub fn value_string(&self) -> Option<String> {
        self.value.as_ref().and_then(JsValue::as_field_string)
    }
}

/// Builds the self-contained program for one `/AA` action.
///
/// `fields` populates `getField(name)` so scripts such as
/// `AFSimple_Calculate("SUM", ["a", "b"])` work without reaching the PDF
/// object graph.  The caller is responsible for supplying current values.
pub fn action_program(
    kind: ActionKind,
    event: &FieldEvent,
    script: &str,
    fields: &[FieldEntry],
) -> Result<String, JsError> {
    if script.len() > MAX_SCRIPT_BYTES {
        return Err(JsError::ScriptTooLarge {
            size: script.len(),
            limit: MAX_SCRIPT_BYTES,
        });
    }

    let mut program = String::with_capacity(script.len() + 2048);
    // PDF scripts run in sloppy mode (Acrobat/pdf.js do); strict mode would
    // turn a stray global assignment into an exception.
    program.push_str("var __fields = Object.create(null);\n");
    for field in fields {
        program.push_str("__fields[");
        program.push_str(&JsValue::String(field.name.clone()).js_literal());
        program.push_str("] = { value: ");
        program.push_str(&field.value.js_literal());
        program.push_str(", kind: ");
        program.push_str(&JsValue::String(field.kind.as_str().to_string()).js_literal());
        program.push_str(", page: ");
        match field.page {
            Some(page) => program.push_str(&page.to_string()),
            None => program.push_str("null"),
        }
        program.push_str(" };\n");
    }
    let mut names = String::from("[");
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            names.push_str(", ");
        }
        names.push_str(&JsValue::String(field.name.clone()).js_literal());
    }
    names.push(']');
    program.push_str("var __field_names = ");
    program.push_str(&names);
    program.push_str(";\n");
    program.push_str(
        r#"function getField(name) {
  var entry = __fields[name];
  if (entry === undefined) { return null; }
  // A push button has no value and contributes nothing to calculations.
  if (entry.kind === "pushbutton") { return null; }
  var value = entry.value;
  if (entry.kind === "listbox" && Array.isArray(value)) {
    value = value.length > 0 ? value[0] : "";
  }
  return { name: name, value: value, valueAsString: String(value) };
}
var app = {
  viewerVersion: 21,
  alert: function () {},
  beep: function () {}
};
var doc = {
  numFields: __field_names.length,
  getField: getField,
  getNthFieldName: function (index) {
    return index >= 0 && index < __field_names.length ? __field_names[index] : null;
  },
  calculateNow: function () {},
  dirty: false
};
function AFMakeNumber(value) {
  if (value === null || value === undefined) { return null; }
  if (typeof value === "number") { return isFinite(value) ? value : null; }
  if (typeof value !== "string") { return null; }
  // Acrobat accepts a comma decimal mark and ignores trailing non-numeric
  // text (parseFloat), unlike Number() (pdf.js scripting_api/aform.js:88-99).
  var text = value.trim().replace(",", ".");
  var number = parseFloat(text);
  return isFinite(number) ? number : null;
}
function AFMakeArrayFromList(value) {
  if (typeof value === "string") {
    var parts = value.split(/, ?/);
    for (var index = 0; index < parts.length; index++) {
      parts[index] = parts[index].trim();
    }
    return parts;
  }
  return value;
}
function mergeChange(event) {
  var value = event.value;
  if (Array.isArray(value)) { return value; }
  if (typeof value !== "string") { value = String(value); }
  var prefix = event.selStart >= 0 ? value.substring(0, event.selStart) : "";
  var postfix =
    event.selEnd >= 0 && event.selEnd <= value.length
      ? value.substring(event.selEnd)
      : "";
  return prefix + event.change + postfix;
}
function AFMergeChange(event) {
  event = event || globalThis.event;
  return event.willCommit ? String(event.value) : mergeChange(event);
}
function AFSimple_Calculate(operation, names) {
  names = AFMakeArrayFromList(names) || [];
  var values = [];
  for (var index = 0; index < names.length; index++) {
    var field = getField(names[index]);
    if (!field) { continue; }
    var number = AFMakeNumber(field.value);
    values.push(number === null ? 0 : number);
  }
  var result;
  if (values.length === 0) {
    event.value = 0;
    return;
  }
  switch (operation) {
    case "AVG":
      result = values.reduce(function (a, b) { return a + b; }, 0) / values.length;
      break;
    case "SUM":
      result = values.reduce(function (a, b) { return a + b; }, 0);
      break;
    case "PRD":
      result = values.reduce(function (a, b) { return a * b; }, 1);
      break;
    case "MIN":
      result = Math.min.apply(Math, values);
      break;
    case "MAX":
      result = Math.max.apply(Math, values);
      break;
    default:
      throw new TypeError("Invalid function in AFSimple_Calculate");
  }
  event.value = Math.round(1e6 * result) / 1e6;
}
"#,
    );

    // `event` mirrors the pdf.js/ Acrobat field event.  Calculate starts with
    // a null value so "script did not set it" is distinguishable.
    let initial_value = if kind == ActionKind::Calculate {
        JsValue::Null
    } else {
        event.value.clone()
    };
    program.push_str("var event = {\n");
    program.push_str("  change: ");
    program.push_str(&JsValue::String(event.change.clone()).js_literal());
    program.push_str(",\n  changeEx: null,\n  commitKey: 0,\n  fieldFull: false,\n  keyDown: false,\n  modifier: false,\n  name: ");
    program.push_str(&JsValue::String(kind.event_name().to_string()).js_literal());
    program.push_str(",\n  rc: true,\n  selEnd: ");
    program.push_str(&event.sel_end.to_string());
    program.push_str(",\n  selStart: ");
    program.push_str(&event.sel_start.to_string());
    program.push_str(",\n  shift: false,\n  targetName: ");
    program.push_str(&JsValue::String(event.target_name.clone()).js_literal());
    program.push_str(",\n  type: \"Field\",\n  value: ");
    program.push_str(&initial_value.js_literal());
    program.push_str(",\n  willCommit: ");
    program.push_str(if event.will_commit { "true" } else { "false" });
    program.push_str(",\n};\n");

    program.push_str("var __field = {\n  name: ");
    program.push_str(&JsValue::String(event.name.clone()).js_literal());
    program.push_str(",\n  type: ");
    program.push_str(&JsValue::String(event.field_type.clone()).js_literal());
    program.push_str(",\n  value: ");
    program.push_str(&event.value.js_literal());
    program.push_str(",\n  valueAsString: String(");
    program.push_str(&event.value.js_literal());
    program.push_str("),\n  page: ");
    program.push_str(&event.page.unwrap_or(0).to_string());
    program.push_str(",\n};\n");
    program.push_str("event.target = __field;\n");
    program.push_str("event.source = __field;\n");
    program.push_str("var page = { pageNum: ");
    program.push_str(&event.page.unwrap_or(0).to_string());
    program.push_str(" };\n");

    program.push_str("(function () {\n");
    program.push_str(script);
    program.push_str("\n}).call(__field);\n");

    if kind == ActionKind::Validate {
        // Validate may rewrite event.value and may reject with event.rc;
        // return both through a JSON tuple so providers stay unchanged.
        program.push_str(
            "JSON.stringify([event.rc !== false, event.value === undefined ? null : event.value]);\n",
        );
    } else if kind.produces_value() {
        program.push_str("event.value;\n");
    } else {
        program.push_str("event.rc !== false;\n");
    }
    Ok(program)
}

/// Builds the program and evaluates it through `provider`.
pub fn run_action(
    provider: &mut dyn JsProvider,
    kind: ActionKind,
    event: &FieldEvent,
    script: &str,
    fields: &[FieldEntry],
) -> Result<ActionResult, JsError> {
    let code = action_program(kind, event, script, fields)?;
    let request = JsRequest {
        code: &code,
        action: kind,
        field_name: &event.name,
    };
    let value = provider.eval(&request)?;
    if kind == ActionKind::Validate {
        let (accepted, value) = parse_validate_result(value)?;
        return Ok(ActionResult { value, accepted });
    }
    if kind.produces_value() {
        Ok(ActionResult {
            value: match value {
                JsValue::Undefined | JsValue::Null => None,
                other => Some(other),
            },
            accepted: true,
        })
    } else {
        Ok(ActionResult {
            value: None,
            accepted: !matches!(value, JsValue::Bool(false)),
        })
    }
}

fn parse_validate_result(value: JsValue) -> Result<(bool, Option<JsValue>), JsError> {
    let JsValue::String(encoded) = value else {
        return Err(JsError::UnsupportedValue("validate result"));
    };
    let parsed: serde_json::Value =
        serde_json::from_str(&encoded).map_err(|_| JsError::UnsupportedValue("validate result"))?;
    let Some(items) = parsed.as_array() else {
        return Err(JsError::UnsupportedValue("validate result"));
    };
    let accepted = items
        .first()
        .and_then(|item| item.as_bool())
        .unwrap_or(false);
    let value = match items.get(1) {
        Some(serde_json::Value::String(text)) => Some(JsValue::String(text.clone())),
        Some(serde_json::Value::Number(number)) => number.as_f64().map(JsValue::Number),
        Some(serde_json::Value::Bool(flag)) => Some(JsValue::Bool(*flag)),
        _ => None,
    };
    Ok((accepted, value))
}

/// Convenience wrappers for the four `/AA` actions.
impl ActionResult {
    pub fn is_accepting(&self) -> bool {
        self.accepted
    }
}

#[cfg(feature = "qjs")]
pub mod qjs;

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_provider(
        expected: &'static str,
        result: JsValue,
    ) -> CallbackProvider<impl FnMut(&JsRequest<'_>) -> Result<JsValue, JsError>> {
        CallbackProvider::new(move |request| {
            assert!(
                request.code.contains(expected),
                "program does not contain {expected:?}:\n{}",
                request.code
            );
            Ok(result.clone())
        })
    }

    #[test]
    fn no_provider_reports_unavailable() {
        let mut provider = NoJsProvider;
        let event = FieldEvent::new("amount", JsValue::Number(2.0));
        let error = run_action(
            &mut provider,
            ActionKind::Calculate,
            &event,
            "event.value = 4;",
            &[],
        )
        .unwrap_err();
        assert_eq!(error, JsError::Unavailable);
    }

    #[test]
    fn field_scripts_see_the_page_number() {
        let event = FieldEvent::new("f", JsValue::Null).with_page(Some(2));
        let fields = vec![FieldEntry::new("g", JsValue::Null).with_page(Some(3))];
        let code = action_program(ActionKind::Calculate, &event, "", &fields).unwrap();
        assert!(code.contains("var page = { pageNum: 2 };"));
        assert!(code.contains("page: 2,"));
        assert!(code.contains("page: 3 }"));
    }

    #[test]
    fn validate_returns_both_the_rc_flag_and_the_rewritten_value() {
        let event = FieldEvent::new("f", JsValue::String("x".to_string()));
        let code = action_program(ActionKind::Validate, &event, "", &[]).unwrap();
        assert!(code.contains("JSON.stringify([event.rc !== false"));

        let mut provider = fake_provider(
            "JSON.stringify",
            JsValue::String("[true,\"X\"]".to_string()),
        );
        let result = run_action(&mut provider, ActionKind::Validate, &event, "", &[]).unwrap();
        assert!(result.accepted);
        assert_eq!(result.value_string().as_deref(), Some("X"));

        let mut provider = fake_provider(
            "JSON.stringify",
            JsValue::String("[false,null]".to_string()),
        );
        let result = run_action(&mut provider, ActionKind::Validate, &event, "", &[]).unwrap();
        assert!(!result.accepted);
    }

    #[test]
    fn calculate_program_exposes_app_and_doc_objects() {
        let event = FieldEvent::new("total", JsValue::Null);
        let fields = vec![
            FieldEntry::new("a", JsValue::Number(1.0)),
            FieldEntry::new("b", JsValue::Null),
        ];
        let code = action_program(
            ActionKind::Calculate,
            &event,
            "event.value = app.viewerVersion + doc.numFields + (doc.getNthFieldName(1) === \"b\" ? 1 : 0);",
            &fields,
        )
        .unwrap();
        assert!(code.contains("var app = {"));
        assert!(code.contains("viewerVersion: 21"));
        assert!(code.contains("numFields: __field_names.length"));
        assert!(code.contains("var __field_names = [\"a\", \"b\"];"));
        assert!(code.contains("getNthFieldName"));
    }

    #[test]
    fn calculate_program_exposes_event_and_this() {
        let event = FieldEvent::new("total", JsValue::Number(2.0));
        let code = action_program(
            ActionKind::Calculate,
            &event,
            "event.value = this.value * 3;",
            &[FieldEntry::new("a", JsValue::Number(4.0))],
        )
        .unwrap();
        assert!(code.contains("var event = {"));
        assert!(code.contains("name: \"Calculate\""));
        assert!(code.contains("value: null"));
        assert!(code.contains("__field"));
        assert!(code.contains("__fields[\"a\"] = { value: 4, kind: \"text\", page: null };"));
        assert!(code.contains("event.value;"));
    }

    #[test]
    fn keystroke_program_returns_the_rc_decision() {
        let mut provider = fake_provider("event.rc !== false;", JsValue::Bool(false));
        let event = FieldEvent::new("amount", JsValue::String("12x".to_string()))
            .with_change("x")
            .with_selection(2, 3);
        let result = run_action(
            &mut provider,
            ActionKind::Keystroke,
            &event,
            "event.rc = false;",
            &[],
        )
        .unwrap();
        assert!(!result.accepted);
        assert_eq!(result.value, None);
    }

    #[test]
    fn calculate_truncates_an_oversized_script() {
        let event = FieldEvent::new("a", JsValue::Null);
        let script = "x".repeat(MAX_SCRIPT_BYTES + 1);
        let error = action_program(ActionKind::Calculate, &event, &script, &[]).unwrap_err();
        assert_eq!(
            error,
            JsError::ScriptTooLarge {
                size: MAX_SCRIPT_BYTES + 1,
                limit: MAX_SCRIPT_BYTES
            }
        );
    }

    #[test]
    fn js_string_literals_are_escaped() {
        let event = FieldEvent::new("quote\"back\\slash", JsValue::String("a\nb".to_string()));
        let code = action_program(ActionKind::Format, &event, "", &[]).unwrap();
        assert!(code.contains("name: \"quote\\\"back\\\\slash\""));
        assert!(code.contains("value: \"a\\nb\""));
        let control = FieldEvent::new("x", JsValue::String("a\u{2028}b\u{1}".to_string()));
        let code = action_program(ActionKind::Format, &control, "", &[]).unwrap();
        assert!(code.contains("a\\u2028b\\u0001"));
    }

    #[test]
    fn af_helpers_emit_field_kinds_and_coercion() {
        let event = FieldEvent::new("total", JsValue::Null);
        let code = action_program(
            ActionKind::Calculate,
            &event,
            "AFSimple_Calculate(\"SUM\", \"a, b\");",
            &[
                FieldEntry::new("a", JsValue::String("1,5 units".to_string())),
                FieldEntry::new("push", JsValue::String("ignored".to_string()))
                    .with_kind(FieldKind::PushButton),
                FieldEntry::new("list", JsValue::String("one".to_string()))
                    .with_kind(FieldKind::ListBox),
            ],
        )
        .unwrap();
        assert!(code.contains("kind: \"pushbutton\""), "{code}");
        assert!(code.contains("kind: \"listbox\""), "{code}");
        // `AFMakeNumber` uses parseFloat + comma decimal mark, not Number().
        assert!(code.contains("replace(\",\", \".\")"), "{code}");
        assert!(code.contains("parseFloat(text)"), "{code}");
        assert!(code.contains("value.split(/, ?/)"), "{code}");
        assert!(code.contains("function AFMergeChange"), "{code}");
        assert!(
            code.contains("event.willCommit ? String(event.value)"),
            "{code}"
        );
    }

    #[test]
    fn value_field_string_conversion_matches_javascript() {
        assert_eq!(JsValue::Number(3.0).as_field_string().as_deref(), Some("3"));
        assert_eq!(
            JsValue::Number(-2.5).as_field_string().as_deref(),
            Some("-2.5")
        );
        assert_eq!(
            JsValue::Bool(true).as_field_string().as_deref(),
            Some("true")
        );
        assert_eq!(JsValue::Null.as_field_string(), None);
    }

    #[test]
    fn callback_provider_can_be_a_closure_over_an_external_engine() {
        let mut calls = 0;
        let mut provider = CallbackProvider::new(|request: &JsRequest<'_>| {
            calls += 1;
            assert_eq!(request.action, ActionKind::Calculate);
            assert_eq!(request.field_name, "n");
            Ok(JsValue::Number(7.0))
        });
        let event = FieldEvent::new("n", JsValue::Number(1.0));
        let result = run_action(
            &mut provider,
            ActionKind::Calculate,
            &event,
            "event.value = 7;",
            &[],
        )
        .unwrap();
        assert_eq!(result.value, Some(JsValue::Number(7.0)));
        assert_eq!(calls, 1);
    }
}
