//! Prepare a form ▸ copy an existing field into new, independently named fields. Two ways:
//!
//! - [`copy_field_to`] (and [`copy_field_as`]): new fields with the same type, flags, look, options
//!   and actions as `source`, at other places, each with a name of its own (Acrobat's "Create
//!   Multiple Copies" makes a grid of these; the grid is laid out by the engine). The value is not
//!   copied, a check box starts off (keeping its on state) and a signature field unsigned. A field
//!   with several widgets is copied from its first widget.
//! - [`paste_field`] (copy and paste, #1571): a new field made of some or all of a field's widgets,
//!   value included.
//!
//! A copy is a field in its own right, not another widget of the same field (that is
//! [`duplicate_field`](super::duplicate_field)).

use std::collections::{HashMap, HashSet};

use super::lifecycle::WIDGET_KEYS;
use super::look::{redraw_field, redraw_fields};
use super::tree::{self, add_to_fields, add_to_page, clash, ensure_form, free_name, inherited, name_parts, top_names};
use super::{Dict, Document, Field, FieldKind, FormError, MIN_FIELD_SIDE, ObjRef, Object, PdfString, Widget, fields, invalid, page_refs};

/// Keys that belong to the source's place, value or identity, not to a copy of it. The appearance
/// of everything but a check box is drawn again for the copy; a check box keeps its own so its on
/// state keeps its name.
const NOT_COPIED: [&[u8]; 12] = [b"Parent", b"Kids", b"T", b"V", b"I", b"P", b"Rect", b"StructParent", b"AP", b"AS", b"RV", b"NM"];
/// Also the last-modified date, which is the copy's own.
const ALSO_NOT_COPIED: [&[u8]; 1] = [b"M"];

/// Where one copy goes and what it is called.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldCopy {
    /// The page, 0-based.
    pub page: usize,
    /// The box, in user space.
    pub rect: [f64; 4],
    /// The full name of the new field.
    pub name: String,
}

/// Add a field on `page` (0-based) in `rect` (user space) that has the same type, flags, look,
/// options and actions as the field `source`, under the full name `name`. Returns the name. See
/// [`copy_field_to`].
///
/// # Errors
/// As [`copy_field_to`].
pub fn copy_field_as(doc: &mut Document, source: &str, page: usize, rect: [f64; 4], name: &str) -> Result<String, FormError> {
    let mut made = copy_field_to(doc, source, &[FieldCopy { page, rect, name: name.to_owned() }])?;
    made.pop().ok_or_else(|| FormError::Invalid("nothing was copied".into()))
}

/// Add every copy of `copies` of the field `source`, reading the form once for all of them. The
/// copies are worked out and checked before anything is written, so a refusal changes nothing.
/// Returns their names, trimmed, in order.
///
/// # Errors
/// [`FormError::NoSuchField`] when there is no field `source`; [`FormError::Invalid`] for a radio
/// button (it belongs to its group), a field with no widget, a box under [`MIN_FIELD_SIDE`], a
/// page that does not exist, or a name that is empty, has an empty part, or is, or sits inside, a
/// field's or another copy's.
pub fn copy_field_to(doc: &mut Document, source: &str, copies: &[FieldCopy]) -> Result<Vec<String>, FormError> {
    let existing = fields(doc);
    let f = existing.iter().find(|f| f.name == source).ok_or_else(|| FormError::NoSuchField(source.into()))?;
    if f.kind == FieldKind::Radio {
        return invalid("a radio button belongs to its group: add another button to the group instead of copying it");
    }
    let model = f.widgets.first().ok_or_else(|| FormError::Invalid(format!("{source} has no widget")))?;
    let pages = page_refs(doc);
    // Checked first: nothing is written until every copy is known to be good.
    let mut taken: Vec<String> = Vec::with_capacity(copies.len());
    let mut places = Vec::with_capacity(copies.len());
    for copy in copies {
        let page_ref = *pages.get(copy.page).ok_or_else(|| FormError::Invalid(format!("page {} does not exist", copy.page + 1)))?;
        let r = copy.rect;
        let rect = [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])];
        if !rect.iter().all(|v| v.is_finite()) || rect[2] - rect[0] < MIN_FIELD_SIDE || rect[3] - rect[1] < MIN_FIELD_SIDE {
            return invalid("the copy is too small");
        }
        let name = copy.name.trim();
        let parts = name_parts(name)?;
        if let Some(why) = existing.iter().map(|o| o.name.as_str()).chain(taken.iter().map(String::as_str)).find_map(|other| clash(name, other)) {
            return invalid(why);
        }
        taken.push(name.to_owned());
        places.push((page_ref, rect, name.to_owned(), parts.len()));
    }
    let template = template(doc, f, model);
    let calculates = template.get(b"AA").map(|aa| doc.resolve(aa)).and_then(|aa| aa.as_dict().map(|d| d.contains(b"C"))).unwrap_or(false);
    let af = ensure_form(doc)?;
    for (page_ref, rect, name, _) in &places {
        let mut d = template.clone();
        d.set(b"Rect".to_vec(), Object::Array(rect.iter().map(|v| Object::Real(*v)).collect()));
        d.set(b"P".to_vec(), Object::Ref(*page_ref));
        let widget = doc.add(Object::Dict(d));
        let parts = name_parts(name)?;
        tree::attach(doc, af, widget, &parts)?;
        add_to_page(doc, *page_ref, widget)?;
        // A copy that calculates joins the end of the calculation order, as a new calculated
        // field does.
        if calculates {
            crate::calc_order::keep_listed(doc, widget, true)?;
        }
    }
    // Every appearance in one pass over a form read once, not a read of the form per copy.
    let new: HashSet<&str> = taken.iter().map(String::as_str).collect();
    redraw_fields(doc, |_, field| new.contains(field.name.as_str()))?;
    Ok(taken)
}

/// What every copy starts from: the source's own keys (its widget's over its field's, with their
/// two `/AA` dictionaries merged), then what the nodes above it hand down.
fn template(doc: &Document, f: &crate::Field, model: &crate::Widget) -> Dict {
    let widget = doc.get(model.obj).as_dict().cloned().unwrap_or_default();
    let mut d = if model.obj == f.obj {
        widget
    } else {
        // A field with widget kids: the field holds the type, flags, value and field actions, the
        // widget the look and its own actions.
        let mut d = doc.get(f.obj).as_dict().cloned().unwrap_or_default();
        let field_aa = d.get(b"AA").map(|o| doc.resolve(o)).and_then(|o| o.as_dict().cloned());
        let widget_aa = widget.get(b"AA").map(|o| doc.resolve(o)).and_then(|o| o.as_dict().cloned());
        for (key, value) in widget.iter() {
            d.set(key.clone(), value.clone());
        }
        if let (Some(mut merged), Some(own)) = (field_aa, widget_aa) {
            for (key, value) in own.iter() {
                merged.set(key.clone(), value.clone());
            }
            d.set(b"AA".to_vec(), Object::Dict(merged));
        }
        d
    };
    for (key, value) in inherited(doc, f.obj).iter() {
        if !d.contains(key) {
            d.set(key.clone(), value.clone());
        }
    }
    let check_box = f.kind == FieldKind::CheckBox;
    for key in NOT_COPIED.iter().chain(ALSO_NOT_COPIED.iter()) {
        if check_box && *key == b"AP" {
            continue;
        }
        d.remove(key);
    }
    if check_box {
        d.set(b"AS".to_vec(), Object::name("Off"));
    }
    d.set(b"Type".to_vec(), Object::name("Annot"));
    d.set(b"Subtype".to_vec(), Object::name("Widget"));
    d
}

/// Keys a copy never takes from its source: what ties a field into the tree, names it, or binds
/// it to a structure element or an XFA template node.
pub(super) const COPY_DROPS: [&[u8]; 8] = [b"Kids", b"Parent", b"T", b"NM", b"StructParent", b"PCSom", b"PCXfaNode", b"PCItems"];

/// Give widget `w` a look of its own: every stream its `/AP` reaches (`/N`, `/D`, `/R`, directly
/// or per state) is added again as a new object, and an indirect `/MK` or `/BS` becomes direct,
/// so redrawing or restyling the copy can't change the source. Resources the streams use stay
/// shared.
pub(super) fn own_look(doc: &mut Document, w: &mut Dict) {
    for key in [&b"MK"[..], b"BS"] {
        if let Some(value) = w.get(key).filter(|v| Object::as_ref(v).is_some())
            && let Some(dict) = doc.resolve(value).as_dict().cloned()
        {
            w.set(key.to_vec(), Object::Dict(dict));
        }
    }
    let Some(ap) = w.get(b"AP").and_then(|o| doc.resolve(o).as_dict().cloned()) else { return };
    let mut fresh = Dict::new();
    for (key, look) in ap.iter() {
        let owned = match &*doc.resolve(look) {
            Object::Stream(_) => own_stream(doc, look),
            Object::Dict(states) => {
                let mut mine = Dict::new();
                for (state, stream) in states.iter() {
                    let value = own_stream(doc, stream);
                    mine.set(state.clone(), value);
                }
                Object::Dict(mine)
            }
            _ => look.clone(),
        };
        fresh.set(key.clone(), owned);
    }
    w.set(b"AP".to_vec(), Object::Dict(fresh));
}

/// A new object holding the stream `look` refers to; anything else as it is.
fn own_stream(doc: &mut Document, look: &Object) -> Object {
    match Object::as_ref(look) {
        Some(r) if matches!(&*doc.get(r), Object::Stream(_)) => {
            let stream = (*doc.get(r)).clone();
            Object::Ref(doc.add(stream))
        }
        _ => look.clone(),
    }
}

/// `name` as a position in a button field's `/Opt` (`/0`, `/1` ...), as ISO 32000-2 lets the
/// on states of buttons with `/Opt` be named.
fn opt_position(name: &[u8]) -> Option<usize> {
    let s = std::str::from_utf8(name).ok()?;
    s.parse().ok().filter(|i: &usize| i.to_string() == s)
}

/// `name` renamed after the new position `moved` gives its old one, when it is a position.
fn renumbered(name: &[u8], moved: &HashMap<usize, usize>) -> Option<Vec<u8>> {
    opt_position(name).and_then(|i| moved.get(&i)).map(|j| j.to_string().into_bytes())
}

/// Rename a copied widget's on states that are `/Opt` positions (in `/AP /N`, `/AP /D`, `/AP /R`
/// and `/AS`) after the positions its field's copied `/Opt` gives them. Other names stay.
fn renumber_states(doc: &Document, w: &mut Dict, moved: &HashMap<usize, usize>) {
    if let Some(mut ap) = w.get(b"AP").map(|a| doc.resolve(a)).and_then(|a| a.as_dict().cloned()) {
        let mut changed = false;
        for k in [&b"N"[..], b"D", b"R"] {
            let Some(states) = ap.get(k).map(|s| doc.resolve(s)).and_then(|s| s.as_dict().cloned()) else { continue };
            if states.iter().any(|(n, _)| renumbered(n, moved).is_some()) {
                let mut out = Dict::new();
                for (n, v) in states.iter() {
                    out.set(renumbered(n, moved).unwrap_or_else(|| n.clone()), v.clone());
                }
                ap.set(k.to_vec(), Object::Dict(out));
                changed = true;
            }
        }
        if changed {
            w.set(b"AP".to_vec(), Object::Dict(ap));
        }
    }
    if let Some(s) = w.name(b"AS").and_then(|s| renumbered(s, moved)) {
        w.set(b"AS".to_vec(), Object::Name(s));
    }
}

/// "Check Box1" → "Check Box", "address.city" → "city": what a copy's name counts up from.
fn copy_base(name: &str) -> &str {
    let leaf = name.rsplit('.').next().unwrap_or(name);
    let base = leaf.trim_end_matches(|c: char| c.is_ascii_digit());
    if base.trim().is_empty() { "Field" } else { base }
}

/// Copy and paste a field (#1571): a new field of its own, with its own name and value, made of
/// copies of widgets `widgets` (indices in [`Field::widgets`]; every widget when empty), placed
/// on `page` (0-based) and moved by `offset` in user space. Type, flags, options, value,
/// appearance and actions come along; a signature's value doesn't. The name is the first free
/// one after the original's ("Check Box1" → "Check Box2"). Returns it.
pub fn paste_field(doc: &mut Document, name: &str, widgets: &[usize], page: usize, offset: [f64; 2]) -> Result<String, FormError> {
    let all = fields(doc);
    let f = all.iter().find(|f| f.name == name).ok_or_else(|| FormError::NoSuchField(name.into()))?;
    let page_ref = *page_refs(doc).get(page).ok_or_else(|| FormError::Invalid(format!("page {} does not exist", page + 1)))?;
    if !offset.iter().all(|v| v.is_finite()) {
        return invalid("the offset must be a finite number");
    }
    let picked = pick_widgets(f, widgets)?;
    let own = doc.get(f.obj).as_dict().cloned().unwrap_or_default();
    let (mut field, moved) = field_half(doc, f, &own, &picked);
    let signature = field.name(b"FT") == Some(&b"Sig"[..]);
    let new_name = free_name(&all, &top_names(doc), copy_base(&f.name));
    field.set(b"T".to_vec(), PdfString::text(&new_name));
    let place = Place { page: page_ref, offset };
    let mut kids = Vec::new();
    for w in &picked {
        kids.push(widget_half(doc, f, &own, w, signature, &moved, place)?);
    }
    let af = ensure_form(doc)?;
    let top = attach(doc, page_ref, field, kids)?;
    add_to_fields(doc, af, top)?;
    if signature {
        redraw_field(doc, &new_name)?;
    }
    // A calculated field's copy calculates too.
    let co = doc.get(af).as_dict().and_then(|d| d.get(b"CO").cloned()).map(|c| doc.resolve(&c)).and_then(|c| c.as_array().cloned());
    if let Some(mut co) = co.filter(|co| co.iter().any(|o| o.as_ref() == Some(f.obj))) {
        co.push(Object::Ref(top));
        doc.update_dict(af, |d| d.set(b"CO".to_vec(), Object::Array(co)))?;
    }
    Ok(new_name)
}

/// Where a copied widget goes: its page, and how far it moves in user space.
#[derive(Clone, Copy)]
struct Place {
    page: ObjRef,
    offset: [f64; 2],
}

/// The widgets of `f` at `widgets` (each once), or every widget when `widgets` is empty.
fn pick_widgets<'a>(f: &'a Field, widgets: &[usize]) -> Result<Vec<&'a Widget>, FormError> {
    let mut picked: Vec<&Widget> = Vec::new();
    for i in widgets {
        let w = f.widgets.get(*i).ok_or_else(|| FormError::Invalid(format!("{} has no widget {i}", f.name)))?;
        if !picked.iter().any(|p| p.obj == w.obj) {
            picked.push(w);
        }
    }
    if widgets.is_empty() {
        picked = f.widgets.iter().collect();
    }
    if picked.is_empty() {
        return invalid(format!("{} has no widget", f.name));
    }
    Ok(picked)
}

/// The copy's field dictionary, without `/T`, and how its buttons' `/Opt` positions moved.
fn field_half(doc: &Document, f: &Field, own: &Dict, picked: &[&Widget]) -> (Dict, HashMap<usize, usize>) {
    let mut field = Dict::new();
    for (k, v) in own.iter() {
        if !COPY_DROPS.contains(&k.as_slice()) && !WIDGET_KEYS.contains(&k.as_slice()) {
            field.set(k.clone(), v.clone());
        }
    }
    // The copy is a top-level field: it takes along what the original inherits.
    for (k, v) in inherited(doc, f.obj).iter() {
        field.set(k.clone(), v.clone());
    }
    // A signature's value is someone's signature: the copy is a blank signature field.
    if field.name(b"FT") == Some(&b"Sig"[..]) {
        field.remove(b"V");
        field.remove(b"Lock");
    }
    if matches!(f.kind, FieldKind::CheckBox | FieldKind::Radio) {
        off_unless_copied(doc, picked, &mut field, b"DV");
    }
    let moved = if matches!(f.kind, FieldKind::CheckBox | FieldKind::Radio) { copy_opt(doc, f, picked, &mut field) } else { HashMap::new() };
    // Radio buttons copied without the selected one: none of the copies is selected.
    if f.kind == FieldKind::Radio && !f.value.iter().any(|v| picked.iter().any(|w| w.on_state.as_ref() == Some(v) && w.state.as_ref() == Some(v))) {
        field.set(b"V".to_vec(), Object::name("Off"));
    }
    (field, moved)
}

/// Sets the button field's `key` (`/DV`) to `Off` when it names an on state none of the copied
/// widgets has, so resetting the copy never asks for a button it lacks.
fn off_unless_copied(doc: &Document, picked: &[&Widget], field: &mut Dict, key: &[u8]) {
    let Some(v) = field.get(key).map(|v| doc.resolve(v)).and_then(|v| v.as_name().map(<[u8]>::to_vec)) else { return };
    if v != b"Off" && !picked.iter().any(|w| w.on_state.as_deref().map(crate::name_bytes).as_deref() == Some(v.as_slice())) {
        field.set(key.to_vec(), Object::name("Off"));
    }
}

/// A check box or radio group's /Opt holds one export value per widget: the copied ones'.
/// When its on states are named after those positions (/0, /1 ...), the copies' are renamed
/// after their new ones, and a value naming a button left behind is off. Returns the moves.
fn copy_opt(doc: &Document, f: &Field, picked: &[&Widget], field: &mut Dict) -> HashMap<usize, usize> {
    let opt = field.get(b"Opt").map(|o| doc.resolve(o)).and_then(|o| o.as_array().cloned());
    let Some(opt) = opt.filter(|o| o.len() == f.widgets.len()) else { return HashMap::new() };
    let at: Vec<usize> = picked.iter().filter_map(|p| f.widgets.iter().position(|w| w.obj == p.obj)).collect();
    field.set(b"Opt".to_vec(), Object::Array(at.iter().filter_map(|i| opt.get(*i).cloned()).collect()));
    if !f.widgets.iter().enumerate().all(|(i, w)| w.on_state.as_deref().and_then(|s| opt_position(s.as_bytes())) == Some(i)) {
        return HashMap::new();
    }
    let moved: HashMap<usize, usize> = at.iter().enumerate().map(|(new, old)| (*old, new)).collect();
    for k in [&b"V"[..], b"DV"] {
        let v = field.get(k).map(|v| doc.resolve(v)).and_then(|v| v.as_name().map(<[u8]>::to_vec));
        if let Some(v) = v.filter(|v| opt_position(v).is_some()) {
            field.set(k.to_vec(), Object::Name(renumbered(&v, &moved).unwrap_or_else(|| b"Off".to_vec())));
        }
    }
    moved
}

/// The copy of widget `w`, placed by `place`, with a look of its own.
fn widget_half(
    doc: &mut Document,
    f: &Field,
    own: &Dict,
    w: &Widget,
    signature: bool,
    moved: &HashMap<usize, usize>,
    place: Place,
) -> Result<Dict, FormError> {
    let mut d = if w.obj == f.obj {
        let mut d = Dict::new();
        for k in WIDGET_KEYS {
            if let Some(v) = own.get(k) {
                d.set(k.to_vec(), v.clone());
            }
        }
        d
    } else {
        doc.get(w.obj).as_dict().cloned().unwrap_or_default()
    };
    for k in COPY_DROPS {
        d.remove(k);
    }
    // The signer's visible signature isn't the copy's: the caller redraws it blank.
    if signature {
        d.remove(b"AP");
        d.remove(b"AS");
    }
    renumber_states(doc, &mut d, moved);
    own_look(doc, &mut d);
    d.set(b"P".to_vec(), Object::Ref(place.page));
    let (r, o) = (w.rect, place.offset);
    let rect = [r[0] + o[0], r[1] + o[1], r[2] + o[0], r[3] + o[1]];
    if !rect.iter().all(|v| v.is_finite()) {
        return invalid("the offset moves the field out of range");
    }
    d.set(b"Rect".to_vec(), Object::Array(rect.iter().map(|v| Object::Real(*v)).collect()));
    Ok(d)
}

/// Adds the copy to the document and to `page_ref`'s annotations. Returns its top object.
fn attach(doc: &mut Document, page_ref: ObjRef, mut field: Dict, mut kids: Vec<Dict>) -> Result<ObjRef, FormError> {
    match kids.pop() {
        // One widget: field and widget in one dictionary, as added fields are.
        Some(only) if kids.is_empty() => {
            let triggers = merged_triggers(doc, &field, &only);
            for (k, v) in only.iter() {
                field.set(k.clone(), v.clone());
            }
            if let Some(aa) = triggers {
                field.set(b"AA".to_vec(), Object::Dict(aa));
            }
            let r = doc.add(Object::Dict(field));
            add_to_page(doc, page_ref, r)?;
            Ok(r)
        }
        last => {
            kids.extend(last);
            let parent = doc.add(Object::Dict(field));
            let mut refs = Vec::new();
            for mut d in kids {
                d.set(b"Parent".to_vec(), Object::Ref(parent));
                let r = doc.add(Object::Dict(d));
                add_to_page(doc, page_ref, r)?;
                refs.push(Object::Ref(r));
            }
            doc.update_dict(parent, |d| d.set(b"Kids".to_vec(), Object::Array(refs)))?;
            Ok(parent)
        }
    }
}

/// The field's and its single widget's `/AA` in one dictionary, for a copy where the two
/// become one: the field's triggers (`K`, `F`, `V`, `C`) and the widget's (`E`, `X`, ...) use
/// different keys, so both are kept, the widget's winning a key both have. `None` unless both
/// have one.
fn merged_triggers(doc: &Document, field: &Dict, widget: &Dict) -> Option<Dict> {
    let aa = |d: &Dict| d.get(b"AA").map(|o| doc.resolve(o)).and_then(|o| o.as_dict().cloned());
    let (mut merged, own) = (aa(field)?, aa(widget)?);
    for (k, v) in own.iter() {
        merged.set(k.clone(), v.clone());
    }
    Some(merged)
}
