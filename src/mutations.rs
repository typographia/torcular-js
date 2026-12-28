//! Property mutations produced by PDF JavaScript actions.
//!
//! `ActionResult::updates` carries field value writes.  Field and widget
//! properties (rich text, choice items/selections, button export values,
//! flags, captions, colours) travel in [`FieldMutation`] records so the
//! writer can persist them instead of only updating the JavaScript view.

/// One choice `/Opt` entry: export value and display label.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChoiceItem {
    pub export: String,
    pub display: String,
}

/// One button caption/icon face (`0` normal, `1` rollover, `2` down).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceText {
    pub face: u8,
    pub value: String,
}

/// Embedded artwork for one button face (`0` normal, `1` rollover, `2` down).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconArtwork {
    pub face: u8,
    /// Encoded image bytes (JPEG/PNG) or raw pixel samples.
    pub bytes: Vec<u8>,
    /// `jpeg`, `png`, `raw-rgb`, `raw-rgba`, `raw-gray`, `raw-gray-alpha`;
    /// empty lets the writer detect JPEG/PNG from their magic bytes.
    pub format: String,
    /// Pixel dimensions (required for raw formats, optional hints otherwise).
    pub width: Option<u32>,
    pub height: Option<u32>,
    /// Optional `/MK` icon name kept alongside the artwork.
    pub name: Option<String>,
}

impl IconArtwork {
    pub fn new(face: u8, bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            face: face.min(2),
            bytes: bytes.into(),
            format: String::new(),
            width: None,
            height: None,
            name: None,
        }
    }

    pub fn with_format(mut self, format: impl Into<String>) -> Self {
        self.format = format.into();
        self
    }

    pub fn with_size(mut self, width: u32, height: u32) -> Self {
        self.width = Some(width);
        self.height = Some(height);
        self
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// A base64 `data:` URI for the artwork bytes when present.  Used to
    /// expose session-local icon bytes back to JavaScript and to preserve
    /// pending icons across actions before a save.
    pub fn data_uri(&self) -> Option<String> {
        if self.bytes.is_empty() {
            return None;
        }
        let format = self.format.trim().to_ascii_lowercase();
        let mime = match format.as_str() {
            "png" | "image/png" => "image/png",
            "jpg" | "jpeg" | "pjpeg" | "image/jpg" | "image/jpeg" | "image/pjpeg" => "image/jpeg",
            _ => "",
        };
        Some(format!(
            "data:{mime};base64,{}",
            crate::encode_base64(&self.bytes)
        ))
    }
}

/// One document-level named-icon edit recorded by `doc.importIcon`,
/// `doc.addIcon` or `doc.removeIcon`.
///
/// An edit either supplies artwork bytes (`importIcon`, or `addIcon` with
/// inline/host bytes) or references an existing named icon to alias/rename
/// it (`addIcon(cName, doc.getIcon(oldName))`).  `remove` clears the entry.
#[derive(Clone, Debug, PartialEq)]
pub struct DocumentIconEdit {
    pub name: String,
    pub remove: bool,
    /// New icon artwork bytes when the edit supplies them.
    pub artwork: Option<IconArtwork>,
    /// Existing named icon to reference when no new bytes are supplied.
    pub source_icon: Option<String>,
}

/// Property changes for one widget control.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WidgetMutation {
    pub index: usize,
    pub caption: Option<String>,
    pub caption_face: Option<u8>,
    pub icon: Option<String>,
    pub icon_face: Option<u8>,
    /// `/MK /C` normal caption colour.
    pub color: Option<Vec<f64>>,
    /// `/MK /BG` background colour.
    pub background: Option<Vec<f64>>,
    /// `/MK /BC` border colour.
    pub border_color: Option<Vec<f64>>,
    /// `/AS` appearance state, when written directly.
    pub current_state: Option<String>,
    /// Widget export value (button `/Opt` slot).
    pub export_value: Option<String>,
    /// Widget `/Rect` in PDF user space `[left, bottom, right, top]`.
    pub rect: Option<[f64; 4]>,
    /// Widget `/MK /R` rotation in degrees (multiples of 90).
    pub rotation: Option<i64>,
    /// Annotation `/F` flags for this widget control.
    pub annotation_flags: Option<u32>,
    /// Widget `/BS /W` border width in points.
    pub line_width: Option<f32>,
    /// Widget `/BS /S` border style.
    pub border_style: Option<String>,
    /// Embedded icon artwork overriding the widget face.
    pub icon_artwork: Option<IconArtwork>,
}

impl WidgetMutation {
    pub fn new(index: usize) -> Self {
        Self {
            index,
            ..Self::default()
        }
    }

    pub fn merge(&mut self, other: &Self) {
        if other.caption.is_some() {
            self.caption = other.caption.clone();
        }
        if other.caption_face.is_some() {
            self.caption_face = other.caption_face;
        }
        if other.icon.is_some() {
            self.icon = other.icon.clone();
            self.icon_artwork = None;
        }
        if other.icon_face.is_some() {
            self.icon_face = other.icon_face;
        }
        if other.color.is_some() {
            self.color = other.color.clone();
        }
        if other.background.is_some() {
            self.background = other.background.clone();
        }
        if other.border_color.is_some() {
            self.border_color = other.border_color.clone();
        }
        if other.current_state.is_some() {
            self.current_state = other.current_state.clone();
        }
        if other.export_value.is_some() {
            self.export_value = other.export_value.clone();
        }
        if other.rect.is_some() {
            self.rect = other.rect;
        }
        if other.rotation.is_some() {
            self.rotation = other.rotation;
        }
        if other.annotation_flags.is_some() {
            self.annotation_flags = other.annotation_flags;
        }
        if other.line_width.is_some() {
            self.line_width = other.line_width;
        }
        if other.border_style.is_some() {
            self.border_style = other.border_style.clone();
        }
        if other.icon_artwork.is_some() {
            self.icon_artwork = other.icon_artwork.clone();
            self.icon = None;
        }
    }
}

/// One `/AA` additional-action script attached to a field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldActionEdit {
    pub trigger: String,
    pub script: String,
    pub remove: bool,
}

/// One new annotation requested through `doc.addAnnot` / `doc.addLink`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewAnnotationEdit {
    /// Zero-based page carrying the annotation.
    pub page: u32,
    /// Annotation subtype, e.g. `Highlight` or `Link`.
    pub subtype: String,
    /// `/Rect` in PDF user-space coordinates.
    pub rect: [f64; 4],
    /// Markup line rectangles (inclusive of the annotation rect).
    pub rects: Vec<[f64; 4]>,
    /// `/L` endpoints for a Line annotation.
    pub line: Option<[f64; 4]>,
    /// `/Vertices` for Polygon/PolyLine.
    pub vertices: Vec<[f64; 2]>,
    /// `/InkList` strokes.
    pub strokes: Vec<Vec<[f64; 2]>>,
    /// `/LE` line endings.
    pub line_endings: Option<[String; 2]>,
    pub color: Option<[f64; 3]>,
    pub fill_color: Option<[f64; 3]>,
    pub opacity: Option<f32>,
    pub border_width: Option<f32>,
    pub border_style: Option<String>,
    pub flags: Option<u32>,
    pub contents: Option<String>,
    pub author: Option<String>,
    pub name: Option<String>,
    pub subject: Option<String>,
    pub uri: Option<String>,
}

/// One annotation property edit requested through `Annot.setProps`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnnotationEdit {
    /// Zero-based page carrying the annotation.
    pub page: u32,
    /// Annotation object id, when the annotation is an indirect object.
    pub id: Option<(u32, u16)>,
    /// New `/Rect` in PDF user-space coordinates.
    pub rect: Option<[f64; 4]>,
    /// New `/Contents` text.
    pub contents: Option<String>,
    /// New `/C` colour.
    pub color: Option<[f64; 3]>,
    /// New `/IC` interior/fill colour.
    pub fill_color: Option<[f64; 3]>,
    /// New annotation `/F` flags.
    pub flags: Option<u32>,
    /// New `/T` author.
    pub author: Option<String>,
    /// New `/NM` name.
    pub name: Option<String>,
    /// New `/Subj` subject.
    pub subject: Option<String>,
    /// New `/CA` opacity.
    pub opacity: Option<f32>,
    /// New `/BS /W` border width.
    pub border_width: Option<f32>,
    /// New `/BS /S` border style.
    pub border_style: Option<String>,
    /// Delete the annotation.
    pub remove: bool,
    /// Create a new annotation instead of editing an existing one.
    pub create: Option<NewAnnotationEdit>,
}

/// Parameters for a field created through `doc.addField`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AddedField {
    /// Acrobat field type spelling (`text`, `button`, `pushbutton`,
    /// `combobox`, `listbox`, `signature`).
    pub field_type: String,
    /// Zero-based page carrying the new widget.
    pub page: u32,
    /// PDF user-space rectangle `[left, bottom, right, top]`.
    pub rect: [f64; 4],
}

/// One field's persisted property mutations.  Every field is optional so a
/// later action can overwrite just the properties it touched.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldMutation {
    pub name: String,
    /// Creates the field before applying the remaining properties.
    pub add_field: Option<AddedField>,
    /// Removes the field and its widgets from the AcroForm and pages.
    pub remove_field: bool,
    /// `/Ff` field flags; `None` leaves them unchanged.
    pub flags: Option<u32>,
    /// `/TU` alternate user-facing field name.
    pub user_name: Option<String>,
    /// `/TM` mapping name used for form submission.
    pub submit_name: Option<String>,
    /// `/BS /W` border width in points.
    pub line_width: Option<f32>,
    /// Canonical `/BS /S` border style.
    pub border_style: Option<String>,
    /// Annotation `/F` flags (visibility, printing, NoView); `None` leaves
    /// them unchanged.
    pub annotation_flags: Option<u32>,
    /// `/MaxLen`; `Some(0)` removes the limit.
    pub max_len: Option<usize>,
    /// `/Q` text alignment (0 left, 1 centre, 2 right).
    pub alignment: Option<i64>,
    /// `/DV` default value.
    pub default_value: Option<String>,
    /// `/DA` default appearance string.
    pub default_appearance: Option<String>,
    pub text_font: Option<String>,
    pub text_size: Option<f64>,
    /// `/DA` text colour (`/MK /C` for button fields).
    pub text_color: Option<Vec<f64>>,
    /// Widget background colour (`/MK /BG`).
    pub fill_color: Option<Vec<f64>>,
    /// Widget border colour (`/MK /BC`).
    pub stroke_color: Option<Vec<f64>>,
    /// Widget border colour alias (`/MK /BC`).
    pub border_color: Option<Vec<f64>>,
    /// Rich-text value segments; concatenated into `/RV`.  An empty list
    /// clears `/RV`.
    pub rich_value: Option<Vec<String>>,
    /// Explicit rich-text clear.
    pub clear_rich_text: bool,
    /// New choice `/Opt` items.
    pub items: Option<Vec<ChoiceItem>>,
    /// New choice selection indices (`/I` and derived `/V`).
    pub selected_indices: Option<Vec<usize>>,
    /// New button export values (`/Opt`).
    pub export_values: Option<Vec<String>>,
    pub captions: Vec<FaceText>,
    pub icons: Vec<FaceText>,
    /// Embedded button icon artwork per face; overrides `/MK` icon names.
    pub icon_artworks: Vec<IconArtwork>,
    /// Additional-action scripts written through `field.setAction`.
    pub actions: Vec<FieldActionEdit>,
    pub widgets: Vec<WidgetMutation>,
}

impl FieldMutation {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Concatenated `/RV` markup when a rich-text mutation is present.
    pub fn rich_markup(&self) -> Option<String> {
        if let Some(segments) = &self.rich_value {
            return Some(segments.concat());
        }
        self.clear_rich_text.then(String::new)
    }

    /// Merges `other` over this mutation, keeping untouched properties.
    pub fn merge(&mut self, other: &Self) {
        if !other.name.is_empty() {
            self.name = other.name.clone();
        }
        if other.add_field.is_some() {
            self.add_field = other.add_field.clone();
        }
        if other.remove_field {
            self.remove_field = true;
        }
        if other.flags.is_some() {
            self.flags = other.flags;
        }
        if other.user_name.is_some() {
            self.user_name = other.user_name.clone();
        }
        if other.submit_name.is_some() {
            self.submit_name = other.submit_name.clone();
        }
        if other.line_width.is_some() {
            self.line_width = other.line_width;
        }
        if other.border_style.is_some() {
            self.border_style = other.border_style.clone();
        }
        if other.annotation_flags.is_some() {
            self.annotation_flags = other.annotation_flags;
        }
        if other.max_len.is_some() {
            self.max_len = other.max_len;
        }
        if other.alignment.is_some() {
            self.alignment = other.alignment;
        }
        if other.default_value.is_some() {
            self.default_value = other.default_value.clone();
        }
        if other.default_appearance.is_some() {
            self.default_appearance = other.default_appearance.clone();
        }
        if other.text_font.is_some() {
            self.text_font = other.text_font.clone();
        }
        if other.text_size.is_some() {
            self.text_size = other.text_size;
        }
        if other.text_color.is_some() {
            self.text_color = other.text_color.clone();
        }
        if other.fill_color.is_some() {
            self.fill_color = other.fill_color.clone();
        }
        if other.stroke_color.is_some() {
            self.stroke_color = other.stroke_color.clone();
        }
        if other.border_color.is_some() {
            self.border_color = other.border_color.clone();
        }
        if other.rich_value.is_some() {
            self.rich_value = other.rich_value.clone();
            self.clear_rich_text = other.clear_rich_text;
        } else if other.clear_rich_text {
            self.clear_rich_text = true;
        }
        if other.items.is_some() {
            self.items = other.items.clone();
        }
        if other.selected_indices.is_some() {
            self.selected_indices = other.selected_indices.clone();
        }
        if other.export_values.is_some() {
            self.export_values = other.export_values.clone();
        }
        self.actions.extend(other.actions.iter().cloned());
        for face in &other.captions {
            self.captions.retain(|existing| existing.face != face.face);
            self.captions.push(face.clone());
        }
        for face in &other.icons {
            self.icons.retain(|existing| existing.face != face.face);
            self.icons.push(face.clone());
            self.icon_artworks
                .retain(|existing| existing.face != face.face);
        }
        for artwork in &other.icon_artworks {
            self.icon_artworks
                .retain(|existing| existing.face != artwork.face);
            self.icon_artworks.push(artwork.clone());
            self.icons.retain(|existing| existing.face != artwork.face);
        }
        for widget in &other.widgets {
            if let Some(existing) = self
                .widgets
                .iter_mut()
                .find(|existing| existing.index == widget.index)
            {
                existing.merge(widget);
            } else {
                self.widgets.push(widget.clone());
            }
        }
    }
}

fn json_u64(value: &serde_json::Value) -> Option<u64> {
    value.as_u64().or_else(|| {
        value
            .as_f64()
            .filter(|number| number.is_finite() && *number >= 0.0 && number.fract() == 0.0)
            .map(|number| number as u64)
    })
}

fn json_i64(value: &serde_json::Value) -> Option<i64> {
    value.as_i64().or_else(|| {
        value
            .as_f64()
            .filter(|number| number.is_finite())
            .map(|number| number as i64)
    })
}

fn json_f64(value: &serde_json::Value) -> Option<f64> {
    value.as_f64().filter(|number| number.is_finite())
}

fn json_color(value: &serde_json::Value) -> Option<Vec<f64>> {
    let array = value.as_array()?;
    let mut components = Vec::with_capacity(array.len());
    for component in array {
        components.push(json_f64(component)?);
    }
    Some(components)
}

fn json_strings(value: &serde_json::Value) -> Option<Vec<String>> {
    let array = value.as_array()?;
    Some(
        array
            .iter()
            .map(|item| item.as_str().unwrap_or_default().to_string())
            .collect(),
    )
}

fn json_rect(value: &serde_json::Value) -> Option<[f64; 4]> {
    if let Some(array) = value.as_array() {
        if array.len() != 4 {
            return None;
        }
        let left = json_f64(array.first()?)?;
        let bottom = json_f64(array.get(1)?)?;
        let right = json_f64(array.get(2)?)?;
        let top = json_f64(array.get(3)?)?;
        return Some([left, bottom, right, top]);
    }
    let object = value.as_object()?;
    let left = object.get("left").and_then(json_f64)?;
    let bottom = object.get("bottom").and_then(json_f64)?;
    let right = object.get("right").and_then(json_f64)?;
    let top = object.get("top").and_then(json_f64)?;
    Some([left, bottom, right, top])
}

fn decode_base64(text: &str) -> Option<Vec<u8>> {
    let mut output = Vec::with_capacity(text.len() / 4 * 3);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    let mut padding = false;
    for byte in text.bytes() {
        if byte.is_ascii_whitespace() {
            continue;
        }
        let value = match byte {
            b'A'..=b'Z' => u32::from(byte - b'A'),
            b'a'..=b'z' => u32::from(byte - b'a') + 26,
            b'0'..=b'9' => u32::from(byte - b'0') + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => {
                padding = true;
                continue;
            }
            _ => return None,
        };
        if padding {
            return None;
        }
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push((buffer >> bits) as u8);
        }
    }
    Some(output)
}

fn decode_data_uri(text: &str) -> Option<(Option<String>, Vec<u8>)> {
    let rest = text.strip_prefix("data:")?;
    let (meta, data) = rest.split_once(',')?;
    let lower = meta.to_ascii_lowercase();
    if !lower.contains(";base64") {
        return None;
    }
    let mime = meta
        .split(';')
        .next()
        .filter(|mime| !mime.is_empty())
        .map(str::to_string);
    decode_base64(data).map(|bytes| (mime, bytes))
}

fn json_bytes(value: &serde_json::Value) -> Option<Vec<u8>> {
    match value {
        serde_json::Value::Array(items) => {
            let mut bytes = Vec::with_capacity(items.len());
            for item in items {
                let byte = json_u64(item)?;
                if byte > 255 {
                    return None;
                }
                bytes.push(byte as u8);
            }
            Some(bytes)
        }
        serde_json::Value::String(text) => {
            if let Some((_, bytes)) = decode_data_uri(text) {
                Some(bytes)
            } else {
                decode_base64(text)
            }
        }
        serde_json::Value::Object(object) => {
            for key in [
                "bytes", "data", "stream", "content", "image", "pixels", "icon",
            ] {
                if let Some(inner) = object.get(key) {
                    if let Some(bytes) = json_bytes(inner) {
                        return Some(bytes);
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn normalize_icon_format(raw: &str) -> String {
    let lower = raw.trim().to_ascii_lowercase();
    let lower = lower.strip_prefix("image/").unwrap_or(&lower);
    match lower {
        "jpg" | "jpeg" | "pjpeg" => "jpeg".to_string(),
        "png" => "png".to_string(),
        "rgb" | "raw-rgb" => "raw-rgb".to_string(),
        "rgba" | "raw-rgba" => "raw-rgba".to_string(),
        "gray" | "grey" | "grayscale" | "grey-scale" | "raw-gray" => "raw-gray".to_string(),
        "gray-alpha" | "grey-alpha" | "grayalpha" | "greyalpha" | "raw-gray-alpha" => {
            "raw-gray-alpha".to_string()
        }
        other => other.to_string(),
    }
}

fn parse_artwork(value: &serde_json::Value, default_face: u8) -> Option<IconArtwork> {
    if let Some(text) = value.as_str() {
        let (mime, bytes) = decode_data_uri(text)?;
        return Some(IconArtwork {
            face: default_face.min(2),
            bytes,
            format: mime
                .as_deref()
                .map(normalize_icon_format)
                .unwrap_or_default(),
            width: None,
            height: None,
            name: None,
        });
    }
    let object = value.as_object()?;
    let face = object
        .get("face")
        .and_then(json_u64)
        .map(|face| face.min(2) as u8)
        .unwrap_or(default_face.min(2));
    let mut bytes_value = None;
    let mut bytes = None;
    for key in [
        "bytes",
        "bytes_base64",
        "data",
        "stream",
        "content",
        "appearance",
        "image",
        "pixels",
        "icon",
    ] {
        let Some(value) = object.get(key) else {
            continue;
        };
        if let Some(decoded) = json_bytes(value) {
            bytes_value = Some(value);
            bytes = Some(decoded);
            break;
        }
    }
    let bytes_value = bytes_value?;
    let bytes = bytes?;
    let mut format = [
        "format",
        "mime",
        "mimeType",
        "contentType",
        "content_type",
        "type",
    ]
    .iter()
    .find_map(|key| object.get(*key).and_then(serde_json::Value::as_str))
    .map(normalize_icon_format)
    .unwrap_or_default();
    if format.is_empty() {
        if let Some(text) = bytes_value.as_str() {
            if let Some((mime, _)) = decode_data_uri(text) {
                format = mime
                    .as_deref()
                    .map(normalize_icon_format)
                    .unwrap_or_default();
            }
        }
    }
    let width = object
        .get("width")
        .and_then(json_u64)
        .and_then(|value| u32::try_from(value).ok());
    let height = object
        .get("height")
        .and_then(json_u64)
        .and_then(|value| u32::try_from(value).ok());
    let name = object
        .get("name")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    Some(IconArtwork {
        face,
        bytes,
        format,
        width,
        height,
        name,
    })
}

fn has_artwork_bytes(object: &serde_json::Map<String, serde_json::Value>) -> bool {
    [
        "bytes",
        "bytes_base64",
        "data",
        "stream",
        "content",
        "appearance",
        "image",
        "pixels",
        "icon",
    ]
    .iter()
    .any(|key| object.contains_key(*key))
}

fn parse_icon_entries(
    value: &serde_json::Value,
    faces: &mut Vec<FaceText>,
    artworks: &mut Vec<IconArtwork>,
) {
    let Some(array) = value.as_array() else {
        return;
    };
    for element in array {
        let Some(object) = element.as_object() else {
            continue;
        };
        if has_artwork_bytes(object) {
            if let Some(artwork) = parse_artwork(element, 0) {
                artworks.retain(|existing| existing.face != artwork.face);
                artworks.push(artwork);
            }
            continue;
        }
        let face = object
            .get("face")
            .and_then(json_u64)
            .map(|face| face.min(2) as u8)
            .unwrap_or(0);
        let text = object
            .get("value")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string();
        faces.retain(|existing: &FaceText| existing.face != face);
        faces.push(FaceText { face, value: text });
    }
}

fn parse_artwork_list(value: &serde_json::Value, artworks: &mut Vec<IconArtwork>) {
    if let Some(array) = value.as_array() {
        for element in array {
            if let Some(artwork) = parse_artwork(element, 0) {
                artworks.retain(|existing| existing.face != artwork.face);
                artworks.push(artwork);
            }
        }
    } else if let Some(artwork) = parse_artwork(value, 0) {
        artworks.retain(|existing| existing.face != artwork.face);
        artworks.push(artwork);
    }
}

fn parse_widget(value: &serde_json::Value) -> Option<WidgetMutation> {
    let object = value.as_object()?;
    let mut widget = WidgetMutation::new(
        object
            .get("index")
            .and_then(json_u64)
            .map(|index| index as usize)
            .unwrap_or(0),
    );
    widget.caption = object
        .get("caption")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    widget.caption_face = object
        .get("caption_face")
        .and_then(json_u64)
        .map(|face| face.min(2) as u8);
    widget.icon_face = object
        .get("icon_face")
        .and_then(json_u64)
        .map(|face| face.min(2) as u8);
    if let Some(icon) = object.get("icon") {
        if let Some(text) = icon.as_str() {
            widget.icon = Some(text.to_string());
        } else if let Some(artwork) = parse_artwork(icon, widget.icon_face.unwrap_or(0)) {
            widget.icon_artwork = Some(artwork);
        }
    }
    widget.color = object.get("color").and_then(json_color);
    widget.background = object.get("background").and_then(json_color);
    widget.border_color = object.get("border_color").and_then(json_color);
    widget.current_state = object
        .get("current_state")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    widget.export_value = object
        .get("export_value")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    widget.rect = object.get("rect").and_then(json_rect);
    widget.rotation = object
        .get("rotation")
        .or_else(|| object.get("mk_rotation"))
        .and_then(json_i64);
    widget.annotation_flags = object
        .get("annotation_flags")
        .or_else(|| object.get("annotationFlags"))
        .and_then(json_u64)
        .and_then(|flags| u32::try_from(flags).ok());
    widget.line_width = object
        .get("line_width")
        .and_then(json_f64)
        .map(|width| width.clamp(0.0, 100.0) as f32);
    widget.border_style = object
        .get("border_style")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let default_face = widget
        .icon_artwork
        .as_ref()
        .map(|artwork| artwork.face)
        .unwrap_or_else(|| widget.icon_face.unwrap_or(0));
    if widget.icon_artwork.is_none() {
        for key in ["icon_artwork", "icon_artworks"] {
            if let Some(value) = object.get(key) {
                if let Some(array) = value.as_array() {
                    if let Some(first) = array.first() {
                        widget.icon_artwork = parse_artwork(first, default_face);
                    }
                } else {
                    widget.icon_artwork = parse_artwork(value, default_face);
                }
                if widget.icon_artwork.is_some() {
                    break;
                }
            }
        }
    }
    Some(widget)
}

fn parse_items(value: &serde_json::Value) -> Option<Vec<ChoiceItem>> {
    let array = value.as_array()?;
    let mut items = Vec::with_capacity(array.len());
    for element in array {
        let Some(object) = element.as_object() else {
            continue;
        };
        let export = object
            .get("export")
            .or_else(|| object.get("exportValue"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string();
        let display = object
            .get("display")
            .or_else(|| object.get("displayValue"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or(&export)
            .to_string();
        items.push(ChoiceItem { export, display });
    }
    Some(items)
}

fn parse_faces(value: &serde_json::Value) -> Vec<FaceText> {
    let Some(array) = value.as_array() else {
        return Vec::new();
    };
    let mut faces = Vec::with_capacity(array.len());
    for element in array {
        let Some(object) = element.as_object() else {
            continue;
        };
        let face = object
            .get("face")
            .and_then(json_u64)
            .map(|face| face.min(2) as u8)
            .unwrap_or(0);
        let text = object
            .get("value")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string();
        faces.retain(|existing: &FaceText| existing.face != face);
        faces.push(FaceText { face, value: text });
    }
    faces
}

fn json_line(value: &serde_json::Value) -> Option<[f64; 4]> {
    let array = value.as_array()?;
    if array.len() < 4 {
        return None;
    }
    Some([
        json_f64(&array[0])?,
        json_f64(&array[1])?,
        json_f64(&array[2])?,
        json_f64(&array[3])?,
    ])
}

fn json_points(value: &serde_json::Value) -> Vec<[f64; 2]> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let point = item.as_array()?;
                    if point.len() < 2 {
                        return None;
                    }
                    Some([json_f64(&point[0])?, json_f64(&point[1])?])
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_new_annotation(value: &serde_json::Value) -> Option<NewAnnotationEdit> {
    let object = value.as_object()?;
    let page = object.get("page").and_then(json_u64).map(|page| page as u32)?;
    let subtype = object.get("subtype")?.as_str()?.to_string();
    let rect = object.get("rect").and_then(json_rect)?;
    let rects = object
        .get("rects")
        .and_then(serde_json::Value::as_array)
        .map(|items| items.iter().filter_map(json_rect).collect())
        .unwrap_or_default();
    let line = object.get("line").and_then(json_line);
    let vertices = object
        .get("vertices")
        .map(json_points)
        .unwrap_or_default();
    let strokes = object
        .get("strokes")
        .or_else(|| object.get("ink_list"))
        .and_then(serde_json::Value::as_array)
        .map(|items| items.iter().map(json_points).collect())
        .unwrap_or_default();
    let line_endings = object.get("line_endings").and_then(|value| {
        let endings = value.as_array()?;
        if endings.len() < 2 {
            return None;
        }
        Some([
            endings[0].as_str()?.to_string(),
            endings[1].as_str()?.to_string(),
        ])
    });
    let color = object.get("color").and_then(json_color).and_then(|values| match values.len() {
        1 => Some([values[0], values[0], values[0]]),
        3 => Some([values[0], values[1], values[2]]),
        _ => None,
    });
    let fill_color = object
        .get("fill_color")
        .and_then(json_color)
        .and_then(|values| match values.len() {
            1 => Some([values[0], values[0], values[0]]),
            3 => Some([values[0], values[1], values[2]]),
            _ => None,
        });
    let opacity = object
        .get("opacity")
        .and_then(json_f64)
        .map(|value| value.clamp(0.0, 1.0) as f32);
    let border_width = object
        .get("border_width")
        .and_then(json_f64)
        .map(|width| width.clamp(0.0, 100.0) as f32);
    let border_style = object
        .get("border_style")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let flags = object
        .get("flags")
        .and_then(json_u64)
        .and_then(|flags| u32::try_from(flags).ok());
    let text = |key: &str| {
        object
            .get(key)
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
    };
    Some(NewAnnotationEdit {
        page,
        subtype,
        rect,
        rects,
        line,
        vertices,
        strokes,
        line_endings,
        color,
        fill_color,
        opacity,
        border_width,
        border_style,
        flags,
        contents: text("contents"),
        author: text("author"),
        name: text("name"),
        subject: text("subject"),
        uri: text("uri"),
    })
}

pub(crate) fn parse_annotation_edit(value: &serde_json::Value) -> Option<AnnotationEdit> {
    let object = value.as_object()?;
    if let Some(create) = object.get("create") {
        return Some(AnnotationEdit {
            create: Some(parse_new_annotation(create)?),
            ..AnnotationEdit::default()
        });
    }
    let page = object
        .get("page")
        .and_then(json_u64)
        .map(|page| page.min(u32::MAX as u64) as u32)
        .unwrap_or(0);
    let id = object.get("id").and_then(|value| {
        let array = value.as_array()?;
        if array.len() < 2 {
            return None;
        }
        let object_id = array[0].as_u64()? as u32;
        let generation = array[1].as_u64()? as u16;
        Some((object_id, generation))
    });
    let rect = object.get("rect").and_then(json_rect);
    let contents = object
        .get("contents")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let color = object.get("color").and_then(json_color).and_then(|values| {
        match values.len() {
            1 => Some([values[0], values[0], values[0]]),
            3 => Some([values[0], values[1], values[2]]),
            _ => None,
        }
    });
    let fill_color = object.get("fill_color").and_then(json_color).and_then(|values| {
        match values.len() {
            1 => Some([values[0], values[0], values[0]]),
            3 => Some([values[0], values[1], values[2]]),
            _ => None,
        }
    });
    let flags = object
        .get("flags")
        .and_then(json_u64)
        .and_then(|flags| u32::try_from(flags).ok());
    let author = object
        .get("author")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let name = object
        .get("name")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let subject = object
        .get("subject")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let opacity = object
        .get("opacity")
        .and_then(json_f64)
        .map(|value| value.clamp(0.0, 1.0) as f32);
    let border_width = object
        .get("border_width")
        .and_then(json_f64)
        .map(|width| width.clamp(0.0, 100.0) as f32);
    let border_style = object
        .get("border_style")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let remove = object
        .get("remove")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if rect.is_none()
        && contents.is_none()
        && color.is_none()
        && fill_color.is_none()
        && flags.is_none()
        && author.is_none()
        && name.is_none()
        && subject.is_none()
        && opacity.is_none()
        && border_width.is_none()
        && border_style.is_none()
        && !remove
    {
        return None;
    }
    Some(AnnotationEdit {
        page,
        id,
        rect,
        contents,
        color,
        fill_color,
        flags,
        author,
        name,
        subject,
        opacity,
        border_width,
        border_style,
        remove,
        create: None,
    })
}

pub(crate) fn parse_icon_edit(value: &serde_json::Value) -> Option<DocumentIconEdit> {
    let object = value.as_object()?;
    let name = object.get("name")?.as_str()?.to_string();
    if name.is_empty() {
        return None;
    }
    let remove = object
        .get("remove")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if remove {
        return Some(DocumentIconEdit {
            name,
            remove: true,
            artwork: None,
            source_icon: None,
        });
    }
    let source_icon = object
        .get("source_icon")
        .and_then(serde_json::Value::as_str)
        .filter(|source| !source.is_empty())
        .map(str::to_string);
    let artwork = object
        .get("artwork")
        .and_then(|value| parse_artwork(value, 0))
        .filter(|artwork| !artwork.bytes.is_empty());
    if artwork.is_none() && source_icon.is_none() {
        return None;
    }
    Some(DocumentIconEdit {
        name,
        remove: false,
        artwork,
        source_icon,
    })
}

/// Parses one JSON field mutation record (`{name, add_field, flags, ...}`).
/// Shared by the QuickJS action envelope and host-facing form edit specs.
pub fn parse_mutation(value: &serde_json::Value) -> Option<FieldMutation> {
    let object = value.as_object()?;
    let name = object.get("name")?.as_str()?.to_string();
    let mut mutation = FieldMutation::new(name);
    mutation.add_field = object.get("add_field").and_then(|value| {
        let added = value.as_object()?;
        let field_type = added
            .get("field_type")
            .or_else(|| added.get("fieldType"))
            .and_then(serde_json::Value::as_str)
            .unwrap_or("text")
            .to_string();
        let page = added
            .get("page")
            .and_then(json_u64)
            .map(|page| page.min(u32::MAX as u64) as u32)
            .unwrap_or(0);
        let rect = added
            .get("rect")
            .and_then(json_rect)
            .unwrap_or([0.0, 0.0, 100.0, 20.0]);
        Some(AddedField {
            field_type,
            page,
            rect,
        })
    });
    mutation.remove_field = object
        .get("remove_field")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    mutation.flags = object
        .get("flags")
        .and_then(json_u64)
        .and_then(|flags| u32::try_from(flags).ok());
    mutation.line_width = object
        .get("line_width")
        .and_then(json_f64)
        .map(|value| value.clamp(0.0, 100.0) as f32);
    mutation.border_style = object
        .get("border_style")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    mutation.user_name = object
        .get("user_name")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    mutation.submit_name = object
        .get("submit_name")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    mutation.annotation_flags = object
        .get("annotation_flags")
        .and_then(json_u64)
        .and_then(|flags| u32::try_from(flags).ok());
    mutation.max_len = object
        .get("max_len")
        .and_then(json_u64)
        .map(|value| value as usize);
    mutation.alignment = object.get("alignment").and_then(json_i64);
    mutation.default_value = object
        .get("default_value")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    mutation.default_appearance = object
        .get("default_appearance")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    mutation.text_font = object
        .get("text_font")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    mutation.text_size = object.get("text_size").and_then(json_f64);
    mutation.text_color = object.get("text_color").and_then(json_color);
    mutation.fill_color = object.get("fill_color").and_then(json_color);
    mutation.stroke_color = object.get("stroke_color").and_then(json_color);
    mutation.border_color = object.get("border_color").and_then(json_color);
    mutation.rich_value = object.get("rich_value").and_then(json_strings);
    mutation.clear_rich_text = object
        .get("clear_rich_text")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    mutation.items = object.get("items").and_then(parse_items);
    mutation.selected_indices = object.get("selected_indices").and_then(|value| {
        value.as_array().map(|array| {
            array
                .iter()
                .filter_map(json_u64)
                .map(|index| index as usize)
                .collect()
        })
    });
    mutation.export_values = object.get("export_values").and_then(json_strings);
    mutation.captions = object.get("captions").map(parse_faces).unwrap_or_default();
    let mut icon_artworks = Vec::new();
    if let Some(icons) = object.get("icons") {
        parse_icon_entries(icons, &mut mutation.icons, &mut icon_artworks);
    }
    for key in ["icon_artworks", "icon_artwork"] {
        if let Some(value) = object.get(key) {
            parse_artwork_list(value, &mut icon_artworks);
        }
    }
    mutation.icon_artworks = icon_artworks;
    if let Some(actions) = object.get("actions").and_then(serde_json::Value::as_array) {
        for action in actions {
            let Some(entry) = action.as_object() else {
                continue;
            };
            let Some(trigger) = entry.get("trigger").and_then(serde_json::Value::as_str) else {
                continue;
            };
            let Some(script) = entry.get("script").and_then(serde_json::Value::as_str) else {
                continue;
            };
            let remove = entry
                .get("remove")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            mutation.actions.push(FieldActionEdit {
                trigger: trigger.to_string(),
                script: script.to_string(),
                remove,
            });
        }
    }
    mutation.widgets = object
        .get("widgets")
        .and_then(serde_json::Value::as_array)
        .map(|items| items.iter().filter_map(parse_widget).collect())
        .unwrap_or_default();
    Some(mutation)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ActionKind, CallbackProvider, FieldEvent, JsRequest, JsValue};

    #[test]
    fn envelope_parses_property_mutations_and_keeps_old_shape() {
        let event = FieldEvent::new("note", JsValue::String("old".to_string()));
        let mut provider = CallbackProvider::new(|request: &JsRequest<'_>| {
            assert_eq!(request.action, ActionKind::Validate);
            Ok(JsValue::String(
                r#"TJS1:{"rc":true,"value":"old","updates":[],"alerts":[],"mutations":[
                    {"name":"note","rich_value":["<b>new</b>"],"flags":0},
                    {"name":"color","items":[{"export":"a","display":"Alpha"},{"export":"b","display":"Beta"}],"selected_indices":[1]},
                    {"name":"button","export_values":["On","Off"],"captions":[{"face":1,"value":"Press"}],"widgets":[{"index":0,"caption":"Go","color":[1,0,0],"background":[0.9,0.9,0.9]}]}
                ]}"#
                    .to_string(),
            ))
        });
        let result =
            crate::run_action(&mut provider, ActionKind::Validate, &event, "", &[]).unwrap();
        assert!(result.accepted);
        assert_eq!(result.value_string().as_deref(), Some("old"));
        assert!(result.updates.is_empty());
        assert_eq!(result.mutations.len(), 3);
        assert_eq!(
            result.mutations[0].rich_markup().as_deref(),
            Some("<b>new</b>")
        );
        assert_eq!(result.mutations[0].flags, Some(0));
        assert_eq!(
            result.mutations[1].items,
            Some(vec![
                ChoiceItem {
                    export: "a".to_string(),
                    display: "Alpha".to_string()
                },
                ChoiceItem {
                    export: "b".to_string(),
                    display: "Beta".to_string()
                }
            ])
        );
        assert_eq!(result.mutations[1].selected_indices, Some(vec![1]));
        assert_eq!(
            result.mutations[2].export_values,
            Some(vec!["On".to_string(), "Off".to_string()])
        );
        assert_eq!(
            result.mutations[2].captions,
            vec![FaceText {
                face: 1,
                value: "Press".to_string()
            }]
        );
        assert_eq!(
            result.mutations[2].widgets[0].caption.as_deref(),
            Some("Go")
        );
        assert_eq!(
            result.mutations[2].widgets[0].color,
            Some(vec![1.0, 0.0, 0.0])
        );
        assert_eq!(
            result.mutations[2].widgets[0].background,
            Some(vec![0.9, 0.9, 0.9])
        );
    }

    #[test]
    fn mutation_merge_overwrites_touched_properties_only() {
        let mut base = FieldMutation::new("f");
        base.items = Some(vec![ChoiceItem {
            export: "a".to_string(),
            display: "A".to_string(),
        }]);
        base.widgets.push(WidgetMutation {
            caption: Some("Old".to_string()),
            ..WidgetMutation::new(0)
        });
        let mut later = FieldMutation::new("f");
        later.selected_indices = Some(vec![1]);
        later.flags = Some(3);
        later.captions.push(FaceText {
            face: 0,
            value: "New".to_string(),
        });
        later.widgets.push(WidgetMutation {
            color: Some(vec![1.0, 0.0, 0.0]),
            ..WidgetMutation::new(0)
        });
        base.merge(&later);
        assert_eq!(base.flags, Some(3));
        assert_eq!(base.selected_indices, Some(vec![1]));
        assert!(base.items.is_some());
        assert_eq!(base.captions.len(), 1);
        assert_eq!(base.widgets.len(), 1);
        assert_eq!(base.widgets[0].caption.as_deref(), Some("Old"));
        assert_eq!(base.widgets[0].color, Some(vec![1.0, 0.0, 0.0]));
    }

    #[test]
    fn envelope_parses_and_merges_annotation_flags() {
        let event = FieldEvent::new("f", JsValue::String("x".to_string()));
        let mut provider = CallbackProvider::new(|_request: &JsRequest<'_>| {
            Ok(JsValue::String(
                r#"TJS1:{"rc":true,"value":"x","updates":[],"alerts":[],"mutations":[
                    {"name":"f","annotation_flags":34}
                ]}"#
                .to_string(),
            ))
        });
        let result =
            crate::run_action(&mut provider, ActionKind::Validate, &event, "", &[]).unwrap();
        assert_eq!(result.mutations[0].annotation_flags, Some(34));
        let mut base = FieldMutation::new("f");
        base.annotation_flags = Some(4);
        let mut later = FieldMutation::new("f");
        later.annotation_flags = Some(36);
        base.merge(&later);
        assert_eq!(base.annotation_flags, Some(36));
    }

    #[test]
    fn envelope_without_mutations_stays_compatible() {
        let event = FieldEvent::new("f", JsValue::String("x".to_string()));
        let mut provider = CallbackProvider::new(|_request: &JsRequest<'_>| {
            Ok(JsValue::String(
                "TJS1:{\"rc\":true,\"value\":\"y\",\"updates\":[{\"name\":\"f\",\"value\":\"y\"}],\"alerts\":[]}"
                    .to_string(),
            ))
        });
        let result =
            crate::run_action(&mut provider, ActionKind::Validate, &event, "", &[]).unwrap();
        assert!(result.accepted);
        assert_eq!(result.value_string().as_deref(), Some("y"));
        assert!(result.mutations.is_empty());
        assert_eq!(result.update_string("f").as_deref(), Some("y"));
    }

    #[cfg(feature = "qjs")]
    #[test]
    fn qjs_reports_rich_choice_button_and_widget_mutations() {
        use crate::qjs::QjsProvider;
        use crate::{FieldEntry, FieldKind, FieldWidget};

        let event = FieldEvent::new("total", JsValue::Null);
        let fields = [
            FieldEntry::new("note", JsValue::String("old".to_string()))
                .with_rich_text("<p>old</p>")
                .with_flags(1 << 25),
            FieldEntry::new("color", JsValue::String("a".to_string()))
                .with_kind(FieldKind::ComboBox)
                .with_items(
                    vec!["a".to_string(), "b".to_string()],
                    vec!["Alpha".to_string(), "Beta".to_string()],
                ),
            FieldEntry::new("check", JsValue::String("Off".to_string()))
                .with_kind(FieldKind::Button)
                .with_export_values(vec!["Yes".to_string()])
                .with_widgets(vec![FieldWidget::new()
                    .with_page(Some(0))
                    .with_export_value("Yes")]),
        ];
        let script = r#"
var note = getField("note");
note.richValue = ["<b>new</b>"];
note.charLimit = 12;
note.alignment = "right";
note.readonly = true;
note.textFont = "F1";
note.textSize = 14;
note.textColor = ["RGB", 0.2, 0.4, 0.6];
var color = getField("color");
color.setItems([["Ex", "x"], ["Why", "y"]]);
color.currentValueIndices = 1;
var check = getField("check");
check.exportValues = ["On", "Off2"];
check.value = "On";
check.buttonSetCaption("Press", 0);
check.buttonSetIcon("icon-data", 1);
check.buttonSetIcon({name: "art", format: "raw-rgb", width: 1, height: 1, bytes: [255, 0, 0]}, 0);
var widget = check.getWidget(0);
widget.caption = "Go";
widget.color = ["RGB", 1, 0, 0];
widget.background = ["G", 0.75];
widget.borderColor = ["RGB", 0, 1, 0];
widget.rect = [10, 20, 120, 60];
widget.rotation = 90;
event.richValue = ["<b>event</b>"];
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
        let by_name = |name: &str| {
            result
                .mutations
                .iter()
                .find(|mutation| mutation.name == name)
                .unwrap_or_else(|| panic!("missing mutation {name}: {:?}", result.mutations))
        };
        let note = by_name("note");
        assert_eq!(note.rich_markup().as_deref(), Some("<b>new</b>"));
        assert_eq!(note.flags, Some(33_554_433));
        assert_eq!(note.max_len, Some(12));
        assert_eq!(note.alignment, Some(2));
        assert_eq!(note.text_font.as_deref(), Some("F1"));
        assert_eq!(note.text_size, Some(14.0));
        assert_eq!(note.text_color, Some(vec![0.2, 0.4, 0.6]));

        let color = by_name("color");
        assert_eq!(
            color.items,
            Some(vec![
                ChoiceItem {
                    export: "x".to_string(),
                    display: "Ex".to_string()
                },
                ChoiceItem {
                    export: "y".to_string(),
                    display: "Why".to_string()
                }
            ])
        );
        assert_eq!(color.selected_indices, Some(vec![1]));

        let check = by_name("check");
        assert_eq!(
            check.export_values,
            Some(vec!["On".to_string(), "Off2".to_string()])
        );
        assert_eq!(
            check.captions,
            vec![FaceText {
                face: 0,
                value: "Press".to_string()
            }]
        );
        assert_eq!(
            check.icons,
            vec![FaceText {
                face: 1,
                value: "icon-data".to_string()
            }]
        );
        assert_eq!(
            check.icon_artworks,
            vec![IconArtwork {
                face: 0,
                bytes: vec![255, 0, 0],
                format: "raw-rgb".to_string(),
                width: Some(1),
                height: Some(1),
                name: Some("art".to_string()),
            }]
        );
        assert_eq!(check.widgets.len(), 1);
        assert_eq!(check.widgets[0].caption.as_deref(), Some("Go"));
        assert_eq!(check.widgets[0].color, Some(vec![1.0, 0.0, 0.0]));
        assert_eq!(check.widgets[0].background, Some(vec![0.75]));
        assert_eq!(check.widgets[0].border_color, Some(vec![0.0, 1.0, 0.0]));
        assert_eq!(check.widgets[0].rect, Some([10.0, 20.0, 120.0, 60.0]));
        assert_eq!(check.widgets[0].rotation, Some(90));
        let total = by_name("total");
        assert_eq!(total.rich_markup().as_deref(), Some("<b>event</b>"));
    }

    #[test]
    fn envelope_parses_geometry_rotation_and_icon_artwork() {
        let event = FieldEvent::new("icon", JsValue::String("old".to_string()));
        let mut provider = CallbackProvider::new(|request: &JsRequest<'_>| {
            assert_eq!(request.action, ActionKind::Validate);
            Ok(JsValue::String(
                r#"TJS1:{"rc":true,"value":"old","updates":[],"alerts":[],"mutations":[
                    {"name":"icon","icons":[{"face":1,"value":"roll"}],
                     "icon_artworks":[
                        {"face":0,"bytes":"AQID","format":"raw-rgb","width":1,"height":1,"name":"art"},
                        {"face":2,"data":"data:image/png;base64,iVBORw0KGgo="}
                     ],
                     "widgets":[{"index":0,"rect":{"left":10,"bottom":20,"right":110,"top":70},"rotation":270,
                        "icon_artwork":{"face":1,"bytes":[4,5],"format":"raw-gray","width":2,"height":1}}]}
                ]}"#
                    .to_string(),
            ))
        });
        let result =
            crate::run_action(&mut provider, ActionKind::Validate, &event, "", &[]).unwrap();
        assert_eq!(result.mutations.len(), 1);
        let mutation = &result.mutations[0];
        assert_eq!(
            mutation.icons,
            vec![FaceText {
                face: 1,
                value: "roll".to_string()
            }]
        );
        assert_eq!(mutation.icon_artworks.len(), 2);
        assert_eq!(
            mutation.icon_artworks[0],
            IconArtwork {
                face: 0,
                bytes: vec![1, 2, 3],
                format: "raw-rgb".to_string(),
                width: Some(1),
                height: Some(1),
                name: Some("art".to_string()),
            }
        );
        assert_eq!(mutation.icon_artworks[1].face, 2);
        assert_eq!(mutation.icon_artworks[1].bytes, b"\x89PNG\r\n\x1a\n");
        assert_eq!(mutation.icon_artworks[1].format, "png");
        let widget = &mutation.widgets[0];
        assert_eq!(widget.rect, Some([10.0, 20.0, 110.0, 70.0]));
        assert_eq!(widget.rotation, Some(270));
        let artwork = widget.icon_artwork.as_ref().unwrap();
        assert_eq!(artwork.face, 1);
        assert_eq!(artwork.bytes, vec![4, 5]);
        assert_eq!(artwork.format, "raw-gray");
        assert_eq!(artwork.width, Some(2));
        assert_eq!(artwork.height, Some(1));
    }

    #[test]
    fn merge_carries_geometry_rotation_and_artwork() {
        let mut base = FieldMutation::new("f");
        base.icon_artworks.push(IconArtwork::new(0, vec![1, 2, 3]));
        base.widgets.push(WidgetMutation {
            rect: Some([0.0, 0.0, 10.0, 10.0]),
            rotation: Some(90),
            ..WidgetMutation::new(0)
        });
        let mut later = FieldMutation::new("f");
        later.icon_artworks.push(IconArtwork::new(0, vec![9, 8]));
        later.icon_artworks.push(IconArtwork::new(2, vec![7]));
        later.widgets.push(WidgetMutation {
            rect: Some([20.0, 30.0, 120.0, 80.0]),
            rotation: Some(180),
            icon_artwork: Some(IconArtwork::new(1, vec![4, 5])),
            ..WidgetMutation::new(0)
        });
        base.merge(&later);
        assert_eq!(base.icon_artworks.len(), 2);
        assert_eq!(base.icon_artworks[0].bytes, vec![9, 8]);
        assert_eq!(base.icon_artworks[1].face, 2);
        assert_eq!(base.widgets[0].rect, Some([20.0, 30.0, 120.0, 80.0]));
        assert_eq!(base.widgets[0].rotation, Some(180));
        assert_eq!(
            base.widgets[0].icon_artwork.as_ref().unwrap().bytes,
            vec![4, 5]
        );
    }
}
