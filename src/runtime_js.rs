//! JavaScript runtime prelude emitted before every generated action program.
//!
//! Keeping the Acrobat field/document model in one ECMAScript text keeps the
//! host-provided and built-in providers behaviourally identical while
//! `lib.rs` remains the Rust provider contract.

pub(crate) const RUNTIME_JS: &str = r##"var __alerts = [];
var __updates = Object.create(null);
var __field_cache = Object.create(null);
var __effects = [];
var __info_edits = Object.create(null);
var __page_box_edits = [];
var __page_edits = [];
var __document_actions = [];
var __document_scripts = [];
var __watermarks = [];
var __image_watermarks = [];
var __icon_edits = [];
var __doc_icons = [];
if (typeof __doc_meta !== "undefined" && __doc_meta && Array.isArray(__doc_meta.icons)) {
  for (var __initIconIndex = 0; __initIconIndex < __doc_meta.icons.length; __initIconIndex++) {
    var __initIcon = __doc_meta.icons[__initIconIndex];
    if (!__initIcon || typeof __initIcon.name !== "string" || __initIcon.name.length === 0) { continue; }
    var __initIconEntry = {
      name: __initIcon.name,
      format: typeof __initIcon.format === "string" ? __initIcon.format : ""
    };
    if (typeof __initIcon.width === "number" && isFinite(__initIcon.width) && __initIcon.width > 0) {
      __initIconEntry.width = Math.floor(__initIcon.width);
    }
    if (typeof __initIcon.height === "number" && isFinite(__initIcon.height) && __initIcon.height > 0) {
      __initIconEntry.height = Math.floor(__initIcon.height);
    }
    if (typeof __initIcon.data === "string" && __initIcon.data.length > 0) {
      __initIconEntry.data = __initIcon.data;
    }
    __doc_icons.push(__initIconEntry);
  }
}
var __page_label_defs = [];
var __mutations = Object.create(null);
var __event_rich_value = [];
var __calculate_now = false;
var __doc_dirty = (typeof __initial_dirty !== "undefined") ? !!__initial_dirty : false;
var __timer_id = 0;
function __fieldMutation(name) {
  var mutation = __mutations[name];
  if (mutation === undefined) {
    mutation = {};
    __mutations[name] = mutation;
  }
  return mutation;
}
function __actionTrigger(trigger) {
  var lower = String(trigger).toLowerCase();
  if (lower === "k" || lower === "keystroke") { return "Keystroke"; }
  if (lower === "f" || lower === "format") { return "Format"; }
  if (lower === "v" || lower === "validate") { return "Validate"; }
  if (lower === "c" || lower === "calculate") { return "Calculate"; }
  return trigger;
}
function __normalizeRichSegments(value) {
  if (value === null || value === undefined) { return []; }
  var list = Array.isArray(value) ? value : [value];
  var segments = [];
  for (var index = 0; index < list.length; index++) {
    segments.push(list[index] === null || list[index] === undefined ? "" : String(list[index]));
  }
  return segments;
}
function __richPlain(markup) {
  var out = "";
  var index = 0;
  while (index < markup.length) {
    var ch = markup.charAt(index);
    if (ch === "<") {
      var end = markup.indexOf(">", index);
      if (end === -1) { break; }
      var tag = markup.slice(index + 1, end).replace(/^\s+|\s+$/g, "").toLowerCase();
      if (tag.indexOf("br") === 0 || tag === "/p" || tag === "/div" || tag === "/li") {
        if (!/\n$/.test(out)) { out += "\n"; }
      }
      index = end + 1;
      continue;
    }
    if (ch === "&") {
      var semi = markup.indexOf(";", index + 1);
      if (semi !== -1 && semi - index <= 12) {
        var entity = markup.slice(index + 1, semi);
        var decoded = null;
        if (entity === "amp") { decoded = "&"; }
        else if (entity === "lt") { decoded = "<"; }
        else if (entity === "gt") { decoded = ">"; }
        else if (entity === "quot") { decoded = "\""; }
        else if (entity === "apos") { decoded = "'"; }
        else if (/^#x[0-9a-fA-F]+$/.test(entity) || /^#[0-9]+$/.test(entity)) {
          var code = entity.charAt(1).toLowerCase() === "x"
            ? parseInt(entity.slice(2), 16) : parseInt(entity.slice(1), 10);
          if (isFinite(code) && code >= 0 && code <= 0x10ffff &&
              !(code >= 0xd800 && code <= 0xdfff)) {
            decoded = String.fromCodePoint ? String.fromCodePoint(code) : String.fromCharCode(code);
          }
        }
        if (decoded !== null) { out += decoded; index = semi + 1; continue; }
      }
      out += ch;
      index += 1;
      continue;
    }
    out += ch;
    index += 1;
  }
  return out;
}
function __storeRichValue(name, segments) {
  var entry = __fields[name];
  var plain = __richPlain(segments.join(""));
  if (entry !== undefined) { entry.richValue = segments.slice(); }
  __fieldMutation(name).rich_value = segments.slice();
  if (name === __current_name) {
    __event_rich_value = segments.slice();
    __setEventValue(plain);
  } else if (entry !== undefined) {
    entry.value = plain;
  }
  return plain;
}
function __setEventRichValue(value) {
  var segments = __normalizeRichSegments(value);
  __event_rich_value = segments.slice();
  if (__current_name !== "" && __fields[__current_name] !== undefined) {
    __storeRichValue(__current_name, segments);
  } else {
    __setEventValue(__richPlain(segments.join("")));
  }
}
function __dataUriMeta(text) {
  if (typeof text !== "string" || text.slice(0, 5).toLowerCase() !== "data:") { return null; }
  var comma = text.indexOf(",");
  if (comma === -1) { return null; }
  var meta = text.slice(5, comma).toLowerCase();
  if (meta.indexOf(";base64") === -1) { return null; }
  var semi = meta.indexOf(";");
  var mime = semi === -1 ? meta : meta.slice(0, semi);
  var format = mime.indexOf("image/") === 0 ? mime.slice(6) : mime;
  if (format === "jpg" || format === "pjpeg") { format = "jpeg"; }
  return { format: format, base64: text.slice(comma + 1) };
}
function __iconBytes(raw) {
  if (raw === null || raw === undefined) { return null; }
  if (typeof raw === "string") { return raw; }
  if (typeof raw === "object") {
    if (typeof raw.length === "number") {
      var bytes = [];
      for (var index = 0; index < raw.length; index++) {
        var value = Number(raw[index]);
        if (!isFinite(value) || value < 0 || value > 255 || Math.floor(value) !== value) {
          return null;
        }
        bytes.push(value);
      }
      return bytes;
    }
    if (typeof raw.byteLength === "number" && typeof Uint8Array !== "undefined") {
      try { return __iconBytes(new Uint8Array(raw)); } catch (error) {}
    }
    var keys = ["bytes", "data", "stream", "content", "appearance", "image", "pixels", "icon"];
    for (var keyIndex = 0; keyIndex < keys.length; keyIndex++) {
      var nested = raw[keys[keyIndex]];
      if (nested !== undefined && nested !== null && nested !== raw) {
        var resolved = __iconBytes(nested);
        if (resolved !== null) { return resolved; }
      }
    }
  }
  return null;
}
function __parseIconArtwork(oIcon) {
  if (oIcon === null || oIcon === undefined) { return null; }
  if (typeof oIcon === "string") {
    var meta = __dataUriMeta(oIcon);
    if (meta === null) { return null; }
    return { bytes_base64: meta.base64, format: meta.format };
  }
  if (typeof oIcon === "number") { return null; }
  if (Array.isArray(oIcon) || (typeof oIcon === "object" && typeof oIcon.length === "number")) {
    var arrayBytes = __iconBytes(oIcon);
    if (arrayBytes === null) { return null; }
    return { bytes: arrayBytes, format: "" };
  }
  if (typeof oIcon !== "object") { return null; }
  var rawBytes = __iconBytes(oIcon);
  if (rawBytes === null) { return null; }
  var artwork = {};
  if (typeof rawBytes === "string") {
    var meta = __dataUriMeta(rawBytes);
    if (meta !== null) { artwork.bytes_base64 = meta.base64; artwork.format = meta.format; }
    else { artwork.bytes_base64 = rawBytes; }
  } else {
    artwork.bytes = rawBytes;
  }
  var format = oIcon.format || oIcon.mime || oIcon.mimeType || oIcon.contentType || oIcon.type;
  if (typeof format === "string" && format.length > 0) {
    var normalized = format.toLowerCase();
    if (normalized.indexOf("image/") === 0) { normalized = normalized.slice(6); }
    if (normalized === "jpg" || normalized === "pjpeg") { normalized = "jpeg"; }
    artwork.format = normalized;
  }
  if (!artwork.format) { artwork.format = ""; }
  if (typeof oIcon.width === "number" && isFinite(oIcon.width) && oIcon.width > 0) {
    artwork.width = Math.floor(oIcon.width);
  }
  if (typeof oIcon.height === "number" && isFinite(oIcon.height) && oIcon.height > 0) {
    artwork.height = Math.floor(oIcon.height);
  }
  if (typeof oIcon.name === "string" && oIcon.name.length > 0) { artwork.name = oIcon.name; }
  return artwork;
}
function __iconIndexByName(name) {
  for (var index = 0; index < __doc_icons.length; index++) {
    if (__doc_icons[index].name === name) { return index; }
  }
  return -1;
}
function __iconPublic(entry) {
  var result = { name: entry.name, format: typeof entry.format === "string" ? entry.format : "" };
  if (typeof entry.width === "number" && entry.width > 0) { result.width = entry.width; }
  if (typeof entry.height === "number" && entry.height > 0) { result.height = entry.height; }
  if (typeof entry.data === "string" && entry.data.length > 0) {
    result.data = entry.data;
  } else if (Array.isArray(entry.bytes)) {
    result.bytes = entry.bytes.slice();
  }
  return result;
}
function __iconHasBytes(artwork) {
  if (!artwork || typeof artwork !== "object") { return false; }
  if (typeof artwork.bytes_base64 === "string") { return artwork.bytes_base64.length > 0; }
  if (Array.isArray(artwork.bytes)) { return artwork.bytes.length > 0; }
  return false;
}
function __iconCloneArtwork(artwork) {
  if (!artwork || typeof artwork !== "object") { return null; }
  var copy = {};
  if (typeof artwork.bytes_base64 === "string") { copy.bytes_base64 = artwork.bytes_base64; }
  if (Array.isArray(artwork.bytes)) { copy.bytes = artwork.bytes.slice(); }
  if (typeof artwork.format === "string") { copy.format = artwork.format; }
  if (typeof artwork.width === "number") { copy.width = artwork.width; }
  if (typeof artwork.height === "number") { copy.height = artwork.height; }
  if (typeof artwork.name === "string") { copy.name = artwork.name; }
  return copy;
}
function __iconHostUri(path) {
  if (typeof path !== "string" || path.length === 0) { return null; }
  if (typeof __host_files !== "undefined" && __host_files && __host_files[path] !== undefined) {
    return __host_files[path];
  }
  return null;
}
function __iconFormatSupported(artwork) {
  if (!__iconHasBytes(artwork)) { return false; }
  var format = typeof artwork.format === "string" ? artwork.format.toLowerCase() : "";
  if (format.indexOf("image/") === 0) { format = format.slice(6); }
  if (format === "jpg" || format === "pjpeg") { format = "jpeg"; }
  if (format === "" || format === "png" || format === "jpeg" ||
      format === "raw-rgb" || format === "rgb" ||
      format === "raw-rgba" || format === "rgba" ||
      format === "raw-gray" || format === "gray" || format === "grey" || format === "grayscale" ||
      format === "raw-gray-alpha" || format === "gray-alpha" || format === "grey-alpha") {
    return true;
  }
  if (format === "appearance" || format === "form" || format === "form-xobject" || format === "content") {
    return typeof artwork.width === "number" && artwork.width > 0 &&
      typeof artwork.height === "number" && artwork.height > 0;
  }
  return false;
}
function __iconValueSource(value) {
  if (value === null || value === undefined) { return null; }
  if (typeof value === "string") {
    var hostUri = __iconHostUri(value);
    if (hostUri !== null) {
      var hostArtwork = __parseIconArtwork(hostUri);
      if (__iconHasBytes(hostArtwork)) { return { artwork: hostArtwork }; }
    }
    var directArtwork = __parseIconArtwork(value);
    if (__iconHasBytes(directArtwork)) { return { artwork: directArtwork }; }
    if (value.length > 0 && __iconIndexByName(value) >= 0) {
      return { source_icon: value };
    }
    return null;
  }
  if (typeof value !== "object") { return null; }
  var pathCandidate = value.cDIPath || value.cPath || value.path;
  if (typeof pathCandidate === "string") {
    var pathUri = __iconHostUri(pathCandidate);
    if (pathUri !== null) {
      var pathArtwork = __parseIconArtwork(pathUri);
      if (__iconHasBytes(pathArtwork)) { return { artwork: pathArtwork }; }
    }
  }
  var artwork = __parseIconArtwork(value);
  if (__iconHasBytes(artwork)) { return { artwork: artwork }; }
  if (typeof value.name === "string" && value.name.length > 0 && __iconIndexByName(value.name) >= 0) {
    return { source_icon: value.name };
  }
  return null;
}
function __iconEntryFromArtwork(name, artwork) {
  var entry = { name: name, format: typeof artwork.format === "string" ? artwork.format : "" };
  if (typeof artwork.width === "number" && isFinite(artwork.width) && artwork.width > 0) {
    entry.width = Math.floor(artwork.width);
  }
  if (typeof artwork.height === "number" && isFinite(artwork.height) && artwork.height > 0) {
    entry.height = Math.floor(artwork.height);
  }
  if (typeof artwork.bytes_base64 === "string" && artwork.bytes_base64.length > 0) {
    var format = entry.format.toLowerCase();
    if (format === "jpg" || format === "pjpeg") { format = "jpeg"; }
    var mime = format === "png" ? "image/png" : (format === "jpeg" ? "image/jpeg" : "");
    entry.data = "data:" + mime + ";base64," + artwork.bytes_base64;
  } else if (Array.isArray(artwork.bytes)) {
    entry.bytes = artwork.bytes.slice();
  }
  return entry;
}
function __iconUpsert(entry) {
  var index = __iconIndexByName(entry.name);
  if (index >= 0) { __doc_icons[index] = entry; } else { __doc_icons.push(entry); }
}
function __pushIconEdit(name, remove, artwork, sourceIcon) {
  var edit = { name: name, remove: !!remove };
  if (artwork !== null && artwork !== undefined) {
    var copy = __iconCloneArtwork(artwork);
    if (copy !== null) { edit.artwork = copy; }
  }
  if (sourceIcon !== null && sourceIcon !== undefined) {
    edit.source_icon = String(sourceIcon);
  }
  __icon_edits.push(edit);
}
function __clearFaceEntry(name, key, face) {
  var mutation = __fieldMutation(name);
  var list = mutation[key];
  if (!list) { return; }
  var next = [];
  for (var index = 0; index < list.length; index++) {
    if (list[index].face !== face) { next.push(list[index]); }
  }
  mutation[key] = next;
}
function __markIconArtwork(name, face, artwork) {
  var mutation = __fieldMutation(name);
  var list = mutation.icon_artworks;
  if (!list) { list = mutation.icon_artworks = []; }
  var next = [];
  for (var index = 0; index < list.length; index++) {
    if (list[index].face !== face) { next.push(list[index]); }
  }
  if (artwork !== null && artwork !== undefined) {
    var copy = {};
    for (var key in artwork) {
      if (Object.prototype.hasOwnProperty.call(artwork, key)) { copy[key] = artwork[key]; }
    }
    copy.face = face;
    next.push(copy);
    __clearFaceEntry(name, "icons", face);
  }
  mutation.icon_artworks = next;
}
function __iconNameFromValue(icon) {
  if (icon === null || icon === undefined) { return null; }
  if (typeof icon === "string") {
    if (__dataUriMeta(icon) !== null) { return null; }
    return icon;
  }
  if (typeof icon === "object") {
    if (typeof icon.name === "string") { return icon.name; }
    return null;
  }
  return String(icon);
}
function __normalizeColor(value) {
  if (value === null || value === undefined) { return null; }
  if (typeof value === "number") { return isFinite(value) ? [value] : null; }
  if (!Array.isArray(value) || value.length === 0) { return null; }
  var start = 0;
  if (typeof value[0] === "string") {
    if (value[0].toUpperCase() === "T") { return null; }
    start = 1;
  }
  var result = [];
  for (var index = start; index < value.length; index++) {
    var component = Number(value[index]);
    if (!isFinite(component)) { return null; }
    result.push(component);
  }
  return result.length > 0 ? result : null;
}
function __markFlags(name, entry) {
  __fieldMutation(name).flags = entry.flags || 0;
}
function __markItems(name, entry) {
  var items = [];
  var list = entry.items || [];
  for (var index = 0; index < list.length; index++) {
    items.push({
      export: list[index].exportValue === null || list[index].exportValue === undefined
        ? "" : String(list[index].exportValue),
      display: list[index].displayValue === null || list[index].displayValue === undefined
        ? "" : String(list[index].displayValue)
    });
  }
  __fieldMutation(name).items = items;
}
function __markSelection(name, entry) {
  var mutation = __fieldMutation(name);
  if (Array.isArray(entry.currentValueIndices)) {
    mutation.selected_indices = entry.currentValueIndices.slice();
  } else if (typeof entry.currentValueIndices === "number" && entry.currentValueIndices >= 0) {
    mutation.selected_indices = [entry.currentValueIndices];
  } else {
    mutation.selected_indices = [];
  }
}
function __markExports(name, entry) {
  var values = __exportValues(entry);
  var result = [];
  for (var index = 0; index < values.length; index++) {
    result.push(values[index] === null || values[index] === undefined ? "" : String(values[index]));
  }
  __fieldMutation(name).export_values = result;
}
function __markFace(name, key, face, value) {
  var mutation = __fieldMutation(name);
  var list = mutation[key];
  if (!list) { list = mutation[key] = []; }
  var next = [];
  for (var index = 0; index < list.length; index++) {
    if (list[index].face !== face) { next.push(list[index]); }
  }
  if (value !== null && value !== undefined) {
    next.push({ face: face, value: String(value) });
  }
  mutation[key] = next;
}
function __markWidget(name, index, key, value) {
  var mutation = __fieldMutation(name);
  var widgets = mutation.widgets;
  if (!widgets) { widgets = mutation.widgets = []; }
  var widget = null;
  for (var cursor = 0; cursor < widgets.length; cursor++) {
    if (widgets[cursor].index === index) { widget = widgets[cursor]; break; }
  }
  if (widget === null) {
    widget = { index: index };
    widgets.push(widget);
  }
  widget[key] = value;
}
function __recordEffect(kind, target, detail) {
  __effects.push({
    kind: kind === null || kind === undefined ? "" : String(kind),
    target: target === null || target === undefined ? null : String(target),
    detail: detail === null || detail === undefined ? null : String(detail)
  });
}
function __entryFlag(entry, bit) {
  return !!(entry && entry.flags && (entry.flags & (1 << bit)));
}
function __entryFlagProp(entry, name, bit) {
  return entry && entry[name] !== undefined ? !!entry[name] : __entryFlag(entry, bit);
}
function __setEntryFlagProp(fieldName, entry, name, bit, value) {
  entry[name] = !!value;
  var flags = entry.flags || 0;
  if (value) { entry.flags = flags | (1 << bit); }
  else { entry.flags = flags & ~(1 << bit); }
  __markFlags(fieldName, entry);
}
var __ANNOTATION_HIDDEN = 2;
var __ANNOTATION_PRINT = 4;
var __ANNOTATION_NOVIEW = 32;
function __annotationFlags(entry) {
  if (entry && entry.annotation_flags !== undefined && entry.annotation_flags !== null) {
    return Number(entry.annotation_flags) >>> 0;
  }
  return __ANNOTATION_PRINT;
}
function __displayModeFromFlags(flags) {
  var noView = (flags & __ANNOTATION_HIDDEN) !== 0 || (flags & __ANNOTATION_NOVIEW) !== 0;
  var printable = (flags & __ANNOTATION_PRINT) !== 0;
  if (noView) { return printable ? 3 : 1; }
  return printable ? 0 : 2;
}
function __flagsFromDisplayMode(flags, mode) {
  flags = flags >>> 0;
  mode = Math.floor(Number(mode));
  if (!isFinite(mode) || mode < 0) { mode = 0; }
  if (mode > 3) { mode = 3; }
  if (mode === 0) {
    return ((flags & ~(__ANNOTATION_HIDDEN | __ANNOTATION_NOVIEW)) | __ANNOTATION_PRINT) >>> 0;
  }
  if (mode === 1) {
    return ((flags & ~(__ANNOTATION_NOVIEW | __ANNOTATION_PRINT)) | __ANNOTATION_HIDDEN) >>> 0;
  }
  if (mode === 2) {
    return (flags & ~(__ANNOTATION_HIDDEN | __ANNOTATION_NOVIEW | __ANNOTATION_PRINT)) >>> 0;
  }
  return ((flags & ~__ANNOTATION_HIDDEN) | __ANNOTATION_NOVIEW | __ANNOTATION_PRINT) >>> 0;
}
function __setAnnotationFlags(fieldName, entry, flags) {
  entry.annotation_flags = flags >>> 0;
  __fieldMutation(fieldName).annotation_flags = entry.annotation_flags;
  if (entry.widgets && entry.widgets.length) {
    for (var widgetIndex = 0; widgetIndex < entry.widgets.length; widgetIndex++) {
      if (entry.widgets[widgetIndex]) {
        entry.widgets[widgetIndex].annotation_flags = entry.annotation_flags;
      }
    }
  }
}
function __widgetAnnotationFlags(entry, index) {
  if (entry && entry.widgets && entry.widgets[index] &&
      entry.widgets[index].annotation_flags !== undefined &&
      entry.widgets[index].annotation_flags !== null) {
    return Number(entry.widgets[index].annotation_flags) >>> 0;
  }
  return __annotationFlags(entry);
}
function __setWidgetAnnotationFlags(fieldName, entry, index, flags) {
  flags = flags >>> 0;
  if (!entry.widgets) { entry.widgets = []; }
  while (entry.widgets.length <= index) { entry.widgets.push({}); }
  entry.widgets[index].annotation_flags = flags;
  __markWidget(fieldName, index, "annotation_flags", flags);
}
function __displayMode(entry) {
  return __displayModeFromFlags(__annotationFlags(entry));
}
function __setDisplayMode(fieldName, entry, mode) {
  __setAnnotationFlags(fieldName, entry, __flagsFromDisplayMode(__annotationFlags(entry), mode));
}
function __unsupported(name) {
  return function () {
    throw new Error(name + " is not supported by Torcular");
  };
}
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
function __entryDefault(entry) {
  if (entry && entry.has_default) { return entry.default_value; }
  if (entry && (entry.kind === "button")) { return "Off"; }
  return "";
}
function __entryRichText(entry) {
  if (!entry) { return false; }
  if (entry.richText !== undefined) { return !!entry.richText; }
  if (entry.rich_text !== undefined && entry.rich_text !== null) { return true; }
  return !!(entry.flags && (entry.flags & 0x2000000));
}
function __parseDefaultAppearance(entry) {
  var da = entry && entry.default_appearance ? String(entry.default_appearance) : "";
  var result = { font: "", size: 0 };
  var match = /(?:\/([^\s\/]+)|([^\s\/]+))\s+([0-9]+(?:\.[0-9]+)?)\s+Tf/.exec(da);
  if (match) {
    result.font = match[1] || match[2] || "";
    result.size = parseFloat(match[3]);
  }
  return result;
}
function __entryRichValue(entry) {
  if (!entry) { return []; }
  if (entry.richValue !== undefined) { return entry.richValue; }
  if (entry.rich_text !== undefined && entry.rich_text !== null) {
    return [entry.rich_text];
  }
  return [];
}
function __isChoice(entry) {
  return !!entry && (entry.kind === "combobox" || entry.kind === "listbox");
}
function __ensureItems(entry) {
  if (!entry.items) { entry.items = []; }
  return entry.items;
}
function __exportValues(entry) {
  if (!entry.export_values) {
    if (entry.widgets && entry.widgets.length > 0) {
      var names = [];
      for (var index = 0; index < entry.widgets.length; index++) {
        var name = entry.widgets[index].export_value;
        names.push(name === null || name === undefined ? "Yes" : String(name));
      }
      entry.export_values = names;
    } else {
      entry.export_values = entry.kind === "button" ? ["Yes"] : [];
    }
  }
  return entry.export_values;
}
function __widgetCount(entry) {
  if (entry && entry.widgets && entry.widgets.length > 0) { return entry.widgets.length; }
  if (entry && entry.kind === "button") { return Math.max(1, __exportValues(entry).length); }
  return 1;
}
function __widgetPage(entry, index) {
  if (entry && entry.widgets && entry.widgets[index] &&
      entry.widgets[index].page !== null && entry.widgets[index].page !== undefined) {
    return Number(entry.widgets[index].page);
  }
  return entry && entry.page !== null && entry.page !== undefined ? Number(entry.page) : 0;
}
function __widgetRect(entry, index) {
  if (entry && entry.widget_rects && Array.isArray(entry.widget_rects[index])) {
    return entry.widget_rects[index].slice();
  }
  if (entry && entry.widgets && entry.widgets[index] && Array.isArray(entry.widgets[index].rect)) {
    return entry.widgets[index].rect.slice();
  }
  return null;
}
function __widgetRotation(entry, index) {
  if (entry && entry.widget_rotations && entry.widget_rotations[index] !== undefined) {
    return entry.widget_rotations[index];
  }
  if (entry && entry.widgets && entry.widgets[index] &&
      entry.widgets[index].rotation !== undefined && entry.widgets[index].rotation !== null) {
    return Number(entry.widgets[index].rotation);
  }
  return 0;
}
function __setButtonValue(name, entry, value, isCurrent) {
  var exports = __exportValues(entry);
  var isRadio = __entryFlag(entry, 15);
  if (!isRadio) {
    var text = value === null || value === undefined ? "" : String(value);
    var next = text !== "" && text !== "Off" && exports.indexOf(text) !== -1 ? text : "Off";
    __setFieldValue(name, next, isCurrent);
    return;
  }
  if (value === null || value === undefined) {
    __setFieldValue(name, "", isCurrent);
    return;
  }
  var radioValue = String(value);
  if (exports.indexOf(radioValue) !== -1) {
    __setFieldValue(name, radioValue, isCurrent);
    return;
  }
  if (radioValue === "Off" && exports.length === 2) {
    var current = String(__fieldValue(entry));
    var currentIndex = exports.indexOf(current);
    var nextIndex = (1 + (currentIndex === -1 ? -1 : currentIndex)) % 2;
    __setFieldValue(name, exports[nextIndex], isCurrent);
    return;
  }
}
function __widgetIndex(entry, nWidget) {
  if (nWidget === null || nWidget === undefined) { return -1; }
  var index = Number(nWidget);
  if (!isFinite(index) || Math.floor(index) !== index) { return -1; }
  if (String(index) !== String(nWidget)) { return -1; }
  var values = __exportValues(entry);
  if (index < 0 || index >= values.length) { return -1; }
  return index;
}
function __ensureChoiceState(entry) {
  __ensureItems(entry);
  if (entry.multipleSelection === undefined) {
    entry.multipleSelection = !!(entry.flags && (entry.flags & (1 << 21)));
  }
  if (entry.currentValueIndices === undefined) {
    if (entry.selected_indices && entry.selected_indices.length > 0) {
      entry.currentValueIndices = entry.multipleSelection
        ? entry.selected_indices.slice()
        : entry.selected_indices[0];
    } else {
      var initial = entry.multipleSelection ? [] : 0;
      if (!entry.multipleSelection && entry.value !== undefined && entry.value !== null) {
        for (var index = 0; index < entry.items.length; index++) {
          if (entry.items[index].exportValue === entry.value) { initial = index; break; }
        }
      }
      entry.currentValueIndices = initial;
    }
  }
  return entry;
}
function __setFieldValue(name, value, isCurrent) {
  var entry = __fields[name];
  var previous = entry === undefined ? undefined : __fieldValue(entry);
  if (entry === undefined) {
    __fields[name] = { value: value, kind: "text", page: null };
  } else {
    entry.value = value;
  }
  __updates[name] = value;
  if (isCurrent) { __event_value = value; }
  if (previous === undefined || previous !== value) { __doc_dirty = true; }
}
function __setEventValue(value) {
  __event_value = value;
  if (__fields[__current_name] !== undefined) {
    if (__fieldValue(__fields[__current_name]) !== value) { __doc_dirty = true; }
    __fields[__current_name].value = value;
  }
}
function __terminalChildren(name) {
  var children = [];
  var prefix = name + ".";
  for (var index = 0; index < __field_names.length; index++) {
    var full = __field_names[index];
    if (full === name || full.indexOf(prefix) === 0) { children.push(full); }
  }
  return children;
}
function __resolveFieldName(name) {
  if (name && typeof name === "object") { name = name.cName; }
  if (typeof name !== "string" || name === "") { return null; }
  if (__fields[name] !== undefined) { return name; }
  var childIndex = null;
  var hash = name.indexOf("#");
  if (hash !== -1) {
    childIndex = Math.floor(parseFloat(name.slice(hash + 1)));
    name = name.slice(0, hash);
  }
  var candidate = null;
  for (var index = 0; index < __field_names.length; index++) {
    var full = __field_names[index];
    if (full === name || full.slice(-(name.length + 1)) === "." + name) {
      candidate = full;
      break;
    }
  }
  if (candidate === null) { return null; }
  if (childIndex !== null && !isNaN(childIndex)) {
    var children = __terminalChildren(candidate);
    if (children.length > 0) {
      if (childIndex < 0 || childIndex >= children.length) { childIndex = 0; }
      return children[childIndex];
    }
  }
  return candidate;
}
function __resetForm(aFields) {
  if (aFields && typeof aFields === "object" && !Array.isArray(aFields)) {
    aFields = aFields.aFields;
  }
  var selected = null;
  if (aFields === null || aFields === undefined) {
    selected = __field_names.slice();
  } else {
    if (typeof aFields === "string") { aFields = [aFields]; }
    if (!Array.isArray(aFields)) { aFields = []; }
    selected = [];
    for (var index = 0; index < aFields.length; index++) {
      var item = aFields[index];
      if (!item) { continue; }
      if (typeof item !== "string" && typeof item.name === "string") {
        item = item.name;
      }
      var resolved = __resolveFieldName(item);
      if (resolved !== null) {
        var kids = __terminalChildren(resolved);
        for (var kid = 0; kid < kids.length; kid++) {
          if (selected.indexOf(kids[kid]) === -1) { selected.push(kids[kid]); }
        }
      }
    }
  }
  for (var index = 0; index < selected.length; index++) {
    var name = selected[index];
    var entry = __fields[name];
    if (entry === undefined) { continue; }
    var value = __entryDefault(entry);
    if (__isChoice(entry)) {
      __ensureChoiceState(entry);
      entry.currentValueIndices = entry.multipleSelection ? [] : 0;
      __markSelection(name, entry);
    }
    __setFieldValue(name, value, name === __current_name);
  }
  if (typeof doc !== "undefined" && doc.calculate) { __calculate_now = true; }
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
    doc: doc,
    getField: getField,
    resolveNode: function () { return {}; }
  };
  Object.defineProperty(object, "page", {
    enumerable: true,
    get: function () {
      return entry.page === undefined || entry.page === null ? 0 : Number(entry.page);
    },
    set: function () { throw new Error("field.page is read-only"); }
  });
  Object.defineProperty(object, "rect", {
    enumerable: true,
    get: function () {
      return Array.isArray(entry.rect) ? entry.rect.slice() : null;
    },
    set: function () { throw new Error("field.rect is read-only"); }
  });
  Object.defineProperty(object, "userName", {
    enumerable: true,
    get: function () {
      return entry.user_name === undefined || entry.user_name === null ? "" : String(entry.user_name);
    },
    set: function (value) {
      entry.user_name = value === null || value === undefined ? "" : String(value);
      __fieldMutation(name).user_name = entry.user_name;
    }
  });
  Object.defineProperty(object, "submitName", {
    enumerable: true,
    get: function () {
      return entry.submit_name === undefined || entry.submit_name === null ? "" : String(entry.submit_name);
    },
    set: function (value) {
      entry.submit_name = value === null || value === undefined ? "" : String(value);
      __fieldMutation(name).submit_name = entry.submit_name;
    }
  });
  Object.defineProperty(object, "lineWidth", {
    enumerable: true,
    get: function () {
      return entry.line_width === undefined || entry.line_width === null ? 1 : Number(entry.line_width);
    },
    set: function (value) {
      var width = Number(value);
      if (!isFinite(width)) { return; }
      width = Math.max(0, Math.min(100, width));
      entry.line_width = width;
      __fieldMutation(name).line_width = width;
    }
  });
  Object.defineProperty(object, "borderStyle", {
    enumerable: true,
    get: function () {
      return entry.border_style === undefined || entry.border_style === null ? "solid" : String(entry.border_style);
    },
    set: function (value) {
      var style = String(value === null || value === undefined ? "" : value).toLowerCase();
      var names = { s: "solid", d: "dashed", b: "beveled", i: "inset", u: "underline" };
      if (names[style] !== undefined) { style = names[style]; }
      if (style !== "solid" && style !== "dashed" && style !== "beveled" &&
          style !== "inset" && style !== "underline") { return; }
      entry.border_style = style;
      __fieldMutation(name).border_style = style;
    }
  });
  Object.defineProperty(object, "type", {
    enumerable: true,
    get: function () {
      return name === __current_name ? __current_type : __typeOfKind(entry.kind);
    }
  });
  function __defineFieldKindBool(prop, predicate) {
    Object.defineProperty(object, prop, {
      enumerable: true,
      get: function () { return !!predicate(entry); }
    });
  }
  __defineFieldKindBool("isText", function (entry) { return entry.kind === "text"; });
  __defineFieldKindBool("isButton", function (entry) {
    return entry.kind === "button" || entry.kind === "pushbutton";
  });
  __defineFieldKindBool("isPushButton", function (entry) {
    return entry.kind === "pushbutton" || __entryFlag(entry, 16);
  });
  __defineFieldKindBool("isRadioButton", function (entry) {
    return entry.kind === "button" && __entryFlag(entry, 15) && !__entryFlag(entry, 16);
  });
  __defineFieldKindBool("isCheckBox", function (entry) {
    return entry.kind === "button" && !__entryFlag(entry, 15) && !__entryFlag(entry, 16);
  });
  __defineFieldKindBool("isCombo", function (entry) { return entry.kind === "combobox"; });
  __defineFieldKindBool("isListBox", function (entry) { return entry.kind === "listbox"; });
  __defineFieldKindBool("isSignature", function (entry) { return entry.kind === "signature"; });
  Object.defineProperty(object, "value", {
    enumerable: true,
    get: function () { return __fieldValue(entry); },
    set: function (value) {
      if (entry.kind === "button") {
        __setButtonValue(name, entry, value, name === __current_name);
        return;
      }
      __setFieldValue(name, value, name === __current_name);
      if (__isChoice(entry)) {
        __ensureChoiceState(entry);
        var items = entry.items;
        if (Array.isArray(value) && entry.multipleSelection) {
          var valueIndices = [];
          for (var index = 0; index < items.length; index++) {
            if (value.indexOf(items[index].exportValue) !== -1) { valueIndices.push(index); }
          }
          entry.currentValueIndices = valueIndices;
        } else {
          var single = Array.isArray(value) ? value[0] : value;
          for (var index = 0; index < items.length; index++) {
            if (items[index].exportValue === single) {
              entry.currentValueIndices = index;
              break;
            }
          }
        }
        __markSelection(name, entry);
      }
    }
  });
  Object.defineProperty(object, "valueAsString", {
    enumerable: true,
    get: function () { return __fieldString(entry); },
    set: function () {}
  });
  Object.defineProperty(object, "display", {
    enumerable: true,
    get: function () { return __displayMode(entry); },
    set: function (value) { __setDisplayMode(name, entry, value); }
  });
  Object.defineProperty(object, "hidden", {
    enumerable: true,
    get: function () {
      var mode = __displayMode(entry);
      return mode === 1 || mode === 3;
    },
    set: function (value) { __setDisplayMode(name, entry, value ? 1 : 0); }
  });
  Object.defineProperty(object, "print", {
    enumerable: true,
    get: function () {
      var mode = __displayMode(entry);
      return mode !== 1 && mode !== 2;
    },
    set: function (value) {
      var mode = __displayMode(entry);
      var next = value
        ? (mode === 2 ? 0 : (mode === 1 ? 3 : mode))
        : (mode === 0 ? 2 : (mode === 3 ? 1 : mode));
      __setDisplayMode(name, entry, next);
    }
  });
  Object.defineProperty(object, "isNull", {
    enumerable: true,
    get: function () {
      var value = __fieldValue(entry);
      return value === null || value === undefined || value === "";
    }
  });
  Object.defineProperty(object, "defaultValue", {
    enumerable: true,
    get: function () { return __entryDefault(entry); },
    set: function (value) {
      entry.default_value = value;
      entry.has_default = true;
      __fieldMutation(name).default_value = value === null || value === undefined ? "" : String(value);
    }
  });
  Object.defineProperty(object, "readonly", {
    enumerable: true,
    get: function () { return entry.readonly !== undefined ? !!entry.readonly : __entryFlag(entry, 0); },
    set: function (value) { __setEntryFlagProp(name, entry, "readonly", 0, value); }
  });
  Object.defineProperty(object, "required", {
    enumerable: true,
    get: function () { return entry.required !== undefined ? !!entry.required : __entryFlag(entry, 1); },
    set: function (value) { __setEntryFlagProp(name, entry, "required", 1, value); }
  });
  Object.defineProperty(object, "multiline", {
    enumerable: true,
    get: function () { return __entryFlagProp(entry, "multiline", 12); },
    set: function (value) { __setEntryFlagProp(name, entry, "multiline", 12, value); }
  });
  Object.defineProperty(object, "password", {
    enumerable: true,
    get: function () { return __entryFlagProp(entry, "password", 13); },
    set: function (value) { __setEntryFlagProp(name, entry, "password", 13, value); }
  });
  Object.defineProperty(object, "fileSelect", {
    enumerable: true,
    get: function () { return __entryFlagProp(entry, "fileSelect", 20); },
    set: function (value) { __setEntryFlagProp(name, entry, "fileSelect", 20, value); }
  });
  Object.defineProperty(object, "doNotSpellCheck", {
    enumerable: true,
    get: function () { return __entryFlagProp(entry, "doNotSpellCheck", 22); },
    set: function (value) { __setEntryFlagProp(name, entry, "doNotSpellCheck", 22, value); }
  });
  Object.defineProperty(object, "doNotScroll", {
    enumerable: true,
    get: function () { return __entryFlagProp(entry, "doNotScroll", 23); },
    set: function (value) { __setEntryFlagProp(name, entry, "doNotScroll", 23, value); }
  });
  Object.defineProperty(object, "comb", {
    enumerable: true,
    get: function () { return __entryFlagProp(entry, "comb", 24); },
    set: function (value) { __setEntryFlagProp(name, entry, "comb", 24, value); }
  });
  Object.defineProperty(object, "editable", {
    enumerable: true,
    get: function () { return __entryFlagProp(entry, "editable", 18); },
    set: function (value) { __setEntryFlagProp(name, entry, "editable", 18, value); }
  });
  Object.defineProperty(object, "charLimit", {
    enumerable: true,
    get: function () { return entry.max_len === undefined || entry.max_len === null ? 0 : entry.max_len; },
    set: function (value) {
      if (typeof value !== "number") { throw new Error("Invalid argument value"); }
      entry.max_len = Math.max(0, Math.floor(value));
      __fieldMutation(name).max_len = entry.max_len;
    }
  });
  Object.defineProperty(object, "maxLength", {
    enumerable: true,
    get: function () { return object.charLimit; },
    set: function (value) { object.charLimit = value; }
  });
  Object.defineProperty(object, "rotation", {
    enumerable: true,
    get: function () { return __widgetRotation(entry, 0); },
    set: function (value) {
      var degrees = Number(value);
      if (!isFinite(degrees)) { return; }
      var normalized = Math.round(degrees / 90) * 90;
      normalized = ((normalized % 360) + 360) % 360;
      var count = __widgetCount(entry);
      if (!entry.widget_rotations) { entry.widget_rotations = []; }
      for (var index = 0; index < count; index++) {
        entry.widget_rotations[index] = normalized;
        __markWidget(name, index, "rotation", normalized);
      }
    }
  });
  Object.defineProperty(object, "alignment", {
    enumerable: true,
    get: function () { return entry.alignment === undefined || entry.alignment === null ? 0 : entry.alignment; },
    set: function (value) {
      if (typeof value === "string") {
        var lower = value.toLowerCase();
        entry.alignment = lower === "center" ? 1 : lower === "right" ? 2 : 0;
      } else {
        var number = Math.floor(Number(value));
        entry.alignment = isFinite(number) ? Math.min(2, Math.max(0, number)) : 0;
      }
      __fieldMutation(name).alignment = entry.alignment;
    }
  });
  Object.defineProperty(object, "textFont", {
    enumerable: true,
    get: function () {
      if (entry.text_font !== undefined) { return entry.text_font; }
      return __parseDefaultAppearance(entry).font;
    },
    set: function (value) {
      entry.text_font = value === null || value === undefined ? "" : String(value);
      __fieldMutation(name).text_font = entry.text_font;
    }
  });
  Object.defineProperty(object, "textSize", {
    enumerable: true,
    get: function () {
      if (entry.text_size !== undefined) { return entry.text_size; }
      return __parseDefaultAppearance(entry).size;
    },
    set: function (value) {
      entry.text_size = Number(value) || 0;
      __fieldMutation(name).text_size = entry.text_size;
    }
  });
  function __defineFieldColorProp(prop, storage, mutationKey) {
    Object.defineProperty(object, prop, {
      enumerable: true,
      get: function () { return entry[storage] !== undefined ? entry[storage] : null; },
      set: function (value) {
        var color = __normalizeColor(value);
        if (color === null) { return; }
        entry[storage] = color;
        __fieldMutation(name)[mutationKey] = color;
      }
    });
  }
  __defineFieldColorProp("textColor", "text_color", "text_color");
  __defineFieldColorProp("fgColor", "text_color", "text_color");
  __defineFieldColorProp("fillColor", "fill_color", "fill_color");
  __defineFieldColorProp("bgColor", "fill_color", "fill_color");
  __defineFieldColorProp("backgroundColor", "fill_color", "fill_color");
  __defineFieldColorProp("strokeColor", "stroke_color", "stroke_color");
  __defineFieldColorProp("borderColor", "border_color", "border_color");
  Object.defineProperty(object, "radiosInUnison", {
    enumerable: true,
    get: function () { return __entryFlag(entry, 25); },
    set: function (value) { __setEntryFlagProp(name, entry, "radiosInUnison", 25, value); }
  });
  Object.defineProperty(object, "commitOnSelChange", {
    enumerable: true,
    get: function () { return __entryFlag(entry, 26); },
    set: function (value) { __setEntryFlagProp(name, entry, "commitOnSelChange", 26, value); }
  });
  Object.defineProperty(object, "richText", {
    enumerable: true,
    get: function () { return __entryRichText(entry); },
    set: function (value) {
      entry.richText = !!value;
      var flags = entry.flags || 0;
      if (value) { entry.flags = flags | (1 << 25); }
      else { entry.flags = flags & ~(1 << 25); }
      __markFlags(name, entry);
    }
  });
  Object.defineProperty(object, "richValue", {
    enumerable: true,
    get: function () { return __entryRichValue(entry); },
    set: function (value) {
      __storeRichValue(name, __normalizeRichSegments(value));
    }
  });
  Object.defineProperty(object, "exportValues", {
    enumerable: true,
    get: function () { return __exportValues(entry); },
    set: function (value) {
      var values = Array.isArray(value) ? value.slice() : [value];
      var result = [];
      for (var index = 0; index < values.length; index++) {
        result.push(values[index] === null || values[index] === undefined ? "" : String(values[index]));
      }
      entry.export_values = result;
      __markExports(name, entry);
      if (entry.kind === "button") {
        var current = String(__fieldValue(entry));
        if (current !== "" && current !== "Off" && result.indexOf(current) === -1) {
          __setFieldValue(name, "Off", name === __current_name);
        }
      }
    }
  });
  Object.defineProperty(object, "numWidgets", {
    enumerable: true,
    get: function () { return __widgetCount(entry); }
  });
  Object.defineProperty(object, "multipleSelection", {
    enumerable: true,
    get: function () {
      if (!__isChoice(entry)) { return false; }
      return !!__ensureChoiceState(entry).multipleSelection;
    },
    set: function (value) {
      if (!__isChoice(entry)) { return; }
      __ensureChoiceState(entry);
      __setEntryFlagProp(name, entry, "multipleSelection", 21, value);
      if (!value && Array.isArray(entry.currentValueIndices)) {
        entry.currentValueIndices = entry.currentValueIndices.length > 0 ? entry.currentValueIndices[0] : 0;
        __markSelection(name, entry);
      }
    }
  });
  Object.defineProperty(object, "numItems", {
    enumerable: true,
    get: function () {
      if (!__isChoice(entry)) { throw new Error("Not a choice widget"); }
      return __ensureItems(entry).length;
    },
    set: function () { throw new Error("field.numItems is read-only"); }
  });
  Object.defineProperty(object, "currentValueIndices", {
    enumerable: true,
    get: function () {
      if (!__isChoice(entry)) { return 0; }
      return __ensureChoiceState(entry).currentValueIndices;
    },
    set: function (indices) {
      if (!__isChoice(entry)) { return; }
      __ensureChoiceState(entry);
      if (!Array.isArray(indices)) { indices = [indices]; }
      var items = entry.items;
      var valid = true;
      for (var index = 0; index < indices.length; index++) {
        if (typeof indices[index] !== "number" ||
            Math.floor(indices[index]) !== indices[index] ||
            indices[index] < 0 || indices[index] >= items.length) {
          valid = false;
          break;
        }
      }
      if (!valid) { return; }
      indices = indices.slice().sort(function (a, b) { return a - b; });
      if (entry.multipleSelection) {
        entry.currentValueIndices = indices;
        var values = [];
        for (var index = 0; index < indices.length; index++) {
          values.push(items[indices[index]].exportValue);
        }
        __setFieldValue(name, values, name === __current_name);
        __markSelection(name, entry);
      } else if (indices.length > 0) {
        entry.currentValueIndices = indices[0];
        __setFieldValue(name, items[indices[0]].exportValue, name === __current_name);
        __markSelection(name, entry);
      }
    }
  });
  object.getArray = function () {
    var names = __terminalChildren(name);
    var result = [];
    for (var index = 0; index < names.length; index++) {
      var kid = __fieldObject(names[index]);
      if (kid !== null) { result.push(kid); }
    }
    return result;
  };
  object.getItemAt = function (nIdx, bExportValue) {
    if (!__isChoice(entry)) { throw new Error("Not a choice widget"); }
    var items = __ensureItems(entry);
    var index = Number(nIdx);
    if (!isFinite(index) || index < 0 || index >= items.length) {
      index = items.length - 1;
    }
    if (index < 0) { return ""; }
    return bExportValue ? items[index].exportValue : items[index].displayValue;
  };
  object.setItems = function (oArray) {
    if (!__isChoice(entry)) { throw new Error("Not a choice widget"); }
    __ensureChoiceState(entry);
    var items = [];
    if (oArray) {
      for (var index = 0; index < oArray.length; index++) {
        var element = oArray[index];
        var displayValue;
        var exportValue;
        if (Array.isArray(element)) {
          displayValue = element[0] === null || element[0] === undefined ? "" : String(element[0]);
          exportValue = element[1] === null || element[1] === undefined ? "" : String(element[1]);
        } else {
          displayValue = exportValue = element === null || element === undefined ? "" : String(element);
        }
        items.push({ displayValue: displayValue, exportValue: exportValue });
      }
    }
    entry.items = items;
    entry.currentValueIndices = entry.multipleSelection ? [] : 0;
    __markItems(name, entry);
    __markSelection(name, entry);
  };
  object.clearItems = function () {
    if (!__isChoice(entry)) { throw new Error("Not a choice widget"); }
    __ensureChoiceState(entry);
    entry.items = [];
    entry.currentValueIndices = entry.multipleSelection ? [] : 0;
    __markItems(name, entry);
    __markSelection(name, entry);
  };
  object.insertItemAt = function (cName, cExport, nIdx) {
    if (!__isChoice(entry)) { throw new Error("Not a choice widget"); }
    if (!cName) { return; }
    var items = __ensureChoiceState(entry).items;
    var index = nIdx === undefined ? 0 : Math.floor(Number(nIdx));
    if (!isFinite(index) || index < 0 || index > items.length) { index = items.length; }
    for (var itemIndex = 0; itemIndex < items.length; itemIndex++) {
      if (items[itemIndex].displayValue === String(cName)) { return; }
    }
    if (cExport === undefined) { cExport = cName; }
    var item = {
      displayValue: String(cName),
      exportValue: cExport === null ? "" : String(cExport)
    };
    items.splice(index, 0, item);
    if (Array.isArray(entry.currentValueIndices)) {
      for (var current = 0; current < entry.currentValueIndices.length; current++) {
        if (entry.currentValueIndices[current] >= index) {
          entry.currentValueIndices[current] += 1;
        }
      }
    } else if (entry.currentValueIndices >= index) {
      entry.currentValueIndices += 1;
    }
    __markItems(name, entry);
    __markSelection(name, entry);
  };
  object.deleteItemAt = function (nIdx) {
    if (!__isChoice(entry)) { throw new Error("Not a choice widget"); }
    var items = __ensureChoiceState(entry).items;
    if (items.length === 0) { return; }
    var index;
    if (nIdx === null || nIdx === undefined) {
      index = Array.isArray(entry.currentValueIndices)
        ? entry.currentValueIndices[0]
        : entry.currentValueIndices;
      if (!index) { index = 0; }
    } else {
      index = Math.floor(Number(nIdx));
      if (!isFinite(index) || index < 0 || index >= items.length) { index = items.length - 1; }
    }
    items.splice(index, 1);
    if (Array.isArray(entry.currentValueIndices)) {
      var next = [];
      for (var current = 0; current < entry.currentValueIndices.length; current++) {
        var selected = entry.currentValueIndices[current];
        if (selected === index) { continue; }
        if (selected > index) { selected -= 1; }
        next.push(selected);
      }
      entry.currentValueIndices = next;
    } else if (entry.currentValueIndices === index) {
      entry.currentValueIndices = items.length > 0 ? 0 : -1;
    } else if (entry.currentValueIndices > index) {
      entry.currentValueIndices -= 1;
    }
    __markItems(name, entry);
    __markSelection(name, entry);
  };
  object.checkThisBox = function (nWidget, bCheckIt) {
    if (entry.kind !== "button") { return; }
    var index = __widgetIndex(entry, nWidget);
    if (index === -1) { return; }
    if (bCheckIt === undefined) { bCheckIt = true; }
    if (!bCheckIt && entry.flags && (entry.flags & (1 << 15))) { return; }
    var value = bCheckIt ? __exportValues(entry)[index] : "Off";
    __setFieldValue(name, value, name === __current_name);
  };
  object.isBoxChecked = function (nWidget) {
    if (entry.kind !== "button") { return false; }
    var index = __widgetIndex(entry, nWidget);
    if (index === -1) { return false; }
    var value = __fieldValue(entry);
    return value !== "Off" && value === __exportValues(entry)[index];
  };
  object.isDefaultChecked = function (nWidget) {
    if (entry.kind !== "button") { return false; }
    var index = __widgetIndex(entry, nWidget);
    if (index === -1) { return false; }
    return __entryDefault(entry) === __exportValues(entry)[index];
  };
  var widgetCache = [];
  object.getWidget = function (nWidget) {
    var index = Number(nWidget);
    if (!isFinite(index) || Math.floor(index) !== index ||
        index < 0 || index >= __widgetCount(entry)) {
      return null;
    }
    if (widgetCache[index]) { return widgetCache[index]; }
    var widget = {
      name: name,
      index: index,
      type: name === __current_name ? __current_type : __typeOfKind(entry.kind),
      getField: function () { return object; },
      checkThisBox: function (bCheckIt) { object.checkThisBox(index, bCheckIt); },
      isBoxChecked: function () { return object.isBoxChecked(index); },
      isDefaultChecked: function () { return object.isDefaultChecked(index); }
    };
    Object.defineProperty(widget, "page", {
      enumerable: true,
      get: function () { return __widgetPage(entry, index); }
    });
    Object.defineProperty(widget, "rect", {
      enumerable: true,
      get: function () { return __widgetRect(entry, index); },
      set: function (value) {
        if (value && typeof value === "object" && !Array.isArray(value) &&
            value.left !== undefined && value.bottom !== undefined &&
            value.right !== undefined && value.top !== undefined) {
          value = [value.left, value.bottom, value.right, value.top];
        }
        if (!Array.isArray(value) || value.length !== 4) { return; }
        var numbers = [];
        for (var component = 0; component < 4; component++) {
          var number = Number(value[component]);
          if (!isFinite(number)) { return; }
          numbers.push(number);
        }
        var rect = [
          Math.min(numbers[0], numbers[2]),
          Math.min(numbers[1], numbers[3]),
          Math.max(numbers[0], numbers[2]),
          Math.max(numbers[1], numbers[3])
        ];
        if (rect[2] - rect[0] <= 0 || rect[3] - rect[1] <= 0) { return; }
        if (!entry.widget_rects) { entry.widget_rects = []; }
        entry.widget_rects[index] = rect;
        __markWidget(name, index, "rect", rect.slice());
      }
    });
    var rectDescriptor = Object.getOwnPropertyDescriptor(widget, "rect");
    Object.defineProperty(widget, "viewRect", rectDescriptor);
    Object.defineProperty(widget, "rotation", {
      enumerable: true,
      get: function () { return __widgetRotation(entry, index); },
      set: function (value) {
        var degrees = Number(value);
        if (!isFinite(degrees)) { return; }
        var normalized = Math.round(degrees / 90) * 90;
        normalized = ((normalized % 360) + 360) % 360;
        if (!entry.widget_rotations) { entry.widget_rotations = []; }
        entry.widget_rotations[index] = normalized;
        __markWidget(name, index, "rotation", normalized);
      }
    });
    Object.defineProperty(widget, "icon", {
      enumerable: true,
      get: function () {
        if (entry.widget_icons && entry.widget_icons[index] !== undefined) {
          return entry.widget_icons[index];
        }
        return null;
      },
      set: function (value) {
        if (!entry.widget_icons) { entry.widget_icons = []; }
        entry.widget_icons[index] = value;
        var artwork = __parseIconArtwork(value);
        if (artwork !== null) {
          artwork.face = 0;
          __markWidget(name, index, "icon_artwork", artwork);
          return;
        }
        __markWidget(name, index, "icon", __iconNameFromValue(value));
        __markWidget(name, index, "icon_face", 0);
      }
    });
    widget.buttonSetIcon = function (oIcon, nFace) { object.buttonSetIcon(oIcon, nFace); };
    widget.buttonGetCaption = function (nFace) { return object.buttonGetCaption(nFace); };
    widget.buttonSetCaption = function (cCaption, nFace) { object.buttonSetCaption(cCaption, nFace); };
    widget.buttonGetIcon = function (nFace) { return object.buttonGetIcon(nFace); };
    widget.buttonImportIcon = function (cPath, nFace) { object.buttonImportIcon(cPath, nFace); };
    Object.defineProperty(widget, "value", {
      enumerable: true,
      get: function () {
        if (entry.kind === "button") {
          var exports = __exportValues(entry);
          var current = __fieldValue(entry);
          return current !== "Off" && current === exports[index] ? exports[index] : "Off";
        }
        return __fieldValue(entry);
      },
      set: function (value) {
        if (entry.kind === "button") {
          var exports = __exportValues(entry);
          if (value === true || (value !== null && value !== undefined && String(value) === exports[index])) {
            object.checkThisBox(index, true);
          } else if (value === false || value === null || value === undefined ||
                     String(value) === "Off" || String(value) === "") {
            object.checkThisBox(index, false);
          } else {
            object.checkThisBox(index, true);
          }
          return;
        }
        object.value = value;
      }
    });
    Object.defineProperty(widget, "caption", {
      enumerable: true,
      get: function () {
        if (entry.widget_captions && entry.widget_captions[index] !== undefined) {
          return entry.widget_captions[index];
        }
        if (entry.button_captions && entry.button_captions[0] !== undefined) {
          return entry.button_captions[0];
        }
        return "";
      },
      set: function (value) {
        var caption = value === null || value === undefined ? "" : String(value);
        if (!entry.widget_captions) { entry.widget_captions = []; }
        entry.widget_captions[index] = caption;
        __markWidget(name, index, "caption", caption);
      }
    });
    function __defineWidgetColorProp(prop, storage, mutationKey) {
      Object.defineProperty(widget, prop, {
        enumerable: true,
        get: function () {
          return entry[storage] && entry[storage][index] !== undefined ? entry[storage][index] : null;
        },
        set: function (value) {
          var color = __normalizeColor(value);
          if (color === null) { return; }
          if (!entry[storage]) { entry[storage] = []; }
          entry[storage][index] = color;
          __markWidget(name, index, mutationKey, color);
        }
      });
    }
    __defineWidgetColorProp("color", "widget_colors", "color");
    __defineWidgetColorProp("textColor", "widget_colors", "color");
    __defineWidgetColorProp("fgColor", "widget_colors", "color");
    __defineWidgetColorProp("fillColor", "widget_backgrounds", "background");
    __defineWidgetColorProp("bgColor", "widget_backgrounds", "background");
    __defineWidgetColorProp("backgroundColor", "widget_backgrounds", "background");
    __defineWidgetColorProp("background", "widget_backgrounds", "background");
    __defineWidgetColorProp("strokeColor", "widget_borders", "border_color");
    __defineWidgetColorProp("borderColor", "widget_borders", "border_color");
    __defineWidgetColorProp("border", "widget_borders", "border_color");
    function __defineWidgetDelegate(prop) {
      Object.defineProperty(widget, prop, {
        enumerable: true,
        get: function () { return object[prop]; },
        set: function (value) { object[prop] = value; }
      });
    }
    Object.defineProperty(widget, "display", {
      enumerable: true,
      get: function () { return __displayModeFromFlags(__widgetAnnotationFlags(entry, index)); },
      set: function (value) {
        __setWidgetAnnotationFlags(name, entry, index,
          __flagsFromDisplayMode(__widgetAnnotationFlags(entry, index), value));
      }
    });
    Object.defineProperty(widget, "hidden", {
      enumerable: true,
      get: function () {
        var mode = __displayModeFromFlags(__widgetAnnotationFlags(entry, index));
        return mode === 1 || mode === 3;
      },
      set: function (value) {
        __setWidgetAnnotationFlags(name, entry, index,
          __flagsFromDisplayMode(__widgetAnnotationFlags(entry, index), value ? 1 : 0));
      }
    });
    Object.defineProperty(widget, "print", {
      enumerable: true,
      get: function () {
        var mode = __displayModeFromFlags(__widgetAnnotationFlags(entry, index));
        return mode !== 1 && mode !== 2;
      },
      set: function (value) {
        var mode = __displayModeFromFlags(__widgetAnnotationFlags(entry, index));
        var next = value
          ? (mode === 2 ? 0 : (mode === 1 ? 3 : mode))
          : (mode === 0 ? 2 : (mode === 3 ? 1 : mode));
        __setWidgetAnnotationFlags(name, entry, index,
          __flagsFromDisplayMode(__widgetAnnotationFlags(entry, index), next));
      }
    });
    __defineWidgetDelegate("readonly");
    __defineWidgetDelegate("required");
    __defineWidgetDelegate("isText");
    __defineWidgetDelegate("isButton");
    __defineWidgetDelegate("isPushButton");
    __defineWidgetDelegate("isRadioButton");
    __defineWidgetDelegate("isCheckBox");
    __defineWidgetDelegate("isCombo");
    __defineWidgetDelegate("isListBox");
    __defineWidgetDelegate("isSignature");
    Object.defineProperty(widget, "lineWidth", {
      enumerable: true,
      get: function () {
        if (entry.widget_line_widths && entry.widget_line_widths[index] !== undefined &&
            entry.widget_line_widths[index] !== null) {
          return Number(entry.widget_line_widths[index]);
        }
        return object.lineWidth;
      },
      set: function (value) {
        var width = Number(value);
        if (!isFinite(width)) { return; }
        width = Math.max(0, Math.min(100, width));
        if (!entry.widget_line_widths) { entry.widget_line_widths = []; }
        entry.widget_line_widths[index] = width;
        __markWidget(name, index, "line_width", width);
      }
    });
    Object.defineProperty(widget, "borderStyle", {
      enumerable: true,
      get: function () {
        if (entry.widget_border_styles && entry.widget_border_styles[index] !== undefined &&
            entry.widget_border_styles[index] !== null) {
          return String(entry.widget_border_styles[index]);
        }
        return object.borderStyle;
      },
      set: function (value) {
        var style = String(value === null || value === undefined ? "" : value).toLowerCase();
        var names = { s: "solid", d: "dashed", b: "beveled", i: "inset", u: "underline" };
        if (names[style] !== undefined) { style = names[style]; }
        if (style !== "solid" && style !== "dashed" && style !== "beveled" &&
            style !== "inset" && style !== "underline") { return; }
        if (!entry.widget_border_styles) { entry.widget_border_styles = []; }
        entry.widget_border_styles[index] = style;
        __markWidget(name, index, "border_style", style);
      }
    });
    Object.defineProperty(widget, "exportValue", {
      enumerable: true,
      get: function () {
        var exports = __exportValues(entry);
        return index < exports.length ? exports[index] : "";
      },
      set: function (value) {
        var exports = __exportValues(entry).slice();
        while (exports.length <= index) { exports.push(""); }
        exports[index] = value === null || value === undefined ? "" : String(value);
        entry.export_values = exports;
        __markExports(name, entry);
        if (entry.kind === "button") {
          var current = String(__fieldValue(entry));
          if (current !== "" && current !== "Off" && exports.indexOf(current) === -1) {
            __setFieldValue(name, "Off", name === __current_name);
          }
        }
      }
    });
    widget.setFocus = function () { __recordEffect("focus", name, null); };
    widgetCache[index] = widget;
    return widget;
  };
  object.setAction = function (cTrigger, cScript) {
    if (typeof cTrigger !== "string" || typeof cScript !== "string") { return; }
    cTrigger = __actionTrigger(cTrigger);
    if (!entry.actions) { entry.actions = Object.create(null); }
    if (!entry.actions[cTrigger]) { entry.actions[cTrigger] = []; }
    entry.actions[cTrigger].push(cScript);
    var mutation = __fieldMutation(name);
    if (!Array.isArray(mutation.actions)) { mutation.actions = []; }
    mutation.actions.push({ trigger: cTrigger, script: cScript });
  };
  object.getAction = function (cTrigger) {
    if (typeof cTrigger !== "string" || !entry.actions) { return ""; }
    var scripts = entry.actions[__actionTrigger(cTrigger)];
    if (!scripts || scripts.length === 0) { return ""; }
    return String(scripts[scripts.length - 1]);
  };
  object.deleteAction = function (cTrigger) {
    if (typeof cTrigger !== "string") { return; }
    cTrigger = __actionTrigger(cTrigger);
    if (entry.actions) { delete entry.actions[cTrigger]; }
    var mutation = __fieldMutation(name);
    if (!Array.isArray(mutation.actions)) { mutation.actions = []; }
    mutation.actions.push({ trigger: cTrigger, script: "", remove: true });
  };
  object.setFocus = function () { __recordEffect("focus", name, null); };
  object.browseForFileToSubmit = function () { __recordEffect("browseForFile", name, null); };
  object.getLock = function () { return undefined; };
  object.setLock = function () {};
  function __faceIndex(nFace) {
    var face = nFace === undefined || nFace === null ? 0 : Math.floor(Number(nFace));
    if (!isFinite(face) || face < 0) { return 0; }
    return face > 2 ? 2 : face;
  }
  object.buttonGetCaption = function (nFace) {
    var face = __faceIndex(nFace);
    if (!entry.button_captions || entry.button_captions[face] === undefined) { return ""; }
    return String(entry.button_captions[face]);
  };
  object.buttonGetIcon = function (nFace) {
    var face = __faceIndex(nFace);
    if (!entry.button_icons || entry.button_icons[face] === undefined) { return null; }
    return entry.button_icons[face];
  };
  object.buttonSetCaption = function (cCaption, nFace) {
    var face = __faceIndex(nFace);
    if (!entry.button_captions) { entry.button_captions = []; }
    var caption = cCaption === null || cCaption === undefined ? "" : String(cCaption);
    entry.button_captions[face] = caption;
    __markFace(name, "captions", face, caption);
  };
  object.buttonSetIcon = function (oIcon, nFace) {
    var face = __faceIndex(nFace);
    if (!entry.button_icons) { entry.button_icons = []; }
    var icon = oIcon === undefined || oIcon === null ? null : oIcon;
    entry.button_icons[face] = icon;
    var artwork = __parseIconArtwork(icon);
    if (artwork !== null) {
      __markIconArtwork(name, face, artwork);
      return;
    }
    __clearFaceEntry(name, "icon_artworks", face);
    __markFace(name, "icons", face, __iconNameFromValue(icon));
  };
  object.buttonImportIcon = function (cPath, nFace) {
    if (cPath !== null && cPath !== undefined && typeof cPath === "object") {
      object.buttonSetIcon(cPath, nFace);
      return;
    }
    if (typeof cPath === "string" && cPath.slice(0, 5).toLowerCase() === "data:" &&
        __parseIconArtwork(cPath) !== null) {
      object.buttonSetIcon(cPath, nFace);
      return;
    }
    if (typeof cPath === "string" && __host_files && __host_files[cPath] !== undefined) {
      var hostArtwork = __parseIconArtwork(__host_files[cPath]);
      if (hostArtwork !== null) {
        var hostFace = __faceIndex(nFace);
        if (!entry.button_icons) { entry.button_icons = []; }
        entry.button_icons[hostFace] = cPath;
        __markIconArtwork(name, hostFace, hostArtwork);
        return;
      }
    }
    __recordEffect("buttonImportIcon", cPath === undefined ? null : cPath, "unsupported");
  };
  object.signatureGetModifications = function () { return []; };
  object.signatureGetSeedValue = function () { return null; };
  object.signatureInfo = function () {
    if (!entry.signature) { return null; }
    var signature = entry.signature;
    var text = function (value) {
      return value === null || value === undefined ? "" : String(value);
    };
    return {
      signed: !!signature.signed,
      status: signature.signed ? "unknown" : "unsigned",
      filter: text(signature.filter),
      subFilter: text(signature.sub_filter),
      signer: text(signature.signer_name),
      signerName: text(signature.signer_name),
      name: text(signature.signer_name),
      date: text(signature.signing_time),
      signingTime: text(signature.signing_time),
      reason: text(signature.reason),
      location: text(signature.location),
      contactInfo: text(signature.contact_info),
      byteRange: signature.byte_range ? signature.byte_range.slice() : [],
      contentsLength: Number(signature.contents_len) || 0
    };
  };
  object.signatureSetSeedValue = function (oSeed) {
    __recordEffect("signatureSetSeedValue", name, oSeed && typeof oSeed === "object" ? "params" : null);
  };
  object.signatureSign = function (oInfo) {
    __recordEffect("signatureSign", name, oInfo && typeof oInfo === "object" && oInfo.cReason ? String(oInfo.cReason) : null);
    return null;
  };
  object.signatureValidate = function () {
    __recordEffect("signatureValidate", name, null);
    return entry.signature ? !!entry.signature.signed : false;
  };
  __field_cache[name] = object;
  return object;
}
function getField(name) {
  var resolved = __resolveFieldName(name);
  return resolved === null ? null : __fieldObject(resolved);
}
function __pageArg(value, method) {
  if (value && typeof value === "object") {
    value = value.nPage !== undefined ? value.nPage : value.pageNum;
  }
  var page = Number(value);
  if (!isFinite(page) || Math.floor(page) !== page) {
    throw new Error("Invalid page number for " + method);
  }
  return page;
}
function __pageWordsFor(nPage, method) {
  if (__page_text === null || __page_text === undefined) {
    throw new Error(method + " is not supported in this context: page text is unavailable");
  }
  var index = __pageArg(nPage, method);
  if (index < 0 || index >= __page_text.length) {
    throw new Error("Invalid page number " + index + " for " + method);
  }
  var page = __page_text[index];
  return page && page.words ? page.words : [];
}
function __wordIndex(value, method) {
  if (value && typeof value === "object") { value = value.nWord; }
  var index = Number(value);
  if (!isFinite(index) || Math.floor(index) !== index) {
    throw new Error("Invalid word index for " + method);
  }
  return index;
}
var __ocg_objects = null;
var __ocg_order_edit = null;
var __ocg_mutations = [];
var __annotation_edits = [];
function __annotationColor(value) {
  if (!Array.isArray(value) || value.length === 0) { return null; }
  var components = [];
  for (var index = 0; index < value.length && index < 3; index++) {
    var number = Number(value[index]);
    if (!isFinite(number)) { return null; }
    components.push(Math.max(0, Math.min(1, number)));
  }
  if (components.length === 1) { components.push(components[0], components[0]); }
  if (components.length !== 3) { return null; }
  return components;
}
function __annotationRect(value) {
  if (Array.isArray(value) && value.length >= 4) {
    var numbers = [];
    for (var index = 0; index < 4; index++) {
      var number = Number(value[index]);
      if (!isFinite(number)) { return null; }
      numbers.push(number);
    }
    return [
      Math.min(numbers[0], numbers[2]),
      Math.min(numbers[1], numbers[3]),
      Math.max(numbers[0], numbers[2]),
      Math.max(numbers[1], numbers[3])
    ];
  }
  if (value && typeof value === "object" &&
      value.left !== undefined && value.bottom !== undefined &&
      value.right !== undefined && value.top !== undefined) {
    return __annotationRect([value.left, value.bottom, value.right, value.top]);
  }
  return null;
}
function __newAnnotationColor(value) {
  if (Array.isArray(value) && typeof value[0] === "string") { value = value.slice(1); }
  return __annotationColor(value);
}
function __newAnnotationRects(value) {
  var rects = [];
  if (!Array.isArray(value)) { return rects; }
  if (value.length > 0 && typeof value[0] === "number") {
    for (var index = 0; index + 7 < value.length; index += 8) {
      var quad = [];
      var valid = true;
      for (var offset = 0; offset < 8; offset++) {
        var number = Number(value[index + offset]);
        if (!isFinite(number)) { valid = false; break; }
        quad.push(number);
      }
      if (!valid) { continue; }
      rects.push([
        Math.min(quad[0], quad[2], quad[4], quad[6]),
        Math.min(quad[1], quad[3], quad[5], quad[7]),
        Math.max(quad[0], quad[2], quad[4], quad[6]),
        Math.max(quad[1], quad[3], quad[5], quad[7])
      ]);
    }
    return rects;
  }
  for (var item = 0; item < value.length; item++) {
    var next = __annotationRect(value[item]);
    if (next !== null) { rects.push(next); }
  }
  return rects;
}
function __annotationLine(value) {
  if (!Array.isArray(value) || value.length < 4) { return null; }
  var line = [];
  for (var index = 0; index < 4; index++) {
    var number = Number(value[index]);
    if (!isFinite(number)) { return null; }
    line.push(number);
  }
  return line;
}
function __annotationPoints(value) {
  var points = [];
  if (!Array.isArray(value)) { return points; }
  for (var index = 0; index < value.length; index++) {
    var point = value[index];
    if (!Array.isArray(point) || point.length < 2) { continue; }
    var x = Number(point[0]);
    var y = Number(point[1]);
    if (!isFinite(x) || !isFinite(y)) { continue; }
    points.push([x, y]);
  }
  return points;
}
function __pushNewAnnotation(options, forcedSubtype, forcedUri) {
  if (!options || typeof options !== "object") { return false; }
  var pageValue = options.page !== undefined ? options.page : options.nPage;
  var page = Math.floor(Number(pageValue));
  if (!isFinite(page) || page < 0 || page >= __num_pages) { return false; }
  var subtype = forcedSubtype !== undefined ? String(forcedSubtype) : String(options.type || options.subtype || "");
  if (subtype === "") { return false; }
  var rect = __annotationRect(options.rect !== undefined ? options.rect : options.aRect);
  if (rect === null) { return false; }
  var create = { page: page, subtype: subtype, rect: rect, rects: [] };
  if (options.rects !== undefined) { create.rects = __newAnnotationRects(options.rects); }
  if (options.quadPoints !== undefined && create.rects.length === 0) {
    create.rects = __newAnnotationRects(options.quadPoints);
  }
  var line = __annotationLine(options.line);
  if (line !== null) { create.line = line; }
  var vertices = __annotationPoints(options.vertices);
  if (vertices.length > 0) { create.vertices = vertices; }
  var strokeSource = options.strokes !== undefined ? options.strokes : options.inkList;
  if (Array.isArray(strokeSource)) {
    var strokes = [];
    for (var strokeIndex = 0; strokeIndex < strokeSource.length; strokeIndex++) {
      var stroke = __annotationPoints(strokeSource[strokeIndex]);
      if (stroke.length > 0) { strokes.push(stroke); }
    }
    if (strokes.length > 0) { create.strokes = strokes; }
  }
  if (Array.isArray(options.lineEndings) && options.lineEndings.length >= 2) {
    create.line_endings = [String(options.lineEndings[0]), String(options.lineEndings[1])];
  }
  var color = __newAnnotationColor(options.strokeColor !== undefined ? options.strokeColor : options.color);
  if (color !== null) { create.color = color; }
  var fill = __newAnnotationColor(options.fillColor !== undefined ? options.fillColor : options.interiorColor);
  if (fill !== null) { create.fill_color = fill; }
  var opacity = Number(options.opacity);
  if (isFinite(opacity)) { create.opacity = Math.max(0, Math.min(1, opacity)); }
  var borderWidth = Number(options.borderWidth);
  if (isFinite(borderWidth)) { create.border_width = Math.max(0, Math.min(100, borderWidth)); }
  if (options.borderStyle !== undefined) { create.border_style = String(options.borderStyle); }
  var flags = Number(options.flags);
  if (isFinite(flags)) { create.flags = flags >>> 0; }
  if (options.contents !== undefined) { create.contents = String(options.contents); }
  if (options.author !== undefined) { create.author = String(options.author); }
  if (options.name !== undefined) { create.name = String(options.name); }
  if (options.subject !== undefined) { create.subject = String(options.subject); }
  var uri = forcedUri !== undefined ? forcedUri
    : (options.URL !== undefined ? options.URL : (options.cURL !== undefined ? options.cURL : options.uri));
  if (uri !== undefined && uri !== null && String(uri) !== "") { create.uri = String(uri); }
  __annotation_edits.push({ page: page, create: create });
  if (!Array.isArray(__annotations)) { __annotations = []; }
  var quads = [];
  for (var quadIndex = 0; quadIndex < create.rects.length; quadIndex++) {
    var quad = create.rects[quadIndex];
    quads.push([quad[0], quad[3], quad[2], quad[3], quad[0], quad[1], quad[2], quad[1]]);
  }
  __annotations.push({
    page: page,
    id: null,
    subtype: subtype,
    rect: rect.slice(),
    contents: create.contents === undefined ? "" : create.contents,
    author: create.author === undefined ? "" : create.author,
    subject: create.subject === undefined ? "" : create.subject,
    name: create.name === undefined ? "" : create.name,
    opacity: create.opacity === undefined ? 1 : create.opacity,
    flags: create.flags === undefined ? 4 : create.flags,
    has_appearance: false,
    color: create.color === undefined ? null : create.color,
    fill_color: create.fill_color === undefined ? null : create.fill_color,
    uri: create.uri === undefined ? null : create.uri,
    border_width: create.border_width === undefined ? null : create.border_width,
    border_style: create.border_style === undefined ? null : create.border_style,
    border_dash: [],
    border_radii: null,
    modification_date: "",
    quad_points: quads
  });
  return true;
}
function __webLinkRange(nStart, nEnd) {
  var start;
  var end;
  if (nStart === undefined || nStart === null) {
    start = 0;
    end = nEnd === undefined || nEnd === null
      ? __num_pages - 1 : Math.floor(Number(nEnd));
  } else {
    start = Math.floor(Number(nStart));
    end = nEnd === undefined || nEnd === null ? start : Math.floor(Number(nEnd));
  }
  if (!isFinite(start) || !isFinite(end) || start < 0 || end < start ||
      start >= __num_pages || end >= __num_pages) {
    return null;
  }
  return [start, end];
}
function __webLinkUrl(value) {
  var text = String(value === null || value === undefined ? "" : value)
    .replace(/^[\s(\[<]+/, "").replace(/[\s.,;:!?)\]>]+$/, "");
  return /^https?:\/\//i.test(text) && text.length > 7 ? text : "";
}
function __dropAnnotation(annotation) {
  if (annotation.id) {
    __annotation_edits.push({
      page: annotation.page,
      id: annotation.id.slice(),
      remove: true
    });
  }
  for (var sourceIndex = __annotations.length - 1; sourceIndex >= 0; sourceIndex--) {
    var source = __annotations[sourceIndex];
    var same = false;
    if (annotation.id && source.id) {
      same = source.id[0] === annotation.id[0] && source.id[1] === annotation.id[1];
    } else if (source.page === annotation.page &&
               String(source.subtype).toLowerCase() === String(annotation.subtype).toLowerCase() &&
               source.uri === annotation.uri &&
               source.rect && annotation.rect) {
      same = source.rect[0] === annotation.rect[0] && source.rect[1] === annotation.rect[1] &&
             source.rect[2] === annotation.rect[2] && source.rect[3] === annotation.rect[3];
    }
    if (same) { __annotations.splice(sourceIndex, 1); }
  }
  for (var editIndex = __annotation_edits.length - 1; editIndex >= 0; editIndex--) {
    var edit = __annotation_edits[editIndex];
    if (!edit.create || String(edit.create.subtype).toLowerCase() !== "link") { continue; }
    if (edit.create.page !== annotation.page) { continue; }
    if (edit.create.uri !== annotation.uri) { continue; }
    if (!edit.create.rect || !annotation.rect) { continue; }
    if (edit.create.rect[0] === annotation.rect[0] &&
        edit.create.rect[1] === annotation.rect[1] &&
        edit.create.rect[2] === annotation.rect[2] &&
        edit.create.rect[3] === annotation.rect[3]) {
      __annotation_edits.splice(editIndex, 1);
    }
  }
}
function __pageLabelRoman(value) {
  var number = Math.floor(Number(value));
  if (!isFinite(number) || number <= 0) { return String(value); }
  var table = [[1000, "M"], [900, "CM"], [500, "D"], [400, "CD"],
    [100, "C"], [90, "XC"], [50, "L"], [40, "XL"],
    [10, "X"], [9, "IX"], [5, "V"], [4, "IV"], [1, "I"]];
  var out = "";
  for (var index = 0; index < table.length; index++) {
    while (number >= table[index][0]) { out += table[index][1]; number -= table[index][0]; }
  }
  return out;
}
function __pageLabelLetters(value) {
  var number = Math.floor(Number(value));
  if (!isFinite(number) || number <= 0) { return String(value); }
  var out = "";
  while (number > 0) {
    number -= 1;
    out = String.fromCharCode(65 + (number % 26)) + out;
    number = Math.floor(number / 26);
  }
  return out;
}
function __pageLabelValue(style, prefix, number) {
  switch (style) {
    case "D": return prefix + String(number);
    case "R": return prefix + __pageLabelRoman(number);
    case "r": return prefix + __pageLabelRoman(number).toLowerCase();
    case "A": return prefix + __pageLabelLetters(number);
    case "a": return prefix + __pageLabelLetters(number).toLowerCase();
    default: return prefix + String(number);
  }
}
function __markOcgState(name, state) {
  for (var index = 0; index < __ocg_mutations.length; index++) {
    if (__ocg_mutations[index].name === name) {
      __ocg_mutations[index].state = !!state;
      return;
    }
  }
  __ocg_mutations.push({ name: name, state: !!state });
}
function __requireOcgs(method) {
  if (__ocgs === null || __ocgs === undefined) {
    throw new Error(method + " is not supported in this context: OCG data is unavailable");
  }
  return __ocgs;
}
function __ocgObjectByName(name) {
  var objects = __ocgObjects();
  for (var index = 0; index < objects.length; index++) {
    if (objects[index].name === name) { return objects[index]; }
  }
  return null;
}
function __resolveOcgOrderNode(node) {
  if (Array.isArray(node)) {
    var out = [];
    for (var index = 0; index < node.length; index++) {
      out.push(__resolveOcgOrderNode(node[index]));
    }
    return out;
  }
  if (node && typeof node === "object") {
    if (node.ocg !== undefined) {
      var found = __ocgObjectByName(String(node.ocg));
      return found === null ? String(node.ocg) : found;
    }
    if (node.label !== undefined) { return String(node.label); }
  }
  return node;
}
function __serializeOcgOrderNode(node) {
  if (Array.isArray(node)) {
    var out = [];
    for (var index = 0; index < node.length; index++) {
      var item = __serializeOcgOrderNode(node[index]);
      if (item === null) { return null; }
      out.push(item);
    }
    return out;
  }
  if (typeof node === "string") { return { label: node }; }
  if (node && typeof node === "object" && typeof node.name === "string") {
    var data = __requireOcgs("doc.setOCGOrder");
    for (var index = 0; index < data.length; index++) {
      if (data[index].name === node.name) { return { ocg: node.name }; }
    }
  }
  return null;
}
function __ocgObjects() {
  var data = __requireOcgs("doc.getOCGs");
  if (__ocg_objects === null) {
    __ocg_objects = [];
    for (var index = 0; index < data.length; index++) {
      var entry = data[index];
      var object = {};
      Object.defineProperty(object, "name", {
        enumerable: true,
        get: function (source) { return function () { return source.name; }; }(entry),
        set: function (source) { return function () { throw new Error("OCG.name is read-only"); }; }(entry)
      });
      Object.defineProperty(object, "state", {
        enumerable: true,
        get: function (source) { return function () { return !!source.state; }; }(entry),
        set: function (source) { return function (value) {
          source.state = !!value;
          __markOcgState(source.name, source.state);
        }; }(entry)
      });
      __ocg_objects.push(object);
    }
  }
  return __ocg_objects;
}
var display = {
  visible: 0,
  hidden: 1,
  noPrint: 2,
  noView: 3
};
var font = {
  Times: "Times-Roman",
  TimesB: "Times-Bold",
  TimesI: "Times-Italic",
  TimesBI: "Times-BoldItalic",
  Helv: "Helvetica",
  HelvB: "Helvetica-Bold",
  HelvI: "Helvetica-Oblique",
  HelvBI: "Helvetica-BoldOblique",
  Cour: "Courier",
  CourB: "Courier-Bold",
  CourI: "Courier-Oblique",
  CourBI: "Courier-BoldOblique",
  Symbol: "Symbol",
  ZapfD: "ZapfDingbats"
};
var border = {
  s: "solid", d: "dashed", b: "beveled", i: "inset", u: "underline"
};
var cursor = { visible: 0, hidden: 1, delay: 2 };
var highlight = { n: "none", i: "invert", p: "push", o: "outline" };
var position = {
  textOnly: 0, iconOnly: 1, iconTextV: 2, textIconV: 3, iconTextH: 4,
  textIconH: 5, overlay: 6
};
var scaleHow = { proportional: 0, anamorphic: 1 };
var scaleWhen = { always: 0, never: 1, tooBig: 2, tooSmall: 3 };
var style = { ch: "check", cr: "cross", di: "diamond", ci: "circle", st: "star", sq: "square" };
var trans = {
  blindsH: "BlindsHorizontal", blindsV: "BlindsVertical",
  boxI: "BoxIn", boxO: "BoxOut", dissolve: "Dissolve",
  glitterD: "GlitterDown", glitterR: "GlitterRight", glitterRD: "GlitterRightDown",
  random: "Random", replace: "Replace",
  splitHI: "SplitHorizontalIn", splitHO: "SplitHorizontalOut",
  splitVI: "SplitVerticalIn", splitVO: "SplitVerticalOut",
  wipeD: "WipeDown", wipeL: "WipeLeft", wipeR: "WipeRight", wipeU: "WipeUp"
};
var zoomtype = {
  none: "NoVary", fitP: "FitPage", fitW: "FitWidth", fitH: "FitHeight",
  fitV: "FitVisibleWidth", pref: "Preferred", refW: "ReflowWidth"
};
var global = {};
var ADBE = { Reader_Value_Asked: true, Viewer_Value_Asked: true };
var GlobalConstants = {
  IDS_GREATER_THAN: "Invalid value: must be greater than or equal to % s.",
  IDS_GT_AND_LT: "Invalid value: must be greater than or equal to % s and less than or equal to % s.",
  IDS_LESS_THAN: "Invalid value: must be less than or equal to % s.",
  IDS_INVALID_MONTH: "** Invalid **",
  IDS_INVALID_DATE: "Invalid date / time: please ensure that the date / time exists. Field",
  IDS_INVALID_DATE2: " should match format ",
  IDS_INVALID_VALUE: "The value entered does not match the format of the field",
  IDS_AM: "am", IDS_PM: "pm",
  IDS_MONTH_INFO: "January[1] February[2] March[3] April[4] May[5] June[6] July[7] August[8] September[9] October[10] November[11] December[12] Sept[9] Jan[1] Feb[2] Mar[3] Apr[4] Jun[6] Jul[7] Aug[8] Sep[9] Oct[10] Nov[11] Dec[12]",
  IDS_STARTUP_CONSOLE_MSG: "** ^ _ ^ **",
  RE_NUMBER_ENTRY_DOT_SEP: ["[+-]?\\d*\\.?\\d*"],
  RE_NUMBER_COMMIT_DOT_SEP: ["[+-]?\\d+(\\.\\d+)?", "[+-]?\\.\\d+", "[+-]?\\d+\\."],
  RE_NUMBER_ENTRY_COMMA_SEP: ["[+-]?\\d*,?\\d*"],
  RE_NUMBER_COMMIT_COMMA_SEP: ["[+-]?\\d+([.,]\\d+)?", "[+-]?[.,]\\d+", "[+-]?\\d+[.,]"],
  RE_ZIP_ENTRY: ["\\d{0,5}"],
  RE_ZIP_COMMIT: ["\\d{5}"],
  RE_ZIP4_ENTRY: ["\\d{0,5}(\\.|[- ])?\\d{0,4}"],
  RE_ZIP4_COMMIT: ["\\d{5}(\\.|[- ])?\\d{4}"],
  RE_PHONE_ENTRY: ["\\d{0,3}(\\.|[- ])?\\d{0,3}(\\.|[- ])?\\d{0,4}", "\\(\\d{0,3}", "\\(\\d{0,3}\\)(\\.|[- ])?\\d{0,3}(\\.|[- ])?\\d{0,4}", "\\(\\d{0,3}(\\.|[- ])?\\d{0,3}(\\.|[- ])?\\d{0,4}", "\\d{0,3}\\)(\\.|[- ])?\\d{0,3}(\\.|[- ])?\\d{0,4}", "011(\\.|[- \\d])*"],
  RE_PHONE_COMMIT: ["\\d{3}(\\.|[- ])?\\d{4}", "\\d{3}(\\.|[- ])?\\d{3}(\\.|[- ])?\\d{4}", "\\(\\d{3}\\)(\\.|[- ])?\\d{3}(\\.|[- ])?\\d{4}", "011(\\.|[- \\d])*"],
  RE_SSN_ENTRY: ["\\d{0,3}(\\.|[- ])?\\d{0,2}(\\.|[- ])?\\d{0,4}"],
  RE_SSN_COMMIT: ["\\d{3}(\\.|[- ])?\\d{2}(\\.|[- ])?\\d{4}"]
};
var __app_plugins = [];
var app = {
  viewerVersion: 21,
  viewerType: "Reader",
  viewerVariation: "Full",
  language: "ENU",
  formsVersion: 21,
  platform: "Linux",
  version: "21.0",
  constants: { align: { left: 0, center: 1, right: 2, top: 3, bottom: 4 } },
  focusRect: true,
  fromPDFConverters: [],
  fs: {
    backgroundColor: [], clickAdvances: true, cursor: 1, defaultTransition: "",
    escapeExits: true, isFullScreen: true, loop: false, timeDelay: 3600,
    transitions: [
      "Replace", "WipeRight", "WipeLeft", "WipeDown", "WipeUp",
      "SplitHorizontalIn", "SplitHorizontalOut", "SplitVerticalIn", "SplitVerticalOut",
      "BlindsHorizontal", "BlindsVertical", "BoxIn", "BoxOut", "GlitterRight",
      "GlitterDown", "GlitterRightDown", "Dissolve", "Random"
    ],
    usePageTiming: false, useTimer: false
  },
  media: undefined,
  monitors: [],
  openInPlace: false,
  printColorProfiles: [],
  printerNames: [],
  runtimeHighlight: false,
  runtimeHighlightColor: ["T"],
  thermometer: {
    cancelled: false, duration: 100, text: "", value: 0,
    begin: function () {}, end: function () {}
  },
  toolbar: false,
  toolbarHorizontal: false,
  toolbarVertical: false,
  alert: function (cMsg) {
    if (cMsg && typeof cMsg === "object" && cMsg.cMsg !== undefined) {
      __alerts.push(String(cMsg.cMsg));
      return cMsg.nType === 2 || cMsg.nType === 3 ? 4 : 1;
    }
    var message = [];
    for (var index = 0; index < arguments.length; index++) {
      message.push(String(arguments[index]));
    }
    __alerts.push(message.join(" "));
    return 1;
  },
  beep: function (nType) { __recordEffect("beep", nType, null); },
  response: function (cQuestion, cTitle, cDefault) {
    if (cQuestion && typeof cQuestion === "object") { return cQuestion.cDefault || ""; }
    return cDefault || "";
  },
  setTimeOut: function (cExpr, nMilliseconds) {
    __timer_id += 1;
    __recordEffect("timer", cExpr, "timeout");
    return __timer_id;
  },
  setInterval: function (cExpr, nMilliseconds) {
    __timer_id += 1;
    __recordEffect("timer", cExpr, "interval");
    return __timer_id;
  },
  clearTimeOut: function () {},
  clearInterval: function () {},
  execMenuItem: function (cMenuItem) { __recordEffect("menuItem", cMenuItem, null); return false; },
  launchURL: function (cURL, bNewWindow) {
    __recordEffect("launchURL", cURL, bNewWindow ? "newWindow" : null);
    return false;
  },
  mailMsg: function (oParams) {
    var to = oParams && typeof oParams === "object" ? oParams.cTo : null;
    __recordEffect("mailMsg", to, null);
  },
  getPath: function () { return ""; },
  getNthPlugInName: function (index) {
    if (index && typeof index === "object") { index = index.nIndex; }
    var position = Math.floor(Number(index));
    if (!isFinite(position) || position < 0 || position >= __app_plugins.length) { return null; }
    return String(__app_plugins[position]);
  },
  openDoc: function (cPath) {
    __recordEffect("openDoc", cPath === undefined ? null : cPath, null);
    return null;
  },
  newDoc: function () {
    __recordEffect("newDoc", null, null);
    return null;
  },
  browseForDoc: function (oParams, bSave) {
    __recordEffect("browseForDoc", null, bSave ? "save" : "open");
    return null;
  },
  openFDF: function (cPath) {
    __recordEffect("openFDF", cPath === undefined ? null : cPath, null);
    return false;
  },
  newFDF: function () {
    __recordEffect("newFDF", null, null);
    return false;
  },
  mailGetAddrs: function (oParams) {
    __recordEffect("mailGetAddrs", oParams && typeof oParams === "object" ? (oParams.cTo || null) : null, null);
    return [];
  },
  loadPolicyFile: function (cPath) {
    __recordEffect("loadPolicyFile", cPath === undefined ? null : cPath, null);
    return false;
  },
  openDataObject: function (cName) {
    __recordEffect("openDataObject", cName === undefined ? null : cName, null);
    return false;
  },
  createDataObject: function (cName) {
    __recordEffect("createDataObject", cName === undefined ? null : String(cName), null);
    return false;
  },
  addMenuItem: function (oParams) {
    __recordEffect("addMenuItem", oParams && typeof oParams === "object" ? (oParams.cName || null) : null, null);
    return false;
  },
  addSubMenu: function (oParams) {
    __recordEffect("addSubMenu", oParams && typeof oParams === "object" ? (oParams.cName || null) : null, null);
    return false;
  },
  addToolButton: function (oParams) {
    __recordEffect("addToolButton", oParams && typeof oParams === "object" ? (oParams.cName || null) : null, null);
    return false;
  },
  removeToolButton: function (oParams) {
    __recordEffect("removeToolButton", oParams && typeof oParams === "object" ? (oParams.cName || null) : null, null);
    return false;
  },
  hideMenuItem: function (cName) {
    __recordEffect("hideMenuItem", cName === undefined ? null : String(cName), null);
    return false;
  },
  hideToolbarButton: function (cName) {
    __recordEffect("hideToolbarButton", cName === undefined ? null : String(cName), null);
    return false;
  },
  listMenuItems: function () { return []; },
  listToolbarButtons: function () { return []; },
  beginPriv: function () {},
  endPriv: function () {},
  execDialog: function () {
    __recordEffect("execDialog", null, null);
    return null;
  },
  goBack: function () { return false; },
  goForward: function () { return false; },
  newCollection: function () {
    __recordEffect("newCollection", null, null);
    return false;
  },
  popUpMenu: function () { return null; },
  popUpMenuEx: function () { return null; },
  trustedFunction: function (fn) { return typeof fn === "function" ? fn : null; },
  trustPropagatorFunction: function (fn) { return typeof fn === "function" ? fn : null; }
};
Object.defineProperty(app, "plugins", {
  enumerable: true,
  get: function () { return __app_plugins; },
  set: function () { throw new Error("app.plugins is read-only"); }
});
Object.defineProperty(app, "numPlugins", {
  enumerable: true,
  get: function () { return __app_plugins.length; },
  set: function () { throw new Error("app.numPlugins is read-only"); }
});
var __app_unsupported = [];
for (var __unsupportedIndex = 0; __unsupportedIndex < __app_unsupported.length; __unsupportedIndex++) {
  app[__app_unsupported[__unsupportedIndex]] = __unsupported("app." + __app_unsupported[__unsupportedIndex]);
}
function __collectFieldValues() {
  var collected = [];
  for (var index = 0; index < __field_names.length; index++) {
    var field = getField(__field_names[index]);
    if (field === null) { continue; }
    var values = [];
    var value = field.value;
    var isChoice = field.kind === "listbox" || field.kind === "combobox";
    if (isChoice && field.numItems > 0) {
      var indices = field.currentValueIndices;
      if (!Array.isArray(indices)) { indices = [indices]; }
      for (var item = 0; item < indices.length; item++) {
        if (typeof indices[item] === "number" && indices[item] >= 0 &&
            indices[item] < field.numItems) {
          values.push(String(field.getItemAt(indices[item], true)));
        }
      }
    } else if (field.multipleSelection && Array.isArray(value)) {
      for (var itemIndex = 0; itemIndex < value.length; itemIndex++) {
        if (value[itemIndex] !== null && value[itemIndex] !== undefined &&
            String(value[itemIndex]) !== "") {
          values.push(String(value[itemIndex]));
        }
      }
    } else if (value !== null && value !== undefined && String(value) !== "" &&
               !(field.kind === "button" && String(value) === "Off")) {
      values.push(String(value));
    }
    if (values.length > 0) {
      collected.push({ name: String(field.name), values: values });
    }
  }
  return collected;
}
function __pdfStringBytes(value) {
  var encoded = encodeURIComponent(String(value));
  var out = "";
  for (var index = 0; index < encoded.length; index++) {
    var ch = encoded.charAt(index);
    var byte = ch === "%" ? parseInt(encoded.substr(index + 1, 2), 16)
      : encoded.charCodeAt(index);
    if (ch === "%") { index += 2; }
    if (byte === 40 || byte === 41 || byte === 92) {
      out += "\\" + String.fromCharCode(byte);
    } else if (byte >= 32 && byte <= 126) {
      out += String.fromCharCode(byte);
    } else {
      out += "\\" + ("00" + byte.toString(8)).slice(-3);
    }
  }
  return "(" + out + ")";
}
var __doc_info = {};
function __defineDocInfoProp(key, target) {
  Object.defineProperty(__doc_info, key, {
    enumerable: true,
    get: function () {
      return __doc_meta[target] === null || __doc_meta[target] === undefined
        ? "" : String(__doc_meta[target]);
    },
    set: function (value) {
      var text = value === null || value === undefined ? "" : String(value);
      __doc_meta[target] = text;
      var docKey = null;
      if (target === "creation_date") { docKey = "creationDate"; }
      else if (target === "modification_date") { docKey = "modDate"; }
      else { docKey = target; }
      if (docKey) { __info_edits[docKey] = text; }
      if (docKey && typeof doc !== "undefined" && doc) { doc[docKey] = text; }
    }
  });
}
__defineDocInfoProp("title", "title");
__defineDocInfoProp("author", "author");
__defineDocInfoProp("subject", "subject");
__defineDocInfoProp("keywords", "keywords");
__defineDocInfoProp("creator", "creator");
__defineDocInfoProp("producer", "producer");
__defineDocInfoProp("creationdate", "creation_date");
__defineDocInfoProp("creationDate", "creation_date");
__defineDocInfoProp("moddate", "modification_date");
__defineDocInfoProp("modDate", "modification_date");
Object.defineProperty(__doc_info, "authors", {
  enumerable: true,
  get: function () {
    return __doc_meta.author ? [String(__doc_meta.author)] : [];
  }
});
var doc = {
  numFields: __field_names.length,
  numPages: __num_pages,
  title: __doc_meta.title,
  author: __doc_meta.author,
  subject: __doc_meta.subject,
  keywords: __doc_meta.keywords,
  creator: __doc_meta.creator,
  producer: __doc_meta.producer,
  creationDate: __doc_meta.creation_date,
  modDate: __doc_meta.modification_date,
  documentFileName: __doc_meta.file_name,
  filesize: __doc_meta.file_size,
  URL: __doc_meta.url,
  path: __doc_meta.path,
  info: __doc_info,
  baseURL: "",
  bookmarkRoot: undefined,
  dataObjects: [],
  disclosed: false,
  docID: ["", ""],
  dynamicXFAForm: false,
  external: false,
  hostContainer: undefined,
  innerAppWindowRect: [0, 0, 0, 0],
  innerDocWindowRect: [0, 0, 0, 0],
  isModal: false,
  layout: "",
  metadata: "",
  mouseX: 0,
  mouseY: 0,
  noautocomplete: undefined,
  nocache: undefined,
  numTemplates: 0,
  outerAppWindowRect: [0, 0, 0, 0],
  outerDocWindowRect: [0, 0, 0, 0],
  pageWindowRect: [0, 0, 0, 0],
  permStatusReady: true,
  requiresFullSave: false,
  securityHandler: null,
  selectedAnnots: [],
  sounds: [],
  spellDictionaryOrder: [],
  spellLanguageOrder: [],
  templates: [],
  viewState: undefined,
  xfa: undefined,
  XFAForeground: false,
  zoom: 100,
  zoomType: "NoVary",
  getField: getField,
  getFieldNames: function () { return __field_names.slice(); },
  getFields: function () {
    var fields = [];
    for (var index = 0; index < __field_names.length; index++) {
      fields.push(__fieldObject(__field_names[index]));
    }
    return fields;
  },
  getNthFieldName: function (index) {
    if (index && typeof index === "object") { index = index.nIndex; }
    return index >= 0 && index < __field_names.length ? __field_names[index] : null;
  },
  addField: function (cName, cFieldType, nPageNum, oCoords) {
    if (cName && typeof cName === "object") {
      var options = cName;
      cName = options.cName;
      cFieldType = options.cFieldType;
      nPageNum = options.nPageNum;
      oCoords = options.oCoords || options.cCoords;
    }
    if (typeof cName !== "string" || cName === "") {
      throw new Error("doc.addField: field name is required");
    }
    if (__resolveFieldName(cName) !== null) {
      throw new Error("doc.addField: field already exists: " + cName);
    }
    var type = String(cFieldType === undefined || cFieldType === null ? "text" : cFieldType).toLowerCase();
    var kind;
    var flags = 0;
    if (type === "text") { kind = "text"; }
    else if (type === "button" || type === "checkbox") { kind = "button"; }
    else if (type === "radio") { kind = "button"; flags = 1 << 15; }
    else if (type === "pushbutton") { kind = "pushbutton"; flags = 1 << 16; }
    else if (type === "combobox" || type === "combo") { kind = "combobox"; flags = 1 << 17; }
    else if (type === "listbox") { kind = "listbox"; }
    else if (type === "signature") { kind = "signature"; }
    else { throw new Error("doc.addField: unsupported field type " + type); }
    var page = nPageNum;
    if (page && typeof page === "object") { page = page.nPage; }
    if (page === undefined || page === null) { page = __current_page; }
    page = Number(page);
    if (!isFinite(page) || Math.floor(page) !== page || page < 0) {
      throw new Error("doc.addField: invalid page number");
    }
    var rect = null;
    if (Array.isArray(oCoords) && oCoords.length >= 4) {
      rect = [Number(oCoords[0]), Number(oCoords[1]), Number(oCoords[2]), Number(oCoords[3])];
    } else if (oCoords && typeof oCoords === "object") {
      if (oCoords.left !== undefined && oCoords.bottom !== undefined &&
          oCoords.right !== undefined && oCoords.top !== undefined) {
        rect = [Number(oCoords.left), Number(oCoords.bottom),
          Number(oCoords.right), Number(oCoords.top)];
      } else if (oCoords.left !== undefined && oCoords.top !== undefined &&
                 oCoords.width !== undefined && oCoords.height !== undefined) {
        var pageHeight = 792;
        if (__doc_meta.page_media_boxes && __doc_meta.page_media_boxes[page]) {
          var box = __doc_meta.page_media_boxes[page];
          pageHeight = Number(box[3]);
        }
        var left = Number(oCoords.left);
        var top = pageHeight - Number(oCoords.top);
        var width = Number(oCoords.width);
        var height = Number(oCoords.height);
        rect = [left, top - height, left + width, top];
      }
    }
    if (rect === null) { rect = [0, 0, 100, 20]; }
    for (var component = 0; component < 4; component++) {
      if (!isFinite(rect[component])) {
        throw new Error("doc.addField: invalid coordinates");
      }
    }
    rect = [
      Math.min(rect[0], rect[2]),
      Math.min(rect[1], rect[3]),
      Math.max(rect[0], rect[2]),
      Math.max(rect[1], rect[3])
    ];
    if (rect[2] <= rect[0] || rect[3] <= rect[1]) {
      throw new Error("doc.addField: coordinates must have positive width and height");
    }
    var entry = {
      value: kind === "button" || kind === "pushbutton" ? "Off" : "",
      kind: kind,
      page: page,
      flags: flags
    };
    if (kind === "button" && !(flags & (1 << 16))) {
      entry.export_values = ["Yes"];
    }
    __fields[cName] = entry;
    __field_names.push(cName);
    var mutation = __fieldMutation(cName);
    mutation.add_field = { field_type: kind, page: page, rect: rect.slice() };
    mutation.flags = flags;
    doc.numFields = __field_names.length;
    __doc_dirty = true;
    return __fieldObject(cName);
  },
  removeField: function (cName) {
    var resolved = __resolveFieldName(cName);
    if (resolved === null) { return; }
    var names = __terminalChildren(resolved);
    for (var index = 0; index < names.length; index++) {
      var name = names[index];
      __fieldMutation(name).remove_field = true;
      delete __fields[name];
      delete __field_cache[name];
      if (__updates[name] !== undefined) { delete __updates[name]; }
      var position = __field_names.indexOf(name);
      if (position !== -1) { __field_names.splice(position, 1); }
    }
    doc.numFields = __field_names.length;
    __doc_dirty = true;
  },
  getPageNum: function () { return __current_page + 1; },
  getPageCount: function () { return __num_pages; },
  getPageLabel: function (nPage) {
    if (nPage && typeof nPage === "object") {
      nPage = nPage.nPage !== undefined ? nPage.nPage : nPage.pageNum;
    }
    var index = Math.floor(Number(nPage));
    if (!isFinite(index) || index < 0) { return null; }
    var labels = __doc_meta.page_labels;
    if (labels && index < labels.length) { return String(labels[index]); }
    if (index < __num_pages) { return String(index + 1); }
    return null;
  },
  getPageRotation: function (nPage) {
    if (nPage === undefined || nPage === null) { nPage = __current_page; }
    if (nPage && typeof nPage === "object") {
      nPage = nPage.nPage !== undefined ? nPage.nPage : nPage.pageNum;
    }
    var index = Math.floor(Number(nPage));
    if (!isFinite(index) || index < 0) { return null; }
    var rotations = __doc_meta.page_rotations;
    if (rotations && index < rotations.length) { return Number(rotations[index]); }
    return null;
  },
  getPageBox: function (cBox, nPage) {
    if (typeof cBox === "number") {
      nPage = cBox;
      cBox = "Crop";
    }
    if (cBox && typeof cBox === "object") {
      nPage = cBox.nPage !== undefined ? cBox.nPage : cBox.pageNum;
      cBox = cBox.cBox;
    }
    if (cBox === undefined || cBox === null) { cBox = "Crop"; }
    if (nPage === undefined || nPage === null) { nPage = __current_page; }
    if (nPage && typeof nPage === "object") {
      nPage = nPage.nPage !== undefined ? nPage.nPage : nPage.pageNum;
    }
    var index = Math.floor(Number(nPage));
    if (!isFinite(index) || index < 0) { return null; }
    var name = String(cBox).toLowerCase();
    var boxes = null;
    if (name.indexOf("media") === 0) { boxes = __doc_meta.page_media_boxes; }
    else if (name.indexOf("crop") === 0 || name.indexOf("trim") === 0 ||
             name.indexOf("bleed") === 0 || name.indexOf("art") === 0) {
      boxes = __doc_meta.page_crop_boxes;
    }
    if (!boxes || index >= boxes.length) { return null; }
    return boxes[index].slice();
  },
  extractPages: function (nStart, nEnd, cPath) {
    __recordEffect("extractPages", cPath === undefined ? null : cPath,
      [nStart, nEnd].join(":"));
    return false;
  },
  insertPages: function (nPage, cPath, nStart, nEnd, bBookmarks) {
    __recordEffect("insertPages", cPath === undefined ? null : cPath,
      [nPage, nStart, nEnd, !!bBookmarks].join(":"));
    return false;
  },
  replacePages: function (nPage, cSourcePage, nCount, bBookmarks) {
    __recordEffect("replacePages", cSourcePage === undefined ? null : String(cSourcePage),
      [nPage, nCount, !!bBookmarks].join(":"));
    return false;
  },
  newPage: function (nPage, nWidth, nHeight) {
    var position = nPage === undefined || nPage === null ? -1 : Math.floor(Number(nPage));
    if (!isFinite(position) || position < -1 || position > __num_pages) { return -1; }
    var width = nWidth === undefined || nWidth === null ? 612 : Number(nWidth);
    var height = nHeight === undefined || nHeight === null ? 792 : Number(nHeight);
    if (!isFinite(width) || !isFinite(height) || width <= 0 || height <= 0) { return -1; }
    __page_edits.push({ op: "new", page: position, width: width, height: height });
    return position < 0 ? __num_pages : position;
  },
  deletePages: function (nStart, nEnd) {
    var start = Math.floor(Number(nStart));
    var end = Math.floor(Number(nEnd));
    if (!isFinite(start) || !isFinite(end) || start < 0 || end < start ||
        start >= __num_pages || end >= __num_pages) {
      return false;
    }
    __page_edits.push({ op: "delete", start: start, end: end });
    return true;
  },
  movePage: function (nPage, nNew) {
    var page = Math.floor(Number(nPage));
    var target = Math.floor(Number(nNew));
    if (!isFinite(page) || !isFinite(target) || page < 0 || target < 0 ||
        page >= __num_pages || target >= __num_pages) {
      return false;
    }
    if (page !== target) {
      __page_edits.push({ op: "move", page: page, new_index: target });
    }
    return true;
  },
  setPageBoxes: function (cBox, nStart, nEnd, aBox) {
    var name = String(cBox === undefined || cBox === null ? "Crop" : cBox).toLowerCase();
    var key = null;
    if (name.indexOf("media") === 0) { key = "Media"; }
    else if (name.indexOf("crop") === 0) { key = "Crop"; }
    else if (name.indexOf("trim") === 0) { key = "Trim"; }
    else if (name.indexOf("bleed") === 0) { key = "Bleed"; }
    else if (name.indexOf("art") === 0) { key = "Art"; }
    if (key === null) { return false; }
    var start = Math.floor(Number(nStart));
    var end = Math.floor(Number(nEnd));
    if (!isFinite(start) || !isFinite(end) || start < 0 || end < start) { return false; }
    if (!Array.isArray(aBox) || aBox.length < 4) { return false; }
    var values = [];
    for (var index = 0; index < 4; index++) {
      var value = Number(aBox[index]);
      if (!isFinite(value)) { return false; }
      values.push(value);
    }
    var left = Math.min(values[0], values[2]);
    var right = Math.max(values[0], values[2]);
    var top = Math.max(values[1], values[3]);
    var bottom = Math.min(values[1], values[3]);
    if (right <= left || top <= bottom) { return false; }
    __page_box_edits.push({
      box_name: key, start: start, end: end,
      rect: [left, bottom, right, top]
    });
    return true;
  },
  getPageBoxes: function (cBox, nStart, nEnd) {
    if (cBox && typeof cBox === "object") {
      nEnd = cBox.nEnd !== undefined ? cBox.nEnd : cBox.end;
      nStart = cBox.nStart !== undefined ? cBox.nStart : cBox.start;
      cBox = cBox.cBox;
    }
    if (cBox === undefined || cBox === null) { cBox = "Crop"; }
    var start = nStart === undefined || nStart === null ? 0 : Math.floor(Number(nStart));
    var end = nEnd === undefined || nEnd === null
      ? __num_pages - 1 : Math.floor(Number(nEnd));
    if (!isFinite(start) || !isFinite(end) || start < 0 || end < start) { return []; }
    var boxes = [];
    for (var index = start; index <= end && index < __num_pages; index++) {
      boxes.push(doc.getPageBox(cBox, index));
    }
    return boxes;
  },
  syncAnnotScan: function () {},
  getPageNumWords: function (nPage) {
    return __pageWordsFor(nPage, "doc.getPageNumWords").length;
  },
  getPageNthWord: function (nPage, nWord, bStrip) {
    if (nPage && typeof nPage === "object") {
      var params = nPage;
      nPage = params.nPage;
      nWord = params.nWord;
      bStrip = params.bStrip;
    }
    var words = __pageWordsFor(nPage, "doc.getPageNthWord");
    var index = __wordIndex(nWord, "doc.getPageNthWord");
    if (index < 0 || index >= words.length) { return ""; }
    var word = words[index].text === null || words[index].text === undefined
      ? "" : String(words[index].text);
    return bStrip ? word.replace(/^\s+|\s+$/g, "") : word;
  },
  getPageNthWordQuads: function (nPage, nWord) {
    if (nPage && typeof nPage === "object") {
      var params = nPage;
      nPage = params.nPage;
      nWord = params.nWord;
    }
    var words = __pageWordsFor(nPage, "doc.getPageNthWordQuads");
    var index = __wordIndex(nWord, "doc.getPageNthWordQuads");
    if (index < 0 || index >= words.length) { return []; }
    var source = words[index].quads || [];
    var quads = [];
    for (var quadIndex = 0; quadIndex < source.length; quadIndex++) {
      quads.push(source[quadIndex].slice());
    }
    return quads;
  },
  getAnnots: function (nPage) {
    if (__annotations === null || __annotations === undefined) {
      throw new Error("doc.getAnnots is not supported in this context: annotation data is unavailable");
    }
    var page = null;
    if (nPage && typeof nPage === "object") {
      if (nPage.nPage !== undefined && nPage.nPage !== null) { page = nPage.nPage; }
    } else if (nPage !== undefined && nPage !== null) {
      page = nPage;
    }
    if (page !== null) {
      page = Number(page);
      if (!isFinite(page) || Math.floor(page) !== page || page < 0) {
        throw new Error("Invalid page number for doc.getAnnots");
      }
    }
    var result = [];
    for (var index = 0; index < __annotations.length; index++) {
      var annotation = __annotations[index];
      if (page !== null && annotation.page !== page) { continue; }
      var flags = Number(annotation.flags) || 0;
      var color = annotation.color ? annotation.color.slice() : null;
      var fillColor = annotation.fill_color ? annotation.fill_color.slice() : null;
      var quads = [];
      if (annotation.quad_points) {
        for (var quadIndex = 0; quadIndex < annotation.quad_points.length; quadIndex++) {
          quads.push(annotation.quad_points[quadIndex].slice());
        }
      }
      var object = {
        type: String(annotation.subtype || ""),
        subtype: String(annotation.subtype || ""),
        id: annotation.id ? annotation.id.slice() : null,
        page: Number(annotation.page),
        rect: annotation.rect ? annotation.rect.slice() : null,
        contents: annotation.contents === null || annotation.contents === undefined ? "" : String(annotation.contents),
        author: annotation.author === null || annotation.author === undefined ? "" : String(annotation.author),
        subject: annotation.subject === null || annotation.subject === undefined ? "" : String(annotation.subject),
        name: annotation.name === null || annotation.name === undefined ? "" : String(annotation.name),
        opacity: annotation.opacity === null || annotation.opacity === undefined ? 1 : Number(annotation.opacity),
        flags: flags,
        hidden: !!(flags & 2),
        print: !!(flags & 4),
        noZoom: !!(flags & 8),
        noRotate: !!(flags & 16),
        noView: !!(flags & 32),
        readOnly: !!(flags & 64),
        locked: !!(flags & 128),
        toggleNoView: !!(flags & 256),
        lockedContents: !!(flags & 512),
        hasAppearance: !!annotation.has_appearance,
        color: color,
        strokeColor: color ? color.slice() : null,
        fillColor: fillColor ? fillColor.slice() : null,
        uri: annotation.uri === null || annotation.uri === undefined ? null : String(annotation.uri),
        borderWidth: annotation.border_width === null || annotation.border_width === undefined ? null : Number(annotation.border_width),
        borderStyle: annotation.border_style === null || annotation.border_style === undefined ? null : String(annotation.border_style),
        borderDash: annotation.border_dash ? annotation.border_dash.slice() : [],
        borderRadii: annotation.border_radii ? annotation.border_radii.slice() : null,
        modificationDate: annotation.modification_date === null || annotation.modification_date === undefined ? "" : String(annotation.modification_date),
        quadPoints: quads
      };
      object.getProps = function (source) {
        return {
          type: source.type, subtype: source.subtype, id: source.id ? source.id.slice() : null,
          page: source.page, rect: source.rect ? source.rect.slice() : null,
          contents: source.contents, author: source.author, subject: source.subject,
          name: source.name, opacity: source.opacity,
          flags: source.flags, hidden: source.hidden, print: source.print,
          noZoom: source.noZoom, noRotate: source.noRotate,
          noView: source.noView, readOnly: source.readOnly,
          locked: source.locked, toggleNoView: source.toggleNoView,
          lockedContents: source.lockedContents,
          color: source.color ? source.color.slice() : null,
          strokeColor: source.strokeColor ? source.strokeColor.slice() : null,
          fillColor: source.fillColor ? source.fillColor.slice() : null,
          uri: source.uri, borderWidth: source.borderWidth, borderStyle: source.borderStyle,
          borderDash: source.borderDash.slice(),
          borderRadii: source.borderRadii ? source.borderRadii.slice() : null,
          quadPoints: source.quadPoints.map(function (quad) { return quad.slice(); })
        };
      }.bind(null, object);
      object.setProps = function (source, annotation, props) {
        if (!props || typeof props !== "object") { return; }
        var edit = { page: source.page };
        if (source.id) { edit.id = source.id.slice(); }
        var changed = false;
        if (props.contents !== undefined) {
          source.contents = props.contents === null ? "" : String(props.contents);
          edit.contents = source.contents;
          changed = true;
        }
        if (props.author !== undefined) {
          source.author = props.author === null ? "" : String(props.author);
          edit.author = source.author;
          changed = true;
        }
        if (props.name !== undefined) {
          source.name = props.name === null ? "" : String(props.name);
          edit.name = source.name;
          changed = true;
        }
        if (props.subject !== undefined) {
          source.subject = props.subject === null ? "" : String(props.subject);
          edit.subject = source.subject;
          changed = true;
        }
        if (props.opacity !== undefined) {
          var nextOpacity = Number(props.opacity);
          if (isFinite(nextOpacity)) {
            nextOpacity = Math.max(0, Math.min(1, nextOpacity));
            source.opacity = nextOpacity;
            edit.opacity = nextOpacity;
            changed = true;
          }
        }
        if (props.borderWidth !== undefined) {
          var nextWidth = Number(props.borderWidth);
          if (isFinite(nextWidth)) {
            nextWidth = Math.max(0, Math.min(100, nextWidth));
            source.borderWidth = nextWidth;
            edit.border_width = nextWidth;
            changed = true;
          }
        }
        if (props.borderStyle !== undefined) {
          var nextStyle = String(props.borderStyle === null ? "" : props.borderStyle).toLowerCase();
          var styles = { s: "solid", d: "dashed", b: "beveled", i: "inset", u: "underline" };
          if (styles[nextStyle] !== undefined) { nextStyle = styles[nextStyle]; }
          if (nextStyle === "solid" || nextStyle === "dashed" || nextStyle === "beveled" ||
              nextStyle === "inset" || nextStyle === "underline") {
            source.borderStyle = nextStyle;
            edit.border_style = nextStyle;
            changed = true;
          }
        }
        if (props.color !== undefined || props.strokeColor !== undefined) {
          var nextColor = __annotationColor(props.color !== undefined ? props.color : props.strokeColor);
          if (nextColor !== null) {
            source.color = nextColor.slice();
            source.strokeColor = nextColor.slice();
            edit.color = nextColor.slice();
            changed = true;
          }
        }
        var flagBits = source.flags >>> 0;
        var flagChanged = false;
        if (props.fillColor !== undefined || props.interiorColor !== undefined) {
          var nextFill = __annotationColor(props.fillColor !== undefined ? props.fillColor : props.interiorColor);
          if (nextFill !== null || props.fillColor === null || props.interiorColor === null) {
            source.fillColor = nextFill === null ? null : nextFill.slice();
            if (nextFill !== null) { edit.fill_color = nextFill.slice(); }
            changed = true;
          }
        }
        if (props.flags !== undefined) {
          var nextFlags = Number(props.flags);
          if (isFinite(nextFlags)) {
            flagBits = nextFlags >>> 0;
            flagChanged = true;
          }
        }
        var applyFlag = function (name, bit) {
          if (props[name] === undefined) { return; }
          if (props[name]) { flagBits = (flagBits | (1 << bit)) >>> 0; }
          else { flagBits = (flagBits & ~(1 << bit)) >>> 0; }
          flagChanged = true;
        };
        applyFlag("hidden", 1);
        applyFlag("print", 2);
        applyFlag("noZoom", 3);
        applyFlag("noRotate", 4);
        applyFlag("noView", 5);
        applyFlag("readOnly", 6);
        applyFlag("locked", 7);
        applyFlag("toggleNoView", 8);
        applyFlag("lockedContents", 9);
        if (flagChanged) {
          source.flags = flagBits;
          source.hidden = !!(source.flags & 2);
          source.print = !!(source.flags & 4);
          source.noZoom = !!(source.flags & 8);
          source.noRotate = !!(source.flags & 16);
          source.noView = !!(source.flags & 32);
          source.readOnly = !!(source.flags & 64);
          source.locked = !!(source.flags & 128);
          source.toggleNoView = !!(source.flags & 256);
          source.lockedContents = !!(source.flags & 512);
          edit.flags = source.flags;
          changed = true;
        }
        if (props.rect !== undefined) {
          var nextRect = __annotationRect(props.rect);
          if (nextRect !== null) {
            source.rect = nextRect.slice();
            edit.rect = nextRect.slice();
            changed = true;
          }
        }
        if (changed) {
          annotation.contents = source.contents;
          annotation.author = source.author;
          annotation.subject = source.subject;
          annotation.name = source.name;
          annotation.opacity = source.opacity;
          annotation.flags = source.flags;
          annotation.color = source.color ? source.color.slice() : null;
          annotation.fill_color = source.fillColor ? source.fillColor.slice() : null;
          annotation.border_width = source.borderWidth;
          annotation.border_style = source.borderStyle;
          annotation.border_dash = source.borderDash.slice();
          annotation.border_radii = source.borderRadii ? source.borderRadii.slice() : null;
          annotation.rect = source.rect ? source.rect.slice() : null;
          annotation.quad_points = source.quadPoints.map(function (quad) { return quad.slice(); });
          __annotation_edits.push(edit);
        }
      }.bind(null, object, annotation);
      result.push(object);
    }
    return result;
  },
  getOCGs: function () {
    var objects = __ocgObjects();
    return objects.length === 0 ? null : objects.slice();
  },
  getOCGByName: function (cName) {
    if (cName && typeof cName === "object") { cName = cName.cName; }
    if (typeof cName !== "string") { return null; }
    var objects = __ocgObjects();
    var data = __requireOcgs("doc.getOCGByName");
    for (var index = 0; index < data.length; index++) {
      if (String(data[index].name) === cName) { return objects[index]; }
    }
    return null;
  },
  getURL: function () { return __doc_meta.url; },
  resetForm: function (aFields) { __resetForm(aFields); },
  submitForm: function (oParams) {
    var url = null;
    var format = null;
    if (typeof oParams === "string") {
      url = oParams;
    } else if (oParams && typeof oParams === "object") {
      url = oParams.cURL !== undefined ? oParams.cURL : (oParams.url !== undefined ? oParams.url : null);
      format = oParams.cSubmitAs !== undefined ? oParams.cSubmitAs : (oParams.format !== undefined ? oParams.format : null);
    }
    __recordEffect("submitForm", url, format);
  },
  mailDoc: function (oParams) {
    var to = oParams && typeof oParams === "object" ? oParams.cTo : null;
    var subject = oParams && typeof oParams === "object" ? oParams.cSubject : null;
    __recordEffect("mailDoc", to, subject);
  },
  mailForm: function (oParams) {
    var to = oParams && typeof oParams === "object" ? oParams.cTo : null;
    var subject = oParams && typeof oParams === "object" ? oParams.cSubject : null;
    __recordEffect("mailForm", to, subject);
  },
  closeDoc: function () {
    __recordEffect("closeDoc", null, null);
    return undefined;
  },
  gotoNamedDest: function (cName) {
    if (cName && typeof cName === "object") { cName = cName.cName; }
    __recordEffect("gotoNamedDest", cName, null);
  },
  print: function (oParams) {
    var detail = null;
    if (oParams && typeof oParams === "object") {
      if (oParams.bUI === false) { detail = "silent"; }
      else if (oParams.bUI === true) { detail = "dialog"; }
    }
    __recordEffect("print", null, detail);
  },
  saveAs: function (cPath, oParams) {
    __recordEffect("saveAs", cPath === undefined ? null : cPath,
      oParams && typeof oParams === "object" ? "params" : null);
    return false;
  },
  importAnFDF: function (cPath) {
    __recordEffect("importAnFDF", cPath === undefined ? null : cPath, null);
    return false;
  },
  importAnXFDF: function (cPath) {
    __recordEffect("importAnXFDF", cPath === undefined ? null : cPath, null);
    return false;
  },
  importXFAData: function (cPath) {
    __recordEffect("importXFAData", cPath === undefined ? null : cPath, null);
    return false;
  },
  importTextData: function (cPath) {
    __recordEffect("importTextData", cPath === undefined ? null : cPath, null);
    return false;
  },
  exportAsText: function (cPath) {
    __recordEffect("exportAsText", cPath === undefined ? null : cPath, null);
    return false;
  },
  addWatermarkFromFile: function (oParams) {
    var params = typeof oParams === "string"
      ? { cDIPath: oParams }
      : (oParams && typeof oParams === "object" ? oParams : null);
    var path = params === null ? null
      : (params.cDIPath !== undefined ? params.cDIPath : params.cPath);
    if (params === null || typeof path !== "string" || path.length === 0 ||
        typeof __host_files === "undefined" || __host_files[path] === undefined) {
      __recordEffect("addWatermarkFromFile",
        params && typeof params === "object" ? (params.cDIPath || params.cPath || null) : null, null);
      return false;
    }
    var host = __host_files[path];
    var hostMeta = typeof host === "string" ? __dataUriMeta(host) : null;
    var isPdf = hostMeta !== null &&
      String(hostMeta.format || "").toLowerCase().indexOf("pdf") !== -1;
    var sourcePage = params.nSourcePage === undefined || params.nSourcePage === null
      ? 0 : Math.floor(Number(params.nSourcePage));
    if (!isFinite(sourcePage) || sourcePage < 0 || (!isPdf && sourcePage !== 0)) {
      return false;
    }
    var rotation = Number(params.nRotation === undefined ? 0 : params.nRotation);
    var opacity = Number(params.nOpacity === undefined ? 1 : params.nOpacity);
    var scale = Number(params.nScale === undefined ? 1 : params.nScale);
    var horizOffset = Number(params.nHorizValue === undefined ? 0 : params.nHorizValue);
    var vertOffset = Number(params.nVertValue === undefined ? 0 : params.nVertValue);
    if (!isFinite(rotation) || !isFinite(opacity) || !isFinite(scale) || scale === 0 ||
        !isFinite(horizOffset) || !isFinite(vertOffset)) {
      return false;
    }
    opacity = Math.max(0, Math.min(1, opacity));
    var start = params.nStart === undefined || params.nStart === null
      ? null : Math.floor(Number(params.nStart));
    var end = params.nEnd === undefined || params.nEnd === null
      ? null : Math.floor(Number(params.nEnd));
    if ((start !== null && (!isFinite(start) || start < 0)) ||
        (end !== null && (!isFinite(end) || end < 0))) {
      return false;
    }
    if (start === null && end !== null) { start = 0; }
    if (end === null && start !== null) { end = start; }
    if (start !== null) {
      if (start > end) { return false; }
      if (typeof __num_pages === "number" && __num_pages > 0 &&
          (start >= __num_pages || end >= __num_pages)) {
        return false;
      }
    }
    var horizAlign = Number(params.nHorizAlign === undefined ? 1 : params.nHorizAlign);
    var vertAlign = Number(params.nVertAlign === undefined ? 1 : params.nVertAlign);
    __image_watermarks.push({
      path: path,
      start: start,
      end: end,
      on_top: params.bOnTop !== false,
      on_screen: params.bOnScreen !== false,
      on_print: params.bOnPrint !== false,
      fixed_print: params.bFixedPrint === true,
      source_page: sourcePage,
      rotation: rotation,
      opacity: opacity,
      scale: scale,
      horiz_align: horizAlign === 0 ? "left" : horizAlign === 2 ? "right" : "center",
      vert_align: vertAlign === 3 ? "top" : vertAlign === 4 ? "bottom" : "center",
      horiz_offset: horizOffset,
      vert_offset: vertOffset,
      percentage: params.bPercentage === true
    });
    return true;
  },
  addWatermarkFromText: function (oParams) {
    var params = typeof oParams === "string"
      ? { cText: oParams }
      : (oParams && typeof oParams === "object" ? oParams : null);
    if (params === null) { return false; }
    var text = params.cText === undefined || params.cText === null ? "" : String(params.cText);
    if (text.length === 0) { return false; }
    var fontSize = Number(params.nFontSize === undefined ? 24 : params.nFontSize);
    var rotation = Number(params.nRotation === undefined ? 0 : params.nRotation);
    var opacity = Number(params.nOpacity === undefined ? 1 : params.nOpacity);
    var scale = Number(params.nScale === undefined ? 1 : params.nScale);
    var horizOffset = Number(params.nHorizValue === undefined ? 0 : params.nHorizValue);
    var vertOffset = Number(params.nVertValue === undefined ? 0 : params.nVertValue);
    if (!isFinite(fontSize) || fontSize <= 0 || !isFinite(rotation) ||
        !isFinite(opacity) || !isFinite(scale) || scale === 0 ||
        !isFinite(horizOffset) || !isFinite(vertOffset)) {
      return false;
    }
    opacity = Math.max(0, Math.min(1, opacity));
    var color = params.aColor === undefined
      ? [0, 0, 0]
      : __normalizeColor(params.aColor);
    if (color === null) { return false; }
    if (color.length === 1) {
      color = [color[0], color[0], color[0]];
    } else if (color.length === 4) {
      var ink = [];
      for (var inkIndex = 0; inkIndex < 4; inkIndex++) {
        ink.push(Math.max(0, Math.min(1, color[inkIndex])));
      }
      color = [
        (1 - ink[0]) * (1 - ink[3]),
        (1 - ink[1]) * (1 - ink[3]),
        (1 - ink[2]) * (1 - ink[3])
      ];
    } else if (color.length >= 3) {
      color = [color[0], color[1], color[2]];
    } else {
      return false;
    }
    color = color.map(function (component) {
      return Math.max(0, Math.min(1, component));
    });
    var start = params.nStart === undefined || params.nStart === null
      ? null : Math.floor(Number(params.nStart));
    var end = params.nEnd === undefined || params.nEnd === null
      ? null : Math.floor(Number(params.nEnd));
    if ((start !== null && (!isFinite(start) || start < 0)) ||
        (end !== null && (!isFinite(end) || end < 0))) {
      return false;
    }
    if (start === null && end !== null) { start = 0; }
    if (end === null && start !== null) { end = start; }
    if (start !== null) {
      if (start > end) { return false; }
      if (typeof __num_pages === "number" && __num_pages > 0 &&
          (start >= __num_pages || end >= __num_pages)) {
        return false;
      }
    }
    var horizAlign = Number(params.nHorizAlign === undefined ? 1 : params.nHorizAlign);
    var vertAlign = Number(params.nVertAlign === undefined ? 1 : params.nVertAlign);
    var textAlign = Number(params.nTextAlign === undefined ? 0 : params.nTextAlign);
    var horizName = horizAlign === 0 ? "left" : horizAlign === 2 ? "right" : "center";
    var vertName = vertAlign === 3 ? "top" : vertAlign === 4 ? "bottom" : "center";
    var textName = textAlign === 1 ? "center" : textAlign === 2 ? "right" : "left";
    __watermarks.push({
      text: text,
      font_size: fontSize,
      color: color,
      start: start,
      end: end,
      on_top: params.bOnTop !== false,
      on_screen: params.bOnScreen !== false,
      on_print: params.bOnPrint !== false,
      fixed_print: params.bFixedPrint === true,
      rotation: rotation,
      opacity: opacity,
      scale: scale,
      horiz_align: horizName,
      vert_align: vertName,
      horiz_offset: horizOffset,
      vert_offset: vertOffset,
      percentage: params.bPercentage === true,
      text_align: textName
    });
    return true;
  },
  importIcon: function (cName, cDIPath, nPage) {
    var name = typeof cName === "string" ? cName : "";
    if (name.length === 0) {
      __recordEffect("importIcon", cDIPath === undefined ? null : String(cDIPath), "invalid-name");
      return -1;
    }
    if (typeof cDIPath !== "string" || cDIPath.length === 0) {
      __recordEffect("importIcon", null, "path-required");
      return -1;
    }
    if (nPage !== undefined && nPage !== null) {
      var page = Number(nPage);
      if (!isFinite(page) || Math.floor(page) !== page || page < 0) { return -2; }
      if (page !== 0) { return -2; }
    }
    var hostUri = __iconHostUri(cDIPath);
    if (hostUri === null) {
      __recordEffect("importIcon", cDIPath, "unregistered");
      return -1;
    }
    var artwork = __parseIconArtwork(hostUri);
    if (!__iconFormatSupported(artwork)) {
      __recordEffect("importIcon", cDIPath, "unsupported");
      return -1;
    }
    __iconUpsert(__iconEntryFromArtwork(name, artwork));
    __pushIconEdit(name, false, artwork, null);
    return 0;
  },
  getIcon: function (cName) {
    var name = typeof cName === "string"
      ? cName
      : (cName && typeof cName === "object" && typeof cName.cName === "string" ? cName.cName : null);
    if (name === null || name.length === 0) { return null; }
    var index = __iconIndexByName(name);
    if (index < 0) { return null; }
    return __iconPublic(__doc_icons[index]);
  },
  getSound: function (oIcon) {
    __recordEffect("getSound", oIcon && typeof oIcon === "object" ? (oIcon.cName || null) : null, null);
    return null;
  },
  importSound: function (oIcon, cPath) {
    __recordEffect("importSound", cPath === undefined ? null : cPath,
      oIcon && typeof oIcon === "object" ? (oIcon.cName || null) : null);
    return false;
  },
  getTemplate: function () {
    __recordEffect("getTemplate", null, null);
    return null;
  },
  addWeblinks: function (nStart, nEnd) {
    if (__page_text === null || __page_text === undefined) {
      throw new Error("doc.addWeblinks is not supported in this context: page text is unavailable");
    }
    var range = __webLinkRange(nStart, nEnd);
    if (range === null) { return 0; }
    var added = 0;
    for (var page = range[0]; page <= range[1]; page++) {
      var pageData = __page_text[page];
      var words = pageData && pageData.words ? pageData.words : [];
      for (var wordIndex = 0; wordIndex < words.length; wordIndex++) {
        var word = words[wordIndex];
        var url = __webLinkUrl(word.text);
        if (url === "") { continue; }
        var quads = word.quads;
        if (!Array.isArray(quads) || quads.length === 0) { continue; }
        var quad = quads[0];
        if (!Array.isArray(quad) || quad.length < 8) { continue; }
        var x0 = Math.min(quad[0], quad[2], quad[4], quad[6]);
        var x1 = Math.max(quad[0], quad[2], quad[4], quad[6]);
        var y0 = Math.min(quad[1], quad[3], quad[5], quad[7]);
        var y1 = Math.max(quad[1], quad[3], quad[5], quad[7]);
        var rect = [x0, y0, x1, y1];
        var duplicate = false;
        if (Array.isArray(__annotations)) {
          for (var sourceIndex = 0; sourceIndex < __annotations.length; sourceIndex++) {
            var source = __annotations[sourceIndex];
            if (source.page === page &&
                String(source.subtype).toLowerCase() === "link" &&
                source.uri === url && source.rect &&
                source.rect[0] === rect[0] && source.rect[1] === rect[1] &&
                source.rect[2] === rect[2] && source.rect[3] === rect[3]) {
              duplicate = true;
              break;
            }
          }
        }
        if (duplicate) { continue; }
        if (__pushNewAnnotation({
          page: page, rect: rect, quadPoints: quad.slice(0, 8)
        }, "Link", url)) {
          added++;
        }
      }
    }
    return added;
  },
  importDataObject: function (cName, cPath) {
    __recordEffect("importDataObject", cPath === undefined ? null : cPath,
      cName === undefined ? null : String(cName));
    return false;
  },
  getDataObjectContents: function (cName) {
    __recordEffect("getDataObjectContents", cName === undefined ? null : String(cName), null);
    return null;
  },
  openDataObject: function (cName) {
    __recordEffect("openDataObject", cName === undefined ? null : String(cName), null);
    return false;
  },
  exportDataObject: function (oParams, cPath) {
    var name = null;
    var path = cPath === undefined ? null : cPath;
    if (oParams && typeof oParams === "object") {
      name = oParams.cName === undefined ? null : oParams.cName;
      path = oParams.cPath === undefined ? path : oParams.cPath;
    } else if (oParams !== undefined && oParams !== null) {
      name = String(oParams);
    }
    __recordEffect("exportDataObject", path === undefined ? null : path,
      name === undefined || name === null ? null : String(name));
    return false;
  },
  deleteDataObject: function (cName) {
    __recordEffect("deleteDataObject", cName === undefined ? null : String(cName), null);
    return false;
  },
  refresh: function () {
    __recordEffect("refresh", null, null);
    return undefined;
  },
  bringToFront: function () {
    __recordEffect("bringToFront", null, null);
    return undefined;
  },
  bringToBack: function () {
    __recordEffect("bringToBack", null, null);
    return undefined;
  },
  setTimeOuts: function (enabled) {
    __recordEffect("setTimeOuts", null, enabled ? "on" : "off");
    return undefined;
  },
  getLegalWarnings: function () {
    return [];
  },
  getPrintParams: function () {
    return {
      printerName: "",
      fileName: "",
      printToFile: false,
      printAll: true,
      startPage: 0,
      endPage: Math.max(0, __num_pages - 1),
      binaryOK: true,
      shrinkToFit: true,
      imageDPI: 150,
      gradientDPI: 150,
      jpgCompression: 0,
      duplex: 0,
      colorOverride: 0,
      psLevel: 2,
      downloadFarEastFonts: false,
      PDFAutoRotate: true,
      PDFCenterWindow: true,
      PDFDuplex: 0,
      PDFPrintRange: 0,
      PDFUsePrinterDefaults: true
    };
  },
  exportAsXFDF: function (cPath, bAnnotations) {
    __recordEffect("exportAsXFDF", cPath === undefined ? null : cPath, !!bAnnotations);
  },
  exportAsXFDFStr: function (bAnnotations) {
    function escapeXml(value) {
      return String(value).replace(/&/g, "&amp;").replace(/</g, "&lt;")
        .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    }
    var out = '<?xml version="1.0" encoding="UTF-8"?>\n<xfdf xmlns="http://ns.adobe.com/xfdf/" xml:space="preserve">\n<fields>\n';
    var collected = __collectFieldValues();
    for (var index = 0; index < collected.length; index++) {
      var field = collected[index];
      out += '<field name="' + escapeXml(field.name) + '">';
      for (var v = 0; v < field.values.length; v++) {
        out += "<value>" + escapeXml(field.values[v]) + "</value>";
      }
      out += "</field>\n";
    }
    out += "</fields>\n</xfdf>\n";
    return out;
  },
  exportAsFDF: function (cPath, bAnnotations) {
    __recordEffect("exportAsFDF", cPath === undefined ? null : cPath, !!bAnnotations);
  },
  exportAsFDFStr: function (bAnnotations) {
    var collected = __collectFieldValues();
    var fields = "";
    for (var index = 0; index < collected.length; index++) {
      var field = collected[index];
      if (field.values.length === 1) {
        fields += "<< /T " + __pdfStringBytes(field.name) + " /V " +
          __pdfStringBytes(field.values[0]) + " >> ";
      } else {
        var array = "[";
        for (var valueIndex = 0; valueIndex < field.values.length; valueIndex++) {
          array += __pdfStringBytes(field.values[valueIndex]) + " ";
        }
        fields += "<< /T " + __pdfStringBytes(field.name) + " /V " + array + "] >> ";
      }
    }
    var objects = [
      "<< /Type /Catalog /FDF 2 0 R >>",
      "<< /Fields [" + fields + "] >>"
    ];
    var out = "%FDF-1.2\n%\xE2\xE3\xCF\xD3\n";
    var offsets = [];
    for (var number = 0; number < objects.length; number++) {
      offsets.push(out.length);
      out += (number + 1) + " 0 obj\n" + objects[number] + "\nendobj\n";
    }
    var startXref = out.length;
    out += "xref\n0 " + (objects.length + 1) + "\n0000000000 65535 f \n";
    for (var offsetIndex = 0; offsetIndex < offsets.length; offsetIndex++) {
      out += ("0000000000" + offsets[offsetIndex]).slice(-10) + " 00000 n \n";
    }
    out += "trailer\n<< /Size " + (objects.length + 1) +
      " /Root 1 0 R >>\nstartxref\n" + startXref + "\n%%EOF\n";
    return out;
  },
  calculateNow: function () { __calculate_now = true; },
  addAnnot: function (oParams) { return __pushNewAnnotation(oParams); },
  addIcon: function (cName, icon) {
    var name = typeof cName === "string" ? cName : "";
    if (name.length === 0) { return false; }
    var source = __iconValueSource(icon);
    if (source === null) { return false; }
    if (source.source_icon !== undefined) {
      var sourceIndex = __iconIndexByName(source.source_icon);
      if (sourceIndex < 0) { return false; }
      var entry = __iconPublic(__doc_icons[sourceIndex]);
      entry.name = name;
      __iconUpsert(entry);
      __pushIconEdit(name, false, null, source.source_icon);
      return true;
    }
    if (!__iconFormatSupported(source.artwork)) { return false; }
    __iconUpsert(__iconEntryFromArtwork(name, source.artwork));
    __pushIconEdit(name, false, source.artwork, null);
    return true;
  },
  addLink: function (oParams, aRect, cURL) {
    if (oParams && typeof oParams === "object") {
      return __pushNewAnnotation(oParams, "Link", undefined);
    }
    return __pushNewAnnotation({ page: oParams, rect: aRect, URL: cURL }, "Link", cURL);
  },
  addRecipientListCryptFilter: function () {
    __recordEffect("addRecipientListCryptFilter", null, null);
    return false;
  },
  addRequirement: function () { __recordEffect("addRequirement", null, null); return false; },
  addScript: function (cName, cScript) {
    var name = cName === undefined || cName === null ? "" : String(cName);
    if (name === "" || cScript === undefined || cScript === null) { return false; }
    var script = String(cScript);
    if (script === "") {
      doc.removeScript(name);
      return undefined;
    }
    for (var index = 0; index < __document_scripts.length; index++) {
      if (__document_scripts[index].name === name) {
        __document_scripts[index].script = script;
        __document_scripts[index].remove = false;
        return undefined;
      }
    }
    __document_scripts.push({ name: name, script: script, remove: false });
    return undefined;
  },
  addThumbnails: function () { __recordEffect("addThumbnails", null, null); return false; },
  colorConvertPage: function () { __recordEffect("colorConvertPage", null, null); return false; },
  createDataObject: function (cName) {
    __recordEffect("createDataObject", cName === undefined ? null : String(cName), null);
    return false;
  },
  createTemplate: function (oParams) {
    __recordEffect("createTemplate", oParams && typeof oParams === "object" ? (oParams.cName || null) : null, null);
    return false;
  },
  deleteSound: function (cName) {
    __recordEffect("deleteSound", cName === undefined ? null : String(cName), null);
    return false;
  },
  embedDocAsDataObject: function (oParams) {
    __recordEffect("embedDocAsDataObject", oParams && typeof oParams === "object" ? (oParams.cName || null) : null, null);
    return false;
  },
  embedOutputIntent: function (oParams) {
    __recordEffect("embedOutputIntent", oParams && typeof oParams === "object" ? (oParams.cName || null) : null, null);
    return false;
  },
  encryptForRecipients: function () { __recordEffect("encryptForRecipients", null, null); return false; },
  encryptUsingPolicy: function () { __recordEffect("encryptUsingPolicy", null, null); return false; },
  exportXFAData: function (cPath) {
    __recordEffect("exportXFAData", cPath === undefined ? null : cPath, null);
    return false;
  },
  flattenPages: function (nStart, nEnd) {
    var start = nStart === undefined || nStart === null ? 0 : Math.floor(Number(nStart));
    var end = nEnd === undefined || nEnd === null ? __num_pages - 1 : Math.floor(Number(nEnd));
    if (!isFinite(start) || !isFinite(end) || start < 0 || end < start ||
        start >= __num_pages || end >= __num_pages) {
      return false;
    }
    __page_edits.push({ op: "flatten", start: start, end: end });
    return true;
  },
  getAnnot: function (nPage, cName) {
    if (arguments.length !== 2) {
      throw new Error("Document.getAnnot: Incorrect number of parameters passed to function.");
    }
    if (__annotations === null || __annotations === undefined) {
      throw new Error("Document.getAnnot: Object no longer exists.");
    }
    var page = Number(nPage);
    if (!isFinite(page) || Math.floor(page) !== page || page < 0) {
      throw new Error("Document.getAnnot: Incorrect parameter value.");
    }
    var name = String(cName);
    var list = doc.getAnnots(page);
    for (var index = 0; index < list.length; index++) {
      if (String(list[index].name) === name) { return list[index]; }
    }
    throw new Error("Document.getAnnot: Object no longer exists.");
  },
  getAnnot3D: function () { return null; },
  getAnnots3D: function () { return []; },
  getColorConvertAction: function () { return null; },
  getDataObject: function () { return null; },
  getLinks: function (nPage) {
    var annotations = doc.getAnnots(nPage);
    var links = [];
    for (var index = 0; index < annotations.length; index++) {
      if (String(annotations[index].subtype).toLowerCase() === "link") {
        links.push(annotations[index]);
      }
    }
    return links;
  },
  getNthTemplate: function () { return null; },
  getOCGOrder: function () {
    var data = __requireOcgs("doc.getOCGOrder");
    if (data.length === 0) { return null; }
    var order = __ocg_order_edit !== null ? __ocg_order_edit : __ocg_order;
    if (order === null || order === undefined) {
      return __ocgObjects().slice();
    }
    return __resolveOcgOrderNode(order);
  },
  getPageTransition: function (nPage) {
    var page = nPage === undefined || nPage === null ? 0 : Math.floor(Number(nPage));
    if (!isFinite(page) || page < 0) { return null; }
    var list = __doc_meta.page_transitions;
    if (Array.isArray(list) && page < list.length) {
      return [Number(list[page][0]), String(list[page][1]), Number(list[page][2])];
    }
    return [-1, "Replace", 0];
  },
  removeDataObject: function (cName) {
    __recordEffect("removeDataObject", cName === undefined ? null : String(cName), null);
    return false;
  },
  removeIcon: function (cName) {
    var name = typeof cName === "string" ? cName : "";
    if (name.length === 0) { return false; }
    var index = __iconIndexByName(name);
    if (index < 0) { return false; }
    __doc_icons.splice(index, 1);
    __pushIconEdit(name, true, null, null);
    return true;
  },
  removeLinks: function (nPage) {
    if (__annotations === null || __annotations === undefined) {
      throw new Error("doc.removeLinks is not supported in this context: annotation data is unavailable");
    }
    var links = doc.getAnnots(nPage);
    var removed = 0;
    for (var index = links.length - 1; index >= 0; index--) {
      var annotation = links[index];
      if (String(annotation.subtype).toLowerCase() !== "link") { continue; }
      __dropAnnotation(annotation);
      removed++;
    }
    return removed;
  },
  removeRequirement: function () { __recordEffect("removeRequirement", null, null); return false; },
  removeScript: function (cName) {
    var name = cName === undefined || cName === null ? "" : String(cName);
    if (name === "") { return false; }
    for (var index = 0; index < __document_scripts.length; index++) {
      if (__document_scripts[index].name === name) {
        __document_scripts[index].script = "";
        __document_scripts[index].remove = true;
        return undefined;
      }
    }
    __document_scripts.push({ name: name, script: "", remove: true });
    return undefined;
  },
  removeTemplate: function () { __recordEffect("removeTemplate", null, null); return false; },
  removeThumbnails: function () { __recordEffect("removeThumbnails", null, null); return false; },
  removeWeblinks: function (nStart, nEnd) {
    if (__annotations === null || __annotations === undefined) {
      throw new Error("doc.removeWeblinks is not supported in this context: annotation data is unavailable");
    }
    var range = __webLinkRange(nStart, nEnd);
    if (range === null) { return 0; }
    var removed = 0;
    for (var index = __annotations.length - 1; index >= 0; index--) {
      var annotation = __annotations[index];
      if (annotation.page < range[0] || annotation.page > range[1]) { continue; }
      if (String(annotation.subtype).toLowerCase() !== "link") { continue; }
      if (!annotation.uri || String(annotation.uri) === "") { continue; }
      __dropAnnotation(annotation);
      removed++;
    }
    return removed;
  },
  scroll: function (nX, nY) {
    __recordEffect("scroll", nX === undefined ? null : String(nX), nY === undefined ? null : String(nY));
  },
  selectPageNthWord: function (nPage, nWord, bSelect) {
    __recordEffect("selectPageNthWord",
      nPage === undefined ? null : String(nPage),
      nWord === undefined ? null : String(nWord));
    return false;
  },
  setAction: function (cTrigger, cScript) {
    var key = String(cTrigger === undefined || cTrigger === null ? "" : cTrigger)
      .replace(/^\s+|\s+$/g, "").toLowerCase();
    var trigger = null;
    if (key === "willclose" || key === "wc") { trigger = "WillClose"; }
    else if (key === "willsave" || key === "ws") { trigger = "WillSave"; }
    else if (key === "didsave" || key === "ds") { trigger = "DidSave"; }
    else if (key === "willprint" || key === "wp") { trigger = "WillPrint"; }
    else if (key === "didprint" || key === "dp") { trigger = "DidPrint"; }
    if (trigger === null) { return false; }
    var script = cScript === undefined || cScript === null ? "" : String(cScript);
    __document_actions.push({
      trigger: trigger, script: script, remove: script.length === 0
    });
    return true;
  },
  setDataObjectContents: function (cName) {
    __recordEffect("setDataObjectContents", cName === undefined ? null : String(cName), null);
    return false;
  },
  setOCGOrder: function (oOrderArray) {
    __requireOcgs("doc.setOCGOrder");
    if (!Array.isArray(oOrderArray)) { return false; }
    var serialized = __serializeOcgOrderNode(oOrderArray);
    if (serialized === null) { return false; }
    __ocg_order_edit = serialized;
    return true;
  },
  setPageAction: function (nPage, cTrigger, cScript) {
    if (nPage && typeof nPage === "object") {
      var params = nPage;
      nPage = params.nPage;
      cTrigger = params.cTrigger;
      cScript = params.cScript;
    }
    var page = Math.floor(Number(nPage));
    if (!isFinite(page) || page < 0 || page >= __num_pages) { return false; }
    var trigger = String(cTrigger === undefined || cTrigger === null ? "" : cTrigger)
      .toLowerCase();
    if (trigger === "open" || trigger === "o") { trigger = "Open"; }
    else if (trigger === "close" || trigger === "c") { trigger = "Close"; }
    else { return false; }
    var script = cScript === undefined || cScript === null ? "" : String(cScript);
    var remove = script.length === 0;
    __page_edits.push({
      op: "page_action", page: page, trigger: trigger, script: script, remove: remove
    });
    return true;
  },
  setPageLabels: function (nPage, aLabel) {
    var page = nPage === undefined || nPage === null ? 0 : Math.floor(Number(nPage));
    if (!isFinite(page) || page < 0 || page >= __num_pages) { return false; }
    var base = [];
    for (var index = 0; index < __num_pages; index++) {
      base.push(__doc_meta.page_labels && __doc_meta.page_labels[index] !== undefined
        ? String(__doc_meta.page_labels[index]) : String(index + 1));
    }
    var defs = [];
    for (var keep = 0; keep < __page_label_defs.length; keep++) {
      if (__page_label_defs[keep].page < page) { defs.push(__page_label_defs[keep]); }
    }
    if (aLabel !== undefined && aLabel !== null) {
      if (!Array.isArray(aLabel) || aLabel.length < 2) { return false; }
      var style = String(aLabel[0]);
      var prefix = String(aLabel[1]);
      var start = aLabel[2] === undefined ? 1 : Math.floor(Number(aLabel[2]));
      if ((style !== "D" && style !== "R" && style !== "r" && style !== "A" && style !== "a") ||
          !isFinite(start) || start < 1) { return false; }
      defs.push({ page: page, style: style, prefix: prefix, start: start });
    }
    __page_label_defs = defs;
    var labels = [];
    for (var labelIndex = 0; labelIndex < __num_pages; labelIndex++) {
      var def = null;
      for (var defIndex = 0; defIndex < defs.length; defIndex++) {
        if (defs[defIndex].page <= labelIndex) { def = defs[defIndex]; }
      }
      labels.push(def === null ? base[labelIndex]
        : __pageLabelValue(def.style, def.prefix, def.start + (labelIndex - def.page)));
    }
    __page_edits.push({ op: "labels", labels: labels });
    __doc_meta.page_labels = labels.slice();
    return true;
  },
  setPageTabOrder: function (nPage, cOrder) {
    var page = Math.floor(Number(nPage));
    if (!isFinite(page) || page < 0 || page >= __num_pages) { return false; }
    var order = String(cOrder === undefined || cOrder === null ? "" : cOrder).toLowerCase();
    if (order === "row" || order === "rows") { order = "R"; }
    else if (order === "column" || order === "columns") { order = "C"; }
    else if (order === "structure") { order = "S"; }
    else { return false; }
    __page_edits.push({ op: "tab_order", page: page, order: order });
    return true;
  },
  setPageRotations: function (nStart, nEnd, nRotation) {
    if (nStart && typeof nStart === "object") {
      var params = nStart;
      nStart = params.nStart;
      nEnd = params.nEnd;
      nRotation = params.nRot !== undefined ? params.nRot : params.rotation;
    }
    var start = Math.floor(Number(nStart));
    var end = Math.floor(Number(nEnd));
    var rotation = Number(nRotation);
    if (!isFinite(start) || !isFinite(end) || !isFinite(rotation) ||
        Math.floor(rotation) !== rotation || rotation % 90 !== 0 ||
        start < 0 || end < start || end >= __num_pages) {
      return false;
    }
    var normalized = ((rotation % 360) + 360) % 360;
    __page_edits.push({ op: "rotate", start: start, end: end, rotation: normalized });
    var rotations = __doc_meta.page_rotations;
    if (!Array.isArray(rotations)) {
      rotations = [];
      __doc_meta.page_rotations = rotations;
    }
    while (rotations.length < __num_pages) { rotations.push(0); }
    for (var page = start; page <= end; page++) {
      rotations[page] = normalized;
    }
    return true;
  },
  setPageTransitions: function (nStart, nEnd, aTrans) {
    if (nStart && typeof nStart === "object") {
      var params = nStart;
      aTrans = params.aTrans;
      nEnd = params.nEnd;
      nStart = params.nStart;
    }
    var start;
    var end;
    if (nStart === undefined && nEnd === undefined) {
      start = 0;
      end = __num_pages - 1;
    } else if (nStart === undefined) {
      start = 0;
      end = Math.floor(Number(nEnd));
    } else if (nEnd === undefined) {
      start = Math.floor(Number(nStart));
      end = start;
    } else {
      start = Math.floor(Number(nStart));
      end = Math.floor(Number(nEnd));
    }
    if (!isFinite(start) || !isFinite(end) || start < 0 || end < start ||
        start >= __num_pages || end >= __num_pages) {
      return false;
    }
    var remove = aTrans === undefined || aTrans === null;
    var duration = -1;
    var transition = "Replace";
    var transDuration = 0;
    if (!remove) {
      if (!Array.isArray(aTrans) || aTrans.length < 3) { return false; }
      duration = Number(aTrans[0]);
      transition = String(aTrans[1]);
      transDuration = Number(aTrans[2]);
      if (!isFinite(duration) || !isFinite(transDuration) || transDuration < 0 ||
          app.fs.transitions.indexOf(transition) < 0) {
        return false;
      }
    }
    var list = [];
    for (var index = 0; index < __num_pages; index++) {
      var current = __doc_meta.page_transitions && __doc_meta.page_transitions[index];
      list.push(current
        ? [Number(current[0]), String(current[1]), Number(current[2])]
        : [-1, "Replace", 0]);
    }
    for (var page = start; page <= end; page++) {
      list[page] = [duration, transition, transDuration];
    }
    __doc_meta.page_transitions = list;
    __page_edits.push({
      op: "transitions",
      start: start,
      end: end,
      remove: remove,
      duration: duration,
      transition: transition,
      trans_duration: transDuration
    });
    return true;
  },
  spawnPageFromTemplate: function () {
    __recordEffect("spawnPageFromTemplate", null, null);
    return null;
  },
  syncAnnotScan: function () {},
  dirty: false,
  calculate: true,
  delay: false
};
Object.defineProperty(doc, "dirty", {
  enumerable: true,
  get: function () { return __doc_dirty; },
  set: function (value) { __doc_dirty = !!value; }
});
Object.defineProperty(doc, "pageNum", {
  enumerable: true,
  get: function () { return __current_page; },
  set: function (value) {
    var page = Number(value);
    if (!isFinite(page) || Math.floor(page) !== page || page < 0 || page >= __num_pages) {
      throw new Error("Invalid page number for doc.pageNum");
    }
    __current_page = page;
    __recordEffect("pageNum", String(page), null);
  }
});
Object.defineProperty(doc, "calculate", {
  enumerable: true,
  get: function () { return typeof __doc_calculate === "undefined" ? true : __doc_calculate; },
  set: function (value) { __doc_calculate = !!value; }
});
Object.defineProperty(doc, "icons", {
  enumerable: true,
  get: function () {
    if (__doc_icons.length === 0) { return null; }
    var icons = [];
    for (var index = 0; index < __doc_icons.length; index++) {
      icons.push(__iconPublic(__doc_icons[index]));
    }
    return icons;
  },
  set: function () { throw new Error("doc.icons is read-only"); }
});
Object.defineProperty(app, "activeDocs", {
  enumerable: true,
  get: function () { return [doc]; },
  set: function () { throw new Error("app.activeDocs is read-only"); }
});
Object.defineProperty(app, "calculate", {
  enumerable: true,
  get: function () { return doc.calculate; },
  set: function (value) { doc.calculate = value; }
});
var __doc_unsupported = [];
for (var __unsupportedIndex = 0; __unsupportedIndex < __doc_unsupported.length; __unsupportedIndex++) {
  doc[__doc_unsupported[__unsupportedIndex]] = __unsupported("doc." + __doc_unsupported[__unsupportedIndex]);
}
var util = {
  MILLISECONDS_IN_DAY: 86400000,
  MILLISECONDS_IN_WEEK: 604800000,
  printd: null,
  printx: null,
  scand: null,
  printf: null,
  iconStreamFromIcon: function (oIcon) {
    if (oIcon === null || oIcon === undefined) { return null; }
    if (typeof oIcon === "string") {
      var artwork = __parseIconArtwork(oIcon);
      return artwork === null ? null : { data: oIcon, format: artwork.format || "" };
    }
    return oIcon;
  },
  spansToXML: function (spans) {
    if (spans === null || spans === undefined) { return ""; }
    if (typeof spans === "string") { return spans; }
    if (!Array.isArray(spans)) { return String(spans); }
    var out = [];
    for (var index = 0; index < spans.length; index++) {
      var span = spans[index];
      if (span === null || span === undefined) { continue; }
      if (typeof span === "string") { out.push(span); continue; }
      if (typeof span.text === "string") { out.push(span.text); }
    }
    return out.join("");
  },
  xmlToSpans: function (xml) {
    return xml === null || xml === undefined ? [] : [{ text: String(xml) }];
  },
  stringFromStream: function (stream) {
    if (stream === null || stream === undefined) { return ""; }
    if (typeof stream === "string") { return stream; }
    var bytes = stream;
    if (stream && typeof stream === "object") {
      bytes = stream.bytes !== undefined ? stream.bytes : (stream.data !== undefined ? stream.data : stream);
    }
    if (typeof bytes === "string") { return bytes; }
    if (bytes && typeof bytes.length === "number") {
      var out = "";
      for (var index = 0; index < bytes.length; index++) {
        var value = Number(bytes[index]);
        if (!isFinite(value)) { continue; }
        out += String.fromCharCode(value & 0xff);
      }
      return out;
    }
    return String(bytes);
  }
};
function __validColorSpace(space) {
  return space === "T" || space === "G" || space === "RGB" || space === "CMYK";
}
function __validColor(colorArray) {
  if (!Array.isArray(colorArray) || colorArray.length === 0) { return false; }
  var space = colorArray[0];
  if (!__validColorSpace(space)) { return false; }
  var expected = { T: 1, G: 2, RGB: 4, CMYK: 5 }[space];
  if (colorArray.length !== expected) { return false; }
  for (var index = 1; index < colorArray.length; index++) {
    if (typeof colorArray[index] !== "number" || colorArray[index] < 0 || colorArray[index] > 1) {
      return false;
    }
  }
  return true;
}
function __correctColor(colorArray) {
  return __validColor(colorArray) ? colorArray.slice() : ["G", 0];
}
function __colorConvert(colorArray, target) {
  if (!__validColorSpace(target)) { return ["G", 0]; }
  if (target === "T") { return ["T"]; }
  var source = __correctColor(colorArray);
  var space = source[0];
  if (space === target) { return source; }
  if (space === "T") { source = ["G", 0]; space = "G"; }
  var values = source.slice(1);
  var r, g, b, gray, c, m, y, k;
  if (space === "G") {
    gray = values[0];
    if (target === "G") { return ["G", gray]; }
    if (target === "RGB") { return ["RGB", gray, gray, gray]; }
    if (target === "CMYK") { return ["CMYK", 0, 0, 0, 1 - gray]; }
  } else if (space === "RGB") {
    r = values[0]; g = values[1]; b = values[2];
    if (target === "G") { return ["G", 0.3 * r + 0.59 * g + 0.11 * b]; }
    if (target === "CMYK") {
      c = 1 - r; m = 1 - g; y = 1 - b; k = Math.min(c, m, y);
      return ["CMYK", c, m, y, k];
    }
  } else if (space === "CMYK") {
    c = values[0]; m = values[1]; y = values[2]; k = values[3];
    if (target === "G") {
      return ["G", 1 - Math.min(1, 0.3 * c + 0.59 * m + 0.11 * y + k)];
    }
    if (target === "RGB") {
      return [
        "RGB",
        1 - Math.min(1, c + k),
        1 - Math.min(1, m + k),
        1 - Math.min(1, y + k)
      ];
    }
  }
  return ["G", 0];
}
function __colorEqual(first, second) {
  var left = __correctColor(first);
  var right = __correctColor(second);
  if (left[0] === "T" || right[0] === "T") {
    return left[0] === "T" && right[0] === "T";
  }
  if (left[0] !== right[0]) { right = __colorConvert(right, left[0]); }
  for (var index = 1; index < left.length; index++) {
    if (left[index] !== right[index]) { return false; }
  }
  return true;
}
function ColorConvert(colorArray, cColorSpace) { return __colorConvert(colorArray, cColorSpace); }
function ColorEqual(first, second) { return __colorEqual(first, second); }
var color = {
  transparent: ["T"],
  black: ["G", 0],
  white: ["G", 1],
  red: ["RGB", 1, 0, 0],
  green: ["RGB", 0, 1, 0],
  blue: ["RGB", 0, 0, 1],
  cyan: ["CMYK", 1, 0, 0, 0],
  magenta: ["CMYK", 0, 1, 0, 0],
  yellow: ["CMYK", 0, 0, 1, 0],
  dkGray: ["G", 0.25],
  darkGray: ["G", 0.25],
  gray: ["G", 0.5],
  ltGray: ["G", 0.75],
  lightGray: ["G", 0.75],
  convert: function (colorArray, cColorSpace) { return __colorConvert(colorArray, cColorSpace); },
  equal: function (first, second) { return __colorEqual(first, second); }
};
if (typeof console === "undefined") {
  var console = {
    println: function () {},
    show: function () {},
    clear: function () {}
  };
}
var __global_scope = (typeof globalThis !== "undefined") ? globalThis : this;
if (__global_scope) {
  var __doc_property_names = Object.getOwnPropertyNames(doc);
  for (var __doc_index = 0; __doc_index < __doc_property_names.length; __doc_index++) {
    var __doc_name = __doc_property_names[__doc_index];
    if (__doc_name === "constructor" || __doc_name === "doc") { continue; }
    var __descriptor = Object.getOwnPropertyDescriptor(doc, __doc_name);
    if (!__descriptor) { continue; }
    try {
      if (__descriptor.get || __descriptor.set) {
        Object.defineProperty(__global_scope, __doc_name, {
          enumerable: false,
          configurable: true,
          get: function (name) { return function () { return doc[name]; }; }(__doc_name),
          set: function (name) { return function (value) { doc[name] = value; }; }(__doc_name)
        });
      } else if (typeof __descriptor.value === "function") {
        Object.defineProperty(__global_scope, __doc_name, {
          enumerable: false,
          configurable: true,
          writable: true,
          value: function (name) {
            return function () { return doc[name].apply(doc, arguments); };
          }(__doc_name)
        });
      } else {
        Object.defineProperty(__global_scope, __doc_name, {
          enumerable: false,
          configurable: true,
          writable: true,
          value: __descriptor.value
        });
      }
    } catch (error) {}
  }
}
var __months = [
  "January", "February", "March", "April", "May", "June",
  "July", "August", "September", "October", "November", "December"
];
var __days = [
  "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"
];
function __pad2(value) { return value < 10 ? "0" + value : String(value); }
function printd(cFormat, oDate) {
  switch (cFormat) {
    case 0: return printd("D:yyyymmddHHMMss", oDate);
    case 1: return printd("yyyy.mm.dd HH:MM:ss", oDate);
    case 2: return printd("m/d/yy h:MM:ss tt", oDate);
  }
  if (!oDate) { oDate = new Date(); }
  var handlers = {
    mmmm: function (data) { return __months[data.month]; },
    mmm: function (data) { return __months[data.month].substring(0, 3); },
    mm: function (data) { return __pad2(data.month + 1); },
    m: function (data) { return String(data.month + 1); },
    dddd: function (data) { return __days[data.dayOfWeek]; },
    ddd: function (data) { return __days[data.dayOfWeek].substring(0, 3); },
    dd: function (data) { return __pad2(data.day); },
    d: function (data) { return String(data.day); },
    yyyy: function (data) { var text = String(data.year); while (text.length < 4) { text = "0" + text; } return text; },
    yy: function (data) { return __pad2(((data.year % 100) + 100) % 100); },
    HH: function (data) { return __pad2(data.hours); },
    H: function (data) { return String(data.hours); },
    hh: function (data) { return __pad2(1 + ((data.hours + 11) % 12)); },
    h: function (data) { return String(1 + ((data.hours + 11) % 12)); },
    MM: function (data) { return __pad2(data.minutes); },
    M: function (data) { return String(data.minutes); },
    ss: function (data) { return __pad2(data.seconds); },
    s: function (data) { return String(data.seconds); },
    tt: function (data) { return data.hours < 12 ? "am" : "pm"; },
    t: function (data) { return data.hours < 12 ? "a" : "p"; }
  };
  var data = {
    year: oDate.getFullYear(),
    month: oDate.getMonth(),
    day: oDate.getDate(),
    dayOfWeek: oDate.getDay(),
    hours: oDate.getHours(),
    minutes: oDate.getMinutes(),
    seconds: oDate.getSeconds()
  };
  var patterns = /(mmmm|mmm|mm|m|dddd|ddd|dd|d|yyyy|yy|HH|H|hh|h|MM|M|ss|s|tt|t|\\.)/g;
  return String(cFormat).replace(patterns, function (_, pattern) {
    if (Object.prototype.hasOwnProperty.call(handlers, pattern)) {
      return handlers[pattern](data);
    }
    return pattern.charAt(1);
  });
}
function printx(cFormat, cSource) {
  cSource = cSource === null || cSource === undefined ? "" : String(cSource);
  var handlers = [
    function (x) { return x; },
    function (x) { return x.toUpperCase(); },
    function (x) { return x.toLowerCase(); }
  ];
  var buf = [];
  var index = 0;
  var length = cSource.length;
  var currCase = handlers[0];
  var escaped = false;
  cFormat = String(cFormat);
  for (var position = 0; position < cFormat.length; position++) {
    var command = cFormat.charAt(position);
    if (escaped) { buf.push(command); escaped = false; continue; }
    if (index >= length) { break; }
    if (command === "?") {
      buf.push(currCase(cSource.charAt(index++)));
    } else if (command === "X") {
      while (index < length) {
        var char = cSource.charAt(index++);
        if ((char >= "a" && char <= "z") || (char >= "A" && char <= "Z") ||
            (char >= "0" && char <= "9")) {
          buf.push(currCase(char));
          break;
        }
      }
    } else if (command === "A") {
      while (index < length) {
        var char = cSource.charAt(index++);
        if ((char >= "a" && char <= "z") || (char >= "A" && char <= "Z")) {
          buf.push(currCase(char));
          break;
        }
      }
    } else if (command === "9") {
      while (index < length) {
        var char = cSource.charAt(index++);
        if (char >= "0" && char <= "9") { buf.push(char); break; }
      }
    } else if (command === "*") {
      while (index < length) { buf.push(currCase(cSource.charAt(index++))); }
    } else if (command === "\\") {
      escaped = true;
    } else if (command === ">") {
      currCase = handlers[1];
    } else if (command === "<") {
      currCase = handlers[2];
    } else if (command === "=") {
      currCase = handlers[0];
    } else {
      buf.push(command);
    }
  }
  return buf.join("");
}
function __tryToGuessDate(cFormat, cDate) {
  var kinds = [];
  var pattern = /(d+)|(m+)|(y+)|(H+)|(M+)|(s+)/g;
  var match;
  while ((match = pattern.exec(String(cFormat))) !== null) {
    if (match[1]) { kinds.push("d"); }
    else if (match[2]) { kinds.push("m"); }
    else if (match[3]) { kinds.push("y"); }
    else if (match[4]) { kinds.push("H"); }
    else if (match[5]) { kinds.push("M"); }
    else if (match[6]) { kinds.push("s"); }
  }
  var data = {
    year: new Date().getFullYear(),
    month: 0,
    day: 1,
    hours: 12,
    minutes: 0,
    seconds: 0
  };
  var numbers = String(cDate).match(/\d+/g);
  if (!numbers) { return null; }
  var count = Math.min(numbers.length, kinds.length);
  for (var index = 0; index < count; index++) {
    var n = parseInt(numbers[index], 10);
    var kind = kinds[index];
    if (kind === "d") {
      if (n < 1 || n > 31) { return null; }
      data.day = n;
    } else if (kind === "m") {
      if (n < 1 || n > 12) { return null; }
      data.month = n - 1;
    } else if (kind === "y") {
      if (n < 50) { n += 2000; }
      else if (n < 100) { n += 1900; }
      data.year = n;
    } else if (kind === "H") {
      if (n < 0 || n > 23) { return null; }
      data.hours = n;
    } else if (kind === "M") {
      if (n < 0 || n > 59) { return null; }
      data.minutes = n;
    } else if (kind === "s") {
      if (n < 0 || n > 59) { return null; }
      data.seconds = n;
    }
  }
  if (count === 0) { return null; }
  return new Date(data.year, data.month, data.day, data.hours, data.minutes, data.seconds);
}
function scand(cFormat, cDate) {
  if (typeof cDate !== "string") { return new Date(cDate); }
  if (cDate === "") { return new Date(); }
  switch (cFormat) {
    case 0: return scand("D:yyyymmddHHMMss", cDate);
    case 1: return scand("yyyy.mm.dd HH:MM:ss", cDate);
    case 2: return scand("m/d/yy h:MM:ss tt", cDate);
  }
  var handler = {
    mmmm: { pattern: "(" + __months.join("|") + ")", run: function (value, data) { data.month = __months.indexOf(value); } },
    mmm: { pattern: "(" + __months.map(function (m) { return m.substring(0, 3); }).join("|") + ")", run: function (value, data) { for (var i = 0; i < __months.length; i++) { if (__months[i].substring(0, 3) === value) { data.month = i; return; } } } },
    mm: { pattern: "(\\d{2})", run: function (value, data) { data.month = parseInt(value, 10) - 1; } },
    m: { pattern: "(\\d{1,2})", run: function (value, data) { data.month = parseInt(value, 10) - 1; } },
    dddd: { pattern: "(" + __days.join("|") + ")", run: function (value, data) { data.day = __days.indexOf(value); } },
    ddd: { pattern: "(" + __days.map(function (d) { return d.substring(0, 3); }).join("|") + ")", run: function (value, data) { for (var i = 0; i < __days.length; i++) { if (__days[i].substring(0, 3) === value) { data.day = i; return; } } } },
    dd: { pattern: "(\\d{2})", run: function (value, data) { data.day = parseInt(value, 10); } },
    d: { pattern: "(\\d{1,2})", run: function (value, data) { data.day = parseInt(value, 10); } },
    yyyy: { pattern: "(\\d{4})", run: function (value, data) { data.year = parseInt(value, 10); } },
    yy: { pattern: "(\\d{2})", run: function (value, data) { data.year = 2000 + parseInt(value, 10); } },
    HH: { pattern: "(\\d{2})", run: function (value, data) { data.hours = parseInt(value, 10); } },
    H: { pattern: "(\\d{1,2})", run: function (value, data) { data.hours = parseInt(value, 10); } },
    hh: { pattern: "(\\d{2})", run: function (value, data) { data.hours = parseInt(value, 10); } },
    h: { pattern: "(\\d{1,2})", run: function (value, data) { data.hours = parseInt(value, 10); } },
    MM: { pattern: "(\\d{2})", run: function (value, data) { data.minutes = parseInt(value, 10); } },
    M: { pattern: "(\\d{1,2})", run: function (value, data) { data.minutes = parseInt(value, 10); } },
    ss: { pattern: "(\\d{2})", run: function (value, data) { data.seconds = parseInt(value, 10); } },
    s: { pattern: "(\\d{1,2})", run: function (value, data) { data.seconds = parseInt(value, 10); } },
    tt: { pattern: "([aApP][mM])", run: function (value, data) { var c = value.charAt(0); data.am = c === "a" || c === "A"; } },
    t: { pattern: "([aApP])", run: function (value, data) { data.am = value === "a" || value === "A"; } }
  };
  var escaped = String(cFormat).replace(/[.*+\-?^${}()|[\]\\]/g, "\\$&");
  var patterns = /(mmmm|mmm|mm|m|dddd|ddd|dd|d|yyyy|yy|HH|H|hh|h|MM|M|ss|s|tt|t)/g;
  var actions = [];
  var re = escaped.replace(patterns, function (_, token) {
    actions.push(handler[token].run);
    return handler[token].pattern;
  });
  var matches = new RegExp("^" + re + "$").exec(cDate);
  if (!matches || matches.length !== actions.length + 1) {
    return __tryToGuessDate(cFormat, cDate);
  }
  var data = { year: 2000, month: 0, day: 1, hours: 0, minutes: 0, seconds: 0, am: null };
  for (var index = 0; index < actions.length; index++) {
    actions[index](matches[index + 1], data);
  }
  if (data.am !== null) {
    data.hours = (data.hours % 12) + (data.am ? 0 : 12);
  }
  return new Date(data.year, data.month, data.day, data.hours, data.minutes, data.seconds);
}
function printf() {
  if (arguments.length === 0) { throw new Error("Invalid number of params in printf"); }
  if (typeof arguments[0] !== "string") { throw new TypeError("First argument of printf must be a string"); }
  var args = arguments;
  var argIndex = 1;
  var pattern = /%(,[0-4])?([+ 0#]+)?(\d+)?(\.\d+)?(.)/g;
  return args[0].replace(pattern, function (match, decSep, flags, width, precision, conv) {
    if (conv !== "d" && conv !== "f" && conv !== "s" && conv !== "x") { return match; }
    if (argIndex >= args.length) { throw new Error("Not enough arguments in printf"); }
    var arg = args[argIndex++];
    if (conv === "s") { return String(arg); }
    var plus = flags && flags.indexOf("+") !== -1;
    var space = flags && flags.indexOf(" ") !== -1;
    var zero = flags && flags.indexOf("0") !== -1;
    var hash = flags && flags.indexOf("#") !== -1;
    var nWidth = width ? parseInt(width, 10) : undefined;
    var intPart = Math.trunc(arg);
    if (conv === "x") {
      var hex = Math.abs(intPart).toString(16).toUpperCase();
      if (nWidth !== undefined) {
        while (hex.length < nWidth) { hex = (zero ? "0" : " ") + hex; }
      }
      if (hash) { hex = "0x" + hex; }
      return hex;
    }
    var nPrecision = precision ? parseInt(precision.substring(1), 10) : undefined;
    var style = decSep ? parseInt(decSep.substring(1), 10) : 0;
    var separators = [[",", "."], ["", "."], [".", ","], ["", ","], ["'", "."]][style];
    var thousandSep = separators[0];
    var decimalSep = separators[1];
    var decPart = "";
    if (conv === "f") {
      decPart = nPrecision !== undefined
        ? Math.abs(arg - intPart).toFixed(nPrecision)
        : Math.abs(arg - intPart).toString();
      if (decPart.length > 2) {
        if (/^1\.0+$/.test(decPart)) {
          intPart += Math.sign(arg);
          decPart = decimalSep + decPart.split(".")[1];
        } else {
          decPart = decimalSep + decPart.substring(2);
        }
      } else {
        if (decPart === "1") { intPart += Math.sign(arg); }
        decPart = hash ? "." : "";
      }
    }
    var sign = "";
    if (intPart < 0 || (conv === "f" && arg < 0)) {
      sign = "-";
      intPart = -intPart;
    } else if (plus) {
      sign = "+";
    } else if (space) {
      sign = " ";
    }
    if (thousandSep && intPart >= 1000) {
      var buf = [];
      while (true) {
        var part = String(intPart % 1000);
        while (part.length < 3) { part = "0" + part; }
        buf.push(part);
        intPart = Math.trunc(intPart / 1000);
        if (intPart < 1000) { buf.push(String(intPart)); break; }
      }
      intPart = buf.reverse().join(thousandSep);
    } else {
      intPart = String(intPart);
    }
    var text = intPart + decPart;
    if (nWidth !== undefined) {
      while (text.length < nWidth - sign.length) { text = (zero ? "0" : " ") + text; }
    }
    return sign + text;
  });
}
util.printd = printd;
util.printx = printx;
util.scand = scand;
util.printf = printf;
var DateFormats = [
  "m/d", "m/d/yy", "mm/dd/yy", "mm/yy", "d-mmm", "d-mmm-yy", "dd-mmm-yy",
  "yy-mm-dd", "mmm-yy", "mmmm-yy", "mmm d, yyyy", "mmmm d, yyyy",
  "m/d/yy h:MM tt", "m/d/yy HH:MM"
];
var TimeFormats = ["HH:MM", "h:MM tt", "HH:MM:ss", "h:MM:ss tt"];
function __parseDateWithFormat(cFormat, value) {
  var date = null;
  try { date = scand(cFormat, value); } catch (error) {}
  if (date && !isNaN(date.getTime())) { return date; }
  var parsed = Date.parse(value);
  return isNaN(parsed) ? null : new Date(parsed);
}
function AFParseDateEx(cString, cOrder) {
  return __parseDateWithFormat(cOrder, cString);
}
function AFExtractNums(str) {
  if (typeof str === "number") { return [str]; }
  if (!str || typeof str !== "string") { return null; }
  var first = str.charAt(0);
  if (first === "." || first === ",") { str = "0" + str; }
  var numbers = str.match(/(\d+)/g);
  return !numbers || numbers.length === 0 ? null : numbers;
}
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
    var array = field.getArray();
    if (!array || array.length === 0) { array = [field]; }
    for (var childIndex = 0; childIndex < array.length; childIndex++) {
      var child = array[childIndex];
      if (!child || child.kind === "pushbutton") { continue; }
      var number = AFMakeNumber(child.value);
      values.push(number === null ? 0 : number);
    }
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
    if (event.willCommit) {
      var target = event.target && event.target.name ? " [ " + event.target.name + " ]" : "";
      app.alert("The value entered does not match the format of the field" + target);
    }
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
  var formatStr;
  switch (psf) {
    case 0: formatStr = "99999"; break;
    case 1: formatStr = "99999-9999"; break;
    case 2:
      formatStr = util.printx("9999999999", event.value).length >= 10
        ? "(999) 999-9999"
        : "999-9999";
      break;
    case 3: formatStr = "999-99-9999"; break;
    default: throw new Error("Invalid psf in AFSpecial_Format");
  }
  event.value = util.printx(formatStr, event.value);
}
function __afSpecialKeystrokeHelper(cMask, value, warn) {
  if (!cMask) { return; }
  if (!value) { value = AFMergeChange(event); }
  if (!value) { return; }
  var checkers = {
    "9": function (char) { return char >= "0" && char <= "9"; },
    "A": function (char) {
      return (char >= "a" && char <= "z") || (char >= "A" && char <= "Z");
    },
    "O": function (char) {
      return (char >= "a" && char <= "z") ||
        (char >= "A" && char <= "Z") ||
        (char >= "0" && char <= "9");
    },
    "X": function () { return true; }
  };
  function valid(valueText, maskText) {
    for (var i = 0, ii = valueText.length; i < ii; i++) {
      var mask = maskText.charAt(i);
      var char = valueText.charAt(i);
      var checker = checkers[mask];
      if (checker) {
        if (!checker(char)) { return false; }
      } else if (mask !== char) {
        return false;
      }
    }
    return true;
  }
  var err = "The value entered does not match the format of the field = \"" + cMask + "\"";
  if (value.length > cMask.length) {
    if (warn) { app.alert(err); }
    event.rc = false;
    return;
  }
  if (event.willCommit) {
    if (value.length < cMask.length) {
      if (warn) { app.alert(err); }
      event.rc = false;
      return;
    }
    if (!valid(value, cMask)) {
      if (warn) { app.alert(err); }
      event.rc = false;
      return;
    }
    event.value += cMask.substring(value.length);
    return;
  }
  if (value.length < cMask.length) { cMask = cMask.substring(0, value.length); }
  if (!valid(value, cMask)) {
    if (warn) { app.alert(err); }
    event.rc = false;
  }
}
function AFSpecial_KeystrokeEx(cMask) {
  var simplified = String(cMask).replace(/[^9AOX]/g, "");
  __afSpecialKeystrokeHelper(simplified, null, false);
  if (event.rc) { return; }
  event.rc = true;
  __afSpecialKeystrokeHelper(cMask, null, true);
}
function AFSpecial_Keystroke(psf) {
  psf = AFMakeNumber(psf);
  var value = AFMergeChange(event);
  var formatStr;
  var secondFormatStr;
  switch (psf) {
    case 0: formatStr = "99999"; break;
    case 1: formatStr = "99999-9999"; break;
    case 2: formatStr = "999-9999"; secondFormatStr = "(999) 999-9999"; break;
    case 3: formatStr = "999-99-9999"; break;
    default: throw new Error("Invalid psf in AFSpecial_Keystroke");
  }
  var formats = secondFormatStr ? [formatStr, secondFormatStr] : [formatStr];
  for (var index = 0; index < formats.length; index++) {
    __afSpecialKeystrokeHelper(formats[index], value, false);
    if (event.rc) { return; }
    event.rc = true;
  }
  value = String(value).replace(/[-()\s]+/g, "");
  for (var index = 0; index < formats.length; index++) {
    __afSpecialKeystrokeHelper(formats[index].replace(/[-()\s]+/g, ""), value, false);
    if (event.rc) { return; }
    event.rc = true;
  }
  var digits = value.match(/\d/g) || [];
  AFSpecial_KeystrokeEx(digits.length > 7 && secondFormatStr ? secondFormatStr : formatStr);
}
function AFDate_FormatEx(cFormat) {
  var value = event.value;
  if (!value) { return; }
  var date = __parseDateWithFormat(cFormat, value);
  if (date !== null) { event.value = util.printd(cFormat, date); }
}
function AFDate_Format(pdf) {
  AFDate_FormatEx(DateFormats[pdf] !== undefined ? DateFormats[pdf] : pdf);
}
function AFDate_KeystrokeEx(cFormat) {
  if (!event.willCommit) { return; }
  var value = AFMergeChange(event);
  if (!value) { return; }
  if (__parseDateWithFormat(cFormat, value) === null) {
    var target = event.target && event.target.name ? " [ " + event.target.name + " ]" : "";
    app.alert("Invalid date / time: please ensure that the date / time exists. Field" + target + " should match format " + cFormat);
    event.rc = false;
  }
}
function AFDate_Keystroke(pdf) {
  if (pdf >= 0 && pdf < DateFormats.length) {
    AFDate_KeystrokeEx(DateFormats[pdf]);
  }
}
function AFTime_FormatEx(cFormat) { AFDate_FormatEx(cFormat); }
function AFTime_Format(pdf) {
  AFDate_FormatEx(TimeFormats[pdf] !== undefined ? TimeFormats[pdf] : pdf);
}
function AFTime_KeystrokeEx(cFormat) { AFDate_KeystrokeEx(cFormat); }
function AFTime_Keystroke(pdf) {
  if (pdf >= 0 && pdf < TimeFormats.length) {
    AFDate_KeystrokeEx(TimeFormats[pdf]);
  }
}
function eMailValidate(str) {
  return /^[\w.!#$%&'*+/=?^`{|}~-]+@[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)*$/.test(String(str));
}
function AFExactMatch(rePatterns, str) {
  if (rePatterns instanceof RegExp) {
    var match = String(str).match(rePatterns);
    return match !== null && match[0] === str;
  }
  for (var index = 0; index < rePatterns.length; index++) {
    var match = String(str).match(rePatterns[index]);
    if (match !== null && match[0] === str) { return index + 1; }
  }
  return 0;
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
  var mutations = [];
  for (var mutationName in __mutations) {
    if (!Object.prototype.hasOwnProperty.call(__mutations, mutationName)) { continue; }
    var mutation = __mutations[mutationName];
    mutation.name = mutationName;
    mutations.push(mutation);
  }
  var result = event.value;
  if (result === undefined) { result = null; }
  return "TJS1:" + JSON.stringify({
    rc: event.rc !== false,
    value: result,
    updates: updates,
    alerts: __alerts,
    effects: __effects,
    calculateNow: !!__calculate_now,
    mutations: mutations,
    ocg_mutations: __ocg_mutations,
    info_edits: __info_edits,
    page_box_edits: __page_box_edits,
    page_edits: __page_edits,
    annotation_edits: __annotation_edits,
    document_actions: __document_actions,
    document_scripts: __document_scripts,
    ocg_order: __ocg_order_edit,
    watermarks: __watermarks,
    image_watermarks: __image_watermarks,
    icon_edits: __icon_edits
  });
}
"##;
