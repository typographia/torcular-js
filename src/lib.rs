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

mod mutations;
mod runtime_js;

pub use mutations::*;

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

impl JsError {
    /// Stable short kind for host logging/UI; the [`Display`](fmt::Display)
    /// message stays human-readable.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Unavailable => "unavailable",
            Self::ScriptTooLarge { .. } => "script_too_large",
            Self::Compile(_) => "compile",
            Self::Runtime(_) => "runtime",
            Self::Timeout => "timeout",
            Self::MemoryLimit => "memory_limit",
            Self::UnsupportedValue(_) => "unsupported_value",
        }
    }

    pub fn is_timeout(&self) -> bool {
        matches!(self, Self::Timeout)
    }
}

/// Document metadata exposed to `doc` and `doc.info` by the JS environment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DocumentMeta {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
    pub creator: String,
    pub producer: String,
    pub creation_date: String,
    pub modification_date: String,
    pub file_name: String,
    pub file_size: f64,
    pub url: String,
    pub path: String,
    pub dirty: bool,
    /// Effective display label per page (from `/PageLabels` or the default
    /// one-based numeric labels).
    pub page_labels: Vec<String>,
    /// Effective `/Rotate` value per page in degrees.
    pub page_rotations: Vec<i32>,
    /// MediaBox per page as `[left, top, right, bottom]` in PDF points.
    pub page_media_boxes: Vec<[f64; 4]>,
    /// CropBox per page as `[left, top, right, bottom]` in PDF points.
    pub page_crop_boxes: Vec<[f64; 4]>,
    /// Page display/transition tuples `[duration, transition, effect_duration]`.
    pub page_transitions: Vec<(f64, String, f64)>,
    /// Document-level named icons from `/Names /TorcularIcons`.
    pub icons: Vec<IconInfo>,
}

/// One document-level named icon exposed through `doc.icons` / `doc.getIcon`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IconInfo {
    pub name: String,
    /// Normalized source format (`png`, `jpeg`, …) when known.
    pub format: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Base64 data URI when the bytes are available in the current session.
    pub data: Option<String>,
}

/// Which `/AA` entry (or XFA script) is being run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Calculate,
    Format,
    Validate,
    Keystroke,
    /// An XFA JavaScript event evaluated through the same provider boundary.
    Xfa,
    /// Catalog `/OpenAction` JavaScript.
    OpenAction,
    /// Page `/AA /O` page-open JavaScript.
    PageOpen,
    /// Page `/AA /C` page-close JavaScript.
    PageClose,
    /// Catalog `/AA` document event (`WC`, `WS`, `DS`, `WP`, …).
    DocumentEvent,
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
            Self::OpenAction => "OpenAction",
            Self::PageOpen => "PageOpen",
            Self::PageClose => "PageClose",
            Self::DocumentEvent => "DocumentEvent",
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
            Self::OpenAction => "OpenAction",
            Self::PageOpen => "PageOpen",
            Self::PageClose => "PageClose",
            Self::DocumentEvent => "DocumentEvent",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Calculate => "calculate",
            Self::Format => "format",
            Self::Validate => "validate",
            Self::Keystroke => "keystroke",
            Self::Xfa => "xfa",
            Self::OpenAction => "open_action",
            Self::PageOpen => "page_open",
            Self::PageClose => "page_close",
            Self::DocumentEvent => "document_event",
        }
    }

    /// Acrobat's `event.type` for this action.
    pub fn event_type(self) -> &'static str {
        match self {
            Self::OpenAction | Self::DocumentEvent => "Doc",
            Self::PageOpen | Self::PageClose => "Page",
            _ => "Field",
        }
    }

    /// True for catalog page/document scripts whose target is the `doc` or
    /// `page` object rather than a field.
    pub fn is_document_or_page(self) -> bool {
        matches!(
            self,
            Self::OpenAction | Self::PageOpen | Self::PageClose | Self::DocumentEvent
        )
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

/// A host-supplied file resolved by path inside an Acrobat script program.
///
/// The script sandbox never opens files itself: hosts inject explicit bytes
/// (for example a browser file picker or an in-memory asset bundle) and
/// `buttonImportIcon` consumes only those registered paths.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostFile {
    /// Exact path the script passes to an Acrobat host-file API.
    pub path: String,
    /// Raw file bytes (PNG/JPEG artwork for button icons).
    pub bytes: Vec<u8>,
    /// Optional MIME/format hint (`png`, `image/jpeg`, …); empty lets the
    /// writer detect PNG/JPEG signatures.
    pub format: String,
}

impl HostFile {
    pub fn new(path: impl Into<String>, bytes: Vec<u8>) -> Self {
        Self {
            path: path.into(),
            bytes,
            format: String::new(),
        }
    }

    pub fn with_format(mut self, format: impl Into<String>) -> Self {
        self.format = format.into();
        self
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
    /// Explicit `event.name` override (document/page events).
    pub event_name: Option<String>,
    /// Explicit `event.type` override; defaults from [`ActionKind`].
    pub event_type: Option<String>,
    /// Total page count exposed as `doc.numPages`, when known.
    pub page_count: Option<u32>,
    /// Rich-text change segments (`event.richChange`).
    pub rich_change: Vec<String>,
    /// Rich-text change replacement (`event.richChangeEx`).
    pub rich_change_ex: Vec<String>,
    /// Rich-text value segments (`event.richValue`).
    pub rich_value: Vec<String>,
    /// Document metadata visible through `doc` / `doc.info`.
    pub document: DocumentMeta,
    /// Page word context for `doc.getPageNumWords` / `getPageNthWord` /
    /// `getPageNthWordQuads`; `None` makes those methods fail explicitly.
    pub pages: Option<Vec<PageText>>,
    /// Optional-content-group context for `doc.getOCGs` / `doc.getOCGByName`;
    /// `None` makes those methods fail explicitly.
    pub ocgs: Option<Vec<OcgInfo>>,
    pub ocg_order: Option<Vec<OcgOrderNode>>,
    /// Annotation context for `doc.getAnnots`; `None` makes that method fail.
    pub annotations: Option<Vec<AnnotInfo>>,
    /// Host-provided virtual files addressable by path from the script.
    pub host_files: Vec<HostFile>,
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
            event_name: None,
            event_type: None,
            page_count: None,
            rich_change: Vec::new(),
            rich_change_ex: Vec::new(),
            rich_value: Vec::new(),
            document: DocumentMeta::default(),
            pages: None,
            ocgs: None,
            ocg_order: None,
            annotations: None,
            host_files: Vec::new(),
        }
    }

    /// Event context for a catalog `/OpenAction` or document `/AA` script.
    pub fn document(kind: ActionKind, event_name: impl Into<String>) -> Self {
        Self::new("", JsValue::Null)
            .with_event_name(event_name)
            .with_event_type(kind.event_type())
    }

    /// Event context for a page `/AA` script (`page` is zero-based).
    pub fn page(kind: ActionKind, event_name: impl Into<String>, page: u32) -> Self {
        Self::new("", JsValue::Null)
            .with_event_name(event_name)
            .with_event_type(kind.event_type())
            .with_page(Some(page))
    }

    pub fn with_event_name(mut self, event_name: impl Into<String>) -> Self {
        self.event_name = Some(event_name.into());
        self
    }

    pub fn with_event_type(mut self, event_type: impl Into<String>) -> Self {
        self.event_type = Some(event_type.into());
        self
    }

    pub fn with_page_count(mut self, page_count: u32) -> Self {
        self.page_count = Some(page_count);
        self
    }

    pub fn with_rich_change<I, S>(mut self, values: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.rich_change = values.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_rich_change_ex<I, S>(mut self, values: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.rich_change_ex = values.into_iter().map(Into::into).collect();
        self
    }

    pub fn with_rich_value<I, S>(mut self, values: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.rich_value = values.into_iter().map(Into::into).collect();
        self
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

    pub fn with_document(mut self, document: DocumentMeta) -> Self {
        self.document = document;
        self
    }

    pub fn with_page_text(mut self, pages: Vec<PageText>) -> Self {
        self.pages = Some(pages);
        self
    }

    pub fn with_ocgs(mut self, ocgs: Vec<OcgInfo>) -> Self {
        self.ocgs = Some(ocgs);
        self
    }

    pub fn with_ocg_order(mut self, order: Vec<OcgOrderNode>) -> Self {
        self.ocg_order = Some(order);
        self
    }

    pub fn with_annotations(mut self, annotations: Vec<AnnotInfo>) -> Self {
        self.annotations = Some(annotations);
        self
    }

    /// Exposes explicit host bytes to Acrobat host-file APIs.  No filesystem
    /// or network access is implied; unregistered paths stay unresolved.
    pub fn with_host_files(mut self, files: Vec<HostFile>) -> Self {
        self.host_files = files;
        self
    }

    /// Adds one host-provided file path.
    pub fn with_host_file(mut self, file: HostFile) -> Self {
        self.host_files.push(file);
        self
    }
}

/// One extracted page word and the quadrilaterals covering it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageWord {
    pub text: String,
    /// Quadrilaterals in PDF user space, each `[x1, y1, x2, y2, x3, y3, x4, y4]`.
    pub quads: Vec<[f64; 8]>,
}

/// Word context for one zero-based page.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageText {
    pub words: Vec<PageWord>,
}

/// One annotation exposed through `doc.getAnnots`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnnotInfo {
    /// Zero-based page carrying the annotation.
    pub page: u32,
    /// Indirect annotation object id, when available.
    pub id: Option<(u32, u16)>,
    /// `/Subtype` (`Widget`, `Link`, `Highlight`, ...).
    pub subtype: String,
    /// PDF user-space rectangle `[left, bottom, right, top]`.
    pub rect: Option<[f64; 4]>,
    pub contents: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub name: Option<String>,
    pub opacity: Option<f32>,
    pub flags: u32,
    pub has_appearance: bool,
    pub color: Option<[f32; 3]>,
    pub fill_color: Option<[f32; 3]>,
    pub uri: Option<String>,
    pub border_width: Option<f32>,
    pub border_style: Option<String>,
    pub border_dash: Vec<f32>,
    pub border_radii: Option<[f32; 2]>,
    pub modification_date: Option<String>,
    pub quad_points: Vec<[f64; 2]>,
}

/// Signature metadata exposed by `field.signatureInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SignatureInfo {
    pub signed: bool,
    pub filter: Option<String>,
    pub sub_filter: Option<String>,
    pub signer_name: Option<String>,
    pub signing_time: Option<String>,
    pub reason: Option<String>,
    pub location: Option<String>,
    pub contact_info: Option<String>,
    pub byte_range: Vec<i64>,
    pub contents_len: usize,
}

/// One entry in the Acrobat OCG display-order array.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OcgOrderNode {
    Object(String),
    Label(String),
    Group(Vec<OcgOrderNode>),
}

/// One optional-content group visible through `doc.getOCGs`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OcgInfo {
    pub name: String,
    pub state: bool,
}

/// One optional-content visibility change requested by a script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OcgStateMutation {
    pub name: String,
    pub state: bool,
}

/// One widget control of a form field, for `field.getWidget(n)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldWidget {
    /// Zero-based page carrying the widget, when known.
    pub page: Option<u32>,
    /// Widget rectangle in PDF user space `[left, bottom, right, top]`.
    pub rect: Option<[f64; 4]>,
    /// `/AP /N` on-state name, when known.
    pub export_value: Option<String>,
    /// `/MK /R` widget rotation in degrees, when known.
    pub rotation: Option<i64>,
    /// Widget annotation `/F` flags, when known.
    pub annotation_flags: Option<u32>,
    /// Caption/mark colour from `/MK /C`.
    pub text_color: Option<[f32; 3]>,
    /// Background colour from `/MK /BG`.
    pub fill_color: Option<[f32; 3]>,
    /// Border colour from `/MK /BC`.
    pub border_color: Option<[f32; 3]>,
    /// Widget `/BS /W` border width in points.
    pub border_width: Option<f32>,
    /// Widget `/BS /S` border style.
    pub border_style: Option<String>,
    /// Normal button caption (`/MK /CA`).
    pub caption: Option<String>,
    /// Rollover button caption (`/MK /RC`).
    pub rollover_caption: Option<String>,
    /// Down button caption (`/MK /AC`).
    pub down_caption: Option<String>,
    pub icon: Option<String>,
    pub rollover_icon: Option<String>,
    pub down_icon: Option<String>,
}

impl FieldWidget {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_page(mut self, page: Option<u32>) -> Self {
        self.page = page;
        self
    }

    pub fn with_rect(mut self, rect: [f64; 4]) -> Self {
        self.rect = Some(rect);
        self
    }

    pub fn with_export_value(mut self, value: impl Into<String>) -> Self {
        self.export_value = Some(value.into());
        self
    }

    pub fn with_rotation(mut self, rotation: i64) -> Self {
        self.rotation = Some(rotation);
        self
    }

    pub fn with_annotation_flags(mut self, flags: u32) -> Self {
        self.annotation_flags = Some(flags);
        self
    }

    pub fn with_text_color(mut self, color: [f32; 3]) -> Self {
        self.text_color = Some(color);
        self
    }

    pub fn with_fill_color(mut self, color: [f32; 3]) -> Self {
        self.fill_color = Some(color);
        self
    }

    pub fn with_border_color(mut self, color: [f32; 3]) -> Self {
        self.border_color = Some(color);
        self
    }

    pub fn with_border_width(mut self, width: f32) -> Self {
        self.border_width = Some(width);
        self
    }

    pub fn with_border_style(mut self, style: impl Into<String>) -> Self {
        self.border_style = Some(style.into());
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
    /// Field rectangle in PDF user space `[left, bottom, right, top]`.
    pub rect: Option<[f64; 4]>,
    /// Alternate user-facing field name (`/TU`).
    pub user_name: Option<String>,
    /// Submission mapping name (`/TM`).
    pub submit_name: Option<String>,
    /// `/BS /W` border width in points.
    pub line_width: Option<f32>,
    /// Canonical `/BS /S` border style.
    pub border_style: Option<String>,
    /// Text colour from `/DA`, normalized to RGB.
    pub text_color: Option<[f32; 3]>,
    /// Background fill colour from `/MK /BG`.
    pub fill_color: Option<[f32; 3]>,
    /// Border colour from `/MK /BC`.
    pub border_color: Option<[f32; 3]>,
    /// `/Ff` ReadOnly bit.
    pub read_only: bool,
    /// `/Ff` Required bit.
    pub required: bool,
    /// `/DV` default value used by `doc.resetForm`.
    pub default_value: Option<JsValue>,
    /// `/RV` rich-text markup, when present.
    pub rich_text: Option<String>,
    /// Choice export values from `/Opt` in index order.
    pub options: Vec<String>,
    /// Choice display labels parallel to `options`.
    pub option_labels: Vec<String>,
    /// Zero-based selected choice indices from `/I`.
    pub selected_indices: Vec<usize>,
    /// Button widget export values (on-state names).
    pub export_values: Vec<String>,
    /// Raw `/Ff` flags (Radio/MultiSelect/RichText/…).
    pub flags: u32,
    /// `/MaxLen` character limit.
    pub max_len: Option<usize>,
    /// `/Q` text alignment (0 left, 1 centre, 2 right).
    pub alignment: Option<i64>,
    /// Inherited `/DA` default appearance string.
    pub default_appearance: Option<String>,
    /// Widget controls in field order.
    pub widgets: Vec<FieldWidget>,
    /// Annotation `/F` flags backing `field.display` / `hidden` / `print`.
    pub annotation_flags: Option<u32>,
    /// Initial `/AA` actions `(trigger, script)` in semantic order.
    pub actions: Vec<(String, String)>,
    /// Signature dictionary metadata for signature fields.
    pub signature: Option<SignatureInfo>,
}

impl FieldEntry {
    pub fn new(name: impl Into<String>, value: JsValue) -> Self {
        Self {
            name: name.into(),
            value,
            kind: FieldKind::Text,
            page: None,
            rect: None,
            user_name: None,
            submit_name: None,
            line_width: None,
            border_style: None,
            text_color: None,
            fill_color: None,
            border_color: None,
            read_only: false,
            required: false,
            default_value: None,
            rich_text: None,
            options: Vec::new(),
            option_labels: Vec::new(),
            selected_indices: Vec::new(),
            export_values: Vec::new(),
            flags: 0,
            max_len: None,
            alignment: None,
            default_appearance: None,
            widgets: Vec::new(),
            annotation_flags: None,
            actions: Vec::new(),
            signature: None,
        }
    }

    pub fn with_signature(mut self, signature: SignatureInfo) -> Self {
        self.signature = Some(signature);
        self
    }

    pub fn with_action(mut self, trigger: impl Into<String>, script: impl Into<String>) -> Self {
        self.actions.push((trigger.into(), script.into()));
        self
    }

    pub fn with_default_value(mut self, value: JsValue) -> Self {
        self.default_value = Some(value);
        self
    }

    pub fn with_rich_text(mut self, markup: impl Into<String>) -> Self {
        self.rich_text = Some(markup.into());
        self
    }

    pub fn with_options(mut self, options: Vec<String>) -> Self {
        self.option_labels = options.clone();
        self.options = options;
        self
    }

    pub fn with_option_labels(mut self, labels: Vec<String>) -> Self {
        self.option_labels = labels;
        self
    }

    pub fn with_items(mut self, options: Vec<String>, labels: Vec<String>) -> Self {
        self.options = options;
        self.option_labels = labels;
        self
    }

    pub fn with_selected_indices(mut self, indices: Vec<usize>) -> Self {
        self.selected_indices = indices;
        self
    }

    pub fn with_export_values(mut self, values: Vec<String>) -> Self {
        self.export_values = values;
        self
    }

    pub fn with_flags(mut self, flags: u32) -> Self {
        self.flags = flags;
        self
    }

    pub fn with_page(mut self, page: Option<u32>) -> Self {
        self.page = page;
        self
    }

    pub fn with_rect(mut self, rect: [f64; 4]) -> Self {
        self.rect = Some(rect);
        self
    }

    pub fn with_user_name(mut self, name: impl Into<String>) -> Self {
        self.user_name = Some(name.into());
        self
    }

    pub fn with_submit_name(mut self, name: impl Into<String>) -> Self {
        self.submit_name = Some(name.into());
        self
    }

    pub fn with_line_width(mut self, width: f32) -> Self {
        self.line_width = Some(width);
        self
    }

    pub fn with_border_style(mut self, style: impl Into<String>) -> Self {
        self.border_style = Some(style.into());
        self
    }

    pub fn with_text_color(mut self, color: [f32; 3]) -> Self {
        self.text_color = Some(color);
        self
    }

    pub fn with_fill_color(mut self, color: [f32; 3]) -> Self {
        self.fill_color = Some(color);
        self
    }

    pub fn with_border_color(mut self, color: [f32; 3]) -> Self {
        self.border_color = Some(color);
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

    pub fn with_max_len(mut self, max_len: usize) -> Self {
        self.max_len = Some(max_len);
        self
    }

    pub fn with_alignment(mut self, alignment: i64) -> Self {
        self.alignment = Some(alignment);
        self
    }

    pub fn with_default_appearance(mut self, appearance: impl Into<String>) -> Self {
        self.default_appearance = Some(appearance.into());
        self
    }

    pub fn with_widgets(mut self, widgets: Vec<FieldWidget>) -> Self {
        self.widgets = widgets;
        self
    }

    pub fn with_annotation_flags(mut self, flags: u32) -> Self {
        self.annotation_flags = Some(flags);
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

/// One host-visible side effect requested by a script
/// (`app.launchURL`, `doc.submitForm`, `doc.print`, timers, …).  Nothing is
/// executed here; callers decide what, if anything, to perform.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionEffect {
    pub kind: String,
    pub target: Option<String>,
    pub detail: Option<String>,
}

/// One page-box edit requested by `doc.setPageBoxes`.
#[derive(Clone, Debug, PartialEq)]
pub struct PageBoxEdit {
    /// Canonical box name (`Media`, `Crop`, `Trim`, `Bleed`, `Art`).
    pub box_name: String,
    /// Zero-based inclusive page range.
    pub start: u32,
    pub end: u32,
    /// PDF rectangle `[left, bottom, right, top]` in points.
    pub rect: [f64; 4],
}

/// One structural page edit requested by `doc.deletePages`/`doc.movePage`.
#[derive(Clone, Debug, PartialEq)]
pub enum PageEdit {
    Delete { start: u32, end: u32 },
    Move { page: u32, new_index: u32 },
    New { page: i32, width: f64, height: f64 },
    Rotate { start: u32, end: u32, rotation: i32 },
    Labels { labels: Vec<String> },
    TabOrder { page: u32, order: String },
    PageAction { page: u32, trigger: String, script: String, remove: bool },
    Transitions {
        start: u32,
        end: u32,
        remove: bool,
        duration: f64,
        transition: String,
        trans_duration: f64,
    },
    Flatten { start: u32, end: u32 },
}

/// One document-level `/AA` JavaScript action edit (`WillClose` etc.).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentActionEdit {
    pub trigger: String,
    pub script: String,
    pub remove: bool,
}

/// One document-level JavaScript name-tree edit (`doc.addScript`/`removeScript`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentScriptEdit {
    pub name: String,
    pub script: String,
    pub remove: bool,
}

/// A text watermark requested through `doc.addWatermarkFromText`.
#[derive(Clone, Debug, PartialEq)]
pub struct TextWatermarkEdit {
    pub text: String,
    pub font_size: f64,
    pub color: [f32; 3],
    /// Zero-based inclusive page range; `None` means all pages.
    pub start: Option<u32>,
    pub end: Option<u32>,
    pub on_top: bool,
    pub on_screen: bool,
    pub on_print: bool,
    pub fixed_print: bool,
    pub rotation: f64,
    pub opacity: f32,
    pub scale: f64,
    pub horiz_align: String,
    pub vert_align: String,
    pub horiz_offset: f64,
    pub vert_offset: f64,
    pub percentage: bool,
    pub text_align: String,
}

/// An image watermark requested through `doc.addWatermarkFromFile`.
#[derive(Clone, Debug, PartialEq)]
pub struct ImageWatermarkEdit {
    /// Host-registered file path; resolved to PNG/JPEG bytes at save time.
    pub path: String,
    pub start: Option<u32>,
    pub end: Option<u32>,
    pub on_top: bool,
    pub on_screen: bool,
    pub on_print: bool,
    pub fixed_print: bool,
    pub source_page: u32,
    pub rotation: f64,
    pub opacity: f32,
    pub scale: f64,
    pub horiz_align: String,
    pub vert_align: String,
    pub horiz_offset: f64,
    pub vert_offset: f64,
    pub percentage: bool,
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
    /// Side effects requested by the script (recorded, never executed).
    pub effects: Vec<ActionEffect>,
    /// True when the script called `doc.calculateNow()` or `doc.resetForm()`.
    pub calculate_now: bool,
    /// Field and widget property mutations written by the script.
    pub mutations: Vec<FieldMutation>,
    /// Optional-content visibility changes written by the script.
    pub ocg_mutations: Vec<OcgStateMutation>,
    /// Document `/Info` edits written through `doc.info` (`creation_date` /
    /// `modification_date` keys match [`DocumentMeta`]).
    pub info_edits: Vec<(String, String)>,
    /// Page box edits requested through `doc.setPageBoxes`.
    pub page_box_edits: Vec<PageBoxEdit>,
    /// Structural page edits requested through `doc.deletePages`/`movePage`.
    pub page_edits: Vec<PageEdit>,
    /// Annotation property edits requested through `Annot.setProps`.
    pub annotation_edits: Vec<AnnotationEdit>,
    /// Document-level `/AA` JavaScript action edits (`doc.setAction`).
    pub document_actions: Vec<DocumentActionEdit>,
    /// Document-level `/Names /JavaScript` script edits.
    pub document_scripts: Vec<DocumentScriptEdit>,
    /// OCG display-order update requested through `doc.setOCGOrder`.
    pub ocg_order: Option<Vec<OcgOrderNode>>,
    /// Text watermarks requested through `doc.addWatermarkFromText`.
    pub watermarks: Vec<TextWatermarkEdit>,
    /// Image watermarks requested through `doc.addWatermarkFromFile`.
    pub image_watermarks: Vec<ImageWatermarkEdit>,
    /// Document-level named-icon edits from `doc.importIcon`/`addIcon`/
    /// `removeIcon`.
    pub icon_edits: Vec<DocumentIconEdit>,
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

fn push_js_color(program: &mut String, key: &str, color: [f32; 3]) {
    program.push_str(", ");
    program.push_str(key);
    program.push_str(": [");
    for (index, component) in color.iter().enumerate() {
        if index > 0 {
            program.push_str(", ");
        }
        program.push_str(&JsValue::Number(f64::from(*component)).js_literal());
    }
    program.push(']');
}

fn push_widget_color_array(
    program: &mut String,
    name: &str,
    key: &str,
    colors: &[Option<[f32; 3]>],
) {
    if colors.iter().all(Option::is_none) {
        return;
    }
    program.push_str("__fields[");
    program.push_str(name);
    program.push_str("].");
    program.push_str(key);
    program.push_str(" = [");
    for (index, color) in colors.iter().enumerate() {
        if index > 0 {
            program.push_str(", ");
        }
        match color {
            Some([r, g, b]) => {
                program.push('[');
                program.push_str(&JsValue::Number(f64::from(*r)).js_literal());
                program.push_str(", ");
                program.push_str(&JsValue::Number(f64::from(*g)).js_literal());
                program.push_str(", ");
                program.push_str(&JsValue::Number(f64::from(*b)).js_literal());
                program.push(']');
            }
            None => program.push_str("null"),
        }
    }
    program.push_str("];\n");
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
        if let Some(rect) = field.rect {
            program.push_str(", rect: [");
            for (index, component) in rect.iter().enumerate() {
                if index > 0 {
                    program.push_str(", ");
                }
                program.push_str(&JsValue::Number(*component).js_literal());
            }
            program.push(']');
        }
        if let Some(user_name) = &field.user_name {
            program.push_str(", user_name: ");
            program.push_str(&JsValue::String(user_name.clone()).js_literal());
        }
        if let Some(submit_name) = &field.submit_name {
            program.push_str(", submit_name: ");
            program.push_str(&JsValue::String(submit_name.clone()).js_literal());
        }
        if let Some(line_width) = field.line_width {
            program.push_str(", line_width: ");
            program.push_str(&JsValue::Number(f64::from(line_width)).js_literal());
        }
        if let Some(border_style) = &field.border_style {
            program.push_str(", border_style: ");
            program.push_str(&JsValue::String(border_style.clone()).js_literal());
        }
        if let Some(color) = field.text_color {
            push_js_color(&mut program, "text_color", color);
        }
        if let Some(color) = field.fill_color {
            push_js_color(&mut program, "fill_color", color);
        }
        if let Some(color) = field.border_color {
            push_js_color(&mut program, "border_color", color);
            push_js_color(&mut program, "stroke_color", color);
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
    for field in fields {
        let name = JsValue::String(field.name.clone()).js_literal();
        if field.flags != 0 {
            program.push_str("__fields[");
            program.push_str(&name);
            program.push_str("].flags = ");
            program.push_str(&field.flags.to_string());
            program.push_str(";\n");
        }
        if let Some(default_value) = &field.default_value {
            program.push_str("__fields[");
            program.push_str(&name);
            program.push_str("].default_value = ");
            program.push_str(&default_value.js_literal());
            program.push_str(";\n__fields[");
            program.push_str(&name);
            program.push_str("].has_default = true;\n");
        }
        if let Some(rich_text) = &field.rich_text {
            program.push_str("__fields[");
            program.push_str(&name);
            program.push_str("].rich_text = ");
            program.push_str(&JsValue::String(rich_text.clone()).js_literal());
            program.push_str(";\n");
        }
        let item_count = field.options.len().max(field.option_labels.len());
        if item_count > 0 {
            program.push_str("__fields[");
            program.push_str(&name);
            program.push_str("].items = [");
            for index in 0..item_count {
                if index > 0 {
                    program.push_str(", ");
                }
                let export = field
                    .options
                    .get(index)
                    .cloned()
                    .or_else(|| field.option_labels.get(index).cloned())
                    .unwrap_or_default();
                let display = field
                    .option_labels
                    .get(index)
                    .cloned()
                    .unwrap_or_else(|| export.clone());
                program.push_str("{ displayValue: ");
                program.push_str(&JsValue::String(display).js_literal());
                program.push_str(", exportValue: ");
                program.push_str(&JsValue::String(export).js_literal());
                program.push_str(" }");
            }
            program.push_str("];\n");
        }
        if !field.export_values.is_empty() {
            program.push_str("__fields[");
            program.push_str(&name);
            program.push_str("].export_values = [");
            for (index, value) in field.export_values.iter().enumerate() {
                if index > 0 {
                    program.push_str(", ");
                }
                program.push_str(&JsValue::String(value.clone()).js_literal());
            }
            program.push_str("];\n");
        }
        if !field.selected_indices.is_empty() {
            program.push_str("__fields[");
            program.push_str(&name);
            program.push_str("].selected_indices = [");
            for (index, selected) in field.selected_indices.iter().enumerate() {
                if index > 0 {
                    program.push_str(", ");
                }
                program.push_str(&selected.to_string());
            }
            program.push_str("];\n");
        }
        if let Some(max_len) = field.max_len {
            program.push_str("__fields[");
            program.push_str(&name);
            program.push_str("].max_len = ");
            program.push_str(&max_len.to_string());
            program.push_str(";\n");
        }
        if let Some(alignment) = field.alignment {
            program.push_str("__fields[");
            program.push_str(&name);
            program.push_str("].alignment = ");
            program.push_str(&alignment.to_string());
            program.push_str(";\n");
        }
        if let Some(appearance) = &field.default_appearance {
            program.push_str("__fields[");
            program.push_str(&name);
            program.push_str("].default_appearance = ");
            program.push_str(&JsValue::String(appearance.clone()).js_literal());
            program.push_str(";\n");
        }
        if let Some(annotation_flags) = field.annotation_flags {
            program.push_str("__fields[");
            program.push_str(&name);
            program.push_str("].annotation_flags = ");
            program.push_str(&annotation_flags.to_string());
            program.push_str(";\n");
        }
        if let Some(signature) = &field.signature {
            program.push_str("__fields[");
            program.push_str(&name);
            program.push_str("].signature = { signed: ");
            program.push_str(if signature.signed { "true" } else { "false" });
            program.push_str(", filter: ");
            program.push_str(&js_optional_string(signature.filter.as_deref()));
            program.push_str(", sub_filter: ");
            program.push_str(&js_optional_string(signature.sub_filter.as_deref()));
            program.push_str(", signer_name: ");
            program.push_str(&js_optional_string(signature.signer_name.as_deref()));
            program.push_str(", signing_time: ");
            program.push_str(&js_optional_string(signature.signing_time.as_deref()));
            program.push_str(", reason: ");
            program.push_str(&js_optional_string(signature.reason.as_deref()));
            program.push_str(", location: ");
            program.push_str(&js_optional_string(signature.location.as_deref()));
            program.push_str(", contact_info: ");
            program.push_str(&js_optional_string(signature.contact_info.as_deref()));
            program.push_str(", byte_range: [");
            for (index, value) in signature.byte_range.iter().enumerate() {
                if index > 0 {
                    program.push_str(", ");
                }
                program.push_str(&value.to_string());
            }
            program.push_str("], contents_len: ");
            program.push_str(&signature.contents_len.to_string());
            program.push_str(" };\n");
        }
        if !field.actions.is_empty() {
            program.push_str("__fields[");
            program.push_str(&name);
            program.push_str("].actions = Object.create(null);\n");
            for (trigger, script) in &field.actions {
                program.push_str("__fields[");
                program.push_str(&name);
                program.push_str("].actions[");
                program.push_str(&JsValue::String(trigger.clone()).js_literal());
                program.push_str("] = [");
                program.push_str(&JsValue::String(script.clone()).js_literal());
                program.push_str("];\n");
            }
        }
        if !field.widgets.is_empty() {
            program.push_str("__fields[");
            program.push_str(&name);
            program.push_str("].widgets = [");
            for (index, widget) in field.widgets.iter().enumerate() {
                if index > 0 {
                    program.push_str(", ");
                }
                program.push_str("{ page: ");
                match widget.page {
                    Some(page) => program.push_str(&page.to_string()),
                    None => program.push_str("null"),
                }
                program.push_str(", rect: ");
                match widget.rect {
                    Some(rect) => {
                        program.push('[');
                        for (component_index, component) in rect.iter().enumerate() {
                            if component_index > 0 {
                                program.push_str(", ");
                            }
                            program.push_str(&JsValue::Number(*component).js_literal());
                        }
                        program.push(']');
                    }
                    None => program.push_str("null"),
                }
                program.push_str(", export_value: ");
                match &widget.export_value {
                    Some(value) => program.push_str(&JsValue::String(value.clone()).js_literal()),
                    None => program.push_str("null"),
                }
                if let Some(rotation) = widget.rotation {
                    program.push_str(", rotation: ");
                    program.push_str(&rotation.to_string());
                }
                if let Some(annotation_flags) = widget.annotation_flags {
                    program.push_str(", annotation_flags: ");
                    program.push_str(&annotation_flags.to_string());
                }
                program.push_str(" }");
            }
            program.push_str("];\n");
            let captions: Vec<[Option<String>; 3]> = field
                .widgets
                .iter()
                .map(|widget| {
                    [
                        widget.caption.clone(),
                        widget.rollover_caption.clone(),
                        widget.down_caption.clone(),
                    ]
                })
                .collect();
            if captions.iter().any(|faces| faces.iter().any(Option::is_some)) {
                let first = &captions[0];
                program.push_str("__fields[");
                program.push_str(&name);
                program.push_str("].button_captions = [");
                for (face, caption) in first.iter().enumerate() {
                    if face > 0 {
                        program.push_str(", ");
                    }
                    match caption {
                        Some(caption) => {
                            program.push_str(&JsValue::String(caption.clone()).js_literal())
                        }
                        None => program.push_str("null"),
                    }
                }
                program.push_str("];\n");
                program.push_str("__fields[");
                program.push_str(&name);
                program.push_str("].widget_captions = [");
                for (index, faces) in captions.iter().enumerate() {
                    if index > 0 {
                        program.push_str(", ");
                    }
                    match &faces[0] {
                        Some(caption) => {
                            program.push_str(&JsValue::String(caption.clone()).js_literal())
                        }
                        None => program.push_str("null"),
                    }
                }
                program.push_str("];\n");
            }
            let icons: Vec<[Option<String>; 3]> = field
                .widgets
                .iter()
                .map(|widget| {
                    [
                        widget.icon.clone(),
                        widget.rollover_icon.clone(),
                        widget.down_icon.clone(),
                    ]
                })
                .collect();
            if icons.iter().any(|faces| faces.iter().any(Option::is_some)) {
                let first = &icons[0];
                program.push_str("__fields[");
                program.push_str(&name);
                program.push_str("].button_icons = [");
                for (face, icon) in first.iter().enumerate() {
                    if face > 0 {
                        program.push_str(", ");
                    }
                    match icon {
                        Some(icon) => program.push_str(&JsValue::String(icon.clone()).js_literal()),
                        None => program.push_str("null"),
                    }
                }
                program.push_str("];\n");
                program.push_str("__fields[");
                program.push_str(&name);
                program.push_str("].widget_icons = [");
                for (index, faces) in icons.iter().enumerate() {
                    if index > 0 {
                        program.push_str(", ");
                    }
                    match &faces[0] {
                        Some(icon) => program.push_str(&JsValue::String(icon.clone()).js_literal()),
                        None => program.push_str("null"),
                    }
                }
                program.push_str("];\n");
            }
            let text_colors: Vec<Option<[f32; 3]>> =
                field.widgets.iter().map(|widget| widget.text_color).collect();
            let fill_colors: Vec<Option<[f32; 3]>> =
                field.widgets.iter().map(|widget| widget.fill_color).collect();
            let border_colors: Vec<Option<[f32; 3]>> =
                field.widgets.iter().map(|widget| widget.border_color).collect();
            push_widget_color_array(&mut program, &name, "widget_colors", &text_colors);
            push_widget_color_array(&mut program, &name, "widget_backgrounds", &fill_colors);
            push_widget_color_array(&mut program, &name, "widget_borders", &border_colors);
            if field.widgets.iter().any(|widget| widget.border_width.is_some()) {
                program.push_str("__fields[");
                program.push_str(&name);
                program.push_str("].widget_line_widths = [");
                for (index, widget) in field.widgets.iter().enumerate() {
                    if index > 0 {
                        program.push_str(", ");
                    }
                    match widget.border_width {
                        Some(width) => program.push_str(&JsValue::Number(f64::from(width)).js_literal()),
                        None => program.push_str("null"),
                    }
                }
                program.push_str("];\n");
            }
            if field.widgets.iter().any(|widget| widget.border_style.is_some()) {
                program.push_str("__fields[");
                program.push_str(&name);
                program.push_str("].widget_border_styles = [");
                for (index, widget) in field.widgets.iter().enumerate() {
                    if index > 0 {
                        program.push_str(", ");
                    }
                    match &widget.border_style {
                        Some(style) => program.push_str(&JsValue::String(style.clone()).js_literal()),
                        None => program.push_str("null"),
                    }
                }
                program.push_str("];\n");
            }
        }
    }

    let current_literal = JsValue::String(event.name.clone()).js_literal();
    program.push_str("var __current_name = ");
    program.push_str(&current_literal);
    program.push_str(";\nvar __current_type = ");
    program.push_str(&JsValue::String(event.field_type.clone()).js_literal());
    program.push_str(";\nvar __current_page = ");
    program.push_str(&event.page.unwrap_or(0).to_string());
    let page_count = event
        .page_count
        .unwrap_or_else(|| {
            let max_page = event
                .page
                .into_iter()
                .chain(fields.iter().filter_map(|field| field.page))
                .max()
                .unwrap_or(0);
            max_page.saturating_add(1)
        })
        .max(1);
    program.push_str(";\nvar __num_pages = ");
    program.push_str(&page_count.to_string());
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
    program.push_str("var __doc_meta = { title: ");
    program.push_str(&JsValue::String(event.document.title.clone()).js_literal());
    program.push_str(", author: ");
    program.push_str(&JsValue::String(event.document.author.clone()).js_literal());
    program.push_str(", subject: ");
    program.push_str(&JsValue::String(event.document.subject.clone()).js_literal());
    program.push_str(", keywords: ");
    program.push_str(&JsValue::String(event.document.keywords.clone()).js_literal());
    program.push_str(", creator: ");
    program.push_str(&JsValue::String(event.document.creator.clone()).js_literal());
    program.push_str(", producer: ");
    program.push_str(&JsValue::String(event.document.producer.clone()).js_literal());
    program.push_str(", creation_date: ");
    program.push_str(&JsValue::String(event.document.creation_date.clone()).js_literal());
    program.push_str(", modification_date: ");
    program.push_str(&JsValue::String(event.document.modification_date.clone()).js_literal());
    program.push_str(", file_name: ");
    program.push_str(&JsValue::String(event.document.file_name.clone()).js_literal());
    program.push_str(", file_size: ");
    program.push_str(&JsValue::Number(event.document.file_size).js_literal());
    program.push_str(", url: ");
    program.push_str(&JsValue::String(event.document.url.clone()).js_literal());
    program.push_str(", path: ");
    program.push_str(&JsValue::String(event.document.path.clone()).js_literal());
    program.push_str(", page_labels: ");
    program.push_str(&js_string_array(&event.document.page_labels));
    program.push_str(", page_rotations: [");
    for (index, rotation) in event.document.page_rotations.iter().enumerate() {
        if index > 0 {
            program.push_str(", ");
        }
        program.push_str(&rotation.to_string());
    }
    program.push_str("], page_media_boxes: ");
    program.push_str(&js_page_boxes(&event.document.page_media_boxes));
    program.push_str(", page_crop_boxes: ");
    program.push_str(&js_page_boxes(&event.document.page_crop_boxes));
    program.push_str(", page_transitions: [");
    for (index, (duration, transition, trans_duration)) in
        event.document.page_transitions.iter().enumerate()
    {
        if index > 0 {
            program.push_str(", ");
        }
        program.push('[');
        program.push_str(&JsValue::Number(*duration).js_literal());
        program.push_str(", ");
        program.push_str(&JsValue::String(transition.clone()).js_literal());
        program.push_str(", ");
        program.push_str(&JsValue::Number(*trans_duration).js_literal());
        program.push(']');
    }
    program.push_str("]");
    program.push_str(", icons: ");
    program.push_str(&js_icons_literal(&event.document.icons));
    program.push_str(" };\nvar __initial_dirty = ");
    program.push_str(if event.document.dirty {
        "true"
    } else {
        "false"
    });
    program.push_str(";\nvar __page_text = ");
    match &event.pages {
        Some(pages) => program.push_str(&js_page_text_literal(pages)),
        None => program.push_str("null"),
    }
    program.push_str(";\nvar __ocgs = ");
    match &event.ocgs {
        Some(ocgs) => program.push_str(&js_ocgs_literal(ocgs)),
        None => program.push_str("null"),
    }
    program.push_str(";\nvar __ocg_order = ");
    match &event.ocg_order {
        Some(order) => program.push_str(&js_ocg_order_literal(order)),
        None => program.push_str("null"),
    }
    program.push_str(";\nvar __annotations = ");
    match &event.annotations {
        Some(annotations) => program.push_str(&js_annotations_literal(annotations)),
        None => program.push_str("null"),
    }
    program.push_str(";\nvar __host_files = Object.create(null);\n");
    for file in &event.host_files {
        program.push_str("__host_files[");
        program.push_str(&JsValue::String(file.path.clone()).js_literal());
        program.push_str("] = ");
        program.push_str(&JsValue::String(host_file_data_uri(file)).js_literal());
        program.push_str(";\n");
    }
    program.push_str(crate::runtime_js::runtime_js());

    // `event` mirrors the pdf.js/ Acrobat field event.  Calculate starts with
    // a null value so "script did not set it" is distinguishable.
    let initial_value = if kind == ActionKind::Calculate {
        JsValue::Null
    } else {
        event.value.clone()
    };
    let rich_value = if event.rich_value.is_empty() {
        fields
            .iter()
            .find(|field| field.name == event.name)
            .and_then(|field| field.rich_text.clone())
            .map(|markup| vec![markup])
            .unwrap_or_default()
    } else {
        event.rich_value.clone()
    };
    let event_name = event
        .event_name
        .clone()
        .unwrap_or_else(|| kind.event_name().to_string());
    let event_type = event
        .event_type
        .clone()
        .unwrap_or_else(|| kind.event_type().to_string());
    program.push_str("var __event_value = ");
    program.push_str(&initial_value.js_literal());
    program.push_str(";\n__event_rich_value = ");
    program.push_str(&js_string_array(&rich_value));
    program.push_str(";\nvar event = {\n");
    program.push_str("  change: ");
    program.push_str(&JsValue::String(event.change.clone()).js_literal());
    program.push_str(",\n  changeEx: null,\n  commitKey: 0,\n  fieldFull: false,\n  keyDown: false,\n  modifier: false,\n  name: ");
    program.push_str(&JsValue::String(event_name).js_literal());
    program.push_str(",\n  rc: true,\n  richChange: ");
    program.push_str(&js_string_array(&event.rich_change));
    program.push_str(",\n  richChangeEx: ");
    program.push_str(&js_string_array(&event.rich_change_ex));
    program.push_str(",\n  richValue: ");
    program.push_str(&js_string_array(&rich_value));
    program.push_str(",\n  selEnd: ");
    program.push_str(&event.sel_end.to_string());
    program.push_str(",\n  selStart: ");
    program.push_str(&event.sel_start.to_string());
    program.push_str(",\n  shift: false,\n  targetName: ");
    program.push_str(&JsValue::String(event.target_name.clone()).js_literal());
    program.push_str(",\n  type: ");
    program.push_str(&JsValue::String(event_type).js_literal());
    program.push_str(",\n  value: ");
    program.push_str(&initial_value.js_literal());
    program.push_str(",\n  willCommit: ");
    program.push_str(if event.will_commit { "true" } else { "false" });
    program.push_str(",\n};\n");
    program.push_str("Object.defineProperty(event, \"value\", { enumerable: true, configurable: true, get: function () { return __event_value; }, set: function (value) { __setEventValue(value); } });\n");
    program.push_str("Object.defineProperty(event, \"richValue\", { enumerable: true, configurable: true, get: function () { return __event_rich_value; }, set: function (value) { __setEventRichValue(value); } });\n");

    program.push_str("var __field = __fieldObject(__current_name);\n");
    program.push_str("var page = { pageNum: ");
    program.push_str(&event.page.unwrap_or(0).to_string());
    program.push_str(" };\n");
    program.push_str("page.getField = getField;\n");
    program.push_str("page.getFieldNames = doc.getFieldNames;\n");
    program.push_str("page.getNthFieldName = doc.getNthFieldName;\n");
    program.push_str("page.numFields = __field_names.length;\n");
    program.push_str("page.numPages = __num_pages;\n");
    program.push_str("page.getPageNum = doc.getPageNum;\n");
    program.push_str("page.getPageCount = doc.getPageCount;\n");
    program.push_str("page.rotation = doc.getPageRotation(page.pageNum);\n");
    program.push_str("page.getAnnots = doc.getAnnots;\n");
    program.push_str("page.getPageBox = doc.getPageBox;\n");
    program.push_str("page.getPageBoxes = doc.getPageBoxes;\n");
    program.push_str("page.getPageLabel = doc.getPageLabel;\n");
    program.push_str("page.doc = doc;\n");
    if matches!(kind, ActionKind::OpenAction | ActionKind::DocumentEvent) {
        program.push_str("event.target = doc;\nevent.source = doc;\nvar __this = doc;\n");
    } else if matches!(kind, ActionKind::PageOpen | ActionKind::PageClose) {
        program.push_str("event.target = page;\nevent.source = page;\nvar __this = page;\n");
    } else {
        program
            .push_str("event.target = __field;\nevent.source = __field;\nvar __this = __field;\n");
    }

    program.push_str("(function () {\n");
    program.push_str(script);
    program.push_str("\n}).call(__this);\n");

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

fn js_string_array(values: &[String]) -> String {
    let mut out = String::from("[");
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        out.push_str(&JsValue::String(value.clone()).js_literal());
    }
    out.push(']');
    out
}

fn js_page_boxes(boxes: &[[f64; 4]]) -> String {
    let mut out = String::from("[");
    for (index, page_box) in boxes.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        out.push('[');
        for (component_index, component) in page_box.iter().enumerate() {
            if component_index > 0 {
                out.push_str(", ");
            }
            out.push_str(&JsValue::Number(*component).js_literal());
        }
        out.push(']');
    }
    out.push(']');
    out
}

fn js_page_text_literal(pages: &[PageText]) -> String {
    let mut out = String::from("[");
    for (page_index, page) in pages.iter().enumerate() {
        if page_index > 0 {
            out.push_str(", ");
        }
        out.push_str("{ words: [");
        for (word_index, word) in page.words.iter().enumerate() {
            if word_index > 0 {
                out.push_str(", ");
            }
            out.push_str("{ text: ");
            out.push_str(&JsValue::String(word.text.clone()).js_literal());
            out.push_str(", quads: [");
            for (quad_index, quad) in word.quads.iter().enumerate() {
                if quad_index > 0 {
                    out.push_str(", ");
                }
                out.push('[');
                for (component_index, component) in quad.iter().enumerate() {
                    if component_index > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&JsValue::Number(*component).js_literal());
                }
                out.push(']');
            }
            out.push_str("] }");
        }
        out.push_str("] }");
    }
    out.push(']');
    out
}

fn js_optional_number(value: Option<f64>) -> String {
    value.map_or_else(|| "null".to_string(), |number| JsValue::Number(number).js_literal())
}

fn js_optional_string(value: Option<&str>) -> String {
    value.map_or_else(|| "null".to_string(), |text| JsValue::String(text.to_string()).js_literal())
}

fn js_annotations_literal(annotations: &[AnnotInfo]) -> String {
    let mut out = String::from("[");
    for (index, annotation) in annotations.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        out.push_str("{ page: ");
        out.push_str(&annotation.page.to_string());
        out.push_str(", id: ");
        match annotation.id {
            Some((object_id, generation)) => {
                out.push('[');
                out.push_str(&object_id.to_string());
                out.push_str(", ");
                out.push_str(&generation.to_string());
                out.push(']');
            }
            None => out.push_str("null"),
        }
        out.push_str(", subtype: ");
        out.push_str(&JsValue::String(annotation.subtype.clone()).js_literal());
        out.push_str(", rect: ");
        match annotation.rect {
            Some(rect) => {
                out.push('[');
                for (component_index, component) in rect.iter().enumerate() {
                    if component_index > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&JsValue::Number(*component).js_literal());
                }
                out.push(']');
            }
            None => out.push_str("null"),
        }
        out.push_str(", contents: ");
        out.push_str(&js_optional_string(annotation.contents.as_deref()));
        out.push_str(", author: ");
        out.push_str(&js_optional_string(annotation.author.as_deref()));
        out.push_str(", subject: ");
        out.push_str(&js_optional_string(annotation.subject.as_deref()));
        out.push_str(", name: ");
        out.push_str(&js_optional_string(annotation.name.as_deref()));
        out.push_str(", opacity: ");
        out.push_str(&js_optional_number(annotation.opacity.map(f64::from)));
        out.push_str(", flags: ");
        out.push_str(&annotation.flags.to_string());
        out.push_str(", has_appearance: ");
        out.push_str(if annotation.has_appearance { "true" } else { "false" });
        out.push_str(", color: ");
        match annotation.color {
            Some([red, green, blue]) => out.push_str(&format!(
                "[{}, {}, {}]",
                JsValue::Number(f64::from(red)).js_literal(),
                JsValue::Number(f64::from(green)).js_literal(),
                JsValue::Number(f64::from(blue)).js_literal()
            )),
            None => out.push_str("null"),
        }
        out.push_str(", fill_color: ");
        match annotation.fill_color {
            Some([red, green, blue]) => out.push_str(&format!(
                "[{}, {}, {}]",
                JsValue::Number(f64::from(red)).js_literal(),
                JsValue::Number(f64::from(green)).js_literal(),
                JsValue::Number(f64::from(blue)).js_literal()
            )),
            None => out.push_str("null"),
        }
        out.push_str(", uri: ");
        out.push_str(&js_optional_string(annotation.uri.as_deref()));
        out.push_str(", border_width: ");
        out.push_str(&js_optional_number(annotation.border_width.map(f64::from)));
        out.push_str(", border_style: ");
        out.push_str(&js_optional_string(annotation.border_style.as_deref()));
        out.push_str(", border_dash: [");
        for (dash_index, dash) in annotation.border_dash.iter().enumerate() {
            if dash_index > 0 {
                out.push_str(", ");
            }
            out.push_str(&JsValue::Number(f64::from(*dash)).js_literal());
        }
        out.push_str("], border_radii: ");
        match annotation.border_radii {
            Some([horizontal, vertical]) => out.push_str(&format!(
                "[{}, {}]",
                JsValue::Number(f64::from(horizontal)).js_literal(),
                JsValue::Number(f64::from(vertical)).js_literal()
            )),
            None => out.push_str("null"),
        }
        out.push_str(", modification_date: ");
        out.push_str(&js_optional_string(annotation.modification_date.as_deref()));
        out.push_str(", quad_points: [");
        for (point_index, [x, y]) in annotation.quad_points.iter().enumerate() {
            if point_index > 0 {
                out.push_str(", ");
            }
            out.push('[');
            out.push_str(&JsValue::Number(*x).js_literal());
            out.push_str(", ");
            out.push_str(&JsValue::Number(*y).js_literal());
            out.push(']');
        }
        out.push_str("] }");
    }
    out.push(']');
    out
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    let mut chunks = bytes.chunks_exact(3);
    for chunk in &mut chunks {
        let value = (u32::from(chunk[0]) << 16) | (u32::from(chunk[1]) << 8) | u32::from(chunk[2]);
        out.push(TABLE[((value >> 18) & 63) as usize] as char);
        out.push(TABLE[((value >> 12) & 63) as usize] as char);
        out.push(TABLE[((value >> 6) & 63) as usize] as char);
        out.push(TABLE[(value & 63) as usize] as char);
    }
    let tail = chunks.remainder();
    if tail.len() == 1 {
        let value = u32::from(tail[0]) << 16;
        out.push(TABLE[((value >> 18) & 63) as usize] as char);
        out.push(TABLE[((value >> 12) & 63) as usize] as char);
        out.push('=');
        out.push('=');
    } else if tail.len() == 2 {
        let value = (u32::from(tail[0]) << 16) | (u32::from(tail[1]) << 8);
        out.push(TABLE[((value >> 18) & 63) as usize] as char);
        out.push(TABLE[((value >> 12) & 63) as usize] as char);
        out.push(TABLE[((value >> 6) & 63) as usize] as char);
        out.push('=');
    }
    out
}

fn host_file_data_uri(file: &HostFile) -> String {
    let format = file.format.trim().to_ascii_lowercase();
    let mime = match format.as_str() {
        "png" | "image/png" => "image/png",
        "jpg" | "jpeg" | "pjpeg" | "image/jpg" | "image/jpeg" | "image/pjpeg" => "image/jpeg",
        "pdf" | "application/pdf" => "application/pdf",
        _ => "",
    };
    let mut out = String::with_capacity(24 + file.bytes.len().div_ceil(3) * 4);
    out.push_str("data:");
    out.push_str(mime);
    out.push_str(";base64,");
    out.push_str(&encode_base64(&file.bytes));
    out
}

fn js_icons_literal(icons: &[IconInfo]) -> String {
    let mut out = String::from("[");
    for (index, icon) in icons.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        out.push_str("{ name: ");
        out.push_str(&JsValue::String(icon.name.clone()).js_literal());
        out.push_str(", format: ");
        out.push_str(&JsValue::String(icon.format.clone()).js_literal());
        out.push_str(", width: ");
        out.push_str(&js_optional_number(icon.width.map(f64::from)));
        out.push_str(", height: ");
        out.push_str(&js_optional_number(icon.height.map(f64::from)));
        out.push_str(", data: ");
        out.push_str(&js_optional_string(icon.data.as_deref()));
        out.push_str(" }");
    }
    out.push(']');
    out
}

fn js_ocgs_literal(ocgs: &[OcgInfo]) -> String {
    let mut out = String::from("[");
    for (index, ocg) in ocgs.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        out.push_str("{ name: ");
        out.push_str(&JsValue::String(ocg.name.clone()).js_literal());
        out.push_str(", state: ");
        out.push_str(if ocg.state { "true" } else { "false" });
        out.push_str(" }");
    }
    out.push(']');
    out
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

/// Runs a catalog or page action explicitly (never on document open).
///
/// `kind` selects the target (`OpenAction`/`DocumentEvent` target `doc`,
/// `PageOpen`/`PageClose` target the page); `event_name` is the Acrobat
/// event name (`OpenAction`, `PageOpen`, `WillSave`, …) and `page` is the
/// zero-based page carrying a page action.
pub fn run_document_action(
    provider: &mut dyn JsProvider,
    kind: ActionKind,
    event_name: &str,
    page: Option<u32>,
    script: &str,
    fields: &[FieldEntry],
) -> Result<ActionResult, JsError> {
    let event = FieldEvent::new("", JsValue::Null)
        .with_event_name(event_name)
        .with_page(page);
    run_action(provider, kind, &event, script, fields)
}

/// Runs a catalog `/OpenAction` JavaScript through `provider`.
pub fn run_open_action(
    provider: &mut dyn JsProvider,
    script: &str,
    fields: &[FieldEntry],
) -> Result<ActionResult, JsError> {
    run_document_action(
        provider,
        ActionKind::OpenAction,
        "OpenAction",
        None,
        script,
        fields,
    )
}

fn js_ocg_order_literal(order: &[OcgOrderNode]) -> String {
    let mut out = String::from("[");
    for (index, node) in order.iter().enumerate() {
        if index > 0 {
            out.push_str(", ");
        }
        match node {
            OcgOrderNode::Object(name) => {
                out.push_str("{ ocg: ");
                out.push_str(&JsValue::String(name.clone()).js_literal());
                out.push_str(" }");
            }
            OcgOrderNode::Label(label) => {
                out.push_str("{ label: ");
                out.push_str(&JsValue::String(label.clone()).js_literal());
                out.push_str(" }");
            }
            OcgOrderNode::Group(children) => out.push_str(&js_ocg_order_literal(children)),
        }
    }
    out.push(']');
    out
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

fn parse_ocg_order_nodes(items: &[serde_json::Value]) -> Vec<OcgOrderNode> {
    items
        .iter()
        .filter_map(|item| {
            if let Some(array) = item.as_array() {
                return Some(OcgOrderNode::Group(parse_ocg_order_nodes(array)));
            }
            let entry = item.as_object()?;
            if let Some(name) = entry.get("ocg").and_then(serde_json::Value::as_str) {
                return Some(OcgOrderNode::Object(name.to_string()));
            }
            entry
                .get("label")
                .and_then(serde_json::Value::as_str)
                .map(|label| OcgOrderNode::Label(label.to_string()))
        })
        .collect()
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
    let effects = object
        .get("effects")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let item = item.as_object()?;
                    let kind = item.get("kind")?.as_str()?.to_string();
                    let target = item
                        .get("target")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_string);
                    let detail = item
                        .get("detail")
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_string);
                    Some(ActionEffect {
                        kind,
                        target,
                        detail,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let calculate_now = object
        .get("calculateNow")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let mutations = object
        .get("mutations")
        .and_then(serde_json::Value::as_array)
        .map(|items| items.iter().filter_map(mutations::parse_mutation).collect())
        .unwrap_or_default();
    let ocg_mutations = object
        .get("ocg_mutations")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let entry = item.as_object()?;
                    let name = entry.get("name")?.as_str()?.to_string();
                    let state = entry.get("state")?.as_bool()?;
                    Some(OcgStateMutation { name, state })
                })
                .collect()
        })
        .unwrap_or_default();
    let ocg_order = object
        .get("ocg_order")
        .and_then(serde_json::Value::as_array)
        .map(|items| parse_ocg_order_nodes(items));
    let document_actions = object
        .get("document_actions")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let entry = item.as_object()?;
                    Some(DocumentActionEdit {
                        trigger: entry.get("trigger")?.as_str()?.to_string(),
                        script: entry.get("script")?.as_str()?.to_string(),
                        remove: entry.get("remove")?.as_bool()?,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let document_scripts = object
        .get("document_scripts")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let entry = item.as_object()?;
                    Some(DocumentScriptEdit {
                        name: entry.get("name")?.as_str()?.to_string(),
                        script: entry.get("script")?.as_str()?.to_string(),
                        remove: entry.get("remove")?.as_bool()?,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let info_edits = object
        .get("info_edits")
        .and_then(serde_json::Value::as_object)
        .map(|entries| {
            entries
                .iter()
                .filter_map(|(key, value)| {
                    value.as_str().map(|text| (key.clone(), text.to_string()))
                })
                .collect()
        })
        .unwrap_or_default();
    let page_box_edits = object
        .get("page_box_edits")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let entry = item.as_object()?;
                    let box_name = entry.get("box_name")?.as_str()?.to_string();
                    let start = entry.get("start").and_then(serde_json::Value::as_u64)? as u32;
                    let end = entry.get("end").and_then(serde_json::Value::as_u64)? as u32;
                    let rect = entry.get("rect")?.as_array()?;
                    if rect.len() < 4 {
                        return None;
                    }
                    let number = |index: usize| rect[index].as_f64();
                    Some(PageBoxEdit {
                        box_name,
                        start,
                        end,
                        rect: [number(0)?, number(1)?, number(2)?, number(3)?],
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let page_edits = object
        .get("page_edits")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let entry = item.as_object()?;
                    match entry.get("op")?.as_str()? {
                        "delete" => Some(PageEdit::Delete {
                            start: entry.get("start").and_then(serde_json::Value::as_u64)? as u32,
                            end: entry.get("end").and_then(serde_json::Value::as_u64)? as u32,
                        }),
                        "move" => Some(PageEdit::Move {
                            page: entry.get("page").and_then(serde_json::Value::as_u64)? as u32,
                            new_index: entry
                                .get("new_index")
                                .and_then(serde_json::Value::as_u64)?
                                as u32,
                        }),
                        "new" => Some(PageEdit::New {
                            page: entry.get("page").and_then(serde_json::Value::as_i64)? as i32,
                            width: entry.get("width").and_then(serde_json::Value::as_f64)?,
                            height: entry.get("height").and_then(serde_json::Value::as_f64)?,
                        }),
                        "rotate" => Some(PageEdit::Rotate {
                            start: entry.get("start").and_then(serde_json::Value::as_u64)? as u32,
                            end: entry.get("end").and_then(serde_json::Value::as_u64)? as u32,
                            rotation: entry
                                .get("rotation")
                                .and_then(serde_json::Value::as_i64)?
                                as i32,
                        }),
                        "labels" => Some(PageEdit::Labels {
                            labels: entry
                                .get("labels")?
                                .as_array()?
                                .iter()
                                .map(|value| value.as_str().map(str::to_string))
                                .collect::<Option<Vec<_>>>()?,
                        }),
                        "tab_order" => Some(PageEdit::TabOrder {
                            page: entry.get("page").and_then(serde_json::Value::as_u64)? as u32,
                            order: entry.get("order")?.as_str()?.to_string(),
                        }),
                        "page_action" => Some(PageEdit::PageAction {
                            page: entry.get("page").and_then(serde_json::Value::as_u64)? as u32,
                            trigger: entry.get("trigger")?.as_str()?.to_string(),
                            script: entry.get("script")?.as_str()?.to_string(),
                            remove: entry.get("remove").and_then(serde_json::Value::as_bool)?,
                        }),
                        "transitions" => Some(PageEdit::Transitions {
                            start: entry.get("start").and_then(serde_json::Value::as_u64)? as u32,
                            end: entry.get("end").and_then(serde_json::Value::as_u64)? as u32,
                            remove: entry.get("remove").and_then(serde_json::Value::as_bool)?,
                            duration: entry.get("duration").and_then(serde_json::Value::as_f64)?,
                            transition: entry.get("transition")?.as_str()?.to_string(),
                            trans_duration: entry
                                .get("trans_duration")
                                .and_then(serde_json::Value::as_f64)?,
                        }),
                        "flatten" => Some(PageEdit::Flatten {
                            start: entry.get("start").and_then(serde_json::Value::as_u64)? as u32,
                            end: entry.get("end").and_then(serde_json::Value::as_u64)? as u32,
                        }),
                        _ => None,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let annotation_edits = object
        .get("annotation_edits")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(mutations::parse_annotation_edit)
                .collect()
        })
        .unwrap_or_default();
    let watermarks = object
        .get("watermarks")
        .and_then(serde_json::Value::as_array)
        .map(|items| items.iter().filter_map(parse_text_watermark).collect())
        .unwrap_or_default();
    let image_watermarks = object
        .get("image_watermarks")
        .and_then(serde_json::Value::as_array)
        .map(|items| items.iter().filter_map(parse_image_watermark).collect())
        .unwrap_or_default();
    let icon_edits = object
        .get("icon_edits")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(mutations::parse_icon_edit)
                .collect()
        })
        .unwrap_or_default();
    if kind == ActionKind::Validate {
        return Ok(ActionResult {
            value,
            accepted,
            updates,
            alerts,
            effects,
            calculate_now,
            mutations,
            ocg_mutations,
            info_edits,
            page_box_edits,
            page_edits,
            annotation_edits,
            document_actions,
            document_scripts,
            ocg_order,
            watermarks,
            image_watermarks,
            icon_edits,
        });
    }
    if kind.produces_value() {
        return Ok(ActionResult {
            value,
            accepted: true,
            updates,
            alerts,
            effects,
            calculate_now,
            mutations,
            ocg_mutations,
            info_edits,
            page_box_edits,
            page_edits,
            annotation_edits,
            document_actions,
            document_scripts,
            ocg_order,
            watermarks,
            image_watermarks,
            icon_edits,
        });
    }
    if kind.is_document_or_page() {
        return Ok(ActionResult {
            value,
            accepted,
            updates,
            alerts,
            effects,
            calculate_now,
            mutations,
            ocg_mutations,
            info_edits,
            page_box_edits,
            page_edits,
            annotation_edits,
            document_actions,
            document_scripts,
            ocg_order,
            watermarks,
            image_watermarks,
            icon_edits,
        });
    }
    Ok(ActionResult {
        value: None,
        accepted,
        updates,
        alerts,
        effects,
        calculate_now,
        mutations,
        ocg_mutations,
        info_edits,
        page_box_edits,
        page_edits,
        annotation_edits,
        document_actions,
        document_scripts,
        ocg_order,
        watermarks,
        image_watermarks,
        icon_edits,
    })
}

fn parse_image_watermark(value: &serde_json::Value) -> Option<ImageWatermarkEdit> {
    let entry = value.as_object()?;
    let rotation = entry.get("rotation")?.as_f64()?;
    let opacity = entry.get("opacity")?.as_f64()?;
    let scale = entry.get("scale")?.as_f64()?;
    let horiz_offset = entry.get("horiz_offset")?.as_f64()?;
    let vert_offset = entry.get("vert_offset")?.as_f64()?;
    if ![rotation, opacity, scale, horiz_offset, vert_offset]
        .iter()
        .all(|value| value.is_finite())
    {
        return None;
    }
    Some(ImageWatermarkEdit {
        path: entry.get("path")?.as_str()?.to_string(),
        start: entry
            .get("start")
            .and_then(serde_json::Value::as_u64)
            .map(|value| value as u32),
        end: entry
            .get("end")
            .and_then(serde_json::Value::as_u64)
            .map(|value| value as u32),
        on_top: entry.get("on_top")?.as_bool()?,
        on_screen: entry.get("on_screen")?.as_bool()?,
        on_print: entry.get("on_print")?.as_bool()?,
        fixed_print: entry
            .get("fixed_print")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        source_page: entry
            .get("source_page")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as u32,
        rotation,
        opacity: opacity as f32,
        scale,
        horiz_align: entry.get("horiz_align")?.as_str()?.to_string(),
        vert_align: entry.get("vert_align")?.as_str()?.to_string(),
        horiz_offset,
        vert_offset,
        percentage: entry.get("percentage")?.as_bool()?,
    })
}

fn parse_text_watermark(value: &serde_json::Value) -> Option<TextWatermarkEdit> {
    let entry = value.as_object()?;
    let color = entry.get("color")?.as_array()?;
    if color.len() < 3 {
        return None;
    }
    let finite = |value: f64| value.is_finite();
    let font_size = entry.get("font_size")?.as_f64()?;
    let rotation = entry.get("rotation")?.as_f64()?;
    let opacity = entry.get("opacity")?.as_f64()?;
    let scale = entry.get("scale")?.as_f64()?;
    let horiz_offset = entry.get("horiz_offset")?.as_f64()?;
    let vert_offset = entry.get("vert_offset")?.as_f64()?;
    if ![font_size, rotation, opacity, scale, horiz_offset, vert_offset]
        .iter()
        .all(|value| finite(*value))
    {
        return None;
    }
    let mut components = [0.0_f32; 3];
    for (index, component) in color.iter().take(3).enumerate() {
        components[index] = component.as_f64()? as f32;
    }
    Some(TextWatermarkEdit {
        text: entry.get("text")?.as_str()?.to_string(),
        font_size,
        color: components,
        start: entry
            .get("start")
            .and_then(serde_json::Value::as_u64)
            .map(|value| value as u32),
        end: entry
            .get("end")
            .and_then(serde_json::Value::as_u64)
            .map(|value| value as u32),
        on_top: entry.get("on_top")?.as_bool()?,
        on_screen: entry.get("on_screen")?.as_bool()?,
        on_print: entry.get("on_print")?.as_bool()?,
        fixed_print: entry
            .get("fixed_print")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        rotation,
        opacity: opacity as f32,
        scale,
        horiz_align: entry.get("horiz_align")?.as_str()?.to_string(),
        vert_align: entry.get("vert_align")?.as_str()?.to_string(),
        horiz_offset,
        vert_offset,
        percentage: entry.get("percentage")?.as_bool()?,
        text_align: entry.get("text_align")?.as_str()?.to_string(),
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
            effects: Vec::new(),
            calculate_now: false,
            mutations: Vec::new(),
            ocg_mutations: Vec::new(),
            info_edits: Vec::new(),
            page_box_edits: Vec::new(),
            page_edits: Vec::new(),
            annotation_edits: Vec::new(),
            document_actions: Vec::new(),
            document_scripts: Vec::new(),
            ocg_order: None,
            watermarks: Vec::new(),
            image_watermarks: Vec::new(),
            icon_edits: Vec::new(),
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
            effects: Vec::new(),
            calculate_now: false,
            mutations: Vec::new(),
            ocg_mutations: Vec::new(),
            info_edits: Vec::new(),
            page_box_edits: Vec::new(),
            page_edits: Vec::new(),
            annotation_edits: Vec::new(),
            document_actions: Vec::new(),
            document_scripts: Vec::new(),
            ocg_order: None,
            watermarks: Vec::new(),
            image_watermarks: Vec::new(),
            icon_edits: Vec::new(),
        })
    } else {
        Ok(ActionResult {
            value: None,
            accepted: !matches!(value, JsValue::Bool(false)),
            updates: Vec::new(),
            alerts: Vec::new(),
            effects: Vec::new(),
            calculate_now: false,
            mutations: Vec::new(),
            ocg_mutations: Vec::new(),
            info_edits: Vec::new(),
            page_box_edits: Vec::new(),
            page_edits: Vec::new(),
            annotation_edits: Vec::new(),
            document_actions: Vec::new(),
            document_scripts: Vec::new(),
            ocg_order: None,
            watermarks: Vec::new(),
            image_watermarks: Vec::new(),
            icon_edits: Vec::new(),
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

    #[test]
    fn model_program_exposes_rich_items_buttons_and_date_helpers() {
        let event = FieldEvent::new("note", JsValue::String("plain".to_string()))
            .with_rich_value(["<p>plain</p>"])
            .with_rich_change(["c"])
            .with_rich_change_ex(["o"])
            .with_page_count(3);
        let fields = vec![
            FieldEntry::new("note", JsValue::String("plain".to_string()))
                .with_rich_text("<p>plain</p>")
                .with_flags(0x200_0000)
                .with_default_value(JsValue::String("plain".to_string())),
            FieldEntry::new("choice", JsValue::String("a".to_string()))
                .with_kind(FieldKind::ComboBox)
                .with_items(
                    vec!["a".to_string(), "b".to_string()],
                    vec!["Alpha".to_string(), "Beta".to_string()],
                )
                .with_selected_indices(vec![1]),
            FieldEntry::new("check", JsValue::String("Off".to_string()))
                .with_kind(FieldKind::Button)
                .with_export_values(vec!["Yes".to_string()]),
        ];
        let code = action_program(
            ActionKind::Calculate,
            &event,
            "getField(\"note\").getArray(); AFDate_FormatEx(\"mm/dd/yyyy\");",
            &fields,
        )
        .unwrap();
        assert!(code.contains("richChange: [\"c\"]"), "{code}");
        assert!(code.contains("richChangeEx: [\"o\"]"), "{code}");
        assert!(code.contains("richValue: [\"<p>plain</p>\"]"), "{code}");
        assert!(
            code.contains("Object.defineProperty(event, \"richValue\""),
            "{code}"
        );
        assert!(
            code.contains("__event_rich_value = [\"<p>plain</p>\"];"),
            "{code}"
        );
        assert!(
            code.contains("__fields[\"note\"].rich_text = \"<p>plain</p>\";"),
            "{code}"
        );
        assert!(code.contains("__fields[\"choice\"].items = [{ displayValue: \"Alpha\", exportValue: \"a\" }, { displayValue: \"Beta\", exportValue: \"b\" }];"), "{code}");
        assert!(
            code.contains("__fields[\"choice\"].selected_indices = [1];"),
            "{code}"
        );
        assert!(
            code.contains("__fields[\"check\"].export_values = [\"Yes\"];"),
            "{code}"
        );
        assert!(
            code.contains("__fields[\"note\"].has_default = true;"),
            "{code}"
        );
        assert!(
            code.contains("Object.defineProperty(object, \"richText\""),
            "{code}"
        );
        assert!(
            code.contains("Object.defineProperty(object, \"richValue\""),
            "{code}"
        );
        assert!(code.contains("object.getArray = function"), "{code}");
        assert!(code.contains("object.checkThisBox = function"), "{code}");
        assert!(code.contains("object.setItems = function"), "{code}");
        assert!(code.contains("function AFDate_FormatEx"), "{code}");
        assert!(code.contains("function AFParseDateEx"), "{code}");
        assert!(code.contains("function AFTime_FormatEx"), "{code}");
        assert!(code.contains("function AFExtractNums"), "{code}");
        assert!(code.contains("resetForm: function"), "{code}");
        assert!(code.contains("numPages: __num_pages"), "{code}");
        assert!(code.contains("var __num_pages = 3;"), "{code}");
    }

    #[test]
    fn document_and_page_action_programs_target_doc_and_page() {
        let fields = [FieldEntry::new("a", JsValue::String("1".to_string()))];
        let doc_event = FieldEvent::document(ActionKind::DocumentEvent, "WillSave");
        let code = action_program(ActionKind::DocumentEvent, &doc_event, "", &fields).unwrap();
        assert!(code.contains("name: \"WillSave\""), "{code}");
        assert!(code.contains("type: \"Doc\""), "{code}");
        assert!(code.contains("event.target = doc;"), "{code}");
        assert!(code.contains("var __this = doc;"), "{code}");

        let open_event = FieldEvent::document(ActionKind::OpenAction, "OpenAction");
        let code = action_program(ActionKind::OpenAction, &open_event, "", &fields).unwrap();
        assert!(code.contains("name: \"OpenAction\""), "{code}");
        assert!(code.contains("event.target = doc;"), "{code}");

        let page_event = FieldEvent::page(ActionKind::PageOpen, "PageOpen", 1);
        let code = action_program(ActionKind::PageOpen, &page_event, "", &fields).unwrap();
        assert!(code.contains("name: \"PageOpen\""), "{code}");
        assert!(code.contains("type: \"Page\""), "{code}");
        assert!(code.contains("event.target = page;"), "{code}");
        assert!(code.contains("var __this = page;"), "{code}");
        assert!(code.contains("page.getField = getField;"), "{code}");
    }

    #[test]
    fn extended_field_metadata_doc_meta_and_effects_round_trip() {
        use crate::{ActionEffect, DocumentMeta, FieldWidget};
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
            dirty: true,
            page_labels: vec!["i".to_string(), "1".to_string()],
            page_rotations: vec![0, 90],
            page_media_boxes: vec![[0.0, 792.0, 612.0, 0.0]],
            page_crop_boxes: vec![[0.0, 792.0, 600.0, 0.0]],
            page_transitions: vec![(-1.0, "Replace".to_string(), 0.0)],
            icons: Vec::new(),
        };
        let event = FieldEvent::new("note", JsValue::String("x".to_string())).with_document(meta);
        let fields = [FieldEntry::new("note", JsValue::String("x".to_string()))
            .with_max_len(8)
            .with_alignment(1)
            .with_default_appearance("/Helv 12 Tf 0 g")
            .with_widgets(vec![FieldWidget::new()
                .with_page(Some(1))
                .with_rect([1.0, 2.0, 3.0, 4.0])
                .with_export_value("Yes")
                .with_rotation(90)])];
        let code = action_program(
            ActionKind::Calculate,
            &event,
            "doc.calculateNow();",
            &fields,
        )
        .unwrap();
        assert!(code.contains("__fields[\"note\"].max_len = 8;"), "{code}");
        assert!(code.contains("__fields[\"note\"].alignment = 1;"), "{code}");
        assert!(
            code.contains("__fields[\"note\"].default_appearance = \"/Helv 12 Tf 0 g\";"),
            "{code}"
        );
        assert!(
            code.contains(
                "__fields[\"note\"].widgets = [{ page: 1, rect: [1, 2, 3, 4], export_value: \"Yes\", rotation: 90 }];"
            ),
            "{code}"
        );
        assert!(
            code.contains("var __doc_meta = { title: \"Doc Title\""),
            "{code}"
        );
        assert!(code.contains("file_size: 2048"), "{code}");
        assert!(code.contains("var __initial_dirty = true;"), "{code}");
        assert!(code.contains("effects: __effects"), "{code}");
        assert!(code.contains("calculateNow: !!__calculate_now"), "{code}");
        assert!(code.contains("object.getWidget = function"), "{code}");
        assert!(code.contains("\"exportValues\""), "{code}");
        assert!(code.contains("MILLISECONDS_IN_DAY"), "{code}");
        assert!(code.contains("stringFromStream"), "{code}");

        let mut provider = fake_provider(
            "doc.calculateNow();",
            JsValue::String(
                "TJS1:{\"rc\":true,\"value\":\"ok\",\"updates\":[],\"alerts\":[],\"effects\":[{\"kind\":\"launchURL\",\"target\":\"https://example.test\",\"detail\":null}],\"calculateNow\":true}"
                    .to_string(),
            ),
        );
        let result = run_action(
            &mut provider,
            ActionKind::Calculate,
            &event,
            "doc.calculateNow();",
            &fields,
        )
        .unwrap();
        assert_eq!(result.value_string().as_deref(), Some("ok"));
        assert!(result.calculate_now);
        assert_eq!(
            result.effects,
            [ActionEffect {
                kind: "launchURL".to_string(),
                target: Some("https://example.test".to_string()),
                detail: None,
            }]
        );
    }

    #[test]
    fn action_program_serializes_page_words_ocgs_and_annotation_flags() {
        use crate::{OcgInfo, PageText, PageWord};
        let event = FieldEvent::new("note", JsValue::String("x".to_string()))
            .with_page_text(vec![PageText {
                words: vec![PageWord {
                    text: "Hello".to_string(),
                    quads: vec![[1.0, 2.0, 3.0, 2.0, 1.0, 4.0, 3.0, 4.0]],
                }],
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
        let fields =
            [FieldEntry::new("note", JsValue::String("x".to_string())).with_annotation_flags(4)];
        let code = action_program(
            ActionKind::Calculate,
            &event,
            "doc.getPageNumWords(0); doc.getOCGs();",
            &fields,
        )
        .unwrap();
        assert!(
            code.contains("__fields[\"note\"].annotation_flags = 4;"),
            "{code}"
        );
        assert!(
            code.contains(
                "var __page_text = [{ words: [{ text: \"Hello\", quads: [[1, 2, 3, 2, 1, 4, 3, 4]] }] }];"
            ),
            "{code}"
        );
        assert!(
            code.contains(
                "var __ocgs = [{ name: \"Layer A\", state: true }, { name: \"Layer B\", state: false }];"
            ),
            "{code}"
        );
        assert!(code.contains("var __ANNOTATION_NOVIEW = 32;"), "{code}");
        assert!(code.contains("var display = {"), "{code}");
        assert!(code.contains("var font = {"), "{code}");
    }

    #[test]
    fn js_error_kinds_are_stable() {
        assert_eq!(JsError::Unavailable.kind(), "unavailable");
        assert_eq!(JsError::Timeout.kind(), "timeout");
        assert!(JsError::Timeout.is_timeout());
        assert_eq!(JsError::MemoryLimit.kind(), "memory_limit");
        assert_eq!(
            JsError::ScriptTooLarge { size: 10, limit: 5 }.kind(),
            "script_too_large"
        );
        assert_eq!(JsError::Compile("bad".to_string()).kind(), "compile");
        assert_eq!(JsError::Runtime("boom".to_string()).kind(), "runtime");
        assert_eq!(
            JsError::UnsupportedValue("object").kind(),
            "unsupported_value"
        );
        assert!(!JsError::Runtime("boom".to_string()).is_timeout());
    }

    #[test]
    fn run_document_action_keeps_the_envelope_and_rc_decision() {
        let fields = [FieldEntry::new("a", JsValue::String("1".to_string()))];
        let mut provider = fake_provider(
            "name: \"WillSave\"",
            JsValue::String(
                "TJS1:{\"rc\":false,\"value\":null,\"updates\":[{\"name\":\"a\",\"value\":\"saved\"}],\"alerts\":[\"nope\"]}"
                    .to_string(),
            ),
        );
        let result = run_document_action(
            &mut provider,
            ActionKind::DocumentEvent,
            "WillSave",
            None,
            "event.rc = false;",
            &fields,
        )
        .unwrap();
        assert!(!result.accepted);
        assert_eq!(result.update_string("a").as_deref(), Some("saved"));
        assert_eq!(result.alerts, ["nope"]);

        let mut provider = fake_provider(
            "var __this = doc;",
            JsValue::String(
                "TJS1:{\"rc\":true,\"value\":null,\"updates\":[],\"alerts\":[]}".to_string(),
            ),
        );
        let result = run_open_action(&mut provider, "event.rc = true;", &fields).unwrap();
        assert!(result.accepted);
    }
}
