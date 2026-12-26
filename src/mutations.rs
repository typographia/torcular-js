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
    }
}

/// One field's persisted property mutations.  Every field is optional so a
/// later action can overwrite just the properties it touched.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldMutation {
    pub name: String,
    /// `/Ff` field flags; `None` leaves them unchanged.
    pub flags: Option<u32>,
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
        if other.flags.is_some() {
            self.flags = other.flags;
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
        for face in &other.captions {
            self.captions.retain(|existing| existing.face != face.face);
            self.captions.push(face.clone());
        }
        for face in &other.icons {
            self.icons.retain(|existing| existing.face != face.face);
            self.icons.push(face.clone());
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
    widget.icon = object
        .get("icon")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    widget.icon_face = object
        .get("icon_face")
        .and_then(json_u64)
        .map(|face| face.min(2) as u8);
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

pub(crate) fn parse_mutation(value: &serde_json::Value) -> Option<FieldMutation> {
    let object = value.as_object()?;
    let name = object.get("name")?.as_str()?.to_string();
    let mut mutation = FieldMutation::new(name);
    mutation.flags = object
        .get("flags")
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
    mutation.icons = object.get("icons").map(parse_faces).unwrap_or_default();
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
var widget = check.getWidget(0);
widget.caption = "Go";
widget.color = ["RGB", 1, 0, 0];
widget.background = ["G", 0.75];
widget.borderColor = ["RGB", 0, 1, 0];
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
        assert_eq!(check.widgets.len(), 1);
        assert_eq!(check.widgets[0].caption.as_deref(), Some("Go"));
        assert_eq!(check.widgets[0].color, Some(vec![1.0, 0.0, 0.0]));
        assert_eq!(check.widgets[0].background, Some(vec![0.75]));
        assert_eq!(check.widgets[0].border_color, Some(vec![0.0, 1.0, 0.0]));
    }
}
