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

/// Which `/AA` entry (or XFA script) is being run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Calculate,
    Format,
    Validate,
    Keystroke,
    /// An XFA JavaScript event evaluated through the same provider boundary.
    Xfa,
}

impl ActionKind {
    /// PDF `/AA` key.
    pub fn key(self) -> &'static str {
        match self {
            Self::Calculate => "C",
            Self::Format => "F",
            Self::Validate => "V",
            Self::Keystroke => "K",
            Self::Xfa => "XFA",
        }
    }

    /// Acrobat's `event.name`.
    pub fn event_name(self) -> &'static str {
        match self {
            Self::Calculate => "Calculate",
            Self::Format => "Format",
            Self::Validate => "Validate",
            Self::Keystroke => "Keystroke",
            Self::Xfa => "Xfa",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Calculate => "calculate",
            Self::Format => "format",
            Self::Validate => "validate",
            Self::Keystroke => "keystroke",
            Self::Xfa => "xfa",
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
    /// `/Ff` ReadOnly bit.
    pub read_only: bool,
    /// `/Ff` Required bit.
    pub required: bool,
}

impl FieldEntry {
    pub fn new(name: impl Into<String>, value: JsValue) -> Self {
        Self {
            name: name.into(),
            value,
            kind: FieldKind::Text,
            page: None,
            read_only: false,
            required: false,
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

    pub fn with_read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub fn with_required(mut self, required: bool) -> Self {
        self.required = required;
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

/// One field write observed during an action (`this.getField("x").value = …`).
#[derive(Clone, Debug, PartialEq)]
pub struct FieldUpdate {
    pub name: String,
    pub value: JsValue,
}

/// Result of running one field action.
#[derive(Clone, Debug, PartialEq)]
pub struct ActionResult {
    /// `Some` when the action produced `event.value` (calculate/format), or
    /// the accepted rewritten value of a `validate` action.
    pub value: Option<JsValue>,
    /// `false` when the script set `event.rc = false`.
    pub accepted: bool,
    /// Other field values written through field objects, in first-write order.
    pub updates: Vec<FieldUpdate>,
    /// Messages passed to `app.alert`.
    pub alerts: Vec<String>,
}

impl ActionResult {
    pub fn value_string(&self) -> Option<String> {
        self.value.as_ref().and_then(JsValue::as_field_string)
    }

    pub fn update_string(&self, name: &str) -> Option<String> {
        self.updates
            .iter()
            .rev()
            .find(|update| update.name == name)
            .and_then(|update| update.value.as_field_string())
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
    action_program_inner(kind, event, script, fields, false)
}

fn field_kind_for_type(field_type: &str) -> FieldKind {
    match field_type {
        "combobox" | "combo" => FieldKind::ComboBox,
        "listbox" | "list" => FieldKind::ListBox,
        "button" => FieldKind::Button,
        "pushbutton" => FieldKind::PushButton,
        "signature" => FieldKind::Signature,
        "unknown" => FieldKind::Unknown,
        _ => FieldKind::Text,
    }
}

fn action_program_inner(
    kind: ActionKind,
    event: &FieldEvent,
    script: &str,
    fields: &[FieldEntry],
    envelope: bool,
) -> Result<String, JsError> {
    if script.len() > MAX_SCRIPT_BYTES {
        return Err(JsError::ScriptTooLarge {
            size: script.len(),
            limit: MAX_SCRIPT_BYTES,
        });
    }

    let mut program = String::with_capacity(script.len() + 6144);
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
        if field.read_only {
            program.push_str(", readonly: true");
        }
        if field.required {
            program.push_str(", required: true");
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

    let current_literal = JsValue::String(event.name.clone()).js_literal();
    program.push_str("var __current_name = ");
    program.push_str(&current_literal);
    program.push_str(";\nvar __current_type = ");
    program.push_str(&JsValue::String(event.field_type.clone()).js_literal());
    program.push_str(";\nvar __current_page = ");
    program.push_str(&event.page.unwrap_or(0).to_string());
    program.push_str(";\nif (__fields[");
    program.push_str(&current_literal);
    program.push_str("] === undefined) { __fields[");
    program.push_str(&current_literal);
    program.push_str("] = { value: ");
    program.push_str(&event.value.js_literal());
    program.push_str(", kind: ");
    program.push_str(
        &JsValue::String(field_kind_for_type(&event.field_type).as_str().to_string()).js_literal(),
    );
    program.push_str(", page: ");
    match event.page {
        Some(page) => program.push_str(&page.to_string()),
        None => program.push_str("null"),
    }
    program.push_str(" }; }\n");
    program.push_str(
        r#"var __alerts = [];
var __updates = Object.create(null);
var __field_cache = Object.create(null);
function __typeOfKind(kind) {
  switch (kind) {
    case "combobox": return "combobox";
    case "listbox": return "listbox";
    case "pushbutton": return "button";
    case "button": return "button";
    case "signature": return "signature";
    case "unknown": return "unknown";
    default: return "text";
  }
}
function __fieldValue(entry) {
  var value = entry ? entry.value : null;
  if (entry && entry.kind === "listbox" && Array.isArray(value)) {
    value = value.length > 0 ? value[0] : "";
  }
  return value;
}
function __fieldString(entry) {
  var value = __fieldValue(entry);
  return value === null || value === undefined ? "" : String(value);
}
function __setFieldValue(name, value, isCurrent) {
  if (__fields[name] === undefined) {
    __fields[name] = { value: value, kind: "text", page: null };
  } else {
    __fields[name].value = value;
  }
  __updates[name] = value;
  if (isCurrent) { __event_value = value; }
}
function __setEventValue(value) {
  __event_value = value;
  if (__fields[__current_name] !== undefined) {
    __fields[__current_name].value = value;
  }
}
function __fieldObject(name) {
  if (__field_cache[name] !== undefined) { return __field_cache[name]; }
  var entry = __fields[name];
  if (entry === undefined) { return null; }
  var object = {
    name: name,
    kind: entry.kind,
    page: entry.page === null || entry.page === undefined ? 0 : entry.page,
    readonly: !!entry.readonly,
    required: !!entry.required,
    getField: getField,
    resolveNode: function () { return {}; }
  };
  Object.defineProperty(object, "type", {
    enumerable: true,
    get: function () {
      return name === __current_name ? __current_type : __typeOfKind(entry.kind);
    }
  });
  Object.defineProperty(object, "value", {
    enumerable: true,
    get: function () { return __fieldValue(entry); },
    set: function (value) { __setFieldValue(name, value, name === __current_name); }
  });
  Object.defineProperty(object, "valueAsString", {
    enumerable: true,
    get: function () { return __fieldString(entry); }
  });
  Object.defineProperty(object, "display", {
    enumerable: true,
    get: function () { return __fieldString(entry); }
  });
  Object.defineProperty(object, "isNull", {
    enumerable: true,
    get: function () {
      var value = __fieldValue(entry);
      return value === null || value === undefined || value === "";
    }
  });
  __field_cache[name] = object;
  return object;
}
function getField(name) { return __fieldObject(name); }
var app = {
  viewerVersion: 21,
  viewerType: "Reader",
  language: "ENU",
  formsVersion: 21,
  alert: function () {
    var message = [];
    for (var index = 0; index < arguments.length; index++) {
      message.push(String(arguments[index]));
    }
    __alerts.push(message.join(" "));
  },
  beep: function () {}
};
var doc = {
  numFields: __field_names.length,
  getField: getField,
  getFieldNames: function () { return __field_names.slice(); },
  getNthFieldName: function (index) {
    return index >= 0 && index < __field_names.length ? __field_names[index] : null;
  },
  getPageNum: function () { return __current_page + 1; },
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
  event = event || (typeof globalThis !== "undefined" ? globalThis.event : undefined);
  return event.willCommit ? String(event.value) : mergeChange(event);
}
function AFSimple(operation, first, second) {
  var a = AFMakeNumber(first);
  var b = AFMakeNumber(second);
  if (a === null) { throw new Error("Invalid nValue1 in AFSimple"); }
  if (b === null) { throw new Error("Invalid nValue2 in AFSimple"); }
  switch (operation) {
    case "AVG": return (a + b) / 2;
    case "SUM": return a + b;
    case "PRD": return a * b;
    case "MIN": return Math.min(a, b);
    case "MAX": return Math.max(a, b);
  }
  throw new Error("Invalid cFunction in AFSimple");
}
function AFSimple_Calculate(operation, names) {
  names = AFMakeArrayFromList(names) || [];
  var values = [];
  for (var index = 0; index < names.length; index++) {
    var field = getField(names[index]);
    if (!field || field.kind === "pushbutton") { continue; }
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
function __clampStyle(style) {
  style = Math.floor(Number(style));
  if (!isFinite(style) || style < 0) { return 0; }
  return style > 4 ? 4 : style;
}
function __separators(style) {
  switch (style) {
    case 1: return ["", "."];
    case 2: return [".", ","];
    case 3: return ["", ","];
    case 4: return ["'", "."];
    default: return [",", "."];
  }
}
function __formatFixed(value, nDec, sepStyle) {
  var separators = __separators(sepStyle);
  var negative = value < 0;
  var fixed = Math.abs(value).toFixed(nDec);
  var parts = fixed.split(".");
  var integer = parts[0];
  if (separators[0]) {
    var grouped = "";
    while (integer.length > 3) {
      grouped = separators[0] + integer.slice(-3) + grouped;
      integer = integer.slice(0, -3);
    }
    integer += grouped;
  }
  var text = integer;
  if (parts.length > 1 && nDec > 0) { text += separators[1] + parts[1]; }
  return { negative: negative, text: text };
}
function AFNumber_Format(nDec, sepStyle, negStyle, currStyle, strCurrency, bCurrencyPrepend) {
  if (arguments.length !== 6) {
    throw new Error("AFNumber_Format: Incorrect number of parameters passed to function.");
  }
  var value = AFMakeNumber(event.value);
  if (value === null) { event.value = ""; return; }
  nDec = Math.abs(Math.floor(Number(nDec) || 0));
  if (nDec > 100) { nDec = 100; }
  sepStyle = __clampStyle(sepStyle);
  negStyle = __clampStyle(negStyle);
  strCurrency = strCurrency === undefined || strCurrency === null ? "" : String(strCurrency);
  var formatted = __formatFixed(value, nDec, sepStyle);
  var output = formatted.text;
  if (bCurrencyPrepend) { output = strCurrency + output; } else { output += strCurrency; }
  if (formatted.negative) {
    if (negStyle === 0) { output = "-" + output; }
    else if (negStyle === 2 || negStyle === 3) { output = "(" + output + ")"; }
    if (negStyle === 1 || negStyle === 3) { event.target.textColor = ["RGB", 1, 0, 0]; }
  } else if (negStyle === 1 || negStyle === 3) {
    event.target.textColor = ["RGB", 0, 0, 0];
  }
  event.value = output;
}
function AFNumber_Keystroke(nDec, sepStyle) {
  var value = AFMergeChange(event);
  if (!value) { return; }
  value = String(value).trim();
  var comma = __clampStyle(sepStyle) > 1;
  var pattern;
  if (comma) {
    pattern = event.willCommit ? /^[+-]?(\d+(,\d*)?|,\d+)$/ : /^[+-]?\d*(?:,\d*)?$/;
  } else {
    pattern = event.willCommit ? /^[+-]?(\d+(\.\d*)?|\.\d+)$/ : /^[+-]?\d*(?:\.\d*)?$/;
  }
  if (!pattern.test(value)) {
    if (event.willCommit) { app.alert("Invalid value"); }
    event.rc = false;
  }
  if (event.willCommit && comma) { event.value = parseFloat(value.replace(",", ".")); }
}
function AFPercent_Format(nDec, sepStyle, percentPrepend) {
  if (typeof nDec !== "number" || typeof sepStyle !== "number") { return; }
  if (nDec < 0) { throw new Error("Invalid nDec value in AFPercent_Format"); }
  if (nDec > 512) { event.value = "%"; return; }
  nDec = Math.floor(nDec);
  sepStyle = __clampStyle(sepStyle);
  var value = AFMakeNumber(event.value);
  if (value === null) { event.value = "%"; return; }
  var formatted = __formatFixed(value * 100, nDec, sepStyle);
  var output = (formatted.negative ? "-" : "") + formatted.text;
  event.value = percentPrepend ? "%" + output : output + "%";
}
function AFPercent_Keystroke(nDec, sepStyle) {
  AFNumber_Keystroke(nDec, sepStyle, 0, 0, "", true);
}
function AFRange_Validate(bGreaterThan, nGreaterThan, bLessThan, nLessThan) {
  if (!event.value) { return; }
  var value = AFMakeNumber(event.value);
  if (value === null) { return; }
  bGreaterThan = !!bGreaterThan;
  bLessThan = !!bLessThan;
  if (bGreaterThan) {
    nGreaterThan = AFMakeNumber(nGreaterThan);
    if (nGreaterThan === null) { return; }
  }
  if (bLessThan) {
    nLessThan = AFMakeNumber(nLessThan);
    if (nLessThan === null) { return; }
  }
  var error = "";
  if (bGreaterThan && bLessThan) {
    if (value < nGreaterThan || value > nLessThan) {
      error = "Value must be between " + nGreaterThan + " and " + nLessThan;
    }
  } else if (bGreaterThan) {
    if (value < nGreaterThan) { error = "Value must be greater than " + nGreaterThan; }
  } else if (value > nLessThan) {
    error = "Value must be less than " + nLessThan;
  }
  if (error) {
    app.alert(error);
    event.rc = false;
  }
}
function AFSpecial_Format(psf) {
  if (!event.value) { return; }
  psf = AFMakeNumber(psf);
  var digits = String(event.value).replace(/\D/g, "");
  if (digits.length === 0) { event.value = ""; return; }
  if (psf === 0) { event.value = digits.slice(0, 5); return; }
  if (psf === 1) {
    event.value = digits.length > 5 ? digits.slice(0, 5) + "-" + digits.slice(5, 9) : digits.slice(0, 5);
    return;
  }
  if (psf === 2) {
    if (digits.length >= 10) {
      event.value = "(" + digits.slice(0, 3) + ") " + digits.slice(3, 6) + "-" + digits.slice(6, 10);
    } else {
      event.value = digits.slice(0, 3) + (digits.length > 3 ? "-" + digits.slice(3, 7) : "");
    }
    return;
  }
  if (psf === 3) {
    event.value = digits.length > 5 ? digits.slice(0, 3) + "-" + digits.slice(3, 5) + "-" + digits.slice(5, 9) : digits;
    return;
  }
  throw new Error("Invalid psf in AFSpecial_Format");
}
function __torcular_envelope() {
  var updates = [];
  for (var name in __updates) {
    if (!Object.prototype.hasOwnProperty.call(__updates, name)) { continue; }
    var value = __updates[name];
    var kind = typeof value;
    if (value === undefined || value === null) {
      value = null;
    } else if (kind === "number") {
      if (!isFinite(value)) { value = String(value); }
    } else if (kind !== "string" && kind !== "boolean") {
      value = String(value);
    }
    updates.push({ name: name, value: value });
  }
  var result = event.value;
  if (result === undefined) { result = null; }
  return "TJS1:" + JSON.stringify({
    rc: event.rc !== false,
    value: result,
    updates: updates,
    alerts: __alerts
  });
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
    program.push_str("var __event_value = ");
    program.push_str(&initial_value.js_literal());
    program.push_str(";\nvar event = {\n");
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
    program.push_str("Object.defineProperty(event, \"value\", { enumerable: true, configurable: true, get: function () { return __event_value; }, set: function (value) { __setEventValue(value); } });\n");

    program.push_str("var __field = __fieldObject(__current_name);\n");
    program.push_str("event.target = __field;\n");
    program.push_str("event.source = __field;\n");
    program.push_str("var page = { pageNum: ");
    program.push_str(&event.page.unwrap_or(0).to_string());
    program.push_str(" };\n");

    program.push_str("(function () {\n");
    program.push_str(script);
    program.push_str("\n}).call(__field);\n");

    if envelope {
        program.push_str("__torcular_envelope();\n");
    } else if kind == ActionKind::Validate {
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

/// Prefix on the JSON completion value produced by the stateful program
/// returned from [`run_action`].  `action_program` keeps the legacy primitive
/// completion so callers that inspect or execute it directly keep their old
/// shape.
const RESULT_ENVELOPE_PREFIX: &str = "TJS1:";

/// Builds the program and evaluates it through `provider`.
pub fn run_action(
    provider: &mut dyn JsProvider,
    kind: ActionKind,
    event: &FieldEvent,
    script: &str,
    fields: &[FieldEntry],
) -> Result<ActionResult, JsError> {
    let code = action_program_inner(kind, event, script, fields, true)?;
    let request = JsRequest {
        code: &code,
        action: kind,
        field_name: &event.name,
    };
    let value = provider.eval(&request)?;
    parse_action_result(kind, value)
}

fn json_field_value(value: &serde_json::Value) -> Option<JsValue> {
    match value {
        serde_json::Value::Null => Some(JsValue::Null),
        serde_json::Value::Bool(flag) => Some(JsValue::Bool(*flag)),
        serde_json::Value::Number(number) => number.as_f64().map(JsValue::Number),
        serde_json::Value::String(text) => Some(JsValue::String(text.clone())),
        _ => None,
    }
}

fn parse_envelope(kind: ActionKind, json: &str) -> Result<ActionResult, JsError> {
    let parsed: serde_json::Value =
        serde_json::from_str(json).map_err(|_| JsError::UnsupportedValue("action result"))?;
    let Some(object) = parsed.as_object() else {
        return Err(JsError::UnsupportedValue("action result"));
    };
    let accepted = object
        .get("rc")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let value = match object.get("value") {
        None | Some(serde_json::Value::Null) => None,
        Some(entry) => json_field_value(entry)
            .map(Some)
            .ok_or(JsError::UnsupportedValue("action result"))?,
    };
    let updates = object
        .get("updates")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let item = item.as_object()?;
                    let name = item.get("name")?.as_str()?.to_string();
                    let value = item.get("value").and_then(json_field_value)?;
                    Some(FieldUpdate { name, value })
                })
                .collect()
        })
        .unwrap_or_default();
    let alerts = object
        .get("alerts")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    if kind == ActionKind::Validate {
        return Ok(ActionResult {
            value,
            accepted,
            updates,
            alerts,
        });
    }
    if kind.produces_value() {
        return Ok(ActionResult {
            value,
            accepted: true,
            updates,
            alerts,
        });
    }
    Ok(ActionResult {
        value: None,
        accepted,
        updates,
        alerts,
    })
}

fn parse_action_result(kind: ActionKind, value: JsValue) -> Result<ActionResult, JsError> {
    if let JsValue::String(encoded) = &value {
        if let Some(json) = encoded.strip_prefix(RESULT_ENVELOPE_PREFIX) {
            return parse_envelope(kind, json);
        }
    }
    if kind == ActionKind::Validate {
        let (accepted, value) = parse_validate_result(value)?;
        return Ok(ActionResult {
            value,
            accepted,
            updates: Vec::new(),
            alerts: Vec::new(),
        });
    }
    if kind.produces_value() {
        Ok(ActionResult {
            value: match value {
                JsValue::Undefined | JsValue::Null => None,
                other => Some(other),
            },
            accepted: true,
            updates: Vec::new(),
            alerts: Vec::new(),
        })
    } else {
        Ok(ActionResult {
            value: None,
            accepted: !matches!(value, JsValue::Bool(false)),
            updates: Vec::new(),
            alerts: Vec::new(),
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
        assert!(code.contains("__current_page = 2;"));
        assert!(code.contains("page: 2 }"));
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
        let mut provider = fake_provider(
            "__torcular_envelope();",
            JsValue::String(
                "TJS1:{\"rc\":false,\"value\":null,\"updates\":[],\"alerts\":[]}".to_string(),
            ),
        );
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
        assert!(code.contains("__current_name = \"quote\\\"back\\\\slash\";"));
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

    #[test]
    fn envelope_returns_rc_value_updates_and_alerts() {
        let event = FieldEvent::new("f", JsValue::String("old".to_string()));
        let mut provider = fake_provider(
            "__torcular_envelope();",
            JsValue::String(
                "TJS1:{\"rc\":true,\"value\":\"new\",\"updates\":[{\"name\":\"other\",\"value\":\"2\"}],\"alerts\":[\"check this\"]}"
                    .to_string(),
            ),
        );
        let result = run_action(&mut provider, ActionKind::Validate, &event, "", &[]).unwrap();
        assert!(result.accepted);
        assert_eq!(result.value_string().as_deref(), Some("new"));
        assert_eq!(result.update_string("other").as_deref(), Some("2"));
        assert_eq!(result.alerts, ["check this"]);
    }

    #[test]
    fn document_surface_exposes_field_names_and_live_field_objects() {
        let event = FieldEvent::new("total", JsValue::Null);
        let code = action_program(
            ActionKind::Calculate,
            &event,
            "this.getField(\"a\").value = 2;",
            &[FieldEntry::new("a", JsValue::Number(1.0))
                .with_read_only(true)
                .with_required(true)],
        )
        .unwrap();
        assert!(code.contains("getFieldNames"), "{code}");
        assert!(code.contains("getField: getField"), "{code}");
        assert!(
            code.contains("Object.defineProperty(object, \"value\""),
            "{code}"
        );
        assert!(code.contains("resolveNode"), "{code}");
        assert!(code.contains("readonly: true, required: true"), "{code}");
        assert!(code.contains("AFNumber_Format"), "{code}");
        assert!(code.contains("AFPercent_Format"), "{code}");
        assert!(code.contains("AFRange_Validate"), "{code}");
        assert!(code.contains("AFSimple("), "{code}");
    }
}
