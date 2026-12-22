use std::sync::Arc;

use pdfcraft_cos::{Document, Object, SaveOptions, write_incremental};

use super::*;
use crate::js_inventory::fingerprint;

#[test]
fn grid_copy_and_clipboard_paste_create_independent_fields_in_one_document() {
    let mut doc = fixture();
    set_value(&mut doc, "notes", &FieldValue::Text("source".into())).unwrap();
    copy_field(&mut doc, "notes", 0, 0, [50.0, 400.0, 250.0, 480.0], "grid_copy").unwrap();
    let pasted = paste_field(&mut doc, "notes", &[], 0, [0.0, -100.0]).unwrap();
    assert_ne!(pasted, "grid_copy");
    set_value(&mut doc, "grid_copy", &FieldValue::Text("grid".into())).unwrap();
    set_value(&mut doc, &pasted, &FieldValue::Text("pasted".into())).unwrap();
    let all = fields(&doc);
    assert_eq!(field(&all, "notes").value, ["source"]);
    assert_eq!(field(&all, "grid_copy").value, ["grid"]);
    assert_eq!(field(&all, &pasted).value, ["pasted"]);
}

/// One page with a form: text fields (plain, multiline, comb, password, read-only, nested),
/// a check box with appearances, one without, a radio group, a combo and a multi-select list,
/// and a push button.
fn fixture() -> Document {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),                                             // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),                              // 2
        "<< /Type /Page /Parent 2 0 R /Annots [10 0 R 11 0 R 12 0 R 13 0 R 14 0 R 16 0 R 17 0 R 21 0 R 22 0 R 23 0 R 24 0 R 25 0 R 26 0 R] >>".into(), // 3
        "<< /Fields [10 0 R 11 0 R 12 0 R 13 0 R 14 0 R 15 0 R 17 0 R 20 0 R 23 0 R 24 0 R 25 0 R 26 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R /ZaDb 6 0 R >> >> >>".into(), // 4
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),               // 5
        "<< /Type /Font /Subtype /Type1 /BaseFont /ZapfDingbats >>".into(),                                      // 6
        "<< /Length 0 >>\nstream\n\nendstream".into(),                                                            // 7 (empty appearance)
        "<< /Length 0 >>\nstream\n\nendstream".into(),                                                            // 8
        "null".into(),                                                                                            // 9
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [50 700 250 720] /P 3 0 R /V (Ada) /DV (Ada) /MK << /BG [1 1 0.9] /BC [0 0 0] >> >>".into(), // 10
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (notes) /Ff 4096 /DA (/Helv 10 Tf 0 0 1 rg) /Rect [50 600 250 680] /P 3 0 R >>".into(), // 11
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (zip) /Ff 16777216 /MaxLen 5 /Rect [50 560 150 580] /P 3 0 R >>".into(), // 12
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (pin) /Ff 8192 /Rect [50 530 150 550] /P 3 0 R >>".into(), // 13
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (id) /Ff 1 /V (A-1) /Rect [50 500 150 520] /P 3 0 R >>".into(), // 14
        "<< /T (address) /Kids [16 0 R] >>".into(),                                                               // 15
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (city) /Parent 15 0 R /Q 1 /Rect [50 470 250 490] /P 3 0 R >>".into(), // 16
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (agree) /V /Off /AS /Off /Rect [300 700 315 715] /P 3 0 R /AP << /N << /Yes 7 0 R /Off 8 0 R >> >> >>".into(), // 17
        "null".into(),                                                                                            // 18
        "null".into(),                                                                                            // 19
        "<< /FT /Btn /T (size) /Ff 49152 /V /Off /DV /S /Kids [21 0 R 22 0 R] >>".into(),                        // 20 radio, NoToggleToOff
        "<< /Type /Annot /Subtype /Widget /Parent 20 0 R /AS /Off /Rect [300 650 315 665] /P 3 0 R /AP << /N << /S 7 0 R /Off 8 0 R >> >> >>".into(), // 21
        "<< /Type /Annot /Subtype /Widget /Parent 20 0 R /AS /Off /Rect [330 650 345 665] /P 3 0 R /AP << /N << /L 7 0 R /Off 8 0 R >> >> >>".into(), // 22
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (country) /Ff 131072 /Opt [[(ca) (Canada)] [(fr) (France)]] /Rect [300 600 450 620] /P 3 0 R >>".into(), // 23
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (toppings) /Ff 2097152 /Opt [(Cheese) (Ham) (Olives)] /Rect [300 500 450 580] /P 3 0 R >>".into(), // 24
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (go) /Ff 65536 /Rect [300 450 380 470] /P 3 0 R >>".into(), // 25
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (bare) /Rect [400 700 415 715] /P 3 0 R /Foo (kept) >>".into(), // 26 check box without AP
    ];
    document(&objs)
}

#[test]
fn grid_copy_preserves_properties_and_has_an_independent_value() {
    let mut doc = fixture();
    let source = field(&fields(&doc), "notes").clone();
    copy_field(&mut doc, "notes", 0, 0, [50.0, 400.0, 250.0, 480.0], "notes_1").unwrap();
    let copied = field(&fields(&doc), "notes_1").clone();
    assert_eq!(copied.kind, source.kind);
    assert_eq!(copied.flags, source.flags);
    assert_eq!(copied.da, source.da);
    assert_eq!(copied.widgets[0].rect, [50.0, 400.0, 250.0, 480.0]);
    set_value(&mut doc, "notes_1", &FieldValue::Text("new value".into())).unwrap();
    let reopened = reopen(&doc);
    let all = fields(&reopened);
    assert_eq!(field(&all, "notes_1").value, ["new value"]);
    assert_ne!(field(&all, "notes").value, ["new value"]);
}

#[test]
fn grid_copy_checkbox_preserves_appearance_and_rejects_taken_names() {
    let mut doc = fixture();
    copy_field(&mut doc, "agree", 0, 0, [350.0, 400.0, 370.0, 420.0], "agree_copy").unwrap();
    let all = fields(&doc);
    assert_eq!(field(&all, "agree_copy").kind, FieldKind::CheckBox);
    assert_eq!(field(&all, "agree_copy").widgets[0].on_state, field(&all, "agree").widgets[0].on_state);
    let (copied, source) = (normal_states(&doc, field(&all, "agree_copy")), normal_states(&doc, field(&all, "agree")));
    assert_eq!(copied.len(), source.len(), "every appearance state is copied");
    for ((state, copy_ref), (source_state, source_ref)) in copied.iter().zip(&source) {
        assert_eq!(state, source_state);
        assert_ne!(copy_ref, source_ref, "the copy has a stream of its own");
        assert_eq!(doc.get(*copy_ref), doc.get(*source_ref), "and it draws the same custom look");
    }
    set_value(&mut doc, "agree_copy", &FieldValue::Check(true)).unwrap();
    let reopened = reopen(&doc);
    let all = fields(&reopened);
    assert_ne!(field(&all, "agree_copy").value, field(&all, "agree").value);
    let before = all.len();
    assert!(copy_field(&mut doc, "agree", 0, 0, [0.0, 0.0, 20.0, 20.0], "agree_copy").is_err());
    assert_eq!(fields(&doc).len(), before);
    assert!(copy_field(&mut doc, "size", 0, 0, [0.0, 0.0, 20.0, 20.0], "radio_copy").is_err());
}

#[test]
fn grid_copy_does_not_share_indirect_appearance_dictionaries() {
    let mut doc = fixture();
    let source = field(&fields(&doc), "name").obj;
    let source_dict = doc.get(source).as_dict().unwrap().clone();
    let mk = doc.add(source_dict.get(b"MK").unwrap().clone());
    let mut bs = pdfcraft_cos::Dict::new();
    bs.set(b"W".to_vec(), Object::Real(1.0));
    let bs = doc.add(Object::Dict(bs));
    doc.update_dict(source, |d| {
        d.set(b"MK".to_vec(), Object::Ref(mk));
        d.set(b"BS".to_vec(), Object::Ref(bs));
    })
    .unwrap();
    copy_field(&mut doc, "name", 0, 0, [50.0, 400.0, 250.0, 420.0], "name_copy").unwrap();
    let before = look(&doc, field(&fields(&doc), "name"));
    let props = FieldProps {
        appearance: Some(LookPatch { fill: Some(Some([0.0, 0.0, 1.0])), width: Some(3.0), ..Default::default() }),
        ..Default::default()
    };
    set_props(&mut doc, "name_copy", &props).unwrap();
    let all = fields(&doc);
    assert_eq!(look(&doc, field(&all, "name")), before);
    assert_ne!(look(&doc, field(&all, "name_copy")), before);
}

#[test]
fn grid_copy_preserves_inherited_properties_and_rejects_invalid_geometry() {
    let mut doc = fixture();
    let source = field(&fields(&doc), "address.city").obj;
    let parent = doc.get(source).as_dict().unwrap().reference(b"Parent").unwrap();
    doc.update_dict(source, |d| {
        d.remove(b"FT");
    })
    .unwrap();
    doc.update_dict(parent, |d| {
        d.set(b"FT".to_vec(), Object::name("Tx"));
        d.set(b"Ff".to_vec(), Object::Int(i64::from(flags::MULTILINE)));
    })
    .unwrap();
    copy_field(&mut doc, "address.city", 0, 0, [50.0, 400.0, 250.0, 420.0], "city_copy").unwrap();
    let all = fields(&doc);
    assert!(field(&all, "city_copy").has(flags::MULTILINE));
    let before = all.len();
    for rect in [[f64::NAN, 0.0, 20.0, 20.0], [0.0, 0.0, f64::INFINITY, 20.0], [-f64::MAX, 0.0, f64::MAX, 20.0], [0.0; 4]] {
        assert!(copy_field(&mut doc, "address.city", 0, 0, rect, "invalid_copy").is_err());
        assert_eq!(fields(&doc).len(), before);
    }
}

#[test]
fn grid_copy_keeps_widget_overrides_when_field_and_widget_are_separate() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 400] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [5 0 R] >>".into(),
        "<< /FT /Tx /T (source) /DA (/Helv 12 Tf 0 g) /Kids [6 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /P 3 0 R /Rect [20 300 120 320] /DA (/Helv 8 Tf 1 0 0 rg) /Foo (kept) /NM (unique) >>".into(),
    ];
    let mut doc = document(&objs);
    copy_field(&mut doc, "source", 0, 0, [20.0, 250.0, 120.0, 270.0], "copy").unwrap();
    let all = fields(&doc);
    let copy = field(&all, "copy");
    let object = doc.get(copy.obj);
    let dict = object.as_dict().unwrap();
    assert!(dict.contains(b"Foo"));
    assert!(!dict.contains(b"NM"), "an annotation name must not be duplicated");
    assert_eq!(copy.da, "/Helv 8 Tf 1 0 0 rg");
}

/// One page with a check box `box` of two widgets drawing on states `first` and `second`, with
/// `opt` (`/Opt`, PDF array body) when given.
fn two_widget_box(first: &str, second: &str, opt: Option<&str>) -> Document {
    let opt = opt.map_or(String::new(), |o| format!(" /Opt [{o}]"));
    let kid = |state: &str, x: u32| {
        format!(
            "<< /Type /Annot /Subtype /Widget /Parent 4 0 R /AS /Off /Rect [{x} 300 {} 315] /P 3 0 R /AP << /N << /{state} 7 0 R /Off 7 0 R >> >> >>",
            x + 15
        )
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 400] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R] >>".into(),
        format!("<< /FT /Btn /T (box) /V /Off{opt} /Kids [5 0 R 6 0 R] >>"),
        kid(first, 20),
        kid(second, 60),
        "<< /Length 0 >>
stream

endstream"
            .into(),
    ];
    document(&objs)
}

#[test]
fn grid_copy_refuses_a_check_box_whose_widgets_export_different_values() {
    for doc in [two_widget_box("A", "B", None), two_widget_box("Yes", "Yes", Some("(A) (B)"))] {
        let mut doc = doc;
        let before = fields(&doc).len();
        assert!(copy_field(&mut doc, "box", 0, 0, [20.0, 200.0, 35.0, 215.0], "box_copy").is_err());
        assert_eq!(fields(&doc).len(), before);
    }
}

#[test]
fn grid_copy_takes_a_check_box_whose_widgets_export_one_value() {
    let mut doc = two_widget_box("Yes", "Yes", Some("(X) (X)"));
    copy_field(&mut doc, "box", 1, 0, [20.0, 200.0, 35.0, 215.0], "box_copy").unwrap();
    let all = fields(&doc);
    let copy = field(&all, "box_copy");
    assert_eq!(copy.export_of(0), Some("X"), "the copy exports what its source widget did");
    assert_eq!(copy.export_of(0), field(&all, "box").export_of(1));
}

#[test]
fn grid_copy_of_a_check_box_exports_its_on_state_when_opt_is_not_one_per_widget() {
    let mut doc = two_widget_box("Yes", "Yes", Some("(A) (B) (C)"));
    assert_eq!(field(&fields(&doc), "box").export_of(1), Some("Yes"));
    copy_field(&mut doc, "box", 1, 0, [20.0, 200.0, 35.0, 215.0], "box_copy").unwrap();
    assert_eq!(field(&fields(&doc), "box_copy").export_of(0), Some("Yes"), "a stray /Opt entry must not become the copy's export value");
}

#[test]
fn grid_copy_of_a_check_box_exports_the_value_its_widget_did_past_an_unreadable_opt_entry() {
    let mut doc = two_widget_box("Yes", "Yes", Some("5 (X) (X)"));
    assert_eq!(field(&fields(&doc), "box").export_of(0), Some("X"));
    copy_field(&mut doc, "box", 0, 0, [20.0, 200.0, 35.0, 215.0], "box_copy").unwrap();
    assert_eq!(field(&fields(&doc), "box_copy").export_of(0), Some("X"));
}

#[test]
fn grid_copy_keeps_a_widget_that_is_read_only_on_its_own() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 400] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [5 0 R] >>".into(),
        format!("<< /FT /Tx /T (source) /Ff {} /DA (/Helv 12 Tf 0 g) /Kids [6 0 R] >>", flags::MULTILINE),
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /Ff 1 /P 3 0 R /Rect [20 300 120 320] >>".into(),
    ];
    let mut doc = document(&objs);
    assert!(field(&fields(&doc), "source").widgets[0].read_only);
    copy_field(&mut doc, "source", 0, 0, [20.0, 250.0, 120.0, 270.0], "copy").unwrap();
    let all = fields(&doc);
    let copy = field(&all, "copy");
    assert!(copy.widgets[0].read_only && copy.read_only(), "the copy is read-only as its source widget was");
    assert!(copy.has(flags::MULTILINE), "and keeps the field's own flags");
}

#[test]
fn grid_copy_of_a_check_box_ignores_its_widgets_button_kind_bits() {
    for bits in [flags::RADIO, flags::PUSH_BUTTON] {
        let ff = bits | flags::READ_ONLY;
        let objs: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 400] >>".into(),
            "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
            "<< /Fields [5 0 R] >>".into(),
            "<< /FT /Btn /T (box) /V /Off /Kids [6 0 R] >>".into(),
            format!("<< /Type /Annot /Subtype /Widget /Parent 5 0 R /Ff {ff} /AS /Off /P 3 0 R /Rect [20 300 35 315] >>"),
        ];
        let mut doc = document(&objs);
        assert_eq!(field(&fields(&doc), "box").kind, FieldKind::CheckBox);
        copy_field(&mut doc, "box", 0, 0, [20.0, 250.0, 35.0, 265.0], "box_copy").unwrap();
        let all = fields(&doc);
        let copy = field(&all, "box_copy");
        assert_eq!(copy.kind, FieldKind::CheckBox, "widget /Ff {ff} must not change the copy's kind");
        assert!(copy.read_only(), "the widget's read-only bit still reaches the copy");
    }
}

#[test]
fn grid_copy_keeps_a_transparent_borderless_multiline_look() {
    let mut doc = fixture();
    let bare = FieldProps {
        appearance: Some(LookPatch { fill: Some(None), border: Some(None), width: Some(0.0), ..Default::default() }),
        ..Default::default()
    };
    set_props(&mut doc, "notes", &bare).unwrap();
    let source = field(&fields(&doc), "notes").clone();
    let styled = look(&doc, &source);
    assert!(source.has(flags::MULTILINE) && styled.fill.is_none() && styled.border.is_none());
    copy_field(&mut doc, "notes", 0, 0, [50.0, 400.0, 250.0, 480.0], "notes_2").unwrap();
    set_value(&mut doc, "notes_2", &FieldValue::Text("one\ntwo".into())).unwrap();
    let reopened = reopen(&doc);
    let all = fields(&reopened);
    let copy = field(&all, "notes_2");
    assert!(copy.has(flags::MULTILINE), "the copy stays multi-line");
    assert_eq!(look(&reopened, copy), styled, "the copy keeps no background and no border");
}

#[test]
fn grid_copy_is_no_longer_part_of_an_xfa_template() {
    let mut doc = fixture();
    let source = field(&fields(&doc), "notes").obj;
    doc.update_dict(source, |d| d.set(b"PCSom".to_vec(), Object::String(PdfString::text("form1[0].notes[0]")))).unwrap();
    copy_field(&mut doc, "notes", 0, 0, [50.0, 400.0, 250.0, 480.0], "notes_3").unwrap();
    let all = fields(&doc);
    assert!(doc.get(field(&all, "notes").obj).as_dict().unwrap().contains(b"PCSom"));
    assert!(!doc.get(field(&all, "notes_3").obj).as_dict().unwrap().contains(b"PCSom"), "a new layout would drop a copy bound to the template");
}

#[test]
fn grid_copy_redraws_its_own_appearance_not_the_sources() {
    let mut doc = fixture();
    // A password field's edited appearance is redrawn in place.
    set_value(&mut doc, "pin", &FieldValue::Text("12".into())).unwrap();
    copy_field(&mut doc, "pin", 0, 0, [50.0, 400.0, 150.0, 420.0], "pin_copy").unwrap();
    let source = normal(&doc, field(&fields(&doc), "pin"));
    let before = doc.get(source);
    set_value(&mut doc, "pin_copy", &FieldValue::Text("123456".into())).unwrap();
    assert_eq!(normal(&doc, field(&fields(&doc), "pin")), source);
    assert_eq!(doc.get(source), before, "setting the copy leaves the source's look as it was");
}

/// The widget's `/AP /N` stream.
fn normal(doc: &Document, f: &Field) -> pdfcraft_cos::ObjRef {
    let ap = doc.resolve(doc.get(f.widgets[0].obj).as_dict().unwrap().get(b"AP").unwrap());
    ap.as_dict().unwrap().reference(b"N").unwrap()
}

/// The widget's `/AP /N` states and their streams.
fn normal_states(doc: &Document, f: &Field) -> Vec<(Vec<u8>, pdfcraft_cos::ObjRef)> {
    let ap = doc.resolve(doc.get(f.widgets[0].obj).as_dict().unwrap().get(b"AP").unwrap());
    let states = doc.resolve(ap.as_dict().unwrap().get(b"N").unwrap());
    states.as_dict().unwrap().iter().map(|(k, v)| (k.clone(), v.as_ref().unwrap())).collect()
}

/// A PDF of the given objects (numbered from 1).
fn document(objs: &[String]) -> Document {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    Document::open(Arc::new(out)).expect("opens")
}

fn reopen(doc: &Document) -> Document {
    let bytes = write_incremental(doc, &SaveOptions::default()).expect("writes");
    hayro_syntax::Pdf::new(bytes.clone()).expect("hayro-syntax parses the output");
    Document::open(Arc::new(bytes)).expect("reopens")
}

fn legacy_two_call_enumeration(doc: &Document) -> (Vec<Field>, usize) {
    (enumerate(doc).0, enumerate(doc).1)
}

fn assert_combined_matches_legacy(doc: &Document, adopted: usize) {
    let (old_fields, old_adopted) = legacy_two_call_enumeration(doc);
    let combined = fields_with_adopted(doc);
    assert_eq!(combined.items, old_fields);
    assert_eq!(combined.adopted_page_fields, old_adopted);
    assert_eq!(combined.adopted_page_fields, adopted);
    assert_eq!(fields(doc), old_fields, "the compatibility wrapper keeps the old fields");
    assert_eq!(adopted_page_fields(doc), old_adopted, "the compatibility wrapper keeps the old count");
}

fn field<'a>(all: &'a [Field], name: &str) -> &'a Field {
    all.iter().find(|f| f.name == name).unwrap_or_else(|| panic!("no field {name}"))
}

/// The decoded text of widget `w`'s normal (`/N`) appearance stream.
fn ap(doc: &Document, w: &Widget) -> String {
    let wd = doc.get(w.obj).as_dict().cloned().unwrap();
    let n = wd.get(b"AP").unwrap().as_dict().unwrap().reference(b"N").expect("normal appearance stream");
    let Object::Stream(s) = &*doc.get(n) else { panic!() };
    String::from_utf8_lossy(&s.decoded().unwrap()).into_owned()
}

/// A push button's caption is drawn in the font, size and color its `/DA` asks for; with an
/// automatic size (0) it is sized to fit the button, in the form's default font and color.
#[test]
fn a_button_caption_is_drawn_in_its_fields_font_size_and_color() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [7 0 R 8 0 R] >>".into(),
        "<< /Fields [7 0 R 8 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R /HeBo 6 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".into(),
        // Its /DA asks for 9pt Helvetica Bold in blue.
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (menu) /Ff 65536 /DA (/HeBo 9 Tf 0 0 1 rg) /MK << /CA (Menu) >> /Rect [50 700 140 711] /P 3 0 R >>".into(),
        // An automatic size (0): sized to the button, as before.
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (auto) /Ff 65536 /MK << /CA (Auto) >> /Rect [50 600 140 630] /P 3 0 R >>".into(),
    ];
    let mut doc = document(&objs);
    redraw_field(&mut doc, "menu").unwrap();
    redraw_field(&mut doc, "auto").unwrap();
    let all = fields(&doc);
    let menu = ap(&doc, &field(&all, "menu").widgets[0]);
    assert!(menu.contains("/HeBo 9.00 Tf") && menu.contains("0 0 1 rg"), "{menu}");
    let auto = ap(&doc, &field(&all, "auto").widgets[0]);
    assert!(auto.contains("/Helv 14.00 Tf") && auto.contains(" 0 g"), "{auto}");
}

/// A button caption in a font whose UCS-2 CMap holds 签 is not reported; once `set_props` adds a
/// character beyond U+FFFF, the caption is still drawn in that font and `undrawn_fields` reports
/// the character.
#[test]
fn a_button_caption_its_fonts_encoding_cant_hold_is_reported() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [7 0 R] >>".into(),
        "<< /Fields [7 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R /CN 6 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Font /Subtype /Type0 /BaseFont /STSong-Light /Encoding /UniGB-UCS2-H /DescendantFonts [<< /Type /Font /Subtype /CIDFontType0 /BaseFont /STSong-Light /CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 4 >> >>] >>".into(),
        // A UCS-2 CMap holds 签 but not a character beyond U+FFFF, which is drawn as `?`.
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (go) /Ff 65536 /DA (/CN 9 Tf 0 g) /MK << /CA <FEFF7B7E>> >> /Rect [50 700 140 711] /P 3 0 R >>".into(),
    ];
    let mut doc = document(&objs);
    redraw_field(&mut doc, "go").unwrap();
    assert!(undrawn_fields(&doc).is_empty(), "签 is drawn");
    set_props(&mut doc, "go", &FieldProps { caption: Some((0, "签\u{2000B}".into())), ..Default::default() }).unwrap();
    assert!(ap(&doc, &field(&fields(&doc), "go").widgets[0]).contains("/CN 9.00 Tf"));
    assert_eq!(undrawn_fields(&doc), [("go".to_string(), '\u{2000B}')]);
}

/// A field-wide script caption must reach every widget, including shared dictionaries.
#[test]
fn script_caption_updates_every_widget_and_survives_save() {
    let mut doc = one_page();
    let a = add_field(&mut doc, 0, [40.0, 600.0, 200.0, 630.0], &NewField::Button { caption: "Original".into() }, Some("first")).unwrap();
    let b = add_field(&mut doc, 0, [40.0, 500.0, 200.0, 530.0], &NewField::Button { caption: "Original".into() }, Some("second")).unwrap();
    let all = fields(&doc);
    let (first, second) = (field(&all, &a).obj, field(&all, &b).obj);
    let mut parent = Dict::new();
    parent.set(b"FT".to_vec(), Object::name("Btn"));
    parent.set(b"Ff".to_vec(), Object::Int(flags::PUSH_BUTTON as i64));
    parent.set(b"T".to_vec(), PdfString::text("clear_button"));
    parent.set(b"Kids".to_vec(), Object::Array(vec![Object::Ref(first), Object::Ref(second)]));
    let mut action = Dict::new();
    action.set(b"S".to_vec(), Object::name("ResetForm"));
    parent.set(b"A".to_vec(), Object::Dict(action.clone()));
    let parent = doc.add(parent);
    let mut mk = Dict::new();
    let ca = Object::String(PdfString::text("Original"));
    let ca = Object::Ref(doc.add(ca));
    mk.set(b"CA".to_vec(), ca);
    mk.set(b"TP".to_vec(), Object::Int(0));
    mk.set(b"R".to_vec(), Object::Int(90));
    mk.set(b"VendorNote".to_vec(), PdfString::text("kept"));
    let mk = doc.add(mk);
    let mut shared_ap = doc.get(first).as_dict().unwrap().get(b"AP").unwrap().as_dict().unwrap().clone();
    let normal = shared_ap.get(b"N").unwrap().clone();
    shared_ap.set(b"R".to_vec(), normal.clone());
    shared_ap.set(b"D".to_vec(), normal);
    shared_ap.set(b"VendorAP".to_vec(), PdfString::text("kept"));
    let shared_ap = doc.add(shared_ap);
    for widget in [first, second] {
        doc.update_dict(widget, |d| {
            for key in [b"FT".as_slice(), b"Ff", b"T"] {
                d.remove(key);
            }
            d.set(b"Parent".to_vec(), Object::Ref(parent));
            d.set(b"MK".to_vec(), Object::Ref(mk));
            d.set(b"AP".to_vec(), Object::Ref(shared_ap));
        })
        .unwrap();
    }
    let af = doc.get(doc.root().unwrap()).as_dict().unwrap().reference(b"AcroForm").unwrap();
    doc.update_dict(af, |d| d.set(b"Fields".to_vec(), Object::Array(vec![Object::Ref(parent)]))).unwrap();

    for caption in ["Original", "", "Continue"] {
        apply_script_changes(
            &mut doc,
            &[FieldChange { name: "clear_button".into(), caption: Some(caption.into()), ..Default::default() }],
            &mut NoScripts,
        )
        .unwrap();
        let bytes = pdfcraft_cos::write_full(&doc, &SaveOptions::default()).unwrap();
        doc = Document::open(Arc::new(bytes)).unwrap();
        let all = fields(&doc);
        let button = field(&all, "clear_button");
        assert_eq!(button.widgets.len(), 2);
        for widget in &button.widgets {
            assert_eq!(widget.caption.as_deref(), Some(caption));
            let ap = doc.resolve(doc.get(widget.obj).as_dict().unwrap().get(b"AP").unwrap());
            assert!(ap.as_dict().unwrap().get(b"N").is_some());
        }
    }
}

/// Changing one widget's caption on a push button with two widgets leaves the other widget, the
/// shared `/MK` and the parent's action untouched, keeps the other `/MK` and `/AP` entries, and
/// drops the stale rollover and down appearances, with a direct or indirect caption and either save.
#[test]
fn button_caption_preserves_other_widgets_and_shared_dictionaries() {
    for indirect_caption in [false, true] {
        let mut doc = one_page();
        let a = add_field(&mut doc, 0, [40.0, 600.0, 200.0, 630.0], &NewField::Button { caption: "Original".into() }, Some("first")).unwrap();
        let b = add_field(&mut doc, 0, [40.0, 500.0, 200.0, 530.0], &NewField::Button { caption: "Original".into() }, Some("second")).unwrap();
        let all = fields(&doc);
        let (first, second) = (field(&all, &a).obj, field(&all, &b).obj);
        let mut parent = Dict::new();
        parent.set(b"FT".to_vec(), Object::name("Btn"));
        parent.set(b"Ff".to_vec(), Object::Int(flags::PUSH_BUTTON as i64));
        parent.set(b"T".to_vec(), PdfString::text("clear_button"));
        parent.set(b"Kids".to_vec(), Object::Array(vec![Object::Ref(first), Object::Ref(second)]));
        let mut action = Dict::new();
        action.set(b"S".to_vec(), Object::name("ResetForm"));
        parent.set(b"A".to_vec(), Object::Dict(action.clone()));
        let parent = doc.add(parent);
        let mut mk = Dict::new();
        let ca = Object::String(PdfString::text("Original"));
        let ca = if indirect_caption { Object::Ref(doc.add(ca)) } else { ca };
        mk.set(b"CA".to_vec(), ca);
        mk.set(b"TP".to_vec(), Object::Int(0));
        mk.set(b"R".to_vec(), Object::Int(90));
        mk.set(b"VendorNote".to_vec(), PdfString::text("kept"));
        let mk = doc.add(mk);
        let mut shared_ap = doc.get(first).as_dict().unwrap().get(b"AP").unwrap().as_dict().unwrap().clone();
        let normal = shared_ap.get(b"N").unwrap().clone();
        shared_ap.set(b"R".to_vec(), normal.clone());
        shared_ap.set(b"D".to_vec(), normal);
        shared_ap.set(b"VendorAP".to_vec(), PdfString::text("kept"));
        let shared_ap = doc.add(shared_ap);
        for widget in [first, second] {
            doc.update_dict(widget, |d| {
                for key in [b"FT".as_slice(), b"Ff", b"T"] {
                    d.remove(key);
                }
                d.set(b"Parent".to_vec(), Object::Ref(parent));
                d.set(b"MK".to_vec(), Object::Ref(mk));
                d.set(b"AP".to_vec(), Object::Ref(shared_ap));
            })
            .unwrap();
        }
        let af = doc.get(doc.root().unwrap()).as_dict().unwrap().reference(b"AcroForm").unwrap();
        doc.update_dict(af, |d| d.set(b"Fields".to_vec(), Object::Array(vec![Object::Ref(parent)]))).unwrap();
        let original = pdfcraft_cos::write_full(&doc, &SaveOptions::default()).unwrap();
        let original = Document::open(Arc::new(original)).unwrap();
        // Full saves can renumber objects: reacquire references from the reopened model.
        let f = field(&fields(&original), "clear_button").clone();
        let first = f.widgets[0].obj;
        let mk = original.get(first).as_dict().unwrap().reference(b"MK").unwrap();
        for full in [false, true] {
            let mut doc = original.clone();
            let untouched = doc.get(first).clone();
            let shared_mk = doc.get(mk).clone();
            assert_eq!(field(&fields(&doc), "clear_button").widgets[1].caption.as_deref(), Some("Original"));
            set_props(&mut doc, "clear_button", &FieldProps { caption: Some((1, "Clear Form".into())), ..Default::default() }).unwrap();
            assert_eq!(doc.get(first), untouched, "the other widget and all its appearances are untouched");
            assert_eq!(doc.get(mk), shared_mk, "shared MK is not patched in place");
            let bytes = if full {
                pdfcraft_cos::write_full(&doc, &SaveOptions::default()).unwrap()
            } else {
                let bytes = write_incremental(&doc, &SaveOptions::default()).unwrap();
                assert!(bytes.starts_with(original.bytes().as_slice()));
                assert!(bytes.len() > original.bytes().len());
                bytes
            };
            let doc = Document::open(Arc::new(bytes)).unwrap();
            let f = field(&fields(&doc), "clear_button").clone();
            assert_eq!(f.widgets.iter().map(|w| w.caption.as_deref()).collect::<Vec<_>>(), [Some("Original"), Some("Clear Form")]);
            assert_eq!(f.button, Some(af::ButtonAction::Reset { fields: Vec::new(), exclude: false }));
            assert_eq!(doc.get(f.obj).as_dict().unwrap().get(b"A"), Some(&Object::Dict(action.clone())));
            let w = doc.get(f.widgets[1].obj);
            let mk = w.as_dict().unwrap().get(b"MK").unwrap().as_dict().unwrap();
            assert_eq!(mk.get(b"VendorNote").unwrap().as_string().unwrap().to_text(), "kept");
            assert_eq!(mk.get(b"R").unwrap().as_int(), Some(90));
            assert_eq!(mk.get(b"TP").unwrap().as_int(), Some(0));
            let apd = w.as_dict().unwrap().get(b"AP").unwrap().as_dict().unwrap();
            assert!(apd.contains(b"VendorAP"));
            assert!(!apd.contains(b"R") && !apd.contains(b"D"), "stale hover/pressed text must not survive");
            assert!(ap(&doc, &f.widgets[1]).contains("(Clear Form) Tj"));
        }
        let mut doc = original.clone();
        set_props(&mut doc, "clear_button", &FieldProps { caption_all: Some("Continue".into()), ..Default::default() }).unwrap();
        let doc = Document::open(Arc::new(pdfcraft_cos::write_full(&doc, &SaveOptions::default()).unwrap())).unwrap();
        let f = field(&fields(&doc), "clear_button").clone();
        assert_eq!(f.widgets.iter().map(|w| w.caption.as_deref()).collect::<Vec<_>>(), [Some("Continue"), Some("Continue")]);
        assert!(f.widgets.iter().all(|w| ap(&doc, w).contains("(Continue) Tj")));

        let mut doc = original.clone();
        apply_script_changes(
            &mut doc,
            &[FieldChange { name: "clear_button".into(), caption: Some("Proceed".into()), ..Default::default() }],
            &mut NoScripts,
        )
        .unwrap();
        let doc = Document::open(Arc::new(pdfcraft_cos::write_full(&doc, &SaveOptions::default()).unwrap())).unwrap();
        let f = field(&fields(&doc), "clear_button").clone();
        assert_eq!(f.widgets.iter().map(|w| w.caption.as_deref()).collect::<Vec<_>>(), [Some("Proceed"), Some("Proceed")]);
        assert!(f.widgets.iter().all(|w| ap(&doc, w).contains("(Proceed) Tj")));
    }
}

#[test]
fn button_caption_rejects_wrong_type_and_index_before_mutation() {
    let mut doc = fixture();
    for (name, wi) in [("name", 0), ("agree", 0), ("go", usize::MAX)] {
        let before = pdfcraft_cos::write_full(&doc, &SaveOptions::default()).unwrap();
        let props = FieldProps { caption: Some((wi, "Clear Form".into())), name: Some("renamed".into()), ..Default::default() };
        assert!(set_props(&mut doc, name, &props).is_err());
        assert_eq!(pdfcraft_cos::write_full(&doc, &SaveOptions::default()).unwrap(), before);
    }
    set_props(&mut doc, "go", &FieldProps { caption: Some((0, "提交".into())), ..Default::default() }).unwrap();
    assert_eq!(field(&fields(&doc), "go").widgets[0].caption.as_deref(), Some("提交"));
    assert_eq!(undrawn_fields(&doc), [("go".to_string(), '提')]);
    set_props(&mut doc, "go", &FieldProps { caption: Some((0, String::new())), ..Default::default() }).unwrap();
    assert_eq!(field(&fields(&doc), "go").widgets[0].caption.as_deref(), Some(""));
    assert!(undrawn_fields(&doc).is_empty());
    assert!(!ap(&doc, &field(&fields(&doc), "go").widgets[0]).contains(" Tj"));
}

#[test]
fn field_wide_button_caption_rejects_a_field_without_widgets() {
    let objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [] >>".into(),
        "<< /Fields [5 0 R] >>".into(),
        "<< /FT /Btn /T (empty) /Ff 65536 /Kids [] >>".into(),
    ];
    let mut doc = document(&objs);
    let all_fields = fields(&doc);
    let button = field(&all_fields, "empty");
    assert_eq!(button.kind, FieldKind::PushButton);
    assert!(button.widgets.is_empty());
    let before = pdfcraft_cos::write_full(&doc, &SaveOptions::default()).unwrap();
    let result = set_props(&mut doc, "empty", &FieldProps { caption_all: Some("Caption".into()), ..Default::default() });
    assert!(result.is_err());
    assert_eq!(pdfcraft_cos::write_full(&doc, &SaveOptions::default()).unwrap(), before);
}

/// Read the drawn strings together with the appearance's actual font after saving and reopening.
fn appearance_text(doc: &Document, w: &Widget, font_name: &[u8]) -> (Object, Vec<Vec<u8>>) {
    let widget = doc.get(w.obj);
    let normal = widget.as_dict().unwrap().get(b"AP").unwrap().as_dict().unwrap().reference(b"N").unwrap();
    let appearance = doc.get(normal);
    let Object::Stream(stream) = appearance.as_ref() else { panic!("appearance stream") };
    let resources = doc.resolve(stream.dict.get(b"Resources").unwrap());
    let fonts = doc.resolve(resources.as_dict().unwrap().get(b"Font").unwrap());
    let font = doc.resolve(fonts.as_dict().unwrap().get(font_name).unwrap());
    let shown = pdfcraft_content::parse(&stream.decoded().unwrap())
        .ops
        .into_iter()
        .filter(|op| op.is("Tj"))
        .map(|op| op.operands[0].as_string().unwrap().bytes.clone())
        .collect();
    (font.as_ref().clone(), shown)
}

#[test]
fn the_field_tree_is_read_with_inheritance() {
    let doc = fixture();
    assert_combined_matches_legacy(&doc, 0);
    let all = fields(&doc);
    let names: Vec<&str> = all.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["name", "notes", "zip", "pin", "id", "address.city", "agree", "size", "country", "toppings", "go", "bare"]);
    let name = field(&all, "name");
    assert_eq!((name.kind, name.value.as_slice(), name.da.as_str()), (FieldKind::Text, &["Ada".to_string()][..], "/Helv 0 Tf 0 g"));
    assert_eq!(name.widgets[0].page, Some(0));
    assert_eq!(field(&all, "zip").max_len, Some(5));
    assert!(field(&all, "id").read_only());
    let size = field(&all, "size");
    assert_eq!(size.kind, FieldKind::Radio);
    assert_eq!(size.widgets.iter().map(|w| w.on_state.clone().unwrap()).collect::<Vec<_>>(), ["S", "L"]);
    assert!(size.value.is_empty(), "/Off is no value");
    assert_eq!(size.default, ["S"]);
    assert_eq!(field(&all, "country").options, [("ca".into(), "Canada".into()), ("fr".into(), "France".into())]);
    assert_eq!(field(&all, "toppings").kind, FieldKind::List);
    assert_eq!(field(&all, "go").kind, FieldKind::PushButton);
    assert_eq!(field(&all, "address.city").quadding, 1);
}

#[test]
fn field_flags_reject_values_outside_the_unsigned_32_bit_domain() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [] >>".into(),
        "<< /Fields [5 0 R 6 0 R 7 0 R 8 0 R 9 0 R] >>".into(),
        "<< /FT /Btn /T (valid) /Ff 65536 >>".into(),
        "<< /FT /Btn /T (negative) /Ff -1 >>".into(),
        "<< /FT /Btn /T (overflow) /Ff 4295032832 >>".into(),
        "<< /FT /Btn /T (wrong_type) /Ff (65536) >>".into(),
        "<< /FT /Btn /T (missing) >>".into(),
    ];
    let all = fields(&document(&objs));
    assert_eq!(field(&all, "valid").kind, FieldKind::PushButton);
    assert_eq!(field(&all, "valid").flags, flags::PUSH_BUTTON);
    for name in ["negative", "overflow", "wrong_type", "missing"] {
        assert_eq!(field(&all, name).kind, FieldKind::CheckBox, "{name}");
        assert_eq!(field(&all, name).flags, 0, "{name}");
    }
}

/// A `/Kids` entry that loops back (the field itself, or a field it descends from), or names a root
/// field that doesn't name this one as its `/Parent`, is not a child (ISO 32000-2 §12.7.3,
/// Table 224; §12.7.4.1, Table 226). The field keeps its other kids: here its radio buttons.
#[test]
fn kids_that_loop_back_or_are_roots_are_not_children() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),                   // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),   // 2
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 9 0 R 12 0 R 15 0 R] >>".into(), // 3
        "<< /Fields [5 0 R 7 0 R 8 0 R 10 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),       // 4
        "<< /FT /Btn /Ff 49152 /T (size) /V /Off /Kids [5 0 R 6 0 R] >>".into(),      // 5 lists itself
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /Rect [50 700 65 715] /P 3 0 R /AP << /N << /S 11 0 R /Off 11 0 R >> >> >>".into(), // 6
        "<< /FT /Btn /Ff 49152 /T (left) /V /Off /Kids [8 0 R 9 0 R] >>".into(),      // 7 lists the root 8
        "<< /FT /Btn /Ff 49152 /T (right) /V /Off /Kids [7 0 R 12 0 R] >>".into(),    // 8 lists the root 7
        "<< /Type /Annot /Subtype /Widget /Parent 7 0 R /Rect [50 650 65 665] /P 3 0 R /AP << /N << /A 11 0 R /Off 11 0 R >> >> >>".into(), // 9
        "<< /T (group) /Kids [13 0 R] >>".into(),                                     // 10
        "<< /Length 0 >>
stream

endstream"
            .into(),                          // 11
        "<< /Type /Annot /Subtype /Widget /Parent 8 0 R /Rect [50 600 65 615] /P 3 0 R /AP << /N << /B 11 0 R /Off 11 0 R >> >> >>".into(), // 12
        "<< /FT /Tx /T (inner) /Parent 10 0 R /Kids [14 0 R] >>".into(),              // 13
        "<< /FT /Tx /T (deep) /Parent 13 0 R /Kids [13 0 R 15 0 R] >>".into(),        // 14 lists its parent
        "<< /Type /Annot /Subtype /Widget /Parent 14 0 R /Rect [50 550 250 570] /P 3 0 R >>".into(), // 15
    ];
    let doc = document(&objs);
    let all = fields(&doc);
    let listed: Vec<(&str, FieldKind, Vec<ObjRef>)> =
        all.iter().map(|f| (f.name.as_str(), f.kind, f.widgets.iter().map(|w| w.obj).collect())).collect();
    let r = |num| ObjRef::new(num, 0);
    assert_eq!(
        listed,
        [
            ("size", FieldKind::Radio, vec![r(6)]),
            ("left", FieldKind::Radio, vec![r(9)]),
            ("right", FieldKind::Radio, vec![r(12)]),
            ("group.inner.deep", FieldKind::Text, vec![r(15)]),
        ]
    );
}

/// A page widget whose `/Parent` names a field is one of that field's widgets even when the
/// field's `/Kids` leave it out: a child names its parent (ISO 32000-2 §12.7.4.1, Table 226). Here
/// `radio` lists itself and one of its two widgets, and `pair` and `other` list each other (roots,
/// so not children) and none of their widgets. Each field gets every widget naming it, once.
#[test]
fn widgets_naming_a_field_that_does_not_list_them_join_it() {
    let w = |parent: u32, state: &str, y: u32| {
        format!(
            "<< /Type /Annot /Subtype /Widget /Parent {parent} 0 R /Rect [50 {y} 65 {}] /P 3 0 R /AP << /N << /{state} 10 0 R /Off 10 0 R >> >> >>",
            y + 15
        )
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 6 0 R >>".into(),                          // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),          // 2
        "<< /Type /Page /Parent 2 0 R /Annots [4 0 R 7 0 R 11 0 R 12 0 R 13 0 R] >>".into(), // 3
        w(5, "A", 700),                                                                      // 4: not in 5's /Kids
        "<< /FT /Btn /Ff 49152 /T (radio) /V /Off /Kids [5 0 R 7 0 R] >>".into(),            // 5
        "<< /Fields [5 0 R 8 0 R 9 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),                     // 6
        w(5, "B", 650),                                                                      // 7: in 5's /Kids
        "<< /FT /Btn /Ff 49152 /T (pair) /V /Off /Kids [9 0 R 11 0 R] >>".into(),            // 8 lists the root 9
        "<< /FT /Btn /Ff 49152 /T (other) /V /Off /Kids [8 0 R] >>".into(),                  // 9 lists the root 8
        "<< /Length 0 >>\nstream\n\nendstream".into(),                                       // 10
        w(8, "C", 600),                                                                      // 11: in 8's /Kids
        w(8, "D", 550),                                                                      // 12: not in 8's /Kids
        w(9, "E", 500),                                                                      // 13: not in 9's /Kids
    ];
    let doc = document(&objs);
    let (all, adopted, _) = enumerate(&doc);
    let listed: Vec<(&str, Vec<ObjRef>)> = all.iter().map(|f| (f.name.as_str(), f.widgets.iter().map(|w| w.obj).collect())).collect();
    let r = |num| ObjRef::new(num, 0);
    assert_eq!(listed, [("radio", vec![r(7), r(4)]), ("pair", vec![r(11), r(12)]), ("other", vec![r(13)])]);
    assert_eq!(adopted, 0, "no widget is read as a field of its own");
    let states: Vec<_> = field(&all, "radio").widgets.iter().filter_map(|w| w.on_state.as_deref()).collect();
    assert_eq!(states, ["B", "A"]);
}

/// Some writers leave every field out of `/Fields` and put the widgets only in the page
/// annotations: the tree walk alone finds nothing, and Acrobat and the browsers fill them anyway.
/// The pages' widgets are adopted as fields, after the listed tree fields.
#[test]
fn fields_listed_only_on_the_pages_are_adopted() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),                 // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(), // 2
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 10 0 R 11 0 R 13 0 R 14 0 R 15 0 R] >>".into(), // 3
        "<< /Fields [5 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 6 0 R >> >> >>".into(), // 4
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (listed) /V (keep) /Rect [50 700 250 720] /P 3 0 R >>".into(), // 5
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(), // 6
        "null".into(),                                                              // 7
        "null".into(),                                                              // 8
        "null".into(),                                                              // 9
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (alpha) /V (one) /Rect [50 600 250 620] /P 3 0 R >>".into(), // 10
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (beta) /DA (/Helv 9 Tf 0 g) /Rect [50 560 250 580] /P 3 0 R >>".into(), // 11
        "<< /FT /Tx /T (pair) /Kids [13 0 R 14 0 R] >>".into(),                     // 12 unlisted parent field
        "<< /Type /Annot /Subtype /Widget /Parent 12 0 R /Rect [50 500 150 520] /P 3 0 R >>".into(), // 13 its widget
        "<< /Type /Annot /Subtype /Widget /Parent 12 0 R /Rect [50 460 150 480] /P 3 0 R >>".into(), // 14 its other widget
        "<< /Type /Annot /Subtype /Widget /Rect [400 700 415 715] /P 3 0 R >>".into(), // 15 no /FT, /T or /Parent: not a field
    ];
    let mut doc = document(&objs);
    assert_combined_matches_legacy(&doc, 3);
    let all = fields(&doc);
    let names: Vec<&str> = all.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["listed", "alpha", "beta", "pair"]);
    assert_eq!(adopted_page_fields(&doc), 3);
    let alpha = field(&all, "alpha");
    assert_eq!((alpha.kind, alpha.value.as_slice(), alpha.widgets[0].page), (FieldKind::Text, &["one".to_string()][..], Some(0)));
    assert_eq!(field(&all, "beta").da, "/Helv 9 Tf 0 g");
    assert_eq!(field(&all, "pair").widgets.len(), 2, "one field carries both widgets");
    // They are filled and keep the value across a save.
    set_value(&mut doc, "beta", &FieldValue::Text("typed".into())).unwrap();
    assert!(ap(&doc, &field(&fields(&doc), "beta").widgets[0]).contains("typed"));
    let doc = reopen(&doc);
    assert_eq!(field(&fields(&doc), "beta").value, ["typed"]);
    // Without a /Fields list at all, everything on the pages is adopted.
    let mut objs = objs;
    objs[3] = "<< /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 6 0 R >> >> >>".into();
    let doc = document(&objs);
    assert_combined_matches_legacy(&doc, 4);
    let all = fields(&doc);
    let names: Vec<&str> = all.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["listed", "alpha", "beta", "pair"]);
    assert_eq!(adopted_page_fields(&doc), 4);
}

/// A widget whose `/Parent` names an object the file doesn't hold, or one that isn't a dictionary,
/// has no parent: the reference reads as `null`, the same as an absent entry (ISO
/// 32000-2 §7.3.9). It is adopted as a field of its own, under its own name, and can be filled.
#[test]
fn a_widget_whose_parent_is_missing_is_a_field_of_its_own() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),                       // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),       // 2
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 7 0 R 8 0 R] >>".into(),             // 3
        "<< /Fields [] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 6 0 R >> >> >>".into(), // 4
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (city) /V (Oslo) /Parent 40 0 R /Rect [50 700 250 720] /P 3 0 R >>".into(), // 5 parent not in the file
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),                              // 6
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (zip) /Parent 9 0 R /Rect [50 660 250 680] /P 3 0 R >>".into(), // 7 parent is no dictionary
        "<< /Type /Annot /Subtype /Widget /Parent 40 0 R /Rect [400 700 415 715] /P 3 0 R >>".into(),                // 8 no /FT or /T: not a field
        "[1 2 3]".into(),                                                                                            // 9
    ];
    let mut doc = document(&objs);
    assert_combined_matches_legacy(&doc, 2);
    let all = fields(&doc);
    let names: Vec<&str> = all.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["city", "zip"]);
    let city = field(&all, "city");
    assert_eq!(
        (city.kind, city.value.as_slice(), city.widgets.len(), city.widgets[0].page),
        (FieldKind::Text, &["Oslo".to_string()][..], 1, Some(0))
    );
    set_value(&mut doc, "zip", &FieldValue::Text("0150".into())).unwrap();
    let doc = reopen(&doc);
    assert_eq!(field(&fields(&doc), "zip").value, ["0150"]);
}

/// pdf-lib and other writers give radio groups and check boxes an `/Opt` array and name the on
/// states by position (`/0`, `/1`): the export values select them, as in Acrobat.
#[test]
fn opt_export_values_select_button_states() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),                                                // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),                                 // 2
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R] >>".into(),                                       // 3
        "<< /Fields [5 0 R 8 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),                                                 // 4
        "<< /FT /Btn /T (ship) /Ff 49152 /Opt [(Post) (Pick-up)] /V /Off /Kids [6 0 R 7 0 R] >>".into(),            // 5 radio
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /AS /Off /Rect [100 700 115 715] /P 3 0 R /AP << /N << /0 9 0 R /Off 10 0 R >> >> >>".into(), // 6
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /AS /Off /Rect [200 700 215 715] /P 3 0 R /AP << /N << /1 9 0 R /Off 10 0 R >> >> >>".into(), // 7
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (terms) /Opt [(Accepted)] /V /Off /AS /Off /Rect [100 650 115 665] /P 3 0 R /AP << /N << /0 9 0 R /Off 10 0 R >> >> >>".into(), // 8 check box
        "<< /Length 0 >>\nstream\n\nendstream".into(),                                                              // 9
        "<< /Length 0 >>\nstream\n\nendstream".into(),                                                              // 10
    ];
    let mut doc = document(&objs);
    let all = fields(&doc);
    let ship = field(&all, "ship");
    assert_eq!((0..2).map(|i| ship.export_of(i)).collect::<Vec<_>>(), [Some("Post"), Some("Pick-up")]);
    assert_eq!((ship.state_for("Pick-up"), ship.state_for("1"), ship.state_for("Courier")), (Some("1"), Some("1"), None));
    set_value(&mut doc, "ship", &FieldValue::Radio(Some("Pick-up".into()))).unwrap();
    set_value(&mut doc, "terms", &FieldValue::Text("Accepted".into())).unwrap();
    let mut doc = reopen(&doc);
    let all = fields(&doc);
    let ship = field(&all, "ship");
    assert_eq!(ship.value, ["1"]);
    assert_eq!(ship.export_for_state("1"), "Pick-up");
    assert_eq!(ship.widgets.iter().map(|w| w.state.as_deref()).collect::<Vec<_>>(), [Some("Off"), Some("1")]);
    assert_eq!(field(&all, "terms").value, ["0"]);
    let err = set_value(&mut doc, "ship", &FieldValue::Radio(Some("Courier".into()))).unwrap_err();
    assert!(err.to_string().contains("options: Post, Pick-up"), "{err}");
}

/// Export values that are themselves numbers (`/Opt [(1) (2)]`, as static XFA forms write their
/// items) name the buttons in `/Opt` order when read as export values, though `1` is also the
/// second button's on-state name (`/0`, `/1` by position; ISO 32000-2 Table 230).
#[test]
fn numeric_opt_export_values_name_their_own_buttons() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R] >>".into(),
        "<< /Fields [5 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
        "<< /FT /Btn /T (lang) /Ff 49152 /Opt [(1) (2)] /V /Off /Kids [6 0 R 7 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /AS /Off /Rect [100 700 115 715] /P 3 0 R /AP << /N << /0 8 0 R /Off 8 0 R >> >> >>".into(),
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /AS /Off /Rect [200 700 215 715] /P 3 0 R /AP << /N << /1 8 0 R /Off 8 0 R >> >> >>".into(),
        "<< /Length 0 >>\nstream\n\nendstream".into(),
    ];
    let doc = document(&objs);
    let all = fields(&doc);
    let lang = field(&all, "lang");
    assert_eq!((lang.state_for_export("1"), lang.state_for_export("2")), (Some("0"), Some("1")));
    // A state name no export value matches still names its button; anything else names none.
    assert_eq!((lang.state_for_export("0"), lang.state_for_export("3")), (Some("0"), None));
    // On-state names keep their meaning where the caller has one (a click sends the state).
    assert_eq!(lang.state_for("1"), Some("1"));
}

/// What fits a text field is measured as its appearance draws it: in the field's own font (its
/// `/DR` font, Helvetica where that can't show the text), inside the border and padding, at its
/// size, wrapped for multi-line, at the smallest automatic size, as asterisks for a password,
/// and without a limit for a comb field.
#[test]
fn a_text_field_says_what_fits_it_as_its_appearance_draws_it() {
    // Each widget is 100 x 20 pt (multi-line: 100 x 40 pt) with no border: 96 pt inside the 2 pt
    // padding (36 pt high for the multi-line one).
    let tx = |name: &str, da: &str, ff: u32, extra: &str, top: i32, h: i32| {
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /DA ({da}) /Ff {ff}{extra} /Rect [50 {} 150 {top}] /P 3 0 R >>", top - h)
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [7 0 R 8 0 R 9 0 R 10 0 R 11 0 R 12 0 R] >>".into(),
        "<< /Fields [7 0 R 8 0 R 9 0 R 10 0 R 11 0 R 12 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R /Cour 6 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".into(),
        tx("one", "/Helv 12 Tf 0 g", 0, "", 780, 20),
        tx("auto", "/Helv 0 Tf 0 g", 0, "", 750, 20),
        tx("many", "/Helv 12 Tf 0 g", flags::MULTILINE, "", 720, 40),
        tx("cour", "/Cour 12 Tf 0 g", 0, "", 670, 20),
        tx("pin", "/Helv 12 Tf 0 g", flags::PASSWORD, "", 640, 20),
        tx("comb", "/Helv 12 Tf 0 g", flags::COMB, " /MaxLen 5", 610, 20),
    ];
    let doc = document(&objs);
    let all = fields(&doc);
    let tb = |name: &str| {
        let f = field(&all, name);
        appearance::text_box(&doc, f, &f.widgets[0])
    };
    let helv = |s: &str, size: f64| pdfcraft_fonts::helvetica_width(s, size);
    // Single line at 12 pt: as wide as the 96 pt inside, and no wider.
    let fits_12: String = std::iter::repeat_n('W', (96.0 / helv("W", 12.0)) as usize).collect();
    assert!(tb("one").fits(&fits_12) && !tb("one").fits(&format!("{fits_12}W")), "{}", fits_12.len());
    // An automatic size shrinks first: full only when 4 pt no longer fits.
    let fits_4: String = std::iter::repeat_n('W', (96.0 / helv("W", 4.0)) as usize).collect();
    assert!(!tb("one").fits(&fits_4) && tb("auto").fits(&fits_4) && !tb("auto").fits(&format!("{fits_4}W")));
    // Multi-line: lines of 12 x 1.15 pt each in 36 pt, so two lines fit and three don't.
    assert!(tb("many").fits("one\ntwo") && !tb("many").fits("one\ntwo\nthree"));
    let two_lines_of_words = "word ".repeat(((96.0 / helv("word ", 12.0)) as usize) * 2);
    assert!(tb("many").fits(two_lines_of_words.trim_end()) && !tb("many").fits(&format!("{two_lines_of_words}word")));
    // The field's own font: narrow i's that Helvetica fits are too wide in Courier (600/1000 em).
    let i_s: String = std::iter::repeat_n('i', 14).collect();
    assert!(tb("one").fits(&i_s) && !tb("cour").fits(&i_s), "Courier is 0.6 em a character: {}", 14.0 * 0.6 * 12.0);
    // A password is drawn, so measured, as asterisks.
    let thirty_i: String = std::iter::repeat_n('i', 30).collect();
    assert!(tb("one").fits(&thirty_i) && !tb("pin").fits(&thirty_i), "{} pt of asterisks", helv(&"*".repeat(30), 12.0));
    // A comb field's cells bound it, not its width.
    assert!(tb("comb").fits(&"W".repeat(50)));
}

/// #4339 review: a multi-line field is full when its appearance stops drawing lines (a line is
/// drawn while its descent stays inside the border), not when `lines x size x 1.15` outgrows the
/// padded height: a 16 pt field at 12 pt draws one line.
#[test]
fn a_short_multiline_field_takes_the_one_line_it_draws() {
    let tx = |name: &str, extra: &str, h: i32| {
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /DA (/Helv 12 Tf 0 g) /Ff {}{extra} /Rect [50 {} 150 700] /P 3 0 R >>",
            flags::MULTILINE,
            700 - h
        )
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R] >>".into(),
        "<< /Fields [6 0 R 7 0 R] /DA (/Helv 12 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        tx("plain", "", 16),
        tx("boxed", " /MK << /BC [0] >>", 16),
    ];
    let doc = document(&objs);
    let all = fields(&doc);
    let tb = |name: &str| {
        let f = field(&all, name);
        appearance::text_box(&doc, f, &f.widgets[0])
    };
    assert!(tb("plain").fits("one line") && !tb("plain").fits("one\ntwo"));
    // A 1 pt border takes 1 pt from each side: the line's descent then falls outside it.
    assert!(!tb("boxed").fits("one line"));
}

/// A multi-line field narrower than one glyph: wrapping can't break inside a character, so the
/// appearance cuts that character at the sides (`Overflow::Wide`), and `fits` must say so too.
#[test]
fn a_multiline_field_rejects_a_glyph_wider_than_the_field() {
    // 12 x 40 pt with no border: 8 pt inside the 2 pt padding. At 12 pt Helvetica a W is 11.3 pt
    // wide and an i 2.7 pt.
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [6 0 R] /DA (/Helv 12 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (thin) /V (W) /DA (/Helv 12 Tf 0 g) /Ff {} /Rect [50 660 62 700] /P 3 0 R >>",
            flags::MULTILINE
        ),
    ];
    let doc = document(&objs);
    let all = fields(&doc);
    let f = field(&all, "thin");
    let tb = appearance::text_box(&doc, f, &f.widgets[0]);
    assert!(tb.fits("i") && tb.fits("i\ni"));
    assert!(matches!(appearance::value_overflow(&doc, f, &f.widgets[0]), Some(appearance::Overflow::Wide { .. })));
    assert!(!tb.fits("W") && !tb.fits("iW"));
}

/// An edit to a field that doesn't scroll keeps as much of what it inserted as fits, wherever the
/// caret was, and always keeps a deletion.
#[test]
fn an_edit_to_a_full_field_keeps_what_fits() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R] >>".into(),
        "<< /Fields [5 0 R] /DA (/Helv 12 Tf 0 g) >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (one) /DA (/Helv 12 Tf 0 g) /Rect [50 760 150 780] /P 3 0 R >>".into(),
    ];
    let doc = document(&objs);
    let all = fields(&doc);
    let f = field(&all, "one");
    let tb = appearance::text_box(&doc, f, &f.widgets[0]);
    // Typing in the middle of "Short": the X's go in until the field is full, the end stays.
    let typed = format!("Sh{}ort", "X".repeat(40));
    let (kept, caret) = tb.fitted_edit("Short", &typed);
    let xs = kept.chars().filter(|c| *c == 'X').count();
    assert!(kept.starts_with("ShX") && kept.ends_with("Xort") && xs < 40, "{kept}");
    assert!(tb.fits(&kept) && !tb.fits(&format!("Sh{}ort", "X".repeat(xs + 1))), "as many as fit: {xs}");
    assert_eq!(caret, 2 + xs, "the caret after the last X kept");
    // What fits is kept whole.
    assert_eq!(tb.fitted_edit("Short", "Shorter"), ("Shorter".to_string(), 7));
    // A deletion is kept even from text that already overflows (set by a script, say).
    let long = "W".repeat(20);
    assert!(!tb.fits(&long));
    assert_eq!(tb.fitted_edit(&long, &"W".repeat(19)), ("W".repeat(19), 19));
    // Replacing a selection with too much keeps the removal and what fits of the replacement.
    let (kept, _) = tb.fitted_edit("Short", &format!("S{}t", "W".repeat(30)));
    assert!(kept.starts_with("SW") && kept.ends_with('t') && tb.fits(&kept), "{kept}");
}

/// When the field's own font can't show a character of a paste, the text from there on is drawn
/// in Helvetica, which can be narrower: the longest part that fits may come after that point, and
/// is still the one kept.
#[test]
fn an_edit_keeps_the_longest_part_that_fits_across_a_change_of_font() {
    // A subset font holding only A, 1 em wide: 12 pt an A at 12 pt, against Helvetica's 8 pt.
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [6 0 R] /DA (/Wide 12 Tf 0 g) /DR << /Font << /Wide 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /ABCDEF+Wide /FirstChar 65 /LastChar 65 /Widths [1000] /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (one) /DA (/Wide 12 Tf 0 g) /Rect [50 760 150 780] /P 3 0 R >>".into(),
    ];
    let doc = document(&objs);
    let all = fields(&doc);
    let f = field(&all, "one");
    let tb = appearance::text_box(&doc, f, &f.widgets[0]);
    // 96 pt inside: 8 A's in the subset font, or 11 characters (8.004 pt each) once a B brings
    // Helvetica in.
    assert!(tb.fits(&"A".repeat(8)) && !tb.fits(&"A".repeat(9)));
    let pasted = format!("{}B{}", "A".repeat(10), "A".repeat(30));
    let (kept, caret) = tb.fitted_edit("", &pasted);
    assert_eq!(kept, format!("{}B", "A".repeat(10)), "the 11 characters that fit in Helvetica, not the 8 before the B");
    assert!(!tb.fits(&format!("{}BA", "A".repeat(10))), "and no more");
    assert_eq!(caret, 11);
}

/// A check box laid out for a round XFA check button (`/PCXfaRound true`) draws its background
/// and border as a circle inside the widget, inset by half the border so the stroke stays in,
/// or a disc when the border is as wide as the circle (an underline stays one); one without the
/// key keeps its rectangle.
#[test]
fn a_round_xfa_check_button_draws_a_round_background_and_border() {
    let widget = |name: &str, extra: &str| {
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Btn /T ({name}) /Rect [50 700 70 720] /P 3 0 R /MK << /BG [0.8 0.85 1] /BC [1 0 0] >> /BS << /W 1 /S /S >>{extra} >>"
        )
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R 7 0 R 8 0 R 9 0 R] >>".into(),
        "<< /Fields [5 0 R 6 0 R 7 0 R 8 0 R 9 0 R] >>".into(),
        widget("round", " /PCXfaRound true"),
        widget("square", ""),
        widget("dashed", " /PCXfaRound true /BS << /W 2 /S /D >>").replace("/BS << /W 1 /S /S >>", ""),
        widget("thick", " /PCXfaRound true /BS << /W 30 /S /S >>").replace("/BS << /W 1 /S /S >>", ""),
        widget("underlined", " /PCXfaRound true /BS << /W 1 /S /U >>").replace("/BS << /W 1 /S /S >>", ""),
    ];
    let mut doc = document(&objs);
    for name in ["round", "square", "dashed", "thick", "underlined"] {
        redraw_field(&mut doc, name).unwrap();
    }
    // The Off state: only the frame.
    let off = |name: &str| {
        let all = fields(&doc);
        let w = field(&all, name).widgets[0].obj;
        let wd = doc.get(w).as_dict().cloned().unwrap();
        let n = doc.resolve(wd.get(b"AP").unwrap().as_dict().unwrap().get(b"N").unwrap());
        let r = n.as_dict().unwrap().reference(b"Off").expect("an Off appearance");
        let Object::Stream(s) = &*doc.get(r) else { panic!("Off is a stream") };
        String::from_utf8_lossy(&s.decoded().unwrap()).into_owned()
    };
    let round = off("round");
    assert!(!round.contains(" re "), "no rectangle: {round}");
    assert!(round.contains("0.8 0.85 1 rg\n20 10 m"), "the background is a disc as wide as the box: {round}");
    assert!(round.contains("1 0 0 RG\n1 w\n19.5 10 m") && round.contains(" c S"), "the border is a circle inset by half its width: {round}");
    let square = off("square");
    assert!(square.contains("0 0 20 20 re f") && square.contains("re S"), "a square box keeps its rectangle: {square}");
    let dashed = off("dashed");
    assert!(dashed.contains("[3] 0 d\n19 10 m"), "a dashed round border stays dashed: {dashed}");
    // A border wider than the 20pt circle fills it: a disc in the border's colour, no stroke.
    let thick = off("thick");
    assert!(thick.contains("1 0 0 rg\n20 10 m") && !thick.contains(" S\n"), "a border as wide as the circle is a disc: {thick}");
    // An underline stays the bottom edge, under a round background.
    let underlined = off("underlined");
    assert!(underlined.contains("1 0 0 RG\n1 w\n0 0.5 m 20 0.5 l S"), "an underline stays an underline: {underlined}");
}

/// Issue #1323: a text field without a format keeps a whitespace-only value as typed; only an
/// empty value clears it.
#[test]
fn whitespace_only_text_is_kept_in_a_field_without_a_format() {
    for value in [" ", "\t", "\u{a0}"] {
        let mut doc = fixture();
        set_value(&mut doc, "name", &FieldValue::Text(value.into())).unwrap();
        let doc = reopen(&doc);
        assert_eq!(field(&fields(&doc), "name").value, [value], "{value:?}");
    }
    let mut doc = fixture();
    set_value(&mut doc, "name", &FieldValue::Text(String::new())).unwrap();
    assert!(field(&fields(&reopen(&doc)), "name").value.is_empty());
}

#[test]
fn text_fields_get_new_appearances() {
    let mut doc = fixture();
    set_value(&mut doc, "name", &FieldValue::Text("Grace (Hopper)".into())).unwrap();
    set_value(&mut doc, "notes", &FieldValue::Text("A long note that has to wrap over several lines of the box".into())).unwrap();
    set_value(&mut doc, "zip", &FieldValue::Text("12345".into())).unwrap();
    set_value(&mut doc, "pin", &FieldValue::Text("1234".into())).unwrap();
    set_value(&mut doc, "address.city", &FieldValue::Text("Zürich".into())).unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    assert_eq!(field(&all, "name").value, ["Grace (Hopper)"]);
    let name_ap = ap(&doc, &field(&all, "name").widgets[0]);
    assert!(name_ap.contains("/Tx BMC") && name_ap.contains("EMC"), "{name_ap}");
    assert!(name_ap.contains("(Grace \\(Hopper\\)) Tj"), "{name_ap}");
    assert!(name_ap.contains("1 1 0.9 rg"), "background from /MK: {name_ap}");
    let notes = ap(&doc, &field(&all, "notes").widgets[0]);
    assert!(notes.matches(" Tj").count() >= 2, "wrapped: {notes}");
    assert!(notes.contains("/Helv 10 Tf") && notes.contains("0 0 1 rg"));
    let zip = ap(&doc, &field(&all, "zip").widgets[0]);
    assert_eq!(zip.matches(" Tj").count(), 5, "one cell per character: {zip}");
    let pin = ap(&doc, &field(&all, "pin").widgets[0]);
    assert!(pin.contains("(****) Tj") && !pin.contains("1234"), "{pin}");
    // WinAnsi bytes for non-ASCII text.
    let w = &field(&all, "address.city").widgets[0];
    let n = doc.get(w.obj).as_dict().unwrap().get(b"AP").unwrap().as_dict().unwrap().reference(b"N").unwrap();
    let Object::Stream(s) = &*doc.get(n) else { panic!() };
    let raw = s.decoded().unwrap();
    assert!(raw.windows(8).any(|x| x == b"(Z\xfcrich)"));
}

/// Acrobat regenerates only the `/Tx BMC` block when it redraws a text field, so background and
/// border must live inside it rather than immediately before it (#1613).
fn marked_content_borders_field(appearance: &str, label: &str) {
    let start = appearance.find("/Tx BMC").expect("no /Tx BMC");
    let marked = appearance[start..].split_once("EMC").expect("no matching EMC").0;
    assert!(marked.contains("1 1 0.9 rg"), "background inside /Tx BMC: {appearance} {label}");
    assert!(marked.contains("0 0 0 RG\n1 w\n0.5 0.5 199 19 re S"), "border inside /Tx BMC: {appearance} {label}");
}

#[test]
fn text_and_date_fields_keep_background_and_border_inside_marked_content() {
    let mut doc = one_page();
    add_field(&mut doc, 0, [50.0, 700.0, 250.0, 720.0], &NewField::Text { multiline: false }, Some("name")).unwrap();
    add_field(&mut doc, 0, [50.0, 660.0, 250.0, 680.0], &NewField::Date, Some("due")).unwrap();
    let props = || FieldProps {
        look: Some(Look {
            border: Some([0.0; 3]),
            fill: Some([1.0, 1.0, 0.9]),
            width: 1.0,
            style: BorderStyle::Solid,
            text: [0.0, 0.0, 0.0],
            font: FieldFont::Helvetica,
        }),
        ..FieldProps::default()
    };
    set_props(&mut doc, "name", &props()).unwrap();
    set_props(&mut doc, "due", &props()).unwrap();
    set_value(&mut doc, "name", &FieldValue::Text("Ada".into())).unwrap();
    set_value(&mut doc, "due", &FieldValue::Text("10/14/2026".into())).unwrap();
    let name_ap = ap(&doc, &field(&fields(&doc), "name").widgets[0]);
    let due_ap = ap(&doc, &field(&fields(&doc), "due").widgets[0]);
    marked_content_borders_field(&name_ap, "text field");
    marked_content_borders_field(&due_ap, "date field");
    assert!(name_ap.contains("(Ada) Tj"), "{name_ap}");
    assert!(due_ap.contains("(10/14/2026) Tj"), "{due_ap}");
    assert!(!need_appearances(&doc), "drawable ASCII fields do not ask other viewers to redraw");
}

#[test]
fn existing_field_font_encoding_keeps_italian_punctuation_visible() {
    // ReportLab-style Helvetica: an indirect encoding dictionary with PDFDoc-like Differences.
    // WinAnsi 0x92/0x97 would show trademark/Scaron in this font, not quoteright/emdash.
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [6 0 R] /DA (/Helv 12 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding 7 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (localita) /Rect [50 700 450 730] /P 3 0 R >>".into(),
        "<< /Type /Encoding /Differences [39 /quotesingle 96 /grave 132 /emdash 144 /quoteright 146 /trademark 151 /Scaron 224 /agrave] >>".into(),
    ];
    let mut doc = document(&objs);
    let original_font = doc.get(ObjRef::new(5, 0)).as_ref().clone();
    let value = "Città Sant’Angelo — qualità";
    set_value(&mut doc, "localita", &FieldValue::Text(value.into())).unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    let f = field(&all, "localita");
    assert_eq!(f.value, [value], "the stored value and the drawn text must agree");
    let (font, lines) = appearance_text(&doc, &f.widgets[0], b"Helv");
    assert_eq!(font, original_font, "keep the existing field's font and encoding");
    let metrics = pdfcraft_fonts::pdf::Metrics::from_dict(&doc, font.as_dict().unwrap());
    let shown = lines.concat();
    assert_eq!(metrics.decode(&shown), value, "decode the appearance with its actual font");
    assert_eq!(shown, b"Citt\xe0 Sant\x90Angelo \x84 qualit\xe0");
}

#[test]
fn unavailable_glyph_uses_an_appearance_font_without_changing_the_source_font() {
    // A subset font with only A cannot draw the newly entered accented text. Replacing its
    // encoding would corrupt every existing use of that font, so only the appearance falls back.
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [6 0 R] /DA (/Original 12 Tf 0 g) /DR << /Font << /Original 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /ABCDEF+Custom /FirstChar 65 /LastChar 65 /Widths [600] /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (localita) /Rect [50 700 450 730] /P 3 0 R >>".into(),
    ];
    let mut doc = document(&objs);
    let original_font = doc.get(ObjRef::new(5, 0)).as_ref().clone();
    let value = "Città Sant’Angelo — qualità";
    set_value(&mut doc, "localita", &FieldValue::Text(value.into())).unwrap();
    let doc = reopen(&doc);
    assert_eq!(doc.get(ObjRef::new(5, 0)).as_ref(), &original_font);
    let all = fields(&doc);
    let f = field(&all, "localita");
    assert_eq!(f.value, [value]);
    let (font, lines) = appearance_text(&doc, &f.widgets[0], b"Helv");
    let font = font.as_dict().unwrap();
    assert_eq!(font.name(b"BaseFont"), Some(&b"Helvetica"[..]));
    assert_eq!(font.name(b"Encoding"), Some(&b"WinAnsiEncoding"[..]));
    let metrics = pdfcraft_fonts::pdf::Metrics::from_dict(&doc, font);
    let shown = lines.concat();
    assert_eq!(metrics.decode(&shown), value);
    assert_eq!(shown, b"Citt\xe0 Sant\x92Angelo \x97 qualit\xe0");
}

#[test]
fn multiline_wrapping_keeps_encodable_text_without_requiring_ascii_space() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [6 0 R] /DA (/Helv 12 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding 7 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (localita) /Ff 4096 /Rect [50 500 130 550] /P 3 0 R >>".into(),
        "<< /Type /Encoding /Differences [32 /.notdef 144 /quoteright 160 /nbspace 224 /agrave] >>".into(),
    ];
    let mut doc = document(&objs);
    let original_font = doc.get(ObjRef::new(5, 0)).as_ref().clone();
    // NBSP remains part of the word; wrapping splits it by character without adding spaces.
    let value = "Città\u{a0}Sant’Angelo\nqualità";
    set_value(&mut doc, "localita", &FieldValue::Text(value.into())).unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    let f = field(&all, "localita");
    assert_eq!(f.value, [value]);
    let (font, lines) = appearance_text(&doc, &f.widgets[0], b"Helv");
    assert_eq!(font, original_font);
    assert!(lines.len() >= 3 && lines.iter().all(|line| !line.is_empty()));
    let metrics = pdfcraft_fonts::pdf::Metrics::from_dict(&doc, font.as_dict().unwrap());
    assert_eq!(metrics.decode(&lines.concat()), value.replace('\n', ""));
}

/// A field drawn in its `/DR` font is laid out with that font's widths, not Helvetica's (#2894):
/// Courier is 0.6 em a character, so 10 pt text holds 94 to a line in a 564 pt box, and a
/// right-aligned value ends at the padding in Courier and in Times.
#[test]
fn reused_standard_fonts_wrap_and_align_with_their_own_widths() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [7 0 R 8 0 R 9 0 R] >>".into(),
        "<< /Fields [7 0 R 8 0 R 9 0 R] /DA (/Cour 10 Tf 0 g) /DR << /Font << /Cour 5 0 R /TiRo 6 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Roman /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (notes) /Rect [21 537 591 722] /Ff 4096 /DA (/Cour 10 Tf 0 g) /MK << /BC [0 0 0] >> /P 3 0 R >>"
            .into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (code) /Q 2 /Rect [21 500 221 520] /DA (/Cour 10 Tf 0 g) /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (initials) /Q 2 /Rect [21 470 221 490] /DA (/TiRo 10 Tf 0 g) /P 3 0 R >>".into(),
    ];
    let mut doc = document(&objs);
    let value = "The quick brown fox jumps over the lazy dog, then it runs into the field and keeps on going well past the right edge of the box. Every line here is plain mixed-case ASCII text in Courier at 10 points.";
    set_value(&mut doc, "notes", &FieldValue::Text(value.into())).unwrap();
    set_value(&mut doc, "code", &FieldValue::Text("iiii".into())).unwrap();
    set_value(&mut doc, "initials", &FieldValue::Text("iiii".into())).unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    let (_, lines) = appearance_text(&doc, &field(&all, "notes").widgets[0], b"Cour");
    let lengths: Vec<usize> = lines.iter().map(Vec::len).collect();
    assert!(lengths.iter().all(|&l| l <= 94), "every line fits the box in Courier: {lengths:?}");
    assert!(lengths[0] > 85, "and the first is not wrapped early: {lengths:?}");
    // Where each right-aligned value starts: the box is 200 pt with 2 pt padding, so `iiii` ends
    // at 198 and starts 24 pt (Courier) or 11.12 pt (Times) before it, against 8.88 in Helvetica.
    let start = |name: &str| {
        let w = &field(&all, name).widgets[0];
        let n = doc.get(w.obj).as_dict().unwrap().get(b"AP").unwrap().as_dict().unwrap().reference(b"N").unwrap();
        let Object::Stream(s) = &*doc.get(n) else { panic!() };
        let tm = pdfcraft_content::parse(&s.decoded().unwrap()).ops.into_iter().find(|op| op.is("Tm")).unwrap();
        tm.operands[4].as_f64().unwrap()
    };
    assert!((start("code") - 174.0).abs() < 1e-3, "Courier: {}", start("code"));
    assert!((start("initials") - 186.88).abs() < 1e-3, "Times: {}", start("initials"));
}

/// A standard-14 font whose `/Differences` swap A and W draws `AAAA` with code 87, so it is
/// measured as four A's (0.667 em), not as the W that code has in WinAnsi. The same remap with
/// `/Widths` takes the width the font gives code 87, here 0.5 em.
#[test]
fn remapped_standard_fonts_are_measured_by_the_glyph_each_code_draws() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 612 792] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [7 0 R 8 0 R] >>".into(),
        "<< /Fields [7 0 R 8 0 R] /DA (/Dif 10 Tf 0 g) /DR << /Font << /Dif 5 0 R /DifW 6 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << /BaseEncoding /WinAnsiEncoding /Differences [65 /W 87 /A] >> >>"
            .into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /FirstChar 87 /LastChar 87 /Widths [500] /Encoding << /BaseEncoding /WinAnsiEncoding /Differences [65 /W 87 /A] >> >>"
            .into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (std) /Q 2 /Rect [21 500 221 520] /DA (/Dif 10 Tf 0 g) /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (widths) /Q 2 /Rect [21 470 221 490] /DA (/DifW 10 Tf 0 g) /P 3 0 R >>".into(),
    ];
    let mut doc = document(&objs);
    set_value(&mut doc, "std", &FieldValue::Text("AAAA".into())).unwrap();
    set_value(&mut doc, "widths", &FieldValue::Text("AAAA".into())).unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    assert_eq!(appearance_text(&doc, &field(&all, "std").widgets[0], b"Dif").1, vec![b"WWWW".to_vec()], "A is drawn by code 87");
    let start = |name: &str| {
        let w = &field(&all, name).widgets[0];
        let n = doc.get(w.obj).as_dict().unwrap().get(b"AP").unwrap().as_dict().unwrap().reference(b"N").unwrap();
        let Object::Stream(s) = &*doc.get(n) else { panic!() };
        let tm = pdfcraft_content::parse(&s.decoded().unwrap()).ops.into_iter().find(|op| op.is("Tm")).unwrap();
        tm.operands[4].as_f64().unwrap()
    };
    // The text ends at 198 (200 pt box, 2 pt padding): 26.68 pt of A's, or 20 pt by /Widths.
    assert!((start("std") - 171.32).abs() < 1e-3, "no /Widths: {}", start("std"));
    assert!((start("widths") - 178.0).abs() < 1e-3, "/Widths: {}", start("widths"));
}

#[test]
fn japanese_choices_use_the_unicode_cid_font() {
    // A choice field whose /DA names a non-embedded CID font with a predefined Unicode CMap
    // (UniJIS-UTF16-H). Selecting 令 must draw it in that font, not "?" in Helvetica.
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [8 0 R 9 0 R 10 0 R] >>".into(),
        "<< /Fields [8 0 R 9 0 R 10 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R /HeiseiMin-W3 6 0 R /Emb 7 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Font /Subtype /Type0 /BaseFont /HeiseiMin-W3 /Encoding /UniJIS-UTF16-H /DescendantFonts [<< /Type /Font /Subtype /CIDFontType0 /BaseFont /HeiseiMin-W3 /CIDSystemInfo << /Registry (Adobe) /Ordering (Japan1) /Supplement 6 >> >>] >>".into(),
        "<< /Type /Font /Subtype /Type0 /BaseFont /ABCDEF+Subset /Encoding /Identity-H /DescendantFonts [] >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (era) /Ff 131072 /DA (/HeiseiMin-W3 10 Tf 0 g) /Q 1 /Opt [<FEFF3000> <FEFF660E> <FEFF4EE4>] /V <FEFF3000> /Rect [50 700 80 715] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (address) /Ff 4096 /DA (/HeiseiMin-W3 10 Tf 0 g) /Rect [50 600 100 680] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (subset) /DA (/Emb 10 Tf 0 g) /Rect [50 500 100 520] /P 3 0 R >>".into(),
    ];
    let mut doc = document(&objs);
    assert_eq!(field(&fields(&doc), "era").options.get(2), Some(&("令".to_string(), "令".to_string())));
    set_value(&mut doc, "era", &FieldValue::Text("令".into())).unwrap();
    set_value(&mut doc, "address", &FieldValue::Text("日本語のテキスト入力欄です".into())).unwrap();
    // An Identity-H subset can't be addressed by Unicode: Helvetica stands in, and can't draw 令.
    // The value is kept, drawn as `??`, marked, and other viewers are asked to redraw the form.
    set_value(&mut doc, "subset", &FieldValue::Text("令和".into())).unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    assert_eq!(field(&all, "era").value, ["令"]);
    let raw = |name: &str| {
        let w = &field(&all, name).widgets[0];
        let n = doc.get(w.obj).as_dict().unwrap().get(b"AP").unwrap().as_dict().unwrap().reference(b"N").unwrap();
        let Object::Stream(s) = &*doc.get(n) else { panic!() };
        let fonts = doc.resolve(s.dict.get(b"Resources").unwrap()).as_dict().unwrap().get(b"Font").map(|f| doc.resolve(f)).unwrap();
        let fonts: Vec<String> = fonts.as_dict().unwrap().iter().map(|(k, _)| String::from_utf8_lossy(k).into_owned()).collect();
        (s.decoded().unwrap(), fonts)
    };
    let utf16 = |t: &str| t.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    let (era, era_fonts) = raw("era");
    assert!(era.windows(4).any(|x| x == b"(N\xe4)"), "令 as UTF-16BE: {}", String::from_utf8_lossy(&era));
    assert!(String::from_utf8_lossy(&era).contains("/HeiseiMin-W3 10 Tf"));
    assert!(!era.windows(3).any(|x| x == b"(?)"), "no WinAnsi fallback");
    assert_eq!(era_fonts, ["HeiseiMin-W3"]);
    // Multiline Japanese wraps by character at about one em each (50 pt wide, 10 pt type).
    let (addr, _) = raw("address");
    let addr_text = String::from_utf8_lossy(&addr);
    assert!(addr_text.matches(" Tj").count() >= 4, "{addr_text}");
    assert!(addr.windows(4).any(|x| x == utf16("日本").as_slice()));
    let (sub, sub_fonts) = raw("subset");
    assert!(String::from_utf8_lossy(&sub).contains("/Helv "), "{}", String::from_utf8_lossy(&sub));
    assert!(sub.windows(4).any(|x| x == b"(??)"), "{}", String::from_utf8_lossy(&sub));
    assert_eq!(sub_fonts, ["Helv"]);
    assert_eq!(field(&all, "subset").value, ["令和"]);
    // Only that widget is marked: the CID fonts drew theirs.
    assert_eq!(undrawn_fields(&doc), [("subset".to_string(), '令')]);
    assert!(need_appearances(&doc));
}

/// Text a field's font can't hold is kept, as Acrobat keeps it: the value is stored as typed, the
/// appearance draws `?` for those characters, the widget is marked with the first one, and the
/// form asks other viewers to redraw it (`/NeedAppearances`). Drawable text clears the mark.
#[test]
fn text_a_field_font_cannot_hold_is_kept_marked_and_redrawn_elsewhere() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [7 0 R 8 0 R 9 0 R] >>".into(),
        "<< /Fields [7 0 R 8 0 R 9 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R /CN 6 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Font /Subtype /Type0 /BaseFont /STSong-Light /Encoding /UniGB-UCS2-H /DescendantFonts [<< /Type /Font /Subtype /CIDFontType0 /BaseFont /STSong-Light /CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 4 >> >>] >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /DA (/Helv 10 Tf 0 g) /V (Ada) /Rect [50 700 200 715] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (cn) /DA (/CN 10 Tf 0 g) /Rect [50 600 200 615] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (city) /Ff 131072 /DA (/Helv 10 Tf 0 g) /Opt [(Zurich) <FEFF5317004E4EAC>] /Rect [50 500 200 515] /P 3 0 R >>".into(),
    ];
    let mut doc = document(&objs);
    let shown = |doc: &Document, name: &str| {
        let all = fields(doc);
        let w = &field(&all, name).widgets[0];
        let n = doc.get(w.obj).as_dict().unwrap().get(b"AP").unwrap().as_dict().unwrap().reference(b"N").unwrap();
        let Object::Stream(s) = &*doc.get(n) else { panic!() };
        let mark = doc.get(w.obj).as_dict().and_then(pdfcraft_fonts::undrawn_mark);
        (String::from_utf8_lossy(&s.decoded().unwrap()).into_owned(), mark)
    };
    // A WinAnsi field: the Chinese value is kept and marked; Helvetica draws `?` for it.
    assert!(!need_appearances(&doc));
    set_value(&mut doc, "name", &FieldValue::Text("签名 Ada".into())).unwrap();
    assert_eq!(field(&fields(&doc), "name").value, ["签名 Ada"]);
    let (ap, mark) = shown(&doc, "name");
    assert!(ap.contains("(?? Ada) Tj"), "{ap}");
    assert_eq!(mark, Some('签'));
    assert!(need_appearances(&doc), "other viewers are asked to redraw the form");
    // A choice whose label Helvetica can't draw, the same way.
    set_value(&mut doc, "city", &FieldValue::Text("北N京".into())).unwrap();
    assert_eq!(shown(&doc, "city").1, Some('北'));
    // A UCS-2 CMap holds 签, so nothing is marked, but not a character beyond U+FFFF.
    set_value(&mut doc, "cn", &FieldValue::Text("签名".into())).unwrap();
    assert_eq!(shown(&doc, "cn").1, None);
    set_value(&mut doc, "cn", &FieldValue::Text("𠀋".into())).unwrap();
    assert_eq!(field(&fields(&doc), "cn").value, ["𠀋"]);
    assert_eq!(shown(&doc, "cn").1, Some('𠀋'));
    let mut undrawn = undrawn_fields(&doc);
    undrawn.sort();
    assert_eq!(undrawn, [("city".to_string(), '北'), ("cn".to_string(), '𠀋'), ("name".to_string(), '签')]);
    // Drawable text clears the mark; a line break in a single-line value is a space, not `?`.
    set_value(&mut doc, "name", &FieldValue::Text("Ada\nLovelace".into())).unwrap();
    let (ap, mark) = shown(&doc, "name");
    assert!(ap.contains("(Ada Lovelace) Tj") && !ap.contains('?'), "{ap}");
    assert_eq!(mark, None);
    // Kept through a save.
    let doc = reopen(&doc);
    assert_eq!(field(&fields(&doc), "city").value, ["北N京"]);
    assert!(need_appearances(&doc));
}

/// Thai typed into a field whose `/DA` font (Helvetica, WinAnsi) can't hold it is drawn from the
/// Thai face as Add text draws it: Type 3 glyphs (stream objects of their own, with a ToUnicode
/// map) beside the field's font, which draws the rest, so every viewer shows the same glyphs. The
/// `/DA` is kept, nothing is marked and other viewers aren't asked to redraw. The ink of stacked
/// marks and descenders stays inside the border, an automatic size shrinking to keep it there.
/// A build without a Thai face refuses the text, saying why, and keeps the old value.
#[test]
fn thai_a_field_font_cannot_hold_is_drawn_from_the_thai_face() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R] >>".into(),
        "<< /Fields [6 0 R 7 0 R 8 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /DA (/Helv 0 Tf 0 g) /V (Ada) /Rect [50 700 250 720] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (big) /DA (/Helv 16 Tf 0 g) /Rect [50 600 350 640] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (note) /Ff 4096 /DA (/Helv 12 Tf 0 g) /Rect [50 400 350 500] /P 3 0 R >>".into(),
    ];
    let mut doc = document(&objs);
    let thai = "ชื่อ: บุญฤทธิ์ น้ำฎู";
    if pdfcraft_fonts::document_thai_font().is_none() {
        let err = set_value(&mut doc, "name", &FieldValue::Text(thai.into())).unwrap_err();
        assert!(matches!(&err, FormError::Invalid(m) if m.contains("Thai") && m.contains("CRAFT_FONTS_DIR")), "{err}");
        assert_eq!(field(&fields(&doc), "name").value, ["Ada"]);
        assert!(!need_appearances(&doc) && undrawn_fields(&doc).is_empty());
        return;
    }
    set_value(&mut doc, "name", &FieldValue::Text(thai.into())).unwrap();
    set_value(&mut doc, "big", &FieldValue::Text(thai.into())).unwrap();
    set_value(&mut doc, "note", &FieldValue::Text(format!("น้ำฎู {thai}\nปั้น ฎู"))).unwrap();
    let doc = reopen(&doc);
    assert!(undrawn_fields(&doc).is_empty() && !need_appearances(&doc));
    let (lo, hi) = (pdfcraft_fonts::shaped_text::thai_reach("ฎู").unwrap()[0], pdfcraft_fonts::shaped_text::thai_reach("น้ำ").unwrap()[1]);
    for (name, height) in [("name", 20.0), ("big", 40.0), ("note", 100.0)] {
        let all = fields(&doc);
        let w = &field(&all, name).widgets[0];
        let wd = doc.get(w.obj).as_dict().unwrap().clone();
        assert!(wd.get(b"DA").and_then(|o| o.as_string()).is_some_and(|s| s.to_text().starts_with("/Helv ")), "the /DA is kept");
        let n = wd.get(b"AP").unwrap().as_dict().unwrap().reference(b"N").unwrap();
        let Object::Stream(s) = &*doc.get(n) else { panic!() };
        let ap = String::from_utf8_lossy(&s.decoded().unwrap()).into_owned();
        assert!(!ap.contains('?') && ap.contains("/PCTh1 ") && ap.contains("(: ) Tj"), "{ap}");
        let fonts = s.dict.get(b"Resources").and_then(|r| r.as_dict()).and_then(|r| r.get(b"Font")).and_then(|f| f.as_dict()).unwrap();
        let font = fonts.get(b"PCTh1").and_then(|f| f.as_dict()).unwrap();
        assert_eq!(font.name(b"Subtype"), Some(&b"Type3"[..]));
        let Object::Stream(cmap) = &*doc.get(font.reference(b"ToUnicode").unwrap()) else { panic!("ToUnicode is a stream object") };
        assert!(String::from_utf8_lossy(&cmap.decoded().unwrap()).contains("<0E190E490E33>"), "น้ำ copies as typed");
        // The size each line is drawn at, and where: every line's ink is inside the box.
        let size: f64 = ap.split(" Tf").next().and_then(|s| s.rsplit(' ').next()).and_then(|s| s.parse().ok()).unwrap();
        let ys: Vec<f64> = ap.split(" Tm").filter_map(|s| s.rsplit(' ').next()?.parse().ok()).collect();
        let (top, bottom) = (ys.iter().copied().fold(f64::MIN, f64::max), ys.iter().copied().fold(f64::MAX, f64::min));
        assert!(top + hi * size <= height + 1e-3 && bottom + lo * size >= -1e-3, "{name}: {ys:?} at {size} in {height}");
    }
}

/// #6822: Greek typed into a field whose font (Helvetica, WinAnsi) can't hold it is stored as typed
/// (a UTF-16BE text string) and drawn from the bundled Inter face, beside the field's font, rather
/// than as `?`: nothing is marked and other viewers aren't asked to redraw. Latin beside it stays
/// in the field's font, and text WinAnsi holds is drawn in it alone, as before.
#[test]
fn greek_a_field_font_cannot_hold_is_drawn_from_the_bundled_face() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R] >>".into(),
        "<< /Fields [6 0 R 7 0 R 8 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (greek) /DA (/Helv 10 Tf 0 g) /Rect [50 700 250 720] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (mixed) /Ff 4096 /DA (/Helv 10 Tf 0 g) /Rect [50 600 350 660] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (western) /DA (/Helv 10 Tf 0 g) /Rect [50 500 250 520] /P 3 0 R >>".into(),
    ];
    let mut doc = document(&objs);
    let greek = "Γειά σου";
    let mixed = "Name: Γειά\nσου ok";
    let western = "Café (±)";
    set_value(&mut doc, "greek", &FieldValue::Text(greek.into())).unwrap();
    set_value(&mut doc, "mixed", &FieldValue::Text(mixed.into())).unwrap();
    set_value(&mut doc, "western", &FieldValue::Text(western.into())).unwrap();
    let doc = reopen(&doc);
    // The values, as typed: /V is UTF-16BE behind its byte order mark.
    for (name, typed) in [("greek", greek), ("mixed", mixed), ("western", western)] {
        let all = fields(&doc);
        let f = field(&all, name);
        assert_eq!(f.value, [typed]);
        let v = doc.get(f.obj).as_dict().unwrap().get(b"V").unwrap().as_string().unwrap().bytes.clone();
        let utf16: Vec<u8> = [0xFE, 0xFF].into_iter().chain(typed.encode_utf16().flat_map(u16::to_be_bytes)).collect();
        assert_eq!(v, utf16, "{name}");
    }
    assert!(undrawn_fields(&doc).is_empty(), "{:?}", undrawn_fields(&doc));
    assert!(!need_appearances(&doc), "no viewer needs to redraw what is drawn");
    // The normal appearance's content and its font resources.
    let drawn = |name: &str| {
        let all = fields(&doc);
        let w = &field(&all, name).widgets[0];
        let wd = doc.get(w.obj).as_dict().unwrap().clone();
        assert_eq!(pdfcraft_fonts::undrawn_mark(&wd), None, "{name}");
        assert!(wd.get(b"DA").and_then(|o| o.as_string()).is_some_and(|s| s.to_text().starts_with("/Helv ")), "the /DA is kept");
        let n = wd.get(b"AP").unwrap().as_dict().unwrap().reference(b"N").unwrap();
        let Object::Stream(s) = &*doc.get(n) else { panic!() };
        let fonts = s.dict.get(b"Resources").and_then(|r| r.as_dict()).and_then(|r| r.get(b"Font")).and_then(|f| f.as_dict()).unwrap().clone();
        (s.decoded().unwrap(), fonts)
    };
    fn has(hay: &[u8], needle: &[u8]) -> bool {
        hay.windows(needle.len()).any(|w| w == needle)
    }
    for name in ["greek", "mixed"] {
        let (ap, fonts) = drawn(name);
        assert!(!ap.contains(&b'?'), "{name}: {}", String::from_utf8_lossy(&ap));
        let (key, font) = fonts.iter().find(|(k, _)| k.starts_with(b"PCLa")).expect("a font from the bundled face");
        assert!(has(&ap, &[&b"/"[..], key.as_slice(), &b" "[..]].concat()), "{name} shows it");
        let font = font.as_dict().unwrap();
        assert_eq!(font.name(b"Subtype"), Some(&b"Type3"[..]));
        let Object::Stream(cmap) = &*doc.get(font.reference(b"ToUnicode").unwrap()) else { panic!("ToUnicode is a stream object") };
        let cmap = String::from_utf8_lossy(&cmap.decoded().unwrap()).into_owned();
        assert!(cmap.contains("<03C3>") && cmap.contains("<03BF>") && cmap.contains("<03C5>"), "σου copies as typed: {cmap}");
    }
    let (greek_ap, _) = drawn("greek");
    assert!(has(&greek_ap, b"( ) Tj"), "the space between the words is Helvetica's");
    let (mixed_ap, _) = drawn("mixed");
    assert!(has(&mixed_ap, b"(Name: ) Tj") && has(&mixed_ap, b"( ok) Tj"), "{}", String::from_utf8_lossy(&mixed_ap));
    // Text WinAnsi holds: Helvetica alone, with the bytes it always had.
    let (ap, fonts) = drawn("western");
    assert_eq!(fonts.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>(), [b"Helv".to_vec()]);
    let shown = [pdfcraft_fonts::literal(&pdfcraft_fonts::win_ansi(western)), b" Tj".to_vec()].concat();
    assert!(has(&ap, &shown), "{}", String::from_utf8_lossy(&ap));
    // A character the bundled face lacks is still drawn as `?` and reported, beside drawn Greek.
    let mut doc = doc;
    set_value(&mut doc, "greek", &FieldValue::Text("Γειά 北".into())).unwrap();
    assert_eq!(undrawn_fields(&doc), [("greek".to_string(), '北')]);
    assert!(need_appearances(&doc));
}

/// A document that declares PDF/A can't ask other viewers to redraw its fields (PDF/A forbids
/// `/NeedAppearances`): the value is still kept and its widget marked, and the flag stays off.
#[test]
fn a_pdfa_form_keeps_the_value_without_asking_viewers_to_redraw() {
    let xmp = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description xmlns:pdfaid="http://www.aiim.org/pdfa/ns/id/" pdfaid:part="2" pdfaid:conformance="B"/></rdf:RDF></x:xmpmeta>"#;
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R /Metadata 7 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [6 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /DA (/Helv 10 Tf 0 g) /Rect [50 700 200 715] /P 3 0 R >>".into(),
        format!("<< /Type /Metadata /Subtype /XML /Length {} >>\nstream\n{xmp}\nendstream", xmp.len() + 1),
    ];
    let mut doc = document(&objs);
    assert!(declares_pdfa(&doc));
    set_value(&mut doc, "name", &FieldValue::Text("张三".into())).unwrap();
    assert_eq!(field(&fields(&doc), "name").value, ["张三"]);
    assert_eq!(undrawn_fields(&doc), [("name".to_string(), '张')]);
    assert!(!need_appearances(&doc), "PDF/A forbids /NeedAppearances");
}

/// A button caption Helvetica can't draw is kept and marked like a value; redrawing a value another
/// program stored (a dynamic form's layout, a property change) draws and marks it rather than
/// failing, and an edit to an unrelated field never fails because of it.
#[test]
fn captions_and_redrawn_values_are_kept_and_marked() {
    let mut doc = fixture();
    let go = add_field(&mut doc, 0, [50.0, 50.0, 150.0, 80.0], &NewField::Button { caption: "提交".into() }, Some("go2")).unwrap();
    assert_eq!(undrawn_fields(&doc), [(go.clone(), '提')]);
    assert!(need_appearances(&doc));
    // A value stored by another program that Helvetica can't draw.
    let name = field(&fields(&doc), "name").clone();
    doc.update_dict(name.obj, |d| d.set(b"V".to_vec(), PdfString::text("张三"))).unwrap();
    redraw_field(&mut doc, "name").unwrap();
    let mut undrawn = undrawn_fields(&doc);
    undrawn.sort();
    assert_eq!(undrawn, [(go, '提'), ("name".to_string(), '张')]);
    set_value(&mut doc, "notes", &FieldValue::Text("Unrelated".into())).unwrap();
    // Drawable again: the mark goes.
    doc.update_dict(name.obj, |d| d.set(b"V".to_vec(), PdfString::text("Ada"))).unwrap();
    redraw_field(&mut doc, "name").unwrap();
    assert!(!undrawn_fields(&doc).iter().any(|(n, _)| n == "name"));
}

#[test]
fn check_boxes_and_radios_switch_states() {
    let mut doc = fixture();
    set_value(&mut doc, "agree", &FieldValue::Check(true)).unwrap();
    set_value(&mut doc, "size", &FieldValue::Radio(Some("L".into()))).unwrap();
    set_value(&mut doc, "bare", &FieldValue::Text("yes".into())).unwrap();
    let doc2 = reopen(&doc);
    let all = fields(&doc2);
    assert_eq!(field(&all, "agree").value, ["Yes"]);
    assert_eq!(field(&all, "agree").widgets[0].state.as_deref(), Some("Yes"));
    let size = field(&all, "size");
    assert_eq!(size.value, ["L"]);
    assert_eq!(size.widgets.iter().map(|w| w.state.clone().unwrap()).collect::<Vec<_>>(), ["Off", "L"]);
    // The bare check box got PdfCraft's own appearances and kept its other keys.
    let bare = field(&all, "bare");
    assert_eq!(bare.value, ["Yes"]);
    assert_eq!(bare.widgets[0].on_state.as_deref(), Some("Yes"));
    assert!(doc2.get(bare.widgets[0].obj).as_dict().unwrap().contains(b"Foo"));
    let mut doc = doc2;
    // Radio validation and NoToggleToOff.
    assert!(matches!(set_value(&mut doc, "size", &FieldValue::Radio(Some("XL".into()))), Err(FormError::Invalid(_))));
    assert!(matches!(set_value(&mut doc, "size", &FieldValue::Radio(None)), Err(FormError::Invalid(_))));
    set_value(&mut doc, "agree", &FieldValue::Check(false)).unwrap();
    assert!(field(&fields(&doc), "agree").value.is_empty());
}

#[test]
fn check_boxes_keep_non_utf8_state_names() {
    // Japanese forms often name a check box's on state 「はい」 in Shift-JIS: ticking it has to
    // write those exact bytes to /AS and /V, or no appearance matches and no mark shows.
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R] >>".into(),
        "<< /Fields [5 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (agree) /AS /Off /Rect [50 700 56 706] /P 3 0 R /AP << /N << /Off 6 0 R /#82#CD#82#A2 7 0 R >> >> >>".into(),
        "<< /Length 0 >>\nstream\n\nendstream".into(),
        "<< /Length 0 >>\nstream\n\nendstream".into(),
    ];
    let sjis_hai: &[u8] = b"\x82\xcd\x82\xa2";
    let mut doc = document(&objs);
    let all = fields(&doc);
    assert_eq!(field(&all, "agree").widgets[0].on_state.as_deref(), Some("#82#CD#82#A2"));
    set_value(&mut doc, "agree", &FieldValue::Check(true)).unwrap();
    let doc = reopen(&doc);
    let f = field(&fields(&doc), "agree").clone();
    let wd = doc.get(f.widgets[0].obj).as_dict().cloned().unwrap();
    assert_eq!(wd.name(b"AS"), Some(sjis_hai));
    assert_eq!(doc.get(f.obj).as_dict().unwrap().name(b"V"), Some(sjis_hai));
    assert_eq!(f.value, ["#82#CD#82#A2"]);
    let mut doc = doc;
    set_value(&mut doc, "agree", &FieldValue::Check(false)).unwrap();
    assert_eq!(doc.get(f.widgets[0].obj).as_dict().unwrap().name(b"AS"), Some(&b"Off"[..]));
}

#[test]
fn name_text_round_trips() {
    for bytes in [&b"Yes"[..], b"\x82\xcd\x82\xa2", "はい".as_bytes(), b"A#1", b"a b", b"", b"\xff#\x00"] {
        assert_eq!(name_bytes(&name_text(bytes)), bytes, "{bytes:?}");
    }
    assert_eq!(name_text("はい".as_bytes()), "はい");
    assert_eq!(name_text(b"A#1"), "A#231");
    // Malformed escapes stay as they are.
    assert_eq!(name_bytes("#G1#4"), b"#G1#4");
}

#[test]
fn choices_accept_exports_or_display_text() {
    let mut doc = fixture();
    set_value(&mut doc, "country", &FieldValue::Text("France".into())).unwrap();
    set_value(&mut doc, "toppings", &FieldValue::Choice(vec!["Ham".into(), "Olives".into()])).unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    let country = field(&all, "country");
    assert_eq!(country.value, ["fr"]);
    assert_eq!(country.display_value(), "France");
    assert!(ap(&doc, &country.widgets[0]).contains("(France) Tj"));
    let toppings = field(&all, "toppings");
    assert_eq!(toppings.value, ["Ham", "Olives"]);
    let list = ap(&doc, &toppings.widgets[0]);
    assert_eq!(list.matches("0.6 0.75 0.86 rg").count(), 2, "two highlighted rows: {list}");
    assert_eq!(doc.get(toppings.obj).as_dict().unwrap().get(b"I").unwrap().as_array().unwrap().len(), 2);
    let mut doc = doc;
    assert!(matches!(set_value(&mut doc, "country", &FieldValue::Text("Spain".into())), Err(FormError::Invalid(_))));
    assert!(matches!(set_value(&mut doc, "country", &FieldValue::Choice(vec!["ca".into(), "fr".into()])), Err(FormError::Invalid(_))));
}

#[test]
fn list_box_selection_scrolls_to_show_selected_options() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [6 0 R] /DA (/Helv 10 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (days) /Ff 2097152 /Opt [(Mon) (Tue) (Wed) (Thu) (Fri)] /Rect [50 700 200 746] /P 3 0 R >>"
            .into(),
    ];
    let mut doc = document(&objs);
    // Setting value to Tue and Thu (indices 1 and 3) in a 46 pt high box (fits 3 rows).
    // It should scroll /TI to 1 so Tue (1), Wed (2), Thu (3) are drawn and highlighted.
    set_value(&mut doc, "days", &FieldValue::Choice(vec!["Tue".into(), "Thu".into()])).unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    let days = field(&all, "days");
    assert_eq!(days.value, ["Tue", "Thu"]);
    let ti = doc.get(days.obj).as_dict().unwrap().get(b"TI").and_then(|o| o.as_int());
    assert_eq!(ti, Some(1), "TI scrolled to 1 so both selected options are visible");
    let appearance = ap(&doc, &days.widgets[0]);
    assert!(appearance.contains("(Tue) Tj"), "Tue is drawn: {appearance}");
    assert!(appearance.contains("(Thu) Tj"), "Thu is drawn: {appearance}");
    assert_eq!(appearance.matches("0.6 0.75 0.86 rg").count(), 2, "both Tue and Thu highlighted");
}

#[test]
fn multiselect_choice_indices_are_sorted_without_reordering_values() {
    let mut forward_appearance = None;
    for values in [["Ham", "Olives"], ["Olives", "Ham"]] {
        let mut doc = fixture();
        let chosen: Vec<String> = values.iter().map(|value| (*value).into()).collect();
        set_value(&mut doc, "toppings", &FieldValue::Choice(chosen.clone())).unwrap();
        let doc = reopen(&doc);
        let all = fields(&doc);
        let list = field(&all, "toppings");
        assert_eq!(list.value, chosen, "saving preserves the caller's /V order");
        let object = doc.get(list.obj);
        let indices = object.as_dict().unwrap().get(b"I").unwrap().as_array().unwrap();
        assert_eq!(indices.iter().map(|index| index.as_int().unwrap()).collect::<Vec<_>>(), [1, 2], "saved option indices are ascending");
        let appearance = ap(&doc, &list.widgets[0]);
        assert_eq!(appearance.matches("0.6 0.75 0.86 rg").count(), 2, "both selected rows stay highlighted");
        if let Some(forward) = &forward_appearance {
            assert_eq!(&appearance, forward, "the same selected rows have the same appearance in either selection order");
        } else {
            forward_appearance = Some(appearance);
        }
    }
}

#[test]
fn errors_are_specific_and_change_nothing() {
    let mut doc = fixture();
    assert_eq!(set_value(&mut doc, "nope", &FieldValue::Text("x".into())), Err(FormError::NoSuchField("nope".into())));
    assert_eq!(set_value(&mut doc, "id", &FieldValue::Text("x".into())), Err(FormError::ReadOnly("id".into())));
    assert!(matches!(set_value(&mut doc, "zip", &FieldValue::Text("123456".into())), Err(FormError::Invalid(_))));
    assert!(matches!(set_value(&mut doc, "go", &FieldValue::Text("x".into())), Err(FormError::Invalid(_))));
    assert!(matches!(set_value(&mut doc, "agree", &FieldValue::Text("maybe".into())), Err(FormError::Invalid(_))));
    assert!(!doc.is_modified());
}

#[test]
fn reset_restores_defaults() {
    let mut doc = fixture();
    set_value(&mut doc, "name", &FieldValue::Text("Grace".into())).unwrap();
    set_value(&mut doc, "agree", &FieldValue::Check(true)).unwrap();
    set_value(&mut doc, "size", &FieldValue::Radio(Some("L".into()))).unwrap();
    assert_eq!(reset(&mut doc, Some(&["agree".to_string()])).unwrap(), 1);
    assert!(field(&fields(&doc), "agree").value.is_empty());
    assert_eq!(field(&fields(&doc), "name").value, ["Grace"], "only the named field");
    let n = reset(&mut doc, None).unwrap();
    assert!(n >= 2);
    let all = fields(&reopen(&doc));
    assert_eq!(field(&all, "name").value, ["Ada"]);
    assert_eq!(field(&all, "size").value, ["S"], "back to /DV");
    assert!(matches!(reset(&mut doc, Some(&["nope".to_string()])), Err(FormError::NoSuchField(_))));
}

/// Check saved values and appearances when the host stops callbacks during calculation or formatting.
#[test]
fn reset_redraws_remaining_widgets_after_callbacks_stop() {
    struct StopOn {
        event: FieldEvent,
        stopped: bool,
        calls: Vec<FieldEvent>,
    }
    impl Scripts for StopOn {
        fn stopped(&self) -> bool {
            self.stopped
        }

        fn run(&mut self, event: FieldEvent, _: &str, _: &Field, value: &str, _: &[Field], _: &Document) -> ScriptResult {
            assert!(!self.stopped, "callbacks must stop after refusal");
            self.calls.push(event);
            self.stopped = event == self.event;
            ScriptResult { rc: true, value: value.into(), value_set: false, changes: Vec::new(), message: None }
        }
    }

    for stop_event in [FieldEvent::Calculate, FieldEvent::Format] {
        let mut doc = one_page();
        for (name, y) in [("a", 700.0), ("b", 650.0), ("total", 600.0)] {
            add_field(&mut doc, 0, [40.0, y, 200.0, y + 30.0], &NewField::Text { multiline: false }, Some(name)).unwrap();
        }
        for name in ["a", "b"] {
            set_props(&mut doc, name, &FieldProps { default_value: Some(Some("Default".into())), ..Default::default() }).unwrap();
            set_value(&mut doc, name, &FieldValue::Text("Before".into())).unwrap();
            set_field_script(&mut doc, name, "format", Some("event.value = event.value;")).unwrap();
        }
        set_field_script(&mut doc, "total", "calculate", Some("event.value = 1;")).unwrap();
        let mut host = StopOn { event: stop_event, stopped: false, calls: Vec::new() };
        assert_eq!(reset_with_formatting(&mut doc, Some(&["a".into(), "b".into()]), &mut host, true).unwrap(), (2, 0));
        assert_eq!(host.calls.last(), Some(&stop_event));
        let saved = reopen(&doc);
        let all = fields(&saved);
        for name in ["a", "b"] {
            let f = field(&all, name);
            assert_eq!(f.value, ["Default"]);
            let drawn = ap(&saved, &f.widgets[0]);
            assert!(drawn.contains("(Default) Tj") && !drawn.contains("(Before) Tj"), "{name}: {drawn}");
        }
    }
}

#[test]
fn documents_without_forms_say_so() {
    let mut doc = Document::new_empty();
    assert_combined_matches_legacy(&doc, 0);
    assert!(fields(&doc).is_empty());
    assert_eq!(set_value(&mut doc, "x", &FieldValue::Text("y".into())), Err(FormError::NoForm));
}

#[test]
fn combined_enumeration_keeps_page_order_across_pages() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [7 0 R] >>".into(),
        "<< /Fields [6 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (listed) /Rect [50 700 250 720] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (adopted) /Rect [50 700 250 720] /P 4 0 R >>".into(),
    ];
    let doc = document(&objs);
    assert_combined_matches_legacy(&doc, 1);

    let combined = fields_with_adopted(&doc);
    assert_eq!(combined.items.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["listed", "adopted"]);
    assert_eq!(combined.items.iter().map(|f| f.widgets[0].page).collect::<Vec<_>>(), [Some(0), Some(1)]);
}

#[test]
fn combined_enumeration_keeps_leniency_for_dangling_field_entries() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [] >>".into(),
        "<< /Fields [99 0 R null 5 0 R] >>".into(),
        "<< /FT /Tx /T (valid) >>".into(),
    ];
    let doc = document(&objs);
    assert_combined_matches_legacy(&doc, 0);
    assert_eq!(fields_with_adopted(&doc).items.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["valid"]);
}

#[test]
fn every_field_type_can_be_added_named_and_drawn() {
    let mut doc = Document::new_empty();
    {
        // One page.
        let pages = doc.get(doc.root().unwrap()).as_dict().unwrap().reference(b"Pages").unwrap();
        let mut p = pdfcraft_cos::Dict::new();
        p.set(b"Type".to_vec(), Object::name("Page"));
        p.set(b"Parent".to_vec(), Object::Ref(pages));
        p.set(b"MediaBox".to_vec(), Object::Array(vec![0.into(), 0.into(), 600.into(), 800.into()]));
        let r = doc.add(p);
        doc.update_dict(pages, |d| {
            d.set(b"Kids".to_vec(), Object::Array(vec![Object::Ref(r)]));
            d.set(b"Count".to_vec(), Object::Int(1));
        })
        .unwrap();
    }
    let r = |y: f64| [50.0, y, 250.0, y + 20.0];
    let names: Vec<String> = [
        (NewField::Text { multiline: false }, r(700.0)),
        (NewField::Text { multiline: true }, [50.0, 600.0, 250.0, 680.0]),
        (NewField::Date, r(560.0)),
        (NewField::CheckBox, [50.0, 520.0, 64.0, 534.0]),
        (NewField::Radio { group: None, export: "Small".into() }, [50.0, 480.0, 64.0, 494.0]),
        (NewField::Combo { options: vec!["Red".into(), "Blue".into()], editable: false }, r(440.0)),
        (NewField::List { options: vec!["A".into(), "B".into(), "C".into()], multi: true }, [50.0, 340.0, 250.0, 420.0]),
        (NewField::Button { caption: "Submit".into() }, r(300.0)),
        (NewField::Signature, [50.0, 220.0, 250.0, 270.0]),
    ]
    .iter()
    .map(|(k, rect)| add_field(&mut doc, 0, *rect, k, None).unwrap())
    .collect();
    assert_eq!(names, ["Text1", "Text2", "Date1", "Check Box1", "Group1", "Dropdown1", "List Box1", "Button1", "Signature1"]);
    // A second radio button joins the group.
    assert_eq!(
        add_field(&mut doc, 0, [80.0, 480.0, 94.0, 494.0], &NewField::Radio { group: Some("Group1".into()), export: "Large".into() }, None).unwrap(),
        "Group1"
    );
    let doc = reopen(&doc);
    let all = fields(&doc);
    assert_eq!(all.len(), 9);
    let group = field(&all, "Group1");
    assert_eq!(group.widgets.iter().filter_map(|w| w.on_state.clone()).collect::<Vec<_>>(), ["Small", "Large"]);
    assert!(field(&all, "Text2").has(flags::MULTILINE));
    assert_eq!(field(&all, "Dropdown1").options.len(), 2);
    assert!(field(&all, "List Box1").has(flags::MULTI_SELECT));
    assert_eq!(field(&all, "Button1").kind, FieldKind::PushButton);
    assert!(ap(&doc, &field(&all, "Button1").widgets[0]).contains("(Submit) Tj"));
    // Every widget is on the page and has an appearance.
    for f in &all {
        for w in &f.widgets {
            assert_eq!(w.page, Some(0), "{}", f.name);
            assert!(doc.get(w.obj).as_dict().unwrap().contains(b"AP"), "{} has an appearance", f.name);
        }
    }
    // The new fields can be filled.
    let mut doc = doc;
    set_value(&mut doc, "Text1", &FieldValue::Text("hello".into())).unwrap();
    set_value(&mut doc, "Group1", &FieldValue::Radio(Some("Large".into()))).unwrap();
    assert!(add_field(&mut doc, 0, r(100.0), &NewField::CheckBox, Some("Text1")).is_err(), "names are unique");
    assert!(add_field(&mut doc, 0, [0.0, 0.0, 2.0, 2.0], &NewField::CheckBox, None).is_err(), "too small");
}

#[test]
fn properties_rename_and_delete() {
    let mut doc = fixture();
    let renamed = set_props(
        &mut doc,
        "name",
        &FieldProps {
            name: Some("full_name".into()),
            tooltip: Some("Your name".into()),
            required: Some(true),
            max_len: Some(Some(20)),
            font_size: Some(9.0),
            ..FieldProps::default()
        },
    )
    .unwrap();
    assert_eq!(renamed, "full_name");
    let all = fields(&doc);
    let f = field(&all, "full_name");
    assert!(f.has(flags::REQUIRED) && f.max_len == Some(20) && f.tooltip.as_deref() == Some("Your name"));
    assert!(ap(&doc, &f.widgets[0]).contains("/Helv 9 Tf"), "redrawn with the new size");
    let nested = set_props(&mut doc, "address.city", &FieldProps { name: Some("town".into()), ..FieldProps::default() }).unwrap();
    assert_eq!(nested, "address.town", "only the last part changes");
    set_props(&mut doc, "country", &FieldProps { options: Some(vec!["Japan".into()]), ..FieldProps::default() }).unwrap();
    assert_eq!(field(&fields(&doc), "country").options, [("Japan".to_string(), "Japan".to_string())]);
    assert!(set_props(&mut doc, "zip", &FieldProps { name: Some("pin".into()), ..FieldProps::default() }).is_err(), "taken");
    set_props(&mut doc, "full_name", &FieldProps { rect: Some((0, [10.0, 10.0, 110.0, 30.0])), ..FieldProps::default() }).unwrap();
    let f = field(&fields(&doc), "full_name").clone();
    assert_eq!(f.widgets[0].rect, [10.0, 10.0, 110.0, 30.0]);
    assert!(ap(&doc, &f.widgets[0]).contains("100"), "the appearance takes the new size");
    assert!(set_props(&mut doc, "full_name", &FieldProps { rect: Some((0, [0.0, 0.0, 2.0, 2.0])), ..FieldProps::default() }).is_err());
    let before = fields(&doc).len();
    delete_field(&mut doc, "size").unwrap();
    delete_field(&mut doc, "address.town").unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    assert_eq!(all.len(), before - 2);
    assert!(!all.iter().any(|f| f.name == "size" || f.name == "address.town"));
    let p = &page_refs(&doc)[0];
    let annots = doc.resolve(doc.get(*p).as_dict().unwrap().get(b"Annots").unwrap());
    assert_eq!(annots.as_array().unwrap().len(), 13 - 3, "the deleted widgets left the page");
}

/// A deleted field's ancestor left with no kids stays in `/Fields` as a field of its own, with the
/// `/V` the deleted field inherited from it: it leaves too. An ancestor a sibling still has stays.
#[test]
fn deleting_the_last_kid_removes_the_emptied_ancestors_and_their_values() {
    let form = |kids: &str, annots: &str| {
        document(&[
            "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
            format!("<< /Type /Page /Parent 2 0 R /Annots [{annots}] >>"),
            "<< /Fields [5 0 R] >>".into(),
            "<< /FT /Tx /T (outer) /V (SECRET) /DV (SECRET) /Kids [6 0 R] >>".into(),
            format!("<< /T (inner) /Parent 5 0 R /Kids [{kids}] >>"),
            "<< /Type /Annot /Subtype /Widget /T (a) /Parent 6 0 R /Rect [50 700 250 720] /P 3 0 R >>".into(),
            "<< /Type /Annot /Subtype /Widget /T (b) /Parent 6 0 R /Rect [50 650 250 670] /P 3 0 R >>".into(),
        ])
    };
    let top = |doc: &Document| {
        let af = doc.get(doc.root().unwrap()).as_dict().unwrap().get(b"AcroForm").map(|o| doc.resolve(o)).unwrap().as_dict().unwrap().clone();
        doc.resolve(af.get(b"Fields").unwrap()).as_array().unwrap().len()
    };
    let mut doc = form("7 0 R", "7 0 R");
    delete_field(&mut doc, "outer.inner.a").unwrap();
    assert_eq!(top(&doc), 0, "the emptied ancestors left /Fields");
    let saved = pdfcraft_cos::write_full(&doc, &SaveOptions::default()).unwrap();
    assert!(!saved.windows(6).any(|w| w == b"SECRET"), "the inherited value is gone from a full save");

    let mut doc = form("7 0 R 8 0 R", "7 0 R 8 0 R");
    delete_field(&mut doc, "outer.inner.a").unwrap();
    assert_eq!(top(&doc), 1, "an ancestor with a surviving kid stays");
    assert!(fields(&doc).iter().any(|f| f.name == "outer.inner.b"));
}

/// A field a parent lists in `/Kids` but that carries no `/Parent` of its own is not conforming
/// (ISO 32000-2 §12.7.4), yet the reader accepts it and lists it under its own `/T`. Delete Field
/// used to report success while the listing `/Kids` kept it in the form (#8027).
#[test]
fn delete_field_removes_a_kid_that_has_no_parent_from_the_kids_that_list_it() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>".into(),                          // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),          // 2
        "<< /Type /Page /Parent 2 0 R /Annots [4 0 R] >>".into(),                            // 3
        "<< /Type /Annot /Subtype /Widget /T (kid) /Rect [20 20 180 50] /P 3 0 R >>".into(), // 4
        "<< /Fields [6 0 R] >>".into(),                                                      // 5
        "<< /FT /Tx /T (pw) /Kids [4 0 R] >>".into(),                                        // 6
    ]);
    assert!(fields(&doc).iter().any(|f| f.name == "kid"), "the reader lists the parentless kid");
    delete_field(&mut doc, "kid").unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    assert!(!all.iter().any(|f| f.name == "kid"), "the kid is gone from the form");
}

/// The listing owner need not be in `/Fields` itself: a nameless widget in `/Fields` can name it
/// as its `/Parent`, and the reader follows that pointer up and lists the owner's parentless kid
/// (`unlisted_root`, ISO 32000-2 §12.7.4.2). Delete Field used to clean only the `/Kids` of
/// owners the `/Fields` tree reaches, so this owner kept the kid and it stayed in the form (#8027).
#[test]
fn delete_field_reaches_owners_only_a_widgets_parent_names() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>".into(),                 // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(), // 2
        "<< /Type /Page /Parent 2 0 R /Annots [4 0 R 7 0 R] >>".into(),             // 3
        "<< /Type /Annot /Subtype /Widget /Parent 6 0 R /Rect [20 20 180 50] /P 3 0 R >>".into(), // 4 the widget W
        "<< /Fields [4 0 R] >>".into(),                                             // 5
        "<< /FT /Tx /T (pw) /Kids [4 0 R 7 0 R] >>".into(),                         // 6 the owner P, not in /Fields
        "<< /Type /Annot /Subtype /Widget /T (kid) /Rect [20 60 180 90] /P 3 0 R >>".into(), // 7 the parentless kid K
    ]);
    assert!(fields(&doc).iter().any(|f| f.name == "kid"), "the reader lists the kid through the widget's parent");
    delete_field(&mut doc, "kid").unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    assert!(!all.iter().any(|f| f.name == "kid"), "the kid is gone from the form");
    assert!(all.iter().any(|f| f.name == "pw"), "the owner the widget names stays");
}

/// The cleanup walk used to visit at most 4096 owners, and its LIFO order visits the fields
/// `/Fields` names after the first entry first: an owner named before 4096 others was the one
/// node past the cap, its parentless kid stayed listed and Delete Field still reported success
/// (#8027). The cap guarded against loops, which the seen set already does, so the cleanup walk
/// now runs to the end of the tree.
#[test]
fn delete_field_cleans_the_owner_the_visit_cap_used_to_skip() {
    // 1 catalog, 2 pages, 3 page, 4 AcroForm, 5 the owner, 6..=4101 the 4096 fields after it,
    // 4102 the parentless kid its `/Kids` list.
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [4102 0 R] >>".into(),
        {
            let mut af = String::from("<< /Fields [5 0 R");
            for n in 6..=4101 {
                af.push_str(&format!(" {n} 0 R"));
            }
            af.push_str("] >>");
            af
        },
        "<< /FT /Tx /T (owner) /Kids [4102 0 R] >>".into(),                                  // 5
        "<< /Type /Annot /Subtype /Widget /T (kid) /Rect [20 20 180 50] /P 3 0 R >>".into(), // 4102
    ];
    objs.splice(5..5, (6..=4101).map(|n| format!("<< /FT /Tx /T (f{n}) >>")));
    let mut doc = document(&objs);
    assert!(fields(&doc).iter().any(|f| f.name == "kid"), "the reader lists the parentless kid");
    delete_field(&mut doc, "kid").unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    assert!(!all.iter().any(|f| f.name == "kid"), "the kid is gone from the form");
    assert_eq!(all.len(), 4097, "the owner, emptied by the deletion, and the 4096 fields after it stay");
}

/// A catalog without `/AcroForm` still has page widgets the reader adopts, and one can name an
/// owner whose `/Kids` lists the deleted field. Delete Field used to stop at the missing form
/// dictionary, so the kid stayed listed and the next read brought it back (#8027).
#[test]
fn delete_field_cleans_a_page_widgets_owner_when_the_catalog_has_no_acroform() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),                                               // 1, no /AcroForm
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),               // 2
        "<< /Type /Page /Parent 2 0 R /Annots [4 0 R] >>".into(),                                 // 3
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /Rect [20 20 180 50] /P 3 0 R >>".into(), // 4 the widget
        "<< /FT /Tx /T (pw) /Kids [6 0 R] >>".into(),                                             // 5 the owner, not in /Fields
        "<< /Type /Annot /Subtype /Widget /T (kid) /Rect [20 60 180 90] /P 3 0 R >>".into(),      // 6 the parentless kid
    ]);
    assert!(fields(&doc).iter().any(|f| f.name == "kid"), "the reader adopts the page widget and lists the kid");
    delete_field(&mut doc, "kid").unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    assert!(!all.iter().any(|f| f.name == "kid"), "the kid is gone from the form");
    assert!(all.iter().any(|f| f.name == "pw"), "the owner the widget names stays");
}

/// A parentless kid takes its `/FT` (and the other inheritable entries) from the owner whose
/// `/Kids` lists it, the way the reader gives them. Moving it used to detach it from that listing
/// without copying them, and its new `/Parent` supplied no `/FT`, so the moved field lost its
/// type and disappeared from the form (#8027).
#[test]
fn moving_a_parentless_kid_keeps_what_the_owner_that_lists_it_gives_it() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>".into(),                           // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),           // 2
        "<< /Type /Page /Parent 2 0 R /Annots [4 0 R] >>".into(),                             // 3
        "<< /Type /Annot /Subtype /Widget /T (kid) /Rect [20 20 180 50] /P 3 0 R >>".into(),  // 4 the parentless kid
        "<< /Fields [6 0 R] >>".into(),                                                       // 5
        "<< /FT /Tx /T (owner) /MaxLen 12 /Q 1 /DA (/Helv 9 Tf 0 g) /Kids [4 0 R] >>".into(), // 6 the owner that lists it
    ]);
    let before = fields(&doc).into_iter().find(|f| f.name == "kid").expect("the reader lists the parentless kid");
    assert_eq!((before.kind, before.max_len, before.quadding), (FieldKind::Text, Some(12), 1));
    set_props(&mut doc, "kid", &FieldProps { name: Some("group.kid".into()), ..FieldProps::default() }).unwrap();
    for doc in [&doc, &reopen(&doc)] {
        let moved = fields(doc).into_iter().find(|f| f.name == "group.kid").expect("the moved field stays in the form");
        assert_eq!(moved.kind, FieldKind::Text, "the moved field keeps the /FT its listing owner gave it");
        assert_eq!((moved.max_len, moved.quadding), (Some(12), 1), "and the other attributes it inherited");
    }
}

/// A parentless kid whose listing owner is itself a parentless kid of a root keeps everything
/// the reader gave it from both nodes in the `/Kids` chain. Moving it used to copy only the
/// nearer owner's entries, so it lost the root's `/FT` and `/MaxLen` (#10019).
#[test]
fn moving_a_parentless_kid_keeps_what_the_whole_listing_chain_gives_it() {
    for closer in [None, Some(3)] {
        let max_len = closer.or(Some(5));
        let inner = match closer {
            Some(n) => format!("<< /T (middle) /MaxLen {n} /Kids [4 0 R] >>"),
            None => "<< /T (middle) /Kids [4 0 R] >>".into(),
        };
        let mut doc = document(&[
            "<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>".into(),                          // 1
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),          // 2
            "<< /Type /Page /Parent 2 0 R /Annots [4 0 R] >>".into(),                            // 3
            "<< /Type /Annot /Subtype /Widget /T (kid) /Rect [20 20 180 50] /P 3 0 R >>".into(), // 4 the parentless kid
            "<< /Fields [6 0 R] >>".into(),                                                      // 5
            "<< /FT /Tx /T (root) /MaxLen 5 /Kids [7 0 R] >>".into(),                            // 6 the root that lists the middle
            inner,                                                                               // 7 the parentless middle that lists the kid
        ]);
        let before = fields(&doc).into_iter().find(|f| f.name.ends_with("kid")).expect("the reader lists the nested parentless kid");
        assert_eq!((before.kind, before.max_len), (FieldKind::Text, max_len), "the reader gives it the chain's type and limit");
        set_props(&mut doc, &before.name, &FieldProps { name: Some("h.kid".into()), ..FieldProps::default() }).unwrap();
        for doc in [&doc, &reopen(&doc)] {
            let moved = fields(doc).into_iter().find(|f| f.name == "h.kid").expect("the moved field stays in the form");
            assert_eq!((moved.kind, moved.max_len), (FieldKind::Text, max_len), "the moved field keeps what the chain gave it");
        }
    }
}

/// A node listed both in `/Fields` and under its own parent is read through whichever comes
/// first. Its parentless kid must keep that reading, not just what the back-pointer suggests.
#[test]
fn moving_a_parentless_kid_keeps_the_first_path_to_its_owner() {
    for (roots, inherited) in [("6 0 R 7 0 R", true), ("7 0 R 6 0 R", false)] {
        let mut doc = document(&[
            "<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
            "<< /Type /Page /Parent 2 0 R /Annots [4 0 R] >>".into(),
            "<< /Type /Annot /Subtype /Widget /T (kid) /Rect [20 20 180 50] /P 3 0 R >>".into(),
            format!("<< /Fields [{roots}] >>"),
            "<< /T (root) /FT /Tx /MaxLen 9 /V (moss) /Kids [7 0 R] >>".into(),
            "<< /T (middle) /FT /Tx /Parent 6 0 R /Kids [4 0 R] >>".into(),
        ]);
        let before = fields(&doc);
        let kid = field(&before, "kid");
        assert_eq!(kid.max_len, inherited.then_some(9));
        set_props(&mut doc, "kid", &FieldProps { name: Some("h.kid".into()), ..FieldProps::default() }).unwrap();
        for doc in [&doc, &reopen(&doc)] {
            let after = fields(doc);
            let moved = field(&after, "h.kid");
            assert_eq!((moved.max_len, &moved.value), (kid.max_len, &kid.value), "Fields [{roots}]");
        }
    }
}

/// A root the form lists in `/Fields` is read as a root even when another root's `/Kids` lists
/// it, and that listing gives it nothing. Moving it must keep only its own data.
#[test]
fn moving_a_root_field_that_another_roots_kids_list_keeps_only_its_own_data() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>".into(),                 // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(), // 2
        "<< /Type /Page /Parent 2 0 R /Annots [4 0 R 7 0 R] >>".into(),             // 3
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (left) /Rect [20 20 180 50] /P 3 0 R >>".into(), // 4 root, listed by 6
        "<< /Fields [4 0 R 6 0 R] >>".into(),                                       // 5
        "<< /FT /Tx /T (right) /V (secret) /MaxLen 9 /Q 2 /Kids [4 0 R 7 0 R] >>".into(), // 6 root listing 4
        "<< /Type /Annot /Subtype /Widget /Parent 6 0 R /Rect [20 60 180 90] /P 3 0 R >>".into(), // 7 widget of 6
    ]);
    let before = fields(&doc).into_iter().find(|f| f.name == "left").expect("left is a root field");
    assert_eq!((before.max_len, before.quadding, before.value.is_empty()), (None, 0, true));
    set_props(&mut doc, "left", &FieldProps { name: Some("g.left".into()), ..FieldProps::default() }).unwrap();
    for doc in [&doc, &reopen(&doc)] {
        let moved = fields(doc).into_iter().find(|f| f.name == "g.left").expect("the moved field stays in the form");
        assert_eq!((moved.max_len, moved.quadding), (None, 0), "nothing from the other root's listing");
        assert!(moved.value.is_empty(), "no value from the other root");
    }
}

/// Two owners listing the same parentless kid: the reader reads it under the first owner in
/// `/Fields` order, so a move keeps what that owner gave it, not what the other owner has.
#[test]
fn moving_a_parentless_kid_that_two_owners_list_keeps_what_the_first_owner_gives_it() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>".into(),                          // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),          // 2
        "<< /Type /Page /Parent 2 0 R /Annots [4 0 R] >>".into(),                            // 3
        "<< /Type /Annot /Subtype /Widget /T (kid) /Rect [20 20 180 50] /P 3 0 R >>".into(), // 4 the parentless kid
        "<< /Fields [6 0 R 7 0 R] >>".into(),                                                // 5
        "<< /FT /Tx /T (a) /V (mine) /MaxLen 5 /Kids [4 0 R] >>".into(),                     // 6 the owner read first
        "<< /FT /Btn /T (b) /V /Yes /MaxLen 9 /Q 2 /Kids [4 0 R] >>".into(),                 // 7 the other owner
    ]);
    let before = fields(&doc).into_iter().find(|f| f.name == "a.kid" || f.name == "kid").expect("the reader lists the kid");
    assert_eq!((before.kind, before.max_len, before.quadding), (FieldKind::Text, Some(5), 0));
    let name = before.name.clone();
    set_props(&mut doc, &name, &FieldProps { name: Some("g.kid".into()), ..FieldProps::default() }).unwrap();
    for doc in [&doc, &reopen(&doc)] {
        let moved = fields(doc).into_iter().find(|f| f.name == "g.kid").expect("the moved field stays in the form");
        assert_eq!((moved.kind, moved.max_len, moved.quadding), (FieldKind::Text, Some(5), 0), "what the first owner gave it");
        assert_eq!(moved.value, before.value);
    }
}

/// A field whose `/Parent` names a node that doesn't list it, while another field's `/Kids` does:
/// the reader reads it through the listing owner, so Delete Field takes it out of that `/Kids` too.
#[test]
fn delete_field_removes_a_kid_whose_stale_parent_does_not_list_it() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>".into(),                 // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(), // 2
        "<< /Type /Page /Parent 2 0 R /Annots [4 0 R] >>".into(),                   // 3
        "<< /Type /Annot /Subtype /Widget /T (kid) /Parent 6 0 R /Rect [20 20 180 50] /P 3 0 R >>".into(), // 4 the kid
        "<< /Fields [6 0 R 7 0 R] >>".into(),                                       // 5
        "<< /FT /Tx /T (x) >>".into(),                                              // 6 its /Parent, not listing it
        "<< /FT /Tx /T (y) /Kids [4 0 R] >>".into(),                                // 7 the owner that lists it
    ]);
    assert!(fields(&doc).iter().any(|f| f.name == "x.kid"), "the reader lists the kid through y");
    delete_field(&mut doc, "x.kid").unwrap();
    let doc = reopen(&doc);
    assert!(!fields(&doc).iter().any(|f| f.name == "x.kid"), "the kid is gone from the form");
}

/// A parent `MASTER` with kids `a` and `b` (each a field merged with its widget) and `e` (a field
/// with two widget kids), and the top-level fields `c` and `d`.
fn dotted_form() -> Document {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),                 // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(), // 2
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R 9 0 R 11 0 R 12 0 R] >>".into(), // 3
        "<< /Fields [5 0 R 8 0 R 9 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),            // 4
        "<< /T (MASTER) /Kids [6 0 R 7 0 R 10 0 R] >>".into(),                      // 5
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (a) /Parent 5 0 R /V (one) /Rect [50 700 250 720] /P 3 0 R >>".into(), // 6
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (b) /Parent 5 0 R /V (two) /Rect [50 650 250 670] /P 3 0 R >>".into(), // 7
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (c) /V (three) /Rect [50 600 250 620] /P 3 0 R >>".into(), // 8
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (d) /Rect [50 550 250 570] /P 3 0 R >>".into(), // 9
        "<< /FT /Tx /T (e) /Parent 5 0 R /V (four) /Kids [11 0 R 12 0 R] >>".into(), // 10
        "<< /Type /Annot /Subtype /Widget /Parent 10 0 R /Rect [50 500 250 520] /P 3 0 R >>".into(), // 11
        "<< /Type /Annot /Subtype /Widget /Parent 10 0 R /Rect [300 500 500 520] /P 3 0 R >>".into(), // 12
    ];
    document(&objs)
}

fn rename(doc: &mut Document, name: &str, to: &str) -> Result<String, FormError> {
    set_props(doc, name, &FieldProps { name: Some(to.into()), ..FieldProps::default() })
}

/// The partial name (`/T`) of object `num`.
fn own_name(doc: &Document, num: u32) -> Option<String> {
    doc.get(ObjRef::new(num, 0)).as_dict().unwrap().get(b"T").and_then(|t| text_of(&doc.resolve(t)))
}

#[test]
fn renaming_a_kid_is_checked_against_the_full_name_it_takes() {
    let mut doc = dotted_form();
    // MASTER.b is taken, though no field's full name is the bare "b". Two fields of one fully
    // qualified name are one field and share its value (ISO 32000-2 §12.7.4.2).
    let err = rename(&mut doc, "MASTER.a", "b").unwrap_err();
    assert_eq!(err, FormError::Invalid("a field named \"MASTER.b\" already exists".into()));
    assert_eq!(own_name(&doc, 6).as_deref(), Some("a"), "a refused rename changes nothing");
    // The same between a field merged with its widget and a field with widget kids.
    assert!(rename(&mut doc, "MASTER.e", "a").is_err());
    assert!(rename(&mut doc, "MASTER.a", "e").is_err());
    // A kid keeping its own name is no clash with itself.
    assert_eq!(rename(&mut doc, "MASTER.b", "b").unwrap(), "MASTER.b");
    // The top-level "c" does not take MASTER.c.
    assert_eq!(rename(&mut doc, "MASTER.a", "c").unwrap(), "MASTER.c");
    assert_eq!(rename(&mut doc, "MASTER.e", "f").unwrap(), "MASTER.f");
    let doc = reopen(&doc);
    let all = fields(&doc);
    let names: Vec<&str> = all.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["MASTER.c", "MASTER.b", "MASTER.f", "c", "d"]);
    for (name, value) in [("MASTER.c", "one"), ("MASTER.b", "two"), ("MASTER.f", "four"), ("c", "three")] {
        assert_eq!(field(&all, name).value, [value], "{name} keeps its own value");
    }
    // Only the field's own /T changes: the kids stay under MASTER, a merged kid stays its own
    // widget, and the widget kids get no /T (which would make them fields).
    let widgets = |name: &str| field(&all, name).widgets.iter().map(|w| w.obj.num).collect::<Vec<_>>();
    assert_eq!((field(&all, "MASTER.c").obj, widgets("MASTER.c")), (ObjRef::new(6, 0), vec![6]));
    assert_eq!((field(&all, "MASTER.f").obj, widgets("MASTER.f")), (ObjRef::new(10, 0), vec![11, 12]));
    let partial: Vec<Option<String>> = [5, 6, 10, 11, 12].into_iter().map(|n| own_name(&doc, n)).collect();
    assert_eq!(partial.iter().map(Option::as_deref).collect::<Vec<_>>(), [Some("MASTER"), Some("c"), Some("f"), None, None]);
}

#[test]
fn renaming_a_top_level_field_is_still_checked_against_top_level_names() {
    let mut doc = dotted_form();
    let err = rename(&mut doc, "c", "d").unwrap_err();
    assert_eq!(err, FormError::Invalid("a field named \"d\" already exists".into()));
    assert_eq!(own_name(&doc, 8).as_deref(), Some("c"), "a refused rename changes nothing");
    // A kid's partial name is no top-level name: MASTER.a leaves "a" free.
    assert_eq!(rename(&mut doc, "c", "a").unwrap(), "a");
    let doc = reopen(&doc);
    let names: Vec<String> = fields(&doc).into_iter().map(|f| f.name).collect();
    assert_eq!(names, ["MASTER.a", "MASTER.b", "MASTER.e", "a", "d"]);
}

#[test]
fn deleting_works_with_a_form_dictionary_inside_the_catalog() {
    let mut doc = fixture();
    let root = doc.root().unwrap();
    let af = doc.get(pdfcraft_cos::ObjRef::new(4, 0)).as_dict().cloned().unwrap();
    doc.update_dict(root, |d| d.set(b"AcroForm".to_vec(), Object::Dict(af))).unwrap();
    let before = fields(&doc).len();
    delete_field(&mut doc, "name").unwrap();
    let all = fields(&reopen(&doc));
    assert_eq!(all.len(), before - 1);
    assert!(!all.iter().any(|f| f.name == "name"));
}

fn one_page() -> Document {
    let mut doc = Document::new_empty();
    let pages = doc.get(doc.root().unwrap()).as_dict().unwrap().reference(b"Pages").unwrap();
    let mut p = pdfcraft_cos::Dict::new();
    p.set(b"Type".to_vec(), Object::name("Page"));
    p.set(b"Parent".to_vec(), Object::Ref(pages));
    p.set(b"MediaBox".to_vec(), Object::Array(vec![0.into(), 0.into(), 600.into(), 800.into()]));
    let r = doc.add(p);
    doc.update_dict(pages, |d| {
        d.set(b"Kids".to_vec(), Object::Array(vec![Object::Ref(r)]));
        d.set(b"Count".to_vec(), Object::Int(1));
    })
    .unwrap();
    doc
}

#[test]
fn formats_validation_and_calculations_run_like_acrobat() {
    use crate::af::{CalcOp, Calculate, Format, Validate};
    let mut doc = one_page();
    let text = NewField::Text { multiline: false };
    for (name, y) in [("Price", 700.0), ("Qty", 660.0), ("Total", 620.0), ("Count", 580.0), ("Due", 540.0)] {
        add_field(&mut doc, 0, [50.0, y, 250.0, y + 20.0], &text, Some(name)).unwrap();
    }
    let money = Format::Number { decimals: 2, sep: 0, neg: 0, currency: "$".into(), prepend: true };
    set_props(
        &mut doc,
        "Price",
        &FieldProps { format: Some(money.clone()), validate: Some(Validate::Range { min: Some(0.0), max: None }), ..FieldProps::default() },
    )
    .unwrap();
    set_props(
        &mut doc,
        "Qty",
        &FieldProps {
            format: Some(Format::Number { decimals: 0, sep: 0, neg: 0, currency: String::new(), prepend: true }),
            validate: Some(Validate::Range { min: Some(1.0), max: Some(99.0) }),
            ..FieldProps::default()
        },
    )
    .unwrap();
    set_props(
        &mut doc,
        "Total",
        &FieldProps {
            format: Some(money),
            calculate: Some(Calculate::Notation("Price * Qty".into())),
            read_only: Some(true),
            ..FieldProps::default()
        },
    )
    .unwrap();
    set_props(
        &mut doc,
        "Count",
        &FieldProps { calculate: Some(Calculate::Simple { op: CalcOp::Sum, fields: vec!["Qty".into()] }), ..FieldProps::default() },
    )
    .unwrap();
    set_props(&mut doc, "Due", &FieldProps { format: Some(Format::Date("mmm d, yyyy".into())), ..FieldProps::default() }).unwrap();
    // The scripts are Acrobat's, so Acrobat (and we, after a save) read them back.
    let doc2 = reopen(&doc);
    let total = field(&fields(&doc2), "Total").clone();
    assert_eq!(total.actions.calculate, Calculate::Notation("Price * Qty".into()));
    assert!(matches!(total.actions.format, Format::Number { decimals: 2, .. }));
    let co =
        doc2.get(doc2.root().unwrap()).as_dict().unwrap().get(b"AcroForm").cloned().map(|a| doc2.resolve(&a).as_dict().cloned().unwrap()).unwrap();
    assert_eq!(doc2.resolve(co.get(b"CO").unwrap()).as_array().unwrap().len(), 2, "both calculated fields are in the calculation order");
    let mut doc = doc2;
    // Typing a formatted number stores the number and shows it formatted.
    set_value(&mut doc, "Price", &FieldValue::Text("$1,234.5".into())).unwrap();
    set_value(&mut doc, "Qty", &FieldValue::Text("2".into())).unwrap();
    let all = fields(&doc);
    assert_eq!(field(&all, "Price").value, ["1234.5"]);
    assert!(ap(&doc, &field(&all, "Price").widgets[0]).contains("($1,234.50) Tj"));
    // Calculations ran in order.
    assert_eq!(field(&all, "Total").value, ["2469"]);
    assert!(ap(&doc, &field(&all, "Total").widgets[0]).contains("($2,469.00) Tj"));
    assert_eq!(field(&all, "Count").value, ["2"]);
    // Keystroke and validation errors use Acrobat's messages and change nothing.
    assert_eq!(
        set_value(&mut doc, "Qty", &FieldValue::Text("lots".into())),
        Err(FormError::Format("The value entered does not match the format of the field [ Qty ]".into()))
    );
    assert_eq!(
        set_value(&mut doc, "Qty", &FieldValue::Text("120".into())),
        Err(FormError::Rejected("Invalid value: must be greater than or equal to 1 and less than or equal to 99.".into()))
    );
    assert_eq!(field(&fields(&doc), "Qty").value, ["2"]);
    // Dates: stored as typed, shown in the format; impossible dates are refused.
    set_value(&mut doc, "Due", &FieldValue::Text("10/1/2026".into())).unwrap();
    assert!(ap(&doc, &field(&fields(&doc), "Due").widgets[0]).contains("(Oct 1, 2026) Tj"));
    assert!(set_value(&mut doc, "Due", &FieldValue::Text("2/30/2026".into())).is_err());
    // Clear form recalculates.
    reset(&mut doc, None).unwrap();
    assert_eq!(field(&fields(&doc), "Total").value, ["0"]);
    // Removing a format.
    set_props(&mut doc, "Price", &FieldProps { format: Some(Format::None), ..FieldProps::default() }).unwrap();
    assert_eq!(field(&fields(&doc), "Price").actions.format, Format::None);
}

/// A Calculate script that spells the notation's markers in a string, not in a comment, is kept
/// as a script and runs: the form used to calculate the string's notation instead.
#[test]
fn a_script_that_spells_the_markers_in_a_string_runs_as_a_script() {
    struct Ran;
    impl Scripts for Ran {
        /// Synthetic script hook that returns controlled values/side effects so the calculation-chain behavior is observable.
        fn run(&mut self, _event: FieldEvent, _script: &str, _target: &Field, _value: &str, _fields: &[Field], _doc: &Document) -> ScriptResult {
            ScriptResult { rc: true, value: "ran".into(), value_set: true, changes: Vec::new(), message: None }
        }
    }
    let mut doc = one_page();
    let text = NewField::Text { multiline: false };
    add_field(&mut doc, 0, [50.0, 700.0, 250.0, 720.0], &text, Some("a")).unwrap();
    add_field(&mut doc, 0, [50.0, 660.0, 250.0, 680.0], &text, Some("total")).unwrap();
    let js = "var note = \"BVCALC a EVCALC\"; event.value = 7;";
    set_field_script(&mut doc, "total", "calculate", Some(js)).unwrap();
    set_value(&mut doc, "a", &FieldValue::Text("5".into())).unwrap();
    let all = fields(&doc);
    let total = &field(&all, "total").actions;
    assert_eq!((&total.calculate, total.scripts.calculate.as_deref()), (&af::Calculate::None, Some(js)));
    recalculate_with(&mut doc, &mut Ran).unwrap();
    assert_eq!(field(&fields(&doc), "total").value, ["ran"]);
}

/// The `/JS` string of field `name`'s `/AA /C` action, as stored.
fn calculate_action_js(doc: &Document, name: &str) -> Option<PdfString> {
    let f = field(&fields(doc), name).obj;
    let aa = doc.get(f).as_dict().and_then(|d| d.get(b"AA").cloned()).map(|a| doc.resolve(&a))?;
    let c = aa.as_dict().and_then(|aa| aa.get(b"C").cloned()).map(|c| doc.resolve(&c))?;
    Some(c.as_dict().and_then(|c| c.get(b"JS")).and_then(|s| s.as_string()).expect("/JS is a string").clone())
}

/// Field Properties ▸ Calculate ▸ Custom calculation script (#6630): the script is written as
/// given, as a text string, and reads back as the field's custom script, in the calculation
/// order; a blank one removes the script and the field's place in the order.
#[test]
fn a_custom_calculation_script_is_written_as_given_and_a_blank_one_removes_it() {
    use crate::af::Calculate;
    let mut doc = one_page();
    let text = NewField::Text { multiline: false };
    add_field(&mut doc, 0, [50.0, 700.0, 250.0, 720.0], &text, Some("codice")).unwrap();
    add_field(&mut doc, 0, [50.0, 660.0, 250.0, 680.0], &text, Some("barcode")).unwrap();
    let js = "// Code 39: tra asterischi, così\r\nevent.value = \"*\" + this.getField(\"codice\").value + \"*\";";
    let custom = |js: &str| FieldProps { calculate: Some(Calculate::Custom(js.into())), ..FieldProps::default() };
    set_props(&mut doc, "barcode", &custom(js)).unwrap();
    for doc in [doc.clone(), reopen(&doc)] {
        let all = fields(&doc);
        let actions = &field(&all, "barcode").actions;
        assert_eq!((&actions.calculate, actions.scripts.calculate.as_deref()), (&Calculate::None, Some(js)), "read back as a script");
        assert!(actions.unsupported.contains(&"calculate"));
        let stored = calculate_action_js(&doc, "barcode").expect("an /AA /C action");
        assert_eq!(stored.bytes, pdfcraft_cos::PdfString::text(js).bytes, "a text string, so ì isn't UTF-8 bytes another viewer reads as ì's pieces");
        let order = calculation_order(&doc, &all);
        assert_eq!(order.fields.iter().map(|f| (f.name.as_str(), f.listed)).collect::<Vec<_>>(), [("barcode", true)]);
        assert_eq!(order.fields[0].reads, ["codice"]);
    }
    for blank in ["", " \n\t"] {
        let mut doc = doc.clone();
        set_props(&mut doc, "barcode", &custom(blank)).unwrap();
        let all = fields(&doc);
        let actions = &field(&all, "barcode").actions;
        assert_eq!((&actions.calculate, actions.scripts.calculate.as_deref()), (&Calculate::None, None), "{blank:?}");
        assert!(calculate_action_js(&doc, "barcode").is_none(), "{blank:?} writes no /C");
        assert!(calculation_order(&doc, &all).fields.is_empty(), "{blank:?} leaves the calculation order");
    }
}

/// A sum and a notation are still written as the AF calls they are, byte for byte, beside the
/// custom script that is written as a text string (#6630).
#[test]
fn a_sum_and_a_notation_are_written_as_their_af_calls() {
    use crate::af::{CalcOp, Calculate, calculate_js};
    let mut doc = one_page();
    let text = NewField::Text { multiline: false };
    for (i, name) in ["a", "b", "total"].into_iter().enumerate() {
        let y = 700.0 - 40.0 * i as f64;
        add_field(&mut doc, 0, [50.0, y, 250.0, y + 20.0], &text, Some(name)).unwrap();
    }
    let sum = Calculate::Simple { op: CalcOp::Sum, fields: vec!["a".into(), "b".into()] };
    for c in [sum, Calculate::Notation("a * b".into())] {
        set_props(&mut doc, "total", &FieldProps { calculate: Some(c.clone()), ..FieldProps::default() }).unwrap();
        let js = calculate_js(&c).unwrap();
        assert_eq!(calculate_action_js(&doc, "total").map(|s| s.bytes), Some(js.into_bytes()), "{c:?}");
        let all = fields(&reopen(&doc));
        assert_eq!((&field(&all, "total").actions.calculate, &field(&all, "total").actions.scripts.calculate), (&c, &None));
    }
}

/// An unsupported first AF call keeps the entire script and reaches the caller's interpreter.
#[test]
fn unsupported_first_validation_call_preserves_custom_script_dispatch() {
    const JS: &str = "if (event.value < 50) AFRange_Validate(true, 10 + 5, false, 0); else AFRange_Validate(false, 0, true, 100);";
    struct RejectingInterpreter {
        calls: usize,
    }
    impl Scripts for RejectingInterpreter {
        fn run(&mut self, event: FieldEvent, script: &str, target: &Field, value: &str, _fields: &[Field], _doc: &Document) -> ScriptResult {
            assert_eq!(event, FieldEvent::Validate);
            assert_eq!(script, JS);
            assert_eq!(target.name, "amount");
            self.calls += 1;
            ScriptResult { rc: false, value: value.into(), value_set: false, changes: Vec::new(), message: Some("custom validation ran".into()) }
        }
    }
    let mut doc = one_page();
    add_field(&mut doc, 0, [50.0, 700.0, 250.0, 720.0], &NewField::Text { multiline: false }, Some("amount")).unwrap();
    set_value(&mut doc, "amount", &FieldValue::Text("20".into())).unwrap();
    set_field_script(&mut doc, "amount", "validate", Some(JS)).unwrap();
    let reopened = reopen(&doc);
    for mut doc in [doc, reopened] {
        let all = fields(&doc);
        let actions = &field(&all, "amount").actions;
        assert_eq!(actions.validate, af::Validate::None);
        assert_eq!(actions.scripts.validate.as_deref(), Some(JS));
        assert!(actions.unsupported.contains(&"validate"));
        let mut scripts = RejectingInterpreter { calls: 0 };
        assert_eq!(
            set_value_with(&mut doc, "amount", &FieldValue::Text("10".into()), &mut scripts),
            Err(FormError::Rejected("custom validation ran".into()))
        );
        assert_eq!(scripts.calls, 1);
        assert_eq!(field(&fields(&doc), "amount").value, ["20"]);
    }
}

/// Renaming a field renames it in the calculations that read it: a sum dropped it, notation
/// read it as 0 and a script read a field that no longer existed.
#[test]
fn renaming_a_field_renames_it_in_the_calculations_that_read_it() {
    use crate::af::{CalcOp, Calculate};
    let mut doc = one_page();
    let text = NewField::Text { multiline: false };
    for (i, name) in ["a", "b", "sum", "product", "script"].into_iter().enumerate() {
        let y = 700.0 - 40.0 * i as f64;
        add_field(&mut doc, 0, [50.0, y, 250.0, y + 20.0], &text, Some(name)).unwrap();
    }
    let calculate = |c: Calculate| FieldProps { calculate: Some(c), ..FieldProps::default() };
    set_props(&mut doc, "sum", &calculate(Calculate::Simple { op: CalcOp::Sum, fields: vec!["a".into(), "b".into()] })).unwrap();
    set_props(&mut doc, "product", &calculate(Calculate::Notation("a * b + ab".into()))).unwrap();
    set_field_script(&mut doc, "script", "calculate", Some("event.value = getField(\"a\").value + getField(\"b\").value;")).unwrap();
    set_props(&mut doc, "a", &FieldProps { name: Some("qty".into()), ..FieldProps::default() }).unwrap();
    let check = |doc: &Document| {
        let all = fields(doc);
        assert_eq!(field(&all, "sum").actions.calculate, Calculate::Simple { op: CalcOp::Sum, fields: vec!["qty".into(), "b".into()] });
        assert_eq!(field(&all, "product").actions.calculate, Calculate::Notation("qty * b + ab".into()));
        let script = field(&all, "script").actions.scripts.calculate.clone();
        assert_eq!(script.as_deref(), Some("event.value = getField(\"qty\").value + getField(\"b\").value;"));
    };
    check(&doc);
    let mut doc = reopen(&doc);
    check(&doc);
    set_value(&mut doc, "qty", &FieldValue::Text("10".into())).unwrap();
    set_value(&mut doc, "b", &FieldValue::Text("2".into())).unwrap();
    let all = fields(&doc);
    assert_eq!((field(&all, "sum").value.clone(), field(&all, "product").value.clone()), (vec!["12".to_string()], vec!["20".to_string()]));
}

/// A dotted name moves the field under new parent fields (#2696), and the calculations that read
/// it follow it to its full new name, as they follow a plain rename.
#[test]
fn a_dotted_rename_moves_the_field_and_its_calculations_follow() {
    use crate::af::{CalcOp, Calculate};
    let mut doc = one_page();
    let text = NewField::Text { multiline: false };
    for (i, name) in ["a", "b", "sum", "script"].into_iter().enumerate() {
        let y = 700.0 - 40.0 * i as f64;
        add_field(&mut doc, 0, [50.0, y, 250.0, y + 20.0], &text, Some(name)).unwrap();
    }
    let calculate =
        FieldProps { calculate: Some(Calculate::Simple { op: CalcOp::Sum, fields: vec!["a".into(), "b".into()] }), ..FieldProps::default() };
    set_props(&mut doc, "sum", &calculate).unwrap();
    set_field_script(&mut doc, "script", "calculate", Some("event.value = getField(\"a\").value;")).unwrap();
    set_props(&mut doc, "a", &FieldProps { name: Some("Group.a".into()), ..FieldProps::default() }).unwrap();
    let mut doc = reopen(&doc);
    let all = fields(&doc);
    assert!(all.iter().any(|f| f.name == "Group.a") && all.iter().all(|f| f.name != "a"));
    assert_eq!(field(&all, "sum").actions.calculate, Calculate::Simple { op: CalcOp::Sum, fields: vec!["Group.a".into(), "b".into()] });
    assert_eq!(field(&all, "script").actions.scripts.calculate.as_deref(), Some("event.value = getField(\"Group.a\").value;"));
    set_value(&mut doc, "Group.a", &FieldValue::Text("10".into())).unwrap();
    set_value(&mut doc, "b", &FieldValue::Text("2".into())).unwrap();
    assert_eq!(field(&fields(&doc), "sum").value, ["12"]);
}

/// The rename reaches a script stored as a stream, an indirect action and the only widget's
/// actions; it leaves a script that isn't UTF-8 as it is, and a name another field still has.
#[test]
fn a_rename_reaches_every_stored_form_of_a_calculation() {
    let widget = |name: &str, y: u32, rest: &str| {
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /Rect [50 {y} 250 {}] /P 3 0 R {rest} >>", y + 20)
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R 7 0 R 11 0 R 12 0 R 13 0 R 15 0 R] >>".into(),
        "<< /Fields [5 0 R 6 0 R 7 0 R 11 0 R 12 0 R 13 0 R 14 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
        widget("a", 700, ""),
        widget("stream", 660, "/AA << /C 8 0 R >>"),
        widget("bytes", 620, "/AA << /C << /S /JavaScript /JS 10 0 R >> >>"),
        "<< /S /JavaScript /JS 9 0 R >>".into(),
        "<< /Length 34 >>\nstream\nevent.value = getField(\"a\").value;\nendstream".into(),
        "<< /Length 85 /Filter /ASCIIHexDecode >>\nstream\n2F2A20FF202A2F206576656E742E76616C7565203D206765744669656C6428226122292E76616C75653B>\nendstream".into(),
        widget("dup", 580, ""),
        widget("dup", 540, ""),
        widget("both", 500, "/AA << /C << /S /JavaScript /JS (AFSimple_Calculate\\(\"SUM\", new Array\\(\"dup\", \"a\"\\)\\);) >> >>"),
        "<< /FT /Tx /T (kid) /Kids [15 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /Parent 14 0 R /Rect [50 460 250 480] /P 3 0 R /AA << /C << /S /JavaScript /JS (event.value = getField\\('a'\\).value;) >> >> >>".into(),
    ];
    let mut doc = document(&objs);
    let calc = |doc: &Document, name: &str| {
        let all = fields(doc);
        let f = field(&all, name);
        (f.actions.calculate.clone(), f.actions.scripts.calculate.clone().unwrap_or_default())
    };
    assert!(calc(&doc, "stream").1.contains("getField(\"a\")"), "{:?}", calc(&doc, "stream"));
    set_props(&mut doc, "a", &FieldProps { name: Some("qty".into()), ..FieldProps::default() }).unwrap();
    let doc = reopen(&doc);
    assert_eq!(calc(&doc, "stream").1, "event.value = getField(\"qty\").value;");
    assert_eq!(calc(&doc, "kid").1, "event.value = getField(\"qty\").value;");
    assert!(calc(&doc, "bytes").1.contains("getField(\"a\")"), "a script that isn't UTF-8 is not written back");
    assert_eq!(calc(&doc, "both").0, af::Calculate::Simple { op: af::CalcOp::Sum, fields: vec!["dup".into(), "qty".into()] });
    let mut doc = doc;
    set_props(&mut doc, "dup", &FieldProps { name: Some("dup2".into()), ..FieldProps::default() }).unwrap();
    assert_eq!(
        calc(&doc, "both").0,
        af::Calculate::Simple { op: af::CalcOp::Sum, fields: vec!["dup".into(), "qty".into()] },
        "the other dup keeps the name"
    );
}

/// A rename rewrites the field name in every script of the document: a Validate script, a
/// button Mouse Up, and a document-level script. A script that builds its field name at run
/// time is reported as one it couldn't check, not silently left.
#[test]
fn a_rename_rewrites_every_script_and_reports_built_names() {
    let objs: Vec<String> = vec![
        // Object numbers are 1-based: objs[i] is object i+1.
        // 1 Catalog, 2 Pages, 3 Page, 4 AcroForm, 5 Stock, 6 Reset, 7 Built,
        // 8 Validate, 9 Mouse Up, 10 Calculate (built name), 11 /Names, 12 OpenAction,
        // 13 JS tree node, 14 document-level script.
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R /Names 11 0 R /OpenAction 12 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R 7 0 R] >>".into(),
        "<< /Fields [5 0 R 6 0 R 7 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
        // Text field "Stock" with a Validate script (obj 8) that reads getField("Stock").
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (Stock) /Rect [50 700 250 720] /P 3 0 R /AA << /V 8 0 R >> >>".into(),
        // Button field "Reset" with a Mouse Up action (obj 9) that calls resetForm(["Stock"]).
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (Reset) /Rect [50 660 250 680] /P 3 0 R /A 9 0 R >>".into(),
        // Text field "Built" with a Calculate script (obj 10) that builds its name at run time.
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (Built) /Rect [50 620 250 640] /P 3 0 R /AA << /C 10 0 R >> >>".into(),
        // Validate script (obj 8): reads getField("Stock").
        "<< /S /JavaScript /JS (if (event.value > 100) { app.alert(\"Too high\"); event.rc = false; } var s = getField(\"Stock\");) >>".into(),
        // Mouse Up action (obj 9): resetForm(["Stock"]).
        "<< /S /JavaScript /JS (this.resetForm([\"Stock\"]);) >>".into(),
        // Calculate script (obj 10): builds name at run time.
        "<< /S /JavaScript /JS (var i = 0; var f = getField(\"row\" + i); event.value = f.value;) >>".into(),
        // /Names /JavaScript tree (obj 11).
        "<< /JavaScript 13 0 R >>".into(),
        // OpenAction (obj 12): a document-level script that reads getField("Stock").
        "<< /S /JavaScript /JS (var s = getField(\"Stock\"); app.alert(s.value);) >>".into(),
        // The JavaScript tree node (obj 13).
        "<< /Names [(DocScript) 14 0 R] >>".into(),
        // The document-level script (obj 14).
        "<< /S /JavaScript /JS (var s = getField(\"Stock\"); app.alert(s.value);) >>".into(),
    ];
    let mut doc = document(&objs);
    // Rename Stock to StockLevel.
    set_props(&mut doc, "Stock", &FieldProps { name: Some("StockLevel".into()), ..FieldProps::default() }).unwrap();
    let doc = reopen(&doc);
    // Check the Validate script was rewritten.
    let all = fields(&doc);
    let stock = field(&all, "StockLevel");
    let v_script = stock.actions.scripts.validate.clone().unwrap_or_default();
    assert!(v_script.contains("getField(\"StockLevel\")"), "Validate script should use new name: {v_script}");
    // Check the built-name script was left as-is (it builds its name at run time).
    let built = field(&all, "Built");
    let c_script = built.actions.scripts.calculate.clone().unwrap_or_default();
    assert!(c_script.contains("getField(\"row\""), "Built-name script should be left as-is: {c_script}");
    // The Mouse Up action (obj 9, referenced by the Reset button's /A) and the
    // document-level script (obj 14, in the /Names /JavaScript tree) are also rewritten;
    // check them through the raw document.
    let mouseup = doc.get(ObjRef::new(9, 0));
    let a = mouseup.as_dict().expect("Mouse Up action should be a dict");
    let js_obj = a.get(b"JS").map(|js| doc.resolve(js));
    if let Some(js) = js_obj.as_deref() {
        let js = match js {
            Object::String(s) => s.to_text(),
            _ => String::new(),
        };
        assert!(js.contains("resetForm([\"StockLevel\"])"), "Mouse Up should use new name: {js}");
    }
    let script14 = doc.get(ObjRef::new(14, 0));
    let script = script14.as_dict().expect("Document-level script should be a dict");
    let js_obj = script.get(b"JS").map(|js| doc.resolve(js));
    if let Some(js) = js_obj.as_deref() {
        let js = match js {
            Object::String(s) => s.to_text(),
            _ => String::new(),
        };
        assert!(js.contains("getField(\"StockLevel\")"), "Document-level script should use new name: {js}");
    }
}

/// The calculation order is read with what each formula reads and what is wrong with the order;
/// Fix order moves only what must move, and the order it writes is kept across a save.
#[test]
fn the_calculation_order_is_checked_fixed_and_kept() {
    use crate::af::{CalcOp, Calculate};
    use crate::calc_order::CalculationIssue::{Cycle, RunsTooEarly};
    let mut doc = one_page();
    let text = NewField::Text { multiline: false };
    for (i, name) in ["qty", "price", "shipping", "sub", "total", "grand", "tax"].into_iter().enumerate() {
        let y = 700.0 - 40.0 * i as f64;
        add_field(&mut doc, 0, [50.0, y, 250.0, y + 20.0], &text, Some(name)).unwrap();
    }
    let calculate = |c: Calculate| FieldProps { calculate: Some(c), ..FieldProps::default() };
    let sum = |names: &[&str]| calculate(Calculate::Simple { op: CalcOp::Sum, fields: names.iter().map(|n| n.to_string()).collect() });
    // Each calculation joins the end of the order, so this chain is written backwards.
    set_props(&mut doc, "grand", &sum(&["total"])).unwrap();
    set_props(&mut doc, "total", &sum(&["sub", "shipping"])).unwrap();
    set_props(&mut doc, "sub", &calculate(Calculate::Notation("qty * price".into()))).unwrap();
    set_field_script(&mut doc, "tax", "calculate", Some("event.value = getField(\"total\").value * 0.2; // getField(\"grand\")")).unwrap();
    for (name, v) in [("qty", "2"), ("price", "10"), ("shipping", "5")] {
        set_value(&mut doc, name, &FieldValue::Text(v.into())).unwrap();
    }
    let value = |doc: &Document, name: &str| field(&fields(doc), name).value.clone();
    assert_eq!((value(&doc, "total"), value(&doc, "grand")), (vec!["25".to_string()], vec!["0".to_string()]), "grand runs too early: stale");
    let order = calculation_order(&doc, &fields(&doc));
    let names: Vec<&str> = order.fields.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["grand", "total", "sub", "tax"]);
    let issues: Vec<_> = order.fields.iter().map(|f| f.issues.clone()).collect();
    assert_eq!(issues, [vec![RunsTooEarly { field: "total".into() }], vec![RunsTooEarly { field: "sub".into() }], vec![], vec![]]);
    assert_eq!(order.fields[1].reads, ["sub", "shipping"]);
    assert_eq!(order.fields[3].reads, ["total"], "a name in a comment isn't read");
    assert!(order.fields.iter().all(|f| f.listed) && order.extra.is_empty());
    assert!(order.fixable());
    assert_eq!(order.fixed(), ["sub", "total", "grand", "tax"]);
    set_calculation_order(&mut doc, &order.fixed()).unwrap();
    recalculate(&mut doc).unwrap();
    assert_eq!((value(&doc, "total"), value(&doc, "grand")), (vec!["25".to_string()], vec!["25".to_string()]));
    let mut doc = reopen(&doc);
    let order = calculation_order(&doc, &fields(&doc));
    assert_eq!(order.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["sub", "total", "grand", "tax"], "kept across a save");
    assert!(order.fields.iter().all(|f| f.issues.is_empty()) && !order.fixable());
    // Names given first, the others after them in their order.
    set_calculation_order(&mut doc, &["tax".into()]).unwrap();
    let names = |doc: &Document| calculation_order(doc, &fields(doc)).fields.into_iter().map(|f| f.name).collect::<Vec<_>>();
    assert_eq!(names(&doc), ["tax", "sub", "total", "grand"]);
    for (bad, error) in [
        (vec!["qty"], FormError::Invalid("qty has no calculation".into())),
        (vec!["nope"], FormError::NoSuchField("nope".into())),
        (vec!["sub", "sub"], FormError::Invalid("sub is in the order twice".into())),
    ] {
        let bad: Vec<String> = bad.into_iter().map(String::from).collect();
        assert_eq!(set_calculation_order(&mut doc, &bad), Err(error));
    }
    assert_eq!(names(&doc), ["tax", "sub", "total", "grand"], "a refused order changes nothing");
    // A loop: sub now reads grand, which reads total, which reads sub. Its new formula keeps its
    // place in the order. Fix order can't fix a loop, and leaves it in its order.
    set_props(&mut doc, "sub", &calculate(Calculate::Notation("qty * price + grand".into()))).unwrap();
    let order = calculation_order(&doc, &fields(&doc));
    let issues: Vec<(&str, &[_])> = order.fields.iter().map(|f| (f.name.as_str(), f.issues.as_slice())).collect();
    assert_eq!(issues[0], ("tax", &[RunsTooEarly { field: "total".into() }][..]));
    assert_eq!(
        issues[1..],
        [
            ("sub", &[Cycle { fields: vec!["grand".into()] }][..]),
            ("total", &[Cycle { fields: vec!["sub".into()] }][..]),
            ("grand", &[Cycle { fields: vec!["total".into()] }][..]),
        ]
    );
    assert_eq!(order.fixed(), ["sub", "total", "tax", "grand"], "only tax moves, to just after total");
}

/// `set_props` refuses a notation it couldn't store as written before it writes anything: the
/// tooltip given with it, which is written before the calculation, isn't set either.
#[test]
fn a_notation_that_cannot_be_stored_changes_nothing() {
    use crate::af::Calculate;
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R] >>".into(),
        "<< /Fields [5 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (total) /Rect [50 700 140 711] /P 3 0 R >>".into(),
    ];
    let mut doc = document(&objs);
    for n in ["", "a EVCALC b", "a */ b", "a\\"] {
        let props = FieldProps { tooltip: Some("Total".into()), calculate: Some(Calculate::Notation(n.into())), ..Default::default() };
        assert!(set_props(&mut doc, "total", &props).is_err(), "{n:?}");
        let all = fields(&doc);
        let f = field(&all, "total");
        assert_eq!((f.tooltip.as_deref(), &f.actions.calculate), (None, &Calculate::None), "{n:?} changed nothing");
    }
}

/// A formula that reads a field the form doesn't have is flagged, whichever kind of formula it
/// is: a field deleted from under a sum, a typo in notation, a script's `getField`. So is a
/// script that builds the names it reads. Neither is an order Fix order can fix.
#[test]
fn missing_fields_and_built_names_are_flagged() {
    use crate::af::{CalcOp, Calculate};
    use crate::calc_order::CalculationIssue::{BuiltNames, MissingField};
    let mut doc = one_page();
    let text = NewField::Text { multiline: false };
    for (i, name) in ["qty", "gone", "sum", "notation", "script", "built"].into_iter().enumerate() {
        let y = 700.0 - 40.0 * i as f64;
        add_field(&mut doc, 0, [50.0, y, 250.0, y + 20.0], &text, Some(name)).unwrap();
    }
    let calculate = |c: Calculate| FieldProps { calculate: Some(c), ..FieldProps::default() };
    set_props(&mut doc, "sum", &calculate(Calculate::Simple { op: CalcOp::Sum, fields: vec!["qty".into(), "gone".into()] })).unwrap();
    set_props(&mut doc, "notation", &calculate(Calculate::Notation("qty * nope".into()))).unwrap();
    // qty has one widget, but a widget name is no field: recalculation and getField give qty.0
    // nothing, so it is as missing as qty.1.
    let script = "event.value = getField(\"qty\").value + getField(\"ghost\").value + getField(\"qty.0\").value + getField(\"qty.1\").value;";
    set_field_script(&mut doc, "script", "calculate", Some(script)).unwrap();
    set_field_script(&mut doc, "built", "calculate", Some("event.value = getField(\"qty\").value + getField(\"row\" + 1).value;")).unwrap();
    let issues = |doc: &Document| {
        let order = calculation_order(doc, &fields(doc));
        assert!(!order.fixable(), "nothing Fix order can fix");
        order.fields.into_iter().map(|f| (f.name, f.issues)).collect::<Vec<_>>()
    };
    let expected = |sum: Vec<_>| {
        vec![
            ("sum".to_owned(), sum),
            ("notation".to_owned(), vec![MissingField { field: "nope".into() }]),
            (
                "script".to_owned(),
                vec![MissingField { field: "ghost".into() }, MissingField { field: "qty.0".into() }, MissingField { field: "qty.1".into() }],
            ),
            ("built".to_owned(), vec![BuiltNames]),
        ]
    };
    assert_eq!(issues(&doc), expected(vec![]));
    delete_field(&mut doc, "gone").unwrap();
    assert_eq!(issues(&doc), expected(vec![MissingField { field: "gone".into() }]), "a deleted field leaves the sum reading nothing");
    assert_eq!(issues(&reopen(&doc)), expected(vec![MissingField { field: "gone".into() }]));
    let order = calculation_order(&doc, &fields(&doc));
    assert_eq!(order.fields[3].reads, ["qty"], "the names it does know are still read");
}

/// An order form's rows, as a public one lays them out: an editable drop-down quantity whose blank
/// option, and starting value, is a single space, a prefilled price, the row's product and a total
/// over the rows. A blank quantity is 0, so its row is 0; a quantity cleared to nothing on a row
/// without a price leaves the product nothing to multiply, and it is 0 too, not 1.
#[test]
fn an_order_form_with_blank_drop_down_quantities_totals_only_the_chosen_rows() {
    let tx = |name: &str, y: u32, rest: &str| {
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /Rect [250 {y} 350 {}] /P 3 0 R {rest} >>", y + 20)
    };
    let qty = |name: &str, y: u32| {
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Ch /Ff 393216 /T ({name}) /Opt [( ) (1) (2) (3)] /V ( ) /Rect [50 {y} 150 {}] /P 3 0 R >>",
            y + 20
        )
    };
    let prd = |row: u32| {
        format!("/AA << /C << /S /JavaScript /JS (AFSimple_Calculate\\(\"PRD\", new Array \\(\"QTY {row}\", \"price {row}\"\\)\\);) >> >>")
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R 12 0 R 13 0 R 14 0 R] >>".into(),
        "<< /Fields [5 0 R 6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R 12 0 R 13 0 R 14 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
        qty("QTY 0", 700),
        tx("price 0", 700, "/V (605)"),
        tx("Total 0", 700, &format!("/V (0) {}", prd(0))),
        qty("QTY 1", 660),
        tx("price 1", 660, "/V (780)"),
        tx("Total 1", 660, &format!("/V (0) {}", prd(1))),
        qty("QTY 2", 620),
        tx("price 2", 620, ""),
        tx("Total 2", 620, &format!("/V (0) {}", prd(2))),
        tx(
            "Total",
            580,
            r#"/V (0) /AA << /C << /S /JavaScript /JS (AFSimple_Calculate\("SUM", new Array \("Total 0", "Total 1", "Total 2"\)\);) >> >>"#,
        ),
    ];
    let mut doc = document(&objs);
    let totals = |doc: &Document| {
        let all = fields(doc);
        ["Total 0", "Total 1", "Total 2", "Total"].map(|n| field(&all, n).value.first().cloned().unwrap_or_default())
    };
    recalculate(&mut doc).unwrap();
    assert_eq!(totals(&doc), ["0", "0", "0", "0"], "every quantity blank: a single space is worth 0");
    set_value(&mut doc, "QTY 0", &FieldValue::Text("2".into())).unwrap();
    assert_eq!(totals(&doc), ["1210", "0", "0", "1210"], "only the chosen row");
    set_value(&mut doc, "QTY 2", &FieldValue::Text(String::new())).unwrap();
    assert_eq!(totals(&doc), ["1210", "0", "0", "1210"], "a quantity cleared on a row without a price");
    let doc = reopen(&doc);
    assert_eq!(totals(&doc), ["1210", "0", "0", "1210"], "kept across a save");
}

/// A blank field counts as 0: quantity × price with no quantity is 0, not the price.
#[test]
fn a_blank_field_counts_as_zero_in_a_calculation() {
    let tx = |name: &str, y: u32, rest: &str| {
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /Rect [250 {y} 350 {}] /P 3 0 R {rest} >>", y + 20)
    };
    let calc = |op: &str| format!("/AA << /C << /S /JavaScript /JS (AFSimple_Calculate\\(\"{op}\", new Array \\(\"price\", \"qty\"\\)\\);) >> >>");
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R 7 0 R 8 0 R 9 0 R] >>".into(),
        "<< /Fields [5 0 R 6 0 R 7 0 R 8 0 R 9 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
        tx("price", 700, "/V (10)"),
        tx("qty", 660, ""),
        tx("product", 620, &calc("PRD")),
        tx("average", 580, &calc("AVG")),
        tx("least", 540, &calc("MIN")),
    ];
    let mut doc = document(&objs);
    recalculate(&mut doc).unwrap();
    let all = fields(&doc);
    let values = ["product", "average", "least"].map(|n| field(&all, n).value.first().cloned().unwrap_or_default());
    assert_eq!(values, ["0", "5", "0"]);
}

/// A form of one calculated field and one field without a calculation whose name is `long` bytes,
/// with `/CO` naming that field `times` times.
fn long_named_field_in_co(long: usize, times: usize) -> Document {
    let name = "n".repeat(long);
    let co = "6 0 R ".repeat(times);
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R] >>".into(),
        format!("<< /Fields [5 0 R 6 0 R] /DA (/Helv 0 Tf 0 g) /CO [5 0 R {co}] >>"),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (c) /Rect [50 700 250 720] /P 3 0 R /AA << /C << /S /JavaScript /JS (AFSimple_Calculate\\(\"SUM\", \"a\"\\);) >> >> >>".into(),
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /Rect [50 660 250 680] /P 3 0 R >>"),
    ];
    document(&objs)
}

/// One long field name written in many `/CO` entries is listed within an allowance of 16 MiB of
/// text (each entry costs its text and 24 bytes), not copied once per entry; the rest are counted
/// in `extra_omitted`. Twenty entries of a 1 MiB name used to be listed in full (20 MiB).
#[test]
fn calculation_order_extra_entries_are_listed_within_an_allowance() {
    let doc = long_named_field_in_co(1 << 20, 20);
    let order = calculation_order(&doc, &fields(&doc));
    assert_eq!(order.extra.len(), 15, "16 MiB holds fifteen entries of 1 MiB and 24 bytes");
    assert!(order.extra.iter().all(|n| n.len() == 1 << 20));
    assert_eq!(order.extra_omitted, 5, "the other five are counted, not listed");
    assert_eq!(order.fields.len(), 1, "the calculated field is read as before");
}

/// An ordinary form lists every extra entry and omits none; Fix order stays available when the
/// only extra entries are the omitted ones.
#[test]
fn calculation_order_omits_nothing_within_the_allowance_and_stays_fixable_past_it() {
    let doc = long_named_field_in_co(10, 3);
    let order = calculation_order(&doc, &fields(&doc));
    assert_eq!((order.extra.len(), order.extra_omitted), (3, 0));
    // A name as long as the allowance: nothing is listed, every entry is counted, and the
    // order still says it can be fixed (the extra entries go when it is set).
    let mut doc = long_named_field_in_co(16 << 20, 2);
    let order = calculation_order(&doc, &fields(&doc));
    assert_eq!((order.extra.len(), order.extra_omitted), (0, 2));
    assert!(order.fixable());
    set_calculation_order(&mut doc, &order.fixed()).unwrap();
    let after = calculation_order(&doc, &fields(&doc));
    assert_eq!((after.extra.len(), after.extra_omitted, after.fixable()), (0, 0, false), "setting the order writes /CO afresh");
}

/// `/CO` as other tools leave it: a calculated field missing, a field without a calculation, an
/// entry repeated, a reference to nothing and a number. The order reads around them, and setting
/// the order writes `/CO` afresh.
#[test]
fn a_calculation_order_with_gaps_and_extra_entries() {
    let widget = |name: &str, y: u32, rest: &str| {
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /Rect [50 {y} 250 {}] /P 3 0 R {rest} >>", y + 20)
    };
    let sum = |names: &str| format!("/AA << /C << /S /JavaScript /JS (AFSimple_Calculate\\(\"SUM\", \"{names}\"\\);) >> >>");
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R 7 0 R 8 0 R] >>".into(),
        "<< /Fields [5 0 R 6 0 R 7 0 R 8 0 R] /DA (/Helv 0 Tf 0 g) /CO [6 0 R 5 0 R 6 0 R 99 0 R 12] >>".into(),
        widget("a", 700, "/V (3)"),
        widget("listed", 660, &sum("a")),
        widget("unlisted", 620, &sum("listed")),
        widget("b", 580, "/V (4)"),
    ];
    let mut doc = document(&objs);
    let order = calculation_order(&doc, &fields(&doc));
    let rows: Vec<(&str, bool, &[_])> = order.fields.iter().map(|f| (f.name.as_str(), f.listed, f.issues.as_slice())).collect();
    assert_eq!(rows, [("listed", true, &[][..]), ("unlisted", false, &[crate::calc_order::CalculationIssue::NotInOrder][..])]);
    assert_eq!(order.extra, ["a", "listed", "99 0 R", "not a reference"]);
    assert!(order.fixable());
    assert_eq!(order.fixed(), ["listed", "unlisted"]);
    assert_eq!(recalculate(&mut doc), Ok(2), "the unlisted field calculates too, after the listed one");
    assert_eq!(field(&fields(&doc), "unlisted").value, ["3"]);
    set_calculation_order(&mut doc, &[]).unwrap();
    let doc = reopen(&doc);
    let co = acroform(&doc).and_then(|af| af.get(b"CO").cloned()).unwrap();
    let refs: Vec<_> = doc.resolve(&co).as_array().unwrap().iter().filter_map(Object::as_ref).collect();
    assert_eq!(refs, [field(&fields(&doc), "listed").obj, field(&fields(&doc), "unlisted").obj], "every calculated field once, nothing else");
    assert!(!calculation_order(&doc, &fields(&doc)).fixable());
}

/// Two calculated fields with one full name (a malformed form: a full name is one field). The
/// order names them both, so a repeated name stands for the next of them in the current order:
/// the current order sets back unchanged, and Fix order and moves work around them.
#[test]
fn two_fields_with_one_name_keep_their_places_in_the_order() {
    let widget = |name: &str, y: u32, reads: &str| {
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /Rect [50 {y} 250 {}] /P 3 0 R /AA << /C << /S /JavaScript /JS (AFSimple_Calculate\\(\"SUM\", \"{reads}\"\\);) >> >> >>",
            y + 20
        )
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R 7 0 R 8 0 R] >>".into(),
        "<< /Fields [5 0 R 6 0 R 7 0 R 8 0 R] /DA (/Helv 0 Tf 0 g) /CO [6 0 R 7 0 R 5 0 R] >>".into(),
        widget("dup", 700, "x"),
        widget("dup", 660, "src"),
        widget("src", 620, "x"),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (x) /Rect [50 580 250 600] /P 3 0 R /V (3) >>".into(),
    ];
    let mut doc = document(&objs);
    // Each dup told apart by what it reads.
    let rows = |doc: &Document| -> Vec<(String, Vec<String>, bool)> {
        calculation_order(doc, &fields(doc)).fields.into_iter().map(|f| (f.name, f.reads, f.issues.is_empty())).collect()
    };
    let row = |name: &str, reads: &str, ok: bool| (name.to_owned(), vec![reads.to_owned()], ok);
    assert_eq!(rows(&doc), [row("dup", "src", false), row("src", "x", true), row("dup", "x", true)]);
    // Each row is its own field object, so a caller can find the right formula for each dup.
    let all = fields(&doc);
    for c in calculation_order(&doc, &all).fields {
        let f = all.iter().find(|f| f.obj == c.obj).unwrap();
        assert_eq!((&f.name, f.actions.calculate.reads()), (&c.name, c.reads.clone()));
    }
    let current: Vec<String> = ["dup", "src", "dup"].map(String::from).into();
    set_calculation_order(&mut doc, &current).unwrap();
    assert_eq!(rows(&doc), [row("dup", "src", false), row("src", "x", true), row("dup", "x", true)], "the current order sets back unchanged");
    let order = calculation_order(&doc, &fields(&doc));
    assert_eq!(order.fixed(), ["src", "dup", "dup"]);
    set_calculation_order(&mut doc, &order.fixed()).unwrap();
    assert_eq!(rows(&doc), [row("src", "x", true), row("dup", "src", true), row("dup", "x", true)], "the dup that reads src moves after it");
    // Each dup calculates, not the first of them twice.
    assert_eq!(recalculate(&mut doc), Ok(3));
    let values: Vec<Vec<String>> = fields(&doc).into_iter().filter(|f| f.name == "dup").map(|f| f.value).collect();
    assert_eq!(values, [["3"], ["3"]]);
    // A name given alone stands for the first of its fields in the current order.
    set_calculation_order(&mut doc, &["dup".into()]).unwrap();
    assert_eq!(rows(&doc)[0], row("dup", "src", false));
    let thrice: Vec<String> = ["dup", "dup", "dup"].map(String::from).into();
    assert_eq!(set_calculation_order(&mut doc, &thrice), Err(FormError::Invalid("dup is in the order twice".into())));
}

#[test]
fn new_text_fields_fit_their_box() {
    // #1888: a fixed 12 pt was clipped in a short box. New text and date fields take Acrobat's
    // Auto size: the size the box's height gives, smaller where the text is too wide.
    let mut doc = one_page();
    let tf_size = |ap: &str| {
        ap.split("/Helv ")
            .nth(1)
            .and_then(|s| s.split(' ').next())
            .and_then(|n| n.parse::<f64>().ok())
            .unwrap_or_else(|| panic!("no /Helv size in {ap}"))
    };
    for (kind, name, value) in [(NewField::Text { multiline: false }, "short", "Hello world"), (NewField::Date, "date", "10/13/2026")] {
        add_field(&mut doc, 0, [20.0, 20.0, 200.0, 28.0], &kind, Some(name)).unwrap();
        set_value(&mut doc, name, &FieldValue::Text(value.into())).unwrap();
        let f = field(&fields(&doc), name).clone();
        assert_eq!(f.da, "/Helv 0 Tf 0 g", "{name}");
        let size = tf_size(&ap(&doc, &f.widgets[0]));
        assert!(size > 0.0 && size <= 8.0, "{name}: {size} pt in an 8 pt box");
    }
    add_field(&mut doc, 0, [20.0, 50.0, 200.0, 72.0], &NewField::Text { multiline: false }, Some("tall")).unwrap();
    set_value(&mut doc, "tall", &FieldValue::Text("Hello world".into())).unwrap();
    // 22 pt tall, less a 1 pt border and 2 pt padding each side: 16 / 1.15.
    let tall = tf_size(&ap(&doc, &field(&fields(&doc), "tall").widgets[0]));
    assert!((tall - 16.0 / 1.15).abs() < 0.01, "a box with room fills its height, not 12 pt: {tall}");
    // An explicit size still wins.
    set_props(&mut doc, "short", &FieldProps { font_size: Some(12.0), ..FieldProps::default() }).unwrap();
    assert_eq!(tf_size(&ap(&doc, &field(&fields(&doc), "short").widgets[0])), 12.0);
}

#[test]
fn appearance_properties_restyle_every_widget() {
    let mut doc = one_page();
    add_field(&mut doc, 0, [50.0, 700.0, 250.0, 720.0], &NewField::Text { multiline: false }, Some("name")).unwrap();
    set_value(&mut doc, "name", &FieldValue::Text("Ada".into())).unwrap();
    let f = field(&fields(&doc), "name").clone();
    let before = look(&doc, &f);
    assert_eq!((before.font, before.style, before.text), (FieldFont::Helvetica, BorderStyle::Solid, [0.0; 3]));
    let new = Look {
        border: Some([1.0, 0.0, 0.0]),
        fill: Some([1.0, 1.0, 0.8]),
        width: 2.0,
        style: BorderStyle::Dashed,
        text: [0.0, 0.0, 1.0],
        font: FieldFont::Times,
    };
    set_props(&mut doc, "name", &FieldProps { look: Some(new), font_size: Some(14.0), ..FieldProps::default() }).unwrap();
    let doc = reopen(&doc);
    let f = field(&fields(&doc), "name").clone();
    assert_eq!(look(&doc, &f), new);
    let a = ap(&doc, &f.widgets[0]);
    assert!(a.contains("/TiRo 14 Tf") && a.contains("0 0 1 rg") && a.contains("[3] 0 d") && a.contains("(Ada) Tj"), "{a}");
    let mut doc = doc;
    set_props(&mut doc, "name", &FieldProps { look: Some(Look { style: BorderStyle::Underline, fill: None, ..new }), ..FieldProps::default() })
        .unwrap();
    let a = ap(&doc, &field(&fields(&doc), "name").widgets[0]);
    assert!(!a.contains(" re S") && a.contains(" l S"), "underline only: {a}");
}

#[test]
fn tab_order_follows_the_page_setting() {
    let mut doc = one_page();
    let text = NewField::Text { multiline: false };
    // Added in a scrambled order: annotation order is C, A, D, B.
    // Layout:  A (50,700)  B (300,700)
    //          C (50,600)  D (300,600)
    for (name, x, y) in [("C", 50.0, 600.0), ("A", 50.0, 700.0), ("D", 300.0, 600.0), ("B", 300.0, 700.0)] {
        add_field(&mut doc, 0, [x, y, x + 200.0, y + 20.0], &text, Some(name)).unwrap();
    }
    let order = |doc: &Document| -> String {
        let mut all: Vec<(usize, String)> = fields(doc).into_iter().map(|f| (f.widgets[0].tab, f.name)).collect();
        all.sort();
        all.into_iter().map(|x| x.1).collect()
    };
    assert_eq!(order(&doc), "CADB", "unspecified: annotation order");
    set_tab_order(&mut doc, &[0], TabOrder::Row).unwrap();
    assert_eq!(order(&doc), "ABCD");
    set_tab_order(&mut doc, &[0], TabOrder::Column).unwrap();
    assert_eq!(order(&doc), "ACBD");
    let doc = reopen(&doc);
    assert_eq!(order(&doc), "ACBD", "saved as /Tabs");
    assert!(set_tab_order(&mut doc.clone(), &[3], TabOrder::Row).is_err());
}

#[test]
fn rows_and_columns_tab_right_to_left_in_a_document_bound_on_the_right() {
    let mut doc = one_page();
    let text = NewField::Text { multiline: false };
    // A (50,700)  B (300,700)
    // C (50,600)  D (300,600)
    for (name, x, y) in [("C", 50.0, 600.0), ("A", 50.0, 700.0), ("D", 300.0, 600.0), ("B", 300.0, 700.0)] {
        add_field(&mut doc, 0, [x, y, x + 200.0, y + 20.0], &text, Some(name)).unwrap();
    }
    let order = |doc: &Document| -> String {
        let mut all: Vec<(usize, String)> = fields(doc).into_iter().map(|f| (f.widgets[0].tab, f.name)).collect();
        all.sort();
        all.into_iter().map(|x| x.1).collect()
    };
    let root = doc.root().unwrap();
    let mut prefs = pdfcraft_cos::Dict::new();
    prefs.set(b"Direction".to_vec(), Object::name("R2L"));
    let prefs = doc.add(prefs);
    doc.update_dict(root, |c| c.set(b"ViewerPreferences".to_vec(), Object::Ref(prefs))).unwrap();
    set_tab_order(&mut doc, &[0], TabOrder::Row).unwrap();
    assert_eq!(order(&doc), "BADC", "rows top to bottom, each right to left");
    set_tab_order(&mut doc, &[0], TabOrder::Column).unwrap();
    assert_eq!(order(&doc), "BDAC", "columns right to left, each top to bottom");
    assert_eq!(order(&reopen(&doc)), "BDAC");
    set_tab_order(&mut doc, &[0], TabOrder::Annotations).unwrap();
    assert_eq!(order(&doc), "CADB", "unspecified keeps annotation order");
    doc.update_dict(prefs, |p| p.set(b"Direction".to_vec(), Object::name("L2R"))).unwrap();
    set_tab_order(&mut doc, &[0], TabOrder::Row).unwrap();
    assert_eq!(order(&doc), "ABCD", "bound on the left");
}

#[test]
fn tab_orders_are_read_for_each_page() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R 6 0 R 7 0 R] /Count 5 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Tabs /C >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        "<< /Type /Page /Parent 2 0 R /Tabs /S >>".into(),
        "<< /Type /Page /Parent 2 0 R /Tabs /W >>".into(),
        "<< /Type /Page /Parent 2 0 R /Tabs 8 0 R >>".into(),
        "/R".into(),
    ]);
    use TabOrder::{Annotations, Column, Row, Structure};
    assert_eq!(tab_orders(&doc), [Column, Annotations, Structure, Annotations, Row], "no /Tabs, or an unknown name: unspecified");
    set_tab_order(&mut doc, &[1], Row).unwrap();
    set_tab_order(&mut doc, &[0, 4], Annotations).unwrap();
    let doc = reopen(&doc);
    assert_eq!(tab_orders(&doc), [Annotations, Row, Structure, Annotations, Annotations]);
}

#[test]
fn an_indirect_tabs_value_orders_the_page() {
    let mut doc = one_page();
    let text = NewField::Text { multiline: false };
    for (name, x, y) in [("C", 50.0, 600.0), ("A", 50.0, 700.0), ("D", 300.0, 600.0), ("B", 300.0, 700.0)] {
        add_field(&mut doc, 0, [x, y, x + 200.0, y + 20.0], &text, Some(name)).unwrap();
    }
    let column = doc.add(Object::name("C"));
    let page = page_refs(&doc)[0];
    doc.update_dict(page, |p| p.set(b"Tabs".to_vec(), Object::Ref(column))).unwrap();
    let mut all: Vec<(usize, String)> = fields(&doc).into_iter().map(|f| (f.widgets[0].tab, f.name)).collect();
    all.sort();
    assert_eq!(all.into_iter().map(|x| x.1).collect::<String>(), "ACBD", "columns, as a direct /C orders them");
    assert_eq!(tab_orders(&doc), [TabOrder::Column]);
}

#[test]
fn options_tab_flags_alignment_and_defaults() {
    let mut doc = one_page();
    let text = add_field(&mut doc, 0, [50.0, 700.0, 250.0, 720.0], &NewField::Text { multiline: false }, None).unwrap();
    let combo = add_field(
        &mut doc,
        0,
        [50.0, 600.0, 250.0, 620.0],
        &NewField::Combo { options: vec!["Pear".into(), "apple".into(), "Fig".into()], editable: false },
        None,
    )
    .unwrap();
    let check = add_field(&mut doc, 0, [50.0, 500.0, 64.0, 514.0], &NewField::CheckBox, None).unwrap();
    // A comb needs a limit.
    let comb = FieldProps { flags: vec![(flags::COMB, true)], ..FieldProps::default() };
    assert!(matches!(set_props(&mut doc, &text, &comb), Err(FormError::Invalid(_))));
    set_props(
        &mut doc,
        &text,
        &FieldProps {
            flags: vec![(flags::COMB, true), (flags::DO_NOT_SPELL_CHECK, true)],
            max_len: Some(Some(6)),
            quadding: Some(1),
            default_value: Some(Some("ABC123".into())),
            ..FieldProps::default()
        },
    )
    .unwrap();
    let f = fields(&doc).into_iter().find(|f| f.name == text).unwrap();
    assert!(f.has(flags::COMB) && f.has(flags::DO_NOT_SPELL_CHECK) && !f.has(flags::MULTILINE));
    assert_eq!((f.max_len, f.quadding, f.default.clone()), (Some(6), 1, vec!["ABC123".to_string()]));
    // Reset form restores the default.
    set_value(&mut doc, &text, &FieldValue::Text("XYZ".into())).unwrap();
    reset(&mut doc, None).unwrap();
    assert_eq!(fields(&doc).into_iter().find(|f| f.name == text).unwrap().value, vec!["ABC123".to_string()]);
    // Sort items orders the list; custom text allowed.
    set_props(&mut doc, &combo, &FieldProps { flags: vec![(flags::SORT, true), (flags::EDIT, true)], ..FieldProps::default() }).unwrap();
    let c = fields(&doc).into_iter().find(|f| f.name == combo).unwrap();
    assert_eq!(c.options.iter().map(|(_, d)| d.as_str()).collect::<Vec<_>>(), vec!["apple", "Fig", "Pear"]);
    assert!(c.has(flags::EDIT));
    // Checked by default: the on state is the default.
    let on = fields(&doc).into_iter().find(|f| f.name == check).unwrap().widgets[0].on_state.clone().unwrap();
    set_props(&mut doc, &check, &FieldProps { default_value: Some(Some(on.clone())), ..FieldProps::default() }).unwrap();
    reset(&mut doc, None).unwrap();
    assert_eq!(fields(&doc).into_iter().find(|f| f.name == check).unwrap().value, vec![on]);
    assert!(set_props(&mut doc, &text, &FieldProps { quadding: Some(5), ..FieldProps::default() }).is_err());
}

#[test]
fn check_box_styles_change_the_mark() {
    // #94: Field Properties ▸ Options ▸ Check Box Style (stored as /MK /CA).
    let mut doc = one_page();
    let check = add_field(&mut doc, 0, [50.0, 700.0, 70.0, 720.0], &NewField::CheckBox, None).unwrap();
    let radio = add_field(&mut doc, 0, [50.0, 600.0, 70.0, 620.0], &NewField::Radio { group: None, export: "A".into() }, None).unwrap();
    let text = add_field(&mut doc, 0, [50.0, 500.0, 250.0, 520.0], &NewField::Text { multiline: false }, None).unwrap();
    let style = |doc: &Document, name: &str| check_style(doc, field(&fields(doc), name));
    assert_eq!((style(&doc, &check), style(&doc, &radio)), (CheckStyle::Check, CheckStyle::Circle), "the defaults");
    // The "on" appearance: the widget's /AP /N entry for its on state.
    let on_ap = |doc: &Document, name: &str| {
        let all = fields(doc);
        let w = &field(&all, name).widgets[0];
        let on = w.on_state.clone().unwrap();
        let n = doc
            .get(w.obj)
            .as_dict()
            .unwrap()
            .get(b"AP")
            .unwrap()
            .as_dict()
            .unwrap()
            .get(b"N")
            .unwrap()
            .as_dict()
            .unwrap()
            .reference(on.as_bytes())
            .unwrap();
        let Object::Stream(s) = &*doc.get(n) else { panic!() };
        String::from_utf8_lossy(&s.decoded().unwrap()).into_owned()
    };
    let before = on_ap(&doc, &check);
    for (s, code) in
        [(CheckStyle::Cross, "8"), (CheckStyle::Square, "n"), (CheckStyle::Star, "H"), (CheckStyle::Diamond, "u"), (CheckStyle::Circle, "l")]
    {
        set_props(&mut doc, &check, &FieldProps { check_style: Some(s), ..FieldProps::default() }).unwrap();
        let doc2 = reopen(&doc);
        assert_eq!(style(&doc2, &check), s, "saved and read back");
        let mk = doc2.get(field(&fields(&doc2), &check).widgets[0].obj).as_dict().unwrap().get(b"MK").unwrap().as_dict().cloned().unwrap();
        assert_eq!(mk.get(b"CA").and_then(|c| c.as_string()).map(|c| c.to_text()).as_deref(), Some(code));
        assert!(mk.get(b"BC").is_some(), "the border colour is kept");
        assert_ne!(on_ap(&doc, &check), before, "{s:?} draws a different mark");
    }
    assert!(on_ap(&doc, &check).contains(" c f"), "a circle is a filled curve");
    set_props(&mut doc, &radio, &FieldProps { check_style: Some(CheckStyle::Square), ..FieldProps::default() }).unwrap();
    assert!(on_ap(&doc, &radio).contains(" re f"), "a square");
    assert!(
        set_props(&mut doc, &text, &FieldProps { check_style: Some(CheckStyle::Star), ..FieldProps::default() }).is_err(),
        "text fields have no style"
    );
}

#[test]
fn check_mark_takes_the_fields_text_colour() {
    // #4261: Appearance ▸ Text Color is written to /DA; the mark of a check box or radio button
    // is drawn in it (Acrobat does the same), black when the /DA has no colour.
    let mut doc = one_page();
    let check = add_field(&mut doc, 0, [50.0, 700.0, 70.0, 720.0], &NewField::CheckBox, None).unwrap();
    let radio = add_field(&mut doc, 0, [50.0, 600.0, 70.0, 620.0], &NewField::Radio { group: None, export: "A".into() }, None).unwrap();
    let on_ap = |doc: &Document, name: &str| {
        let all = fields(doc);
        let w = &field(&all, name).widgets[0];
        let on = w.on_state.clone().unwrap();
        let n = doc
            .get(w.obj)
            .as_dict()
            .unwrap()
            .get(b"AP")
            .unwrap()
            .as_dict()
            .unwrap()
            .get(b"N")
            .unwrap()
            .as_dict()
            .unwrap()
            .reference(on.as_bytes())
            .unwrap();
        let Object::Stream(s) = &*doc.get(n) else { panic!() };
        String::from_utf8_lossy(&s.decoded().unwrap()).into_owned()
    };
    assert!(on_ap(&doc, &check).contains("0 G"), "black by default");
    let blue = FieldProps { appearance: Some(LookPatch { text: Some([0.0, 0.0, 1.0]), ..Default::default() }), ..Default::default() };
    for name in [&check, &radio] {
        set_props(&mut doc, name, &blue).unwrap();
        let ap = on_ap(&reopen(&doc), name);
        // The check strokes, the radio's default circle fills.
        let op = if name == &check { "0 0 1 RG" } else { "0 0 1 rg" };
        assert!(ap.contains(op), "{name}: the mark is blue: {ap}");
        assert!(!ap.contains("0 G\n") && !ap.contains("0 g\n"), "{name}: no black left: {ap}");
    }
    // A style change redraws too, and keeps the colour.
    set_props(&mut doc, &check, &FieldProps { check_style: Some(CheckStyle::Square), ..FieldProps::default() }).unwrap();
    assert!(on_ap(&doc, &check).contains("0 0 1 rg"), "a square is blue as well");
}

#[test]
fn ordering_tabs_manually() {
    let mut doc = one_page();
    let text = NewField::Text { multiline: false };
    for (name, x, y) in [("A", 50.0, 700.0), ("B", 300.0, 700.0), ("C", 50.0, 600.0)] {
        add_field(&mut doc, 0, [x, y, x + 200.0, y + 20.0], &text, Some(name)).unwrap();
    }
    // A comment between the widgets keeps its place.
    let page = page_refs(&doc)[0];
    let mut note = pdfcraft_cos::Dict::new();
    note.set(b"Type".to_vec(), Object::name("Annot"));
    note.set(b"Subtype".to_vec(), Object::name("Text"));
    note.set(b"Rect".to_vec(), Object::Array(vec![0.into(), 0.into(), 10.into(), 10.into()]));
    let note = doc.add(Object::Dict(note));
    doc.update_dict(page, |d| {
        if let Some(Object::Array(a)) = d.get_mut(b"Annots") {
            a.insert(1, Object::Ref(note));
        }
    })
    .unwrap();
    set_tab_order(&mut doc, &[0], TabOrder::Row).unwrap();
    let order = |doc: &Document| -> String {
        let mut all: Vec<(usize, String)> = fields(doc).into_iter().map(|f| (f.widgets[0].tab, f.name)).collect();
        all.sort();
        all.into_iter().map(|x| x.1).collect()
    };
    assert_eq!(order(&doc), "ABC");
    move_in_tab_order(&mut doc, "C", true).unwrap();
    assert_eq!(order(&doc), "ACB", "row order became manual");
    move_in_tab_order(&mut doc, "A", false).unwrap();
    assert_eq!(order(&doc), "CAB");
    move_in_tab_order(&mut doc, "B", false).unwrap();
    assert_eq!(order(&doc), "CAB", "already last");
    let annots = doc.get(page).as_dict().unwrap().get(b"Annots").unwrap().as_array().unwrap().clone();
    assert_eq!(annots[1].as_ref(), Some(note), "the comment stays where it was");
    assert!(!doc.get(page).as_dict().unwrap().contains(b"Tabs"));
    let doc = reopen(&doc);
    assert_eq!(order(&doc), "CAB", "saved");
}

#[test]
fn duplicating_a_field_across_pages_shares_its_value() {
    let mut doc = one_page();
    // A second and third page.
    let pages = doc.get(doc.root().unwrap()).as_dict().unwrap().reference(b"Pages").unwrap();
    for _ in 0..2 {
        let mut p = pdfcraft_cos::Dict::new();
        p.set(b"Type".to_vec(), Object::name("Page"));
        p.set(b"Parent".to_vec(), Object::Ref(pages));
        p.set(b"MediaBox".to_vec(), Object::Array(vec![0.into(), 0.into(), 600.into(), 800.into()]));
        let r = doc.add(p);
        doc.update_dict(pages, |d| {
            let mut kids = d.get(b"Kids").unwrap().as_array().unwrap().clone();
            kids.push(Object::Ref(r));
            d.set(b"Count".to_vec(), Object::Int(kids.len() as i64));
            d.set(b"Kids".to_vec(), Object::Array(kids));
        })
        .unwrap();
    }
    let name = add_field(&mut doc, 0, [50.0, 750.0, 250.0, 770.0], &NewField::Text { multiline: false }, Some("Initials")).unwrap();
    assert_eq!(duplicate_field(&mut doc, &name, &[0, 1, 2]).unwrap(), 2, "page 1 already has it");
    let f = fields(&doc).into_iter().find(|f| f.name == name).unwrap();
    assert_eq!(f.widgets.iter().filter_map(|w| w.page).collect::<Vec<_>>(), vec![0, 1, 2]);
    assert!(f.widgets.iter().all(|w| w.rect == [50.0, 750.0, 250.0, 770.0]));
    set_value(&mut doc, &name, &FieldValue::Text("AL".into())).unwrap();
    let doc = reopen(&doc);
    let f = fields(&doc).into_iter().find(|f| f.name == name).unwrap();
    assert_eq!((f.value.clone(), f.widgets.len()), (vec!["AL".to_string()], 3), "one field, one value, three widgets");
    assert_eq!(fields(&doc).len(), 1);
    assert!(duplicate_field(&mut doc.clone(), &name, &[7]).is_err());
}

/// Fields with the same fully qualified name are one field (§12.7.3.1): a parent whose widgets are
/// its kids, as Duplicate Across Pages writes it, and separate field dictionaries that repeat the
/// same `/T`, as other writers do. Filling the name fills every one of them.
#[test]
fn fields_sharing_a_name_take_the_same_value() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 5 0 R >>".into(),                         // 1
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 600 800] >>".into(),   // 2
        "<< /Type /Page /Parent 2 0 R /Annots [7 0 R 11 0 R] >>".into(),                    // 3
        "<< /Type /Page /Parent 2 0 R /Annots [8 0 R 9 0 R 12 0 R] >>".into(),              // 4
        "<< /Fields [6 0 R 9 0 R 11 0 R 12 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 10 0 R >> >> >>".into(), // 5
        "<< /FT /Tx /T (ClientName) /Kids [7 0 R 8 0 R] >>".into(),                         // 6 parent
        "<< /Type /Annot /Subtype /Widget /Parent 6 0 R /Rect [50 700 250 720] /P 3 0 R >>".into(), // 7 its widget, page 1
        "<< /Type /Annot /Subtype /Widget /Parent 6 0 R /Rect [50 700 250 720] /P 4 0 R >>".into(), // 8 its widget, page 2
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (ClientName) /Rect [50 600 250 620] /P 4 0 R >>".into(), // 9 same name, own field
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(), // 10
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (Agree) /V /Off /AS /Off /Rect [300 700 315 715] /P 3 0 R /AP << /N << /Yes 13 0 R /Off 14 0 R >> >> >>".into(), // 11
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (Agree) /V /Off /AS /Off /Rect [300 700 315 715] /P 4 0 R /AP << /N << /Yes 13 0 R /Off 14 0 R >> >> >>".into(), // 12
        "<< /Length 0 >>\nstream\n\nendstream".into(),                                      // 13
        "<< /Length 0 >>\nstream\n\nendstream".into(),                                      // 14
    ];
    let mut doc = document(&objs);
    set_value(&mut doc, "ClientName", &FieldValue::Text("Ada Lovelace".into())).unwrap();
    set_value(&mut doc, "Agree", &FieldValue::Check(true)).unwrap();
    let doc = reopen(&doc);
    let v = |n: u32| doc.get(ObjRef { num: n, generation: 0 }).as_dict().unwrap().get(b"V").cloned();
    let typed = Some(Object::String(PdfString::text("Ada Lovelace")));
    assert_eq!((v(6), v(9)), (typed.clone(), typed), "the value sits on the parent and on the field that repeats its name");
    assert_eq!((v(7), v(8)), (None, None), "the parent's widgets carry no value of their own");
    let all = fields(&doc);
    let named: Vec<&Field> = all.iter().filter(|f| f.name == "ClientName").collect();
    let widgets: Vec<&Widget> = named.iter().flat_map(|f| &f.widgets).collect();
    assert_eq!(widgets.iter().map(|w| w.obj.num).collect::<Vec<_>>(), [7, 8, 9]);
    for w in widgets {
        assert!(ap(&doc, w).contains("Ada Lovelace"), "widget {} shows the value", w.obj.num);
    }
    let agree: Vec<&Field> = all.iter().filter(|f| f.name == "Agree").collect();
    assert_eq!(agree.len(), 2);
    for f in agree {
        assert_eq!((f.value.as_slice(), f.widgets[0].state.as_deref()), (&["Yes".to_string()][..], Some("Yes")), "check box {}", f.obj.num);
    }
}

/// A radio group `Group1` whose two kids are fields of their own: each has `/T` (`kid_t`) and,
/// with `parent`, a `/Parent` naming the group.
fn radio_kids_with_names(kid_t: [&str; 2], parent: bool) -> Document {
    let parent = if parent { " /Parent 4 0 R" } else { "" };
    let kid = |t: &str, state: &str, x: u32| {
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 49152 /T ({t}){parent} /V /Off /AS /Off /Rect [{x} 700 {} 715] /P 3 0 R /AP << /N << /Off 7 0 R /{state} 7 0 R >> >> >>",
            x + 15
        )
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>".into(), // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(), // 2
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R] >>".into(),             // 3
        "<< /FT /Btn /Ff 49152 /T (Group1) /V /Choice2 /Kids [6 0 R 5 0 R] >>".into(), // 4
        kid(kid_t[0], "Choice1", 50),                                               // 5
        kid(kid_t[1], "Choice2", 100),                                              // 6
        "<< /Length 0 >>\nstream\n\nendstream".into(),                              // 7
    ];
    document(&objs)
}

/// A field's fully qualified name is built from its own `/Parent` chain (ISO 32000-2 §12.7.4.2,
/// Table 226): a kid with `/T` that a field's `/Kids` lists but that has no `/Parent` naming
/// that field is named on its own, not under the field that lists it.
#[test]
fn a_named_kid_without_a_parent_keeps_its_own_name() {
    let names = |doc: &Document| fields(doc).iter().map(|f| (f.name.clone(), f.obj.num)).collect::<Vec<_>>();
    let same = radio_kids_with_names(["Group1", "Group1"], false);
    assert_eq!(names(&same), [("Group1".to_string(), 6), ("Group1".to_string(), 5)]);
    let other = radio_kids_with_names(["A", "B"], false);
    assert_eq!(names(&other), [("B".to_string(), 6), ("A".to_string(), 5)]);
    // With /Parent the kids are the group's children, as before.
    let nested = radio_kids_with_names(["A", "B"], true);
    assert_eq!(names(&nested), [("Group1.B".to_string(), 6), ("Group1.A".to_string(), 5)]);
}

/// Fields with the same fully qualified name are one field (ISO 32000-2 §12.7.4.2): a radio
/// option that only a later one of them draws can be chosen by the name, and the others turn off.
#[test]
fn a_radio_option_of_any_field_sharing_the_name_can_be_chosen() {
    for parent in [false, true] {
        let name = if parent { "Group1.Group1" } else { "Group1" };
        let mut doc = radio_kids_with_names(["Group1", "Group1"], parent);
        for (choice, on, off) in [("Choice1", 5, 6), ("Choice2", 6, 5), ("Choice1", 5, 6)] {
            set_value(&mut doc, name, &FieldValue::Radio(Some(choice.into()))).unwrap_or_else(|e| panic!("{name} = {choice}: {e}"));
            doc = reopen(&doc);
            let st = |n: u32| doc.get(ObjRef { num: n, generation: 0 }).as_dict().and_then(|d| d.name(b"AS").map(<[u8]>::to_vec));
            assert_eq!((st(on), st(off)), (Some(choice.as_bytes().to_vec()), Some(b"Off".to_vec())), "{name} = {choice}");
        }
        let err = set_value(&mut doc, name, &FieldValue::Radio(Some("Choice3".into()))).unwrap_err();
        assert!(err.to_string().contains("Choice3"), "{err}");
    }
}

/// The same group as a broken save leaves it: the kids carry no `/P` (their page is found through
/// the page's `/Annots`), and both are drawn on with values that disagree (`/V /Off` with
/// `/AS /Choice1`, `/V /Choice2` with `/AS /Choice2`). Choosing by the name leaves exactly one
/// button on, across a save, whichever option it is, and gives every field of the name the
/// chosen value: both kids and the group listing them.
#[test]
fn a_radio_choice_by_the_name_turns_one_button_on_in_kids_without_a_page_that_disagree() {
    let kid = |state: &str, v: &str, x: u32| {
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 49152 /T (Group1) /V /{v} /AS /{state} /Rect [{x} 700 {} 715] /AP << /N << /Off 7 0 R /{state} 7 0 R >> >> >>",
            x + 15
        )
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R] >>".into(),
        "<< /FT /Btn /Ff 49152 /T (Group1) /V /Choice2 /Kids [6 0 R 5 0 R] >>".into(),
        kid("Choice1", "Off", 50),
        kid("Choice2", "Choice2", 100),
        "<< /Length 0 >>\nstream\n\nendstream".into(),
    ];
    let mut doc = document(&objs);
    let st = |doc: &Document, n: u32| doc.get(ObjRef { num: n, generation: 0 }).as_dict().and_then(|d| d.name(b"AS").map(<[u8]>::to_vec));
    let all = fields(&doc);
    assert_eq!(all.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Group1", "Group1"]);
    assert!(all.iter().flat_map(|f| &f.widgets).all(|w| w.page == Some(0)), "found on the page without /P");
    assert_eq!((st(&doc, 5), st(&doc, 6)), (Some(b"Choice1".to_vec()), Some(b"Choice2".to_vec())), "both drawn on as read");
    for (choice, on, off) in [("Choice1", 5, 6), ("Choice2", 6, 5), ("Choice1", 5, 6)] {
        set_value(&mut doc, "Group1", &FieldValue::Radio(Some(choice.into()))).unwrap_or_else(|e| panic!("Group1 = {choice}: {e}"));
        doc = reopen(&doc);
        assert_eq!((st(&doc, on), st(&doc, off)), (Some(choice.as_bytes().to_vec()), Some(b"Off".to_vec())), "Group1 = {choice}");
        // Every field named Group1 has the same value (ISO 32000-2 §12.7.4.2): both kids and the
        // field listing them, whose /V was a stale Choice2.
        let v = |n: u32| doc.get(ObjRef { num: n, generation: 0 }).as_dict().and_then(|d| d.name(b"V").map(<[u8]>::to_vec));
        assert_eq!(
            [v(4), v(5), v(6)],
            [Some(choice.as_bytes().to_vec()), Some(choice.as_bytes().to_vec()), Some(choice.as_bytes().to_vec())],
            "Group1 = {choice}"
        );
        let values: Vec<Vec<String>> = fields(&doc).into_iter().map(|f| f.value).collect();
        assert_eq!(values, [vec![choice.to_string()], vec![choice.to_string()]], "Group1 = {choice}");
    }
}

/// A radio group whose field dictionary is merged with a zero-area widget and also lists four
/// widget kids, as some form exporters write it: field and widget may be merged only "when a field
/// has only a single associated widget annotation" (ISO 32000-2 §12.7.4), so the kids are the
/// buttons. Two such groups: each lists its four options, and choosing one by the name turns on
/// exactly that button, across a save, and leaves the other group alone.
#[test]
fn a_field_merged_with_a_widget_that_lists_widget_kids_has_the_kids_as_buttons() {
    const OPTIONS: [&str; 4] = ["Not#20Satisfied", "Somewhat", "Satisfied", "Very#20Satisfied"];
    let group = |t: &str, first: u32| {
        let kids: Vec<String> = (first..first + 4).map(|n| format!("{n} 0 R")).collect();
        format!("<< /Type /Annot /Subtype /Widget /Rect [0 0 0 0] /FT /Btn /Ff 49152 /Kids [{}] /V /Off /T ({t}) >>", kids.join(" "))
    };
    let kid = |parent: u32, i: usize, y: u32| {
        let state = OPTIONS.get(i).copied().unwrap_or("X");
        let x = 100 + 100 * u32::try_from(i).unwrap_or(0);
        format!(
            "<< /Type /Annot /Subtype /Widget /F 4 /FT /Btn /Ff 49152 /Parent {parent} 0 R /Rect [{x} {y} {} {}] /P 3 0 R /AS /Off /AP << /N << /{state} 14 0 R /Off 14 0 R >> >> >>",
            x + 12,
            y + 12
        )
    };
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R] >> >>".into(), // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),       // 2
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R 12 0 R 13 0 R] >>".into(), // 3
        group("typeA15[0]", 6),                                                           // 4
        group("typeA15[1]", 10),                                                          // 5
    ];
    objs.extend((0..4).map(|i| kid(4, i, 600))); // 6-9
    objs.extend((0..4).map(|i| kid(5, i, 560))); // 10-13
    objs.push("<< /Length 0 >>\nstream\n\nendstream".into()); // 14
    let mut doc = document(&objs);
    let all = fields(&doc);
    assert_eq!(all.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["typeA15[0]", "typeA15[1]"]);
    let want: Vec<String> = ["Not Satisfied", "Somewhat", "Satisfied", "Very Satisfied"].map(String::from).to_vec();
    for f in &all {
        assert_eq!(f.widgets.iter().filter_map(|w| w.on_state.clone()).collect::<Vec<_>>(), want, "{}", f.name);
        assert!(f.widgets.iter().all(|w| w.page == Some(0) && w.rect[2] > w.rect[0]), "{}: the kids, on the page", f.name);
    }
    let st = |doc: &Document, n: u32| doc.get(ObjRef { num: n, generation: 0 }).as_dict().and_then(|d| d.name(b"AS").map(<[u8]>::to_vec));
    for (name, choice, on) in [("typeA15[0]", "Satisfied", 8), ("typeA15[1]", "Very Satisfied", 13), ("typeA15[0]", "Not Satisfied", 6)] {
        set_value(&mut doc, name, &FieldValue::Radio(Some(choice.into()))).unwrap_or_else(|e| panic!("{name} = {choice}: {e}"));
        doc = reopen(&doc);
        let first = if name == "typeA15[0]" { 6 } else { 10 };
        for n in first..first + 4 {
            let want = if n == on { choice.as_bytes().to_vec() } else { b"Off".to_vec() };
            assert_eq!(st(&doc, n), Some(want), "{name} = {choice}: widget {n}");
        }
    }
    assert_eq!(st(&doc, 13), Some(b"Very Satisfied".to_vec()), "the other group keeps its choice");
    let values: Vec<Vec<String>> = fields(&doc).into_iter().map(|f| f.value).collect();
    assert_eq!(values, [vec!["Not Satisfied".to_string()], vec!["Very Satisfied".to_string()]]);
}

/// Radio buttons named `2` listed straight in `/Fields`, some fields of their own (`/T (2)`, no
/// `/Parent`) and some nameless widgets of an unlisted field `2` whose `/Kids` mix both: "A
/// field's children in the hierarchy may also include widget annotations" (ISO 32000-2 §12.7.4).
/// Every option is listed under the name `2`, and each, including the nameless widgets', can be
/// chosen by the name, leaving exactly that button on across a save.
#[test]
fn nameless_widgets_of_an_unlisted_field_are_options_of_its_name() {
    let named = |state: &str, x: u32| {
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 49152 /T (2) /V /Off /AS /Off /Rect [{x} 700 {} 712] /P 3 0 R /AP << /N << /{state} 9 0 R /Off 9 0 R >> >> >>",
            x + 12
        )
    };
    let nameless = |state: &str, x: u32| {
        format!(
            "<< /Type /Annot /Subtype /Widget /Parent 4 0 R /AS /Off /Rect [{x} 700 {} 712] /P 3 0 R /AP << /N << /{state} 9 0 R /Off 9 0 R >> >> >>",
            x + 12
        )
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [5 0 R 6 0 R 7 0 R 8 0 R] >> >>".into(), // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),                   // 2
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R 7 0 R 8 0 R] >>".into(),                   // 3
        "<< /FT /Btn /Ff 49152 /T (2) /Kids [5 0 R 6 0 R 7 0 R 8 0 R] >>".into(),                     // 4 unlisted
        named("0", 50),                                                                               // 5
        named("1", 100),                                                                              // 6
        nameless("2", 150),                                                                           // 7
        nameless("6", 200),                                                                           // 8
        "<< /Length 0 >>\nstream\n\nendstream".into(),                                                // 9
    ];
    let mut doc = document(&objs);
    let all = fields(&doc);
    assert!(all.iter().all(|f| f.name == "2"), "{:?}", all.iter().map(|f| &f.name).collect::<Vec<_>>());
    let mut options: Vec<String> = all.iter().flat_map(|f| &f.widgets).filter_map(|w| w.on_state.clone()).collect();
    options.sort();
    assert_eq!(options, ["0", "1", "2", "6"]);
    let st = |doc: &Document, n: u32| doc.get(ObjRef { num: n, generation: 0 }).as_dict().and_then(|d| d.name(b"AS").map(<[u8]>::to_vec));
    for (choice, on) in [("6", 8), ("1", 6), ("2", 7), ("0", 5)] {
        set_value(&mut doc, "2", &FieldValue::Radio(Some(choice.into()))).unwrap_or_else(|e| panic!("2 = {choice}: {e}"));
        doc = reopen(&doc);
        for n in 5..=8 {
            let want = if n == on { choice.as_bytes().to_vec() } else { b"Off".to_vec() };
            assert_eq!(st(&doc, n), Some(want), "2 = {choice}: widget {n}");
        }
    }
}

/// A kid with `/T` that a field's `/Kids` lists but whose `/Parent` names a different field is
/// named up that field's chain (ISO 32000-2 §12.7.4.2), not under the field listing it.
#[test]
fn a_named_kid_whose_parent_is_another_field_is_named_under_it() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>".into(), // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(), // 2
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R] >>".into(),                   // 3
        "<< /FT /Tx /T (Listing) /Kids [5 0 R] >>".into(),                          // 4
        "<< /Type /Annot /Subtype /Widget /T (k) /Parent 6 0 R /Rect [50 700 150 715] /P 3 0 R >>".into(), // 5
        "<< /T (Other) /Kids [5 0 R] >>".into(),                                    // 6 unlisted
    ];
    let names: Vec<String> = fields(&document(&objs)).into_iter().map(|f| f.name).collect();
    assert_eq!(names, ["Other.k"]);
}

/// A `/Parent` naming an object that is only a reference to the parent field is followed to it,
/// as document inspection follows it, so both name the kid the same.
#[test]
fn a_parent_given_through_an_object_that_is_a_reference_names_the_kid() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>".into(), // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(), // 2
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R] >>".into(),                   // 3
        "<< /FT /Tx /T (Listing) /Kids [5 0 R] >>".into(),                          // 4
        "<< /Type /Annot /Subtype /Widget /T (k) /Parent 6 0 R /Rect [50 700 150 715] /P 3 0 R >>".into(), // 5
        "7 0 R".into(),                                                             // 6
        "<< /T (Other) /Kids [5 0 R] >>".into(),                                    // 7
    ];
    let names: Vec<String> = fields(&document(&objs)).into_iter().map(|f| f.name).collect();
    assert_eq!(names, ["Other.k"]);
}

/// The two kids of [`radio_kids_with_names`] (`Group1`, no `/Parent`), with the one drawing
/// `Choice2` (6, read first) or the one drawing `Choice1` (5) read-only.
fn radio_kids_one_read_only(read_only: u32) -> Document {
    let kid = |n: u32, state: &str, x: u32| {
        let ff = if n == read_only { 49153 } else { 49152 };
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff {ff} /T (Group1) /V /Off /AS /Off /Rect [{x} 700 {} 715] /P 3 0 R /AP << /N << /Off 7 0 R /{state} 7 0 R >> >> >>",
            x + 15
        )
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R] >>".into(),
        "<< /FT /Btn /Ff 49152 /T (Group1) /Kids [6 0 R 5 0 R] >>".into(),
        kid(5, "Choice1", 50),
        kid(6, "Choice2", 100),
        "<< /Length 0 >>
stream

endstream"
            .into(),
    ];
    document(&objs)
}

/// A radio choice by the name reaches every radio field of that name (ISO 32000-2 §12.7.4.2), so
/// it is refused when any of them is read-only: the first one, even when a later one draws the
/// choice, or a later one, even when the first draws it. Nothing is written.
#[test]
fn a_radio_choice_by_the_name_is_refused_when_a_field_of_the_name_is_read_only() {
    for (read_only, choice) in [(6, "Choice1"), (5, "Choice2")] {
        let mut doc = radio_kids_one_read_only(read_only);
        let state = |doc: &Document| {
            [4, 5, 6].map(|n| {
                doc.get(ObjRef { num: n, generation: 0 }).as_dict().map(|d| (d.name(b"V").map(<[u8]>::to_vec), d.name(b"AS").map(<[u8]>::to_vec)))
            })
        };
        let before = state(&doc);
        let err = set_value(&mut doc, "Group1", &FieldValue::Radio(Some(choice.into()))).unwrap_err();
        assert!(matches!(err, FormError::ReadOnly(_)), "{read_only} read-only, {choice}: {err}");
        assert_eq!(state(&doc), before, "{read_only} read-only, {choice}: nothing written");
    }
}

/// A nameless widget listed in `/Fields` that the field before it already claimed is not read a
/// second time as a nameless field with no buttons.
#[test]
fn a_listed_widget_its_parent_claimed_is_read_once() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R] >> >>".into(), // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),       // 2
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R] >>".into(),                         // 3
        "<< /FT /Tx /T (p) /Kids [5 0 R] >>".into(),                                      // 4
        "<< /Type /Annot /Subtype /Widget /FT /Tx /Parent 4 0 R /Rect [50 700 150 715] /P 3 0 R >>".into(), // 5
    ];
    let all = fields(&document(&objs));
    assert_eq!(all.iter().map(|f| (f.name.as_str(), f.widgets.len())).collect::<Vec<_>>(), [("p", 1)]);
}

/// A nameless widget listed in `/Fields` whose `/Parent` doesn't list it in its `/Kids` is still
/// read, as it was before such widgets were read through their parent.
#[test]
fn a_listed_widget_its_parent_omits_is_still_read() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [5 0 R] >> >>".into(), // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(), // 2
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R] >>".into(),                   // 3
        "<< /FT /Tx /T (p) /Kids [] >>".into(),                                     // 4 unlisted
        "<< /Type /Annot /Subtype /Widget /FT /Tx /Parent 4 0 R /Rect [50 700 150 715] /P 3 0 R >>".into(), // 5
    ];
    let all = fields(&document(&objs));
    let widgets: Vec<u32> = all.iter().flat_map(|f| &f.widgets).map(|w| w.obj.num).collect();
    assert_eq!(widgets, [5]);
}

/// A field merged with its widget whose `/Kids` holds a dictionary that isn't a widget keeps
/// itself as its one widget: only widget kids replace it (ISO 32000-2 §12.7.4).
#[test]
fn a_merged_field_with_a_kid_that_is_not_a_widget_keeps_itself_as_widget() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] >> >>".into(), // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(), // 2
        "<< /Type /Page /Parent 2 0 R /Annots [4 0 R] >>".into(),                   // 3
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (t) /Rect [50 700 150 715] /P 3 0 R /Kids [5 0 R] >>".into(), // 4
        "<< /Foo 1 >>".into(),                                                      // 5
    ];
    let all = fields(&document(&objs));
    let widgets: Vec<(u32, [f64; 4])> = all.iter().flat_map(|f| &f.widgets).map(|w| (w.obj.num, w.rect)).collect();
    assert_eq!(widgets, [(4, [50.0, 700.0, 150.0, 715.0])]);
}

#[test]
fn locked_fields_only_take_unlocking() {
    let mut doc = one_page();
    let name = add_field(&mut doc, 0, [50.0, 700.0, 250.0, 720.0], &NewField::Text { multiline: false }, Some("ID")).unwrap();
    set_props(&mut doc, &name, &FieldProps { locked: Some(true), ..FieldProps::default() }).unwrap();
    assert!(fields(&doc)[0].locked());
    assert!(set_props(&mut doc, &name, &FieldProps { required: Some(true), ..FieldProps::default() }).is_err(), "locked");
    // Values can still be filled in.
    set_value(&mut doc, &name, &FieldValue::Text("42".into())).unwrap();
    set_props(&mut doc, &name, &FieldProps { locked: Some(false), required: Some(true), ..FieldProps::default() }).unwrap();
    let f = &fields(&doc)[0];
    assert!(!f.locked() && f.has(flags::REQUIRED));
}

#[test]
fn image_fields_ask_for_a_picture_and_show_it() {
    let mut doc = one_page();
    let name = add_field(&mut doc, 0, [50.0, 600.0, 250.0, 700.0], &NewField::Image, None).unwrap();
    assert_eq!(name, "Image1");
    let f = fields(&doc).into_iter().find(|f| f.name == name).unwrap();
    assert_eq!((f.kind, f.button.clone()), (FieldKind::PushButton, Some(af::ButtonAction::ImportIcon)));
    // A 4×2 image: the icon keeps its shape and is centred in the 200×100 box.
    let mut d = Dict::new();
    for (k, v) in
        [(&b"Type"[..], Object::name("XObject")), (b"Subtype", Object::name("Image")), (b"Width", Object::Int(4)), (b"Height", Object::Int(2))]
    {
        d.set(k.to_vec(), v);
    }
    let img = doc.add(Object::Stream(pdfcraft_cos::Stream::from_raw(d, vec![0; 24])));
    set_button_icon(&mut doc, &name, img, (4, 2)).unwrap();
    let w = doc.get(f.widgets[0].obj).as_dict().cloned().unwrap();
    let mk = w.get(b"MK").unwrap().as_dict().unwrap().clone();
    assert_eq!(mk.int(b"TP"), Some(1));
    let ap = w.get(b"AP").unwrap().as_dict().unwrap().reference(b"N").unwrap();
    let Object::Stream(s) = &*doc.get(ap) else { panic!("appearance") };
    let text = String::from_utf8(s.decoded().unwrap()).unwrap();
    assert!(text.contains("/Icon Do") && text.contains("49.000000 0 0 49.000000 2.000 1.000 cm"), "{text}");
    assert!(set_button_icon(&mut doc, "nope", img, (1, 1)).is_err());
}

#[test]
fn field_actions_round_trip_on_every_trigger() {
    let mut doc = fixture();
    let name = "go".to_string();
    let acts = vec![
        (Trigger::MouseUp, FieldAction::JavaScript("app.alert('hi')".into())),
        (Trigger::MouseEnter, FieldAction::ShowHide { fields: vec!["other".into()], hide: false }),
        (Trigger::OnFocus, FieldAction::Uri("https://example.org".into())),
        (Trigger::OnBlur, FieldAction::Reset(vec![])),
        (Trigger::MouseDown, FieldAction::GoTo(0)),
    ];
    set_field_actions(&mut doc, &name, &acts).unwrap();
    let mut got = field_actions(&doc, &name).unwrap();
    let mut want = acts.clone();
    let key = |x: &(Trigger, FieldAction)| Trigger::ALL.iter().position(|t| *t == x.0);
    got.sort_by_key(key);
    want.sort_by_key(key);
    assert_eq!(got, want);
    set_field_actions(&mut doc, &name, &[(Trigger::MouseExit, FieldAction::Named("NextPage".into()))]).unwrap();
    assert_eq!(field_actions(&doc, &name).unwrap(), [(Trigger::MouseExit, FieldAction::Named("NextPage".into()))]);
    // The Mouse Up script is what the button runs.
    set_field_actions(&mut doc, &name, &[(Trigger::MouseUp, FieldAction::JavaScript("this.print();".into()))]).unwrap();
    assert_combined_matches_legacy(&doc, 0);
    assert_eq!(fields(&doc).iter().find(|f| f.name == "go").unwrap().button, Some(af::ButtonAction::Named("Print".into())));
}

#[test]
fn an_off_list_menu_action_left_as_it_is_survives_a_set_that_replaces_another_trigger() {
    let mut doc = fixture();
    let name = "go".to_string();
    let quit = (Trigger::MouseExit, FieldAction::Named("Quit".into()));
    set_field_actions(&mut doc, &name, std::slice::from_ref(&quit)).unwrap();
    let exit_dict = |doc: &Document| {
        let w = fields(doc).iter().find(|f| f.name == "go").unwrap().widgets[0].obj;
        let aa = doc.get(w).as_dict().and_then(|d| d.get(b"AA").cloned()).map(|a| doc.resolve(&a)).unwrap();
        aa.as_dict().and_then(|d| d.get(b"X").cloned()).map(|x| doc.resolve(&x))
    };
    let before = exit_dict(&doc);
    assert!(before.is_some());
    let up = (Trigger::MouseUp, FieldAction::JavaScript("this.print();".into()));
    set_field_actions(&mut doc, &name, &[quit.clone(), up.clone()]).unwrap();
    set_field_actions(&mut doc, &name, &[quit.clone(), (Trigger::MouseUp, FieldAction::JavaScript("app.beep(0);".into()))]).unwrap();
    assert_eq!(exit_dict(&doc), before, "the unchanged off-list action is kept as it is");
    let got = field_actions(&doc, &name).unwrap();
    assert!(got.contains(&quit));
    assert!(got.contains(&(Trigger::MouseUp, FieldAction::JavaScript("app.beep(0);".into()))));
}

#[test]
fn editing_one_script_keeps_the_other_actions_and_the_chain() {
    let mut doc = fixture();
    let go = field(&fields(&doc), "go").obj;
    let action = |doc: &mut Document, entries: Vec<(&[u8], Object)>| {
        let mut a = Dict::new();
        for (k, v) in entries {
            a.set(k.to_vec(), v);
        }
        doc.add(Object::Dict(a))
    };
    let next = action(&mut doc, vec![(b"S", Object::name("URI")), (b"URI", Object::String(PdfString::literal(b"https://example.org".to_vec())))]);
    let up = action(
        &mut doc,
        vec![(b"S", Object::name("JavaScript")), (b"JS", Object::String(PdfString::text("app.alert(1);"))), (b"Next", Object::Ref(next))],
    );
    let blur = action(
        &mut doc,
        vec![(b"S", Object::name("JavaScript")), (b"JS", Object::String(PdfString::text("this.dirty = true;"))), (b"Foo", Object::Int(7))],
    );
    let mut aa = Dict::new();
    aa.set(b"Bl".to_vec(), Object::Ref(blur));
    doc.update_dict(go, |d| {
        d.set(b"A".to_vec(), Object::Ref(up));
        d.set(b"AA".to_vec(), Object::Dict(aa));
    })
    .unwrap();
    let mut acts = field_actions(&doc, "go").unwrap();
    assert_eq!(acts[0], (Trigger::MouseUp, FieldAction::JavaScript("app.alert(1);".into())));
    acts[0].1 = FieldAction::JavaScript("app.alert(2);".into());
    set_field_actions(&mut doc, "go", &acts).unwrap();
    let w = doc.get(go).as_dict().cloned().unwrap();
    // The action that did not change is the same object, with its keys this crate doesn't read.
    let aa = w.get(b"AA").unwrap().as_dict().unwrap().clone();
    assert_eq!(aa.get(b"Bl"), Some(&Object::Ref(blur)));
    // The edited script keeps the actions chained after it.
    let a = doc.resolve(w.get(b"A").unwrap()).as_dict().cloned().unwrap();
    assert_eq!(a.get(b"Next"), Some(&Object::Ref(next)));
    assert_eq!(field_actions(&doc, "go").unwrap()[0], (Trigger::MouseUp, FieldAction::JavaScript("app.alert(2);".into())));
}

#[test]
fn replacing_a_chained_action_with_another_type_keeps_the_chain() {
    let mut doc = fixture();
    let go = field(&fields(&doc), "go").obj;
    let s = |t: &str| Object::String(PdfString::text(t));
    let mut named = Dict::new();
    named.set(b"S".to_vec(), Object::name("Named"));
    named.set(b"N".to_vec(), Object::name("NextPage"));
    let named = doc.add(Object::Dict(named));
    // A chain as an array: a link, then a menu item that points back at the link (a loop).
    let mut uri = Dict::new();
    uri.set(b"S".to_vec(), Object::name("URI"));
    uri.set(b"URI".to_vec(), s("https://example.org"));
    let uri = doc.add(Object::Dict(uri));
    doc.update_dict(named, |d| d.set(b"Next".to_vec(), Object::Ref(uri))).unwrap();
    let chain = Object::Array(vec![Object::Ref(uri), Object::Ref(named)]);
    let mut up = Dict::new();
    up.set(b"S".to_vec(), Object::name("JavaScript"));
    up.set(b"JS".to_vec(), s("app.alert(1);"));
    up.set(b"Next".to_vec(), chain.clone());
    doc.update_dict(go, |d| d.set(b"A".to_vec(), Object::Dict(up))).unwrap();
    assert_eq!(field_action_chains(&doc, "go").unwrap(), [(Trigger::MouseUp, 2)]);
    set_field_actions(&mut doc, "go", &[(Trigger::MouseUp, FieldAction::Uri("https://example.com".into()))]).unwrap();
    let w = doc.get(go).as_dict().cloned().unwrap();
    let a = doc.resolve(w.get(b"A").unwrap()).as_dict().cloned().unwrap();
    assert_eq!(a.get(b"Next"), Some(&chain));
    assert_eq!(field_actions(&doc, "go").unwrap(), [(Trigger::MouseUp, FieldAction::Uri("https://example.com".into()))]);
    assert_eq!(field_action_chains(&doc, "go").unwrap(), [(Trigger::MouseUp, 2)]);
    // Deleting the trigger's action deletes its chain with it.
    set_field_actions(&mut doc, "go", &[]).unwrap();
    assert_eq!(field_action_chains(&doc, "go").unwrap(), []);
}

#[test]
fn push_buttons_read_hide_actions() {
    let mut doc = fixture();
    let go = field(&fields(&doc), "go").obj;
    let s = |t: &str| Object::String(PdfString::text(t));
    let city = ObjRef::new(16, 0);
    let null = ObjRef::new(9, 0);
    let button = |doc: &mut Document, t: Object, h: Option<bool>| {
        let mut a = Dict::new();
        a.set(b"S".to_vec(), Object::name("Hide"));
        a.set(b"T".to_vec(), t);
        if let Some(h) = h {
            a.set(b"H".to_vec(), Object::Bool(h));
        }
        doc.update_dict(go, |d| d.set(b"A".to_vec(), Object::Dict(a))).unwrap();
        field(&fields(doc), "go").button.clone()
    };
    let hide = |names: &[&str], hide: bool| Some(af::ButtonAction::ShowHide { fields: names.iter().map(|n| n.to_string()).collect(), hide });
    // A name; /H defaults to true (hide).
    assert_eq!(button(&mut doc, s("name"), None), hide(&["name"], true));
    // A widget reference names its field by its fully qualified name; /H false shows.
    assert_eq!(button(&mut doc, Object::Ref(city), Some(false)), hide(&["address.city"], false));
    // An array of both; a reference to something that isn't a field is skipped.
    assert_eq!(button(&mut doc, Object::Array(vec![s("name"), Object::Ref(city), Object::Ref(null)]), None), hide(&["name", "address.city"], true));
    // A /Parent cycle ends instead of looping.
    let looped = doc.add(Object::Dict(Dict::new()));
    doc.update_dict(looped, |d| {
        d.set(b"T".to_vec(), s("loop"));
        d.set(b"Parent".to_vec(), Object::Ref(looped));
    })
    .unwrap();
    assert_eq!(button(&mut doc, Object::Ref(looped), None), hide(&["loop"], true));
}

#[test]
fn push_buttons_read_set_layer_actions() {
    use af::LayerOp::{Off, On, Toggle};
    let mut doc = fixture();
    let go = field(&fields(&doc), "go").obj;
    let ocg = |n: u32| Object::Ref(ObjRef::new(n, 0));
    let button = |doc: &mut Document, state: Option<Object>, preserve_rb: Option<Object>| {
        let mut a = Dict::new();
        a.set(b"S".to_vec(), Object::name("SetOCGState"));
        if let Some(state) = state {
            a.set(b"State".to_vec(), state);
        }
        if let Some(p) = preserve_rb {
            a.set(b"PreserveRB".to_vec(), p);
        }
        doc.update_dict(go, |d| d.set(b"A".to_vec(), Object::Dict(a))).unwrap();
        field(&fields(doc), "go").button.clone()
    };
    let layers = |changes: &[(af::LayerOp, u32)], preserve_rb: bool| {
        Some(af::ButtonAction::SetLayers { changes: changes.iter().map(|&(op, n)| (op, (n, 0))).collect(), preserve_rb })
    };
    // Each name applies to the groups after it; /PreserveRB false is read.
    let state = Object::Array(vec![Object::name("ON"), ocg(30), ocg(31), Object::name("OFF"), ocg(32), Object::name("Toggle"), ocg(30)]);
    assert_eq!(button(&mut doc, Some(state), Some(Object::Bool(false))), layers(&[(On, 30), (On, 31), (Off, 32), (Toggle, 30)], false));
    // An indirect /State; groups before the first name or after an unknown one, and entries that
    // aren't groups, are skipped. /PreserveRB defaults to true, also when it isn't a boolean.
    let state = doc.add(Object::Array(vec![
        ocg(29),
        Object::name("OFF"),
        ocg(30),
        Object::Int(7),
        Object::name("Hide"),
        ocg(31),
        Object::name("Toggle"),
        ocg(32),
    ]));
    assert_eq!(button(&mut doc, Some(Object::Ref(state)), Some(Object::Int(0))), layers(&[(Off, 30), (Toggle, 32)], true));
    // No /State: an action that changes nothing (the button still has an action).
    assert_eq!(button(&mut doc, None, None), layers(&[], true));
}

#[test]
fn detection_finds_blanks_rules_boxes_and_names_them() {
    use crate::detect::*;
    let w = |t: &str, x0: f64, y0: f64, x1: f64| Word { text: t.into(), rect: [x0, y0, x1, y0 + 10.0] };
    let words = vec![
        w("Name:", 50.0, 700.0, 80.0),
        w("______________", 85.0, 699.0, 250.0),
        w("Date", 300.0, 700.0, 325.0),
        w("of", 328.0, 700.0, 338.0),
        w("birth", 341.0, 700.0, 365.0),
        w("I", 72.0, 602.0, 75.0),
        w("agree", 78.0, 602.0, 105.0),
        w("Comments", 50.0, 560.0, 100.0),
        w("Heading", 50.0, 750.0, 100.0),
    ];
    let shapes = Shapes {
        boxes: vec![[56.0, 600.0, 68.0, 612.0], [50.0, 500.0, 300.0, 540.0], [40.0, 20.0, 560.0, 780.0]],
        rules: vec![[370.0, 699.0, 500.0, 699.0], [50.0, 748.0, 100.0, 748.0]],
        ..Default::default()
    };
    let found = detect(&words, &shapes, &[], &["Comments".into()]);
    let names: Vec<(&str, &Kind)> = found.iter().map(|c| (c.name.as_str(), &c.kind)).collect();
    assert_eq!(names, [("Name", &Kind::Text), ("Date of birth", &Kind::Text), ("I agree", &Kind::CheckBox), ("Comments2", &Kind::Text)], "{found:?}");
    // An existing field there: nothing new.
    let again = detect(&words, &shapes, &found.iter().map(|c| c.rect).collect::<Vec<_>>(), &[]);
    assert!(again.is_empty(), "{again:?}");
}

/// Blanks and rules on single-spaced lines each get a field, none reaching into the next.
#[test]
fn detection_keeps_every_line_of_a_single_spaced_form() {
    use crate::detect::*;
    let w = |t: &str, x0: f64, y0: f64, x1: f64| Word { text: t.into(), rect: [x0, y0, x1, y0 + 11.0] };
    let words = vec![w("______________", 100.0, 700.0, 250.0), w("______________", 100.0, 688.0, 250.0), w("______________", 100.0, 676.0, 250.0)];
    let shapes = Shapes { rules: vec![[300.0, 600.0, 450.0, 600.0], [300.0, 587.0, 450.0, 587.0]], ..Default::default() };
    let found = detect(&words, &shapes, &[], &[]);
    assert_eq!(found.len(), 5, "{found:?}");
    for pair in found.windows(2) {
        assert!(pair[1].rect[3] <= pair[0].rect[1] || pair[1].rect[0] >= pair[0].rect[2], "{pair:?}");
    }
    // A double rule is one line: its field keeps its height.
    let double = Shapes { rules: vec![[300.0, 600.0, 450.0, 600.0], [300.0, 605.0, 450.0, 605.0]], ..Default::default() };
    let found = detect(&[], &double, &[], &[]);
    assert!(found.len() == 1 && found[0].rect[3] - found[0].rect[1] > 12.0, "{found:?}");
}

/// A dotted leader is a blank to fill in; one leading to a page number or price is not.
#[test]
fn detection_reads_dotted_leaders_but_not_a_contents_list() {
    use crate::detect::*;
    let w = |t: &str, x0: f64, y0: f64, x1: f64| Word { text: t.into(), rect: [x0, y0, x1, y0 + 10.0] };
    let words = vec![
        w("Name", 50.0, 700.0, 80.0),
        w("..............", 85.0, 700.0, 250.0),
        w("Address", 50.0, 680.0, 90.0),
        w("\u{2026}\u{2026}\u{2026}", 95.0, 680.0, 250.0),
        w("Wait", 50.0, 660.0, 75.0),
        w("....", 76.0, 660.0, 90.0),
        w("Introduction", 50.0, 600.0, 120.0),
        w("..............", 125.0, 600.0, 500.0),
        w("3", 504.0, 600.0, 510.0),
        w("Appendix", 50.0, 580.0, 110.0),
        w("..............", 115.0, 580.0, 495.0),
        w("A-12", 498.0, 580.0, 520.0),
        // A price list with a second column, and a date whose year is left to write.
        w("Latte", 50.0, 560.0, 80.0),
        w("..............", 85.0, 560.0, 300.0),
        w("3.50", 304.0, 560.0, 325.0),
        w("4.25", 340.0, 560.0, 361.0),
        w("Month", 50.0, 540.0, 85.0),
        w("..............", 90.0, 540.0, 250.0),
        w(",20", 250.0, 540.0, 265.0),
    ];
    let found = detect(&words, &Shapes::default(), &[], &[]);
    let names: Vec<&str> = found.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["Name", "Address", "Month"], "{found:?}");
}

#[test]
fn detection_makes_a_row_of_touching_cells_one_comb_field() {
    use crate::detect::*;
    let w = |t: &str, x0: f64, y0: f64, x1: f64| Word { text: t.into(), rect: [x0, y0, x1, y0 + 10.0] };
    let words = vec![
        w("Postcode", 40.0, 205.0, 85.0),
        w("A", 88.0, 205.0, 95.0),
        w("Postcode", 40.0, 105.0, 85.0),
        w("B", 88.0, 105.0, 95.0),
        w("Yes", 70.0, 41.0, 90.0),
    ];
    let row = |n: usize, x: f64, y: f64, cw: f64, ch: f64| (0..n).map(move |i| [x + i as f64 * cw, y, x + (i + 1) as f64 * cw, y + ch]);
    // 18 x 22 cells (too tall for a check box), 16 x 20 cells (each one check-box sized) drawn
    // right to left, and a lone square.
    let mut boxes: Vec<[f64; 4]> = row(5, 120.0, 200.0, 18.0, 22.0).collect();
    boxes.extend(row(10, 120.0, 100.0, 16.0, 20.0).rev());
    boxes.push([50.0, 40.0, 62.0, 52.0]);
    let found = detect(&words, &Shapes { boxes, rules: Vec::new(), ..Default::default() }, &[], &[]);
    let got: Vec<(&str, &Kind, [f64; 4])> = found.iter().map(|c| (c.name.as_str(), &c.kind, c.rect)).collect();
    assert_eq!(
        got,
        [
            ("Postcode A", &Kind::Comb { cells: 5 }, [120.0, 200.0, 210.0, 222.0]),
            ("Postcode B", &Kind::Comb { cells: 10 }, [120.0, 100.0, 280.0, 120.0]),
            ("Yes", &Kind::CheckBox, [50.0, 40.0, 62.0, 52.0]),
        ],
        "{found:?}"
    );
    // Squares with a gap between them stay check boxes, and so do touching squares of
    // different sizes.
    let apart = Shapes {
        boxes: vec![[50.0, 40.0, 62.0, 52.0], [66.0, 40.0, 78.0, 52.0], [80.0, 40.0, 92.0, 52.0], [92.0, 40.0, 102.0, 52.0]],
        rules: Vec::new(),
        ..Default::default()
    };
    let kinds: Vec<Kind> = detect(&[], &apart, &[], &[]).into_iter().map(|c| c.kind).collect();
    assert_eq!(kinds, [Kind::CheckBox, Kind::CheckBox, Kind::CheckBox, Kind::CheckBox]);
    // An empty table of cells wider than tall (an attendance sheet) is not a comb.
    let grid = |cw: f64, ch: f64| {
        (0..3).flat_map(move |r| {
            (0..3).map(move |c| [100.0 + c as f64 * cw, 300.0 + r as f64 * ch, 100.0 + (c + 1) as f64 * cw, 300.0 + (r + 1) as f64 * ch])
        })
    };
    for (cw, ch) in [(24.0, 18.0), (28.0, 20.0)] {
        let table = detect(&[], &Shapes { boxes: grid(cw, ch).collect(), rules: Vec::new(), ..Default::default() }, &[], &[]);
        assert!(table.is_empty(), "{cw} x {ch}: {table:?}");
    }
}

#[test]
fn page_shapes_reads_boxes_and_rules() {
    let mut doc = fixture();
    let page = pdfcraft_model::pages(&doc)[0].obj;
    let s = doc.add(pdfcraft_cos::Object::Stream(pdfcraft_cos::Stream::flate(
        Default::default(),
        b"q 2 0 0 2 0 0 cm 10 10 6 6 re S 20 50 m 120 50 l S 0 0 m 5 5 l S 30 300 100 0.5 re f Q",
    )));
    doc.update_dict(page, |d| d.set(b"Contents".to_vec(), pdfcraft_cos::Object::Ref(s))).unwrap();
    let sh = crate::detect::page_shapes(&doc, 0);
    assert_eq!(sh.boxes, [[20.0, 20.0, 32.0, 32.0]]);
    assert_eq!(sh.rules, [[40.0, 100.0, 240.0, 100.0], [60.0, 600.5, 260.0, 600.5]]);
}

#[test]
fn page_shapes_preserves_content_piece_boundaries() {
    use crate::detect::{Candidate, Kind, Shapes, detect, page_shapes};
    let read = |pieces: &[&[u8]]| {
        let mut doc = one_page();
        let page = pdfcraft_model::pages(&doc)[0].obj;
        let contents =
            pieces.iter().map(|bytes| Object::Ref(doc.add(Object::Stream(pdfcraft_cos::Stream::flate(Default::default(), bytes))))).collect();
        doc.update_dict(page, |d| d.set(b"Contents".to_vec(), Object::Array(contents))).unwrap();
        page_shapes(&doc, 0)
    };
    let empty = Shapes::default();
    for pieces in [vec![b"% trailing".as_slice(), b"40 120 300 30 re S\n"], vec![b"% trailing".as_slice(), b"", b"", b"40 120 300 30 re S\n"]] {
        let shapes = read(&pieces);
        assert_eq!(shapes, empty, "an unterminated comment hides the next piece's first line");
        assert_eq!(detect(&[], &shapes, &[], &[]), Vec::<Candidate>::new());
    }
    let visible = Shapes { boxes: vec![[40.0, 120.0, 340.0, 150.0]], rules: vec![], ..Default::default() };
    for ending in [b"% trailing\n".as_slice(), b"% trailing\r", b"% trailing\r\n"] {
        let shapes = read(&[ending, b"40 120 300 30 re S\n"]);
        assert_eq!(shapes, visible);
        assert_eq!(detect(&[], &shapes, &[], &[]), vec![Candidate { kind: Kind::Text, rect: [41.0, 121.0, 339.0, 149.0], name: "Text1".into() }]);
    }
    assert_eq!(read(&[b"40 120", b"", b"300 30", b"re", b"S"]), visible);
    assert_eq!(
        read(&[b"q 2 0 0 2 0 0 cm 10 10", b"60 20 re", b"S Q 10 20 m 100 20 l S"]),
        Shapes { boxes: vec![[20.0, 20.0, 140.0, 60.0]], rules: vec![[10.0, 20.0, 100.0, 20.0]], ..Default::default() }
    );
    assert_eq!(read(&[]), empty);
    assert_eq!(read(&[b""]), empty);
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.05
}

fn nums(o: &Object) -> Vec<f64> {
    o.as_array().unwrap().iter().filter_map(Object::as_f64).collect()
}

/// Normal appearance `/BBox` and `/Matrix` (absent when the widget is not rotated).
fn appearance_box(doc: &Document, w: &Widget) -> (Vec<f64>, Option<Vec<f64>>) {
    let n = doc.get(w.obj).as_dict().unwrap().get(b"AP").unwrap().as_dict().unwrap().reference(b"N").unwrap();
    let Object::Stream(s) = &*doc.get(n) else { panic!("appearance") };
    (nums(s.dict.get(b"BBox").unwrap()), s.dict.get(b"Matrix").map(nums))
}

#[test]
fn rotated_fields_draw_in_their_quadrant() {
    let mut doc = fixture();
    // No /R: the appearance is the widget rectangle and carries no /Matrix.
    set_value(&mut doc, "name", &FieldValue::Text("Ada".into())).unwrap();
    let (bbox, matrix) = appearance_box(&doc, &field(&fields(&doc), "name").widgets[0]);
    assert!(close(bbox[2], 200.0) && close(bbox[3], 20.0), "{bbox:?}");
    assert!(matrix.is_none(), "{matrix:?}");

    let set_r = |doc: &mut Document, degrees: i64| {
        let obj = field(&fields(doc), "name").widgets[0].obj;
        doc.update_dict(obj, |d| {
            let mut mk = d.get(b"MK").and_then(|m| m.as_dict().cloned()).unwrap_or_default();
            mk.set(b"R".to_vec(), Object::Int(degrees));
            d.set(b"MK".to_vec(), Object::Dict(mk));
        })
        .unwrap();
        set_value(doc, "name", &FieldValue::Text("Ada".into())).unwrap();
    };
    // 90 and 270 lay the text out in the swapped box. 180 keeps the box and turns it over.
    set_r(&mut doc, 90);
    let (bbox, matrix) = appearance_box(&doc, &field(&fields(&doc), "name").widgets[0]);
    assert!(close(bbox[2], 20.0) && close(bbox[3], 200.0), "{bbox:?}");
    let m = matrix.unwrap();
    assert!(close(m[0], 0.0) && close(m[1], 1.0) && close(m[2], -1.0) && close(m[4], 200.0), "{m:?}");
    set_r(&mut doc, 180);
    let (bbox, matrix) = appearance_box(&doc, &field(&fields(&doc), "name").widgets[0]);
    assert!(close(bbox[2], 200.0) && close(bbox[3], 20.0), "{bbox:?}");
    let m = matrix.unwrap();
    assert!(close(m[0], -1.0) && close(m[3], -1.0) && close(m[4], 200.0) && close(m[5], 20.0), "{m:?}");
    set_r(&mut doc, 270);
    let (bbox, matrix) = appearance_box(&doc, &field(&fields(&doc), "name").widgets[0]);
    assert!(close(bbox[2], 20.0) && close(bbox[3], 200.0), "{bbox:?}");
    let m = matrix.unwrap();
    assert!(close(m[1], -1.0) && close(m[2], 1.0) && close(m[5], 20.0), "{m:?}");
    // A non-quadrant /R is drawn upright.
    set_r(&mut doc, 45);
    let (bbox, matrix) = appearance_box(&doc, &field(&fields(&doc), "name").widgets[0]);
    assert!(matrix.is_none() && close(bbox[2], 200.0) && close(bbox[3], 20.0), "{bbox:?} {matrix:?}");
    assert_eq!(field(&fields(&doc), "name").widgets[0].rotation, 0);

    let before = field(&fields(&doc), "name").widgets[0].rect;
    assert!(set_props(&mut doc, "name", &FieldProps { rotation: Some((0, 45)), ..FieldProps::default() }).is_err());
    assert!(field(&fields(&doc), "name").widgets[0].rect.iter().zip(before).all(|(a, b)| close(*a, b)));
    set_props(&mut doc, "name", &FieldProps { rotation: Some((0, 90)), ..FieldProps::default() }).unwrap();
    let turned = field(&fields(&doc), "name").widgets[0].clone();
    assert_eq!(turned.rotation, 90);
    let r = turned.rect;
    // The field stays where it was: only its content turns.
    assert!(r.iter().zip(before).all(|(a, b)| close(*a, b)), "{r:?} moved from {before:?}");
    let widget = doc.get(turned.obj);
    let mk = widget.as_dict().unwrap().get(b"MK").unwrap().as_dict().cloned().unwrap();
    assert!(mk.contains(b"BG") && mk.contains(b"BC") && mk.int(b"R") == Some(90));
    let (_, matrix) = appearance_box(&doc, &turned);
    assert!(matrix.is_some());
    // 270 keeps the rectangle too.
    set_props(&mut doc, "name", &FieldProps { rotation: Some((0, 270)), ..FieldProps::default() }).unwrap();
    let r270 = field(&fields(&doc), "name").widgets[0].rect;
    assert!(r270.iter().zip(r).all(|(a, b)| close(*a, b)), "{r270:?}");

    // A check box and a push button use the same matrix.
    let mut doc = one_page();
    add_field(&mut doc, 0, [20.0, 40.0, 40.0, 60.0], &NewField::CheckBox, Some("agree")).unwrap();
    add_field(&mut doc, 0, [20.0, 80.0, 120.0, 110.0], &NewField::Button { caption: "Go".into() }, Some("go")).unwrap();
    set_props(&mut doc, "agree", &FieldProps { rotation: Some((0, 90)), ..FieldProps::default() }).unwrap();
    set_props(&mut doc, "go", &FieldProps { rotation: Some((0, 90)), ..FieldProps::default() }).unwrap();
    let agree = field(&fields(&doc), "agree").widgets[0].clone();
    let widget = doc.get(agree.obj);
    let n = widget.as_dict().unwrap().get(b"AP").unwrap().as_dict().unwrap().get(b"N").cloned().unwrap();
    let states = doc.resolve(&n);
    let yes = states.as_dict().unwrap().reference(b"Yes").unwrap();
    let Object::Stream(s) = &*doc.get(yes) else { panic!("check") };
    assert!(s.dict.contains(b"Matrix"), "the check mark is rotated");
    let go = field(&fields(&doc), "go").widgets[0].clone();
    let (text, matrix) = (ap(&doc, &go), appearance_box(&doc, &go).1);
    assert!(text.contains("(Go) Tj") && matrix.is_some(), "{text}");
}

/// #4296: a tall field turned a quarter keeps its place, and its text is laid out along the long
/// side (the appearance box is as wide as the field is tall) and turned onto the field.
#[test]
fn a_tall_field_turned_a_quarter_keeps_its_place_and_runs_its_text_up_it() {
    let mut doc = one_page();
    let rect = [50.0, 600.0, 70.0, 760.0];
    add_field(&mut doc, 0, rect, &NewField::Text { multiline: false }, Some("tall")).unwrap();
    set_value(&mut doc, "tall", &FieldValue::Text("Ada".into())).unwrap();
    let props = FieldProps { tooltip: Some("Name".into()), rotation: Some((0, 90)), ..FieldProps::default() };
    set_props(&mut doc, "tall", &props).unwrap();
    let f = field(&fields(&doc), "tall").clone();
    let w = &f.widgets[0];
    assert_eq!((w.rotation, f.tooltip.as_deref()), (90, Some("Name")));
    assert!(w.rect.iter().zip(rect).all(|(a, b)| close(*a, b)), "the field moved: {:?} -> {:?}", rect, w.rect);
    let (bbox, matrix) = appearance_box(&doc, w);
    assert!(close(bbox[2], 160.0) && close(bbox[3], 20.0), "the text is laid out across the field, not up it: {bbox:?}");
    let m = matrix.unwrap();
    // (x, y) -> (20 - y, x): the box's 160 pt run goes up the field.
    assert!(close(m[1], 1.0) && close(m[2], -1.0) && close(m[4], 20.0), "{m:?}");
    assert!(ap(&doc, w).contains("(Ada) Tj"));
}

#[test]
fn filling_and_authoring_keep_shared_appearances_and_drop_stale_alternates() {
    let alternates: [(&[u8], &[u8]); 2] = [(b"R", b"0 0 20 10 re f\n"), (b"D", b"1 1 18 8 re S\n")];
    let cases = [
        (NewField::Text { multiline: false }, true),
        (NewField::Text { multiline: false }, false),
        (NewField::CheckBox, false),
        (NewField::Button { caption: "Button".into() }, false),
        (NewField::Signature, false),
    ];
    for (kind, fill) in cases {
        for indirect in [false, true] {
            let mut doc = one_page();
            let first = add_field(&mut doc, 0, [50.0, 600.0, 250.0, 630.0], &kind, Some("First")).unwrap();
            let other = add_field(&mut doc, 0, [50.0, 550.0, 250.0, 580.0], &kind, Some("Other")).unwrap();
            let first_widget = field(&fields(&doc), &first).widgets[0].obj;
            let other_widget = field(&fields(&doc), &other).widgets[0].obj;
            let mut entries = doc.get(first_widget).as_dict().unwrap().get(b"AP").unwrap().as_dict().unwrap().clone();
            for (key, bytes) in alternates {
                let mut d = Dict::new();
                d.set(b"Type".to_vec(), Object::name("XObject"));
                d.set(b"Subtype".to_vec(), Object::name("Form"));
                d.set(b"BBox".to_vec(), Object::Array(vec![0.into(), 0.into(), 20.into(), 10.into()]));
                let r = doc.add(Object::Stream(pdfcraft_cos::Stream::from_raw(d, bytes.to_vec())));
                entries.set(key.to_vec(), Object::Ref(r));
            }
            entries.set(b"VendorState".to_vec(), Object::name("Retained"));
            let shared = if indirect { Object::Ref(doc.add(Object::Dict(entries))) } else { Object::Dict(entries) };
            for widget in [first_widget, other_widget] {
                doc.update_dict(widget, |d| d.set(b"AP".to_vec(), shared.clone())).unwrap();
            }
            let original = reopen(&doc);
            for full in [false, true] {
                let mut doc = original.clone();
                let other_widget = field(&fields(&doc), &other).widgets[0].obj;
                let source = doc.get(other_widget).as_dict().unwrap().get(b"AP").unwrap().clone();
                let before = doc.resolve(&source);
                if fill {
                    set_value(&mut doc, &first, &FieldValue::Text("Updated value".into())).unwrap();
                } else {
                    set_props(&mut doc, &first, &FieldProps { tooltip: Some("Updated help".into()), ..FieldProps::default() }).unwrap();
                }
                assert_eq!(doc.resolve(&source), before, "a shared AP must not change");
                let bytes = if full {
                    pdfcraft_cos::write_full(&doc, &SaveOptions::default()).unwrap()
                } else {
                    assert!(!doc.revisions().is_empty(), "incremental save needs an existing revision");
                    assert!(!doc.encryption_changed() && !doc.full_save_required(), "this edit must not require a full rewrite");
                    let original = doc.bytes();
                    let bytes = write_incremental(&doc, &SaveOptions::default()).unwrap();
                    assert!(bytes.len() > original.len(), "incremental save appends the changed appearance");
                    assert!(bytes.starts_with(original.as_slice()), "incremental save preserves the complete original prefix");
                    bytes
                };
                hayro_syntax::Pdf::new(bytes.clone()).unwrap();
                let doc = Document::open(Arc::new(bytes)).unwrap();
                let all = fields(&doc);
                let first = field(&all, &first);
                let other = field(&all, &other);
                let first_ap = doc.resolve(doc.get(first.widgets[0].obj).as_dict().unwrap().get(b"AP").unwrap());
                let other_ap = doc.resolve(doc.get(other.widgets[0].obj).as_dict().unwrap().get(b"AP").unwrap());
                let first_ap = first_ap.as_dict().unwrap();
                let other_ap = other_ap.as_dict().unwrap();
                assert_ne!(first_ap.get(b"N"), other_ap.get(b"N"), "normal appearance was regenerated");
                assert_eq!(other_ap.len(), 4);
                // The redrawn widget keeps unknown entries, but not down/rollover looks that
                // would show its old value or caption on press or hover.
                assert_eq!(
                    first_ap.len(),
                    2,
                    "{kind:?} fill={fill} indirect={indirect} full={full}: {:?}",
                    first_ap.iter().map(|(k, _)| String::from_utf8_lossy(k).into_owned()).collect::<Vec<_>>()
                );
                for (key, bytes) in alternates {
                    assert!(first_ap.get(key).is_none(), "stale /{}", String::from_utf8_lossy(key));
                    let object = doc.resolve(other_ap.get(key).unwrap());
                    let Object::Stream(stream) = &*object else { panic!("alternate appearance") };
                    assert_eq!(stream.decoded().unwrap(), bytes);
                }
                assert_eq!(first_ap.name(b"VendorState"), Some(&b"Retained"[..]));
                assert_eq!(other_ap.name(b"VendorState"), Some(&b"Retained"[..]));
                if fill {
                    assert_eq!(first.value, ["Updated value"]);
                    assert!(ap(&doc, &first.widgets[0]).contains("(Updated value) Tj"));
                    assert!(other.value.is_empty());
                } else {
                    assert_eq!(first.tooltip.as_deref(), Some("Updated help"));
                    assert_eq!(other.tooltip, None);
                }
            }
        }
    }
}

#[test]
fn pushbutton_redraw_resolves_caption_and_layout_after_save_and_reopen() {
    fn saved(doc: &Document, full: bool) -> Document {
        let bytes = if full {
            pdfcraft_cos::write_full(doc, &SaveOptions::default()).unwrap()
        } else {
            assert!(!doc.revisions().is_empty(), "incremental save needs an existing revision");
            assert!(!doc.encryption_changed() && !doc.full_save_required(), "this edit must not require a full rewrite");
            let original = doc.bytes();
            let bytes = write_incremental(doc, &SaveOptions::default()).unwrap();
            assert!(bytes.len() > original.len(), "incremental save appends the changed appearance");
            assert!(bytes.starts_with(original.as_slice()), "incremental save preserves the complete original prefix");
            bytes
        };
        hayro_syntax::Pdf::new(bytes.clone()).unwrap();
        Document::open(Arc::new(bytes)).unwrap()
    }

    for indirect_caption in [false, true] {
        for indirect_layout in [false, true] {
            for icon_only in [false, true] {
                let mut doc = one_page();
                let name =
                    add_field(&mut doc, 0, [50.0, 600.0, 250.0, 650.0], &NewField::Button { caption: "Original caption".into() }, Some("Picture"))
                        .unwrap();
                let widget = field(&fields(&doc), &name).widgets[0].obj;
                let caption = Object::String(pdfcraft_cos::PdfString::literal(b"Original caption".to_vec()));
                let caption = if indirect_caption { Object::Ref(doc.add(caption)) } else { caption };
                let layout = Object::Int(i64::from(icon_only));
                let layout = if indirect_layout { Object::Ref(doc.add(layout)) } else { layout };
                let mut icon_dict = Dict::new();
                icon_dict.set(b"Type".to_vec(), Object::name("XObject"));
                icon_dict.set(b"Subtype".to_vec(), Object::name("Form"));
                icon_dict.set(b"BBox".to_vec(), Object::Array(vec![0.into(), 0.into(), 4.into(), 2.into()]));
                let icon_bytes = b"0 0 4 2 re f\n";
                let icon = doc.add(Object::Stream(pdfcraft_cos::Stream::from_raw(icon_dict, icon_bytes.to_vec())));
                let mut mk = Dict::new();
                mk.set(b"CA".to_vec(), caption);
                mk.set(b"TP".to_vec(), layout);
                mk.set(b"I".to_vec(), Object::Ref(icon));
                mk.set(b"VendorNote".to_vec(), Object::name("Retained"));
                let mk = doc.add(Object::Dict(mk));
                doc.update_dict(widget, |d| d.set(b"MK".to_vec(), Object::Ref(mk))).unwrap();

                // Import the operands from a real saved file before an unrelated public edit.
                let original = saved(&doc, true);
                for full in [false, true] {
                    let mut doc = original.clone();
                    let widget = field(&fields(&doc), &name).widgets[0].obj;
                    let mk_before = doc.get(widget).as_dict().unwrap().get(b"MK").unwrap().clone();
                    let original_mk = doc.resolve(&mk_before);
                    set_props(&mut doc, &name, &FieldProps { tooltip: Some("Picture help".into()), ..FieldProps::default() }).unwrap();
                    assert_eq!(doc.get(widget).as_dict().unwrap().get(b"MK"), Some(&mk_before));
                    assert_eq!(doc.resolve(&mk_before), original_mk, "redraw must not rewrite the source MK");
                    let doc = saved(&doc, full);
                    let f = field(&fields(&doc), &name).clone();
                    assert_eq!(f.tooltip.as_deref(), Some("Picture help"));
                    let w = &f.widgets[0];
                    let wd = doc.get(w.obj);
                    let mk_object = doc.resolve(wd.as_dict().unwrap().get(b"MK").unwrap());
                    let mk = mk_object.as_dict().unwrap();
                    assert_eq!(mk.get(b"CA").unwrap().as_ref().is_some(), indirect_caption);
                    assert_eq!(doc.resolve(mk.get(b"CA").unwrap()).as_string().unwrap().bytes, b"Original caption");
                    assert_eq!(mk.get(b"TP").unwrap().as_ref().is_some(), indirect_layout);
                    assert_eq!(doc.resolve(mk.get(b"TP").unwrap()).as_int(), Some(i64::from(icon_only)));
                    assert_eq!(mk.name(b"VendorNote"), Some(&b"Retained"[..]));
                    let appearance = ap(&doc, w);
                    assert_eq!(appearance.contains("(Original caption) Tj"), !icon_only, "{appearance}");
                    assert_eq!(appearance.matches("/Icon Do").count(), 1, "{appearance}");
                    assert!(appearance.contains("24.000000 0 0 24.000000 52.000 1.000 cm"), "{appearance}");
                    let n = wd.as_dict().unwrap().get(b"AP").unwrap().as_dict().unwrap().reference(b"N").unwrap();
                    let appearance_object = doc.get(n);
                    let Object::Stream(stream) = &*appearance_object else { panic!("appearance") };
                    let resource_icon =
                        stream.dict.get(b"Resources").unwrap().as_dict().unwrap().get(b"XObject").unwrap().as_dict().unwrap().get(b"Icon").unwrap();
                    assert_eq!(resource_icon, mk.get(b"I").unwrap());
                    let icon_object = doc.resolve(resource_icon);
                    let Object::Stream(icon) = &*icon_object else { panic!("icon") };
                    assert_eq!(icon.decoded().unwrap(), icon_bytes);
                }
            }
        }
    }
}

/// A check box's down appearances survive a redraw for the states it still draws (same names),
/// and a down appearance for a state it no longer has is dropped rather than left stale.
#[test]
fn check_box_redraw_keeps_down_states_it_still_draws() {
    let mut doc = one_page();
    let name = add_field(&mut doc, 0, [50.0, 600.0, 70.0, 620.0], &NewField::CheckBox, Some("agree")).unwrap();
    let widget = field(&fields(&doc), &name).widgets[0].obj;
    let on = field(&fields(&doc), &name).widgets[0].on_state.clone().unwrap_or_else(|| "Yes".into());
    let mut ap = doc.get(widget).as_dict().unwrap().get(b"AP").unwrap().as_dict().unwrap().clone();
    let mut down = Dict::new();
    for state in [on.as_bytes(), b"Off".as_slice(), b"Gone".as_slice()] {
        let mut d = Dict::new();
        d.set(b"Subtype".to_vec(), Object::name("Form"));
        d.set(b"BBox".to_vec(), Object::Array(vec![0.into(), 0.into(), 20.into(), 20.into()]));
        let r = doc.add(Object::Stream(pdfcraft_cos::Stream::from_raw(d, b"0 0 20 20 re f\n".to_vec())));
        down.set(state.to_vec(), Object::Ref(r));
    }
    ap.set(b"D".to_vec(), Object::Dict(down));
    doc.update_dict(widget, |d| d.set(b"AP".to_vec(), Object::Dict(ap))).unwrap();
    set_props(&mut doc, &name, &FieldProps { tooltip: Some("Tick to agree".into()), ..FieldProps::default() }).unwrap();
    let ap = doc.get(widget).as_dict().unwrap().get(b"AP").map(|a| doc.resolve(a)).unwrap();
    let d = ap.as_dict().unwrap().get(b"D").map(|d| doc.resolve(d)).expect("down states kept");
    let d = d.as_dict().unwrap();
    assert!(d.contains(on.as_bytes()) && d.contains(b"Off"));
    assert!(!d.contains(b"Gone"), "a state the box no longer draws");
}

/// A script that sets a check box keeps its on and off appearances: only text and combo boxes are
/// redrawn through a Format script.
#[test]
fn a_check_box_a_script_sets_keeps_its_state_appearances() {
    let mut doc = one_page();
    add_field(&mut doc, 0, [10.0, 40.0, 30.0, 60.0], &NewField::CheckBox, Some("agree")).unwrap();
    let change = FieldChange { name: "agree".into(), value: Some(vec!["Yes".into()]), formatted: true, ..Default::default() };
    apply_script_changes(&mut doc, &[change], &mut NoScripts).unwrap();

    let widget = fields(&doc).into_iter().find(|f| f.name == "agree").unwrap().widgets[0].obj;
    let d = doc.get(widget).as_dict().unwrap().clone();
    assert_eq!(d.name(b"AS"), Some(b"Yes".as_slice()), "the box is drawn checked");
    let ap = d.get(b"AP").map(|a| doc.resolve(a)).unwrap();
    let normal = ap.as_dict().unwrap().get(b"N").map(|n| doc.resolve(n)).unwrap();
    assert!(normal.as_dict().is_some_and(|n| n.contains(b"Yes") && n.contains(b"Off")), "{normal:?}");
}

#[test]
/// A calculation side effect on a checkbox is visible to following calculated fields.
fn recalc_chain_where_script_changes_checkbox() {
    struct TestScripts;
    impl Scripts for TestScripts {
        /// Synthetic script hook that returns controlled values/side effects so the calculation-chain behavior is observable.
        fn run(&mut self, _event: FieldEvent, script: &str, _target: &Field, _value: &str, fields: &[Field], _doc: &Document) -> ScriptResult {
            if script == "set_box" {
                ScriptResult {
                    rc: true,
                    value: "calc1".into(),
                    value_set: true,
                    changes: vec![FieldChange {
                        name: "agree".into(),
                        value: Some(vec!["Yes".into()]),
                        formatted: false,
                        read_only: None,
                        required: None,
                        display: None,
                        caption: None,
                        text_color: None,
                        fill_color: None,
                        ..Default::default()
                    }],
                    message: None,
                }
            } else if script == "read_box" {
                let box_val = fields.iter().find(|f| f.name == "agree").and_then(|f| f.value.first()).cloned().unwrap_or_default();
                ScriptResult { rc: true, value: format!("box_was_{box_val}"), value_set: true, changes: Vec::new(), message: None }
            } else {
                ScriptResult { rc: true, value: String::new(), value_set: false, changes: Vec::new(), message: None }
            }
        }
    }

    let mut doc = one_page();
    add_field(&mut doc, 0, [10.0, 10.0, 100.0, 30.0], &NewField::Text { multiline: false }, Some("trigger")).unwrap();
    add_field(&mut doc, 0, [10.0, 40.0, 30.0, 60.0], &NewField::CheckBox, Some("agree")).unwrap();
    add_field(&mut doc, 0, [10.0, 70.0, 100.0, 90.0], &NewField::Text { multiline: false }, Some("result")).unwrap();

    set_field_script(&mut doc, "trigger", "calculate", Some("set_box")).unwrap();
    set_field_script(&mut doc, "result", "calculate", Some("read_box")).unwrap();

    let changed = recalculate_with(&mut doc, &mut TestScripts).unwrap();
    assert!(changed >= 2);

    let all = fields(&doc);
    assert_eq!(field(&all, "agree").value, ["Yes"], "checkbox was set by script in recalc chain");
    assert_eq!(field(&all, "result").value, ["box_was_Yes"], "second recalc saw the normalized checkbox value");
}

/// A calculation returning a combo option's display text stores the option's export value in /V
/// and selects it in /I, as choosing it does.
#[test]
fn a_calculated_combo_stores_the_export_value_of_the_option_it_names() {
    struct Pick;
    impl Scripts for Pick {
        fn run(&mut self, _event: FieldEvent, script: &str, _target: &Field, _value: &str, _fields: &[Field], _doc: &Document) -> ScriptResult {
            ScriptResult { rc: true, value: script.into(), value_set: true, changes: Vec::new(), message: None }
        }
    }
    let mut doc = one_page();
    let kind = NewField::Combo { options: vec!["ca".into(), "fr".into()], editable: false };
    add_field(&mut doc, 0, [10.0, 10.0, 100.0, 30.0], &kind, Some("country")).unwrap();
    let obj = field(&fields(&doc), "country").obj;
    let pair = |e: &str, d: &str| Object::Array(vec![Object::String(PdfString::text(e)), Object::String(PdfString::text(d))]);
    doc.update_dict(obj, |d| d.set(b"Opt".to_vec(), Object::Array(vec![pair("ca", "Canada"), pair("fr", "France")]))).unwrap();
    set_field_script(&mut doc, "country", "calculate", Some("France")).unwrap();
    assert_eq!(recalculate_with(&mut doc, &mut Pick).unwrap(), 1);
    let dict = doc.get(obj).as_dict().cloned().unwrap();
    assert_eq!(dict.get(b"V").cloned(), Some(Object::String(PdfString::text("fr"))));
    assert_eq!(dict.get(b"I").cloned(), Some(Object::Array(vec![Object::Int(1)])));
    assert_eq!(field(&fields(&doc), "country").value, ["fr"]);
    assert_eq!(recalculate_with(&mut doc, &mut Pick).unwrap(), 0, "the display text names the value it already has");
}

/// An export value names its own option even when an earlier option shows that text, whether a
/// calculation or the user sets it.
#[test]
fn an_export_value_wins_over_an_earlier_options_display_text() {
    struct Pick;
    impl Scripts for Pick {
        fn run(&mut self, _event: FieldEvent, script: &str, _target: &Field, _value: &str, _fields: &[Field], _doc: &Document) -> ScriptResult {
            ScriptResult { rc: true, value: script.into(), value_set: true, changes: Vec::new(), message: None }
        }
    }
    let mut doc = one_page();
    let pair = |e: &str, d: &str| Object::Array(vec![Object::String(PdfString::text(e)), Object::String(PdfString::text(d))]);
    let mut objs = Vec::new();
    for (name, y) in [("calculated", 10.0), ("chosen", 40.0)] {
        let kind = NewField::Combo { options: vec!["ca".into(), "fr".into()], editable: false };
        add_field(&mut doc, 0, [10.0, y, 100.0, y + 20.0], &kind, Some(name)).unwrap();
        let obj = field(&fields(&doc), name).obj;
        doc.update_dict(obj, |d| d.set(b"Opt".to_vec(), Object::Array(vec![pair("ca", "fr"), pair("fr", "France")]))).unwrap();
        objs.push(obj);
    }
    set_field_script(&mut doc, "calculated", "calculate", Some("fr")).unwrap();
    recalculate_with(&mut doc, &mut Pick).unwrap();
    set_value(&mut doc, "chosen", &FieldValue::Choice(vec!["fr".into()])).unwrap();
    for obj in objs {
        let dict = doc.get(obj).as_dict().cloned().unwrap();
        assert_eq!(dict.get(b"V").cloned(), Some(Object::String(PdfString::text("fr"))));
        assert_eq!(dict.get(b"I").cloned(), Some(Object::Array(vec![Object::Int(1)])));
    }
}

#[test]
fn validation_script_colour_is_used_when_the_field_redraws() {
    struct TestScripts;
    impl Scripts for TestScripts {
        fn run(&mut self, _event: FieldEvent, _script: &str, _target: &Field, value: &str, _fields: &[Field], _doc: &Document) -> ScriptResult {
            ScriptResult {
                rc: true,
                value: value.into(),
                value_set: false,
                changes: vec![FieldChange {
                    name: "name".into(),
                    text_color: Some(vec!["RGB".into(), "1".into(), "0".into(), "0".into()]),
                    ..Default::default()
                }],
                message: None,
            }
        }
    }

    let mut doc = fixture();
    set_field_script(&mut doc, "name", "validate", Some("set_red")).unwrap();
    set_value_with(&mut doc, "name", &FieldValue::Text("Grace".into()), &mut TestScripts).unwrap();

    let all = fields(&doc);
    let f = field(&all, "name");
    assert!(f.da.contains("1 0 0 rg"));
    assert!(ap(&doc, &f.widgets[0]).contains("1 0 0 rg"), "redraw uses the Validate script's updated appearance");
}

#[test]
fn calculation_script_colour_is_used_when_the_field_redraws() {
    struct TestScripts;
    impl Scripts for TestScripts {
        fn run(&mut self, _event: FieldEvent, _script: &str, _target: &Field, _value: &str, _fields: &[Field], _doc: &Document) -> ScriptResult {
            ScriptResult {
                rc: true,
                value: "Grace".into(),
                value_set: true,
                changes: vec![FieldChange {
                    name: "name".into(),
                    text_color: Some(vec!["RGB".into(), "1".into(), "0".into(), "0".into()]),
                    ..Default::default()
                }],
                message: None,
            }
        }
    }

    let mut doc = fixture();
    set_field_script(&mut doc, "name", "calculate", Some("set_red")).unwrap();
    recalculate_with(&mut doc, &mut TestScripts).unwrap();

    let all = fields(&doc);
    let f = field(&all, "name");
    assert_eq!(f.value, ["Grace"]);
    assert!(f.da.contains("1 0 0 rg"));
    assert!(ap(&doc, &f.widgets[0]).contains("1 0 0 rg"), "redraw uses the Calculate script's updated appearance");
}

#[test]
fn partial_appearance_keeps_custom_default_appearance_and_font_resources() {
    let mut doc = fixture();
    let obj = field(&fields(&doc), "name").obj;
    let af = doc.get(doc.root().unwrap()).as_dict().unwrap().reference(b"AcroForm").unwrap();
    let mut dr = doc.get(af).as_dict().unwrap().get(b"DR").map(|v| doc.resolve(v)).unwrap().as_dict().cloned().unwrap();
    let mut fonts = dr.get(b"Font").map(|v| doc.resolve(v)).unwrap().as_dict().cloned().unwrap();
    let resource = fonts.get(b"Helv").cloned().unwrap();
    fonts.set(b"ProjectFont".to_vec(), resource.clone());
    dr.set(b"Font".to_vec(), Object::Dict(fonts));
    doc.update_dict(af, |d| d.set(b"DR".to_vec(), Object::Dict(dr))).unwrap();
    let da = "/ProjectFont 13 Tf 0.15 g 2 Tc";
    doc.update_dict(obj, |d| d.set(b"DA".to_vec(), pdfcraft_cos::PdfString::literal(da.as_bytes().to_vec()))).unwrap();

    let patch = LookPatch { border: Some(Some([1.0, 0.0, 0.0])), width: Some(3.0), ..Default::default() };
    set_props(&mut doc, "name", &FieldProps { appearance: Some(patch), ..Default::default() }).unwrap();
    let f = field(&fields(&doc), "name").clone();
    assert_eq!(f.da, da, "a border edit must not replace the custom font or colour space");
    assert_eq!(f.value, ["Ada"]);
    assert_eq!(look(&doc, &f).fill, Some([1.0, 1.0, 0.9]));

    set_props(&mut doc, "name", &FieldProps { font_size: Some(18.0), ..Default::default() }).unwrap();
    let f = field(&fields(&doc), "name").clone();
    // The size is rewritten in place: other operators survive and the string doesn't grow.
    assert_eq!(f.da, "/ProjectFont 18 Tf 0.15 g 2 Tc", "other default-appearance operators survive");
    assert_eq!(appearance::parse_da(&f.da).font, "ProjectFont");
    assert_eq!(appearance::parse_da(&f.da).size, 18.0);

    set_props(
        &mut doc,
        "name",
        &FieldProps { appearance: Some(LookPatch { text: Some([0.0, 0.0, 1.0]), ..Default::default() }), ..Default::default() },
    )
    .unwrap();
    let doc = reopen(&doc);
    let f = field(&fields(&doc), "name").clone();
    assert_eq!(f.da, "/ProjectFont 18 Tf 0 0 1 rg 2 Tc", "the colour is replaced where it was");
    assert_eq!(appearance::parse_da(&f.da).font, "ProjectFont");
    assert_eq!(appearance::parse_da(&f.da).color, "0 0 1 rg");
    let dr = doc.get(af).as_dict().unwrap().get(b"DR").map(|v| doc.resolve(v)).unwrap();
    let fonts = dr.as_dict().unwrap().get(b"Font").map(|v| doc.resolve(v)).unwrap();
    assert_eq!(fonts.as_dict().unwrap().get(b"ProjectFont"), Some(&resource));
}

#[test]
fn repeated_partial_appearance_edits_keep_the_default_appearance_one_operator_each() {
    let mut doc = fixture();
    for size in [9.0, 11.0, 14.0, 250.0, 400.0] {
        let props = FieldProps {
            appearance: Some(LookPatch { text: Some([0.0, 0.5, 0.0]), ..Default::default() }),
            font_size: Some(size),
            ..Default::default()
        };
        set_props(&mut doc, "name", &props).unwrap();
    }
    let da = field(&fields(&doc), "name").da.clone();
    assert_eq!(da.matches("Tf").count(), 1, "{da}");
    assert_eq!(da.matches(" rg").count() + da.matches(" g").count(), 1, "{da}");
    // Sizes up to the 300 points `parse_da` reads are kept, not cut to 100.
    assert_eq!(appearance::parse_da(&da).size, 300.0, "{da}");
}

#[test]
fn a_font_only_edit_leaves_the_widget_and_a_shared_indirect_border_untouched() {
    let mut doc = fixture();
    let widgets = field(&fields(&doc), "size").widgets.clone();
    let mut mk = pdfcraft_cos::Dict::new();
    mk.set(b"BC".to_vec(), Object::Array(vec![0.into(), 0.into(), 1.into()]));
    let shared = doc.add(Object::Dict(mk));
    for w in &widgets {
        doc.update_dict(w.obj, |d| d.set(b"MK".to_vec(), Object::Ref(shared))).unwrap();
    }
    let border = |doc: &Document| -> Vec<_> {
        widgets.iter().map(|w| doc.get(w.obj).as_dict().map(|d| (d.get(b"MK").cloned(), d.get(b"BS").cloned()))).collect()
    };
    let before = border(&doc);
    set_props(&mut doc, "size", &FieldProps { font_size: Some(12.0), ..Default::default() }).unwrap();
    assert_eq!(border(&doc), before, "a size-only edit leaves each widget's /MK and /BS alone");
    // A border edit updates the shared /MK where it lives instead of copying it into each widget.
    let patch = LookPatch { border: Some(Some([1.0, 0.0, 0.0])), ..Default::default() };
    set_props(&mut doc, "size", &FieldProps { appearance: Some(patch), ..Default::default() }).unwrap();
    for w in &widgets {
        assert_eq!(doc.get(w.obj).as_dict().unwrap().get(b"MK"), Some(&Object::Ref(shared)), "the widget still points at the shared /MK");
    }
    let shared_mk = doc.get(shared).as_dict().cloned().unwrap();
    assert_eq!(shared_mk.get(b"BC"), Some(&Object::Array(vec![Object::Real(1.0), Object::Real(0.0), Object::Real(0.0)])));
}

#[test]
fn partial_appearance_preserves_each_widgets_indirect_colours_and_border_extensions() {
    let mut doc = fixture();
    let widgets = field(&fields(&doc), "size").widgets.clone();
    let mut refs = Vec::new();
    for (i, widget) in widgets.iter().enumerate() {
        let mut mk = pdfcraft_cos::Dict::new();
        mk.set(b"BG".to_vec(), Object::Array(vec![Object::Real(i as f64), 0.into(), 1.into()]));
        mk.set(b"BC".to_vec(), Object::Array(vec![0.into(), Object::Real(i as f64), 0.into()]));
        mk.set(b"CA".to_vec(), pdfcraft_cos::PdfString::text("l"));
        mk.set(b"R".to_vec(), Object::Int(90));
        mk.set(b"VendorKey".to_vec(), Object::Int(71));
        let mk_ref = doc.add(Object::Dict(mk));
        let mut bs = pdfcraft_cos::Dict::new();
        bs.set(b"S".to_vec(), Object::name("D"));
        bs.set(b"W".to_vec(), Object::Real(1.0));
        bs.set(b"D".to_vec(), Object::Array(vec![4.into(), 2.into()]));
        bs.set(b"VendorKey".to_vec(), Object::Int(83));
        let bs_ref = doc.add(Object::Dict(bs));
        let da = if i == 0 { "/Helv 8 Tf 0.1 g" } else { "/Cour 19 Tf 0.3 g" };
        doc.update_dict(widget.obj, |d| {
            d.set(b"MK".to_vec(), Object::Ref(mk_ref));
            d.set(b"BS".to_vec(), Object::Ref(bs_ref));
            d.set(b"DA".to_vec(), pdfcraft_cos::PdfString::text(da));
        })
        .unwrap();
        refs.push(mk_ref);
    }
    let patch = LookPatch { width: Some(5.0), ..Default::default() };
    set_props(&mut doc, "size", &FieldProps { font_size: Some(16.0), appearance: Some(patch), ..Default::default() }).unwrap();
    for (i, widget) in widgets.iter().enumerate() {
        let wd = doc.get(widget.obj);
        let wd = wd.as_dict().unwrap();
        assert_eq!(wd.reference(b"MK"), Some(refs[i]), "untouched MK stays indirect");
        let bs = wd.get(b"BS").map(|v| doc.resolve(v)).unwrap();
        let bs = bs.as_dict().unwrap();
        assert_eq!(bs.get(b"W").and_then(Object::as_f64), Some(5.0));
        assert_eq!(bs.int(b"VendorKey"), Some(83));
        assert_eq!(bs.get(b"D").unwrap().as_array().unwrap().len(), 2);
        let da = wd.get(b"DA").map(|v| doc.resolve(v)).unwrap().as_string().unwrap().to_text();
        let parsed = appearance::parse_da(&da);
        assert_eq!(parsed.font, if i == 0 { "Helv" } else { "Cour" });
        assert_eq!(parsed.color, if i == 0 { "0.1 g" } else { "0.3 g" });
        assert_eq!(parsed.size, 16.0);
    }
    set_props(&mut doc, "size", &FieldProps { appearance: Some(LookPatch { fill: Some(None), ..Default::default() }), ..Default::default() })
        .unwrap();
    let doc = reopen(&doc);
    for widget in &widgets {
        let mk = doc.get(widget.obj).as_dict().unwrap().get(b"MK").map(|v| doc.resolve(v)).unwrap();
        let mk = mk.as_dict().unwrap();
        assert!(!mk.contains(b"BG"));
        assert!(mk.contains(b"BC") && mk.contains(b"CA"));
        assert_eq!(mk.int(b"R"), Some(90));
        assert_eq!(mk.int(b"VendorKey"), Some(71));
    }
}

/// A whole look sets the colours of an indirect /MK and keeps its mark, rotation and unknown
/// entries (#1322), as it already did for a direct one.
#[test]
fn a_whole_look_keeps_the_rest_of_an_indirect_mk() {
    let mut doc = fixture();
    let widget = field(&fields(&doc), "agree").widgets[0].obj;
    let mut mk = pdfcraft_cos::Dict::new();
    mk.set(b"CA".to_vec(), pdfcraft_cos::PdfString::text("8"));
    mk.set(b"R".to_vec(), Object::Int(90));
    mk.set(b"VendorKey".to_vec(), Object::Int(71));
    let mk_ref = doc.add(Object::Dict(mk));
    doc.update_dict(widget, |d| d.set(b"MK".to_vec(), Object::Ref(mk_ref))).unwrap();
    let new = Look {
        border: Some([1.0, 0.0, 0.0]),
        fill: Some([1.0, 1.0, 0.8]),
        width: 2.0,
        style: BorderStyle::Solid,
        text: [0.0; 3],
        font: FieldFont::Helvetica,
    };
    set_props(&mut doc, "agree", &FieldProps { look: Some(new), ..FieldProps::default() }).unwrap();
    let doc = reopen(&doc);
    let f = field(&fields(&doc), "agree").clone();
    assert_eq!((check_style(&doc, &f), f.widgets[0].rotation), (CheckStyle::Cross, 90));
    let mk = doc.get(widget).as_dict().unwrap().get(b"MK").map(|v| doc.resolve(v)).unwrap();
    let mk = mk.as_dict().unwrap();
    assert_eq!(mk.int(b"VendorKey"), Some(71));
    assert_eq!(look(&doc, &f).border, Some([1.0, 0.0, 0.0]));
    assert_eq!(look(&doc, &f).fill, Some([1.0, 1.0, 0.8]));
}

#[test]
fn invalid_appearance_patches_are_refused_before_anything_is_written() {
    let mut doc = fixture();
    let before = write_incremental(&doc, &SaveOptions::default()).unwrap();
    for size in [f64::NAN, f64::INFINITY, -1.0] {
        assert!(
            set_props(&mut doc, "name", &FieldProps { font_size: Some(size), tooltip: Some("Not applied".into()), ..Default::default() }).is_err()
        );
        assert_eq!(write_incremental(&doc, &SaveOptions::default()).unwrap(), before);
    }
    for patch in [
        LookPatch { width: Some(f64::NAN), ..Default::default() },
        LookPatch { width: Some(-1.0), ..Default::default() },
        LookPatch { fill: Some(Some([f64::INFINITY, 0.0, 0.0])), ..Default::default() },
        LookPatch { text: Some([1.1, 0.0, 0.0]), ..Default::default() },
    ] {
        assert!(
            set_props(&mut doc, "name", &FieldProps { appearance: Some(patch), tooltip: Some("Not applied".into()), ..Default::default() }).is_err()
        );
        assert_eq!(write_incremental(&doc, &SaveOptions::default()).unwrap(), before);
    }
    let props = FieldProps {
        appearance: Some(LookPatch { width: Some(2.0), ..Default::default() }),
        look: Some(look(&doc, &field(&fields(&doc), "name").clone())),
        ..Default::default()
    };
    assert!(set_props(&mut doc, "name", &props).is_err());
    assert_eq!(write_incremental(&doc, &SaveOptions::default()).unwrap(), before);
}

#[test]
fn page_shapes_preserves_closed_path_rectangle_height() {
    let shapes = |content: &[u8]| {
        let mut doc = fixture();
        let page = pdfcraft_model::pages(&doc)[0].obj;
        let stream = doc.add(Object::Stream(pdfcraft_cos::Stream::flate(Default::default(), content)));
        doc.update_dict(page, |d| d.set(b"Contents".to_vec(), Object::Ref(stream))).unwrap();
        crate::detect::page_shapes(&doc, 0)
    };
    let shorthand = shapes(b"50 100 120 40 re S");
    let outlined = shapes(b"50 100 m 170 100 l 170 140 l 50 140 l h S");
    assert_eq!(outlined, shorthand, "equivalent rectangle encodings must have equal detection geometry");
    let fields = crate::detect::detect(&[], &outlined, &[], &[]);
    assert_eq!(fields.len(), 1);
    assert_eq!(fields[0].rect, [51.0, 101.0, 169.0, 139.0]);
}

fn detection_test_shapes(content: &[u8]) -> crate::detect::Shapes {
    let mut doc = fixture();
    let page = pdfcraft_model::pages(&doc)[0].obj;
    let stream = doc.add(Object::Stream(pdfcraft_cos::Stream::flate(Default::default(), content)));
    doc.update_dict(page, |d| d.set(b"Contents".to_vec(), Object::Ref(stream))).unwrap();
    crate::detect::page_shapes(&doc, 0)
}

#[test]
fn page_shapes_accepts_rectangle_closure_and_paint_variants() {
    for end in ["h S", "s", "50 100 l S", "f", "F", "f*", "B", "B*", "b", "b*"] {
        let content = format!("50 100 m 170 100 l 170 140 l 50 140 l {end}");
        let shapes = detection_test_shapes(content.as_bytes());
        assert_eq!(shapes.boxes, [[50.0, 100.0, 170.0, 140.0]], "{end}");
        assert!(shapes.rules.is_empty(), "rectangle edges must not become extra fields: {end}");
    }
}

/// #2942: a cell drawn with a point in the middle of each vertical side (the French 2042 form's
/// letter cells), or on every side, is the rectangle it looks like. A point that turns back
/// along a side is not on the way between its neighbours, so such a path is still not a box.
#[test]
fn page_shapes_reads_rectangles_with_points_along_their_sides() {
    for content in [
        "100 100 m 111.1 100 l 111.1 107.35 l 111.1 114.7 l 100 114.7 l 100 107.35 l h f",
        "100 100 m 105 100 l 111.1 100 l 111.1 107.35 l 111.1 114.7 l 105 114.7 l 100 114.7 l 100 107.35 l h S",
        "100 107.35 m 100 100 l 111.1 100 l 111.1 114.7 l 100 114.7 l h f",
    ] {
        let shapes = detection_test_shapes(content.as_bytes());
        assert_eq!(shapes.boxes, [[100.0, 100.0, 111.1, 114.7]], "{content}");
    }
    for content in [
        // Out past the corner and back: a spike, not a side.
        "100 100 m 130 100 l 111.1 100 l 111.1 114.7 l 100 114.7 l h S",
        // A sixth point off the sides.
        "100 100 m 111.1 100 l 115 107 l 111.1 114.7 l 100 114.7 l 100 107.35 l h S",
    ] {
        assert!(detection_test_shapes(content.as_bytes()).boxes.is_empty(), "{content}");
    }
}

#[test]
fn page_shapes_rejects_open_diagonal_curved_and_complex_rectangles() {
    for content in [
        "50 100 m 170 100 l 170 140 l 50 140 l S",
        "50 100 m 170 110 l 170 150 l 50 140 l h S",
        "50 100 m 170 100 l 170 140 l 100 150 80 150 50 140 c h S",
        "50 100 m 170 100 l 170 140 l h 50 140 l f",
        "50 100 m 170 100 l 50 100 l 50 140 l h S",
    ] {
        assert!(detection_test_shapes(content.as_bytes()).boxes.is_empty(), "{content}");
    }
}

#[test]
fn page_shapes_preserves_multiple_subpaths_and_discards_unpainted_paths() {
    let shapes = detection_test_shapes(b"50 100 120 40 re 200 100 m 320 100 l 320 140 l 200 140 l h 50 400 m 170 400 l S");
    assert_eq!(shapes.boxes, [[50.0, 100.0, 170.0, 140.0], [200.0, 100.0, 320.0, 140.0]]);
    assert_eq!(shapes.rules, [[50.0, 400.0, 170.0, 400.0]]);
    assert_eq!(detection_test_shapes(b"50 100 m 170 100 l 170 140 l 50 140 l h W n"), crate::detect::Shapes::default());
    let continued = detection_test_shapes(b"50 100 120 40 re 170 100 l 170 140 l 50 140 l h S");
    assert_eq!(continued.boxes, [[50.0, 100.0, 170.0, 140.0]], "continuing re must not invent a second box");
}

#[test]
fn page_shapes_transforms_path_rectangles_and_preserves_rules() {
    let scaled = detection_test_shapes(b"q 2 0 0 2 0 0 cm 50 100 m 170 100 l 170 140 l 50 140 l h S Q 10 20 m 100 20 l S");
    assert_eq!(scaled.boxes, [[100.0, 200.0, 340.0, 280.0]]);
    assert_eq!(scaled.rules, [[10.0, 20.0, 100.0, 20.0]]);
    let rotated = detection_test_shapes(b"0 1 -1 0 300 0 cm 50 100 m 170 100 l 170 140 l 50 140 l h S");
    assert_eq!(rotated.boxes, [[160.0, 50.0, 200.0, 170.0]]);
}

#[test]
fn page_shapes_closes_only_last_stroked_subpath_but_all_filled_subpaths() {
    let paths = "50 100 m 170 100 l 170 140 l 50 140 l 200 100 m 320 100 l 320 140 l 200 140 l";
    let stroked = detection_test_shapes(format!("{paths} s").as_bytes());
    assert_eq!(stroked.boxes, [[200.0, 100.0, 320.0, 140.0]]);
    assert_eq!(stroked.rules, [[50.0, 100.0, 170.0, 100.0], [50.0, 140.0, 170.0, 140.0]]);
    let filled = detection_test_shapes(format!("{paths} f").as_bytes());
    assert_eq!(filled.boxes, [[50.0, 100.0, 170.0, 140.0], [200.0, 100.0, 320.0, 140.0]]);
    assert!(filled.rules.is_empty());
}

#[test]
fn zero_max_len_is_unlimited_and_overrides_inherited_limit() {
    let mut doc = fixture();
    let city = fields(&doc).into_iter().find(|f| f.name == "address.city").unwrap();
    let parent = doc.get(city.obj).as_dict().unwrap().get(b"Parent").unwrap().as_ref().unwrap();
    doc.update_dict(parent, |d| d.set(b"MaxLen".to_vec(), Object::Int(3))).unwrap();
    assert_eq!(fields(&doc).into_iter().find(|f| f.name == "address.city").unwrap().max_len, Some(3));
    doc.update_dict(city.obj, |d| d.set(b"MaxLen".to_vec(), Object::Int(0))).unwrap();
    assert_eq!(fields(&doc).into_iter().find(|f| f.name == "address.city").unwrap().max_len, None);
    set_value(&mut doc, "address.city", &FieldValue::Text("Absalom".into())).unwrap();
    let again = reopen(&doc);
    assert_eq!(field(&fields(&again), "address.city").value, ["Absalom"]);
    assert_eq!(again.get(city.obj).as_dict().unwrap().int(b"MaxLen"), Some(0), "preserve the original entry");
    assert!(set_value(&mut doc, "zip", &FieldValue::Text("123456".into())).is_err(), "positive limits still apply");
}

#[test]
fn auto_text_size_fits_single_and_multiline_text() {
    use crate::appearance::auto_text_size;
    use pdfcraft_fonts::{helvetica_width, wrap_with};
    let long = "Weekly progress and diligence: CoBank refi, IL and Redwood Falls";
    // Single line: the height's size for short text, shrunk to the width for long text.
    assert_eq!(auto_text_size("Hi", 94.0, 8.0, false, helvetica_width), 8.0 / 1.15);
    let s = auto_text_size(long, 194.0, 8.0, false, helvetica_width);
    assert!(s > 4.0 && s < 8.0 / 1.15 && helvetica_width(long, s) <= 194.0 + 1e-9, "{s}");
    // A tall single-line box gets text as tall as it allows (Acrobat has no 12 pt cap there),
    // bounded by the largest page; never under 4 pt.
    assert_eq!(auto_text_size("Hi", 500.0, 24.0, false, helvetica_width), 24.0 / 1.15);
    assert_eq!(auto_text_size("", 500.0, 1e300, false, helvetica_width), crate::appearance::MAX_AUTO_HEIGHT / 1.15);
    let s = auto_text_size("Hi", 500.0, 500.0, false, helvetica_width);
    assert!(s > 12.0 && helvetica_width("Hi", s) <= 500.0 + 1e-9, "{s}");
    assert_eq!(auto_text_size(&long.repeat(20), 20.0, 8.0, false, helvetica_width), 4.0);
    // Multiline: the largest size whose wrapped lines fit the height.
    let m = auto_text_size(long, 114.0, 44.0, true, helvetica_width);
    assert!(wrap_with(long, m, 114.0, helvetica_width).len() as f64 * m * 1.15 <= 44.0, "{m}");
    assert!(wrap_with(long, m + 0.5, 114.0, helvetica_width).len() as f64 * (m + 0.5) * 1.15 > 44.0, "{m} is the largest that fits");
    // Hostile boxes and measurements don't panic or return nonsense.
    for (w, h) in [(f64::NAN, 10.0), (10.0, f64::INFINITY), (-5.0, -5.0), (0.0, 0.0)] {
        for multiline in [false, true] {
            let s = auto_text_size(long, w, h, multiline, helvetica_width);
            assert!((4.0..=12.0).contains(&s), "{w}×{h}: {s}");
        }
    }
    assert_eq!(auto_text_size(long, 50.0, 10.0, false, |_, _| f64::NAN), 10.0 / 1.15);
}

#[test]
fn document_scripts_read_each_name_tree_node_once() {
    // The root lists itself and the leaf twice each.
    let doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /Names << /JavaScript 3 0 R >> >>".into(),
        "<< /Type /Pages /Kids [] /Count 0 >>".into(),
        "<< /Kids [3 0 R 4 0 R 3 0 R 4 0 R] >>".into(),
        "<< /Names [(init) 5 0 R] >>".into(),
        "<< /S /JavaScript /JS (var ready = true;) >>".into(),
    ]);
    assert_eq!(document_scripts_named(&doc), [("init".to_string(), "var ready = true;".to_string())]);
}

#[test]
fn detection_names_check_boxes_from_the_nearer_neighbouring_label() {
    use crate::detect::*;
    let w = |t: &str, x0: f64, y0: f64, x1: f64| Word { text: t.into(), rect: [x0, y0, x1, y0 + 10.0] };
    let names_of = |words: &[Word], boxes: &[[f64; 4]]| -> Vec<String> {
        detect(words, &Shapes { boxes: boxes.to_vec(), rules: Vec::new(), ..Default::default() }, &[], &[])
            .into_iter()
            .map(|c| {
                assert_eq!(c.kind, Kind::CheckBox);
                c.name
            })
            .collect()
    };

    // #2943: "Monsieur [box]   Madame [box]" — each label ends ~4-5 pt before its box, while
    // the next label begins 23 pt after the first box. Drawing order does not change the names.
    let french_words = [w("Monsieur", 100.0, 532.0, 141.0), w("Madame", 180.0, 532.0, 218.0)];
    let french_boxes = [[146.0, 532.0, 157.0, 542.0], [222.0, 532.0, 233.0, 542.0]];
    assert_eq!(names_of(&french_words, &french_boxes), ["Monsieur", "Madame"]);
    assert_eq!(names_of(&french_words, &[french_boxes[1], french_boxes[0]]), ["Monsieur", "Madame"]);

    // Two filers on the same form ("Monsieur [ ] Madame [ ]" repeated) number the second pair.
    let two_filers_words =
        [w("Monsieur", 100.0, 532.0, 141.0), w("Madame", 180.0, 532.0, 218.0), w("Monsieur", 320.0, 532.0, 361.0), w("Madame", 400.0, 532.0, 438.0)];
    let two_filers_boxes = [[146.0, 532.0, 157.0, 542.0], [222.0, 532.0, 233.0, 542.0], [366.0, 532.0, 377.0, 542.0], [442.0, 532.0, 453.0, 542.0]];
    assert_eq!(names_of(&two_filers_words, &two_filers_boxes), ["Monsieur", "Madame", "Monsieur2", "Madame2"]);

    // Even with equal 5 pt gaps ("Label [ ] Label [ ]" vs "[ ] Label [ ] Label"), each box pairs
    // with its own neighbour rather than leaving an outer box or label orphaned.
    let tight_left_words = [w("Monsieur", 100.0, 400.0, 140.0), w("Madame", 160.0, 400.0, 200.0)];
    let tight_left_boxes = [[145.0, 400.0, 155.0, 410.0], [205.0, 400.0, 215.0, 410.0]];
    assert_eq!(names_of(&tight_left_words, &tight_left_boxes), ["Monsieur", "Madame"]);

    let tight_right_words = [w("Monsieur", 115.0, 400.0, 155.0), w("Madame", 175.0, 400.0, 215.0)];
    let tight_right_boxes = [[100.0, 400.0, 110.0, 410.0], [160.0, 400.0, 170.0, 410.0]];
    assert_eq!(names_of(&tight_right_words, &tight_right_boxes), ["Monsieur", "Madame"]);

    // An unlabelled box does not steal a label that sits closer to the adjacent box.
    assert_eq!(names_of(&[w("Madame", 180.0, 532.0, 218.0)], &french_boxes), ["Check Box1", "Madame"]);
    assert_eq!(
        names_of(&[w("Monsieur", 115.0, 400.0, 155.0)], &[[100.0, 400.0, 110.0, 410.0], [178.0, 400.0, 188.0, 410.0]]),
        ["Monsieur", "Check Box1"]
    );

    // Deliberate ambiguity: "[ ] 4pt Yes 3pt [ ] No" gives Yes to the closer box.
    assert_eq!(
        names_of(&[w("Yes", 114.0, 400.0, 134.0), w("No", 151.0, 400.0, 166.0)], &[[100.0, 400.0, 110.0, 410.0], [137.0, 400.0, 147.0, 410.0]]),
        ["Check Box1", "Yes"]
    );

    // A row heading ending with a colon ("Status: [ ] Single [ ] Married" or French
    // "Civilité : Monsieur [ ] Madame [ ]") does not beat or merge into the option label,
    // while a standalone "Married: [ ]" or "Date of birth : [ ]" still uses its prompt.
    let prompt_words = [w("Status:", 50.0, 300.0, 96.0), w("Single", 115.0, 300.0, 145.0), w("Married", 185.0, 300.0, 225.0)];
    let prompt_boxes = [[100.0, 300.0, 110.0, 310.0], [170.0, 300.0, 180.0, 310.0]];
    assert_eq!(names_of(&prompt_words, &prompt_boxes), ["Single", "Married"]);
    let civilite_words =
        [w("Civilité", 30.0, 532.0, 72.0), w(":", 75.0, 532.0, 78.0), w("Monsieur", 100.0, 532.0, 141.0), w("Madame", 180.0, 532.0, 218.0)];
    assert_eq!(names_of(&civilite_words, &french_boxes), ["Monsieur", "Madame"]);
    assert_eq!(names_of(&[w("Married:", 50.0, 300.0, 95.0)], &[[100.0, 300.0, 110.0, 310.0]]), ["Married"]);
    assert_eq!(
        names_of(
            &[w("Date", 30.0, 300.0, 52.0), w("of", 55.0, 300.0, 65.0), w("birth", 68.0, 300.0, 90.0), w(":", 92.0, 300.0, 95.0)],
            &[[100.0, 300.0, 110.0, 310.0]]
        ),
        ["Date of birth"]
    );

    // "[ ] Oui   Non [ ]" with an 18 pt gap between "Oui" and "Non" splits the two labels
    // between their respective boxes instead of merging "Oui Non".
    let mixed_words = [w("Oui", 115.0, 300.0, 135.0), w("Non", 153.0, 300.0, 175.0)];
    let mixed_boxes = [[100.0, 300.0, 110.0, 310.0], [180.0, 300.0, 190.0, 310.0]];
    assert_eq!(names_of(&mixed_words, &mixed_boxes), ["Oui", "Non"]);

    // An existing check-box widget still claims its own label so a neighbouring unlabelled box
    // does not steal it.
    let existing = [[100.0, 400.0, 110.0, 410.0]];
    let remaining = detect(
        &[w("Monsieur", 115.0, 400.0, 155.0)],
        &Shapes { boxes: vec![[178.0, 400.0, 188.0, 410.0]], rules: Vec::new(), ..Default::default() },
        &existing,
        &[],
    );
    assert_eq!(remaining.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Check Box1"]);

    // A stray punctuation token right after the first box does not pull the next box's label in.
    assert_eq!(names_of(&[w(".", 158.0, 532.0, 160.0), w("Madame", 180.0, 532.0, 218.0)], &french_boxes), ["Check Box1", "Madame"]);
}

/// A hostile vector page can contain arbitrarily many small squares; detection must not run
/// pairwise comb/overlap/neighbor work on all of them, nor cubic default-name lookup.
#[test]
fn detection_bounds_many_small_squares_before_pairwise_work() {
    use crate::detect::*;
    let boxes = (0..MAX_DETECTION_BOXES * 50)
        .map(|i| {
            let x = (i % 100) as f64 * 30.0;
            let y = (i / 100) as f64 * 30.0;
            [x, y, x + 10.0, y + 10.0]
        })
        .collect();
    let shapes = Shapes { boxes, rules: Vec::new(), ..Default::default() };
    let found = detect(&[], &shapes, &[], &["Check Box1".into(), "Check Box3".into()]);
    assert_eq!(found.len(), MAX_DETECTION_BOXES);
    assert!(found.iter().all(|c| c.kind == Kind::CheckBox));
    assert_eq!(found.first().unwrap().name, "Check Box2");
    assert_eq!(found.get(1).unwrap().name, "Check Box4");
    assert_eq!(found.last().unwrap().name, format!("Check Box{}", MAX_DETECTION_BOXES + 2));
    assert_eq!(found.iter().map(|c| &c.name).collect::<std::collections::HashSet<_>>().len(), found.len());
    let prefix = Shapes { boxes: shapes.boxes.iter().take(MAX_DETECTION_BOXES).copied().collect(), rules: Vec::new(), ..Default::default() };
    assert_eq!(found, detect(&[], &prefix, &[], &["Check Box1".into(), "Check Box3".into()]));
}

#[test]
fn detection_box_budget_counts_rejected_inputs_and_keeps_existing_exclusions() {
    use crate::detect::*;
    let first = [0.0, 0.0, 10.0, 10.0];
    let last = [30.0, 0.0, 40.0, 10.0];
    // The final input at the limit is included; the next is not, even if earlier inputs are
    // duplicates. A later input higher on the page stays outside the budget despite reading first.
    let mut boxes = vec![first; MAX_DETECTION_BOXES - 1];
    boxes.push(last);
    boxes.push([60.0, 30.0, 70.0, 40.0]);
    let shapes = Shapes { boxes, rules: Vec::new(), ..Default::default() };
    assert_eq!(detect(&[], &shapes, &[], &[]).iter().map(|c| c.rect).collect::<Vec<_>>(), [first, last]);
    let mut existing = vec![[90.0, 0.0, 100.0, 10.0]; MAX_DETECTION_BOXES];
    existing.push(last);
    assert_eq!(detect(&[], &shapes, &existing, &[]).iter().map(|c| c.rect).collect::<Vec<_>>(), [first]);
}

#[test]
fn name_tree_nodes_sharing_one_long_kids_array_queue_it_a_bounded_number_of_times() {
    // 10,000 nodes share one /Kids array of 210,001 entries: the leaf, every node, and the leaf
    // 200,000 times more. Queuing that array once per node would hold two billion entries.
    let dict = |entries: Vec<(&[u8], Object)>| -> Object { Object::Dict(entries.into_iter().map(|(k, v)| (k.to_vec(), v)).collect()) };
    let mut doc = Document::new_empty();
    let action = doc.add(dict(vec![
        (b"S", Object::Name(b"JavaScript".to_vec())),
        (b"JS", Object::String(pdfcraft_cos::PdfString::literal("var ready = true;"))),
    ]));
    let leaf = doc.add(dict(vec![(b"Names", Object::Array(vec![Object::String(pdfcraft_cos::PdfString::literal("init")), Object::Ref(action)]))]));
    let kids = doc.add(Object::Null);
    let nodes: Vec<Object> = (0..10_000).map(|_| Object::Ref(doc.add(dict(vec![(b"Kids", Object::Ref(kids))])))).collect();
    let mut shared = vec![Object::Ref(leaf); 200_000];
    shared.extend(nodes);
    shared.push(Object::Ref(leaf));
    doc.set(kids, Object::Array(shared));
    let catalog = doc.add(dict(vec![
        (b"Type", Object::Name(b"Catalog".to_vec())),
        (b"Names", dict(vec![(b"JavaScript", dict(vec![(b"Kids", Object::Ref(kids))]))])),
    ]));
    doc.trailer_mut().set(b"Root".to_vec(), Object::Ref(catalog));
    assert_eq!(document_scripts_named(&doc), [("init".to_string(), "var ready = true;".to_string())]);
}

#[test]
fn a_direct_object_in_a_shared_kids_array_is_not_copied_for_every_node() {
    // 1,000 nodes share one /Kids array that also holds a direct dictionary with a 2 MiB
    // string. Queued with every node's kids, it would be copied 1,000 times (2 GiB) while the
    // entry count stayed under its limit. Kids are references, so it is skipped.
    let dict = |entries: Vec<(&[u8], Object)>| -> Object { Object::Dict(entries.into_iter().map(|(k, v)| (k.to_vec(), v)).collect()) };
    let mut doc = Document::new_empty();
    let action = doc.add(dict(vec![
        (b"S", Object::Name(b"JavaScript".to_vec())),
        (b"JS", Object::String(pdfcraft_cos::PdfString::literal("var ready = true;"))),
    ]));
    let leaf = doc.add(dict(vec![(b"Names", Object::Array(vec![Object::String(pdfcraft_cos::PdfString::literal("init")), Object::Ref(action)]))]));
    let kids = doc.add(Object::Null);
    let big = dict(vec![(b"Pad", Object::String(pdfcraft_cos::PdfString::literal("x".repeat(2 << 20))))]);
    let mut shared = vec![big];
    shared.extend((0..1_000).map(|_| Object::Ref(doc.add(dict(vec![(b"Kids", Object::Ref(kids))])))));
    shared.push(Object::Ref(leaf));
    doc.set(kids, Object::Array(shared));
    let catalog = doc.add(dict(vec![
        (b"Type", Object::Name(b"Catalog".to_vec())),
        (b"Names", dict(vec![(b"JavaScript", dict(vec![(b"Kids", Object::Ref(kids))]))])),
    ]));
    doc.trailer_mut().set(b"Root".to_vec(), Object::Ref(catalog));
    assert_eq!(document_scripts_named(&doc), [("init".to_string(), "var ready = true;".to_string())]);
}

#[test]
fn a_name_tree_node_listed_under_many_generations_is_read_once() {
    // `Document::get` finds a node by object number alone, so `4 0 R` and `4 1 R` are one node.
    // The root lists one under 10,000 generations: read for each, it would list its script
    // 10,000 times and use up the walk's 10,000 visits before the node listed after it.
    let kids: Vec<String> = (0..10_000).map(|g| format!("4 {g} R")).collect();
    let doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /Names << /JavaScript 3 0 R >> >>".into(),
        "<< /Type /Pages /Kids [] /Count 0 >>".into(),
        format!("<< /Kids [{} 5 0 R] >>", kids.join(" ")),
        "<< /Names [(a) 6 0 R] >>".into(),
        "<< /Names [(b) 6 0 R] >>".into(),
        "<< /S /JavaScript /JS (var ready = true;) >>".into(),
    ]);
    let scripts = document_scripts_named(&doc);
    assert_eq!(scripts.len(), 2, "{} scripts", scripts.len());
    let js = "var ready = true;".to_string();
    assert_eq!(scripts, [("a".to_string(), js.clone()), ("b".to_string(), js)]);
}

#[test]
fn name_tree_nodes_sharing_one_names_array_list_its_scripts_once() {
    // 9,999 nodes share one /Names array. Read for every node, its scripts would be listed 9,999
    // times: ten million scripts and 1.3 GB when it names 1,000.
    let nodes: Vec<String> = (0..9_999).map(|i| format!("{} 0 R", i + 6)).collect();
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /Names << /JavaScript 3 0 R >> >>".to_string(),
        "<< /Type /Pages /Kids [] /Count 0 >>".into(),
        format!("<< /Kids [{}] >>", nodes.join(" ")),
        "[(a) 5 0 R (b) 5 0 R]".into(),
        "<< /S /JavaScript /JS (var ready = true;) >>".into(),
    ];
    objs.extend(nodes.iter().map(|_| "<< /Names 4 0 R >>".to_string()));
    let doc = document(&objs);
    let scripts = document_scripts_named(&doc);
    assert_eq!(scripts.len(), 2, "{} scripts", scripts.len());
    let js = "var ready = true;".to_string();
    assert_eq!(scripts, [("a".to_string(), js.clone()), ("b".to_string(), js)]);
}

/// #3470: a form whose writer left the appearances to the viewer. Field A has an empty one,
/// B none, C its own (`(old C)`), D is a combo without one, E a check box with states, F a list
/// box without one, and G only a down appearance (`/D`, no `/N`).
fn left_to_the_viewer(need_appearances: bool) -> Document {
    let flag = if need_appearances { "/NeedAppearances true " } else { "" };
    document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 13 0 R 14 0 R] >>".into(),
        format!("<< /Fields [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 13 0 R 14 0 R] {flag}/DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>"),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (a) /V (Value A) /DA (/Helv 12 Tf 0 g) /Rect [50 700 350 720] /P 3 0 R /AP << /N 11 0 R >> >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (b) /V (Value B) /DA (/Helv 12 Tf 0 g) /Rect [50 650 350 670] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (c) /V (Value C) /DA (/Helv 12 Tf 0 g) /Rect [50 600 350 620] /P 3 0 R /AP << /N 12 0 R >> >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Ch /Ff 131072 /T (d) /Opt [(Red) (Blue)] /V (Blue) /DA (/Helv 12 Tf 0 g) /Rect [50 550 350 570] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (e) /V /Yes /AS /Yes /Rect [400 700 415 715] /P 3 0 R /AP << /N << /Yes 11 0 R /Off 11 0 R >> >> >>".into(),
        "<< /Length 4 >>\nstream\nq\nQ\nendstream".into(),
        "<< /Length 18 >>\nstream\nBT (old C) Tj ET\nendstream".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (f) /Opt [(Green) (Grey)] /V (Green) /DA (/Helv 12 Tf 0 g) /Rect [50 450 350 520] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (g) /V (Value G) /DA (/Helv 12 Tf 0 g) /Rect [50 400 350 420] /P 3 0 R /AP << /D 11 0 R >> >>".into(),
    ])
}

/// #3470: with `/NeedAppearances`, every text and choice widget of the display copy is drawn
/// from its value, its own appearance or not; buttons keep their states, and the document
/// itself is untouched.
#[test]
fn need_appearances_draws_every_text_and_choice_field_in_the_display_copy() {
    let doc = left_to_the_viewer(true);
    let copy = with_field_appearances(&doc).expect("fields to draw");
    let all = fields(&copy);
    for (name, value) in
        [("a", "(Value A) Tj"), ("b", "(Value B) Tj"), ("c", "(Value C) Tj"), ("d", "(Blue) Tj"), ("f", "(Green) Tj"), ("g", "(Value G) Tj")]
    {
        let shown = ap(&copy, &field(&all, name).widgets[0]);
        assert!(shown.contains(value), "{name}: {shown}");
    }
    let e = |d: &Document| d.get(field(&fields(d), "e").widgets[0].obj).as_dict().and_then(|w| w.get(b"AP").cloned());
    assert_eq!(e(&copy), e(&doc), "the check box keeps its states");
    let original = fields(&doc);
    assert_eq!(ap(&doc, &field(&original, "a").widgets[0]).trim_end(), "q\nQ", "the document keeps its own appearances");
    assert!(doc.get(field(&original, "b").widgets[0].obj).as_dict().is_some_and(|w| !w.contains(b"AP")));
}

/// #3470: without `/NeedAppearances`, only widgets with no normal appearance are drawn; an
/// appearance the file has, even an empty one, is the file's. A form with all of them needs no
/// copy.
#[test]
fn without_need_appearances_only_missing_appearances_are_drawn() {
    let doc = left_to_the_viewer(false);
    let copy = with_field_appearances(&doc).expect("b, d, f and g have none");
    let all = fields(&copy);
    assert_eq!(ap(&copy, &field(&all, "a").widgets[0]).trim_end(), "q\nQ");
    assert!(ap(&copy, &field(&all, "b").widgets[0]).contains("(Value B) Tj"));
    assert_eq!(ap(&copy, &field(&all, "c").widgets[0]).trim_end(), "BT (old C) Tj ET");
    assert!(ap(&copy, &field(&all, "d").widgets[0]).contains("(Blue) Tj"));
    assert!(ap(&copy, &field(&all, "f").widgets[0]).contains("(Green) Tj"));
    assert!(ap(&copy, &field(&all, "g").widgets[0]).contains("(Value G) Tj"), "a down appearance alone is no normal one");
    assert!(with_field_appearances(&copy).is_none(), "every widget has one now");
}

/// ISO 32000-2 12.5.5 and Table 170: a normal appearance is a stream or a subdictionary of
/// streams chosen by `/AS`. A form XObject's dictionary without its stream (`x`: object 6 says
/// it is one, but 7.5.7 keeps streams out of object streams, so a writer that packed it there
/// lost the data), a subdictionary with no `/AS` (`s`), or a state whose entry is no stream
/// (`u`, the push button `p`, the check box `k`) draws nothing, so these are drawn like widgets
/// without one: `x` with its `/MK /BC` border at its `/BS /W` of 3, given by reference. A
/// subdictionary whose `/AS` names a stream (`t`) is the file's own.
fn appearances_without_a_stream() -> Document {
    let widget = |n: &str, rest: &str| format!("<< /Type /Annot /Subtype /Widget /T ({n}) /F 4 /P 3 0 R {rest} >>");
    let tx = "/FT /Tx /V (v) /DA (/Helv 12 Tf 0 g)";
    document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [9 0 R 10 0 R 11 0 R 12 0 R 13 0 R 14 0 R] >>".into(),
        "<< /Fields [9 0 R 10 0 R 11 0 R 12 0 R 13 0 R 14 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /XObject /Subtype /Form /FormType 1 /BBox [0 0 106 14] >>".into(), // 6
        "<< /W 3 >>".into(),
        "<< /Length 18 >>\nstream\nBT (old T) Tj ET\nendstream".into(), // 8
        widget("x", &format!("{tx} /Rect [54 705 160 719] /MK << /BC [0 0 0] /BG [0.88 0.88 0.88] >> /BS 7 0 R /AP << /N 6 0 R >>")),
        widget("s", &format!("{tx} /Rect [54 680 160 694] /AP << /N << /On 8 0 R >> >>")), // 10
        widget("t", &format!("{tx} /Rect [54 655 160 669] /AS /On /AP << /N << /On 8 0 R >> >>")),
        widget("u", &format!("{tx} /Rect [54 630 160 644] /AS /On /AP << /N << /On 6 0 R >> >>")),
        widget("p", "/FT /Btn /Ff 65536 /DA (/Helv 12 Tf 0 g) /MK << /CA (Go) /BC [0 0 0] >> /Rect [54 600 160 620] /AP << /N 6 0 R >>"),
        widget(
            "k",
            "/FT /Btn /V /Yes /AS /Yes /DA (/ZaDb 0 Tf 0 g) /MK << /CA (4) /BC [0 0 0] >> /Rect [200 700 224 724] /AP << /N << /Yes 6 0 R /Off 8 0 R >> >>",
        ),
    ])
}

#[test]
fn normal_appearances_that_give_no_stream_are_drawn() {
    let doc = appearances_without_a_stream();
    let copy = with_field_appearances(&doc).expect("x, s, u, p and k draw nothing of their own");
    let all = fields(&copy);
    let x = ap(&copy, &field(&all, "x").widgets[0]);
    assert!(x.contains("0.88 0.88 0.88 rg\n0 0 106 14 re f") && x.contains("0 0 0 RG\n3 w\n1.5 1.5 103 11 re S"), "{x}");
    assert!(x.contains("(v) Tj"), "{x}");
    for name in ["s", "u"] {
        assert!(ap(&copy, &field(&all, name).widgets[0]).contains("(v) Tj"), "{name}");
    }
    assert!(ap(&copy, &field(&all, "p").widgets[0]).contains("(Go) Tj"));
    assert!(state_ap(&copy, &field(&all, "k").widgets[0], "Yes").contains("(4) Tj"));
    let t = |d: &Document| d.get(field(&fields(d), "t").widgets[0].obj).as_dict().and_then(|w| w.get(b"AP").cloned());
    assert_eq!(t(&copy), t(&doc), "a state with a stream is the file's own");
    assert!(with_field_appearances(&copy).is_none(), "every widget has a stream now");
}

/// #3470: refreshing the display copy redraws only the widgets whose inputs changed. Typing in
/// one field of a form that leaves every appearance to the viewer otherwise redrew all of them.
#[test]
fn the_field_appearance_cache_redraws_only_what_changed() {
    let mut doc = left_to_the_viewer(true);
    let mut cache = FieldAppearanceCache::default();
    with_field_appearances_cached(&doc, &mut cache).expect("fields to draw");
    let drawn = cache.builds();
    assert_eq!(drawn, 6, "a, b, c, d, f and g");
    with_field_appearances_cached(&doc, &mut cache).expect("fields to draw");
    assert_eq!((cache.builds(), cache.hits()), (drawn, drawn), "nothing changed, nothing redrawn");

    set_value(&mut doc, "b", &FieldValue::Text("Typed".into())).unwrap();
    let copy = with_field_appearances_cached(&doc, &mut cache).expect("fields to draw");
    assert_eq!(cache.builds(), drawn + 1, "only b is redrawn");
    assert!(ap(&copy, &field(&fields(&copy), "b").widgets[0]).contains("(Typed) Tj"), "and shows its new value");
    assert!(ap(&copy, &field(&fields(&copy), "a").widgets[0]).contains("(Value A) Tj"), "a reuses its drawing");
}

/// #3470: each kind of input a field's drawing depends on invalidates its cached appearance when
/// it changes, wherever it lives: the parent field's value, the form's `/DA`, an indirect `/MK`
/// and a `/DR` font. Field H is a parent with one kid widget; I is a plain field.
#[test]
fn the_field_appearance_cache_sees_every_input() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R] >>".into(),
        "<< /Fields [5 0 R 7 0 R] /NeedAppearances true /DA (/Helv 12 Tf 0 g) /DR << /Font << /Helv 8 0 R >> >> >>".into(),
        "<< /FT /Tx /T (h) /V (Kid value) /Kids [6 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /Rect [50 700 350 720] /P 3 0 R /MK 9 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (i) /V (Plain) /Rect [50 650 350 670] /P 3 0 R >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /BG [1 1 1] >>".into(),
    ]);
    let r = |n: u32| pdfcraft_cos::ObjRef::new(n, 0);
    let mut cache = FieldAppearanceCache::default();
    let mut redraw = |doc: &Document| {
        let before = cache.builds();
        let copy = with_field_appearances_cached(doc, &mut cache).expect("fields to draw");
        (cache.builds() - before, copy)
    };
    assert_eq!(redraw(&doc).0, 2);
    assert_eq!(redraw(&doc).0, 0, "unchanged");

    doc.update_dict(r(5), |d| d.set(b"V".to_vec(), Object::String(PdfString::text("New value")))).unwrap();
    let (n, copy) = redraw(&doc);
    assert_eq!(n, 1, "the parent's value: only its kid");
    assert!(ap(&copy, &field(&fields(&copy), "h").widgets[0]).contains("(New value) Tj"));

    doc.update_dict(r(9), |d| d.set(b"BG".to_vec(), Object::Array(vec![Object::Int(1), Object::Int(0), Object::Int(0)]))).unwrap();
    let (n, copy) = redraw(&doc);
    assert_eq!(n, 1, "the kid's indirect /MK");
    assert!(ap(&copy, &field(&fields(&copy), "h").widgets[0]).contains("1 0 0 rg"), "the new background");

    doc.update_dict(r(4), |d| d.set(b"DA".to_vec(), Object::String(PdfString::text("/Helv 9 Tf 0 g")))).unwrap();
    let (n, copy) = redraw(&doc);
    assert_eq!(n, 2, "the form's /DA: both fields");
    assert!(ap(&copy, &field(&fields(&copy), "i").widgets[0]).contains("/Helv 9 Tf"));

    doc.update_dict(r(8), |d| d.set(b"BaseFont".to_vec(), Object::Name(b"Courier".to_vec()))).unwrap();
    assert_eq!(redraw(&doc).0, 2, "a /DR font: both fields");
}

/// #3470: an indirect `/DR` and an indirect `/Font` inside it are inputs too, with a font written
/// directly into the `/Font` dictionary, and so is the form's `/DA` when it is an indirect string.
#[test]
fn the_field_appearance_cache_sees_indirect_resources() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R] >>".into(),
        "<< /Fields [5 0 R] /NeedAppearances true /DA 8 0 R /DR 6 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (i) /V (Plain) /Rect [50 650 350 670] /P 3 0 R >>".into(),
        "<< /Font 7 0 R >>".into(),
        "<< /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> >>".into(),
        "(/Helv 12 Tf 0 g)".into(),
    ]);
    let r = |n: u32| pdfcraft_cos::ObjRef::new(n, 0);
    let mut cache = FieldAppearanceCache::default();
    let mut redraw = |doc: &Document| {
        let before = cache.builds();
        with_field_appearances_cached(doc, &mut cache).expect("a field to draw");
        cache.builds() - before
    };
    assert_eq!(redraw(&doc), 1);
    assert_eq!(redraw(&doc), 0);
    let courier = || {
        let mut f = Dict::new();
        f.set(b"Type".to_vec(), Object::Name(b"Font".to_vec()));
        f.set(b"Subtype".to_vec(), Object::Name(b"Type1".to_vec()));
        f.set(b"BaseFont".to_vec(), Object::Name(b"Courier".to_vec()));
        Object::Dict(f)
    };
    doc.update_dict(r(7), |d| d.set(b"Helv".to_vec(), courier())).unwrap();
    assert_eq!(redraw(&doc), 1, "the indirect /Font dictionary");
    doc.update_dict(r(6), |d| {
        let mut fonts = Dict::new();
        fonts.set(b"Helv".to_vec(), courier());
        d.set(b"Font".to_vec(), Object::Dict(fonts));
    })
    .unwrap();
    assert_eq!(redraw(&doc), 1, "the indirect /DR");
    doc.set(r(8), Object::String(PdfString::text("/Helv 9 Tf 0 g")));
    assert_eq!(redraw(&doc), 1, "the form's indirect /DA");
}

#[test]
fn page_walk_skips_repeated_and_cyclic_kids_without_queueing_them() {
    let mut doc = fixture();
    let root = ObjRef { num: 2, generation: 0 };
    let page = ObjRef { num: 3, generation: 0 };
    // A cycle back to the root, then the page 128 times over.
    let mut kids = vec![Object::Ref(root)];
    kids.extend(std::iter::repeat_n(Object::Ref(page), 128));
    doc.update_dict(root, |d| d.set(b"Kids".to_vec(), Object::Array(kids))).unwrap();
    let mut walk = PageWalk::new(&doc, root);
    assert_eq!(walk.next(), Some(page));
    assert!(walk.pending.len() <= 2, "repeated kids retained {} pending entries", walk.pending.len());
    assert_eq!(walk.next(), None);
    assert_eq!(page_refs(&doc), [page]);
}

/// A Calculate script naming thousands of fields is merged with the field's other reads in one
/// pass, not by searching the names so far for each one.
#[test]
fn a_script_reading_many_fields_merges_its_reads_in_one_pass() {
    use crate::calc_order::NAMES_COMPARED;
    let mut doc = one_page();
    add_field(&mut doc, 0, [50.0, 700.0, 250.0, 720.0], &NewField::Text { multiline: false }, Some("total")).unwrap();
    let n = 2_000;
    let script: String = (0..n).map(|i| format!("getField(\"f{i}\").value + ")).collect::<String>() + "0";
    set_field_script(&mut doc, "total", "calculate", Some(&format!("event.value = {script};"))).unwrap();
    NAMES_COMPARED.with(|c| c.set(0));
    let order = calculation_order(&doc, &fields(&doc));
    assert_eq!(order.fields[0].reads.len(), n);
    let compared = NAMES_COMPARED.with(std::cell::Cell::get);
    assert!(compared <= 4 * n, "{compared} names compared for {n} reads");
}

/// 300 fields and 300 document scripts that all name one 1 MiB JavaScript stream.
fn repeated_script_references() -> Document {
    use pdfcraft_cos::Stream;
    let dict = |entries: Vec<(&[u8], Object)>| -> Object { Object::Dict(entries.into_iter().map(|(k, v)| (k.to_vec(), v)).collect()) };
    let mut doc = Document::new_empty();
    let js = doc.add(Stream::flate(pdfcraft_cos::Dict::new(), &vec![b'x'; 1 << 20]));
    let action = doc.add(dict(vec![(b"S", Object::Name(b"JavaScript".to_vec())), (b"JS", Object::Ref(js))]));
    let fields: Vec<Object> = (0..300)
        .map(|i| {
            Object::Ref(doc.add(dict(vec![
                (b"FT", Object::Name(b"Tx".to_vec())),
                (b"T", Object::String(pdfcraft_cos::PdfString::literal(format!("f{i}")))),
                (b"Rect", Object::Array([0, 0, 10, 10].map(Object::from).to_vec())),
                (b"AA", dict(vec![(b"C", Object::Ref(action))])),
            ])))
        })
        .collect();
    let names: Vec<Object> =
        (0..300).flat_map(|i| [Object::String(pdfcraft_cos::PdfString::literal(format!("s{i:03}"))), Object::Ref(action)]).collect();
    let catalog = doc.add(dict(vec![
        (b"Type", Object::Name(b"Catalog".to_vec())),
        (b"AcroForm", dict(vec![(b"Fields", Object::Array(fields))])),
        (b"Names", dict(vec![(b"JavaScript", dict(vec![(b"Names", Object::Array(names))]))])),
    ]));
    doc.trailer_mut().set(b"Root".to_vec(), Object::Ref(catalog));
    doc
}

#[test]
fn repeated_script_references_share_one_decode_budget() {
    let doc = repeated_script_references();
    let limit = MAX_SCRIPT_BYTES;
    let named: usize = document_scripts_named(&doc).iter().map(|(_, js)| js.len()).sum();
    assert!(named > 0 && named <= limit, "{named} bytes of document scripts");
    let all = fields(&doc);
    assert_eq!(all.len(), 300);
    let calculate: usize = all.iter().filter_map(|f| f.actions.scripts.calculate.as_ref()).map(String::len).sum();
    assert!(calculate > 0 && calculate <= limit, "{calculate} bytes of field scripts");
}

/// An unfiltered stream of `body`, as an object of [`document`].
fn raw_stream(body: &str) -> String {
    format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len())
}

/// 300 fields whose value is one 1 MiB text stream: a reading of the form decodes their values
/// within one budget, not 300 MiB.
#[test]
fn repeated_value_streams_share_one_decode_budget() {
    let fields_list: String = (0..300).map(|i| format!("{} 0 R ", i + 3)).collect();
    let mut objs = vec![format!("<< /Type /Catalog /AcroForm << /Fields [{fields_list}] >> >>"), raw_stream(&"x".repeat(1 << 20))];
    objs.extend((0..300).map(|i| format!("<< /FT /Tx /T (f{i}) /V 2 0 R /DV 2 0 R >>")));
    let all = fields(&document(&objs));
    assert_eq!(all.len(), 300);
    let read: usize = all.iter().flat_map(|f| f.value.iter().chain(&f.default)).map(String::len).sum();
    assert!(read > 0 && read <= crate::read::MAX_VALUE_BYTES, "{read} bytes of values");
    assert_eq!(all[0].value, ["x".repeat(1 << 20)], "the first field still reads its value");
}

/// A form of text fields named `a`, `b`, `c` that share one array of two million strings as their
/// `/V` (50 MB of the 64 MiB the form's values may take, so only the first fits), `c` with a `/DV`,
/// then `ok`, whose own value is small. `NeedAppearances` is set and every widget has an
/// appearance, so a redraw shows.
fn shared_value_array_form() -> Document {
    let entries = "(a)".repeat(2_000_000);
    let widget = |name: &str, extra: &str, y: u32| {
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) {extra} /Rect [10 {y} 90 {}] /P 3 0 R /AP << /N 10 0 R >> >>", y + 20)
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R 9 0 R] >>".into(),
        "<< /Fields [6 0 R 7 0 R 8 0 R 9 0 R] /DA (/Helv 0 Tf 0 g) /NeedAppearances true >>".into(),
        format!("[{entries}]"),
        widget("a", "/V 5 0 R", 10),
        widget("b", "/V 5 0 R", 40),
        widget("c", "/V 5 0 R /DV (d)", 70),
        widget("ok", "/V (x) /DV (y)", 100),
        "<< /Type /XObject /Subtype /Form /BBox [0 0 80 20] /Length 0 >>\nstream\n\nendstream".into(),
    ];
    document(&objs)
}

/// Fields can share one array as their value (by reference, or by inheriting it), and each field's
/// own copy of it made fields x entries strings. A form's values spend one allowance of text; a
/// field whose value does not fit reads with none and is flagged, a value that fits is read as it
/// was, and what comes after the refusal is still read.
#[test]
fn repeated_value_arrays_share_one_text_allowance() {
    let doc = shared_value_array_form();
    let read = fields_with_adopted(&doc);
    let get = |n: &str| field(&read.items, n);
    let held: usize = read.items.iter().map(|f| f.value.len()).sum();
    assert!(held <= crate::MAX_VALUE_BYTES / 24, "{held} value strings held");
    assert!(get("a").value.len() == 2_000_000 && !get("a").value_omitted, "the first field reads its value");
    assert!(get("b").value_omitted && get("b").value.is_empty(), "the second does not fit");
    assert!(get("c").value_omitted && get("c").default.len() == 1, "the third does not fit, and its default is still read");
    assert!(get("ok").value == ["x"] && get("ok").default == ["y"] && !get("ok").value_omitted, "a field after the refusals is read");
    assert!(read.value_omitted == 2 && value_omitted(&doc) == 2, "omitted: {}", read.value_omitted);
}

/// Where the allowance ends: a text that fits exactly is read, one byte more is not, for a string
/// or a name alone and in an array, and an entry that is not text still costs one. Nothing is
/// spent by a refusal of an object named by reference, which is remembered instead.
#[test]
fn value_text_allowance_boundaries() {
    use crate::read::{ValueText, values_of};
    let doc = Document::new_empty();
    let mut budget = pdfcraft_cos::DecodeBudget::new(1 << 20, 0);
    let mut read = |o: Object, allowance: usize| values_of(&doc, Some(&o), &mut budget, &mut ValueText::new(allowance));
    let s = |t: &str| Object::String(PdfString::literal(t.as_bytes().to_vec()));
    // a string costs 24 and its decoded bytes
    assert!(read(s("abc"), 27) == Some(vec!["abc".into()]), "exact fit, string");
    assert!(read(s("abc"), 26).is_none(), "one over, string");
    assert!(read(Object::Name(b"abc".to_vec()), 27).is_some(), "exact fit, name");
    assert!(read(Object::Name(b"abc".to_vec()), 26).is_none(), "one over, name");
    let two = || Object::Array(vec![s("ab"), s("c")]);
    assert!(read(two(), 51).is_some(), "exact fit, array");
    assert!(read(two(), 50).is_none(), "one over, array");
    let numbers = || Object::Array(vec![Object::Int(1), Object::Null, Object::Int(3)]);
    assert!(read(numbers(), 72).is_some_and(|v| v.is_empty()), "exact fit, entries that are not text");
    assert!(read(numbers(), 71).is_none(), "one over, entries that are not text");
    // a scalar that is not text is free
    assert!(read(Object::Int(7), 0).is_some(), "a number costs nothing alone");
}

/// Entries that are not text cost too: fields sharing an array of three million numbers refuse it
/// without walking it, where each walk made fields x entries steps.
#[test]
fn a_shared_array_of_numbers_is_refused_without_a_walk() {
    let n = 40;
    let fields_list: String = (0..n).map(|i| format!("{} 0 R ", i + 6)).collect();
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        format!("<< /Fields [{fields_list}] >>"),
        format!("[{}]", "7 ".repeat(3_000_000)),
    ];
    objs.extend((0..n).map(|i| format!("<< /FT /Tx /T (f{i}) /V 5 0 R >>")));
    let doc = document(&objs);
    let start = std::time::Instant::now();
    let read = fields_with_adopted(&doc);
    let took = start.elapsed();
    assert!(read.items.len() == n && read.value_omitted == n, "omitted: {}", read.value_omitted);
    assert!(took < std::time::Duration::from_secs(2), "reading took {took:?}");
}

/// A field whose value was not read is the file's only copy of that value: nothing writes,
/// resets, redraws or exports it, and its default is not known.
#[test]
fn a_field_whose_value_was_not_read_is_left_alone() {
    let mut doc = shared_value_array_form();
    let all = fields(&doc);
    let c = field(&all, "c").clone();
    let dict_of = |doc: &Document, f: &Field| doc.get(f.obj).as_dict().cloned().unwrap();
    let kept = dict_of(&doc, &c);
    assert!(!default_value_known(&doc, &c), "the default of such a field is not known");
    assert!(default_value_known(&doc, field(&all, "ok")), "that of another is");
    // set_value
    let err = set_value(&mut doc, "c", &FieldValue::Text("new".into())).unwrap_err().to_string();
    assert!(err.contains("value (/V or /DV) was not read") && err.contains("\"c\""), "{err}");
    assert!(dict_of(&doc, &c) == kept, "set_value left the field as it was");
    // reset: the rest of the form is reset, this field keeps its value and appearance
    let (changed, _) = reset_with_formatting(&mut doc, None, &mut NoScripts, false).expect("the reset goes through");
    assert!(changed >= 1, "other fields were reset: {changed}");
    assert!(field(&fields(&doc), "ok").value == ["y"], "ok goes back to its default");
    let b = field(&fields(&doc), "b").clone();
    assert!(dict_of(&doc, &c) == kept && matches!(dict_of(&doc, &b).get(b"V"), Some(Object::Ref(_))), "reset kept the unread values");
    // the display copy redraws what was read and leaves the rest
    let shown = with_field_appearances(&doc).expect("the fields that were read are redrawn");
    let ap_of = |d: &Document, f: &Field| d.get(f.obj).as_dict().and_then(|w| w.get(b"AP").cloned());
    assert!(ap_of(&shown, &c) == kept.get(b"AP").cloned(), "the unread field keeps the appearance the file has");
    assert!(ap_of(&shown, field(&fields(&doc), "ok")) != ap_of(&doc, field(&fields(&doc), "ok")), "a field that was read is redrawn");
}

/// A field whose value was not read is not redrawn empty by an edit of its own properties, and a
/// calculation that reads it keeps its total instead of working it out from nothing.
#[test]
fn a_property_edit_and_a_calculation_leave_an_unread_value_alone() {
    let mut doc = shared_value_array_form();
    let c = field(&fields(&doc), "c").clone();
    assert!(c.value_omitted);
    let ap = |doc: &Document| doc.get(c.obj).as_dict().and_then(|d| d.get(b"AP").cloned());
    let before = ap(&doc);
    set_props(&mut doc, "c", &FieldProps { tooltip: Some("a tip".into()), required: Some(true), ..FieldProps::default() })
        .expect("the edit goes through");
    assert!(ap(&doc) == before, "the appearance of a field whose value was not read is as the file has it");
    assert!(field(&fields(&doc), "c").value_omitted, "still flagged");
    // `total` sums `b` (unread) and `ok`; `control` sums `ok` alone and is worked out as usual.
    let sum = |names: &str| format!("/AA << /C << /S /JavaScript /JS (AFSimple_Calculate\\(\"SUM\", new Array \\({names}\\)\\);) >> >>");
    let widget = |name: &str, extra: &str, y: u32| {
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) {extra} /Rect [10 {y} 90 {}] /P 3 0 R >>", y + 20)
    };
    let entries = "(a)".repeat(2_000_000);
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        "<< /Fields [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
        format!("[{entries}]"),
        widget("a", "/V 5 0 R", 10),
        widget("b", "/V 5 0 R", 40),
        widget("ok", "/V (4)", 70),
        widget("total", &format!("/V (7) {}", sum("\"b\", \"ok\"")), 100),
        widget("control", &format!("/V (0) {}", sum("\"ok\"")), 130),
    ];
    let mut doc = document(&objs);
    assert!(field(&fields(&doc), "b").value_omitted);
    recalculate(&mut doc).expect("recalculates");
    let all = fields(&doc);
    assert!(field(&all, "total").value == ["7"], "a total that reads an unread value is left as it was: {:?}", field(&all, "total").value);
    assert!(field(&all, "control").value == ["4"], "another calculation is worked out: {:?}", field(&all, "control").value);
}

/// A `/V` inherited from a parent is read once per kid, and is refused for each when it does not
/// fit: three kids of a parent holding an array of three million numbers are all flagged.
#[test]
fn a_value_inherited_from_a_parent_that_does_not_fit_flags_every_kid() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        "<< /Fields [5 0 R] >>".into(),
        format!("<< /FT /Tx /T (p) /V [{}] /Kids [6 0 R 7 0 R 8 0 R] >>", "7 ".repeat(3_000_000)),
        "<< /Parent 5 0 R /T (k1) >>".into(),
        "<< /Parent 5 0 R /T (k2) >>".into(),
        "<< /Parent 5 0 R /T (k3) /V (own) >>".into(),
    ];
    let all = fields(&document(&objs));
    let flags: Vec<bool> = ["p.k1", "p.k2", "p.k3"].iter().map(|n| field(&all, n).value_omitted).collect();
    assert!(flags == [true, true, false], "flags: {flags:?}");
    assert!(field(&all, "p.k3").value == ["own"], "a kid with a value of its own reads it");
}

/// A refusal of a direct or inherited array spends what was read of it, so the same walk is not
/// paid again by every field; one named by reference spends nothing and is remembered.
#[test]
fn a_refused_array_spends_what_was_read_unless_it_is_remembered_by_reference() {
    use crate::read::{ValueText, values_of};
    let mut doc = Document::new_empty();
    let mut budget = pdfcraft_cos::DecodeBudget::new(1 << 20, 0);
    let s = |t: &str| Object::String(PdfString::literal(t.as_bytes().to_vec()));
    // three strings of 6 bytes cost 30 each: 24 x 3 = 72 passes the length check, 90 does not fit 80
    let three = Object::Array(vec![s("aaaaaa"), s("aaaaaa"), s("aaaaaa")]);
    let mut text = ValueText::new(80);
    assert!(values_of(&doc, Some(&three), &mut budget, &mut text).is_none(), "does not fit");
    assert!(text.left() == 20, "the two strings read were spent: {} left", text.left());
    let r = doc.add(three.clone());
    let mut text = ValueText::new(80);
    assert!(values_of(&doc, Some(&Object::Ref(r)), &mut budget, &mut text).is_none(), "does not fit");
    assert!(text.left() == 80, "a refusal by reference spends nothing: {} left", text.left());
    assert!(values_of(&doc, Some(&Object::Ref(r)), &mut budget, &mut text).is_none(), "refused again at once");
    assert!(values_of(&doc, Some(&s("ab")), &mut budget, &mut text) == Some(vec!["ab".into()]), "a later small value still reads");
}

/// Clear form leaves a field as it is when its default is a stream the value budget didn't reach:
/// 70 fields typed in, whose default is one 1 MiB text stream, keep a value, the first ones
/// their default and the rest what was typed, none of them emptied.
#[test]
fn clear_form_keeps_a_field_whose_default_was_not_read() {
    let n = 70;
    let fields_list: String = (0..n).map(|i| format!("{} 0 R ", i + 3)).collect();
    let mut objs = vec![format!("<< /Type /Catalog /AcroForm << /Fields [{fields_list}] >> >>"), raw_stream(&"d".repeat(1 << 20))];
    objs.extend((0..n).map(|i| format!("<< /FT /Tx /T (f{i}) /V (typed) /DV 2 0 R >>")));
    let mut doc = document(&objs);
    reset(&mut doc, None).unwrap();
    let values: Vec<String> = (0..n)
        .map(|i| {
            let field = doc.get(ObjRef::new(i as u32 + 3, 0));
            field.as_dict().and_then(|d| d.get(b"V")).and_then(|v| v.as_string().map(PdfString::to_text)).unwrap_or_default()
        })
        .collect();
    assert!(values.iter().all(|v| !v.is_empty()), "no field is emptied");
    assert_eq!(values[0], "d".repeat(1 << 20), "the first field goes back to its default");
    assert_eq!(values[n - 1], "typed", "the last field, whose default wasn't read, keeps its value");
    // A value the reading didn't decode, with no default, is cleared: it isn't known to be empty.
    let mut objs = vec![format!("<< /Type /Catalog /AcroForm << /Fields [{fields_list}] >> >>"), raw_stream(&"v".repeat(1 << 20))];
    objs.extend((0..n).map(|i| format!("<< /FT /Tx /T (f{i}) /V 2 0 R >>")));
    let mut doc = document(&objs);
    reset(&mut doc, None).unwrap();
    let last = doc.get(ObjRef::new(n as u32 + 2, 0));
    assert!(last.as_dict().and_then(|d| d.get(b"V")).is_none_or(|v| !matches!(v, Object::Ref(_))), "the last field's unread value is cleared");
}

/// Renaming a field that 300 calculations read through one shared Calculate action, whose script
/// is a 256 KiB stream, decodes and rewrites that action once, in place: every calculation reads
/// the new name, and nothing is decoded or written 300 times.
#[test]
fn a_rename_rewrites_a_shared_calculation_once() {
    let n = 300;
    let refs = |from: usize| -> String { (from..from + n).map(|i| format!("{i} 0 R ")).collect() };
    let js = format!("AFSimple_Calculate(\"SUM\", new Array (\"a\"));{}", " ".repeat(256 << 10));
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        format!("<< /Type /Page /Parent 2 0 R /Annots [5 0 R {}] >>", refs(8)),
        format!("<< /Fields [5 0 R {}] /DA (/Helv 0 Tf 0 g) >>", refs(8)),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (a) /Rect [50 700 250 720] /P 3 0 R >>".into(),
        "<< /S /JavaScript /JS 7 0 R >>".into(),
        raw_stream(&js),
    ];
    objs.extend((0..n).map(|i| format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T (c{i}) /Rect [50 10 250 30] /P 3 0 R /AA << /C 6 0 R >> >>")));
    let mut doc = document(&objs);
    set_props(&mut doc, "a", &FieldProps { name: Some("qty".into()), ..FieldProps::default() }).unwrap();
    let action = ObjRef::new(6, 0);
    let renamed = (8..8 + n).all(|i| {
        let field = doc.get(ObjRef::new(i as u32, 0));
        field.as_dict().and_then(|d| d.get(b"AA")).and_then(|aa| aa.as_dict()?.get(b"C")?.as_ref()) == Some(action)
    });
    assert!(renamed, "every calculation still names the one shared action");
    let js = doc.get(action).as_dict().and_then(|d| d.get(b"JS")?.as_string().map(PdfString::to_text)).unwrap_or_default();
    assert!(js.contains("\"qty\"") && !js.contains("\"a\""), "the shared action reads the new name");
    assert!(js.len() <= MAX_SCRIPT_BYTES, "{} bytes written once", js.len());
}

/// A page whose `/Contents` lists one 1 MiB stream ten times is read within the budget given:
/// pieces past it read as empty, so their rectangles aren't found.
#[test]
fn page_shapes_decode_a_repeated_content_stream_within_the_budget() {
    let piece = format!("%{}\n10 10 20 20 re S\n", "x".repeat(1 << 20));
    let doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        format!("<< /Type /Page /Parent 2 0 R /Contents [{}] >>", "4 0 R ".repeat(10)),
        raw_stream(&piece),
    ]);
    assert_eq!(crate::detect::page_shapes(&doc, 0).boxes.len(), 10, "one page's allowance reads them all");
    let mut budget = DecodeBudget::new(4 << 20, 0);
    let boxes = crate::detect::shapes_within(&doc, 0, &mut budget).boxes.len();
    assert!((1..=4).contains(&boxes), "{boxes} rectangles read within 4 MiB");
    assert_eq!(budget.remaining(), 0, "the budget is spent");
}

/// Field detection keeps at most 256 saved graphics states, and each `Q` still restores its own
/// `q` past that: a scale set 300 saves deep is gone once they are all restored.
#[test]
fn page_shapes_restore_saves_past_the_cap() {
    let content = format!("{} 2 0 0 2 0 0 cm {} 10 10 20 20 re S", "q ".repeat(300), "Q ".repeat(300));
    let doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".into(),
        raw_stream(&content),
    ]);
    assert_eq!(crate::detect::page_shapes(&doc, 0).boxes, [[10.0, 10.0, 30.0, 30.0]]);
    // A scale set past the cap and closed by its own `Q` leaves a matrix that can't be known until
    // the last lost save closes: what is drawn in between isn't reported at the scaled place.
    let content = format!("{} q 2 0 0 2 0 0 cm Q 10 10 20 20 re S {} 40 40 10 10 re S", "q ".repeat(257), "Q ".repeat(257));
    let doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".into(),
        raw_stream(&content),
    ]);
    assert_eq!(crate::detect::page_shapes(&doc, 0).boxes, [[40.0, 40.0, 50.0, 50.0]]);
}

/// The PDF/A declaration is read from metadata each filter stage of which decodes within
/// [`crate::appearances::MAX_XMP_BYTES`], as preflight decodes it: a field drawn with characters its
/// font lacks decodes no more than that a stage.
#[test]
fn a_pdfa_declaration_is_read_from_metadata_within_its_cap() {
    let declared = |xmp: String| declares_pdfa(&document(&["<< /Type /Catalog /Metadata 2 0 R >>".into(), raw_stream(&xmp)]));
    let pdfa = |padding: usize| format!("<x:xmpmeta><pdfaid:part>2</pdfaid:part>{}</x:xmpmeta>", " ".repeat(padding));
    assert!(declared(pdfa(1 << 20)));
    assert!(!declared(pdfa(crate::appearances::MAX_XMP_BYTES)), "metadata past the cap declares nothing");
    assert!(!declared("<x:xmpmeta><dc:title>pdfaid</dc:title></x:xmpmeta>".into()), "metadata without pdfaid:part declares nothing");
    // 3.5 MiB stored as hex, then Flate: its stages decode 7 and 3.5 MiB, each within the cap.
    let xmp = pdfa(7 << 19);
    let hex: Vec<u8> = xmp.bytes().flat_map(|b| [b"0123456789ABCDEF"[usize::from(b >> 4)], b"0123456789ABCDEF"[usize::from(b & 15)]]).collect();
    let mut stream = pdfcraft_cos::Stream::flate(pdfcraft_cos::Dict::new(), &hex);
    stream.dict.set(b"Filter".to_vec(), Object::Array(vec![Object::name("FlateDecode"), Object::name("ASCIIHexDecode")]));
    let mut doc = Document::new_empty();
    let metadata = doc.add(Object::Stream(stream));
    let catalog = doc.add(Object::Dict([(b"Metadata".to_vec(), Object::Ref(metadata))].into_iter().collect()));
    doc.trailer_mut().set(b"Root".to_vec(), Object::Ref(catalog));
    assert!(declares_pdfa(&doc), "metadata through a chain of filters declares PDF/A, as preflight decodes it");
}

/// A widget listed many times, by one field's `/Kids` or by a `/Kids` array several fields share,
/// is read once: the first field to list it owns it.
#[test]
fn a_widget_listed_repeatedly_is_read_once() {
    let kids = "7 0 R ".repeat(500);
    let doc = document(&[
        "<< /Type /Catalog /Pages 4 0 R /AcroForm << /Fields [2 0 R 3 0 R] >> >>".into(),
        "<< /FT /Tx /T (a) /Kids 6 0 R >>".into(),
        "<< /FT /Tx /T (b) /Kids 6 0 R >>".into(),
        "<< /Type /Pages /Kids [5 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 4 0 R /MediaBox [0 0 100 100] /Annots [7 0 R] >>".into(),
        format!("[{kids}]"),
        "<< /Type /Annot /Subtype /Widget /Parent 2 0 R /Rect [0 0 10 10] >>".into(),
    ]);
    let all = fields(&doc);
    let widgets: Vec<usize> = all.iter().map(|f| f.widgets.len()).collect();
    assert_eq!(widgets, [1, 0], "{:?}", all.iter().map(|f| &f.name).collect::<Vec<_>>());
}

/// A field of a kind that isn't read doesn't claim the widget it shares with a field that is.
#[test]
fn a_skipped_field_leaves_its_widget_to_the_next() {
    let doc = document(&[
        "<< /Type /Catalog /Pages 4 0 R /AcroForm << /Fields [2 0 R 3 0 R] >> >>".into(),
        "<< /FT /Zz /T (odd) /Kids [6 0 R] >>".into(),
        "<< /FT /Tx /T (b) /Kids [6 0 R] >>".into(),
        "<< /Type /Pages /Kids [5 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 4 0 R /MediaBox [0 0 100 100] /Annots [6 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /Parent 3 0 R /Rect [0 0 10 10] >>".into(),
    ]);
    let all = fields(&doc);
    let widgets: Vec<(&str, usize)> = all.iter().map(|f| (f.name.as_str(), f.widgets.len())).collect();
    assert_eq!(widgets, [("b", 1)]);
}

/// #2696: a dotted name is a full name. `MASTER.first` is a field `first` under a parent field
/// `MASTER` (a partial name can't contain a period, ISO 32000-2 §12.7.4.2); a second `MASTER.`
/// name joins that parent; renaming to a dotted name moves the field, keeping what it inherited;
/// and a name that would make one field both hold a value and hold fields is refused.
#[test]
fn dotted_field_names_are_made_with_parent_fields() {
    let mut doc = fixture();
    let top = |doc: &Document| {
        let root = doc.root().unwrap();
        let af = doc.get(root).as_dict().and_then(|d| d.reference(b"AcroForm")).unwrap();
        doc.get(af).as_dict().and_then(|d| d.get(b"Fields").and_then(|o| o.as_array().map(|a| a.len()))).unwrap()
    };
    let own_name = |doc: &Document, f: &Field| doc.get(f.obj).as_dict().and_then(|d| d.get(b"T").and_then(text_of));
    let parent_of = |doc: &Document, f: &Field| doc.get(f.obj).as_dict().and_then(|d| d.reference(b"Parent")).unwrap();
    let text = NewField::Text { multiline: false };
    let before = top(&doc);
    assert_eq!(add_field(&mut doc, 0, [50.0, 300.0, 200.0, 320.0], &text, Some("MASTER.account_firstname")).unwrap(), "MASTER.account_firstname");
    add_field(&mut doc, 0, [50.0, 260.0, 200.0, 280.0], &text, Some("MASTER.street1")).unwrap();
    assert_eq!(top(&doc), before + 1, "one parent field at the top");
    let saved = reopen(&doc);
    let all = fields(&saved);
    let (a, b) = (field(&all, "MASTER.account_firstname"), field(&all, "MASTER.street1"));
    assert_eq!(own_name(&saved, b).as_deref(), Some("street1"), "the field's own name has no period");
    let master = parent_of(&saved, a);
    assert_eq!(parent_of(&saved, b), master, "both under one MASTER");
    assert_eq!(saved.get(master).as_dict().and_then(|d| d.get(b"T").and_then(text_of)).as_deref(), Some("MASTER"));

    // Renaming to a dotted name moves the field: zip joins the existing address parent.
    assert_eq!(set_props(&mut doc, "zip", &FieldProps { name: Some("address.zip".into()), ..FieldProps::default() }).unwrap(), "address.zip");
    assert_eq!(top(&doc), before, "zip left the top");
    let all = fields(&doc);
    let (zip, city) = (field(&all, "address.zip"), field(&all, "address.city"));
    assert_eq!(parent_of(&doc, zip), parent_of(&doc, city));
    assert_eq!(zip.max_len, Some(5), "its own settings move with it");

    // What a moved field inherited stays; what a new field would inherit from a parent it
    // joins doesn't apply to it.
    let address = parent_of(&doc, city);
    doc.update_dict(address, |d| {
        d.set(b"Ff".to_vec(), Object::Int(flags::READ_ONLY as i64));
        d.set(b"V".to_vec(), Object::String(PdfString::literal(b"Springfield".to_vec())));
    })
    .unwrap();
    let city = field(&fields(&doc), "address.city").clone();
    assert!(city.read_only() && city.value == ["Springfield"]);
    set_props(&mut doc, "address.city", &FieldProps { name: Some("billing.city".into()), ..FieldProps::default() }).unwrap();
    let moved = field(&fields(&doc), "billing.city").clone();
    assert!(moved.read_only() && moved.value == ["Springfield"], "the moved field keeps what it inherited");
    // A parent's value, reset value or length limit would pass to a new field under it (review
    // on #2957), and a field can't turn them off: such a parent takes no new field.
    let street = |doc: &mut Document| add_field(doc, 0, [300.0, 300.0, 450.0, 320.0], &text, Some("address.street"));
    for (key, value) in [
        (&b"V"[..], Object::String(PdfString::literal(b"x".to_vec()))),
        (b"DV", Object::String(PdfString::literal(b"x".to_vec()))),
        (b"MaxLen", Object::Int(3)),
    ] {
        doc.update_dict(address, |d| {
            for k in [&b"V"[..], b"DV", b"MaxLen"] {
                d.remove(k);
            }
            d.set(key.to_vec(), value);
        })
        .unwrap();
        let mut copy = doc.clone();
        assert!(street(&mut copy).is_err(), "address holds /{}", String::from_utf8_lossy(key));
    }
    doc.update_dict(address, |d| {
        d.remove(b"MaxLen");
    })
    .unwrap();
    street(&mut doc).unwrap();
    let new = field(&fields(&doc), "address.street").clone();
    assert!(!new.read_only(), "a new field doesn't take its parent's flags");
    assert!(new.value.iter().all(|v| v.is_empty()) && new.max_len.is_none(), "nor a value or length limit: {:?} {:?}", new.value, new.max_len);

    // A parent left empty by a move isn't a terminal field, but its name is still taken.
    add_field(&mut doc, 0, [300.0, 340.0, 450.0, 360.0], &text, Some("box.only")).unwrap();
    set_props(&mut doc, "box.only", &FieldProps { name: Some("elsewhere.only".into()), ..FieldProps::default() }).unwrap();
    assert!(fields(&doc).iter().all(|f| !f.name.starts_with("box")), "box holds no field now");
    let mut copy = doc.clone();
    assert!(add_field(&mut copy, 0, [300.0, 380.0, 450.0, 400.0], &text, Some("box")).is_err(), "a new field named box");
    let mut copy = doc.clone();
    assert!(set_props(&mut copy, "name", &FieldProps { name: Some("box".into()), ..FieldProps::default() }).is_err(), "a rename to box");
    // Under it, the name is free: the empty parent takes a field again.
    add_field(&mut doc, 0, [300.0, 380.0, 450.0, 400.0], &text, Some("box.again")).unwrap();
    // Only a whole path that exists can be taken: under box.sub, made new, "again" is free.
    add_field(&mut doc, 0, [300.0, 420.0, 450.0, 440.0], &text, Some("box.sub.again")).unwrap();
    // A field holding its own value may join a parent holding one; and the parents a new path
    // makes are new, even where an existing field has the name of a later part.
    doc.update_dict(address, |d| d.set(b"V".to_vec(), Object::String(PdfString::literal(b"x".to_vec())))).unwrap();
    set_props(&mut doc, "billing.city", &FieldProps { name: Some("address.city".into()), ..FieldProps::default() }).unwrap();
    assert_eq!(field(&fields(&doc), "address.city").value, ["Springfield"]);
    add_field(&mut doc, 0, [300.0, 460.0, 450.0, 480.0], &text, Some("nope.address.x")).unwrap();
    // Renaming the last part: to its own name is no change; to an empty parent's name beside it
    // is taken.
    assert_eq!(set_props(&mut doc, "address.city", &FieldProps { name: Some("city".into()), ..FieldProps::default() }).unwrap(), "address.city");
    doc.update_dict(address, |d| {
        d.remove(b"V");
    })
    .unwrap();
    add_field(&mut doc, 0, [300.0, 500.0, 450.0, 520.0], &text, Some("address.grp.x")).unwrap();
    set_props(&mut doc, "address.grp.x", &FieldProps { name: Some("elsewhere.x".into()), ..FieldProps::default() }).unwrap();
    assert!(
        set_props(&mut doc.clone(), "address.city", &FieldProps { name: Some("grp".into()), ..FieldProps::default() }).is_err(),
        "address.grp is taken"
    );
    // A move the destination refuses leaves the field where it was (review on #2957): it was
    // taken out of the tree before the destination was checked, and stayed out.
    doc.update_dict(address, |d| d.set(b"MaxLen".to_vec(), Object::Int(3))).unwrap();
    let at_top = top(&doc);
    assert!(set_props(&mut doc, "name", &FieldProps { name: Some("address.name".into()), ..FieldProps::default() }).is_err());
    assert_eq!(top(&doc), at_top, "name is still in the form's /Fields");
    // Nor is what it inherits copied onto it first (review on #2957): src.f inherits /V from src.
    add_field(&mut doc, 0, [300.0, 540.0, 450.0, 560.0], &text, Some("src.f")).unwrap();
    let f = field(&fields(&doc), "src.f").obj;
    let src = doc.get(f).as_dict().and_then(|d| d.reference(b"Parent")).unwrap();
    doc.update_dict(src, |d| d.set(b"V".to_vec(), Object::String(PdfString::literal(b"inh".to_vec())))).unwrap();
    assert!(set_props(&mut doc, "src.f", &FieldProps { name: Some("address.f".into()), ..FieldProps::default() }).is_err());
    assert!(!doc.get(f).as_dict().unwrap().contains(b"V"), "src.f still only inherits its value");
    // What it inherits counts as its own where it goes: with /V on address and no /MaxLen,
    // src.f moves, keeping its value.
    doc.update_dict(address, |d| {
        d.remove(b"MaxLen");
        d.set(b"V".to_vec(), Object::String(PdfString::literal(b"x".to_vec())));
    })
    .unwrap();
    set_props(&mut doc, "src.f", &FieldProps { name: Some("address.f".into()), ..FieldProps::default() }).unwrap();
    assert_eq!(field(&fields(&doc), "address.f").value, ["inh"]);
    doc.update_dict(address, |d| {
        d.remove(b"V");
    })
    .unwrap();
    doc.update_dict(address, |d| {
        d.remove(b"MaxLen");
    })
    .unwrap();

    invalid_dotted_field_names_are_rejected(&mut doc, &text);
}

fn invalid_dotted_field_names_are_rejected(doc: &mut Document, text: &NewField) {
    for bad in ["MASTER", "MASTER.street1.x", "MASTER..x", ".x", "x.", "MASTER. "] {
        assert!(add_field(doc, 0, [300.0, 200.0, 450.0, 220.0], text, Some(bad)).is_err(), "{bad:?}");
        assert!(set_props(doc, "name", &FieldProps { name: Some(bad.into()), ..FieldProps::default() }).is_err(), "{bad:?}");
    }
    let deep = vec!["p"; 33].join(".");
    assert!(add_field(doc, 0, [300.0, 200.0, 450.0, 220.0], text, Some(&deep)).is_err(), "too deep");
    assert!(set_props(doc, "name", &FieldProps { name: Some("MASTER.street1".into()), ..FieldProps::default() }).is_err(), "taken");
}

/// Review on #2957: a parent left empty by a move keeps its name from the next default name
/// (`Text1` after `Text1.x` moved away); and a full name that keeps the parents is a plain
/// rename, so the field stays in its place among its parent's /Kids and keeps inheriting.
#[test]
fn empty_parents_and_same_parent_renames() {
    let mut doc = fixture();
    let text = NewField::Text { multiline: false };
    let auto = |doc: &mut Document, y: f64| add_field(doc, 0, [50.0, y, 200.0, y + 20.0], &text, None);
    let mut copy = doc.clone();
    let first = auto(&mut copy, 100.0).unwrap();
    add_field(&mut doc, 0, [50.0, 140.0, 200.0, 160.0], &text, Some(&format!("{first}.x"))).unwrap();
    set_props(&mut doc, &format!("{first}.x"), &FieldProps { name: Some("other.x".into()), ..FieldProps::default() }).unwrap();
    assert!(fields(&doc).iter().all(|f| !f.name.starts_with(&first)), "{first} is an empty parent now");
    let next = auto(&mut doc, 100.0).expect("a default name the empty parent doesn't hold");
    assert_ne!(next, first);

    let all = fields(&doc);
    let city = field(&all, "address.city").obj;
    let address = doc.get(city).as_dict().and_then(|d| d.reference(b"Parent")).unwrap();
    doc.update_dict(address, |d| d.set(b"V".to_vec(), Object::String(PdfString::literal(b"Springfield".to_vec())))).unwrap();
    let kids = |doc: &Document| doc.get(address).as_dict().and_then(|d| d.get(b"Kids").and_then(|o| o.as_array().cloned())).unwrap();
    let before = kids(&doc);
    assert_eq!(
        set_props(&mut doc, "address.city", &FieldProps { name: Some("address.town".into()), ..FieldProps::default() }).unwrap(),
        "address.town"
    );
    assert_eq!(kids(&doc), before, "same place among the kids");
    assert!(!doc.get(city).as_dict().unwrap().contains(b"V"), "still inherits its value rather than owning a copy");
    assert_eq!(field(&fields(&doc), "address.town").value, ["Springfield"]);
}

/// Review on #2957: spaces in a typed name. The ends of the whole name are dropped, as Acrobat
/// does when a field is renamed; a space beside a period stays in the part it belongs to (`a. b`
/// is `b` with a leading space under `a`), as Acrobat keeps it and as ISO 32000-2 §12.7.4.2
/// allows: only a period is barred from a partial name.
#[test]
fn a_typed_name_loses_its_ends_but_keeps_spaces_beside_periods() {
    let mut doc = fixture();
    let own_name = |doc: &Document, full: &str| {
        let all = fields(doc);
        doc.get(field(&all, full).obj).as_dict().and_then(|d| d.get(b"T").and_then(text_of))
    };
    let text = NewField::Text { multiline: false };
    assert_eq!(add_field(&mut doc, 0, [50.0, 300.0, 200.0, 320.0], &text, Some(" plain ")).unwrap(), "plain");
    assert_eq!(add_field(&mut doc, 0, [50.0, 260.0, 200.0, 280.0], &text, Some("a. b")).unwrap(), "a. b");
    assert_eq!(add_field(&mut doc, 0, [50.0, 220.0, 200.0, 240.0], &text, Some("c .d")).unwrap(), "c .d");
    assert_eq!(set_props(&mut doc, "zip", &FieldProps { name: Some(" e. f ".into()), ..FieldProps::default() }).unwrap(), "e. f");
    let saved = reopen(&doc);
    assert_eq!(own_name(&saved, "plain").as_deref(), Some("plain"));
    assert_eq!(own_name(&saved, "a. b").as_deref(), Some(" b"));
    assert_eq!(own_name(&saved, "c .d").as_deref(), Some("d"));
    assert_eq!(own_name(&saved, "e. f").as_deref(), Some(" f"));
    let parent = |full: &str| {
        let all = fields(&saved);
        let p = saved.get(field(&all, full).obj).as_dict().and_then(|d| d.reference(b"Parent")).unwrap();
        saved.get(p).as_dict().and_then(|d| d.get(b"T").and_then(text_of))
    };
    assert_eq!(parent("c .d").as_deref(), Some("c "), "the space before the period is the parent's");
    assert_eq!(parent("e. f").as_deref(), Some("e"));
    // A part that is only spaces is still empty.
    assert!(add_field(&mut doc, 0, [300.0, 300.0, 450.0, 320.0], &text, Some("g. .h")).is_err());
}

/// The form's `/DR /Font` entries, resolved through an indirect `/DR` or `/Font`.
fn dr_fonts(doc: &Document) -> Dict {
    let af = acroform(doc).unwrap();
    let dr = doc.resolve(af.get(b"DR").unwrap());
    doc.resolve(dr.as_dict().unwrap().get(b"Font").unwrap()).as_dict().cloned().unwrap()
}

/// #3441: Acrobat shows nothing in a text field it redraws after typing when the field's `/DR`
/// font is a dictionary written inline. A form PdfCraft makes holds each font as its own object.
#[test]
fn a_new_form_holds_its_fonts_as_objects() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
    ]);
    add_field(&mut doc, 0, [40.0, 600.0, 300.0, 630.0], &NewField::Text { multiline: false }, Some("name")).unwrap();
    let doc = reopen(&doc);
    let fonts = dr_fonts(&doc);
    for (name, base) in [("Helv", "Helvetica"), ("TiRo", "Times-Roman"), ("Cour", "Courier")] {
        let r = fonts.reference(name.as_bytes()).unwrap_or_else(|| panic!("{name} is an object: {fonts:?}"));
        assert_eq!(doc.get(r).as_dict().and_then(|f| f.name(b"BaseFont")), Some(base.as_bytes()));
    }
}

/// #3441: a form saved earlier with inline `/DR` fonts gets them as objects once a field is
/// added, saying the same; an indirect `/Font` dictionary stays the object it was.
#[test]
fn inline_form_fonts_become_objects_and_an_indirect_font_dictionary_stays_one() {
    for indirect in [false, true] {
        let font = "/Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> /Mine << /Type /Font /Subtype /Type1 /BaseFont /Symbol >>";
        let (fonts_entry, extra) =
            if indirect { ("6 0 R".to_string(), vec![format!("<< {font} >>")]) } else { (format!("<< {font} >>"), Vec::new()) };
        let mut objs: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
            "<< /Type /Page /Parent 2 0 R >>".into(),
            format!("<< /Fields [] /DA (/Helv 0 Tf 0 g) /DR << /Font {fonts_entry} >> >>"),
            "null".into(),
        ];
        objs.extend(extra);
        let mut doc = document(&objs);
        add_field(&mut doc, 0, [40.0, 600.0, 300.0, 630.0], &NewField::Text { multiline: false }, Some("name")).unwrap();
        let doc = reopen(&doc);
        let fonts = dr_fonts(&doc);
        for (name, base) in [("Helv", "Helvetica"), ("Mine", "Symbol"), ("TiRo", "Times-Roman")] {
            let r = fonts.reference(name.as_bytes()).unwrap_or_else(|| panic!("{name} is an object (indirect {indirect}): {fonts:?}"));
            assert_eq!(doc.get(r).as_dict().and_then(|f| f.name(b"BaseFont")), Some(base.as_bytes()), "{name} says the same");
        }
        let dr = doc.resolve(acroform(&doc).unwrap().get(b"DR").unwrap());
        assert_eq!(dr.as_dict().unwrap().reference(b"Font").is_some(), indirect, "the /Font dictionary keeps its form");
    }
}

/// #3441: an indirect `/DR` stays the object it is, and a form whose three standard fonts are
/// all already there (inline) still gets them as objects, though none is added.
#[test]
fn an_indirect_resource_dictionary_and_a_complete_inline_set_are_handled() {
    let inline = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>";
    let all = format!(
        "/Helv {inline} /TiRo << /Type /Font /Subtype /Type1 /BaseFont /Times-Roman >> /Cour << /Type /Font /Subtype /Type1 /BaseFont /Courier >>"
    );
    for indirect_dr in [false, true] {
        let dr = if indirect_dr { "5 0 R".to_string() } else { format!("<< /Font << {all} >> >>") };
        let doc = document(&[
            "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
            "<< /Type /Page /Parent 2 0 R >>".into(),
            format!("<< /Fields [] /DA (/Helv 0 Tf 0 g) /DR {dr} >>"),
            format!("<< /Font << {all} >> >>"),
        ]);
        let mut doc = doc;
        add_field(&mut doc, 0, [40.0, 600.0, 300.0, 630.0], &NewField::Text { multiline: false }, Some("name")).unwrap();
        let doc = reopen(&doc);
        let fonts = dr_fonts(&doc);
        for name in ["Helv", "TiRo", "Cour"] {
            assert!(fonts.reference(name.as_bytes()).is_some(), "{name} is an object (indirect /DR {indirect_dr}): {fonts:?}");
        }
        assert_eq!(acroform(&doc).unwrap().reference(b"DR").is_some(), indirect_dr, "/DR keeps its form");
    }
}

/// #3441: fonts the form already has are its own, not replaced by the standard ones: an inline
/// `/Helv` that is Arial becomes an object that is still Arial, a `/TiRo` object stays that
/// object, and a form needing no change leaves its `/DR` object unwritten. The fonts PdfCraft
/// adds use WinAnsi, as Acrobat's do.
#[test]
fn existing_form_fonts_are_kept_and_an_unchanged_resource_dictionary_is_not_rewritten() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        "<< /Fields [] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Arial >> /TiRo 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Times-Bold >>".into(),
    ]);
    add_field(&mut doc, 0, [40.0, 600.0, 300.0, 630.0], &NewField::Text { multiline: false }, Some("name")).unwrap();
    let doc = reopen(&doc);
    let fonts = dr_fonts(&doc);
    let font = |name: &str| doc.get(fonts.reference(name.as_bytes()).unwrap()).as_dict().cloned().unwrap();
    assert_eq!(font("Helv").name(b"BaseFont"), Some(&b"Arial"[..]), "the form's own Helv");
    assert_eq!(fonts.reference(b"TiRo"), Some(pdfcraft_cos::ObjRef::new(5, 0)), "the same object");
    assert_eq!(font("Cour").name(b"Encoding"), Some(&b"WinAnsiEncoding"[..]));

    // Every font an object already, /DR an object: adding a field leaves /DR as it was.
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        "<< /Fields [] /DA (/Helv 0 Tf 0 g) /DR 5 0 R >>".into(),
        "<< /Font << /Helv 6 0 R /TiRo 6 0 R /Cour 6 0 R >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    ]);
    add_field(&mut doc, 0, [40.0, 600.0, 300.0, 630.0], &NewField::Text { multiline: false }, Some("name")).unwrap();
    assert!(!doc.modified_objects().contains(&5), "/DR unchanged: {:?}", doc.modified_objects());
}

/// #3441, exhaustively: every way a form's `/DR` may hold its fonts. `/DR` missing, inline or an
/// object; its `/Font` missing, inline, an object or not a dictionary; `/Helv` missing, inline,
/// an object, a reference to nothing, `null` or a number; and a font of the form's own, inline or
/// an object. After a field is added, whatever the shape:
/// - no font is a dictionary written inline;
/// - a font that was an object is the same object, and one that was inline says the same as an
///   object;
/// - a `/DR` or `/Font` that was an object (and a dictionary) still is one;
/// - an entry that is not a dictionary (`null`, a number, a reference to nothing) is left alone;
/// - Helv, TiRo and Cour are there.
#[test]
fn every_shape_of_form_fonts_ends_as_objects() {
    let mut cases = 0;
    for dr_shape in ["missing", "inline", "object"] {
        for font_shape in ["missing", "inline", "object", "number"] {
            for helv in ["missing", "inline", "object", "dangling", "null", "number"] {
                for mine in ["missing", "inline", "object"] {
                    let case = FontShapeCase::new(dr_shape, font_shape, helv, mine);
                    if !case.is_valid() {
                        continue;
                    }
                    cases += 1;
                    assert_font_shape_case(&case);
                }
            }
        }
    }
    assert_eq!(cases, 1 + 2 * (2 + 2 * 6 * 3), "every shape was tried");
}

struct FontShapeCase<'a> {
    dr: &'a str,
    fonts: &'a str,
    helv: &'a str,
    mine: &'a str,
    description: String,
}

impl<'a> FontShapeCase<'a> {
    fn new(dr: &'a str, fonts: &'a str, helv: &'a str, mine: &'a str) -> Self {
        Self { dr, fonts, helv, mine, description: format!("/DR {dr}, /Font {fonts}, /Helv {helv}, /Mine {mine}") }
    }

    fn is_valid(&self) -> bool {
        let only_default_dr = self.dr == "missing" && self.fonts == "missing" && self.helv == "missing" && self.mine == "missing";
        let invalid_fonts = matches!(self.fonts, "missing" | "number") && (self.helv != "missing" || self.mine != "missing");
        !(self.dr == "missing" && !only_default_dr || invalid_fonts)
    }
}

fn assert_font_shape_case(case: &FontShapeCase<'_>) {
    let mut doc = font_shape_document(case);
    add_field(&mut doc, 0, [40.0, 600.0, 300.0, 630.0], &NewField::Text { multiline: false }, Some("name"))
        .unwrap_or_else(|e| panic!("{}: {e}", case.description));
    let doc = reopen(&doc);
    let acro = acroform(&doc).unwrap();
    let dr = doc.resolve(acro.get(b"DR").unwrap_or_else(|| panic!("{}: no /DR", case.description)));
    let fonts = dr_fonts(&doc);
    assert_font_entries_are_references(&fonts, &case.description);
    assert_required_form_fonts(&fonts, &case.description);
    assert_requested_font_shapes(&doc, &acro, &dr, &fonts, case);
}

fn font_shape_document(case: &FontShapeCase<'_>) -> Document {
    let mut entries = String::new();
    match case.helv {
        "inline" => entries += &format!("/Helv {} ", form_font("Arial")),
        "object" => entries += "/Helv 7 0 R ",
        "dangling" => entries += "/Helv 99 0 R ",
        "null" => entries += "/Helv null ",
        "number" => entries += "/Helv 3 ",
        _ => {}
    }
    match case.mine {
        "inline" => entries += &format!("/Mine {} ", form_font("Symbol")),
        "object" => entries += "/Mine 8 0 R ",
        _ => {}
    }
    let fonts_value = match case.fonts {
        "inline" => format!("<< {entries}>>"),
        "object" => "6 0 R".into(),
        "number" => "7".into(),
        _ => String::new(),
    };
    let dr_dict = if fonts_value.is_empty() { "<< >>".to_string() } else { format!("<< /Font {fonts_value} >>") };
    let dr_value = match case.dr {
        "inline" => dr_dict.clone(),
        "object" => "5 0 R".into(),
        _ => String::new(),
    };
    let acroform = if dr_value.is_empty() { "<< /Fields [] >>".to_string() } else { format!("<< /Fields [] /DR {dr_value} >>") };
    document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        acroform,
        if case.dr == "object" { dr_dict } else { "null".into() },
        if case.fonts == "object" { format!("<< {entries}>>") } else { "null".into() },
        form_font("Helvetica-Oblique"),
        form_font("ZapfDingbats"),
    ])
}

fn form_font(base: &str) -> String {
    format!("<< /Type /Font /Subtype /Type1 /BaseFont /{base} >>")
}

fn assert_font_entries_are_references(fonts: &Dict, description: &str) {
    for (name, value) in fonts.iter() {
        assert!(value.as_dict().is_none(), "{description}: {} is inline", String::from_utf8_lossy(name));
    }
}

fn assert_required_form_fonts(fonts: &Dict, description: &str) {
    for name in ["Helv", "TiRo", "Cour"] {
        assert!(fonts.contains(name.as_bytes()), "{description}: no {name}");
    }
}

fn assert_requested_font_shapes(doc: &Document, acro: &Dict, dr: &Object, fonts: &Dict, case: &FontShapeCase<'_>) {
    let base = |name: &[u8]| fonts.reference(name).and_then(|r| doc.get(r).as_dict().and_then(|f| f.name(b"BaseFont").map(<[u8]>::to_vec)));
    match case.helv {
        "inline" => assert_eq!(base(b"Helv").as_deref(), Some(&b"Arial"[..]), "{}", case.description),
        "object" => assert_eq!(fonts.reference(b"Helv"), Some(pdfcraft_cos::ObjRef::new(7, 0)), "{}", case.description),
        "dangling" => assert_eq!(fonts.reference(b"Helv"), Some(pdfcraft_cos::ObjRef::new(99, 0)), "{}", case.description),
        "null" => assert_eq!(fonts.get(b"Helv"), Some(&Object::Null), "{}", case.description),
        "number" => assert_eq!(fonts.get(b"Helv"), Some(&Object::Int(3)), "{}", case.description),
        _ => assert_eq!(base(b"Helv").as_deref(), Some(&b"Helvetica"[..]), "{}", case.description),
    }
    match case.mine {
        "inline" => assert_eq!(base(b"Mine").as_deref(), Some(&b"Symbol"[..]), "{}", case.description),
        "object" => assert_eq!(fonts.reference(b"Mine"), Some(pdfcraft_cos::ObjRef::new(8, 0)), "{}", case.description),
        _ => assert!(!fonts.contains(b"Mine"), "{}", case.description),
    }
    if case.dr == "object" {
        assert_eq!(acro.reference(b"DR"), Some(pdfcraft_cos::ObjRef::new(5, 0)), "{}: /DR stays its object", case.description);
    }
    if case.fonts == "object" {
        assert_eq!(dr.as_dict().unwrap().reference(b"Font"), Some(pdfcraft_cos::ObjRef::new(6, 0)), "{}: /Font stays its object", case.description);
    }
}

/// #3441 (review follow-up): filling a field converts the form's inline `/DR` fonts, so a form
/// an earlier PdfCraft made works in Acrobat once it has been filled here. Nothing is added. A
/// form a signature covers keeps `/DR` as the signer saw it, and a form whose fonts are objects
/// already leaves its `/DR` object unwritten.
#[test]
fn filling_a_field_makes_inline_form_fonts_objects_unless_the_form_is_signed() {
    let inline = "/Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>";
    let form = |signed: bool, dr: &str| {
        let sig = if signed { "<< /Type /Annot /Subtype /Widget /FT /Sig /T (sig) /V 7 0 R /Rect [0 0 0 0] /P 3 0 R >>" } else { "null" };
        let fields = if signed { "[5 0 R 6 0 R]" } else { "[5 0 R]" };
        document(&[
            "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
            "<< /Type /Page /Parent 2 0 R /Annots [5 0 R] >>".into(),
            format!("<< /Fields {fields} /DA (/Helv 0 Tf 0 g) /DR {dr} >>"),
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /DA (/Helv 12 Tf 0 g) /Rect [50 700 300 720] /P 3 0 R >>".into(),
            sig.into(),
            "<< /Type /Sig /Filter /Adobe.PPKLite /Contents <00> >>".into(),
            "<< /Font << /Helv 9 0 R >> >>".into(),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        ])
    };
    let mut doc = form(false, &format!("<< /Font << {inline} >> >>"));
    set_value(&mut doc, "name", &FieldValue::Text("Ada".into())).unwrap();
    let doc = reopen(&doc);
    let fonts = dr_fonts(&doc);
    assert!(fonts.reference(b"Helv").is_some(), "Helv became an object: {fonts:?}");
    assert_eq!(fonts.len(), 1, "nothing added: {fonts:?}");
    assert_eq!(field(&fields(&doc), "name").value, ["Ada"]);

    let mut doc = form(true, &format!("<< /Font << {inline} >> >>"));
    set_value(&mut doc, "name", &FieldValue::Text("Ada".into())).unwrap();
    let doc = reopen(&doc);
    assert!(dr_fonts(&doc).get(b"Helv").is_some_and(|h| h.as_dict().is_some()), "a signed form keeps /DR as it was");

    // An empty signature field signs nothing: the form is converted as an unsigned one.
    let mut doc = form(true, &format!("<< /Font << {inline} >> >>"));
    doc.update_dict(pdfcraft_cos::ObjRef::new(6, 0), |d| {
        d.remove(b"V");
    })
    .unwrap();
    set_value(&mut doc, "name", &FieldValue::Text("Ada".into())).unwrap();
    assert!(dr_fonts(&reopen(&doc)).reference(b"Helv").is_some(), "an unsigned signature field doesn't hold /DR back");

    let mut doc = form(false, "8 0 R");
    set_value(&mut doc, "name", &FieldValue::Text("Ada".into())).unwrap();
    assert!(!doc.modified_objects().contains(&8), "/DR unchanged: {:?}", doc.modified_objects());
}

/// #3441 (review follow-up): a signature value held by a parent field signs its kid too (`/V` is
/// inheritable, ISO 32000-2 Table 226), so the form still counts as signed and keeps its `/DR`.
#[test]
fn a_signature_value_on_a_parent_field_keeps_the_form_fonts_as_signed() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 8 0 R] >>".into(),
        "<< /Fields [5 0 R 6 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> >> >> >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /DA (/Helv 12 Tf 0 g) /Rect [50 700 300 720] /P 3 0 R >>".into(),
        "<< /FT /Sig /T (sig) /V 7 0 R /Kids [8 0 R] >>".into(),
        "<< /Type /Sig /Filter /Adobe.PPKLite /Contents <00> >>".into(),
        "<< /Type /Annot /Subtype /Widget /T (s1) /Parent 6 0 R /Rect [0 0 0 0] /P 3 0 R >>".into(),
    ]);
    let kid = pdfcraft_cos::ObjRef::new(8, 0);
    assert!(fields(&doc).iter().any(|f| f.obj == kid && f.kind == FieldKind::Signature), "the kid is the signature field");
    set_value(&mut doc, "name", &FieldValue::Text("Ada".into())).unwrap();
    let doc = reopen(&doc);
    assert!(dr_fonts(&doc).get(b"Helv").is_some_and(|h| h.as_dict().is_some()), "an inherited signature value keeps /DR as it was");
    assert_eq!(field(&fields(&doc), "name").value, ["Ada"]);
}

/// #3441 (review follow-up): a catalog that holds `/AcroForm` as a direct dictionary gets its
/// inline `/DR` fonts converted too when a field is filled.
#[test]
fn filling_a_field_converts_inline_fonts_of_a_direct_form_dictionary() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> >> >> >> >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [4 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /DA (/Helv 12 Tf 0 g) /Rect [50 700 300 720] /P 3 0 R >>".into(),
    ]);
    set_value(&mut doc, "name", &FieldValue::Text("Ada".into())).unwrap();
    let doc = reopen(&doc);
    let fonts = dr_fonts(&doc);
    assert!(fonts.reference(b"Helv").is_some(), "Helv became an object: {fonts:?}");
    assert_eq!(fonts.len(), 1, "nothing added: {fonts:?}");
    assert_eq!(field(&fields(&doc), "name").value, ["Ada"]);
}

/// #3926 / #3943 review: a password value can be inherited from an ancestor field or sit on a
/// separate widget. Clearing removes both; an ancestor's value shared with a non-password field
/// stays for that field, and the password field gets an empty value of its own instead.
#[test]
fn inherited_and_widget_password_values_are_cleared() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),                  // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),  // 2
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 9 0 R 11 0 R] >>".into(), // 3
        "<< /Fields [5 0 R 8 0 R 10 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),            // 4
        "<< /T (acct) /FT /Tx /Ff 8192 /V (secret1) /Kids [6 0 R] >>".into(),        // 5 flag and value inherited
        "<< /Type /Annot /Subtype /Widget /T (pin) /Parent 5 0 R /Rect [50 700 150 720] /P 3 0 R >>".into(), // 6
        "<< /Type /Annot /Subtype /Widget /Parent 8 0 R /V (secret3) /Rect [50 650 150 670] /P 3 0 R >>".into(), // 7 value on the widget
        "<< /FT /Tx /T (code) /Ff 8192 /Kids [7 0 R] >>".into(),                     // 8
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (pw) /Ff 8192 /Parent 10 0 R /Rect [50 600 150 620] /P 3 0 R >>".into(), // 9
        "<< /T (grp) /V (shared2) /Kids [9 0 R 11 0 R] >>".into(),                   // 10 shared with a plain field
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (plain) /Parent 10 0 R /Rect [50 550 150 570] /P 3 0 R >>".into(), // 11
    ];
    let mut doc = document(&objs);
    assert!(has_password_values(&doc));
    let value = |doc: &Document, n: &str| fields(doc).into_iter().find(|f| f.name == n).map(|f| f.value).unwrap_or_default();
    assert_eq!(value(&doc, "acct.pin"), ["secret1"], "inherited before");
    assert_eq!(clear_password_values(&mut doc).unwrap(), 3);
    assert!(!has_password_values(&doc));
    for n in ["acct.pin", "code", "grp.pw"] {
        assert!(value(&doc, n).iter().all(|v| v.is_empty()), "{n} cleared");
    }
    assert_eq!(value(&doc, "grp.plain"), ["shared2"], "the shared value stays for the plain field");
    let has_v = |doc: &Document, n: u32| doc.get(pdfcraft_cos::ObjRef { num: n, generation: 0 }).as_dict().is_some_and(|d| d.get(b"V").is_some());
    assert!(!has_v(&doc, 5), "an ancestor only password fields inherit from loses its value");
    assert!(!has_v(&doc, 7), "a widget's value is removed");
    assert!(has_v(&doc, 10), "a shared ancestor keeps its value");
}

/// #3943 review: a cleared password field saves as Acrobat saves it (black-box test). One with a
/// default value gets it back, and its appearance shows as many masking characters as the
/// default has, not as the typed password had; one without is left empty and draws none. The
/// default value and the scripts stay, and a field already at its default needs no clearing.
#[test]
fn a_cleared_password_field_returns_to_its_default_value() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),                 // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(), // 2
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R] >>".into(),       // 3
        "<< /Fields [6 0 R 7 0 R 8 0 R] /DA (/Helv 12 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(), // 4
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(), // 5
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (pw) /Ff 8192 /DV (DEF-1) /V (NEWPASS-77777) /AA << /K << /S /JavaScript /JS (1;) >> >> /Rect [50 700 250 720] /P 3 0 R >>".into(), // 6
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (pw3) /Ff 8192 /V (PW3-TYPED-9) /Rect [50 650 250 670] /P 3 0 R >>".into(), // 7
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (blank) /Ff 8192 /V [()] /Rect [50 600 250 620] /P 3 0 R >>".into(), // 8 holds nothing (an empty string in an array)
    ];
    let mut doc = document(&objs);
    assert_eq!(clear_password_values(&mut doc).unwrap(), 2);
    let all = fields(&doc);
    let (pw, pw3) = (field(&all, "pw"), field(&all, "pw3"));
    assert_eq!(pw.value, ["DEF-1"], "back to its default");
    assert_eq!(pw.default, ["DEF-1"], "the default stays");
    assert!(pw.actions.scripts.keystroke.is_some(), "the scripts stay");
    assert!(pw3.value.iter().all(|v| v.is_empty()), "no default: empty");
    let shown = ap(&doc, &pw.widgets[0]);
    assert!(shown.contains("(*****)") && !shown.contains("NEWPASS") && !shown.contains("******"), "{shown}");
    let shown3 = ap(&doc, &pw3.widgets[0]);
    assert!(!shown3.contains('*') && !shown3.contains("PW3"), "{shown3}");
    assert!(!has_password_values(&doc), "a field at its default holds no typed password");
    assert_eq!(clear_password_values(&mut doc).unwrap(), 0);
}

/// #3943 review: the quick check that skips forms without a Password field still sees one whose
/// widget is only on the page, not listed in `/Fields`; one that inherits the flag from a parent
/// that is not listed either; and one deeper in the field tree whose widget is on no page. Each
/// is alone in its own document, so each path of the check is needed.
#[test]
fn a_password_field_missing_from_the_field_list_is_still_cleared() {
    let form = |fields: &str, annots: &str, rest: &[&str]| {
        let mut objs: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
            format!("<< /Type /Page /Parent 2 0 R /Annots [{annots}] >>"),
            format!("<< /Fields [{fields}] /DA (/Helv 0 Tf 0 g) >>"),
        ];
        objs.extend(rest.iter().map(|o| o.to_string()));
        document(&objs)
    };
    let page_only =
        form("", "5 0 R", &["<< /Type /Annot /Subtype /Widget /FT /Tx /T (pin) /Ff 8192 /V (secret5) /Rect [50 700 150 720] /P 3 0 R >>"]);
    let inherited = form(
        "",
        "5 0 R",
        &[
            "<< /Type /Annot /Subtype /Widget /T (kid) /Parent 6 0 R /Rect [50 650 150 670] /P 3 0 R >>",
            "<< /FT /Tx /T (acct) /Ff 8192 /V (secret6) /Kids [5 0 R] >>",
        ],
    );
    let off_page = form(
        "5 0 R",
        "",
        &[
            "<< /T (grp) /Kids [6 0 R] >>",
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T (hidden) /Ff 8192 /V (secret7) /Parent 5 0 R /Rect [0 0 0 0] >>",
        ],
    );
    for (what, mut doc) in [("page only", page_only), ("inherited", inherited), ("on no page", off_page)] {
        assert!(has_password_values(&doc), "{what}");
        assert_eq!(clear_password_values(&mut doc).unwrap(), 1, "{what}");
        assert!(fields(&doc).iter().all(|f| f.value.iter().all(|v| v.is_empty())), "{what}: {:?}", fields(&doc));
    }
}

/// A password field nested beyond depth 32 (e.g. depth 35) is recognized by `has_password_flag`
/// and `has_password_values`, matching the field tree walk limit of 64.
#[test]
fn a_password_field_nested_beyond_depth_32_is_recognized() {
    let target_depth = 35;
    let leaf_obj_num = 5 + target_depth;
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        "<< /Fields [5 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
    ];
    for d in 0..target_depth {
        let obj_num = 5 + d;
        let next_obj_num = obj_num + 1;
        let parent_entry = if d == 0 { String::new() } else { format!(" /Parent {} 0 R", obj_num - 1) };
        objs.push(format!("<< /T (node{d}) /Kids [{next_obj_num} 0 R]{parent_entry} >>"));
    }
    objs.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (pass) /Ff 8192 /V (secret35) /Parent {} 0 R /Rect [50 600 150 620] /P 3 0 R >>",
        leaf_obj_num - 1
    ));
    let mut doc = document(&objs);
    assert!(has_password_flag(&doc));
    assert!(has_password_values(&doc));
    assert_eq!(clear_password_values(&mut doc).unwrap(), 1);
    assert!(!has_password_values(&doc));
}

/// A password field whose widget is reachable through a page's Annots and whose inherited Password
/// flag is deeper than 32 levels is recognized by `has_password_flag`.
#[test]
fn a_page_widget_inheriting_password_flag_beyond_depth_32_is_recognized() {
    let target_depth = 35;
    let leaf_obj_num = 5 + target_depth;
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        format!("<< /Type /Page /Parent 2 0 R /Annots [{leaf_obj_num} 0 R] >>"),
        "<< /Fields [5 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
    ];
    for d in 0..target_depth {
        let obj_num = 5 + d;
        let next_obj_num = obj_num + 1;
        let parent_entry = if d == 0 { String::new() } else { format!(" /Parent {} 0 R", obj_num - 1) };
        let ff_entry = if d == 0 { " /Ff 8192" } else { "" };
        objs.push(format!("<< /T (node{d}){ff_entry} /Kids [{next_obj_num} 0 R]{parent_entry} >>"));
    }
    objs.push(format!(
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (pass) /V (secret_chain) /Parent {} 0 R /Rect [50 600 150 620] /P 3 0 R >>",
        leaf_obj_num - 1
    ));
    let mut doc = document(&objs);
    assert!(has_password_flag(&doc));
    assert!(has_password_values(&doc));
    assert_eq!(clear_password_values(&mut doc).unwrap(), 1);
    assert!(!has_password_values(&doc));
}

/// A field reachable both near the top of the tree and at the end of a long branch: the field
/// walk reaches it near the top and reads the password field below it, so the quick check must
/// not stop at the long branch's depth limit and conclude there is none. The password field's
/// widget is on the page but names no `/Parent`, so the page widgets alone don't find it either.
#[test]
fn a_password_field_past_the_depth_limit_on_one_branch_is_still_found() {
    let chain = 64;
    let x = 6 + chain; // the shared field
    let y = x + 1; // the password field
    let w = y + 1; // its widget
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        format!("<< /Type /Page /Parent 2 0 R /Annots [{w} 0 R] >>"),
        "<< /Fields [5 0 R 6 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
        format!("<< /T (short) /Kids [{x} 0 R] >>"),
    ];
    for d in 0..chain {
        let next = if d + 1 == chain { x } else { 7 + d };
        objs.push(format!("<< /T (n{d}) /Kids [{next} 0 R] >>"));
    }
    objs.push(format!("<< /T (shared) /Kids [{y} 0 R] >>"));
    objs.push(format!("<< /FT /Tx /T (pin) /Ff 8192 /V (deepsecret) /Kids [{w} 0 R] >>"));
    objs.push("<< /Type /Annot /Subtype /Widget /Rect [50 600 150 620] /P 3 0 R >>".into());
    let mut doc = document(&objs);
    assert!(fields(&doc).iter().any(|f| f.has(flags::PASSWORD)), "the field walk reads the password field");
    assert!(has_password_flag(&doc));
    assert!(has_password_values(&doc));
    assert_eq!(clear_password_values(&mut doc).unwrap(), 1);
    assert!(!has_password_values(&doc));
}

/// A password field below an unlisted field whose other widget is on the page: the field walk
/// adopts the whole unlisted field from that widget, so the quick check looks below it too.
#[test]
fn a_password_field_below_an_adopted_page_field_is_found() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [] /DA (/Helv 0 Tf 0 g) >>".into(),
        "<< /T (grp) /Kids [6 0 R 7 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Parent 5 0 R /Rect [50 700 150 720] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (pin) /Ff 8192 /V (secret8) /Parent 5 0 R /Rect [0 0 0 0] >>".into(),
    ]);
    assert!(fields(&doc).iter().any(|f| f.has(flags::PASSWORD)), "the field walk adopts the password field");
    assert!(has_password_flag(&doc));
    assert!(has_password_values(&doc));
    assert_eq!(clear_password_values(&mut doc).unwrap(), 1);
    assert!(!has_password_values(&doc));
}

/// A nameless widget listed in `/Fields` and on no page, whose `/Parent` is an unlisted password
/// field: the field walk adopts the parent, so the quick check follows the entry's `/Parent` too.
#[test]
fn a_password_parent_of_a_nameless_fields_entry_is_found() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        "<< /Fields [6 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
        "<< /T (pin) /FT /Tx /Ff 8192 /V (secret8) /Kids [6 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /Rect [0 0 0 0] >>".into(),
    ]);
    assert!(fields(&doc).iter().any(|f| f.has(flags::PASSWORD) && f.value.iter().any(|v| v == "secret8")), "the field walk reads the parent");
    assert!(has_password_flag(&doc));
    assert_eq!(clear_password_values(&mut doc).unwrap(), 1);
}

/// #4018: a value that doesn't fit its box at the field's font size is reported (it is drawn cut
/// at the box). An auto-sized field shrinks to fit, and a short or empty value fits.
#[test]
fn a_value_wider_or_taller_than_its_box_is_reported() {
    let long = "Doe, Jane (represented by John Doe)";
    let field = |name: &str, rect: &str, extra: &str, value: &str| {
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /V ({value}) /Rect [{rect}] /P 3 0 R {extra} >>")
    };
    let doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R] >>".into(),
        "<< /Fields [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R] /DA (/Helv 12 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        field("single", "50 700 190 718", "", long),
        field("multi", "50 650 190 668", "/Ff 4096", long),
        field("auto", "50 600 190 618", "/DA (/Helv 0 Tf 0 g)", long),
        field("wide", "50 550 350 568", "", long),
        field("short", "50 500 190 518", "/Ff 4096", "Ada"),
    ]);
    let overflow = |name: &str| {
        let f = fields(&doc).into_iter().find(|f| f.name == name).unwrap();
        appearance::value_overflow(&doc, &f, &f.widgets[0])
    };
    match overflow("single") {
        Some(appearance::Overflow::Wide { width, room, size }) => {
            assert_eq!(size, 12.0);
            assert!((width - 201.4).abs() < 1.0 && room < 140.0, "{width} in {room}");
        }
        other => panic!("single: {other:?}"),
    }
    assert_eq!(overflow("multi"), Some(appearance::Overflow::Tall { lines: 2, room: 1, size: 12.0 }));
    assert_eq!(overflow("auto"), None, "auto size shrinks to fit");
    assert_eq!(overflow("wide"), None);
    assert_eq!(overflow("short"), None);
}

/// #4018: a single line taller than its box is cut at the top and bottom, and a character wider
/// than a multiline box is a line of its own that is still cut at the sides; both are reported.
/// An empty value draws nothing, so nothing is cut however small the box.
#[test]
fn a_line_taller_than_its_box_or_a_character_wider_than_it_is_reported() {
    let field = |name: &str, rect: &str, extra: &str, value: &str| {
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /V ({value}) /Rect [{rect}] /P 3 0 R {extra} >>")
    };
    let doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R] >>".into(),
        "<< /Fields [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R] /DA (/Helv 12 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        field("low", "50 700 190 708", "", "Ada"),
        field("comb", "50 650 190 658", "/Ff 16777216 /MaxLen 5", "Ada"),
        field("narrow", "50 500 56 560", "/Ff 4096", "WW"),
        field("roomy", "50 400 190 418", "", "Ada"),
        field("empty", "50 350 190 358", "", ""),
        field("empty-multi", "50 300 190 304", "/Ff 4096", ""),
    ]);
    let overflow = |name: &str| {
        let f = fields(&doc).into_iter().find(|f| f.name == name).unwrap();
        appearance::value_overflow(&doc, &f, &f.widgets[0])
    };
    for name in ["low", "comb"] {
        match overflow(name) {
            Some(o @ appearance::Overflow::High { height, room, size }) => {
                assert_eq!(size, 12.0);
                assert!((height - 11.1).abs() < 0.01 && room <= 8.0, "{name}: {height} in {room}");
                assert!(o.to_string().starts_with("the value does not fit: 11.1 pt high at 12 pt"), "{o}");
            }
            other => panic!("{name}: {other:?}"),
        }
    }
    match overflow("narrow") {
        Some(appearance::Overflow::Wide { width, room, size }) => {
            assert_eq!(size, 12.0);
            assert!(width > room && (width - 11.32).abs() < 0.1, "{width} in {room}");
        }
        other => panic!("narrow: {other:?}"),
    }
    assert_eq!(overflow("roomy"), None);
    assert_eq!(overflow("empty"), None);
    assert_eq!(overflow("empty-multi"), None);
}

/// Check boxes, radio buttons and push buttons whose file gives them no appearance, a comb field,
/// a combo box and a list box, for the display copy.
fn left_buttons() -> Document {
    let widget = |n: &str, rest: &str| format!("<< /Type /Annot /Subtype /Widget /T ({n}) /F 4 /P 3 0 R {rest} >>");
    document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R 12 0 R 13 0 R 14 0 R 15 0 R 16 0 R 17 0 R 18 0 R] >>".into(),
        "<< /Fields [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R 12 0 R 13 0 R 14 0 R 15 0 R 16 0 R 17 0 R 18 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        widget("i", "/FT /Btn /V /Yes /AS /Yes /DA (/ZaDb 0 Tf 0 g) /MK << /CA (4) /BC [0 0 0] >> /Rect [50 700 74 724]"), // 6
        widget("j", "/FT /Btn /V /Yes /AS /Yes /DA (/ZaDb 0 Tf 0 0 1 rg) /MK << /CA (l) /BC [0 0 0] >> /Rect [100 700 124 724]"),
        widget("k", "/FT /Btn /V /Yes /AS /Yes /DA (/ZaDb 0 Tf 1 0 0 rg) /MK << /CA (8) /BC [0 0 0] >> /Rect [150 700 174 724]"),
        widget("l", "/FT /Btn /V /Yes /AS /Yes /DA (/ZaDb 9 Tf 0 g) /MK << /CA (H) /BC [0 0 0] /BG [1 1 0] >> /Rect [200 700 224 724]"),
        widget("off", "/FT /Btn /V /Off /AS /Off /DA (/ZaDb 0 Tf 0 g) /MK << /CA (4) /BC [0 0 0] >> /Rect [250 700 274 724]"), // 10
        widget("radio", "/FT /Btn /Ff 32768 /V /A /AS /A /DA (/ZaDb 0 Tf 0 g) /MK << /BC [0 0 0] >> /Rect [300 700 324 724]"),
        widget(
            "o",
            "/FT /Btn /Ff 65536 /DA (/Helv 12 Tf 0 g) /MK << /CA (Press me) /BG [0.8 0.8 0.8] /BC [0 0 0] >> /BS << /W 2 /S /B >> /Rect [50 600 170 624]",
        ),
        widget("own", "/FT /Btn /V /Yes /AS /Yes /MK << /CA (4) /BC [0 0 0] >> /Rect [350 700 374 724] /AP << /N << /Yes 19 0 R /Off 19 0 R >> >>"),
        widget("half", "/FT /Btn /V /Yes /AS /Yes /DA (/ZaDb 0 Tf 0 g) /MK << /CA (8) >> /Rect [400 700 424 724] /AP << /N << /Off 19 0 R >> >>"),
        widget("bad", "/FT /Btn /V /Yes /AS /Yes /DA (/ZaDb nan Tf 1 x rg) /MK << /CA 42 /BC [(no) /Name] /BG 7 >> /BS << /W -3 >> /Rect [450 700 474 724]"), // 15
        widget("d", "/FT /Tx /Ff 16777216 /MaxLen 6 /V (ABC123) /DA (/Helv 12 Tf 0 g) /MK << /BC [0 0 1] >> /Rect [50 500 170 524]"),
        widget("m", "/FT /Ch /Ff 131072 /Opt [(Apple) (Banana)] /V (Banana) /Q 2 /DA (/Helv 12 Tf 0 g) /MK << /BC [0 0 0] >> /Rect [50 400 170 424]"),
        widget("n", "/FT /Ch /Opt [(One) (Two)] /V (Two) /DA (/Helv 11 Tf 0 g) /MK << /BC [0 0 0] >> /Rect [200 400 320 460]"),
        "<< /Length 4 >>\nstream\nq\nQ\nendstream".into(), // 19
    ])
}

/// The appearance stream of widget `w` in `state` (a check box's `/AP /N /<state>`).
fn state_ap(doc: &Document, w: &Widget, state: &str) -> String {
    let wd = doc.get(w.obj).as_dict().cloned().unwrap();
    let ap = doc.resolve(wd.get(b"AP").unwrap()).as_dict().cloned().unwrap();
    let n = doc.resolve(ap.get(b"N").unwrap()).as_dict().cloned().unwrap();
    let r = n.reference(state.as_bytes()).expect("the state's appearance");
    let Object::Stream(s) = &*doc.get(r) else { panic!("a stream") };
    String::from_utf8_lossy(&s.decoded().unwrap()).into_owned()
}

/// The decoded appearance PdfCraft would save for text or choice field `name` of `doc`.
fn saved_look(doc: &Document, name: &str) -> String {
    let all = fields(doc);
    let f = field(&all, name);
    String::from_utf8_lossy(&appearance::field_appearance(doc, f, &f.widgets[0], &f.value).decoded().unwrap()).into_owned()
}

/// ISO 32000-2 Table 192 and 12.7.5.2.3: a check box with no appearance shows its `/MK /BC`
/// border and, when on, its caption `/MK /CA` as a ZapfDingbats character in the `/DA` colour,
/// sized to the box when the `/DA` size is 0.
#[test]
fn check_boxes_without_an_appearance_show_their_caption_symbol() {
    let doc = left_buttons();
    let copy = with_field_appearances(&doc).expect("buttons to draw");
    let all = fields(&copy);
    for (name, symbol, colour) in [("i", "(4) Tj", "0 g"), ("j", "(l) Tj", "0 0 1 rg"), ("k", "(8) Tj", "1 0 0 rg"), ("l", "(H) Tj", "0 g")] {
        let shown = state_ap(&copy, &field(&all, name).widgets[0], "Yes");
        assert!(shown.contains(symbol), "{name}: {shown}");
        assert!(shown.contains(&format!("{colour}\n")), "{name} in its colour: {shown}");
        assert!(shown.contains("0 0 0 RG\n1 w\n0.5 0.5 23 23 re S"), "{name} has its border: {shown}");
    }
    // A /DA size is kept; the automatic one fills the box inside the border.
    let l = state_ap(&copy, &field(&all, "l").widgets[0], "Yes");
    assert!(l.contains("/ZaDb 9 Tf") && l.contains("1 1 0 rg\n0 0 24 24 re f"), "{l}");
    let i = state_ap(&copy, &field(&all, "i").widgets[0], "Yes");
    let size: f64 = i.split("/ZaDb ").nth(1).and_then(|s| s.split(' ').next()).and_then(|s| s.parse().ok()).unwrap();
    assert!((18.0..=26.0).contains(&size), "{size}");
    let w = copy.get(field(&all, "i").widgets[0].obj);
    let ap = copy.resolve(w.as_dict().unwrap().get(b"AP").unwrap());
    let n = copy.resolve(ap.as_dict().unwrap().get(b"N").unwrap());
    let Object::Stream(s) = &*copy.get(n.as_dict().unwrap().reference(b"Yes").unwrap()) else { panic!() };
    let font = s.dict.get(b"Resources").and_then(|r| r.as_dict()).and_then(|r| r.get(b"Font")).and_then(|f| f.as_dict()).and_then(|f| f.get(b"ZaDb"));
    assert_eq!(font.and_then(|f| f.as_dict()).and_then(|f| f.name(b"BaseFont")), Some(&b"ZapfDingbats"[..]), "a standard-14 font, no program");
}

/// An Off check box shows only its border, a radio button without a caption a dot (`l`), a box
/// whose file has only an Off look gets an on look, and one with its own look keeps it.
#[test]
fn button_states_without_an_appearance() {
    let doc = left_buttons();
    let copy = with_field_appearances(&doc).expect("buttons to draw");
    let all = fields(&copy);
    let off = state_ap(&copy, &field(&all, "off").widgets[0], "Off");
    assert!(off.contains("re S") && !off.contains("Tj"), "{off}");
    assert!(state_ap(&copy, &field(&all, "radio").widgets[0], "A").contains("(l) Tj"));
    assert!(state_ap(&copy, &field(&all, "half").widgets[0], "Yes").contains("(8) Tj"));
    let own = |d: &Document| d.get(field(&fields(d), "own").widgets[0].obj).as_dict().and_then(|w| w.get(b"AP").cloned());
    assert_eq!(own(&copy), own(&doc), "a check box with its own look keeps it");
    // Nonsense in /MK, /DA and /BS: the default symbol, no border, and no panic.
    let bad = state_ap(&copy, &field(&all, "bad").widgets[0], "Yes");
    assert!(bad.contains("(4) Tj") && !bad.contains("re S"), "{bad}");
    // The document itself is untouched.
    assert!(doc.get(field(&fields(&doc), "i").widgets[0].obj).as_dict().is_some_and(|w| !w.contains(b"AP")));
}

/// Table 192 and Table 168: a push button with no appearance shows its `/MK /BG` background, its
/// beveled `/MK /BC` border in the `/BS` width, and its caption `/MK /CA` centred.
#[test]
fn push_buttons_without_an_appearance_show_their_caption_and_frame() {
    let copy = with_field_appearances(&left_buttons()).expect("buttons to draw");
    let shown = ap(&copy, &field(&fields(&copy), "o").widgets[0]);
    for part in ["0.8 0.8 0.8 rg\n0 0 120 24 re f", "0 0 0 RG\n2 w\n1 1 118 22 re S", "1 g\n", "0.5 g\n", "(Press me) Tj", "/Helv 12.00 Tf"] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
}

/// ISO 32000-2 Table 228, Comb: the field is divided into MaxLen equally spaced positions, and a
/// bordered comb field shows them: MaxLen - 1 lines in the border colour, in its saved look too.
#[test]
fn comb_fields_show_their_cells() {
    let mut doc = left_buttons();
    let shown = saved_look(&doc, "d");
    let lines: Vec<&str> = shown.lines().filter(|l| l.ends_with(" l") && l.contains(" 1 m ")).collect();
    assert_eq!(lines, ["20 1 m 20 23 l", "40 1 m 40 23 l", "60 1 m 60 23 l", "80 1 m 80 23 l", "100 1 m 100 23 l"], "{shown}");
    assert!(shown.contains("0 0 1 RG\n1 w\n20 1 m"), "in the border colour: {shown}");
    // Past the cap no lines, and a huge MaxLen is no trouble; without a border, none either.
    let r = field(&fields(&doc), "d").widgets[0].obj;
    doc.update_dict(r, |w| w.set(b"MaxLen".to_vec(), Object::Int(1 << 40))).unwrap();
    let huge = saved_look(&doc, "d");
    assert!(!huge.contains(" 1 m ") && huge.contains("(A) Tj"), "{huge}");
    doc.update_dict(r, |w| {
        w.set(b"MaxLen".to_vec(), Object::Int(6));
        w.remove(b"MK");
    })
    .unwrap();
    let plain = saved_look(&doc, "d");
    assert!(!plain.contains(" m ") && plain.contains("(A) Tj"), "{plain}");
}

/// The characters a generated appearance draws, each with the comb cell (of `cell` points) its
/// `Tm` starts in, and how far the glyph sits off that cell's centre.
fn comb_cells_drawn(shown: &str, cell: f64) -> Vec<(char, usize, f64)> {
    shown
        .lines()
        .filter_map(|l| {
            let (tm, rest) = l.split_once(" Tm (")?;
            let x: f64 = tm.split_whitespace().nth(4)?.parse().ok()?;
            let ch = rest.strip_suffix(") Tj")?.chars().next()?;
            let w = pdfcraft_fonts::helvetica_width(&ch.to_string(), 12.0);
            let i = (x / cell).floor() as usize;
            Some((ch, i, x + w / 2.0 - cell * (i as f64 + 0.5)))
        })
        .collect()
}

/// ISO 32000-2 12.7.4.3 Table 228 (Q) and 12.7.5.3 Table 231 (Comb): the text of a comb field is
/// laid out into its MaxLen combs as its quadding says. Left starts at the first comb, centred at
/// comb ⌊(MaxLen − len) / 2⌋ and right-aligned at MaxLen − len, each character centred in its
/// comb. A full field, and one whose value runs past MaxLen (only the first MaxLen characters are
/// drawn), start at the first comb whatever the quadding, and a MaxLen of 0 is no comb field and
/// draws its text whole.
#[test]
fn comb_fields_place_their_text_by_their_quadding() {
    // Each widget is 100 x 20 pt with no border: ten 10 pt combs at /MaxLen 10.
    let tx = |name: &str, q: &str, max: i32, v: &str, top: i32| {
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /DA (/Helv 12 Tf 0 g) /Ff {} /MaxLen {max} {q} /V ({v}) /Rect [50 {} 150 {top}] /P 3 0 R >>",
            flags::COMB,
            top - 20
        )
    };
    let rows = [
        ("left", "/Q 0", 10, "ABC"),
        ("unset", "", 10, "ABC"),
        ("centre", "/Q 1", 10, "ABC"),
        ("centre-even", "/Q 1", 10, "ABCD"),
        ("right", "/Q 2", 10, "ABC"),
        ("full", "/Q 2", 10, "ABCDEFGHIJ"),
        ("long", "/Q 1", 10, "ABCDEFGHIJKL"),
        ("odd-q", "/Q 7", 10, "ABC"),
        ("empty", "/Q 2", 10, ""),
        ("zero", "/Q 2", 0, "ABC"),
    ];
    let refs: Vec<String> = (0..rows.len()).map(|i| format!("{} 0 R", i + 6)).collect();
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        format!("<< /Type /Page /Parent 2 0 R /Annots [{}] >>", refs.join(" ")),
        format!("<< /Fields [{}] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>", refs.join(" ")),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    ];
    objs.extend(rows.iter().enumerate().map(|(i, (name, q, max, v))| tx(name, q, *max, v, 780 - 30 * i as i32)));
    let doc = document(&objs);
    let cells_of = |name: &str| -> Vec<(char, usize)> {
        let drawn = comb_cells_drawn(&saved_look(&doc, name), 10.0);
        for (ch, i, off) in &drawn {
            assert!(off.abs() < 0.01, "{name}: {ch} off the centre of comb {i} by {off}");
        }
        drawn.into_iter().map(|(ch, i, _)| (ch, i)).collect()
    };
    let from = |s: &str, first: usize| -> Vec<(char, usize)> { s.chars().enumerate().map(|(i, c)| (c, first + i)).collect() };
    assert_eq!(cells_of("left"), from("ABC", 0));
    assert_eq!(cells_of("unset"), from("ABC", 0));
    assert_eq!(cells_of("odd-q"), from("ABC", 0), "an unknown quadding is left");
    assert_eq!(cells_of("centre"), from("ABC", 3), "⌊(10 − 3) / 2⌋");
    assert_eq!(cells_of("centre-even"), from("ABCD", 3));
    assert_eq!(cells_of("right"), from("ABC", 7));
    assert_eq!(cells_of("full"), from("ABCDEFGHIJ", 0));
    assert_eq!(cells_of("long"), from("ABCDEFGHIJ", 0), "past MaxLen is not drawn");
    assert!(cells_of("empty").is_empty());
    // MaxLen 0: no combs, the value drawn whole.
    let zero = saved_look(&doc, "zero");
    assert!(zero.contains("(ABC) Tj"), "{zero}");
}

/// Check boxes and radio buttons with an `/MK` look and appearances of their own, in a form that
/// sets `/NeedAppearances` (`need`) or not.
fn mk_buttons(need: bool) -> Document {
    let flag = if need { "/NeedAppearances true " } else { "" };
    let widget = |n: &str, rest: &str| format!("<< /Type /Annot /Subtype /Widget /FT /Btn /T ({n}) /F 4 /P 3 0 R {rest} >>");
    let states = |on: &str| format!("/AP << /N << /{on} 15 0 R /Off 16 0 R >> >>");
    document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R 12 0 R 13 0 R 14 0 R] >>".into(),
        format!(
            "<< /Fields [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R 12 0 R 13 0 R 14 0 R] {flag}/DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>"
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        widget("check", &format!("/V /Yes /AS /Yes /DA (/Helv 0 Tf 0 g) /MK << /BC [0 0 0] /CA (4) >> /Rect [50 700 74 724] {}", states("Yes"))), // 6
        widget("cross", &format!("/V /Yes /AS /Yes /DA (/ZaDb 0 Tf 1 0 0 rg) /MK << /CA (8) >> /Rect [100 700 124 724] {}", states("Yes"))),
        widget("diamond", &format!("/V /Yes /AS /Yes /MK << /CA (u) /BG [1 1 0] >> /Rect [150 700 174 724] {}", states("Yes"))),
        widget("square", &format!("/V /Yes /AS /Yes /MK << /CA (n) >> /Rect [200 700 224 724] {}", states("Yes"))),
        widget("star", &format!("/V /Yes /AS /Yes /MK << /CA (H) >> /Rect [250 700 274 724] {}", states("Yes"))), // 10
        widget("off", &format!("/V /Off /AS /Off /MK << /BC [0 0 0] /CA (4) >> /Rect [300 700 324 724] {}", states("Yes"))),
        widget("radio", &format!("/Ff 32768 /V /B /MK << /BC [0 0 1] /CA (l) >> /Rect [350 700 374 724] {}", states("B"))),
        widget("plain", &format!("/V /Yes /AS /Yes /Rect [400 700 424 724] {}", states("Yes"))),
        widget(
            "odd",
            &format!(
                "/V /Yes /AS /Yes /DA (/ZaDb nan Tf 1 x rg) /MK << /CA 42 /BC [(no) /Name] /BG 7 >> /BS << /W -3 >> /Rect [450 700 474 724] {}",
                states("Yes")
            ),
        ),
        "<< /Length 24 >>\nstream\n0 g 4 4 16 16 re f\nendstream".into(), // 15: a filled square
        "<< /Length 4 >>\nstream\nq\nQ\nendstream".into(),
    ])
}

/// ISO 32000-2 Table 224 (`/NeedAppearances`) and Table 192 (`/MK /CA`): a form that leaves its
/// appearances to the viewer shows each check box and radio button with an `/MK` drawn from it,
/// over the appearance the file carries: the caption's ZapfDingbats symbol in the `/DA` colour
/// when on, only the border when off. A widget with no `/MK` keeps its own; the file is untouched.
#[test]
fn need_appearances_draws_check_boxes_and_radio_buttons_from_their_captions() {
    let doc = mk_buttons(true);
    let copy = with_field_appearances(&doc).expect("buttons to draw");
    let all = fields(&copy);
    for (name, state, symbol, colour) in [
        ("check", "Yes", "(4) Tj", "0 g"),
        ("cross", "Yes", "(8) Tj", "1 0 0 rg"),
        ("diamond", "Yes", "(u) Tj", "0 g"),
        ("square", "Yes", "(n) Tj", "0 g"),
        ("star", "Yes", "(H) Tj", "0 g"),
        ("radio", "B", "(l) Tj", "0 g"),
    ] {
        let shown = state_ap(&copy, &field(&all, name).widgets[0], state);
        assert!(shown.contains(symbol) && shown.contains(&format!("{colour}\n")), "{name}: {shown}");
        assert!(!shown.contains("4 4 16 16 re f"), "{name} is not the file's filled square: {shown}");
    }
    let check = state_ap(&copy, &field(&all, "check").widgets[0], "Yes");
    assert!(check.contains("0 0 0 RG\n1 w\n0.5 0.5 23 23 re S"), "the /BC border: {check}");
    assert!(state_ap(&copy, &field(&all, "diamond").widgets[0], "Yes").contains("1 1 0 rg\n0 0 24 24 re f"), "the /BG background");
    assert!(state_ap(&copy, &field(&all, "radio").widgets[0], "B").contains("0 0 1 RG"), "the radio's own border");
    let off = state_ap(&copy, &field(&all, "off").widgets[0], "Off");
    assert!(off.contains("re S") && !off.contains("Tj"), "off: only the border: {off}");
    // Nonsense in /MK, /DA and /BS: the default check, no border, and no panic.
    let odd = state_ap(&copy, &field(&all, "odd").widgets[0], "Yes");
    assert!(odd.contains("(4) Tj") && !odd.contains("re S"), "{odd}");
    let own = |d: &Document, name: &str| d.get(field(&fields(d), name).widgets[0].obj).as_dict().and_then(|w| w.get(b"AP").cloned());
    assert_eq!(own(&copy, "plain"), own(&doc, "plain"), "a box without /MK keeps its own look");
    assert_eq!(state_ap(&doc, &field(&fields(&doc), "check").widgets[0], "Yes").trim_end(), "0 g 4 4 16 16 re f", "the file is untouched");
}

/// Without `/NeedAppearances` the file's own check box and radio button appearances are shown
/// as they are, `/MK` or not: no copy is needed.
#[test]
fn without_need_appearances_buttons_keep_their_own_appearances() {
    assert!(with_field_appearances(&mk_buttons(false)).is_none());
}

/// A form for filling many values at once: two summed fields and their calculated total, a
/// name two field dictionaries share, a check box, a radio group, a list and a read-only field.
fn batch_form() -> Document {
    let tx = |name: &str, y: u32, rest: &str| {
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({name}) /Rect [50 {y} 250 {}] /P 3 0 R {rest} >>", y + 20)
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 12 0 R 13 0 R 14 0 R 17 0 R] >>".into(),
        "<< /Fields [5 0 R 6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R 14 0 R 17 0 R] /CO [7 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 15 0 R >> >> >>"
            .into(),
        tx("a", 700, "/V (1)"),
        tx("b", 660, ""),
        tx("total", 620, r#"/AA << /C << /S /JavaScript /JS (AFSimple_Calculate\("SUM", new Array\("a", "b"\)\);) >> >>"#),
        tx("dup", 580, ""),
        tx("dup", 540, ""),
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (agree) /V /Off /AS /Off /Rect [300 700 315 715] /P 3 0 R >>".into(),
        "<< /FT /Btn /T (size) /Ff 49152 /Kids [12 0 R 13 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /Parent 11 0 R /AS /Off /Rect [300 650 315 665] /P 3 0 R /AP << /N << /S 16 0 R /Off 16 0 R >> >> >>"
            .into(),
        "<< /Type /Annot /Subtype /Widget /Parent 11 0 R /AS /Off /Rect [330 650 345 665] /P 3 0 R /AP << /N << /L 16 0 R /Off 16 0 R >> >> >>"
            .into(),
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (country) /Ff 131072 /Opt [[(ca) (Canada)] [(fr) (France)]] /Rect [300 600 450 620] /P 3 0 R >>"
            .into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Length 0 >>\nstream\n\nendstream".into(),
        tx("locked", 500, "/Ff 1 /V (kept)"),
    ];
    document(&objs)
}

/// What a filled form shows: every field as read, and each widget's drawn appearance.
fn filled(doc: &Document) -> (Vec<Field>, Vec<String>) {
    let all = fields(doc);
    let looks = all
        .iter()
        .flat_map(|f| &f.widgets)
        .map(|w| {
            let wd = doc.get(w.obj).as_dict().cloned().unwrap_or_default();
            let n = wd.get(b"AP").map(|a| doc.resolve(a)).and_then(|a| a.as_dict().and_then(|a| a.get(b"N").cloned()));
            match n.map(|n| doc.resolve(&n)) {
                Some(n) => match &*n {
                    Object::Stream(s) => String::from_utf8_lossy(&s.decoded().unwrap_or_default()).into_owned(),
                    other => format!("{other:?}").chars().filter(|c| !c.is_ascii_digit()).collect(),
                },
                None => String::new(),
            }
        })
        .collect();
    (all, looks)
}

/// Filling values in one batch leaves the form as filling them one by one does: the values,
/// the twin of a shared name, the calculated total and every widget's appearance; a name given
/// twice ends with its last value, and is checked against the value it took earlier in the batch;
/// and each value fails as it would on its own.
#[test]
fn set_values_fills_as_set_value_does_one_by_one() {
    let values: Vec<(String, FieldValue)> = vec![
        ("a".into(), FieldValue::Text("2".into())),
        ("b".into(), FieldValue::Text("3".into())),
        ("dup".into(), FieldValue::Text("shared".into())),
        ("agree".into(), FieldValue::Check(true)),
        ("size".into(), FieldValue::Radio(Some("L".into()))),
        ("country".into(), FieldValue::Choice(vec!["fr".into()])),
        ("nowhere".into(), FieldValue::Text("x".into())),
        ("locked".into(), FieldValue::Text("changed".into())),
        ("size".into(), FieldValue::Radio(Some("XL".into()))),
        ("dup".into(), FieldValue::Text("again".into())),
        ("a".into(), FieldValue::Text("10".into())),
        // Refused only because the batch already selected L: the group keeps one selected.
        ("size".into(), FieldValue::Radio(None)),
    ];
    let mut one_by_one = batch_form();
    let expected: Vec<Result<(), FormError>> = values.iter().map(|(n, v)| set_value(&mut one_by_one, n, v)).collect();
    let mut batch = batch_form();
    let results = set_values(&mut batch, &values).expect("recalculates");
    assert_eq!(results, expected);
    assert_eq!(
        results.iter().filter(|r| r.is_err()).count(),
        4,
        "the unknown name, the read-only field, the unknown option and clearing the group fail: {results:?}"
    );
    let (all, looks) = filled(&batch);
    assert_eq!((all.clone(), looks), filled(&one_by_one));
    assert_eq!(field(&all, "total").value, ["13"], "recalculated once, after the last value");
    assert!(all.iter().filter(|f| f.name == "dup").all(|f| f.value == ["again"]), "both dup fields take the last value");
    // And as saved.
    assert_eq!(filled(&reopen(&batch)), filled(&reopen(&one_by_one)));
}

/// A form without fields refuses each value, and an empty batch changes nothing.
#[test]
fn set_values_without_a_form_or_values() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
    ]);
    let r = set_values(&mut doc, &[("a".into(), FieldValue::Text("1".into()))]).unwrap();
    assert_eq!(r, vec![Err(FormError::NoForm)]);
    let mut form = batch_form();
    assert_eq!(set_values(&mut form, &[]).unwrap(), Vec::new());
    assert!(!form.is_modified());
    // Nothing filled, nothing recalculated: the total stays as the file has it.
    let r = set_values(&mut form, &[("nowhere".into(), FieldValue::Text("1".into()))]).unwrap();
    assert_eq!(r, vec![Err(FormError::NoSuchField("nowhere".into()))]);
    assert!(field(&fields(&form), "total").value.is_empty() && !form.is_modified());
}

/// Filling many fields reads the form a fixed number of times, not once or twice per field
/// (which took minutes to open a form with thousands of fields whose XFA data was filled in
/// elsewhere).
#[test]
fn set_values_reads_the_form_once_not_per_value() {
    let n: u32 = 60;
    let mut objs: Vec<String> =
        vec!["<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(), "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into()];
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", i + 5)).collect();
    objs.push(format!("<< /Type /Page /Parent 2 0 R /Annots [{}] >>", kids.join(" ")));
    objs.push(format!("<< /Fields [{}] /DA (/Helv 10 Tf 0 g) >>", kids.join(" ")));
    for i in 0..n {
        objs.push(format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T (f{i}) /Rect [50 {y} 250 {top}] /P 3 0 R >>", y = 10 * i, top = 10 * i + 10));
    }
    let mut doc = document(&objs);
    let values: Vec<(String, FieldValue)> = (0..n).map(|i| (format!("f{i}"), FieldValue::Text(format!("v{i}")))).collect();
    let before = form_reads();
    let results = set_values(&mut doc, &values).unwrap();
    let reads = form_reads() - before;
    assert!(results.iter().all(Result::is_ok));
    // One reading to fill, one to recalculate.
    assert!(reads <= 2, "{reads} readings of the form for {n} values");
    assert!(fields(&doc).iter().all(|f| f.value == [format!("v{}", &f.name[1..])]));
    // A name filled again is read again, once: f0 and f1 again cost one more reading.
    let again: Vec<(String, FieldValue)> = ["f0", "f1", "f0", "f1"].iter().map(|n| (n.to_string(), FieldValue::Text("w".into()))).collect();
    let before = form_reads();
    assert!(set_values(&mut doc, &again).unwrap().iter().all(Result::is_ok));
    let reads = form_reads() - before;
    // Filling starts from the reading the check above made, nothing having changed since.
    assert_eq!(reads, 2, "one when f0 comes again, one to recalculate");
}

/// Redrawing every field of a large form reads the form once, not once per field: a laid out XFA
/// form with a thousand rows holds thousands of fields, and reading them all again for each one
/// took 15 s a relayout. The fields `keep` turns down keep the appearance they had.
#[test]
fn redraw_fields_reads_the_form_once_however_many_fields_it_holds() {
    for n in [250u32, 1000] {
        let mut objs: Vec<String> = vec![
            "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        ];
        let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", i + 5)).collect();
        objs.push(format!("<< /Type /Page /Parent 2 0 R /Annots [{}] >>", kids.join(" ")));
        objs.push(format!("<< /Fields [{}] /DA (/Helv 10 Tf 0 g) >>", kids.join(" ")));
        for i in 0..n {
            objs.push(format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T (f{i}) /V (v{i}) /Rect [50 0 250 10] /P 3 0 R >>"));
        }
        let mut doc = document(&objs);
        let before = form_reads();
        redraw_fields(&mut doc, |_, f| f.name != "f0").unwrap();
        assert_eq!(form_reads() - before, 1, "{n} fields");
        let all = fields(&doc);
        let has_ap = |name: &str| field(&all, name).widgets.iter().all(|w| doc.get(w.obj).as_dict().is_some_and(|d| d.contains(b"AP")));
        assert!(!has_ap("f0"), "turned down: left as it was");
        assert!((1..n).all(|i| has_ap(&format!("f{i}"))), "{n} fields");
        assert!(ap(&doc, &field(&all, &format!("f{}", n - 1)).widgets[0]).contains(&format!("(v{})", n - 1)));
    }
}

/// The fields of a document that has not changed since they were last read are not read again,
/// and any change, a clone's state or another document reads afresh: a form edit reads them in
/// several steps, most with nothing changed in between.
#[test]
fn fields_are_read_again_only_after_the_document_changes() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R] >>".into(),
        "<< /Fields [5 0 R] /DA (/Helv 10 Tf 0 g) >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /V (old) /Rect [50 10 250 30] /P 3 0 R >>".into(),
    ];
    let value = |doc: &Document| field(&fields(doc), "name").value.clone();
    let mut doc = document(&objs);
    let before = form_reads();
    assert_eq!(value(&doc), ["old"]);
    assert_eq!(value(&doc), ["old"]);
    assert_eq!(fields_with_adopted(&doc).items, fields(&doc));
    assert_eq!(form_reads() - before, 1, "nothing changed: read once");
    let unchanged = doc.clone();
    doc.update_dict(ObjRef::new(5, 0), |d| d.set(b"V".to_vec(), Object::String(PdfString::text("new")))).unwrap();
    let before = form_reads();
    assert_eq!(value(&doc), ["new"], "an edit is read");
    assert_eq!(value(&unchanged), ["old"], "a copy kept from before it is read as it is");
    assert_eq!(value(&doc), ["new"]);
    assert_eq!(form_reads() - before, 3);
    // An object another field's value refers to counts as a change too.
    let r = doc.add(Object::String(PdfString::text("indirect")));
    doc.update_dict(ObjRef::new(5, 0), |d| d.set(b"V".to_vec(), Object::Ref(r))).unwrap();
    assert_eq!(value(&doc), ["indirect"]);
    doc.set(r, Object::String(PdfString::text("changed in place")));
    assert_eq!(value(&doc), ["changed in place"]);
    // Another document with the same bytes is read, not given this one's fields.
    let other = document(&objs);
    let before = form_reads();
    assert_eq!(value(&other), ["old"]);
    assert_eq!(form_reads() - before, 1);
}

/// A radio group `size` with the buttons Small (on), Medium and Large, a per-widget `/Opt`, and
/// the group's buttons in the calculation order; and a text field `name` with two widgets.
fn radio_group_form() -> Document {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),                         // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),         // 2
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R 10 0 R 11 0 R] >>".into(), // 3
        "<< /Fields [5 0 R 9 0 R] /DA (/Helv 0 Tf 0 g) /CO [7 0 R] >>".into(),              // 4
        "<< /FT /Btn /Ff 49152 /T (size) /V /S /Opt [(small) (medium) (large)] /Kids [6 0 R 7 0 R 8 0 R] >>".into(), // 5
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /Rect [50 700 64 714] /P 3 0 R /AS /S /AP << /N << /S 12 0 R /Off 12 0 R >> >> >>".into(), // 6
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /Rect [80 700 94 714] /P 3 0 R /AS /Off /AP << /N << /M 12 0 R /Off 12 0 R >> >> >>".into(), // 7
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /Rect [110 700 124 714] /P 3 0 R /AS /Off /AP << /N << /L 12 0 R /Off 12 0 R >> >> >>".into(), // 8
        "<< /FT /Tx /T (name) /V (Ann) /Kids [10 0 R 11 0 R] >>".into(), // 9
        "<< /Type /Annot /Subtype /Widget /Parent 9 0 R /Rect [50 600 250 620] /P 3 0 R >>".into(), // 10
        "<< /Type /Annot /Subtype /Widget /Parent 9 0 R /Rect [300 600 500 620] /P 3 0 R >>".into(), // 11
        "<< /Length 0 >>\nstream\n\nendstream".into(),                   // 12
    ];
    document(&objs)
}

fn annots(doc: &Document) -> Vec<u32> {
    let p = page_refs(doc)[0];
    let a = doc.resolve(doc.get(p).as_dict().unwrap().get(b"Annots").unwrap());
    a.as_array().unwrap().iter().map(|o| o.as_ref().unwrap().num).collect()
}

#[test]
fn deleting_one_radio_button_keeps_the_group_and_its_other_buttons() {
    let mut doc = radio_group_form();
    delete_widget(&mut doc, "size", 1).unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    let size = field(&all, "size");
    assert_eq!(size.widgets.iter().map(|w| w.obj.num).collect::<Vec<_>>(), [6, 8], "only Medium is gone");
    assert_eq!(size.value, ["S"], "the group keeps its choice");
    // The per-widget /Opt loses Medium's entry, so the others keep their export values.
    assert_eq!((size.export_of(0), size.export_of(1)), (Some("small"), Some("large")));
    assert_eq!(annots(&doc), [6, 8, 10, 11], "the button left the page");
    let co = doc.resolve(doc.get(ObjRef::new(4, 0)).as_dict().unwrap().get(b"CO").unwrap()).as_array().cloned().unwrap();
    assert!(co.is_empty(), "and the calculation order");
    assert!(field(&all, "name").widgets.len() == 2, "other fields are untouched");
}

#[test]
fn deleting_the_chosen_radio_button_turns_the_group_off() {
    let mut doc = radio_group_form();
    delete_widget(&mut doc, "size", 0).unwrap();
    let all = fields(&reopen(&doc));
    let size = field(&all, "size");
    assert_eq!(size.widgets.iter().map(|w| w.obj.num).collect::<Vec<_>>(), [7, 8]);
    assert!(size.value.is_empty(), "no button is on any more: {:?}", size.value);
    assert_eq!((size.export_of(0), size.export_of(1)), (Some("medium"), Some("large")));
}

#[test]
fn deleting_the_chosen_radio_button_turns_the_group_off_when_a_twin_is_not_shown_on() {
    // Medium shares Small's on-state name but shows Off: once Small is gone, no button shows
    // the group's /V, so the group must not keep reporting it.
    let mut doc = radio_group_form();
    let twin = ObjRef::new(7, 0);
    let blank = Object::Ref(ObjRef::new(12, 0));
    let mut n = Dict::new();
    n.set(b"S".to_vec(), blank.clone());
    n.set(b"Off".to_vec(), blank);
    let mut ap = Dict::new();
    ap.set(b"N".to_vec(), Object::Dict(n));
    let mut w = doc.get(twin).as_dict().cloned().unwrap();
    w.set(b"AP".to_vec(), Object::Dict(ap));
    doc.set(twin, Object::Dict(w));
    delete_widget(&mut doc, "size", 0).unwrap();
    let all = fields(&reopen(&doc));
    let size = field(&all, "size");
    assert_eq!(size.widgets.iter().map(|w| w.obj.num).collect::<Vec<_>>(), [7, 8]);
    assert!(size.value.is_empty(), "no button shows S any more: {:?}", size.value);
}

#[test]
fn deleting_the_default_radio_button_clears_the_default_too() {
    // The group is off, but Reset would put back Small, which no button has once it is gone.
    let mut doc = radio_group_form();
    let size = ObjRef::new(5, 0);
    let mut d = doc.get(size).as_dict().cloned().unwrap();
    d.set(b"V".to_vec(), Object::name("Off"));
    d.set(b"DV".to_vec(), Object::name("S"));
    doc.set(size, Object::Dict(d));
    delete_widget(&mut doc, "size", 0).unwrap();
    let doc = reopen(&doc);
    let dv = doc.get(size).as_dict().and_then(|d| d.get(b"DV").cloned());
    assert_eq!(dv, Some(Object::name("Off")));
    // A default another button still has stays.
    let mut doc = radio_group_form();
    let mut d = doc.get(size).as_dict().cloned().unwrap();
    d.set(b"DV".to_vec(), Object::name("S"));
    doc.set(size, Object::Dict(d));
    delete_widget(&mut doc, "size", 1).unwrap();
    assert_eq!(doc.get(size).as_dict().and_then(|d| d.get(b"DV").cloned()), Some(Object::name("S")));
}

#[test]
fn deleting_one_copy_of_a_field_keeps_the_field_and_its_value() {
    let mut doc = radio_group_form();
    delete_widget(&mut doc, "name", 0).unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    let name = field(&all, "name");
    assert_eq!((name.widgets.iter().map(|w| w.obj.num).collect::<Vec<_>>(), name.value.clone()), (vec![11], vec!["Ann".to_string()]));
    assert_eq!(annots(&doc), [6, 7, 8, 11]);
    // The last widget takes the field with it, as deleting the field does.
    let mut doc = doc;
    delete_widget(&mut doc, "name", 0).unwrap();
    let doc = reopen(&doc);
    assert!(!fields(&doc).iter().any(|f| f.name == "name"));
    assert_eq!(annots(&doc), [6, 7, 8]);
}

#[test]
fn deleting_a_radio_button_without_its_parent_link_takes_it_out_of_the_group() {
    // A damaged file: the group lists Medium in its /Kids, but Medium has no /Parent.
    for parent in [None, Some(Object::Ref(ObjRef::new(9, 0)))] {
        let mut doc = radio_group_form();
        let medium = ObjRef::new(7, 0);
        let mut w = doc.get(medium).as_dict().cloned().unwrap();
        w.remove(b"Parent");
        if let Some(p) = parent.clone() {
            w.set(b"Parent".to_vec(), p);
        }
        doc.set(medium, Object::Dict(w));
        delete_widget(&mut doc, "size", 1).unwrap();
        let doc = reopen(&doc);
        let all = fields(&doc);
        assert_eq!(field(&all, "size").widgets.iter().map(|w| w.obj.num).collect::<Vec<_>>(), [6, 8], "/Parent {parent:?}");
        let kids = doc.resolve(doc.get(ObjRef::new(5, 0)).as_dict().unwrap().get(b"Kids").unwrap()).as_array().cloned().unwrap();
        assert!(!kids.iter().any(|k| k.as_ref() == Some(medium)), "/Parent {parent:?}: {kids:?}");
        assert_eq!(field(&all, "name").widgets.len(), 2, "/Parent {parent:?}: the other field is untouched");
        assert_eq!(annots(&doc), [6, 8, 10, 11]);
    }
}

#[test]
fn deleting_a_widget_that_is_not_there_changes_nothing() {
    let mut doc = radio_group_form();
    assert_eq!(delete_widget(&mut doc, "size", 3), Err(FormError::Invalid("size has no widget 4".into())));
    assert_eq!(delete_widget(&mut doc, "nope", 0), Err(FormError::NoSuchField("nope".into())));
    assert_eq!(delete_widget(&mut doc, "size", usize::MAX), Err(FormError::Invalid(format!("size has no widget {}", usize::MAX))));
    assert_eq!(field(&fields(&doc), "size").widgets.len(), 3);
}
/// Two new radio groups on one page, "Group1" (export `a`) and "Group2" (export `b`).
fn two_radio_groups(a: &str, b: &str) -> Document {
    let mut doc = one_page();
    let radio = |export: &str| NewField::Radio { group: None, export: export.into() };
    assert_eq!(add_field(&mut doc, 0, [50.0, 600.0, 64.0, 614.0], &radio(a), None).unwrap(), "Group1");
    assert_eq!(add_field(&mut doc, 0, [80.0, 600.0, 94.0, 614.0], &radio(b), None).unwrap(), "Group2");
    doc
}

fn rename_to(doc: &mut Document, from: &str, to: &str) -> Result<String, FormError> {
    set_props(doc, from, &FieldProps { name: Some(to.into()), ..FieldProps::default() })
}

fn page_widgets(doc: &Document) -> Vec<ObjRef> {
    let page = page_refs(doc)[0];
    let annots = doc.get(page).as_dict().unwrap().get(b"Annots").cloned().unwrap();
    doc.resolve(&annots).as_array().unwrap().iter().filter_map(|o| o.as_ref()).collect()
}

/// #4949: a radio button given its group's name is one of the group's buttons, so the group can
/// be built up by naming buttons alike, as in Acrobat.
#[test]
fn a_radio_button_renamed_to_a_groups_name_joins_the_group() {
    let mut doc = two_radio_groups("Yes", "No");
    set_value(&mut doc, "Group1", &FieldValue::Radio(Some("Yes".into()))).unwrap();
    let before = page_widgets(&doc);
    assert_eq!(rename_to(&mut doc, "Group2", "Group1").unwrap(), "Group1");
    assert_eq!(page_widgets(&doc), before, "the buttons stay on the page where they were");
    let mut doc = reopen(&doc);
    let all = fields(&doc);
    assert_eq!(all.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Group1"]);
    let group = field(&all, "Group1");
    assert_eq!(group.widgets.iter().filter_map(|w| w.on_state.clone()).collect::<Vec<_>>(), ["Yes", "No"]);
    assert_eq!(group.value, ["Yes"], "the group keeps its value");
    assert_eq!(group.widgets.iter().map(|w| w.state.clone()).collect::<Vec<_>>(), [Some("Yes".into()), Some("Off".into())]);
    assert_eq!(page_widgets(&doc), group.widgets.iter().map(|w| w.obj).collect::<Vec<_>>());
    // Choosing the moved button turns the other off: they are one group.
    set_value(&mut doc, "Group1", &FieldValue::Radio(Some("No".into()))).unwrap();
    let group = field(&fields(&doc), "Group1").clone();
    assert_eq!(group.widgets.iter().map(|w| w.state.clone()).collect::<Vec<_>>(), [Some("Off".into()), Some("No".into())]);
}

fn two_checkboxes() -> Document {
    let mut doc = one_page();
    for (x, name) in [(50.0, "Morning"), (80.0, "Afternoon")] {
        add_field(&mut doc, 0, [x, 600.0, x + 14.0, 614.0], &NewField::CheckBox, Some(name)).unwrap();
    }
    doc
}

#[test]
fn joining_checkboxes_keeps_distinct_export_values_and_one_selection_across_save() {
    let mut doc = two_checkboxes();
    set_props(&mut doc, "Morning", &FieldProps { export_value: Some((0, "AM".into())), ..Default::default() }).unwrap();
    set_value(&mut doc, "Morning", &FieldValue::Check(true)).unwrap();
    // Field Properties can commit the new name and export in one edit.
    set_props(&mut doc, "Afternoon", &FieldProps { name: Some("Morning".into()), export_value: Some((0, "PM".into())), ..Default::default() })
        .unwrap();
    let mut doc = reopen(&doc);
    let all = fields(&doc);
    assert_eq!(all.len(), 1);
    let group = field(&all, "Morning");
    assert_eq!(group.kind, FieldKind::CheckBox);
    assert_eq!((group.export_of(0), group.export_of(1)), (Some("AM"), Some("PM")));
    assert!(group.widget_on(0) && !group.widget_on(1));
    set_value(&mut doc, "Morning", &FieldValue::Text("PM".into())).unwrap();
    let doc = reopen(&doc);
    let group = field(&fields(&doc), "Morning").clone();
    assert!(!group.widget_on(0) && group.widget_on(1));
    assert_eq!(page_widgets(&doc), group.widgets.iter().map(|w| w.obj).collect::<Vec<_>>());
}

#[test]
fn a_checkbox_named_first_can_be_given_its_own_export_after_joining() {
    let mut doc = two_checkboxes();
    rename_to(&mut doc, "Afternoon", "Morning").unwrap();
    set_props(&mut doc, "Morning", &FieldProps { export_value: Some((1, "Late".into())), ..Default::default() }).unwrap();
    set_value(&mut doc, "Morning", &FieldValue::Widget(1)).unwrap();
    let group = field(&fields(&reopen(&doc)), "Morning").clone();
    assert_ne!(group.export_of(0), group.export_of(1));
    assert_eq!(group.export_of(1), Some("Late"));
    assert!(!group.widget_on(0) && group.widget_on(1));
}

#[test]
fn joined_checkboxes_with_the_same_explicit_export_still_toggle_together() {
    let mut doc = two_checkboxes();
    for name in ["Morning", "Afternoon"] {
        set_props(&mut doc, name, &FieldProps { export_value: Some((0, "Same choice".into())), ..Default::default() }).unwrap();
    }
    set_value(&mut doc, "Morning", &FieldValue::Check(true)).unwrap();
    rename_to(&mut doc, "Afternoon", "Morning").unwrap();
    let mut doc = reopen(&doc);
    let group = field(&fields(&doc), "Morning").clone();
    assert!(group.widget_on(0) && group.widget_on(1));
    set_value(&mut doc, "Morning", &FieldValue::Check(false)).unwrap();
    let group = field(&fields(&doc), "Morning").clone();
    assert!(!group.widget_on(0) && !group.widget_on(1));
}

/// Joining redraws only the buttons that moved: the group's own keep their appearances, which may
/// be custom ones a redraw would replace.
#[test]
fn joining_a_group_leaves_its_own_buttons_appearances_as_they_are() {
    let mut doc = two_radio_groups("Yes", "No");
    let own = field(&fields(&doc), "Group1").widgets[0].obj;
    let look = |doc: &Document| doc.get(own).as_dict().and_then(|d| d.get(b"AP").cloned());
    let before = look(&doc);
    assert!(before.is_some());
    rename_to(&mut doc, "Group2", "Group1").unwrap();
    assert_eq!(look(&doc), before);
    let group = field(&fields(&doc), "Group1").clone();
    assert!(group.widgets[1].on_state.as_deref() == Some("No"), "the moved button is drawn with its states");
}

/// A joining button whose export value a button of the group already has takes the next free
/// "ChoiceN", in its appearance states too, so the two can be chosen apart.
#[test]
fn a_joining_radio_button_with_a_taken_export_value_takes_a_free_one() {
    let mut doc = two_radio_groups("Choice1", "Choice1");
    rename_to(&mut doc, "Group2", "Group1").unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    let group = field(&all, "Group1");
    assert_eq!(group.widgets.iter().filter_map(|w| w.on_state.clone()).collect::<Vec<_>>(), ["Choice1", "Choice2"]);
    let moved = doc.get(group.widgets[1].obj).as_dict().unwrap().clone();
    let normal = doc.resolve(moved.get(b"AP").unwrap()).as_dict().unwrap().get(b"N").cloned().unwrap();
    let normal = doc.resolve(&normal).as_dict().unwrap().clone();
    assert!(normal.contains(b"Choice2") && !normal.contains(b"Choice1"));
}

/// A group whose `/Kids` is an indirect array keeps its own buttons when another joins it.
#[test]
fn a_group_with_indirect_kids_keeps_its_buttons_when_joined() {
    let mut doc = two_radio_groups("Yes", "No");
    let group = field(&fields(&doc), "Group1").obj;
    let kids = doc.get(group).as_dict().unwrap().get(b"Kids").cloned().unwrap();
    let held = doc.add(kids);
    doc.update_dict(group, |d| d.set(b"Kids".to_vec(), Object::Ref(held))).unwrap();
    rename_to(&mut doc, "Group2", "Group1").unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    assert_eq!(field(&all, "Group1").widgets.iter().filter_map(|w| w.on_state.clone()).collect::<Vec<_>>(), ["Yes", "No"]);
}

/// Buttons of the joining group that share an export value (a button repeated on another page,
/// on together) still share it after the join, under one fresh name.
#[test]
fn joining_radio_buttons_that_share_a_value_keep_sharing_it() {
    let mut doc = two_radio_groups("Choice1", "Choice1");
    let pages = doc.get(doc.root().unwrap()).as_dict().unwrap().reference(b"Pages").unwrap();
    let mut p = pdfcraft_cos::Dict::new();
    p.set(b"Type".to_vec(), Object::name("Page"));
    p.set(b"Parent".to_vec(), Object::Ref(pages));
    p.set(b"MediaBox".to_vec(), Object::Array(vec![0.into(), 0.into(), 600.into(), 800.into()]));
    let r = doc.add(Object::Dict(p));
    doc.update_dict(pages, |d| {
        let mut kids = d.get(b"Kids").unwrap().as_array().unwrap().clone();
        kids.push(Object::Ref(r));
        d.set(b"Count".to_vec(), Object::Int(kids.len() as i64));
        d.set(b"Kids".to_vec(), Object::Array(kids));
    })
    .unwrap();
    assert_eq!(duplicate_field(&mut doc, "Group2", &[1]).unwrap(), 1);
    rename_to(&mut doc, "Group2", "Group1").unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    let group = field(&all, "Group1");
    assert_eq!(group.widgets.iter().filter_map(|w| w.on_state.clone()).collect::<Vec<_>>(), ["Choice1", "Choice2", "Choice2"]);
}

/// One page holding radio fields that are each their own only widget, as other writers make
/// one-button groups: `(name, export value, x)`.
fn merged_radios(specs: &[(&str, &str, f64)]) -> Document {
    let mut doc = one_page();
    let page = page_refs(&doc)[0];
    let af = crate::author::ensure_form(&mut doc).unwrap();
    let mut made = Vec::new();
    for &(name, state, x) in specs {
        let look = doc.add(Object::Stream(pdfcraft_cos::Stream::from_raw(pdfcraft_cos::Dict::new(), b"0 g".to_vec())));
        let mut n = pdfcraft_cos::Dict::new();
        n.set(state.as_bytes().to_vec(), Object::Ref(look));
        n.set(b"Off".to_vec(), Object::Ref(look));
        let mut ap = pdfcraft_cos::Dict::new();
        ap.set(b"N".to_vec(), Object::Dict(n));
        let mut d = pdfcraft_cos::Dict::new();
        d.set(b"Type".to_vec(), Object::name("Annot"));
        d.set(b"Subtype".to_vec(), Object::name("Widget"));
        d.set(b"FT".to_vec(), Object::name("Btn"));
        d.set(b"Ff".to_vec(), Object::Int(i64::from(flags::RADIO)));
        d.set(b"T".to_vec(), pdfcraft_cos::PdfString::text(name));
        d.set(b"Rect".to_vec(), Object::Array(vec![x.into(), 600.into(), (x + 14.0).into(), 614.into()]));
        d.set(b"P".to_vec(), Object::Ref(page));
        d.set(b"AP".to_vec(), Object::Dict(ap));
        d.set(b"AS".to_vec(), Object::name("Off"));
        let r = doc.add(Object::Dict(d));
        doc.update_dict(af, |a| {
            let mut list = a.get(b"Fields").and_then(|l| l.as_array().cloned()).unwrap_or_default();
            list.push(Object::Ref(r));
            a.set(b"Fields".to_vec(), Object::Array(list));
        })
        .unwrap();
        made.push(r);
    }
    doc.update_dict(page, |p| p.set(b"Annots".to_vec(), Object::Array(made.iter().map(|r| Object::Ref(*r)).collect()))).unwrap();
    doc
}

/// A radio field that is its own (only) widget, as other writers make one-button groups, can
/// both join a group and be joined.
#[test]
fn radio_fields_that_are_their_own_widget_join_and_are_joined() {
    let mut doc = merged_radios(&[("solo", "A", 50.0), ("other", "B", 80.0)]);
    assert_eq!(rename_to(&mut doc, "other", "solo").unwrap(), "solo");
    let doc = reopen(&doc);
    let all = fields(&doc);
    assert_eq!(all.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["solo"]);
    let group = field(&all, "solo");
    assert_eq!(group.widgets.iter().filter_map(|w| w.on_state.clone()).collect::<Vec<_>>(), ["A", "B"]);
    // The joined field's widget became a kid; the moved one shed its field entries.
    let kids: Vec<ObjRef> = group.widgets.iter().map(|w| w.obj).collect();
    assert!(!kids.contains(&group.obj));
    let moved = doc.get(group.widgets[1].obj).as_dict().unwrap().clone();
    assert!(!moved.contains(b"T") && !moved.contains(b"FT") && moved.reference(b"Parent") == Some(group.obj));
    let mut on_page = page_widgets(&doc);
    on_page.sort();
    let mut kids = kids;
    kids.sort();
    assert_eq!(on_page, kids, "the page lists the widgets, not the field");
}

/// A group that is its own only widget keeps its button's actions when another button joins
/// it: the new widget takes `/A` and the widget triggers of `/AA`, and the field keeps its own.
#[test]
fn a_joined_merged_groups_button_keeps_its_actions() {
    let mut doc = merged_radios(&[("solo", "A", 50.0), ("other", "B", 80.0)]);
    let solo = field(&fields(&doc), "solo").obj;
    let js = |code: &str| {
        let mut a = pdfcraft_cos::Dict::new();
        a.set(b"S".to_vec(), Object::name("JavaScript"));
        a.set(b"JS".to_vec(), pdfcraft_cos::PdfString::text(code));
        Object::Dict(a)
    };
    let mut aa = pdfcraft_cos::Dict::new();
    aa.set(b"Fo".to_vec(), js("focus();"));
    aa.set(b"V".to_vec(), js("validate();"));
    let aa = doc.add(Object::Dict(aa));
    doc.update_dict(solo, |d| {
        d.set(b"A".to_vec(), js("up();"));
        d.set(b"AA".to_vec(), Object::Ref(aa));
    })
    .unwrap();
    rename_to(&mut doc, "other", "solo").unwrap();
    let doc = reopen(&doc);
    assert_eq!(
        field_actions(&doc, "solo").unwrap(),
        [(Trigger::MouseUp, FieldAction::JavaScript("up();".into())), (Trigger::OnFocus, FieldAction::JavaScript("focus();".into()))]
    );
    let group = field(&fields(&doc), "solo").clone();
    let fd = doc.get(group.obj).as_dict().unwrap().clone();
    let field_aa = doc.resolve(fd.get(b"AA").unwrap()).as_dict().unwrap().clone();
    assert!(!fd.contains(b"A") && field_aa.contains(b"V") && !field_aa.contains(b"Fo"), "the field keeps only its own trigger");
    let wd = doc.get(group.widgets[0].obj).as_dict().unwrap().clone();
    let widget_aa = doc.resolve(wd.get(b"AA").unwrap()).as_dict().unwrap().clone();
    assert!(widget_aa.contains(b"Fo") && !widget_aa.contains(b"V"));
}

/// A joining button that was its own field keeps its widget triggers and drops the field's.
#[test]
fn a_joining_merged_button_sheds_its_fields_triggers() {
    let mut doc = merged_radios(&[("solo", "A", 50.0), ("other", "B", 80.0)]);
    let other = field(&fields(&doc), "other").obj;
    let js = |code: &str| {
        let mut a = pdfcraft_cos::Dict::new();
        a.set(b"S".to_vec(), Object::name("JavaScript"));
        a.set(b"JS".to_vec(), pdfcraft_cos::PdfString::text(code));
        Object::Dict(a)
    };
    let mut aa = pdfcraft_cos::Dict::new();
    aa.set(b"U".to_vec(), js("up();"));
    aa.set(b"V".to_vec(), js("validate();"));
    aa.set(b"C".to_vec(), js("calc();"));
    let aa = doc.add(Object::Dict(aa));
    doc.update_dict(other, |d| d.set(b"AA".to_vec(), Object::Ref(aa))).unwrap();
    rename_to(&mut doc, "other", "solo").unwrap();
    let doc = reopen(&doc);
    let group = field(&fields(&doc), "solo").clone();
    let moved = group.widgets.iter().find(|w| w.on_state.as_deref() == Some("B")).unwrap();
    let wd = doc.get(moved.obj).as_dict().unwrap().clone();
    let widget_aa = doc.resolve(wd.get(b"AA").unwrap()).as_dict().unwrap().clone();
    assert!(widget_aa.contains(b"U") && !widget_aa.contains(b"V") && !widget_aa.contains(b"C"), "only the widget's trigger stays");
    let mut once = merged_radios(&[("solo", "A", 50.0), ("other", "B", 80.0)]);
    let other = field(&fields(&once), "other").obj;
    let mut aa = pdfcraft_cos::Dict::new();
    aa.set(b"V".to_vec(), js("validate();"));
    once.update_dict(other, |d| d.set(b"AA".to_vec(), Object::Dict(aa))).unwrap();
    rename_to(&mut once, "other", "solo").unwrap();
    let once = reopen(&once);
    let group = field(&fields(&once), "solo").clone();
    let moved = group.widgets.iter().find(|w| w.on_state.as_deref() == Some("B")).unwrap();
    let wd = once.get(moved.obj).as_dict().unwrap().clone();
    assert!(!wd.contains(b"AA"), "a widget left with no trigger has no /AA");
}

/// However many "ChoiceN" names a group already uses, a joining button with a clashing export
/// value gets a free one, so the two buttons can still be chosen apart.
#[test]
fn a_joining_button_gets_a_free_export_value_when_choice_names_run_long() {
    let mut doc = two_radio_groups("Choice1", "Choice1");
    let group = field(&fields(&doc), "Group1").clone();
    let model = doc.get(group.widgets[0].obj).as_dict().unwrap().clone();
    let look = doc.add(Object::Stream(pdfcraft_cos::Stream::from_raw(pdfcraft_cos::Dict::new(), b"0 g".to_vec())));
    let mut kids = vec![Object::Ref(group.widgets[0].obj)];
    for i in 2..=10_000 {
        let mut n = pdfcraft_cos::Dict::new();
        n.set(format!("Choice{i}").into_bytes(), Object::Ref(look));
        n.set(b"Off".to_vec(), Object::Ref(look));
        let mut ap = pdfcraft_cos::Dict::new();
        ap.set(b"N".to_vec(), Object::Dict(n));
        let mut w = model.clone();
        w.set(b"AP".to_vec(), Object::Dict(ap));
        w.remove(b"P");
        kids.push(Object::Ref(doc.add(Object::Dict(w))));
    }
    doc.update_dict(group.obj, |d| d.set(b"Kids".to_vec(), Object::Array(kids))).unwrap();
    rename_to(&mut doc, "Group2", "Group1").unwrap();
    let group = field(&fields(&doc), "Group1").clone();
    let states: Vec<String> = group.widgets.iter().filter_map(|w| w.on_state.clone()).collect();
    assert_eq!(states.len(), 10_001);
    assert_eq!(states.last().map(String::as_str), Some("Choice10001"));
}

/// Only a radio button joins by name: other clashes are refused as before, and a locked group
/// isn't changed.
#[test]
fn joining_by_name_is_only_for_radio_buttons_and_unlocked_groups() {
    let mut doc = two_radio_groups("Yes", "No");
    add_field(&mut doc, 0, [50.0, 700.0, 250.0, 720.0], &NewField::Text { multiline: false }, Some("note")).unwrap();
    assert!(rename_to(&mut doc, "note", "Group1").is_err(), "a text field doesn't join a radio group");
    assert!(rename_to(&mut doc, "Group2", "note").is_err(), "a radio button doesn't join a text field");
    set_props(&mut doc, "Group1", &FieldProps { locked: Some(true), ..FieldProps::default() }).unwrap();
    assert!(rename_to(&mut doc, "Group2", "Group1").is_err(), "a locked group");
    assert_eq!(fields(&doc).len(), 3);
}

/// `/I` of field `name`: the selected positions in `/Opt`, or `None` when absent.
fn selection_indices(doc: &Document, name: &str) -> Option<Vec<i64>> {
    let f = field(&fields(doc), name).clone();
    let d = doc.get(f.obj).as_dict().cloned().unwrap();
    d.get(b"I").map(|i| doc.resolve(i).as_array().unwrap().iter().map(|o| o.as_int().unwrap()).collect())
}

#[test]
fn changing_a_lists_options_repoints_its_selected_indices() {
    let mut doc = one_page();
    let list =
        add_field(&mut doc, 0, [50.0, 600.0, 250.0, 680.0], &NewField::List { options: vec!["A".into(), "B".into(), "C".into()], multi: true }, None)
            .unwrap();
    set_value(&mut doc, &list, &FieldValue::Choice(vec!["C".into(), "B".into()])).unwrap();
    assert_eq!(selection_indices(&doc, &list), Some(vec![1, 2]));
    let f = field(&fields(&doc), &list).clone();
    doc.update_dict(f.obj, |d| d.set(b"TI".to_vec(), Object::Int(2))).unwrap();
    // Removing A moves B and C up one place.
    let opts = |o: &[&str]| FieldProps { options: Some(o.iter().map(|s| s.to_string()).collect()), ..FieldProps::default() };
    set_props(&mut doc, &list, &opts(&["B", "C", "D"])).unwrap();
    assert_eq!(selection_indices(&doc, &list), Some(vec![0, 1]));
    // Removing B leaves only C selected; the top row would point past the end.
    set_props(&mut doc, &list, &opts(&["C"])).unwrap();
    assert_eq!(selection_indices(&doc, &list), Some(vec![0]));
    assert_eq!(top_row(&doc, f.obj), Some(0), "the list scrolls back to its only row");
    // No selected value is offered any more.
    set_props(&mut doc, &list, &opts(&["X", "Y"])).unwrap();
    assert_eq!(selection_indices(&doc, &list), None);
    let doc = reopen(&doc);
    assert_eq!(selection_indices(&doc, &list), None);
}

fn top_row(doc: &Document, obj: ObjRef) -> Option<i64> {
    doc.get(obj).as_dict().and_then(|d| d.get(b"TI")).and_then(|o| o.as_int())
}

#[test]
fn shrinking_a_lists_options_scrolls_a_widget_with_its_own_top_row() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [7 0 R] >>".into(),
        "<< /Fields [6 0 R] /DA (/Helv 10 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        "<< /FT /Ch /T (pick) /Opt [(A) (B) (C) (D) (E) (F)] /V (F) /I [5] /Kids [7 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /Parent 6 0 R /TI 5 /Rect [50 700 250 720] /P 3 0 R >>".into(),
    ];
    let mut doc = document(&objs);
    let widget = ObjRef::new(7, 0);
    set_props(&mut doc, "pick", &FieldProps { options: Some(vec!["F".into(), "A".into()]), ..FieldProps::default() }).unwrap();
    assert_eq!(selection_indices(&doc, "pick"), Some(vec![0]));
    // The widget's own /TI is read before the field's; row 5 no longer exists.
    assert_eq!(top_row(&doc, widget), Some(0), "the widget scrolls to F, now row 0");
    let doc = reopen(&doc);
    assert_eq!(top_row(&doc, widget), Some(0));
}

#[test]
fn each_widget_with_its_own_top_row_scrolls_by_itself() {
    // Widget 7 shows from the field's top row; widget 8 keeps its own /TI 4.
    let objs = |v: &str| -> Vec<String> {
        vec![
            "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
            "<< /Type /Page /Parent 2 0 R /Annots [7 0 R 8 0 R] >>".into(),
            "<< /Fields [6 0 R] /DA (/Helv 10 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
            format!("<< /FT /Ch /T (pick) /Opt [(A) (B) (C) (D) (E) (F)] {v} /Kids [7 0 R 8 0 R] >>"),
            "<< /Type /Annot /Subtype /Widget /Parent 6 0 R /Rect [50 700 250 740] /P 3 0 R >>".into(),
            "<< /Type /Annot /Subtype /Widget /Parent 6 0 R /TI 4 /Rect [50 600 250 620] /P 3 0 R >>".into(),
        ]
    };
    let (first, other) = (ObjRef::new(7, 0), ObjRef::new(8, 0));
    // The options shrink: the first widget already shows A, the other's row 4 is gone.
    let mut doc = document(&objs("/V (A) /I [0]"));
    set_props(&mut doc, "pick", &FieldProps { options: Some(vec!["A".into(), "B".into()]), ..FieldProps::default() }).unwrap();
    assert_eq!(top_row(&doc, first), None);
    assert_eq!(top_row(&reopen(&doc), other), Some(0), "options: the other widget scrolls to A");
    // A new value the first widget already shows, below the other's view.
    let mut doc = document(&objs("/V (B) /I [1]"));
    set_value(&mut doc, "pick", &FieldValue::Choice(vec!["A".into()])).unwrap();
    assert_eq!(top_row(&doc, ObjRef::new(6, 0)), None, "the field's top row did not move");
    assert_eq!(top_row(&reopen(&doc), other), Some(0), "value: the other widget scrolls to A");
}

/// A list box's top row is chosen with the font size set in the same edit: at the larger size
/// fewer rows fit, so it scrolls further to keep the selection in view.
#[test]
fn a_list_boxs_top_row_follows_a_font_size_changed_with_its_items() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [6 0 R] /DA (/Helv 10 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
        "<< /FT /Ch /T (pick) /Opt [(A) (B) (C) (D) (E)] /V (C) /I [2] /Type /Annot /Subtype /Widget /Rect [50 700 250 740] /P 3 0 R >>".into(),
    ]);
    let items = ["Z", "A", "B", "C", "D"].map(String::from).to_vec();
    set_props(&mut doc, "pick", &FieldProps { options: Some(items), font_size: Some(20.0), ..FieldProps::default() }).unwrap();
    let doc = reopen(&doc);
    let g = field(&fields(&doc), "pick").clone();
    let w = &g.widgets[0];
    let rows = w.list.unwrap();
    let shown = rows.top..rows.top + rows.visible(w.rect[3] - w.rect[1]);
    assert!(shown.contains(&3), "C is row 3; rows {shown:?} show");
}

#[test]
fn sorting_a_combo_boxs_items_repoints_its_selected_index() {
    let mut doc = one_page();
    let combo = add_field(
        &mut doc,
        0,
        [50.0, 600.0, 250.0, 620.0],
        &NewField::Combo { options: vec!["Pear".into(), "apple".into(), "Fig".into()], editable: false },
        None,
    )
    .unwrap();
    set_value(&mut doc, &combo, &FieldValue::Choice(vec!["Pear".into()])).unwrap();
    assert_eq!(selection_indices(&doc, &combo), Some(vec![0]));
    set_props(&mut doc, &combo, &FieldProps { flags: vec![(flags::SORT, true)], ..FieldProps::default() }).unwrap();
    // apple, Fig, Pear: the selection follows Pear to the end.
    assert_eq!(selection_indices(&doc, &combo), Some(vec![2]));
    assert_eq!(field(&fields(&doc), &combo).value, vec!["Pear".to_string()]);
}

#[test]
fn sorting_keeps_which_of_two_items_with_one_export_value_is_selected() {
    let mut doc = one_page();
    let list = add_field(&mut doc, 0, [50.0, 600.0, 250.0, 680.0], &NewField::List { options: vec!["a".into()], multi: false }, None).unwrap();
    let f = field(&fields(&doc), &list).clone();
    let item = |e: &str, shown: &str| Object::Array(vec![Object::String(PdfString::text(e)), Object::String(PdfString::text(shown))]);
    // Zeta and Alpha both export "x"; `/I` says Zeta is the one selected.
    doc.update_dict(f.obj, |d| {
        d.set(b"Opt".to_vec(), Object::Array(vec![item("x", "Zeta"), item("x", "Alpha"), item("y", "Mid")]));
        d.set(b"V".to_vec(), PdfString::text("x"));
        d.set(b"I".to_vec(), Object::Array(vec![Object::Int(0)]));
    })
    .unwrap();
    set_props(&mut doc, &list, &FieldProps { flags: vec![(flags::SORT, true)], ..FieldProps::default() }).unwrap();
    // Alpha, Mid, Zeta: the selection follows Zeta, not the first item exporting "x".
    assert_eq!(selection_indices(&doc, &list), Some(vec![2]));
}

#[test]
fn clearing_a_kids_length_limit_does_not_bring_back_its_parents() {
    let mut doc = fixture();
    let city = field(&fields(&doc), "address.city").clone();
    let parent = doc.get(city.obj).as_dict().unwrap().reference(b"Parent").unwrap();
    doc.update_dict(parent, |d| d.set(b"MaxLen".to_vec(), Object::Int(3))).unwrap();
    set_props(&mut doc, "address.city", &FieldProps { max_len: Some(Some(8)), ..FieldProps::default() }).unwrap();
    assert_eq!(field(&fields(&doc), "address.city").max_len, Some(8));
    set_props(&mut doc, "address.city", &FieldProps { max_len: Some(None), ..FieldProps::default() }).unwrap();
    let mut doc = reopen(&doc);
    let f = field(&fields(&doc), "address.city").clone();
    assert_eq!(f.max_len, None, "no limit, not the parent's 3");
    let own = doc.get(f.obj).as_dict().and_then(|d| d.get(b"MaxLen")).and_then(Object::as_int);
    assert_eq!(own, Some(0), "the kid holds an explicit unlimited of its own");
    set_value(&mut doc, "address.city", &FieldValue::Text("Absalom".into())).unwrap();
    assert_eq!(field(&fields(&reopen(&doc)), "address.city").value, ["Absalom"], "not cut to 3 characters");
    // Without a parent limit, clearing still removes the key.
    set_props(&mut doc, "name", &FieldProps { max_len: Some(Some(4)), ..FieldProps::default() }).unwrap();
    set_props(&mut doc, "name", &FieldProps { max_len: Some(None), ..FieldProps::default() }).unwrap();
    let name = field(&fields(&doc), "name").clone();
    assert!(doc.get(name.obj).as_dict().unwrap().get(b"MaxLen").is_none());
}

#[test]
fn clearing_a_kids_default_does_not_bring_back_its_parents() {
    let mut doc = fixture();
    let all = fields(&doc);
    let city = field(&all, "address.city").clone();
    let parent = doc.get(city.obj).as_dict().unwrap().reference(b"Parent").unwrap();
    doc.update_dict(parent, |d| d.set(b"DV".to_vec(), PdfString::text("Main St"))).unwrap();
    set_props(&mut doc, "address.city", &FieldProps { default_value: Some(Some("Elm".into())), ..FieldProps::default() }).unwrap();
    assert_eq!(field(&fields(&doc), "address.city").default, ["Elm"]);
    set_props(&mut doc, "address.city", &FieldProps { default_value: Some(None), ..FieldProps::default() }).unwrap();
    let mut doc = reopen(&doc);
    let f = field(&fields(&doc), "address.city").clone();
    assert!(f.default.iter().all(String::is_empty), "no default, not the parent's: {:?}", f.default);
    let own = doc.get(f.obj).as_dict().and_then(|d| d.get(b"DV")).and_then(|o| o.as_string()).map(PdfString::to_text);
    assert_eq!(own.as_deref(), Some(""), "the kid holds an empty default of its own");
    set_value(&mut doc, "address.city", &FieldValue::Text("Oak".into())).unwrap();
    reset(&mut doc, None).unwrap();
    assert!(field(&fields(&doc), "address.city").value.iter().all(String::is_empty), "reset clears it");
    // Without a parent default, clearing still removes the key.
    set_props(&mut doc, "name", &FieldProps { default_value: Some(None), ..FieldProps::default() }).unwrap();
    let name = field(&fields(&doc), "name").clone();
    assert!(doc.get(name.obj).as_dict().unwrap().get(b"DV").is_none());
}

#[test]
fn clearing_a_kids_value_does_not_bring_back_its_parents() {
    // A text kid, then a list box kid, under a parent with both a value and a default.
    for (ft, set) in [("/FT /Tx", FieldValue::Text("Oak".into())), ("/FT /Ch /Opt [(Main St) (Oak)]", FieldValue::Choice(vec!["Oak".into()]))] {
        let mut doc = document(&[
            "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
            "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
            "<< /Fields [5 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
            format!("<< /T (address) {ft} /V (Main St) /DV (Main St) /Kids [6 0 R] >>"),
            "<< /Type /Annot /Subtype /Widget /T (city) /Parent 5 0 R /Rect [10 10 110 60] /P 3 0 R >>".into(),
        ]);
        set_props(&mut doc, "address.city", &FieldProps { default_value: Some(None), ..FieldProps::default() }).unwrap();
        set_value(&mut doc, "address.city", &set).unwrap();
        assert_eq!(field(&fields(&doc), "address.city").value, ["Oak"], "{ft}");
        reset(&mut doc, None).unwrap();
        let doc = reopen(&doc);
        let f = field(&fields(&doc), "address.city").clone();
        assert!(f.value.iter().all(String::is_empty), "{ft}: reset leaves it empty, not the parent's: {:?}", f.value);
        let mut doc = doc;
        set_value(&mut doc, "address.city", &set).unwrap();
        let clear = if ft.contains("Ch") { FieldValue::Choice(Vec::new()) } else { FieldValue::Text(String::new()) };
        set_value(&mut doc, "address.city", &clear).unwrap();
        let f = field(&fields(&reopen(&doc)), "address.city").clone();
        if ft.contains("Ch") {
            assert!(f.value.is_empty(), "{ft}: clearing leaves no choice selected: {:?}", f.value);
        } else {
            assert!(f.value.iter().all(String::is_empty), "{ft}: clearing leaves it empty: {:?}", f.value);
        }
    }
}

#[test]
fn clearing_a_buttons_default_under_a_parent_with_one_leaves_it_off() {
    // A check box, then a radio button (flags 49152, inherited from the parent).
    for flags in ["", "/Ff 49152"] {
        let mut doc = document(&[
            "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
            "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
            "<< /Fields [5 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
            format!("<< /T (opts) /FT /Btn {flags} /DV /Yes /Kids [6 0 R] >>"),
            "<< /Type /Annot /Subtype /Widget /T (a) /Parent 5 0 R /V /Off /AS /Off /Rect [10 10 25 25] /P 3 0 R /AP << /N << /Yes 7 0 R /Off 7 0 R >> >> >>".into(),
            "<< /Length 0 >>
stream

endstream".into(),
        ]);
        let kind = field(&fields(&doc), "opts.a").kind;
        assert_eq!(kind == FieldKind::Radio, !flags.is_empty());
        set_props(&mut doc, "opts.a", &FieldProps { default_value: Some(None), ..FieldProps::default() }).unwrap();
        let f = field(&fields(&doc), "opts.a").clone();
        assert_eq!(doc.get(f.obj).as_dict().and_then(|d| d.get(b"DV")).and_then(|o| o.as_name()), Some(&b"Off"[..]), "{kind:?}");
        let on = if kind == FieldKind::Radio { FieldValue::Radio(Some("Yes".into())) } else { FieldValue::Check(true) };
        set_value(&mut doc, "opts.a", &on).unwrap();
        assert_eq!(field(&fields(&doc), "opts.a").value, ["Yes"]);
        reset(&mut doc, None).unwrap();
        let f = field(&fields(&doc), "opts.a").clone();
        assert!(f.value.iter().all(String::is_empty), "{kind:?}: reset leaves it off, not the parent's Yes: {:?}", f.value);
    }
}

#[test]
fn editing_button_export_values_preserves_selection_and_appearance() {
    let mut doc = fixture();
    set_value(&mut doc, "size", &FieldValue::Radio(Some("S".into()))).unwrap();
    let before = field(&fields(&doc), "size").clone();
    let appearances: Vec<_> = before.widgets.iter().map(|w| doc.get(w.obj).as_dict().unwrap().get(b"AP").cloned()).collect();
    set_props(&mut doc, "size", &FieldProps { export_value: Some((0, "Small å".into())), ..Default::default() }).unwrap();
    let after = field(&fields(&doc), "size").clone();
    assert_eq!(after.value, before.value);
    assert_eq!(after.default, before.default);
    assert_eq!(after.widgets, before.widgets);
    assert_eq!(after.export_of(0), Some("Small å"));
    assert_eq!(after.export_of(1), before.export_of(1));
    assert_eq!(after.export_values(), vec!["Small å"]);
    assert_eq!(appearances, after.widgets.iter().map(|w| doc.get(w.obj).as_dict().unwrap().get(b"AP").cloned()).collect::<Vec<_>>());
    let mut saved = reopen(&doc);
    assert_eq!(field(&fields(&saved), "size").export_of(0), Some("Small å"));
    set_value(&mut saved, "size", &FieldValue::Radio(Some("Small å".into()))).unwrap();
    reset(&mut saved, None).unwrap();
    assert_eq!(field(&fields(&saved), "size").value, before.default);

    set_value(&mut doc, "agree", &FieldValue::Check(true)).unwrap();
    set_props(&mut doc, "agree", &FieldProps { export_value: Some((0, "Accepted".into())), ..Default::default() }).unwrap();
    let check = field(&fields(&doc), "agree").clone();
    assert_eq!(check.value, vec!["Yes"]);
    assert_eq!(check.export_values(), vec!["Accepted"]);
    assert_eq!(field(&fields(&reopen(&doc)), "agree").export_of(0), Some("Accepted"));
}

#[test]
fn invalid_button_export_edits_leave_document_unchanged() {
    let mut doc = fixture();
    let before = write_incremental(&doc, &SaveOptions::default()).unwrap();
    for (field_name, index, value) in [("size", 99, "new"), ("size", 0, ""), ("size", 0, "Off"), ("size", 0, "L"), ("name", 0, "new")] {
        assert!(set_props(&mut doc, field_name, &FieldProps { export_value: Some((index, value.into())), ..Default::default() }).is_err());
        assert_eq!(write_incremental(&doc, &SaveOptions::default()).unwrap(), before);
    }
}

/// A radio group whose `/Opt` has more entries than it has widgets is not one list of export
/// values, and an export-value edit is refused rather than replacing the `/Opt` the field does not
/// read (the field reads no options for such a list, so only the file's own length tells).
#[test]
fn a_button_export_edit_is_refused_when_opt_does_not_match_the_widgets() {
    let mut doc = fixture();
    let size = field(&fields(&doc), "size").obj;
    let opt = Object::Array(["a", "b", "c"].iter().map(|t| Object::String(PdfString::text(t))).collect());
    doc.update_dict(size, |d| d.set(b"Opt".to_vec(), opt.clone())).unwrap();
    let before = write_incremental(&doc, &SaveOptions::default()).unwrap();
    let err = set_props(&mut doc, "size", &FieldProps { export_value: Some((0, "new".into())), ..Default::default() }).unwrap_err().to_string();
    assert!(err.contains("do not match its widgets"), "{err}");
    assert!(write_incremental(&doc, &SaveOptions::default()).unwrap() == before, "the document is unchanged");
}

/// A list refused after it was scanned spends its entries too: entries that are no text cost no
/// bytes, so a list of them followed by one string was scanned in full by every field sharing it.
#[test]
fn a_refused_option_list_spends_its_entries() {
    let big = format!("[{}(x)]", "1 ".repeat(500_000));
    let ints = format!("[{}]", "1 ".repeat(600_000));
    let long = "x".repeat(1 << 20);
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        "<< /Fields [8 0 R 9 0 R 10 0 R 11 0 R] >>".into(),
        format!("({long})"),
        big,
        ints,
        format!("<< /Type /Annot /Subtype /Widget /FT /Ch /T (a) /Ff 131072 /Opt [{}] /Rect [0 0 9 9] /P 3 0 R >>", "5 0 R ".repeat(40)),
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (b) /Ff 131072 /Opt 6 0 R /Rect [0 0 9 9] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (c) /Ff 131072 /Opt 6 0 R /Rect [0 0 9 9] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (e) /Ff 131072 /Opt 7 0 R /Rect [0 0 9 9] /P 3 0 R >>".into(),
    ];
    let all = fields(&document(&objs));
    assert!(["a", "b", "c"].iter().all(|n| field(&all, n).options_omitted), "the long and the shared lists are refused");
    assert!(field(&all, "e").options_omitted, "entries the refused list spent are not there for another");
}

#[test]
fn locked_button_export_edits_leave_the_document_unchanged() {
    for name in ["agree", "size"] {
        let mut doc = fixture();
        set_props(&mut doc, name, &FieldProps { locked: Some(true), ..Default::default() }).unwrap();
        let before = write_incremental(&doc, &SaveOptions::default()).unwrap();
        let error = set_props(
            &mut doc,
            name,
            &FieldProps { export_value: Some((0, "Changed".into())), tooltip: Some("Must not change".into()), ..Default::default() },
        )
        .unwrap_err();
        assert!(error.to_string().contains("locked"));
        assert_eq!(write_incremental(&doc, &SaveOptions::default()).unwrap(), before);
    }
}

/// A validate action (ISO 32000-2 Table 199 `/V`) that refuses a value is a rejection the
/// caller can tell apart: the field keeps its value and the interface drops the typing. A
/// keystroke refusal is not one: it is about the typing, which the user may want to fix.
#[test]
fn a_validate_refusal_is_a_rejection_and_a_keystroke_refusal_is_not() {
    use crate::af::Validate;
    struct Checks;
    impl Scripts for Checks {
        fn run(&mut self, event: FieldEvent, script: &str, _: &Field, value: &str, _: &[Field], _: &Document) -> ScriptResult {
            let (rc, message) = match (event, script) {
                (FieldEvent::Validate, "short") => (value.chars().count() <= 3, Some("At most 3 characters".to_string())),
                (FieldEvent::Validate, "never") => (false, None),
                (FieldEvent::Keystroke, "digits") => (value.chars().all(|c| c.is_ascii_digit()), Some("Digits only".to_string())),
                _ => (true, None),
            };
            ScriptResult { rc, value: value.to_string(), value_set: false, changes: Vec::new(), message: if rc { None } else { message } }
        }
    }
    let mut doc = one_page();
    for (i, name) in ["G_range", "H_short", "code", "never"].into_iter().enumerate() {
        let y = 10.0 + 30.0 * i as f64;
        add_field(&mut doc, 0, [10.0, y, 100.0, y + 20.0], &NewField::Text { multiline: false }, Some(name)).unwrap();
    }
    set_props(&mut doc, "G_range", &FieldProps { validate: Some(Validate::Range { min: Some(1.0), max: Some(100.0) }), ..FieldProps::default() })
        .unwrap();
    set_field_script(&mut doc, "H_short", "validate", Some("short")).unwrap();
    set_field_script(&mut doc, "code", "keystroke", Some("digits")).unwrap();
    set_field_script(&mut doc, "never", "validate", Some("never")).unwrap();
    let set = |doc: &mut Document, name: &str, v: &str| set_value_with(doc, name, &FieldValue::Text(v.into()), &mut Checks);

    assert_eq!(
        set(&mut doc, "G_range", "150"),
        Err(FormError::Rejected("Invalid value: must be greater than or equal to 1 and less than or equal to 100.".into()))
    );
    assert!(field(&fields(&doc), "G_range").value.is_empty(), "the field keeps its (blank) value");
    assert_eq!(set(&mut doc, "G_range", "50"), Ok(()));
    assert_eq!(field(&fields(&doc), "G_range").value, ["50"], "a value in range commits");
    assert_eq!(
        set(&mut doc, "G_range", "0"),
        Err(FormError::Rejected("Invalid value: must be greater than or equal to 1 and less than or equal to 100.".into()))
    );
    assert_eq!(field(&fields(&doc), "G_range").value, ["50"], "and stays when the next one is refused");

    assert_eq!(set(&mut doc, "H_short", "abcd"), Err(FormError::Rejected("At most 3 characters".into())), "the script's alert is the message");
    assert!(field(&fields(&doc), "H_short").value.is_empty());
    assert_eq!(set(&mut doc, "H_short", "abc"), Ok(()));
    assert_eq!(set(&mut doc, "never", "x"), Err(FormError::Rejected("The value entered is not valid for the field [ never ]".into())), "no alert");

    assert_eq!(set(&mut doc, "code", "x1"), Err(FormError::Invalid("Digits only".into())), "a keystroke refusal is not a rejected value");
    assert_eq!(set(&mut doc, "code", "12"), Ok(()));
}

/// A widget reached from `/Fields` as an unnamed kid of a plain field, whose own `/Parent` is an
/// unlisted password field: the quick check must still read that `/Parent` chain.
#[test]
fn a_page_widget_seen_under_fields_still_has_its_parent_chain_checked() {
    let doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [5 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
        "<< /T (grp) /Kids [6 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /Parent 7 0 R /Rect [50 700 150 720] /P 3 0 R >>".into(),
        "<< /FT /Tx /T (pin) /Ff 8192 /V (secret9) /Kids [6 0 R] >>".into(),
    ]);
    assert!(has_password_flag(&doc));
}

/// A radio button that is read-only on its own (its own `/Ff`) can't be picked, and a selected one
/// can't be switched away from, though the group as a whole is writable.
#[test]
fn a_read_only_radio_button_is_neither_picked_nor_left() {
    let lock = |doc: &mut Document, num: u32| doc.update_dict(pdfcraft_cos::ObjRef::new(num, 0), |d| d.set(b"Ff".to_vec(), Object::Int(1))).unwrap();
    let mut doc = radio_group_form();
    lock(&mut doc, 7); // Medium
    assert!(matches!(set_value(&mut doc, "size", &FieldValue::Radio(Some("M".into()))), Err(FormError::ReadOnly(_))));
    set_value(&mut doc, "size", &FieldValue::Radio(Some("L".into()))).expect("an unlocked button is picked");
    // Small (selected) locked: the group stays on it.
    let mut doc = radio_group_form();
    lock(&mut doc, 6);
    assert!(matches!(set_value(&mut doc, "size", &FieldValue::Radio(Some("L".into()))), Err(FormError::ReadOnly(_))));
    assert_eq!(field(&fields(&doc), "size").value, ["S"]);
}

/// The group's `/V` names its selection even when the button's `/AS` says nothing: a read-only
/// button that `/V` selects is not switched away from either.
#[test]
fn a_read_only_radio_button_selected_by_the_group_value_is_not_left() {
    let mut doc = radio_group_form();
    doc.update_dict(pdfcraft_cos::ObjRef::new(6, 0), |d| {
        d.set(b"Ff".to_vec(), Object::Int(1));
        d.set(b"AS".to_vec(), Object::name("Off"));
    })
    .unwrap();
    assert!(matches!(set_value(&mut doc, "size", &FieldValue::Radio(Some("L".into()))), Err(FormError::ReadOnly(_))));
    assert_eq!(field(&fields(&doc), "size").value, ["S"]);
}

/// Clearing the form skips a group held by a read-only button and still clears the rest.
#[test]
fn clearing_the_form_goes_on_past_a_group_held_by_a_read_only_button() {
    let mut doc = radio_group_form();
    doc.update_dict(pdfcraft_cos::ObjRef::new(6, 0), |d| d.set(b"Ff".to_vec(), Object::Int(1))).unwrap();
    doc.update_dict(pdfcraft_cos::ObjRef::new(9, 0), |d| d.set(b"DV".to_vec(), pdfcraft_cos::PdfString::text("Bob"))).unwrap();
    assert_eq!(reset(&mut doc, None).unwrap(), 1);
    let all = fields(&doc);
    assert_eq!(field(&all, "size").value, ["S"]);
    assert_eq!(field(&all, "name").value, ["Bob"]);
}

#[test]
/// Cosmetic field updates skip calculations, while a value write still triggers the chain.
fn script_cosmetic_mutations_do_not_run_the_calculation_chain() {
    struct Counter(usize);
    impl Scripts for Counter {
        /// Synthetic script hook that returns controlled values/side effects so the calculation-chain behavior is observable.
        fn run(&mut self, event: FieldEvent, _: &str, _: &Field, value: &str, _: &[Field], _: &Document) -> ScriptResult {
            if event == FieldEvent::Calculate {
                self.0 += 1;
            }
            ScriptResult { rc: true, value: value.into(), value_set: false, changes: Vec::new(), message: None }
        }
    }
    let mut doc = one_page();
    add_field(&mut doc, 0, [40.0, 700.0, 200.0, 730.0], &NewField::Text { multiline: false }, Some("input")).unwrap();
    add_field(&mut doc, 0, [40.0, 650.0, 200.0, 680.0], &NewField::Text { multiline: false }, Some("total")).unwrap();
    set_field_script(&mut doc, "total", "calculate", Some("event.value = 1;")).unwrap();
    let mut count = Counter(0);
    apply_script_changes(
        &mut doc,
        &[FieldChange { name: "input".into(), fill_color: Some(vec!["RGB".into(), "1".into(), "0".into(), "0".into()]), ..Default::default() }],
        &mut count,
    )
    .unwrap();
    assert_eq!(count.0, 0, "a visual change must not evaluate the whole form");
    apply_script_changes(&mut doc, &[FieldChange { name: "input".into(), value: Some(vec!["2".into()]), ..Default::default() }], &mut count).unwrap();
    assert!(count.0 > 0, "value changes still calculate dependent fields");
}

/// Three radio groups whose buttons have the on states given (`S`, `M` … or a repeated `Yes`):
/// `free` (Radio), `plain` (Radio | NoToggleToOff) and `unison` (… | RadiosInUnison).
fn radio_groups() -> Document {
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),                 // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(), // 2
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 9 0 R 10 0 R 11 0 R 13 0 R 14 0 R 15 0 R] >>".into(), // 3
        "<< /Fields [5 0 R 8 0 R 12 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),           // 4
        "<< /FT /Btn /T (free) /Ff 32768 /V /Off /Kids [6 0 R 7 0 R] >>".into(),    // 5
    ];
    let kid = |parent: usize, x: u32, state: &str| {
        format!(
            "<< /Type /Annot /Subtype /Widget /Parent {parent} 0 R /AS /Off /Rect [{x} 700 {} 715] /P 3 0 R /AP << /N << /{state} 16 0 R /Off 17 0 R >> >> >>",
            x + 15
        )
    };
    objs.push(kid(5, 100, "S")); // 6
    objs.push(kid(5, 200, "M")); // 7
    objs.push("<< /FT /Btn /T (plain) /Ff 49152 /V /Off /Kids [9 0 R 10 0 R 11 0 R] >>".into()); // 8
    objs.push(kid(8, 100, "Yes")); // 9
    objs.push(kid(8, 200, "Yes")); // 10
    objs.push(kid(8, 300, "No")); // 11
    objs.push("<< /FT /Btn /T (unison) /Ff 33603584 /V /Off /Kids [13 0 R 14 0 R 15 0 R] >>".into()); // 12
    objs.push(kid(12, 100, "Yes")); // 13
    objs.push(kid(12, 200, "Yes")); // 14
    objs.push(kid(12, 300, "No")); // 15
    objs.push("<< /Length 0 >>\nstream\n\nendstream".into()); // 16
    objs.push("<< /Length 0 >>\nstream\n\nendstream".into()); // 17
    document(&objs)
}

/// Which widgets of field `name` are on, and its value.
fn on_widgets(doc: &Document, name: &str) -> (Vec<bool>, Vec<String>) {
    let all = fields(doc);
    let f = field(&all, name);
    ((0..f.widgets.len()).map(|i| f.widget_on(i)).collect(), f.value.clone())
}

/// ISO 32000-2 Table 229, RadiosInUnison: "If clear, the buttons are mutually exclusive"; and
/// §12.7.5.2.3: without it "at most one radio button in a field shall be set at a time". Two
/// buttons sharing the on state `Yes` both show `/V /Yes`: their `/AS` alone says which is on,
/// and it survives a save.
#[test]
fn radio_buttons_sharing_an_on_state_are_exclusive_unless_in_unison() {
    let mut doc = radio_groups();
    set_value(&mut doc, "plain", &FieldValue::Widget(0)).unwrap();
    assert_eq!(on_widgets(&doc, "plain"), (vec![true, false, false], vec!["Yes".to_string()]), "only the clicked button");
    set_value(&mut doc, "plain", &FieldValue::Widget(1)).unwrap();
    let mut doc = reopen(&doc);
    assert_eq!(on_widgets(&doc, "plain"), (vec![false, true, false], vec!["Yes".to_string()]), "the other Yes, after a save");
    // Setting the value by its name keeps the button already on.
    set_value(&mut doc, "plain", &FieldValue::Radio(Some("Yes".into()))).unwrap();
    assert_eq!(on_widgets(&doc, "plain").0, [false, true, false]);
    set_value(&mut doc, "plain", &FieldValue::Widget(2)).unwrap();
    assert_eq!(on_widgets(&doc, "plain"), (vec![false, false, true], vec!["No".to_string()]));
    // From another state, the name turns on the first button that has it.
    set_value(&mut doc, "plain", &FieldValue::Radio(Some("Yes".into()))).unwrap();
    assert_eq!(on_widgets(&doc, "plain").0, [true, false, false]);
    // NoToggleToOff still keeps one on.
    assert!(matches!(set_value(&mut doc, "plain", &FieldValue::Radio(None)), Err(FormError::Invalid(_))));
    // RadiosInUnison: the buttons sharing the state turn on and off together.
    set_value(&mut doc, "unison", &FieldValue::Widget(1)).unwrap();
    assert_eq!(on_widgets(&doc, "unison"), (vec![true, true, false], vec!["Yes".to_string()]));
    set_value(&mut doc, "unison", &FieldValue::Widget(2)).unwrap();
    assert_eq!(on_widgets(&doc, "unison").0, [false, false, true]);
    // Without NoToggleToOff the group can be cleared.
    set_value(&mut doc, "free", &FieldValue::Widget(0)).unwrap();
    assert_eq!(on_widgets(&doc, "free"), (vec![true, false], vec!["S".to_string()]));
    set_value(&mut doc, "free", &FieldValue::Radio(None)).unwrap();
    assert_eq!(on_widgets(&doc, "free"), (vec![false, false], vec![]));
    // A widget that isn't there, or a field that isn't a button, is refused.
    assert!(matches!(set_value(&mut doc, "free", &FieldValue::Widget(9)), Err(FormError::Invalid(_))));
    assert!(matches!(set_value(&mut doc, "free", &FieldValue::Widget(usize::MAX)), Err(FormError::Invalid(_))));
}

/// A radio group whose buttons share the on state `Yes`, have no `/AS` and whose `/V` is `Yes`:
/// field flags `ff` on the field, entries `own` on the second button's own dictionary.
fn radio_without_as(ff: u32, own: &str) -> Document {
    document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R] >>".into(),
        "<< /Fields [5 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
        format!("<< /FT /Btn /T (r) /Ff {ff} /V /Yes /Kids [6 0 R 7 0 R 8 0 R] >>"),
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /Rect [100 700 115 715] /P 3 0 R /AP << /N << /Yes 9 0 R /Off 10 0 R >> >> >>".into(),
        format!("<< /Type /Annot /Subtype /Widget /Parent 5 0 R {own} /Rect [200 700 215 715] /P 3 0 R /AP << /N << /Yes 9 0 R /Off 10 0 R >> >> >>"),
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /Rect [300 700 315 715] /P 3 0 R /AP << /N << /No 9 0 R /Off 10 0 R >> >> >>".into(),
        "<< /Length 0 >>\nstream\n\nendstream".into(),
        "<< /Length 0 >>\nstream\n\nendstream".into(),
    ])
}

/// Table 229: without RadiosInUnison the buttons are mutually exclusive. Buttons sharing the
/// state `/V` names and lacking `/AS` can't all be on: the first is, as a set by name picks it.
#[test]
fn radio_buttons_without_as_sharing_the_value_show_one_on() {
    let doc = radio_without_as(49152, "");
    assert_eq!(on_widgets(&doc, "r").0, [true, false, false]);
    // RadiosInUnison: they are on together.
    let doc = radio_without_as(33603584, "");
    assert_eq!(on_widgets(&doc, "r").0, [true, true, false]);
    // One that has `/AS` naming the state is the one on.
    let doc = radio_without_as(49152, "/AS /Yes");
    assert_eq!(on_widgets(&doc, "r").0, [false, true, false]);
}

/// Two buttons share the on state `Yes`; the first is on by its `/AS` and the second is read-only
/// and off. `/V` is `Yes` for both, but only the first is selected: picking another option switches
/// the first off, which is allowed, and the read-only one never changes.
#[test]
fn a_read_only_button_sharing_the_on_state_of_the_selected_one_does_not_block() {
    let mut doc = radio_without_as(49152, "/Ff 1 /AS /Off");
    doc.update_dict(pdfcraft_cos::ObjRef::new(6, 0), |d| d.set(b"AS".to_vec(), Object::name("Yes"))).unwrap();
    set_value(&mut doc, "r", &FieldValue::Radio(Some("No".into()))).expect("the writable selected button may be switched off");
    assert_eq!(on_widgets(&doc, "r").0, [false, false, true]);
}

/// Selecting another button through `FieldValue::Widget` can't switch a read-only selected one off.
#[test]
fn a_read_only_selected_radio_button_is_not_left_by_picking_a_widget() {
    let mut doc = radio_group_form();
    doc.update_dict(pdfcraft_cos::ObjRef::new(6, 0), |d| d.set(b"Ff".to_vec(), Object::Int(1))).unwrap();
    assert!(matches!(set_value(&mut doc, "size", &FieldValue::Widget(2)), Err(FormError::ReadOnly(_))));
    assert_eq!(field(&fields(&doc), "size").value, ["S"]);
}

/// Table 227, ReadOnly: a processor "shall not allow a user to change the value". A button whose own
/// dictionary sets it can't be turned on by number.
#[test]
fn a_read_only_button_is_not_turned_on_by_number() {
    let mut doc = radio_without_as(49152, "/Ff 1");
    assert!(matches!(set_value(&mut doc, "r", &FieldValue::Widget(1)), Err(FormError::ReadOnly(_))));
    assert_eq!(on_widgets(&doc, "r").0, [true, false, false]);
    set_value(&mut doc, "r", &FieldValue::Widget(2)).unwrap();
    assert_eq!(on_widgets(&doc, "r").0, [false, false, true]);
}

/// A reset of named fields costs the same per field however many are named: resetting 60,000
/// fields by name is not 3.6 billion name comparisons.
#[test]
fn resetting_many_named_fields_is_not_quadratic() {
    const N: usize = 60_000;
    let kids: String = (0..N).map(|i| format!("{} 0 R ", i + 4)).collect();
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 3 0 R >>".into(),
        "<< /Type /Pages /Kids [] /Count 0 >>".into(),
        format!("<< /Fields [{kids}] >>"),
    ];
    objs.extend((0..N).map(|i| format!("<< /FT /Tx /T (f{i}) /V (a) /DV (a) >>")));
    let mut doc = document(&objs);
    let names: Vec<String> = (0..N).map(|i| format!("f{i}")).collect();
    let started = std::time::Instant::now();
    assert_eq!(reset(&mut doc, Some(&names)).unwrap(), 0);
    assert!(started.elapsed() < std::time::Duration::from_secs(5), "took {:?}", started.elapsed());
    assert!(matches!(reset(&mut doc, Some(&["f0".to_string(), "nope".to_string()])), Err(FormError::NoSuchField(n)) if n == "nope"));
}

/// Two check box fields of two kids each: `pair` with the on states `A` and `B` (and `/DV /B`),
/// `same` with `Yes` twice.
fn check_box_kids() -> Document {
    let kid = |parent: usize, x: u32, state: &str| {
        format!(
            "<< /Type /Annot /Subtype /Widget /Parent {parent} 0 R /AS /Off /Rect [{x} 700 {} 715] /P 3 0 R /AP << /N << /{state} 10 0 R /Off 11 0 R >> >> >>",
            x + 15
        )
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),                 // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(), // 2
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R 9 0 R] >>".into(), // 3
        "<< /Fields [5 0 R 12 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),                 // 4
        "<< /FT /Btn /T (pair) /V /Off /DV /B /Kids [6 0 R 7 0 R] >>".into(),       // 5
        kid(5, 100, "A"),                                                           // 6
        kid(5, 200, "B"),                                                           // 7
        kid(12, 100, "Yes"),                                                        // 8
        kid(12, 200, "Yes"),                                                        // 9
        "<< /Length 0 >>\nstream\n\nendstream".into(),                              // 10
        "<< /Length 0 >>\nstream\n\nendstream".into(),                              // 11
        "<< /FT /Btn /T (same) /V /Off /Kids [8 0 R 9 0 R] >>".into(),              // 12
    ];
    document(&objs)
}

/// ISO 32000-2 §12.7.5.2.3: a check box field's `/V` is the on state of its kid that is on, and
/// its kids can have different on states (Table 230). Naming `B` ticks `B` and clears `A`;
/// "checked" keeps the kid that is on; a reset goes back to `/DV /B`. Kids sharing `Yes` tick
/// together (EXAMPLE 2).
#[test]
fn check_box_kids_with_different_on_states_tick_one_at_a_time() {
    let mut doc = check_box_kids();
    set_value(&mut doc, "pair", &FieldValue::Text("A".into())).unwrap();
    assert_eq!(on_widgets(&doc, "pair"), (vec![true, false], vec!["A".to_string()]));
    set_value(&mut doc, "pair", &FieldValue::Text("B".into())).unwrap();
    let mut doc = reopen(&doc);
    assert_eq!(on_widgets(&doc, "pair"), (vec![false, true], vec!["B".to_string()]), "B, after a save");
    set_value(&mut doc, "pair", &FieldValue::Check(true)).unwrap();
    assert_eq!(on_widgets(&doc, "pair").0, [false, true], "checked keeps the kid that is on");
    set_value(&mut doc, "pair", &FieldValue::Check(false)).unwrap();
    assert_eq!(on_widgets(&doc, "pair"), (vec![false, false], vec![]));
    set_value(&mut doc, "pair", &FieldValue::Check(true)).unwrap();
    assert_eq!(on_widgets(&doc, "pair").0, [true, false], "from off, checked takes the first kid");
    reset(&mut doc, None).unwrap();
    assert_eq!(on_widgets(&doc, "pair"), (vec![false, true], vec!["B".to_string()]), "reset goes back to /DV /B");
    // Kids sharing an on state tick and untick together.
    set_value(&mut doc, "same", &FieldValue::Text("Yes".into())).unwrap();
    assert_eq!(on_widgets(&doc, "same"), (vec![true, true], vec!["Yes".to_string()]));
    set_value(&mut doc, "same", &FieldValue::Check(false)).unwrap();
    assert_eq!(on_widgets(&doc, "same").0, [false, false]);
    assert!(matches!(set_value(&mut doc, "pair", &FieldValue::Text("C".into())), Err(FormError::Invalid(_))));
    // A script that sets the value to B ticks B.
    let to_b = FieldChange { name: "pair".into(), value: Some(vec!["B".into()]), ..FieldChange::default() };
    set_value(&mut doc, "pair", &FieldValue::Text("A".into())).unwrap();
    apply_script_changes(&mut doc, &[to_b], &mut NoScripts).unwrap();
    assert_eq!(on_widgets(&doc, "pair"), (vec![false, true], vec!["B".to_string()]), "a script's B");
}

/// A one-page form with list box `dup` (single select unless `ff` says otherwise) whose first two
/// options share the export value `1`, plus `extra` entries (`/V`, `/I`) on the field.
fn duplicate_exports(ff: u32, extra: &str) -> Document {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [6 0 R] /NeedAppearances true /DA (/Helv 10 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Ch /T (dup) /Ff {ff} /Opt [[(1) (One-A)] [(1) (One-B)] [(2) (Two)]] {extra} /Rect [50 700 200 746] /P 3 0 R >>"
        ),
    ];
    document(&objs)
}

/// The bottom edges of the highlighted rows in a list box appearance, top row first.
fn highlighted_rows(appearance: &str) -> Vec<String> {
    let lines: Vec<&str> = appearance.lines().collect();
    lines.windows(2).filter(|w| w[0] == "0.6 0.75 0.86 rg").map(|w| w[1].split(' ').nth(1).unwrap_or_default().to_string()).collect()
}

/// The rows the display copy (`/NeedAppearances`) highlights in `dup`.
fn shown_rows(doc: &Document) -> Vec<String> {
    let copy = with_field_appearances(doc).expect("the form leaves its appearances to the viewer");
    highlighted_rows(&ap(&copy, &field(&fields(&copy), "dup").widgets[0]))
}

/// ISO 32000-2 Table 234: `/I` "shall be used when two or more elements in the Opt array have
/// different names but the same export value". `/V (1)` with `/I [1]` selects One-B alone, not
/// every option exporting `1`.
#[test]
fn a_list_box_with_duplicate_export_values_selects_the_option_i_names() {
    let doc = duplicate_exports(0, "/V (1) /I [1]");
    let dup = field(&fields(&doc), "dup").clone();
    assert_eq!(dup.selected, [1]);
    assert_eq!(dup.display_value(), "One-B");
    let one_b = shown_rows(&doc);
    assert_eq!(one_b.len(), 1, "one highlighted row");
    // The same field with /I [0] highlights the row above it.
    let one_a = shown_rows(&duplicate_exports(0, "/V (1) /I [0]"));
    assert_eq!(one_a.len(), 1);
    assert_ne!(one_a, one_b, "One-A and One-B are different rows");
    let row = |s: &[String]| s.first().and_then(|y| y.parse::<f64>().ok()).unwrap();
    assert!(row(&one_b) < row(&one_a), "One-B is drawn below One-A");
}

/// Without a usable `/I`, `/V` decides (Table 234: "If the items identified by this entry differ
/// from those in the V entry …, the V entry shall be used"), and an export value two options
/// share selects the first of them. A malformed `/I` never panics.
#[test]
fn an_unusable_i_falls_back_to_the_first_option_with_the_value() {
    for (extra, multi, want) in [
        ("/V (1)", 0, vec![0]),                           // no /I: the first option exporting 1
        ("/V (1) /I [5]", 0, vec![0]),                    // out of range
        ("/V (1) /I [-1]", 0, vec![0]),                   // negative
        ("/V (1) /I [(1)]", 0, vec![0]),                  // not an integer
        ("/V (1) /I [1.5]", 0, vec![0]),                  // not a whole number
        ("/V (1) /I 1", 0, vec![0]),                      // not an array
        ("/V (1) /I [2]", 0, vec![0]),                    // names Two, which /V doesn't
        ("/V (1) /I []", 0, vec![0]),                     // names nothing
        ("/V [(1) (2)] /I [2 1]", 1 << 21, vec![0, 2]),   // not ascending
        ("/V [(1) (2)] /I [1 1 2]", 1 << 21, vec![0, 2]), // repeated
        ("/V [(1) (2)] /I [1 2]", 1 << 21, vec![1, 2]),   // usable: One-B and Two
        ("/V [(1) (1)] /I [0 1]", 1 << 21, vec![0, 1]),   // usable: both options exporting 1
        ("/V [(1) (1)] /I [1]", 1 << 21, vec![0]),        // names one item where /V names two
        ("/V [] /I [1]", 0, vec![]),                      // an empty value selects nothing
        ("/V (9)", 0, vec![]),                            // no option exports 9
    ] {
        let doc = duplicate_exports(multi, extra);
        assert_eq!(field(&fields(&doc), "dup").selected, want, "{extra}");
        assert_eq!(shown_rows(&doc).len(), want.len(), "{extra}");
    }
    // Pure: positions past the options or unlike the values are ignored.
    let options = [("1".to_string(), "One-A".to_string()), ("1".to_string(), "One-B".to_string())];
    assert_eq!(selected_options(&options, &["1".into()], Some(&[1])), [1]);
    assert_eq!(selected_options(&options, &["1".into()], Some(&[7])), [0]);
    assert_eq!(selected_options(&options, &[], Some(&[])), Vec::<usize>::new());
}

/// Picking an option by position writes its export value to `/V` and its position to `/I`, so a
/// pick of One-A or One-B survives a save and reopen; picking by display text does the same.
#[test]
fn picking_one_of_two_options_with_the_same_export_value_round_trips() {
    for (value, want) in [
        (FieldValue::ChoiceIndices(vec![0]), 0),
        (FieldValue::ChoiceIndices(vec![1]), 1),
        (FieldValue::Text("One-B".into()), 1),
        (FieldValue::Text("One-A".into()), 0),
        (FieldValue::Choice(vec!["1".into()]), 0),
    ] {
        let mut doc = duplicate_exports(0, "/V (1) /I [1]");
        set_value(&mut doc, "dup", &value).unwrap();
        let doc = reopen(&doc);
        let dup = field(&fields(&doc), "dup").clone();
        let d = doc.get(dup.obj).as_dict().cloned().unwrap();
        assert_eq!(d.get(b"V").and_then(|v| v.as_string()).map(|s| s.to_text()).as_deref(), Some("1"), "{value:?}: /V is one string");
        let i: Vec<i64> = d.get(b"I").and_then(|i| i.as_array()).unwrap().iter().filter_map(Object::as_int).collect();
        assert_eq!(i, [want as i64], "{value:?}");
        assert_eq!(dup.selected, [want], "{value:?}");
        assert_eq!(highlighted_rows(&ap(&doc, &dup.widgets[0])).len(), 1, "{value:?}: its saved look highlights one row");
    }
    // The saved look highlights the row picked, not the first with its value.
    let saved = |pick: usize| {
        let mut doc = duplicate_exports(0, "");
        set_value(&mut doc, "dup", &FieldValue::ChoiceIndices(vec![pick])).unwrap();
        highlighted_rows(&ap(&doc, &field(&fields(&doc), "dup").widgets[0]))
    };
    assert_ne!(saved(0), saved(1));
    // Positions are checked: out of range, or several in a single-select list.
    let mut doc = duplicate_exports(0, "");
    assert!(matches!(set_value(&mut doc, "dup", &FieldValue::ChoiceIndices(vec![3])), Err(FormError::Invalid(_))));
    assert!(matches!(set_value(&mut doc, "dup", &FieldValue::ChoiceIndices(vec![usize::MAX])), Err(FormError::Invalid(_))));
    assert!(matches!(set_value(&mut doc, "dup", &FieldValue::ChoiceIndices(vec![0, 1])), Err(FormError::Invalid(_))));
    // A multi-select list takes both options that share the value, in ascending /I.
    let mut doc = duplicate_exports(1 << 21, "");
    set_value(&mut doc, "dup", &FieldValue::ChoiceIndices(vec![1, 0])).unwrap();
    let doc = reopen(&doc);
    let dup = field(&fields(&doc), "dup").clone();
    assert_eq!(dup.value, ["1", "1"]);
    assert_eq!(dup.selected, [0, 1]);
    assert_eq!(dup.picked_in_order(), [0, 1]);
    // A check box can't take positions.
    let mut doc = fixture();
    assert!(matches!(set_value(&mut doc, "agree", &FieldValue::ChoiceIndices(vec![0])), Err(FormError::Invalid(_))));
}

/// A file can hold a list box with very many options and values. Matching values to options
/// takes one lookup per value, not a scan of the options (or of the selection) for each, so
/// reading and showing such a field stays fast. Two options share each export value, and every
/// result still names the first option exporting a value, or the next one selected.
#[test]
fn many_options_and_values_match_in_linear_time() {
    const N: usize = 100_000;
    let options: Vec<(String, String)> = (0..2 * N).map(|i| (format!("e{}", i / 2), format!("d{i}"))).collect();
    let values: Vec<String> = (0..N).rev().map(|k| format!("e{k}")).collect();
    let started = std::time::Instant::now();
    let selected = selected_options(&options, &values, None);
    assert_eq!(selected, (0..N).map(|k| 2 * k).collect::<Vec<_>>(), "the first option exporting each value");
    let took = started.elapsed();
    assert!(took < std::time::Duration::from_secs(2), "selected_options took {took:?}");

    let mut list = field(&fields(&fixture()), "toppings").clone();
    list.options = options;
    list.value = values;
    list.selected = (0..2 * N).collect();
    let started = std::time::Instant::now();
    let order = list.picked_in_order();
    let shown = list.display_value();
    let took = started.elapsed();
    assert!(took < std::time::Duration::from_secs(2), "picked_in_order and display_value took {took:?}");
    // The values name e{N-1} first: its first option, then down to e0; the second option of
    // each value is selected without a value naming it, so it follows in ascending order.
    assert_eq!(order.first(), Some(&(2 * (N - 1))));
    assert_eq!(order.get(N - 1), Some(&0));
    assert_eq!(order.get(N..), Some(&(0..N).map(|k| 2 * k + 1).collect::<Vec<_>>()[..]));
    assert!(shown.starts_with(&format!("d{}, d{}", 2 * (N - 1), 2 * (N - 2))), "{}", shown.get(..40).unwrap_or(&shown));
}

/// A one-page form with list box `pair` (single select unless `ff` says otherwise) of three
/// countries, plus `extra` entries (`/V`, `/DV`, `/I`) on the field.
fn countries(ff: u32, extra: &str) -> Document {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [6 0 R] /NeedAppearances true /DA (/Helv 10 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        format!(
            "<< /Type /Annot /Subtype /Widget /FT /Ch /T (pair) /Ff {ff} /Opt [[(TW) (Taiwan)] [(JP) (Japan)] [(US) (United States)]] {extra} /Rect [50 700 200 746] /P 3 0 R >>"
        ),
    ];
    document(&objs)
}

/// ISO 32000-2 Table 233, MultiSelect: "if clear, at most one item shall be selected". A list box
/// without it given `/V [(TW) (JP)]` holds and shows Taiwan alone, and opening it changes nothing
/// in the file.
#[test]
fn a_single_select_list_given_several_values_shows_the_first() {
    for (extra, multi, value, want) in [
        ("/V [(TW) (JP)]", 0, vec!["TW"], vec![0]),
        ("/V [(JP) (TW)]", 0, vec!["JP"], vec![1]),
        ("/V [(TW) (JP)] /I [0 1]", 0, vec!["TW"], vec![0]), // /I names more than the one value
        ("/V [(XX) (JP)]", 0, vec!["XX"], vec![]),           // the first value is no option
        ("/V []", 0, vec![], vec![]),
        ("/V [(TW) (JP)]", 1 << 21, vec!["TW", "JP"], vec![0, 1]), // multi-select keeps both
    ] {
        let doc = countries(multi, extra);
        let pair = field(&fields(&doc), "pair").clone();
        assert_eq!(pair.value, value, "{extra}");
        assert_eq!(pair.selected, want, "{extra}");
        let copy = with_field_appearances(&doc).expect("left to the viewer");
        assert_eq!(highlighted_rows(&ap(&copy, &field(&fields(&copy), "pair").widgets[0])).len(), want.len(), "{extra}");
        // Reading and drawing the display copy leaves the field's own /V as it was.
        let v = doc.get(pair.obj).as_dict().and_then(|d| d.get(b"V").cloned()).unwrap();
        assert!(matches!(v, Object::Array(_)), "{extra}: {v:?}");
    }
    // Two options selected by /I alone in a single-select list: the first.
    let doc = duplicate_exports(0, "/V (1) /I [0 1]");
    assert_eq!(field(&fields(&doc), "dup").selected, [0]);
}

/// Picking a row in such a list writes one string to `/V` and that option's position to `/I`,
/// and Clear form goes back to the first value of an array `/DV` instead of refusing it.
#[test]
fn picking_in_a_single_select_list_given_several_values_writes_one() {
    for (pick, export, index) in [(FieldValue::ChoiceIndices(vec![2]), "US", 2), (FieldValue::Choice(vec!["JP".into()]), "JP", 1)] {
        let mut doc = countries(0, "/V [(TW) (JP)] /I [0 1]");
        set_value(&mut doc, "pair", &pick).unwrap();
        let doc = reopen(&doc);
        let pair = field(&fields(&doc), "pair").clone();
        let d = doc.get(pair.obj).as_dict().cloned().unwrap();
        assert_eq!(d.get(b"V").and_then(|v| v.as_string()).map(|s| s.to_text()).as_deref(), Some(export), "{pick:?}: /V is one string");
        let i: Vec<i64> = d.get(b"I").and_then(|i| i.as_array()).unwrap().iter().filter_map(Object::as_int).collect();
        assert_eq!(i, [index], "{pick:?}");
        assert_eq!((pair.value, pair.selected), (vec![export.to_string()], vec![index as usize]));
    }
    let mut doc = countries(0, "/V (US) /DV [(JP) (TW)]");
    assert_eq!(reset(&mut doc, None).unwrap(), 1);
    let pair = field(&fields(&doc), "pair").clone();
    assert_eq!((pair.value, pair.selected), (vec!["JP".to_string()], vec![1]));
}

/// A position picked twice is written once in both `/V` and `/I`, so they still match item for
/// item and the option picked (the second of two sharing an export value) comes back on reopen.
#[test]
fn a_position_picked_twice_is_written_once_in_v_and_i() {
    let mut doc = duplicate_exports(1 << 21, "");
    set_value(&mut doc, "dup", &FieldValue::ChoiceIndices(vec![1, 1])).unwrap();
    let dup = field(&fields(&doc), "dup").clone();
    let d = doc.get(dup.obj).as_dict().cloned().unwrap();
    let v: Vec<String> = match d.get(b"V") {
        Some(Object::Array(a)) => a.iter().filter_map(|o| o.as_string().map(|s| s.to_text())).collect(),
        Some(o) => o.as_string().map(|s| vec![s.to_text()]).unwrap_or_default(),
        None => Vec::new(),
    };
    let i: Vec<i64> = d.get(b"I").and_then(|i| i.as_array()).map(|a| a.iter().filter_map(Object::as_int).collect()).unwrap_or_default();
    assert_eq!((v, i), (vec!["1".to_string()], vec![1]), "one entry each");
    assert_eq!(dup.selected, [1], "One-B, not One-A");
}

/// A same-name twin listing the options sharing an export value in another order is given the
/// option picked, not the one at the same position: `/I` is mapped to the twin's own options.
#[test]
fn a_twin_with_options_in_another_order_gets_the_option_picked() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R] >>".into(),
        "<< /Fields [6 0 R 7 0 R] /NeedAppearances true /DA (/Helv 10 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (dup) /Ff 0 /Opt [[(1) (One-A)] [(1) (One-B)] [(2) (Two)]] /Rect [50 700 200 746] /P 3 0 R >>"
            .into(),
        "<< /Type /Annot /Subtype /Widget /FT /Ch /T (dup) /Ff 0 /Opt [[(1) (One-B)] [(1) (One-A)] [(2) (Two)]] /Rect [50 600 200 646] /P 3 0 R >>"
            .into(),
    ];
    let mut doc = document(&objs);
    set_value(&mut doc, "dup", &FieldValue::ChoiceIndices(vec![1])).unwrap();
    let all = fields(&doc);
    let twin = all.iter().find(|f| f.obj == pdfcraft_cos::ObjRef::new(7, 0)).unwrap();
    let i: Vec<i64> = doc
        .get(twin.obj)
        .as_dict()
        .and_then(|d| d.get(b"I").and_then(|i| i.as_array().cloned()))
        .unwrap_or_default()
        .iter()
        .filter_map(Object::as_int)
        .collect();
    assert_eq!(i, [0], "One-B is first in the twin's options");
    assert_eq!(twin.selected, [0]);
}

/// A `/MK /BC` or `/BG` written `[1 0 0 null]` is CMYK with the null as 0, as annotation `/C`
/// colours are read (PDFBOX-2699), not RGB from the three numbers left; three numbers stay RGB.
#[test]
fn a_four_entry_mk_colour_with_a_null_is_cmyk_with_zero() {
    let widget = |name: &str, mk: &str| {
        format!("<< /Type /Annot /Subtype /Widget /FT /Btn /T ({name}) /Rect [50 700 70 720] /P 3 0 R /MK << {mk} >> /BS << /W 1 /S /S >> >>")
    };
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R] >>".into(),
        "<< /Fields [5 0 R 6 0 R] >>".into(),
        widget("cmyk", "/BG [0 0 1 null] /BC [1 0 0 null]"),
        widget("rgb", "/BG [0 0 1] /BC [1 0 0]"),
    ];
    let mut doc = document(&objs);
    let off = |doc: &mut Document, name: &str| {
        redraw_field(doc, name).unwrap();
        let all = fields(doc);
        let w = field(&all, name).widgets[0].obj;
        let wd = doc.get(w).as_dict().cloned().unwrap();
        let n = doc.resolve(wd.get(b"AP").unwrap().as_dict().unwrap().get(b"N").unwrap());
        let r = n.as_dict().unwrap().reference(b"Off").expect("an Off appearance");
        let Object::Stream(s) = &*doc.get(r) else { panic!("Off is a stream") };
        String::from_utf8_lossy(&s.decoded().unwrap()).into_owned()
    };
    let cmyk = off(&mut doc, "cmyk");
    assert!(cmyk.contains("0 0 1 0 k") && cmyk.contains("1 0 0 0 K"), "CMYK background and border: {cmyk}");
    let rgb = off(&mut doc, "rgb");
    assert!(rgb.contains("0 0 1 rg") && rgb.contains("1 0 0 RG"), "three numbers stay RGB: {rgb}");
}

/// A Simple calculation counts the first value of a multiple-selection list, as `main` always
/// has, so the native total and `AFSimple_Calculate` in a script agree.
#[test]
fn simple_calculation_counts_the_first_value_of_a_multiple_selection_list() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R 6 0 R] >>".into(),
        "<< /Fields [5 0 R 6 0 R] /CO [6 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Ch /Ff 2097152 /T (picks) /Opt [(4) (6)] /V [(4) (6)] /Rect [50 700 250 760] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (total) /Rect [50 640 250 660] /P 3 0 R /AA << /C << /S /JavaScript /JS (AFSimple_Calculate\\(\"SUM\", new Array\\(\"picks\"\\)\\);) >> >> >>".into(),
    ];
    let mut doc = document(&objs);
    assert_eq!(field(&fields(&doc), "picks").value, ["4", "6"]);
    recalculate(&mut doc).unwrap();
    assert_eq!(field(&fields(&doc), "total").value, ["4"]);
}

/// A page with open and close actions of its own (one script a stream), an animation's widget
/// with page actions (one of them not a script), buttons acting on mouse down, and a screen
/// annotation with page-open and page-close actions.
fn page_actions_fixture() -> Document {
    document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [4 0 R 5 0 R 6 0 R] >> >>".into(), // 1
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(), // 2
        "<< /Type /Page /Parent 2 0 R /AA << /O << /S /JavaScript /JS (page_open\\(\\);) >> /C << /S /JavaScript /JS 7 0 R >> >> /Annots [4 0 R 5 0 R 6 0 R 8 0 R] >>".into(), // 3
        "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (anim) /Rect [0 0 100 100] /P 3 0 R /AA << /PO << /S /JavaScript /JS (start\\(\\);) >> /PV << /S /JavaScript /JS (start\\(\\);) >> /PC << /S /JavaScript /JS (stop\\(\\);) >> /PI << /S /URI /URI (https://example.com) >> >> >>".into(), // 4
        "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (step) /Rect [0 0 10 10] /P 3 0 R /AA << /D << /S /JavaScript /JS (step\\(\\);) >> >> >>".into(), // 5
        "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (both) /Rect [20 0 30 10] /P 3 0 R /AA << /D << /S /JavaScript /JS (down\\(\\);) >> /U << /S /JavaScript /JS (up\\(\\);) >> >> >>".into(), // 6
        "<< /Length 7 >>\nstream\nclose()\nendstream".into(), // 7
        "<< /Type /Annot /Subtype /Screen /Rect [0 0 1 1] /AA << /PO << /S /JavaScript /JS (screen\\(\\);) >> /PC << /S /JavaScript /JS (screen_close\\(\\);) >> /PI << /S /JavaScript /JS (screen_hide\\(\\);) >> >> >>".into(), // 8
    ])
}

#[test]
fn page_scripts_open_the_page_first_and_close_its_annotations_first() {
    let doc = page_actions_fixture();
    let open = page_scripts(&doc, 0, PageEvent::Open);
    let got: Vec<(Option<&str>, &str)> = open.iter().map(|s| (s.field.as_deref(), s.script.as_str())).collect();
    assert_eq!(got, [(None, "page_open();"), (Some("anim"), "start();"), (Some("anim"), "start();"), (None, "screen();")]);
    let close = page_scripts(&doc, 0, PageEvent::Close);
    let got: Vec<(Option<&str>, &str)> = close.iter().map(|s| (s.field.as_deref(), s.script.trim())).collect();
    assert_eq!(
        got,
        [(Some("anim"), "stop();"), (None, "screen_close();"), (None, "screen_hide();"), (None, "close()")],
        "a URI action is not a script"
    );
    assert!(page_scripts(&doc, 1, PageEvent::Open).is_empty(), "no such page");
}

// ── Edit all JavaScripts: the inventory and editing by id ─────────────────────────────────

/// A page with a link, a field with actions, a bookmark, a named script, an open action chain
/// and document actions: one script of every place a script can live.
fn every_script_doc() -> Document {
    document(&[
        // 1 catalog
        "<< /Type /Catalog /Pages 2 0 R /Names << /JavaScript 8 0 R >> /OpenAction 9 0 R /AA << /WS 11 0 R /DS 12 0 R >> /AcroForm << /Fields [6 0 R] >> /Outlines 13 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        // 3 page with its own action and annots
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /AA << /O << /S /JavaScript /JS (pageOpen();) >> >> /Annots [5 0 R 6 0 R] >>".into(),
        "<< /Unused true >>".into(),
        // 5 link
        "<< /Type /Annot /Subtype /Link /Rect [0 0 10 10] /A << /S /JavaScript /JS (linkClick();) >> >>".into(),
        // 6 widget field
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (total) /Rect [0 20 10 30] /Keep (me) /AA << /K << /S /JavaScript /JS (keystroke();) /Extra 1 >> /C 7 0 R >> /A << /S /JavaScript /JS (mouseUp();) >> >>".into(),
        "<< /S /JavaScript /JS (calc();) >>".into(),
        // 8 named tree
        "<< /Names [(alpha) 10 0 R (beta) << /S /JavaScript /JS (b();) >>] >>".into(),
        // 9 open action with a chain
        "<< /S /JavaScript /JS (open1();) /Next << /S /JavaScript /JS (open2();) >> >>".into(),
        "<< /S /JavaScript /JS (a();) >>".into(),
        "<< /S /JavaScript /JS (willSave();) >>".into(),
        "<< /S /JavaScript /JS (didSave();) >>".into(),
        // 13 outlines
        "<< /Type /Outlines /First 14 0 R /Last 14 0 R >>".into(),
        "<< /Title (Go) /Parent 13 0 R /A << /S /JavaScript /JS (bookmark();) >> >>".into(),
    ])
}

fn listed(doc: &Document) -> Vec<(String, ScriptKind, String, Option<String>)> {
    javascripts(doc).entries.into_iter().map(|e| (e.id, e.kind, e.trigger, e.code)).collect()
}

/// The fingerprint listed for `id`, or one that matches nothing.
fn fp(doc: &Document, id: &str) -> String {
    javascripts(doc).entries.into_iter().find(|e| e.id == id).map_or_else(|| "none".to_string(), |e| e.fingerprint)
}

/// `set_javascript` with the fingerprint the list shows now.
fn set_js(doc: &mut Document, id: &str, code: &str) -> Result<(), FormError> {
    let expect = fp(doc, id);
    set_javascript(doc, id, &expect, code)
}

/// `remove_javascript` with the fingerprint the list shows now.
fn remove_js(doc: &mut Document, id: &str) -> Result<(), FormError> {
    let expect = fp(doc, id);
    remove_javascript(doc, id, &expect)
}

fn code_of(doc: &Document, id: &str) -> Option<String> {
    javascripts(doc).entries.into_iter().find(|e| e.id == id).and_then(|e| e.code)
}

#[test]
fn javascripts_lists_every_place_a_script_lives() {
    let doc = every_script_doc();
    let inv = javascripts(&doc);
    assert!(!inv.capped);
    let find = |code: &str| inv.entries.iter().find(|e| e.code.as_deref() == Some(code)).unwrap_or_else(|| panic!("{code} not listed"));
    let a = find("a();");
    assert_eq!((a.kind, a.name.as_deref()), (ScriptKind::Document, Some("alpha")));
    assert_eq!(find("b();").id, "catalog/Names/JavaScript/Names[3]");
    assert_eq!((find("open1();").kind, find("open1();").id.as_str()), (ScriptKind::OpenAction, "catalog/OpenAction"));
    assert_eq!(find("open2();").id, "catalog/OpenAction/Next");
    assert_eq!((find("willSave();").kind, find("willSave();").trigger.as_str()), (ScriptKind::DocumentAction, "Will Save"));
    assert_eq!(find("didSave();").trigger, "Did Save");
    let page = find("pageOpen();");
    assert_eq!((page.kind, page.page, page.trigger.as_str()), (ScriptKind::Page, Some(1), "Page Open"));
    let link = find("linkClick();");
    assert_eq!((link.kind, link.page), (ScriptKind::Link, Some(1)));
    let key = find("keystroke();");
    assert_eq!((key.kind, key.field.as_deref(), key.page, key.trigger.as_str()), (ScriptKind::Field, Some("total"), Some(1), "Keystroke"));
    assert_eq!(find("mouseUp();").trigger, "Mouse Up");
    assert_eq!((find("calc();").trigger.as_str(), find("calc();").id.as_str()), ("Calculate", "obj:6/AA/C"));
    let bm = find("bookmark();");
    assert_eq!((bm.kind, bm.name.as_deref()), (ScriptKind::Bookmark, Some("Go")));
    // Each script once, though the field is reached from its page and from the field tree.
    let ids: std::collections::HashSet<_> = inv.entries.iter().map(|e| &e.id).collect();
    assert_eq!(ids.len(), inv.entries.len());
    assert_eq!(inv.entries.len(), 12);
}

#[test]
fn set_javascript_changes_only_the_code_and_survives_a_save() {
    let mut doc = every_script_doc();
    let id = "obj:6/AA/K";
    assert_eq!(code_of(&doc, id).as_deref(), Some("keystroke();"));
    let before = listed(&doc);
    set_js(&mut doc, id, "event.rc = false;").unwrap();
    // The action's other keys, and the rest of the widget, are as they were.
    let widget = doc.get(ObjRef::new(6, 0));
    let wd = widget.as_dict().unwrap();
    assert!(wd.get(b"Keep").is_some());
    let k = doc.resolve(wd.get(b"AA").unwrap());
    let k = doc.resolve(k.as_dict().unwrap().get(b"K").unwrap());
    assert!(k.as_dict().unwrap().get(b"Extra").is_some());
    let after = listed(&reopen(&doc));
    assert_eq!(before.len(), after.len());
    for (b, a) in before.iter().zip(&after) {
        assert_eq!((&b.0, b.1, &b.2), (&a.0, a.1, &a.2));
        if a.0 == id {
            assert_eq!(a.3.as_deref(), Some("event.rc = false;"));
        } else {
            assert_eq!(a.3, b.3, "{} changed", a.0);
        }
    }
    // Indirect and direct, in a name tree and in a chain.
    set_js(&mut doc, "obj:6/AA/C", "c2();").unwrap();
    set_js(&mut doc, "catalog/Names/JavaScript/Names[3]", "b2();").unwrap();
    set_js(&mut doc, "catalog/OpenAction/Next", "open3();").unwrap();
    assert_eq!(code_of(&doc, "obj:6/AA/C").as_deref(), Some("c2();"));
    assert_eq!(code_of(&doc, "catalog/Names/JavaScript/Names[3]").as_deref(), Some("b2();"));
    assert_eq!(code_of(&doc, "catalog/OpenAction/Next").as_deref(), Some("open3();"));
    assert_eq!(code_of(&doc, "catalog/OpenAction").as_deref(), Some("open1();"));
}

#[test]
fn remove_javascript_drops_the_slot_and_keeps_the_chain() {
    let mut doc = every_script_doc();
    remove_js(&mut doc, "obj:6/AA/K").unwrap();
    assert!(code_of(&doc, "obj:6/AA/K").is_none());
    assert_eq!(code_of(&doc, "obj:6/AA/C").as_deref(), Some("calc();"));
    // A named script goes with its name.
    remove_js(&mut doc, "catalog/Names/JavaScript/Names[1]").unwrap();
    let names: Vec<_> = javascripts(&doc).entries.into_iter().filter(|e| e.kind == ScriptKind::Document).filter_map(|e| e.name).collect();
    assert_eq!(names, ["beta"]);
    // The first of a chain: the action chained after it takes its place.
    remove_js(&mut doc, "obj:9").unwrap_err();
    remove_js(&mut doc, "catalog/OpenAction").unwrap();
    let open: Vec<_> = javascripts(&doc).entries.into_iter().filter(|e| e.kind == ScriptKind::OpenAction).filter_map(|e| e.code).collect();
    assert_eq!(open, ["open2();"]);
}

#[test]
fn an_id_that_no_longer_leads_to_a_script_is_refused() {
    let mut doc = every_script_doc();
    remove_js(&mut doc, "obj:6/AA/K").unwrap();
    for id in ["obj:6/AA/K", "obj:6/A/Nope", "obj:4", "obj:999", "catalog/Names", "", "obj:x", "obj:6/AA/K[", "../etc", "obj:3/Annots[9]"] {
        let before = listed(&doc);
        let e = set_js(&mut doc, id, "x").unwrap_err().to_string();
        assert!(e.contains("list the JavaScripts again"), "{id}: {e}");
        assert!(remove_js(&mut doc, id).is_err(), "{id}");
        assert_eq!(listed(&doc), before, "{id} changed the document");
    }
}

#[test]
fn a_cyclic_next_chain_lists_each_action_once() {
    let doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /OpenAction 3 0 R >>".into(),
        "<< /Type /Pages /Kids [] /Count 0 >>".into(),
        "<< /S /JavaScript /JS (one();) /Next 4 0 R >>".into(),
        "<< /S /JavaScript /JS (two();) /Next 3 0 R >>".into(),
    ]);
    assert_eq!(listed(&doc).iter().map(|e| e.3.clone().unwrap()).collect::<Vec<_>>(), ["one();", "two();"]);
}

#[test]
fn a_cyclic_name_tree_and_outline_terminate() {
    let doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /Names << /JavaScript 3 0 R >> /Outlines 4 0 R >>".into(),
        "<< /Type /Pages /Kids [] /Count 0 >>".into(),
        "<< /Kids [3 0 R] /Names [(a) << /S /JavaScript /JS (a();) >>] >>".into(),
        "<< /First 5 0 R >>".into(),
        "<< /Title (x) /First 5 0 R /Next 5 0 R /A << /S /JavaScript /JS (b();) >> >>".into(),
    ]);
    assert_eq!(listed(&doc).len(), 2);
}

#[test]
fn a_huge_script_is_cut_and_refused_on_edit_and_a_missing_or_binary_one_is_listed_without_code() {
    let huge = "x".repeat(2 << 20);
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /OpenAction 3 0 R /AA << /WS 4 0 R /WC 5 0 R /DS 6 0 R >> >>".into(),
        "<< /Type /Pages /Kids [] /Count 0 >>".into(),
        format!("<< /S /JavaScript /JS ({huge}) >>"),
        "<< /S /JavaScript >>".into(),
        "<< /S /JavaScript /JS 7 0 R >>".into(),
        "<< /S /JavaScript /JS 42 >>".into(),
        // A stream with a filter nobody can undo.
        "<< /Length 3 /Filter /NoSuchFilter >>\nstream\nabc\nendstream".into(),
    ]);
    let inv = javascripts(&doc);
    let open = inv.entries.iter().find(|e| e.kind == ScriptKind::OpenAction).unwrap();
    assert!(open.truncated);
    assert_eq!(open.code.as_ref().map(String::len), Some(MAX_SCRIPT_LEN));
    let rest: Vec<_> = inv.entries.iter().filter(|e| e.kind == ScriptKind::DocumentAction).collect();
    assert_eq!(rest.len(), 3);
    assert!(rest.iter().all(|e| e.code.is_none() && !e.truncated));
    // A script with no code can be given some, and too much is refused.
    set_js(&mut doc, "catalog/AA/WS", "app.beep();").unwrap();
    assert_eq!(code_of(&doc, "catalog/AA/WS").as_deref(), Some("app.beep();"));
    set_js(&mut doc, "catalog/AA/WC", "app.beep();").unwrap();
    assert_eq!(code_of(&doc, "catalog/AA/WC").as_deref(), Some("app.beep();"));
    let e = set_js(&mut doc, "catalog/OpenAction", &huge).unwrap_err().to_string();
    assert!(e.contains("at most"), "{e}");
}

#[test]
fn the_list_stops_at_the_script_limit() {
    let mut objs =
        vec!["<< /Type /Catalog /Pages 2 0 R /Names << /JavaScript 3 0 R >> >>".to_string(), "<< /Type /Pages /Kids [] /Count 0 >>".to_string()];
    let pairs: String = (0..MAX_SCRIPTS + 5).map(|i| format!("(n{i:05}) << /S /JavaScript /JS (s();) >> ")).collect();
    objs.push(format!("<< /Names [{pairs}] >>"));
    let inv = javascripts(&document(&objs));
    assert_eq!(inv.entries.len(), MAX_SCRIPTS);
    assert!(inv.capped);
}

fn names_doc(extra_next: bool) -> Document {
    let next = if extra_next { " /Next << /S /JavaScript /JS (chained();) >>" } else { "" };
    document(&[
        "<< /Type /Catalog /Pages 2 0 R /Names << /JavaScript 3 0 R >> >>".into(),
        "<< /Type /Pages /Kids [] /Count 0 >>".into(),
        "<< /Kids [4 0 R 5 0 R] >>".into(),
        format!("<< /Limits [(a) (b)] /Names [(a) << /S /JavaScript /JS (a();){next} >> (b) << /S /JavaScript /JS (b();) >>] >>"),
        "<< /Limits [(c) (d)] /Names [(c) << /S /JavaScript /JS (c();) >> (d) << /S /JavaScript /JS (d();) >>] >>".into(),
    ])
}

fn limits(doc: &Document, num: u32) -> Option<Vec<String>> {
    let o = doc.get(ObjRef::new(num, 0));
    let l = doc.resolve(o.as_dict()?.get(b"Limits")?);
    Some(l.as_array()?.iter().map(|s| if let Object::String(s) = &*doc.resolve(s) { s.to_text() } else { String::new() }).collect())
}

fn named_ids(doc: &Document) -> Vec<(String, String)> {
    javascripts(doc).entries.into_iter().filter(|e| e.kind == ScriptKind::Document).map(|e| (e.name.unwrap(), e.id)).collect()
}

#[test]
fn removing_a_name_repairs_the_limits_and_drops_an_emptied_leaf() {
    // The first name of a leaf.
    let mut doc = names_doc(false);
    let id = named_ids(&doc)[0].1.clone();
    remove_js(&mut doc, &id).unwrap();
    assert_eq!(limits(&doc, 4), Some(vec!["b".into(), "b".into()]));
    // The last name of the other leaf.
    let id = named_ids(&doc).into_iter().find(|(n, _)| n == "d").unwrap().1;
    remove_js(&mut doc, &id).unwrap();
    assert_eq!(limits(&doc, 5), Some(vec!["c".into(), "c".into()]));
    // The only name of a leaf: the leaf leaves /Kids.
    let id = named_ids(&doc).into_iter().find(|(n, _)| n == "c").unwrap().1;
    remove_js(&mut doc, &id).unwrap();
    let tree = doc.get(ObjRef::new(3, 0));
    let kids = tree.as_dict().unwrap().get(b"Kids").unwrap().as_array().unwrap().clone();
    assert_eq!(kids, [Object::Ref(ObjRef::new(4, 0))]);
    assert_eq!(named_ids(&doc).len(), 1);
    // Down to nothing: the root keeps an empty /Names and survives a save.
    let id = named_ids(&doc)[0].1.clone();
    remove_js(&mut doc, &id).unwrap();
    let tree = doc.get(ObjRef::new(3, 0));
    let d = tree.as_dict().unwrap();
    assert!(!d.contains(b"Kids") && !d.contains(b"Limits"));
    assert_eq!(d.get(b"Names").unwrap().as_array().unwrap().len(), 0);
    assert!(javascripts(&reopen(&doc)).entries.is_empty());
}

#[test]
fn removing_a_named_script_promotes_what_is_chained_after_it() {
    let mut doc = names_doc(true);
    let id = named_ids(&doc)[0].1.clone();
    remove_js(&mut doc, &id).unwrap();
    let named = named_ids(&doc);
    assert_eq!(named.len(), 4, "the name stays, now pointing at the chained script");
    assert_eq!(code_of(&doc, &named[0].1).as_deref(), Some("chained();"));
    assert_eq!(named[0].0, "a");
    assert_eq!(limits(&doc, 4), Some(vec!["a".into(), "b".into()]));
}

#[test]
fn removing_inside_an_action_array_takes_only_that_action() {
    // `Names` holds an array where an action is expected: removing its second entry must not
    // take the first one with it.
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /Names << /JavaScript << /Names [(n) [<< /S /JavaScript /JS (a();) >> << /S /JavaScript /JS (b();) >>]] >> >> >>".into(),
        "<< /Type /Pages /Kids [] /Count 0 >>".into(),
    ]);
    let ids: Vec<_> = javascripts(&doc).entries.into_iter().map(|e| (e.id, e.code.unwrap())).collect();
    assert_eq!(ids.len(), 2, "{ids:?}");
    let (second, code) = ids[1].clone();
    assert_eq!(code, "b();");
    remove_js(&mut doc, &second).unwrap();
    assert_eq!(javascripts(&doc).entries.iter().filter_map(|e| e.code.clone()).collect::<Vec<_>>(), ["a();"]);
}

#[test]
fn removing_the_last_action_of_an_array_drops_its_key() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /OpenAction << /S /JavaScript /JS (x\\(\\);) /Next [<< /S /JavaScript /JS (y\\(\\);) >>] >> >>".into(),
        "<< /Type /Pages /Kids [] /Count 0 >>".into(),
    ]);
    let id = "catalog/OpenAction/Next[0]";
    remove_js(&mut doc, id).unwrap();
    let cat = doc.get(ObjRef::new(1, 0));
    let open = cat.as_dict().unwrap().get(b"OpenAction").unwrap().clone();
    assert!(!open.as_dict().unwrap().contains(b"Next"), "no empty /Next []");
}

#[test]
fn an_id_that_came_to_lead_to_another_script_is_refused() {
    // A name tree shifts when an earlier name goes.
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /Names << /JavaScript << /Names [(a) << /S /JavaScript /JS (a();) >> (b) << /S /JavaScript /JS (b();) >> (c) << /S /JavaScript /JS (c();) >>] >> >> >>".into(),
        "<< /Type /Pages /Kids [] /Count 0 >>".into(),
    ]);
    let named = named_ids(&doc);
    let (stale_id, stale_fp) = (named[1].1.clone(), fp(&doc, &named[1].1));
    remove_js(&mut doc, &named[0].1).unwrap();
    let before = listed(&doc);
    // The id of "b" still leads to a script, now "c".
    assert!(code_of(&doc, &stale_id).is_some());
    let e = set_javascript(&mut doc, &stale_id, &stale_fp, "x();").unwrap_err().to_string();
    assert!(e.contains("changed; list the JavaScripts again"), "{e}");
    assert!(remove_javascript(&mut doc, &stale_id, &stale_fp).is_err());
    assert_eq!(listed(&doc), before);
    // An open action removed: what was chained after it is at its id now.
    let mut doc = every_script_doc();
    let (id, old) = ("catalog/OpenAction", fp(&doc, "catalog/OpenAction"));
    remove_javascript(&mut doc, id, &old).unwrap();
    assert!(set_javascript(&mut doc, id, &old, "x();").is_err());
    assert_eq!(code_of(&doc, id).as_deref(), Some("open2();"));
    // A missing or wrong fingerprint changes nothing either.
    for expect in ["", "0000000000000000"] {
        assert!(set_javascript(&mut doc, id, expect, "x();").is_err());
    }
    assert_eq!(code_of(&doc, id).as_deref(), Some("open2();"));
}

#[test]
fn setting_a_shared_action_changes_only_the_place_edited() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AA << /WS 3 0 R /DS 3 0 R >> >>".into(),
        "<< /Type /Pages /Kids [] /Count 0 >>".into(),
        "<< /S /JavaScript /JS (shared\\(\\);) >>".into(),
    ]);
    // Listed once, at its first place.
    assert_eq!(javascripts(&doc).entries.len(), 1);
    set_js(&mut doc, "catalog/AA/WS", "mine();").unwrap();
    let list = javascripts(&doc).entries;
    assert_eq!(list.iter().filter_map(|e| e.code.as_deref()).collect::<Vec<_>>(), ["mine();", "shared();"]);
}

#[test]
fn a_route_through_one_object_twice_is_refused() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /OpenAction 3 0 R >>".into(),
        "<< /Type /Pages /Kids [] /Count 0 >>".into(),
        "<< /S /JavaScript /JS (one\\(\\);) /Next 3 0 R >>".into(),
    ]);
    let id = "catalog/OpenAction/Next";
    assert!(set_js(&mut doc, id, "x();").is_err());
    assert!(set_javascript(&mut doc, id, &fingerprint(Some("one();")), "x();").is_err());
    assert_eq!(code_of(&doc, "catalog/OpenAction").as_deref(), Some("one();"));
}

#[test]
fn the_listing_holds_a_bounded_amount_of_code() {
    // 5000 actions share one 1 MiB string: no more than the total is handed out.
    let mut objs =
        vec!["<< /Type /Catalog /Pages 2 0 R /Names << /JavaScript 3 0 R >> >>".to_string(), "<< /Type /Pages /Kids [] /Count 0 >>".to_string()];
    let pairs: String = (0..MAX_SCRIPTS).map(|i| format!("(n{i:05}) << /S /JavaScript /JS 4 0 R >> ")).collect();
    objs.push(format!("<< /Names [{pairs}] >>"));
    objs.push(format!("({})", "y".repeat(MAX_SCRIPT_LEN)));
    let inv = javascripts(&document(&objs));
    assert_eq!(inv.entries.len(), MAX_SCRIPTS);
    let held: usize = inv.entries.iter().filter_map(|e| e.code.as_ref()).map(String::len).sum();
    assert!(held <= MAX_TOTAL_CODE, "{held}");
    assert_eq!(held, MAX_TOTAL_CODE);
    let cut = inv.entries.iter().filter(|e| e.truncated).count();
    assert_eq!(cut, inv.truncated);
    assert_eq!(cut, MAX_SCRIPTS - MAX_TOTAL_CODE / MAX_SCRIPT_LEN);
    assert!(inv.entries.iter().all(|e| e.fingerprint == inv.entries[0].fingerprint));
}

#[test]
fn many_pages_sharing_one_annots_array_are_visited_once() {
    // 3000 pages share one array of 100 links: it is read for the first page only.
    let pages = 3000;
    let array = 3 + pages;
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{}] /Count {pages} >>", (0..pages).map(|i| format!("{} 0 R ", 3 + i)).collect::<String>()),
    ];
    objs.extend((0..pages).map(|_| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] /Annots {array} 0 R >>")));
    objs.push(format!("[{}]", (0..100).map(|i| format!("{} 0 R ", array + 1 + i)).collect::<String>()));
    objs.extend((0..100).map(|i| format!("<< /Type /Annot /Subtype /Link /Rect [0 0 1 1] /A << /S /JavaScript /JS (l{i}\\(\\);) >> >>")));
    let inv = javascripts(&document(&objs));
    assert_eq!(inv.entries.len(), 100);
    assert!(!inv.capped);
    assert!(inv.entries.iter().all(|e| e.page == Some(1)));
}

#[test]
fn page_annotation_visits_are_limited() {
    // Distinct annotation arrays: more visits than the limit allows.
    let pages = 300;
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{}] /Count {pages} >>", (0..pages).map(|i| format!("{} 0 R ", 3 + i)).collect::<String>()),
    ];
    let arr = "<< /Subtype /Text >> ".repeat(1000);
    objs.extend((0..pages).map(|_| format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] /Annots [{arr}] >>")));
    assert!(javascripts(&document(&objs)).capped);
}

/// A copy of a field is a field of its own with the same type, flags, limits and look, and none of
/// the source's value; the source is not touched.
#[test]
fn copying_a_field_makes_a_new_field_with_the_same_properties_and_no_value() {
    let mut doc = one_page();
    let name = add_field(&mut doc, 0, [50.0, 700.0, 250.0, 720.0], &NewField::Text { multiline: false }, Some("Item")).unwrap();
    let props = FieldProps { required: Some(true), max_len: Some(Some(12)), tooltip: Some("What it is".into()), ..Default::default() };
    set_props(&mut doc, &name, &props).unwrap();
    set_value(&mut doc, &name, &FieldValue::Text("pens".into())).unwrap();
    let source = fields(&doc).into_iter().find(|f| f.name == "Item").unwrap();
    let made = copy_field_as(&mut doc, "Item", 0, [50.0, 650.0, 250.0, 670.0], "Item_2").unwrap();
    assert_eq!(made, "Item_2");
    let doc = reopen(&doc);
    let all = fields(&doc);
    assert_eq!(all.len(), 2, "a second field, not a second widget");
    let copy = all.iter().find(|f| f.name == "Item_2").unwrap();
    let kept = all.iter().find(|f| f.name == "Item").unwrap();
    assert_eq!((copy.kind, copy.max_len, copy.flags, copy.tooltip.as_deref()), (source.kind, Some(12), source.flags, Some("What it is")));
    assert!(copy.value.is_empty(), "the value stays with the source: {:?}", copy.value);
    assert_eq!(kept.value, vec!["pens".to_string()]);
    assert_eq!(copy.widgets.len(), 1);
    assert_eq!((copy.widgets[0].page, copy.widgets[0].rect), (Some(0), [50.0, 650.0, 250.0, 670.0]));
    assert_eq!(kept.widgets[0].rect, [50.0, 700.0, 250.0, 720.0]);
}

#[test]
fn copying_a_check_box_starts_it_off_and_a_drop_down_keeps_its_options() {
    let mut doc = one_page();
    add_field(&mut doc, 0, [50.0, 700.0, 70.0, 720.0], &NewField::CheckBox, Some("Agree")).unwrap();
    set_value(&mut doc, "Agree", &FieldValue::Check(true)).unwrap();
    add_field(&mut doc, 0, [100.0, 700.0, 200.0, 720.0], &NewField::Combo { options: vec!["a".into(), "b".into()], editable: false }, Some("Pick"))
        .unwrap();
    copy_field_as(&mut doc, "Agree", 0, [50.0, 650.0, 70.0, 670.0], "Agree_2").unwrap();
    copy_field_as(&mut doc, "Pick", 0, [100.0, 650.0, 200.0, 670.0], "Pick_2").unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    let get = |n: &str| all.iter().find(|f| f.name == n).unwrap();
    assert!(get("Agree").value.iter().any(|v| v != "Off"), "the source stays checked");
    assert!(get("Agree_2").value.is_empty() || get("Agree_2").value == vec!["Off".to_string()], "{:?}", get("Agree_2").value);
    assert_eq!((get("Pick_2").kind, get("Pick_2").options.clone()), (FieldKind::Combo, get("Pick").options.clone()));
    assert_eq!(get("Pick_2").options.len(), 2);
}

#[test]
fn a_copy_that_cannot_be_made_is_refused_and_adds_nothing() {
    let mut doc = one_page();
    add_field(&mut doc, 0, [50.0, 700.0, 250.0, 720.0], &NewField::Text { multiline: false }, Some("Item")).unwrap();
    add_field(&mut doc, 0, [50.0, 600.0, 70.0, 620.0], &NewField::Radio { group: Some("Size".into()), export: "S".into() }, None).unwrap();
    let before = fields(&doc).len();
    let area = [50.0, 650.0, 250.0, 670.0];
    for (source, page, rect, name, why) in [
        ("Nope", 0, area, "X", "no field named"),
        ("Item", 0, area, "Item", "already exists"),
        ("Item", 0, area, "", "empty"),
        ("Item", 0, area, "a..b", "empty"),
        ("Item", 5, area, "X", "does not exist"),
        ("Item", 0, [0.0, 0.0, 2.0, 2.0], "X", "too small"),
        ("Item", 0, [0.0, 0.0, f64::NAN, 9.0], "X", "too small"),
        ("Size", 0, area, "X", "radio button"),
    ] {
        let err = copy_field_as(&mut doc, source, page, rect, name).unwrap_err().to_string();
        assert!(err.to_lowercase().contains(why), "{source}/{name}: {err}");
    }
    // A name inside another field's is refused too.
    assert!(copy_field_as(&mut doc, "Item", 0, area, "Item.sub").is_err());
    assert_eq!(fields(&doc).len(), before);
}

fn js_action(code: &str) -> Object {
    let mut a = pdfcraft_cos::Dict::new();
    a.set(b"S".to_vec(), Object::name("JavaScript"));
    a.set(b"JS".to_vec(), Object::String(pdfcraft_cos::PdfString::literal(code.as_bytes().to_vec())));
    Object::Dict(a)
}

fn aa_keys(doc: &Document, widget: pdfcraft_cos::ObjRef) -> Vec<Vec<u8>> {
    let d = doc.get(widget).as_dict().cloned().unwrap();
    let aa = d.get(b"AA").map(|o| doc.resolve(o)).and_then(|o| o.as_dict().cloned()).unwrap_or_default();
    let mut keys: Vec<Vec<u8>> = aa.iter().map(|(k, _)| k.clone()).collect();
    keys.sort();
    keys
}

/// A check box keeps its on state's name in the copy and starts off, after a save and reopen.
#[test]
fn a_copied_check_box_keeps_its_on_state_and_starts_off() {
    let mut doc = one_page();
    add_field(&mut doc, 0, [50.0, 700.0, 70.0, 720.0], &NewField::CheckBox, Some("Agree")).unwrap();
    // A file whose check box says On where PdfCraft says Yes: the appearance's on state is renamed.
    let widget = fields(&doc).into_iter().find(|f| f.name == "Agree").unwrap().widgets[0].obj;
    let d = doc.get(widget).as_dict().cloned().unwrap();
    let ap = d.get(b"AP").map(|o| doc.resolve(o)).and_then(|o| o.as_dict().cloned()).unwrap();
    let states = ap.get(b"N").map(|o| doc.resolve(o)).and_then(|o| o.as_dict().cloned()).unwrap();
    let mut renamed = pdfcraft_cos::Dict::new();
    for (key, value) in states.iter() {
        let key = if key == b"Yes" { b"On".to_vec() } else { key.clone() };
        renamed.set(key, value.clone());
    }
    let mut new_ap = ap.clone();
    new_ap.set(b"N".to_vec(), Object::Dict(renamed));
    doc.update_dict(widget, |d| d.set(b"AP".to_vec(), Object::Dict(new_ap))).unwrap();
    set_value(&mut doc, "Agree", &FieldValue::Check(true)).unwrap();
    copy_field_as(&mut doc, "Agree", 0, [50.0, 650.0, 70.0, 670.0], "Agree_2").unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    let source = all.iter().find(|f| f.name == "Agree").unwrap();
    let copy = all.iter().find(|f| f.name == "Agree_2").unwrap();
    assert_eq!((source.widgets[0].on_state.as_deref(), source.widgets[0].state.as_deref()), (Some("On"), Some("On")));
    assert_eq!(copy.widgets[0].on_state.as_deref(), Some("On"), "the on state keeps its name");
    assert_eq!(copy.widgets[0].state.as_deref(), Some("Off"), "and it starts off");
    assert!(copy.value.is_empty(), "{:?}", copy.value);
}

/// A field with separate widgets (after Duplicate) has actions on the field and on the widget; the
/// copy has both, the widget's winning where they share a trigger.
#[test]
fn a_copy_of_a_field_with_separate_widgets_merges_both_sets_of_actions() {
    let mut doc = one_page();
    let pages = doc.get(doc.root().unwrap()).as_dict().unwrap().reference(b"Pages").unwrap();
    let mut p = pdfcraft_cos::Dict::new();
    p.set(b"Type".to_vec(), Object::name("Page"));
    p.set(b"Parent".to_vec(), Object::Ref(pages));
    p.set(b"MediaBox".to_vec(), Object::Array(vec![0.into(), 0.into(), 600.into(), 800.into()]));
    let r = doc.add(p);
    doc.update_dict(pages, |d| {
        let mut kids = d.get(b"Kids").unwrap().as_array().unwrap().clone();
        kids.push(Object::Ref(r));
        d.set(b"Count".to_vec(), Object::Int(kids.len() as i64));
        d.set(b"Kids".to_vec(), Object::Array(kids));
    })
    .unwrap();
    add_field(&mut doc, 0, [50.0, 700.0, 250.0, 720.0], &NewField::Text { multiline: false }, Some("Split")).unwrap();
    duplicate_field(&mut doc, "Split", &[1]).unwrap();
    let f = fields(&doc).into_iter().find(|f| f.name == "Split").unwrap();
    assert!(f.widgets.len() == 2 && f.widgets[0].obj != f.obj, "the field and its widgets are separate objects");
    // The field has K and F; its first widget has F and V.
    let mut field_aa = pdfcraft_cos::Dict::new();
    field_aa.set(b"K".to_vec(), js_action("event.rc = true;"));
    field_aa.set(b"F".to_vec(), js_action("event.value = \"from the field\";"));
    doc.update_dict(f.obj, |d| d.set(b"AA".to_vec(), Object::Dict(field_aa))).unwrap();
    let mut widget_aa = pdfcraft_cos::Dict::new();
    widget_aa.set(b"V".to_vec(), js_action("event.rc = true;"));
    widget_aa.set(b"F".to_vec(), js_action("event.value = \"from the widget\";"));
    doc.update_dict(f.widgets[0].obj, |d| d.set(b"AA".to_vec(), Object::Dict(widget_aa))).unwrap();
    copy_field_as(&mut doc, "Split", 0, [50.0, 650.0, 250.0, 670.0], "Split_2").unwrap();
    let doc = reopen(&doc);
    let copy = fields(&doc).into_iter().find(|f| f.name == "Split_2").unwrap();
    assert_eq!(copy.widgets.len(), 1);
    assert_eq!(aa_keys(&doc, copy.obj), vec![b"F".to_vec(), b"K".to_vec(), b"V".to_vec()]);
    let d = doc.get(copy.obj).as_dict().cloned().unwrap();
    let aa = d.get(b"AA").map(|o| doc.resolve(o)).and_then(|o| o.as_dict().cloned()).unwrap();
    let format = doc.resolve(aa.get(b"F").unwrap());
    let js = format.as_dict().and_then(|a| a.get(b"JS")).map(|j| doc.resolve(j));
    let text = js.as_ref().and_then(|j| crate::text_of(j)).unwrap();
    assert!(text.contains("from the widget"), "the widget's own action wins: {text}");
}

/// A copy of a calculated field calculates too, and joins the calculation order.
#[test]
fn a_copy_of_a_calculated_field_joins_the_calculation_order() {
    let mut doc = one_page();
    add_field(&mut doc, 0, [50.0, 700.0, 250.0, 720.0], &NewField::Text { multiline: false }, Some("Total")).unwrap();
    set_field_script(&mut doc, "Total", "calculate", Some("event.value = 1 + 1;")).unwrap();
    copy_field_as(&mut doc, "Total", 0, [50.0, 650.0, 250.0, 670.0], "Total_2").unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    let order = calculation_order(&doc, &all);
    let names: Vec<&str> = order.fields.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, vec!["Total", "Total_2"], "{names:?}");
    assert!(order.fields.iter().all(|c| c.listed && !c.issues.contains(&CalculationIssue::NotInOrder)), "{:?}", order.fields);
}

/// A list box's selection (/V and /I) is not copied, and nor are a name that must be unique
/// (/NM) or a modification date (/M).
#[test]
fn a_copy_of_a_list_box_has_no_selection_and_no_identity_keys() {
    let mut doc = one_page();
    let options = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
    add_field(&mut doc, 0, [50.0, 700.0, 150.0, 760.0], &NewField::List { options, multi: true }, Some("Pick")).unwrap();
    set_value(&mut doc, "Pick", &FieldValue::Choice(vec!["b".into(), "c".into()])).unwrap();
    let source = fields(&doc).into_iter().find(|f| f.name == "Pick").unwrap();
    doc.update_dict(source.widgets[0].obj, |d| {
        d.set(b"NM".to_vec(), Object::String(pdfcraft_cos::PdfString::text("unique-1")));
        d.set(b"M".to_vec(), Object::String(pdfcraft_cos::PdfString::text("D:20260101000000Z")));
    })
    .unwrap();
    assert!(!source.selected.is_empty());
    copy_field_as(&mut doc, "Pick", 0, [200.0, 700.0, 300.0, 760.0], "Pick_2").unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    let copy = all.iter().find(|f| f.name == "Pick_2").unwrap();
    assert!(copy.value.is_empty() && copy.selected.is_empty(), "{:?} {:?}", copy.value, copy.selected);
    assert_eq!(copy.options.len(), 3);
    let d = doc.get(copy.obj).as_dict().cloned().unwrap();
    for key in [&b"V"[..], b"I", b"NM", b"M"] {
        assert!(!d.contains(key), "{} was copied", String::from_utf8_lossy(key));
    }
    assert!(!all.iter().find(|f| f.name == "Pick").unwrap().selected.is_empty(), "the source keeps its selection");
}

/// Many copies are made in one call, in order, and each is checked against the names of the ones
/// before it; a bad one among them leaves the form as it was.
#[test]
fn copies_are_made_in_one_call_and_a_bad_one_changes_nothing() {
    let mut doc = one_page();
    add_field(&mut doc, 0, [50.0, 700.0, 250.0, 720.0], &NewField::Text { multiline: false }, Some("Item")).unwrap();
    let at = |i: usize, name: &str| FieldCopy { page: 0, rect: [50.0, 600.0 - 30.0 * i as f64, 250.0, 620.0 - 30.0 * i as f64], name: name.into() };
    let bad = [at(0, "A"), at(1, " B "), at(2, "A")];
    let before = fields(&doc).len();
    assert!(copy_field_to(&mut doc, "Item", &bad).is_err(), "the third repeats the first");
    assert_eq!(fields(&doc).len(), before, "nothing was added");
    let made = copy_field_to(&mut doc, "Item", &[at(0, "A"), at(1, " B ")]).unwrap();
    assert_eq!(made, vec!["A".to_owned(), "B".to_owned()], "names come back trimmed");
    let names: Vec<_> = fields(&reopen(&doc)).into_iter().map(|f| f.name).collect();
    assert!(names.contains(&"B".to_owned()), "{names:?}");
}

/// A /Hide or /ResetForm array whose entries share a deep chain of long partial names built one
/// copy of that chain per entry, and an array past the entry limit was read whole. Such an action
/// is now not read (a shortened list would hide or reset the wrong fields).
#[test]
fn action_field_lists_over_the_limits_are_not_read() {
    let mut doc = fixture();
    let go = field(&fields(&doc), "go").obj;
    let s = |t: &str| Object::String(PdfString::text(t));
    // 64 ancestors, each with a 100 KB partial name: one qualified name is about 6.4 MB.
    let long = "n".repeat(100_000);
    let mut parent = None;
    for _ in 0..64 {
        let node = doc.add(Object::Dict(Dict::new()));
        doc.update_dict(node, |d| {
            d.set(b"T".to_vec(), s(&long));
            if let Some(p) = parent {
                d.set(b"Parent".to_vec(), Object::Ref(p));
            }
        })
        .unwrap();
        parent = Some(node);
    }
    let leaf = doc.add(Object::Dict(Dict::new()));
    doc.update_dict(leaf, |d| {
        d.set(b"T".to_vec(), s("leaf"));
        d.set(b"Parent".to_vec(), Object::Ref(parent.unwrap()));
    })
    .unwrap();
    let set = |doc: &mut Document, kind: &str, key: &str, list: Object| {
        let mut a = Dict::new();
        a.set(b"S".to_vec(), Object::name(kind));
        a.set(key.as_bytes().to_vec(), list);
        doc.update_dict(go, |d| d.set(b"A".to_vec(), Object::Dict(a))).unwrap();
    };
    set(&mut doc, "Hide", "T", Object::Array(vec![Object::Ref(leaf); 3]));
    assert!(field(&fields(&doc), "go").button.is_none(), "names over the byte allowance");
    assert!(matches!(field_actions(&doc, "go").unwrap().as_slice(), [(Trigger::MouseUp, FieldAction::Other(_))]));
    set(&mut doc, "ResetForm", "Fields", Object::Array(vec![Object::Ref(leaf)]));
    assert!(matches!(field_actions(&doc, "go").unwrap().as_slice(), [(Trigger::MouseUp, FieldAction::Other(_))]));
    // Too many entries, though each name is short.
    set(&mut doc, "ResetForm", "Fields", Object::Array(vec![s("a"); 65_537]));
    assert!(matches!(field_actions(&doc, "go").unwrap().as_slice(), [(Trigger::MouseUp, FieldAction::Other(_))]));
    // Within the limits the list is read whole.
    set(&mut doc, "ResetForm", "Fields", Object::Array(vec![s("a"); 65_536]));
    assert!(matches!(field_actions(&doc, "go").unwrap().as_slice(), [(Trigger::MouseUp, FieldAction::Reset(f))] if f.len() == 65_536));
}

/// A form of six combo boxes naming one shared `/Opt` of `m` strings, each with a value, `/I` and
/// a drawn appearance; the last is calculated from the text field `src` (value 5).
fn shared_opt_form(m: usize, need_appearances: bool) -> Document {
    let shared = "(o)".repeat(m);
    let ids = |range: std::ops::Range<usize>| range.map(|i| format!("{} 0 R", 7 + i)).collect::<Vec<_>>().join(" ");
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        format!("<< /Fields [{} 13 0 R] /NeedAppearances {need_appearances} /DA (/Helv 0 Tf 0 g) >>", ids(0..6)),
        format!("[{shared}]"),
        "<< /Length 0 >>\nstream\n\nendstream".into(),
    ];
    for i in 0..6 {
        let calc = if i == 5 { r#" /AA << /C << /S /JavaScript /JS (AFSimple_Calculate\("SUM", new Array\("src"\)\);) >> >>"# } else { "" };
        objs.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Ch /T (f{i}) /Ff 131072 /Opt 5 0 R /V (o) /I [1] /AP << /N 6 0 R >>{calc} /Rect [0 0 90 20] /P 3 0 R >>"
        ));
    }
    objs.push("<< /Type /Annot /Subtype /Widget /FT /Tx /T (src) /V (5) /Rect [0 0 90 20] /P 3 0 R >>".into());
    document(&objs)
}

/// Many choice fields naming one shared `/Opt` array each got their own copy of every option
/// (fields x options strings; 3,000 x 3,000 took 4 s and gigabytes of memory in a debug build, and
/// each cached copy of the field list copied them again). A form's fields now spend one allowance
/// of `/Opt` entries; a field whose list no longer fits reads with no options and is counted.
#[test]
fn choice_fields_sharing_one_huge_opt_array_stop_at_the_form_allowance() {
    let m = MAX_OPTION_ENTRIES / 5;
    let doc = shared_opt_form(m, false);
    let read = fields_with_adopted(&doc);
    let with: usize = read.items.iter().filter(|f| f.options.len() == m && !f.options_omitted).count();
    let total: usize = read.items.iter().map(|f| f.options.len()).sum();
    assert!(total <= MAX_OPTION_ENTRIES, "options read in all: {total}");
    assert!(with == 5, "fields that kept their options: {with}");
    assert!(read.options_omitted == 1 && options_omitted(&doc) == 1, "omitted: {}", read.options_omitted);
    let last = read.items.iter().find(|f| f.name == "f5").unwrap();
    assert!(last.options.is_empty() && last.options_omitted, "the field past the allowance has none and says so");
    // Within the allowance nothing is omitted.
    assert!(options_omitted(&fixture()) == 0, "the fixture's small lists are read whole");
    assert!(fields(&fixture()).iter().all(|f| !f.options_omitted), "no field of the fixture is marked");
}

/// Entries are cheap to repeat: `/Opt [7 0 R 7 0 R ...]` naming one long string made a copy of it
/// per entry, and each of many fields naming such a list decoded up to the whole allowance before
/// it was refused. The text of a form's options spends an allowance of bytes too, a text longer
/// than what is left is refused before it is decoded, and a refusal spends what was left.
#[test]
fn options_naming_one_long_string_stop_at_the_byte_allowance() {
    let long = "x".repeat(1 << 20);
    let many = 100;
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        format!("<< /Fields [{} {}] >>", (0..many).map(|i| format!("{} 0 R", 6 + i)).collect::<Vec<_>>().join(" "), format_args!("{} 0 R", 6 + many)),
        format!("({long})"),
    ];
    // Each bare-string entry costs 2 MiB (an export value and a display text), so 8 fit in 16 MiB.
    for i in 0..many {
        objs.push(format!(
            "<< /Type /Annot /Subtype /Widget /FT /Ch /T (big{i}) /Ff 131072 /Opt [{}] /Rect [0 0 90 20] /P 3 0 R >>",
            "5 0 R ".repeat(40)
        ));
    }
    objs.push("<< /Type /Annot /Subtype /Widget /FT /Ch /T (small) /Ff 131072 /Opt [(a) (b)] /Rect [0 0 90 20] /P 3 0 R >>".into());
    let read = fields_with_adopted(&document(&objs));
    let omitted = read.items.iter().filter(|f| f.options_omitted).count();
    assert!(omitted == many + 1 && read.options_omitted == many + 1, "omitted fields: {omitted}");
    assert!(read.items.iter().all(|f| f.options.is_empty()), "no options read");
    // A refusal spent the allowance, so a later short list is refused too instead of redoing the work.
    assert!(field(&read.items, "small").options_omitted, "later field after the refusal");
    // 8 entries fit (16 MiB), 9 do not.
    let list = |n: usize| objs.iter().map(|o| o.replace(&"5 0 R ".repeat(40), &"5 0 R ".repeat(n))).collect::<Vec<_>>();
    let one_field = |n: usize| {
        let mut o = list(n);
        o.truncate(6);
        o[3] = "<< /Fields [6 0 R] >>".into();
        document(&o)
    };
    assert!(field(&fields(&one_field(8)), "big0").options.len() == 8, "a list within the allowance is read whole");
    assert!(field(&fields(&one_field(9)), "big0").options_omitted, "a list over it is refused");
}

/// Only a combo or list box is flagged and counted: a text field's `/Opt` is not read, a check box
/// or radio group reads a list of one entry per widget (its export values) and not another, and a
/// refused button list is not a choice field's omission.
#[test]
fn only_choice_fields_are_flagged_for_unread_options() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        "<< /Fields [5 0 R 6 0 R 7 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (text) /Opt [(a) (b)] /Rect [0 0 9 9] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (box) /Opt [(yes)] /Rect [0 0 9 9] /P 3 0 R >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Btn /T (box2) /Opt [(a) (b) (c)] /Rect [0 0 9 9] /P 3 0 R >>".into(),
    ];
    let read = fields_with_adopted(&document(&objs));
    assert!(read.items.iter().all(|f| !f.options_omitted) && read.options_omitted == 0);
    assert!(field(&read.items, "text").options.is_empty(), "a text field's /Opt is not read");
    assert!(field(&read.items, "box").options.len() == 1, "one entry for its one widget");
    assert!(field(&read.items, "box2").options.is_empty(), "not one per widget: unused, not read");
}

/// Clear Form and a ResetForm action reset the fields that were read and leave a choice field
/// whose options were not read as it is, instead of failing as a whole.
#[test]
fn a_reset_skips_a_choice_field_with_unread_options_and_resets_the_rest() {
    let mut doc = shared_opt_form(MAX_OPTION_ENTRIES / 5, false);
    let src = field(&fields(&doc), "src").obj;
    doc.update_dict(src, |d| d.set(b"DV".to_vec(), PdfString::text("0"))).unwrap();
    let kept = |doc: &Document| doc.get(field(&fields(doc), "f5").obj).as_dict().and_then(|d| d.get(b"V").cloned());
    let before = kept(&doc);
    let (changed, _) = reset_with_formatting(&mut doc, None, &mut NoScripts, false).expect("the reset goes through");
    assert!(changed >= 1, "other fields were reset: {changed}");
    assert!(field(&fields(&doc), "src").value == ["0"], "src is reset");
    assert!(kept(&doc) == before, "the field with unread options is as it was");
}

/// A value change recalculates the calculated fields; one whose options were not read is left
/// unchanged, and the change itself still goes through.
#[test]
fn a_value_change_still_works_with_a_calculated_choice_field_whose_options_were_not_read() {
    let mut doc = shared_opt_form(MAX_OPTION_ENTRIES / 5, false);
    let v = |doc: &Document, n: &str| doc.get(field(&fields(doc), n).obj).as_dict().and_then(|d| d.get(b"V").cloned());
    let before = v(&doc, "f5");
    set_value(&mut doc, "src", &FieldValue::Text("6".into())).expect("src changes");
    assert!(field(&fields(&doc), "src").value == ["6"], "src has its new value");
    assert!(v(&doc, "f5") == before, "f5 was left untouched");
}

/// A choice field whose options were not read keeps its value, `/I`, options and look: a value
/// would be stored unchecked with `/I` dropped, a calculation and a redraw would do the same, and
/// an edit of its options would replace the whole `/Opt` with what is given.
#[test]
fn a_choice_field_with_unread_options_is_not_written_or_redrawn() {
    let mut doc = shared_opt_form(MAX_OPTION_ENTRIES / 5, true);
    let before = |doc: &Document| {
        let f = field(&fields(doc), "f5").clone();
        let d = doc.get(f.obj).as_dict().cloned().unwrap();
        (d.get(b"V").cloned(), d.get(b"I").cloned(), d.get(b"AP").cloned(), d.get(b"Opt").cloned())
    };
    let kept = before(&doc);
    assert!(kept.1.is_some() && kept.3.is_some());
    // set_value
    let err = set_value(&mut doc, "f5", &FieldValue::Choice(vec!["anything".into()])).unwrap_err().to_string();
    assert!(err.contains("options were not read") && err.contains("f5"), "{err}");
    let err = set_value(&mut doc, "f5", &FieldValue::ChoiceIndices(vec![0])).unwrap_err().to_string();
    assert!(err.contains("options were not read"), "{err}");
    assert!(before(&doc) == kept, "set_value left the field as it was");
    // recalculate: f5 is calculated from `src` (5), a value no option names; it is skipped
    recalculate(&mut doc).expect("a calculation skips the field");
    assert!(before(&doc) == kept, "recalculate left the field as it was");
    // set_props
    let props = FieldProps { options: Some(vec!["only".into()]), ..FieldProps::default() };
    let err = set_props(&mut doc, "f5", &props).unwrap_err().to_string();
    assert!(err.contains("keeps its options"), "{err}");
    assert!(before(&doc) == kept, "set_props left the options as they were");
    // The display copy (/NeedAppearances) redraws the fields that were read, not this one.
    let shown = with_field_appearances(&doc).expect("the fields that were read are redrawn");
    let f5 = field(&fields(&doc), "f5").clone();
    let f0 = field(&fields(&doc), "f0").clone();
    let ap_of = |d: &Document, f: &Field| d.get(f.widgets[0].obj).as_dict().and_then(|w| w.get(b"AP").cloned());
    assert!(ap_of(&shown, &f5) == kept.2, "the unread field keeps the appearance the file has");
    assert!(ap_of(&shown, &f0) != ap_of(&doc, &f0), "a field that was read is redrawn");
}

/// A field that shares a name with one whose options were not read takes the value through
/// `share_value`, which refuses instead of dropping its `/I`.
#[test]
fn a_twin_with_unread_options_is_refused_a_shared_value() {
    let m = MAX_OPTION_ENTRIES / 5;
    let mut objs: Vec<String> = Vec::new();
    let shared = "(o)".repeat(m);
    objs.extend([
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        "<< /Fields [6 0 R 7 0 R 8 0 R 9 0 R 10 0 R 11 0 R] >>".into(),
        format!("[{shared}]"),
    ]);
    // Four fields use 800,000 of the entries; the two that share the name `twin` follow.
    for i in 6..10 {
        objs.push(format!("<< /Type /Annot /Subtype /Widget /FT /Ch /T (f{i}) /Ff 131072 /Opt 5 0 R /Rect [0 0 9 9] /P 3 0 R >>"));
    }
    objs.push("<< /Type /Annot /Subtype /Widget /FT /Ch /T (twin) /Ff 131072 /Opt [(a) (b)] /I [1] /V (b) /Rect [0 0 9 9] /P 3 0 R >>".into());
    objs.push("<< /Type /Annot /Subtype /Widget /FT /Ch /T (twin) /Ff 131072 /Opt 5 0 R /I [1] /V (o) /Rect [0 0 9 9] /P 3 0 R >>".into());
    let mut doc = document(&objs);
    assert!(fields(&doc).iter().filter(|f| f.name == "twin" && f.options_omitted).count() == 1);
    let err = set_value(&mut doc, "twin", &FieldValue::Choice(vec!["a".into()])).unwrap_err().to_string();
    assert!(err.contains("options were not read"), "{err}");
}

const MIB: usize = 1 << 20;

#[test]
fn the_label_allowance_is_sixteen_mebibytes() {
    assert_eq!(MAX_TOTAL_LABELS, 16 * MIB);
}

fn js(i: usize) -> String {
    format!("<< /S /JavaScript /JS (s{i}();) >>")
}

fn name_tree(body: String, extra: Vec<String>) -> Document {
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /Names << /JavaScript 3 0 R >> >>".to_string(),
        "<< /Type /Pages /Kids [] /Count 0 >>".to_string(),
        format!("<< /Names [{body}] >>"),
    ];
    objs.extend(extra);
    document(&objs)
}

#[test]
fn script_names_are_read_within_the_allowance_and_the_rest_are_counted() {
    // 20 pairs whose keys are one indirect 1 MiB string: 16 MiB are read, four names are not.
    let pairs: String = (0..20).map(|i| format!("4 0 R {} ", js(i))).collect();
    let inv = javascripts(&name_tree(pairs, vec![format!("({})", "n".repeat(MIB))]));
    assert_eq!(inv.entries.len(), 20);
    assert_eq!(inv.entries.iter().filter(|e| e.name.is_some()).count(), 16);
    assert_eq!(inv.names_left_out, 20 - 16);
    // Every script keeps its code and its id.
    assert!(inv.entries.iter().all(|e| e.code.is_some()));
    assert!(!inv.capped);
}

#[test]
fn a_name_copied_to_many_scripts_is_charged_for_each_copy() {
    // One 1 MiB name, read once, heads a chain of 20 scripts: 16 copies fit.
    let mut chain = js(20);
    for i in (0..20).rev() {
        chain = format!("<< /S /JavaScript /JS (s{i}();) /Next {chain} >>");
    }
    let big = name_tree(format!("4 0 R {chain}"), vec![format!("({})", "n".repeat(MIB))]);
    let inv = javascripts(&big);
    assert_eq!(inv.entries.len(), 21);
    assert_eq!(inv.entries.iter().filter(|e| e.name.is_some()).count(), 16);
    assert_eq!(inv.names_left_out, 21 - 16);
}

#[test]
fn field_names_are_read_within_the_allowance_and_the_rest_are_counted() {
    // 20 fields under one parent whose name is 1 MiB: each builds the parent's name again.
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 3 0 R >>".to_string(),
        "<< /Type /Pages /Kids [] /Count 0 >>".to_string(),
        "<< /Fields [4 0 R] >>".to_string(),
        format!("<< /T ({}) /Kids [{}] >>", "p".repeat(MIB), (0..20).map(|i| format!("{} 0 R ", 5 + i)).collect::<String>()),
    ];
    objs.extend((0..20).map(|i| format!("<< /T (k{i}) /Parent 4 0 R /A {} >>", js(i))));
    let inv = javascripts(&document(&objs));
    assert_eq!(inv.entries.len(), 20);
    // Each name is the parent's 1 MiB and a few bytes, so a little under 16 fit.
    let named = inv.entries.iter().filter(|e| e.field.is_some()).count();
    assert!((14..=15).contains(&named), "{named}");
    assert_eq!(inv.names_left_out, 20 - named);
    assert!(inv.entries.iter().all(|e| e.code.is_some()));
}

#[test]
fn ordinary_names_are_listed_in_full_and_nothing_is_counted() {
    let objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 3 0 R /Outlines 5 0 R >>".to_string(),
        "<< /Type /Pages /Kids [] /Count 0 >>".to_string(),
        "<< /Fields [4 0 R] >>".to_string(),
        "<< /T (form) /Kids [6 0 R] >>".to_string(),
        "<< /Type /Outlines /First 7 0 R /Last 7 0 R >>".to_string(),
        format!("<< /T (child) /Parent 4 0 R /A {} >>", js(0)),
        format!("<< /Title (Go) /Parent 5 0 R /A {} >>", js(1)),
    ];
    let inv = javascripts(&document(&objs));
    let field = inv.entries.iter().find(|e| e.kind == ScriptKind::Field).and_then(|e| e.field.as_deref());
    let title = inv.entries.iter().find(|e| e.kind == ScriptKind::Bookmark).and_then(|e| e.name.as_deref());
    assert_eq!((field, title), (Some("form.child"), Some("Go")));
    assert_eq!(inv.names_left_out, 0);
}

#[test]
fn a_kids_array_shared_by_many_nodes_is_read_once() {
    use crate::js_inventory::KIDS_READ;
    let n = 300;
    // Name tree: the root lists n nodes that all have the same /Kids array of n leaves.
    let shared = 4 + n;
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /Names << /JavaScript 3 0 R >> >>".to_string(),
        "<< /Type /Pages /Kids [] /Count 0 >>".to_string(),
        format!("<< /Kids [{}] >>", (0..n).map(|i| format!("{} 0 R ", 4 + i)).collect::<String>()),
    ];
    objs.extend((0..n).map(|_| format!("<< /Kids {shared} 0 R >>")));
    objs.push(format!("[{}]", (0..n).map(|i| format!("{} 0 R ", shared + 1 + i)).collect::<String>()));
    objs.extend((0..n).map(|i| format!("<< /Names [(l{i}) {}] >>", js(i))));
    let before = KIDS_READ.with(std::cell::Cell::get);
    let inv = javascripts(&document(&objs));
    let read = KIDS_READ.with(std::cell::Cell::get) - before;
    assert_eq!(inv.entries.len(), n);
    assert!(read <= 2 * n, "{read}");
    // Field tree: the same shape.
    let shared = 4 + n;
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 3 0 R >>".to_string(),
        "<< /Type /Pages /Kids [] /Count 0 >>".to_string(),
        format!("<< /Fields [{}] >>", (0..n).map(|i| format!("{} 0 R ", 4 + i)).collect::<String>()),
    ];
    objs.extend((0..n).map(|i| format!("<< /T (f{i}) /Kids {shared} 0 R >>")));
    objs.push(format!("[{}]", (0..n).map(|i| format!("{} 0 R ", shared + 1 + i)).collect::<String>()));
    objs.extend((0..n).map(|i| format!("<< /T (k{i}) /A {} >>", js(i))));
    let before = KIDS_READ.with(std::cell::Cell::get);
    let inv = javascripts(&document(&objs));
    let read = KIDS_READ.with(std::cell::Cell::get) - before;
    assert_eq!(inv.entries.len(), n);
    assert!(read <= 2 * n, "{read}");
}

#[test]
fn names_are_charged_when_read_even_if_no_script_copies_them() {
    // 17 fields with a URI action each build their parent's 1 MiB name, which lists nothing and
    // copies nothing; the reading allowance is gone when the one script field comes.
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 3 0 R >>".to_string(),
        "<< /Type /Pages /Kids [] /Count 0 >>".to_string(),
        "<< /Fields [4 0 R] >>".to_string(),
        format!("<< /T ({}) /Kids [{}] >>", "p".repeat(MIB), (0..18).map(|i| format!("{} 0 R ", 5 + i)).collect::<String>()),
    ];
    objs.extend((0..17).map(|i| format!("<< /T (u{i}) /Parent 4 0 R /A << /S /URI /URI (http://x) >> >>")));
    objs.push(format!("<< /T (last) /Parent 4 0 R /A {} >>", js(0)));
    let inv = javascripts(&document(&objs));
    assert_eq!(inv.entries.len(), 1);
    assert_eq!(inv.entries[0].field, None);
    assert_eq!(inv.names_left_out, 1);
    assert!(inv.entries[0].code.is_some());
}

#[test]
fn a_direct_name_is_looked_at_without_a_copy() {
    use crate::js_inventory::BORROWED;
    // 200 widgets under a parent whose /T is written in place: each name build borrows it.
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 3 0 R /Names << /JavaScript 5 0 R >> /Outlines 6 0 R >>".to_string(),
        "<< /Type /Pages /Kids [] /Count 0 >>".to_string(),
        "<< /Fields [4 0 R] >>".to_string(),
        format!("<< /T ({}) /Kids [{}] >>", "p".repeat(1024), (0..200).map(|i| format!("{} 0 R ", 7 + i)).collect::<String>()),
        format!("<< /Names [(key) {}] >>", js(900)),
        "<< /Type /Outlines /First 207 0 R /Last 207 0 R >>".to_string(),
    ];
    objs.extend((0..200).map(|i| format!("<< /T (k{i}) /Parent 4 0 R /A {} >>", js(i))));
    objs.push(format!("<< /Title (Go) /Parent 6 0 R /A {} >>", js(901)));
    let before = BORROWED.with(std::cell::Cell::get);
    let inv = javascripts(&document(&objs));
    let borrowed = BORROWED.with(std::cell::Cell::get) - before;
    assert_eq!(inv.entries.len(), 202);
    assert_eq!(inv.names_left_out, 0);
    // Each of 200 names looks at two direct parts, the document script key and the title.
    assert!(borrowed >= 400 + 2, "{borrowed}");
}

/// A Submit a Form action dictionary with the given `/F` and `/Flags`.
fn submit_action(doc: &mut Document, target: Object, flags: Option<i64>, fields: Option<Object>) -> Object {
    let mut a = Dict::new();
    a.set(b"S".to_vec(), Object::name("SubmitForm"));
    a.set(b"F".to_vec(), target);
    if let Some(f) = flags {
        a.set(b"Flags".to_vec(), Object::Int(f));
    }
    if let Some(f) = fields {
        a.set(b"Fields".to_vec(), f);
    }
    Object::Ref(doc.add(Object::Dict(a)))
}

fn url(s: &str) -> Object {
    Object::String(PdfString::literal(s.as_bytes().to_vec()))
}

#[test]
fn submit_actions_read_the_target_the_field_list_and_every_flag() {
    let mut doc = fixture();
    let go = field(&fields(&doc), "go").obj;
    // Mouse Up: only two fields, as XFDF with the GET method and the no-value fields (bits 6, 4, 2).
    let up = submit_action(&mut doc, url("https://example.org/post"), Some(32 | 8 | 2), Some(Object::Array(vec![url("name"), url("zip")])));
    // Mouse Down: every field but one (bit 1), as HTML (bit 3); the address is a file specification.
    let mut spec = Dict::new();
    spec.set(b"FS".to_vec(), Object::name("URL"));
    spec.set(b"F".to_vec(), url("https://example.org/html"));
    let down = submit_action(&mut doc, Object::Dict(spec), Some(1 | 4), Some(Object::Array(vec![url("id")])));
    // Mouse Exit: no flags and no field list is the default, FDF of every field.
    let exit = submit_action(&mut doc, url("mailto:a@example.org"), None, None);
    // On Blur is not a submit action.
    let mut other = Dict::new();
    other.set(b"S".to_vec(), Object::name("URI"));
    let blur = Object::Ref(doc.add(Object::Dict(other)));
    let mut aa = Dict::new();
    aa.set(b"D".to_vec(), down);
    aa.set(b"X".to_vec(), exit);
    aa.set(b"Bl".to_vec(), blur);
    doc.update_dict(go, |d| {
        d.set(b"A".to_vec(), up);
        d.set(b"AA".to_vec(), Object::Dict(aa));
    })
    .unwrap();
    let got = submit_actions(&doc, "go").unwrap();
    assert_eq!(got.iter().map(|s| s.trigger).collect::<Vec<_>>(), [Trigger::MouseUp, Trigger::MouseDown, Trigger::MouseExit]);
    let up = &got[0];
    assert_eq!((up.url.as_str(), up.format, up.flags), ("https://example.org/post", SubmitFormat::Xfdf, 42));
    assert_eq!(up.fields, SubmitFields::Only(vec!["name".into(), "zip".into()]));
    assert!(up.get_method && up.include_no_value_fields && !up.submit_coordinates && !up.embed_form);
    let down = &got[1];
    assert_eq!((down.url.as_str(), down.format), ("https://example.org/html", SubmitFormat::Html));
    assert_eq!(down.fields, SubmitFields::Except(vec!["id".into()]));
    let exit = &got[2];
    assert_eq!((exit.url.as_str(), exit.format, exit.flags, &exit.fields), ("mailto:a@example.org", SubmitFormat::Fdf, 0, &SubmitFields::All));
    assert!(submit_actions(&doc, "nope").is_err());
    assert!(submit_actions(&doc, "name").unwrap().is_empty());
}

/// A name in a Submit's list is counted as unmatched when it is neither a field's fully
/// qualified name nor a dotted ancestor of one; the match is exact and repeats each count.
#[test]
fn submit_actions_count_the_listed_names_that_match_no_field() {
    use pdfcraft_cos::ObjRef;
    let mut doc = fixture();
    let go = field(&fields(&doc), "go").obj;
    let names = ["name", "address", "address.city", "name", "Name", "nope", "address.", "address.zip", "addr", "size"];
    let list = |extra: Option<Object>| {
        let mut v: Vec<Object> = names.iter().map(|n| url(n)).collect();
        v.extend(extra);
        Object::Array(v)
    };
    // Only, with a reference to the parent field (object 15) that names an ancestor: matched.
    let only = submit_action(&mut doc, url("https://example.org"), None, Some(list(Some(Object::Ref(ObjRef::new(15, 0))))));
    let except = submit_action(&mut doc, url("https://example.org"), Some(1), Some(list(None)));
    let all = submit_action(&mut doc, url("https://example.org"), None, None);
    let mut aa = Dict::new();
    aa.set(b"D".to_vec(), except);
    aa.set(b"X".to_vec(), all);
    doc.update_dict(go, |d| {
        d.set(b"A".to_vec(), only);
        d.set(b"AA".to_vec(), Object::Dict(aa));
    })
    .unwrap();
    let got = submit_actions(&doc, "go").unwrap();
    // "Name", "nope", "address.", "address.zip", "addr" match nothing; "size" is a radio group's name.
    assert_eq!(got.iter().map(|s| s.unmatched).collect::<Vec<_>>(), [5, 5, 0]);
    assert_eq!(got[0].fields_left_out, 0);
}

/// A field whose `/T` is hundreds of thousands of dots is looked up by a few comparisons; hashing
/// every dotted prefix of it (the first version) took minutes.
#[test]
fn a_field_named_with_hundreds_of_thousands_of_dots_is_matched_quickly() {
    let dots = ".".repeat(300_000);
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 3 0 R >>".into(),
        "<< /Type /Pages /Kids [] /Count 0 >>".into(),
        "<< /Fields [4 0 R 5 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (go) /Rect [0 0 10 10] /A << /S /SubmitForm /F (u) /Fields [(x) (go) (.) (..)] >> >>"
            .into(),
        format!("<< /Type /Annot /Subtype /Widget /FT /Tx /T ({dots}) /Rect [0 0 10 10] >>"),
    ];
    let doc = document(&objs);
    let started = std::time::Instant::now();
    let got = submit_actions(&doc, "go").unwrap();
    // "x" matches nothing; "go" is a field; "." and ".." are dotted ancestors of the long name
    // (it is 300,000 dots, which read as 300,001 empty parts).
    assert_eq!(got[0].unmatched, 1);
    assert!(started.elapsed().as_secs() < 10, "took {:?}", started.elapsed());
}

/// A reference to a field under a parent with an empty `/T` is named as the field list names it
/// (`x`), not `.x`, so it matches.
#[test]
fn a_reference_to_a_field_under_an_empty_named_parent_is_matched() {
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 3 0 R >>".into(),
        "<< /Type /Pages /Kids [] /Count 0 >>".into(),
        "<< /Fields [4 0 R 5 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Btn /Ff 65536 /T (go) /Rect [0 0 10 10] /A << /S /SubmitForm /F (u) /Fields [6 0 R] >> >>".into(),
        "<< /T () /Kids [6 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (x) /Parent 5 0 R /Rect [0 0 10 10] >>".into(),
    ];
    let doc = document(&objs);
    assert!(fields(&doc).iter().any(|f| f.name == "x"));
    let got = submit_actions(&doc, "go").unwrap();
    assert_eq!(got[0].fields, SubmitFields::Only(vec!["x".into()]));
    assert_eq!(got[0].unmatched, 0);
}

#[test]
fn submit_flag_bits_each_mean_what_the_specification_says() {
    let mut doc = fixture();
    let go = field(&fields(&doc), "go").obj;
    // The nine booleans, in the order of this list of (bit, name).
    let names = [
        "get_method",
        "include_no_value_fields",
        "submit_coordinates",
        "include_append_saves",
        "include_annotations",
        "canonical_format",
        "excl_non_user_annots",
        "excl_f_key",
        "embed_form",
    ];
    let bits = [4, 2, 5, 7, 8, 10, 11, 12, 14];
    let read = |s: &SubmitAction| {
        [
            s.get_method,
            s.include_no_value_fields,
            s.submit_coordinates,
            s.include_append_saves,
            s.include_annotations,
            s.canonical_format,
            s.excl_non_user_annots,
            s.excl_f_key,
            s.embed_form,
        ]
    };
    for (i, n) in bits.into_iter().enumerate() {
        let act = submit_action(&mut doc, url("https://example.org"), Some(1 << (n - 1)), None);
        doc.update_dict(go, |d| d.set(b"A".to_vec(), act)).unwrap();
        let s = submit_actions(&doc, "go").unwrap().remove(0);
        // One bit sets exactly one boolean, and nothing else changes.
        let want: Vec<bool> = (0..9).map(|j| j == i).collect();
        assert_eq!(read(&s).to_vec(), want, "bit {n} is {}", names[i]);
        assert_eq!(s.flags, 1 << (n - 1));
        assert_eq!((s.format, &s.fields), (SubmitFormat::Fdf, &SubmitFields::All), "bit {n} changes neither");
    }
    // PDF wins over XFDF, which wins over HTML; a negative number is read as its low 32 bits.
    for (flags, want) in [(256 | 32 | 4, SubmitFormat::Pdf), (32 | 4, SubmitFormat::Xfdf), (4, SubmitFormat::Html), (-1, SubmitFormat::Pdf)] {
        let act = submit_action(&mut doc, url("https://example.org"), Some(flags), None);
        doc.update_dict(go, |d| d.set(b"A".to_vec(), act)).unwrap();
        assert_eq!(submit_actions(&doc, "go").unwrap()[0].format, want, "flags {flags}");
    }
}

/// An `/Fields` entry list for the cases of the next tests: strings, a widget under a parent, a
/// dictionary with no name, a number, `null` and a reference to nothing.
fn mixed_field_entries(doc: &mut Document) -> Vec<Object> {
    let nameless = Object::Ref(doc.add(Object::Dict(Dict::new())));
    let city = Object::Ref(pdfcraft_cos::ObjRef::new(16, 0));
    vec![url("name"), city, nameless, Object::Int(5), Object::Null, Object::Ref(pdfcraft_cos::ObjRef::new(9999, 0))]
}

#[test]
fn submit_field_names_are_qualified_and_entries_that_name_nothing_are_counted() {
    let mut doc = fixture();
    let go = field(&fields(&doc), "go").obj;
    let entries = mixed_field_entries(&mut doc);
    let direct = submit_action(&mut doc, url("https://example.org"), Some(0), Some(Object::Array(entries.clone())));
    doc.update_dict(go, |d| d.set(b"A".to_vec(), direct)).unwrap();
    let s = submit_actions(&doc, "go").unwrap().remove(0);
    // Widget 16 is `city` under the field `address`; four entries name nothing.
    assert_eq!(s.fields, SubmitFields::Only(vec!["name".into(), "address.city".into()]));
    assert_eq!(s.fields_left_out, 4);
    // The same list held in an indirect array reads the same.
    let list = Object::Ref(doc.add(Object::Array(entries)));
    let indirect = submit_action(&mut doc, url("https://example.org"), Some(0), Some(list));
    doc.update_dict(go, |d| d.set(b"A".to_vec(), indirect)).unwrap();
    assert_eq!(submit_actions(&doc, "go").unwrap()[0].fields, s.fields);
    // A lone name that is not an array is one entry; a lone nothing is one left out.
    for (one, names, left) in [(url("zip"), vec!["zip".to_string()], 0), (Object::Int(3), vec![], 1)] {
        let act = submit_action(&mut doc, url("https://example.org"), Some(0), Some(one));
        doc.update_dict(go, |d| d.set(b"A".to_vec(), act)).unwrap();
        let s = submit_actions(&doc, "go").unwrap().remove(0);
        assert_eq!((s.fields, s.fields_left_out), (SubmitFields::Only(names), left));
    }
}

/// A chain of `n` fields, each the `/Parent` of the next, every one with the same `/T` string
/// object of `len` bytes. Returns the last.
fn shared_name_chain(doc: &mut Document, n: usize, len: usize) -> pdfcraft_cos::ObjRef {
    let big = doc.add(Object::String(PdfString::literal(vec![b'x'; len])));
    let mut parent: Option<pdfcraft_cos::ObjRef> = None;
    for _ in 0..n {
        let mut d = Dict::new();
        d.set(b"T".to_vec(), Object::Ref(big));
        if let Some(p) = parent {
            d.set(b"Parent".to_vec(), Object::Ref(p));
        }
        parent = Some(doc.add(Object::Dict(d)));
    }
    parent.unwrap()
}

#[test]
fn a_name_is_not_built_past_the_allowance_it_is_given() {
    let mut doc = fixture();
    // 40 ancestors sharing one 200 KiB name: 8 MB of text if each were built.
    let last = shared_name_chain(&mut doc, 40, 200 * 1024);
    assert!(matches!(read::qualified_name_within(&doc, last, 1 << 20), read::Named::Over));
    assert!(matches!(read::qualified_name_within(&doc, last, 40 * (200 * 1024 + 1)), read::Named::Found(n) if n.len() == 40 * 200 * 1024 + 39));
    // A chain that fits is the same name `qualified_name` gives.
    let small = shared_name_chain(&mut doc, 3, 4);
    assert_eq!(qualified_name(&doc, small).as_deref(), Some("xxxx.xxxx.xxxx"));
    // A field list naming such a widget is refused as too long to list, without building it.
    let go = field(&fields(&doc), "go").obj;
    let act = submit_action(&mut doc, url("https://example.org"), Some(0), Some(Object::Array(vec![Object::Ref(last)])));
    doc.update_dict(go, |d| d.set(b"A".to_vec(), act)).unwrap();
    // 8 MB of names is over the 4 MiB an action may list.
    assert_eq!(submit_actions(&doc, "go").unwrap()[0].fields, SubmitFields::TooMany);
    // The same through a Reset a Form action.
    let mut reset = Dict::new();
    reset.set(b"S".to_vec(), Object::name("ResetForm"));
    reset.set(b"Fields".to_vec(), Object::Array(vec![Object::Ref(last)]));
    doc.update_dict(go, |d| d.set(b"A".to_vec(), Object::Dict(reset))).unwrap();
    assert_eq!(field_actions(&doc, "go").unwrap()[0].1, FieldAction::Other("ResetForm (too many field names to list)".into()));
}

#[test]
fn submit_actions_refuse_to_copy_an_address_or_list_past_their_caps() {
    let mut doc = fixture();
    let go = field(&fields(&doc), "go").obj;
    let long = "a".repeat(MAX_SUBMIT_URL_BYTES + 1);
    let act = submit_action(&mut doc, url(&long), None, Some(Object::Array(vec![Object::Null; 65_537])));
    doc.update_dict(go, |d| d.set(b"A".to_vec(), act)).unwrap();
    let s = submit_actions(&doc, "go").unwrap().remove(0);
    assert!(s.url_too_long && s.url.is_empty());
    assert_eq!(s.fields, SubmitFields::TooMany);
    // The cap itself is allowed.
    let act = submit_action(&mut doc, url(&"a".repeat(MAX_SUBMIT_URL_BYTES)), None, None);
    doc.update_dict(go, |d| d.set(b"A".to_vec(), act)).unwrap();
    let s = submit_actions(&doc, "go").unwrap().remove(0);
    assert!(!s.url_too_long && s.url.len() == MAX_SUBMIT_URL_BYTES);
}

#[test]
fn a_submit_action_chained_after_another_is_not_read() {
    let mut doc = fixture();
    let go = field(&fields(&doc), "go").obj;
    let next = submit_action(&mut doc, url("https://example.org"), None, None);
    let mut js = Dict::new();
    js.set(b"S".to_vec(), Object::name("JavaScript"));
    js.set(b"JS".to_vec(), url("1;"));
    js.set(b"Next".to_vec(), next);
    doc.update_dict(go, |d| d.set(b"A".to_vec(), Object::Dict(js))).unwrap();
    assert!(submit_actions(&doc, "go").unwrap().is_empty());
}

/// A walk that stops at a limit says so (`capped`), so a replace refuses instead of leaving
/// scripts past the cut unsearched without a word.
#[test]
fn a_field_tree_65_levels_deep_is_capped_and_one_64_deep_is_not() {
    let nested = |fields: usize| {
        let mut objs = vec![
            "<< /Type /Catalog /Pages 2 0 R /AcroForm 3 0 R >>".to_string(),
            "<< /Type /Pages /Kids [] /Count 0 >>".to_string(),
            "<< /Fields [4 0 R] >>".to_string(),
        ];
        objs.extend(
            (0..fields)
                .map(|k| if k + 1 < fields { format!("<< /T (f{k}) /Kids [{} 0 R] >>", 5 + k) } else { format!("<< /T (f{k}) /A {} >>", js(k)) }),
        );
        javascripts(&document(&objs))
    };
    // 65 fields: the last is at depth 64 and has no kids. 66: the one at depth 64 has kids the
    // walk will not enter.
    let ok = nested(65);
    assert_eq!((ok.entries.len(), ok.capped), (1, false));
    let cut = nested(66);
    assert_eq!((cut.entries.len(), cut.capped), (0, true));
}

#[test]
fn an_outline_65_levels_deep_is_capped_and_one_64_deep_is_not() {
    let nested =
        |items: usize| {
            let mut objs = vec![
                "<< /Type /Catalog /Pages 2 0 R /Outlines 3 0 R >>".to_string(),
                "<< /Type /Pages /Kids [] /Count 0 >>".to_string(),
                "<< /First 4 0 R >>".to_string(),
            ];
            objs.extend((0..items).map(|k| {
                if k + 1 < items { format!("<< /Title (t{k}) /First {} 0 R >>", 5 + k) } else { format!("<< /Title (t{k}) /A {} >>", js(k)) }
            }));
            javascripts(&document(&objs))
        };
    let ok = nested(65);
    assert_eq!((ok.entries.len(), ok.capped), (1, false));
    let cut = nested(66);
    assert_eq!((cut.entries.len(), cut.capped), (0, true));
}

#[test]
fn a_name_tree_kids_array_past_the_node_limit_is_capped() {
    let tree = |kids: usize| {
        let objs = vec![
            "<< /Type /Catalog /Pages 2 0 R /Names << /JavaScript 3 0 R >> >>".to_string(),
            "<< /Type /Pages /Kids [] /Count 0 >>".to_string(),
            format!("<< /Kids [{}] >>", "4 0 R ".repeat(kids)),
            format!("<< /Names [(l) {}] >>", js(0)),
        ];
        javascripts(&document(&objs))
    };
    let ok = tree(100_000);
    assert_eq!((ok.entries.len(), ok.capped), (1, false));
    let cut = tree(100_001);
    assert_eq!((cut.entries.len(), cut.capped), (1, true));
}

#[test]
fn a_next_chain_of_300_actions_is_cut_at_256_steps_and_capped() {
    let chain = |actions: usize| {
        let mut objs = vec!["<< /Type /Catalog /Pages 2 0 R /OpenAction 3 0 R >>".to_string(), "<< /Type /Pages /Kids [] /Count 0 >>".to_string()];
        objs.extend((0..actions).map(|k| if k + 1 < actions { format!("<< /S /JavaScript /JS (s{k}();) /Next {} 0 R >>", 4 + k) } else { js(k) }));
        javascripts(&document(&objs))
    };
    let ok = chain(256);
    assert_eq!((ok.entries.len(), ok.capped), (256, false));
    let cut = chain(300);
    assert_eq!((cut.entries.len(), cut.capped), (256, true));
}

/// Name the widgets of `names`, in that order, in a structure tree of `doc`.
fn tag_widgets(doc: &mut Document, names: &[&str]) {
    let all = fields(doc);
    let elements: Vec<Object> = names
        .iter()
        .map(|name| {
            let widget = field(&all, name).widgets[0].obj;
            let mut reference = Dict::new();
            reference.set(b"Type".to_vec(), Object::name("OBJR"));
            reference.set(b"Obj".to_vec(), Object::Ref(widget));
            let mut element = Dict::new();
            element.set(b"S".to_vec(), Object::name("Form"));
            element.set(b"K".to_vec(), Object::Dict(reference));
            Object::Ref(doc.add(Object::Dict(element)))
        })
        .collect();
    let mut tree = Dict::new();
    tree.set(b"Type".to_vec(), Object::name("StructTreeRoot"));
    tree.set(b"K".to_vec(), Object::Array(elements));
    let tree = doc.add(Object::Dict(tree));
    doc.update_dict(doc.root().unwrap(), |c| c.set(b"StructTreeRoot".to_vec(), Object::Ref(tree))).unwrap();
}

#[test]
fn structure_tab_order_follows_the_tags() {
    let mut doc = one_page();
    let text = NewField::Text { multiline: false };
    for (name, y) in [("A", 700.0), ("B", 660.0), ("C", 620.0), ("D", 580.0)] {
        add_field(&mut doc, 0, [50.0, y, 250.0, y + 20.0], &text, Some(name)).unwrap();
    }
    let order = |doc: &Document| -> String {
        let mut all: Vec<(usize, String)> = fields(doc).into_iter().map(|f| (f.widgets[0].tab, f.name)).collect();
        all.sort();
        all.into_iter().map(|x| x.1).collect()
    };
    set_tab_order(&mut doc, &[0], TabOrder::Structure).unwrap();
    assert_eq!(order(&doc), "ABCD", "no tags: annotation order");
    // The tags name C, then A; the widgets they leave out follow in annotation order.
    tag_widgets(&mut doc, &["C", "A"]);
    assert_eq!(order(&reopen(&doc)), "CABD");
    set_tab_order(&mut doc, &[0], TabOrder::Annotations).unwrap();
    assert_eq!(order(&doc), "ABCD", "a page that does not ask is not moved");
}

/// A circle of radius `r` centred on (`x`, `y`), as four curves painted with `paint`.
fn circle_ops(x: f64, y: f64, r: f64, paint: &str) -> String {
    let k = r * 0.552_284_75;
    format!(
        "{} {y} m {} {} {} {} {x} {} c {} {} {} {} {} {y} c {} {} {} {} {x} {} c {} {} {} {} {} {y} c h {paint}\n",
        x + r,
        x + r,
        y + k,
        x + k,
        y + r,
        y + r,
        x - k,
        y + r,
        x - r,
        y + k,
        x - r,
        x - r,
        y - k,
        x - k,
        y - r,
        y - r,
        x + k,
        y - r,
        x + r,
        y - k,
        x + r,
    )
}

/// Only outlined circles the size of a button are read: not bullets (filled), large circles,
/// or a square with rounded corners.
#[test]
fn detection_reads_outlined_button_circles_only() {
    let mut content = circle_ops(100.0, 500.0, 5.0, "S") + &circle_ops(200.0, 500.0, 5.0, "f") + &circle_ops(300.0, 500.0, 40.0, "S");
    content.push_str("400 490 m 410 490 l 412 490 412 492 412 494 c 412 506 l 412 510 410 510 408 510 c 400 510 l 396 510 396 508 396 506 c h S\n");
    let found = detection_test_shapes(content.as_bytes()).circles;
    assert_eq!(found.len(), 1, "{found:?}");
    assert!((found[0][0] - 95.0).abs() < 0.5 && (found[0][3] - 505.0).abs() < 0.5, "{found:?}");
}

/// Circles in a row or under one another become the buttons of one radio group, named by the
/// question and choosing by their labels; a circle on its own is left alone.
#[test]
fn detection_groups_circles_into_radio_buttons() {
    use crate::detect::*;
    let w = |t: &str, x0: f64, y0: f64, x1: f64| Word { text: t.into(), rect: [x0, y0, x1, y0 + 10.0] };
    let circle = |x: f64, y: f64| [x, y, x + 10.0, y + 10.0];
    let words = [
        w("Married?", 50.0, 700.0, 100.0),
        w("Yes", 133.0, 700.0, 150.0),
        w("No", 193.0, 700.0, 206.0),
        w("Preferred", 50.0, 650.0, 95.0),
        w("contact", 98.0, 650.0, 135.0),
        w("Email", 66.0, 630.0, 95.0),
        w("Phone", 66.0, 614.0, 98.0),
        w("Bullet", 66.0, 500.0, 95.0),
    ];
    let shapes = Shapes {
        circles: vec![circle(120.0, 700.0), circle(180.0, 700.0), circle(50.0, 630.0), circle(50.0, 614.0), circle(50.0, 500.0)],
        ..Default::default()
    };
    let found = detect(&words, &shapes, &[], &[]);
    let got: Vec<(&str, &str)> = found
        .iter()
        .map(|c| match &c.kind {
            Kind::Radio { export } => (c.name.as_str(), export.as_str()),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(got, [("Married", "Yes"), ("Married", "No"), ("Preferred contact", "Email"), ("Preferred contact", "Phone")]);
    // The name is not one a field has already.
    assert_eq!(detect(&words, &shapes, &[], &["Married".into()])[0].name, "Married2");
}

#[test]
fn copying_a_field_makes_an_independent_field() {
    let mut doc = fixture();
    // address.city takes its value and read-only flag from its parent.
    let address = ObjRef::new(15, 0);
    doc.update_dict(address, |d| {
        d.set(b"V".to_vec(), PdfString::text("Paris"));
        d.set(b"Ff".to_vec(), Object::Int(flags::READ_ONLY as i64));
    })
    .unwrap();
    let city = paste_field(&mut doc, "address.city", &[], 0, [0.0, -40.0]).unwrap();
    assert_eq!(city, "city1", "a top-level field named after the original's own name");
    set_value(&mut doc, "size", &FieldValue::Radio(Some("L".into()))).unwrap();
    // One button of a radio group: the selected one stays behind, so the copy has no choice.
    let small = paste_field(&mut doc, "size", &[0], 0, [0.0, -40.0]).unwrap();
    let both = paste_field(&mut doc, "size", &[], 0, [0.0, -80.0]).unwrap();
    assert_eq!((small.as_str(), both.as_str()), ("size1", "size2"));
    set_value(&mut doc, &both, &FieldValue::Radio(Some("S".into()))).unwrap();
    let doc = reopen(&doc);
    let all = fields(&doc);
    let copy = field(&all, "city1");
    assert_eq!((copy.kind, copy.value.as_slice(), copy.quadding), (FieldKind::Text, &["Paris".to_string()][..], 1));
    assert!(copy.read_only(), "inherited flags come along");
    assert_eq!(copy.widgets[0].rect, [50.0, 430.0, 250.0, 450.0]);
    let small = field(&all, "size1");
    assert_eq!(small.widgets.iter().map(|w| w.on_state.clone().unwrap()).collect::<Vec<_>>(), ["S"]);
    assert!(small.value.is_empty(), "{:?}", small.value);
    let both = field(&all, "size2");
    assert_eq!(both.widgets.iter().map(|w| (w.on_state.clone().unwrap(), w.rect[1])).collect::<Vec<_>>(), [("S".into(), 570.0), ("L".into(), 570.0)]);
    assert_eq!(
        (both.value.as_slice(), field(&all, "size").value.as_slice()),
        (&["S".to_string()][..], &["L".to_string()][..]),
        "values are separate"
    );
    assert_eq!(field(&all, "size").widgets.len(), 2, "the original keeps its buttons");
    assert!(paste_field(&mut doc.clone(), "size", &[2], 0, [0.0, 0.0]).is_err());
    assert!(paste_field(&mut doc.clone(), "size", &[], 3, [0.0, 0.0]).is_err());
}

#[test]
fn copying_a_field_keeps_an_inherited_character_limit() {
    let mut doc = fixture();
    doc.update_dict(ObjRef::new(15, 0), |d| {
        d.set(b"FT".to_vec(), Object::name("Tx"));
        d.set(b"Ff".to_vec(), Object::Int(flags::COMB as i64));
        d.set(b"MaxLen".to_vec(), Object::Int(5));
    })
    .unwrap();
    assert_eq!(field(&fields(&doc), "address.city").max_len, Some(5), "pdfcraft reads MaxLen as inherited");
    let copy = paste_field(&mut doc, "address.city", &[], 0, [0.0, -40.0]).unwrap();
    let all = fields(&doc);
    let c = field(&all, &copy);
    assert!(c.has(flags::COMB), "the comb flag came along");
    assert_eq!(c.max_len, Some(5), "the inherited MaxLen came along");
}

#[test]
fn copying_one_radio_button_keeps_its_export_value() {
    let mut doc = fixture();
    doc.update_dict(ObjRef::new(20, 0), |d| {
        d.set(b"Opt".to_vec(), Object::Array(vec![Object::String(PdfString::text("Small")), Object::String(PdfString::text("Large"))]));
    })
    .unwrap();
    assert_eq!(field(&fields(&doc), "size").export_of(1), Some("Large"));
    let copy = paste_field(&mut doc, "size", &[1], 0, [0.0, -40.0]).unwrap();
    let all = fields(&doc);
    let c = field(&all, &copy);
    assert_eq!(c.widgets.len(), 1);
    assert_eq!(c.options.len(), 1, "one /Opt entry per copied widget: {:?}", c.options);
    assert_eq!(c.export_of(0), Some("Large"));
}

#[test]
fn copying_a_radio_button_keeps_an_inherited_export_value() {
    let mut doc = fixture();
    let opt = Object::Array(vec![Object::String(PdfString::text("Small")), Object::String(PdfString::text("Large"))]);
    let group = doc.add(Object::Dict({
        let mut d = Dict::new();
        d.set(b"T".to_vec(), PdfString::text("sizes"));
        d.set(b"Opt".to_vec(), opt);
        d.set(b"Kids".to_vec(), Object::Array(vec![Object::Ref(ObjRef::new(20, 0))]));
        d
    }));
    doc.update_dict(ObjRef::new(20, 0), |d| d.set(b"Parent".to_vec(), Object::Ref(group))).unwrap();
    doc.update_dict(ObjRef::new(4, 0), |d| {
        let listed = d.get(b"Fields").and_then(|f| f.as_array().cloned()).unwrap_or_default();
        let listed = listed.into_iter().map(|f| if f.as_ref() == Some(ObjRef::new(20, 0)) { Object::Ref(group) } else { f }).collect();
        d.set(b"Fields".to_vec(), Object::Array(listed));
    })
    .unwrap();
    let copy = paste_field(&mut doc, "sizes.size", &[1], 0, [0.0, -40.0]).unwrap();
    let all = fields(&doc);
    let c = field(&all, &copy);
    assert_eq!(c.options, [("Large".to_string(), "Large".to_string())], "the parent's /Opt, cut to the copied button");
    assert_eq!(c.export_of(0), Some("Large"));
}

/// A radio group whose on states are positions in its `/Opt` (`/0`, `/1`, `/2`), as ISO 32000-2
/// allows for buttons with `/Opt`, with the third button selected.
fn numbered_radio() -> Document {
    let widget = |i: usize, on: bool| {
        let (x, state) = (50 + 30 * i, if on { format!("/{i}") } else { "/Off".into() });
        format!(
            "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /AS {state} /Rect [{x} 700 {} 715] /P 3 0 R /AP << /N << /{i} 9 0 R /Off 9 0 R >> /D << /{i} 9 0 R /Off 9 0 R >> >> >>",
            x + 15
        )
    };
    document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R 8 0 R] >>".into(),
        "<< /Fields [5 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
        "<< /FT /Btn /T (pick) /Ff 49152 /V /2 /DV /2 /Opt [(first) (second) (third)] /Kids [6 0 R 7 0 R 8 0 R] >>".into(),
        widget(0, false),
        widget(1, false),
        widget(2, true),
        "<< /Length 0 >>\nstream\n\nendstream".into(),
    ])
}

#[test]
fn copying_shared_state_radios_keeps_selection_only_with_the_selected_widget() {
    let mut doc = radio_groups();
    set_value(&mut doc, "plain", &FieldValue::Widget(0)).unwrap();
    let off = paste_field(&mut doc, "plain", &[1], 0, [0.0, -40.0]).unwrap();
    let on = paste_field(&mut doc, "plain", &[0], 0, [0.0, -80.0]).unwrap();
    let all = paste_field(&mut doc, "plain", &[], 0, [0.0, -120.0]).unwrap();
    let doc = reopen(&doc);
    let fields = fields(&doc);
    assert!(field(&fields, &off).value.is_empty());
    assert_eq!(field(&fields, &off).widgets[0].state.as_deref(), Some("Off"));
    assert_eq!(field(&fields, &on).value, ["Yes"]);
    assert_eq!(field(&fields, &on).widgets[0].state.as_deref(), Some("Yes"));
    assert_eq!(field(&fields, &all).value, ["Yes"]);
    assert_eq!(field(&fields, &all).widgets[0].state.as_deref(), Some("Yes"));
    assert_eq!(field(&fields, &all).widgets[1].state.as_deref(), Some("Off"));
}

#[test]
fn copying_a_numbered_radio_button_renumbers_its_state() {
    let mut doc = numbered_radio();
    let copy = paste_field(&mut doc, "pick", &[2], 0, [0.0, -40.0]).unwrap();
    let all = fields(&doc);
    let c = field(&all, &copy);
    assert_eq!(c.widgets.len(), 1);
    assert_eq!(c.widgets[0].on_state.as_deref(), Some("0"), "the only button is position 0 in the copy's /Opt");
    assert_eq!(c.widgets[0].state.as_deref(), Some("0"));
    assert_eq!((c.value.as_slice(), c.default.as_slice()), (&["0".to_string()][..], &["0".to_string()][..]));
    assert_eq!(c.options, [("third".to_string(), "third".to_string())]);
    let w = doc.get(c.widgets[0].obj).as_dict().cloned().unwrap();
    let down = w.get(b"AP").and_then(|a| a.as_dict().and_then(|a| a.get(b"D").cloned())).unwrap();
    let mut down: Vec<String> = down.as_dict().unwrap().iter().map(|(k, _)| name_text(k)).collect();
    down.sort();
    assert_eq!(down, ["0", "Off"], "the down appearance is renamed too");
    assert_eq!(field(&all, "pick").widgets[2].on_state.as_deref(), Some("2"), "the original is untouched");
}

#[test]
fn copying_an_unselected_numbered_radio_button_copies_it_off() {
    let mut doc = numbered_radio();
    let copy = paste_field(&mut doc, "pick", &[1], 0, [0.0, -40.0]).unwrap();
    let c = doc.get(field(&fields(&doc), &copy).obj).as_dict().cloned().unwrap();
    assert_eq!((c.name(b"V"), c.name(b"DV")), (Some(&b"Off"[..]), Some(&b"Off"[..])), "/2 isn't one of the copied buttons");
    assert_eq!(c.name(b"AS"), Some(&b"Off"[..]));
}

/// A radio copy made without its default button (here `size`, `/DV /S`, copied with `L` only)
/// gets `/DV /Off`, so Clear form still resets every field, the original back to `S`.
#[test]
fn a_radio_copy_without_its_default_button_still_resets() {
    let mut doc = fixture();
    let copy = paste_field(&mut doc, "size", &[1], 0, [0.0, -40.0]).unwrap();
    let c = doc.get(field(&fields(&doc), &copy).obj).as_dict().cloned().unwrap();
    assert_eq!(c.name(b"DV"), Some(&b"Off"[..]), "no copied button is /S");
    set_value(&mut doc, &copy, &FieldValue::Radio(Some("L".into()))).unwrap();
    reset(&mut doc, None).unwrap();
    let all = fields(&doc);
    assert_eq!(field(&all, "size").value, ["S"], "the original is reset to its default");
    assert!(field(&all, &copy).value.iter().all(|v| v == "Off"), "the copy is reset to off: {:?}", field(&all, &copy).value);
}

/// A copy with the default button keeps it as its `/DV`.
#[test]
fn a_radio_copy_with_its_default_button_keeps_it() {
    let mut doc = fixture();
    let copy = paste_field(&mut doc, "size", &[0], 0, [0.0, -40.0]).unwrap();
    let c = doc.get(field(&fields(&doc), &copy).obj).as_dict().cloned().unwrap();
    assert_eq!(c.name(b"DV"), Some(&b"S"[..]));
}

/// A check box whose on state is `/A#23B` (the name `A#B`) and whose `/DV` names it.
fn hash_named_check_box() -> Document {
    document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [5 0 R] >>".into(),
        "<< /Fields [5 0 R] /DA (/Helv 0 Tf 0 g) >>".into(),
        "<< /FT /Btn /T (agree) /V /A#23B /DV /A#23B /Type /Annot /Subtype /Widget /AS /A#23B /Rect [50 700 65 715] /P 3 0 R /AP << /N << /A#23B 6 0 R /Off 6 0 R >> >> >>".into(),
        "<< /Length 0 >>\nstream\n\nendstream".into(),
    ])
}

/// The copied button's on state is compared as name bytes: `/A#23B` keeps a `/DV /A#23B`.
#[test]
fn a_copy_keeps_a_default_whose_name_has_a_hash() {
    let mut doc = hash_named_check_box();
    let copy = paste_field(&mut doc, "agree", &[0], 0, [0.0, -40.0]).unwrap();
    let c = doc.get(field(&fields(&doc), &copy).obj).as_dict().cloned().unwrap();
    assert_eq!(c.name(b"DV"), Some(&b"A#B"[..]), "the copied button is the default");
}

/// A renumbered button's rollover look (`/AP /R`) is renamed with `/N` and `/D`.
#[test]
fn copying_a_numbered_radio_button_renames_its_rollover_look() {
    let mut doc = numbered_radio();
    doc.update_dict(ObjRef::new(8, 0), |d| {
        let mut ap = d.get(b"AP").and_then(|a| a.as_dict().cloned()).unwrap_or_default();
        let mut r = Dict::new();
        r.set(b"2".to_vec(), Object::Ref(ObjRef::new(9, 0)));
        r.set(b"Off".to_vec(), Object::Ref(ObjRef::new(9, 0)));
        ap.set(b"R".to_vec(), Object::Dict(r));
        d.set(b"AP".to_vec(), Object::Dict(ap));
    })
    .unwrap();
    let copy = paste_field(&mut doc, "pick", &[2], 0, [0.0, -40.0]).unwrap();
    let all = fields(&doc);
    let w = doc.get(field(&all, &copy).widgets[0].obj).as_dict().cloned().unwrap();
    let rollover = w.get(b"AP").and_then(|a| a.as_dict().and_then(|a| a.get(b"R").cloned())).unwrap();
    let mut names: Vec<String> = rollover.as_dict().unwrap().iter().map(|(k, _)| name_text(k)).collect();
    names.sort();
    assert_eq!(names, ["0", "Off"]);
}

/// A copy of one widget of a field is one dictionary: the field's `/AA` triggers and the
/// widget's both survive the merge.
#[test]
fn a_single_widget_copy_keeps_the_field_and_widget_triggers() {
    let mut doc = numbered_radio();
    let pick = field(&fields(&doc), "pick").obj;
    let js = |code: &str| {
        let mut a = Dict::new();
        a.set(b"S".to_vec(), Object::name("JavaScript"));
        a.set(b"JS".to_vec(), Object::String(PdfString::literal(code.as_bytes().to_vec())));
        Object::Dict(a)
    };
    let aa = |key: &[u8], code: &str| {
        let mut d = Dict::new();
        d.set(key.to_vec(), js(code));
        Object::Dict(d)
    };
    doc.update_dict(pick, |d| d.set(b"AA".to_vec(), aa(b"C", "calc()"))).unwrap();
    doc.update_dict(ObjRef::new(8, 0), |d| d.set(b"AA".to_vec(), aa(b"U", "up()"))).unwrap();
    let copy = paste_field(&mut doc, "pick", &[2], 0, [0.0, -40.0]).unwrap();
    let c = doc.get(field(&fields(&doc), &copy).obj).as_dict().cloned().unwrap();
    let keys: Vec<String> = c.get(b"AA").and_then(|a| a.as_dict()).unwrap().iter().map(|(k, _)| name_text(k)).collect();
    assert!(keys.contains(&"C".to_string()) && keys.contains(&"U".to_string()), "{keys:?}");
}

#[test]
fn a_copied_signed_signature_field_is_drawn_blank() {
    let mut doc = fixture();
    let name = add_field(&mut doc, 0, [50.0, 220.0, 250.0, 270.0], &NewField::Signature, None).unwrap();
    let sig = field(&fields(&doc), &name).obj;
    // Signed: a value and the signer's visible appearance (object 7 stands in for it).
    doc.update_dict(sig, |d| {
        d.set(b"V".to_vec(), Object::Ref(ObjRef::new(8, 0)));
        d.set(
            b"AP".to_vec(),
            Object::Dict({
                let mut ap = Dict::new();
                ap.set(b"N".to_vec(), Object::Ref(ObjRef::new(7, 0)));
                ap
            }),
        );
    })
    .unwrap();
    let copy = paste_field(&mut doc, &name, &[], 0, [0.0, -60.0]).unwrap();
    let all = fields(&doc);
    let c = field(&all, &copy);
    let w = doc.get(c.widgets[0].obj).as_dict().cloned().unwrap();
    assert!(!w.contains(b"V"), "no signature value");
    let n = w.get(b"AP").map(|a| doc.resolve(a)).and_then(|a| a.as_dict().and_then(|a| a.get(b"N").cloned()));
    assert_ne!(n, Some(Object::Ref(ObjRef::new(7, 0))), "the copy must not show the signer's appearance");
}

/// The widget's `/AP /N` stream, when it is one stream.
fn normal_look(doc: &Document, f: &Field) -> Option<ObjRef> {
    let w = doc.get(f.widgets.first()?.obj);
    let ap = doc.resolve(w.as_dict()?.get(b"AP")?);
    ap.as_dict()?.reference(b"N")
}

#[test]
fn a_pasted_field_does_not_share_its_look_with_the_source() {
    let mut doc = fixture();
    // The source's border and background dictionaries are indirect: shared, they would be
    // restyled in place for both.
    let source = field(&fields(&doc), "name").obj;
    let mk = doc.add(doc.get(source).as_dict().unwrap().get(b"MK").unwrap().clone());
    let mut bs = pdfcraft_cos::Dict::new();
    bs.set(b"W".to_vec(), Object::Real(1.0));
    let bs = doc.add(Object::Dict(bs));
    doc.update_dict(source, |d| {
        d.set(b"MK".to_vec(), Object::Ref(mk));
        d.set(b"BS".to_vec(), Object::Ref(bs));
    })
    .unwrap();
    let copy = paste_field(&mut doc, "name", &[], 0, [0.0, -300.0]).unwrap();
    let before = look(&doc, field(&fields(&doc), "name"));
    assert_eq!(look(&doc, field(&fields(&doc), &copy)), before, "the copy looks like the source");
    let props = FieldProps {
        appearance: Some(LookPatch { fill: Some(Some([0.0, 0.0, 1.0])), width: Some(3.0), ..Default::default() }),
        ..Default::default()
    };
    set_props(&mut doc, &copy, &props).unwrap();
    let all = fields(&doc);
    assert_eq!(look(&doc, field(&all, "name")), before, "restyling the copy left the source alone");
    assert_ne!(look(&doc, field(&all, &copy)), before);

    // A password field's appearance is redrawn in place when its value changes.
    set_value(&mut doc, "pin", &FieldValue::Text("12".into())).unwrap();
    let pin = paste_field(&mut doc, "pin", &[], 0, [0.0, -300.0]).unwrap();
    let all = fields(&doc);
    let (source, copied) = (normal_look(&doc, field(&all, "pin")).unwrap(), normal_look(&doc, field(&all, &pin)).unwrap());
    assert_ne!(source, copied, "the copy has an appearance stream of its own");
    assert_eq!(doc.get(source), doc.get(copied), "with the source's content");
    let before = doc.get(source);
    set_value(&mut doc, &pin, &FieldValue::Text("123456".into())).unwrap();
    assert_eq!(doc.get(source), before, "filling in the copy left the source's look as it was");
}

#[test]
fn a_transparent_borderless_multiline_field_pastes_onto_another_page_as_it_was() {
    // A calendar day: a multiline text field with no background or border.
    let objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R 8 0 R] /Count 2 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [6 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (Mon1) /Ff 4096 /DA (/Helv 8 Tf 0 g) /F 4 /MK << >> /BS << /W 0 >> \
         /Rect [40 600 120 680] /P 3 0 R /AP << /N 7 0 R >> >>"
            .into(),
        "<< /Length 4 /BBox [0 0 80 80] >>\nstream\n/Tx \nendstream".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
    ];
    let mut doc = document(&objs);
    let copy = paste_field(&mut doc, "Mon1", &[], 1, [0.0, 0.0]).unwrap();
    assert_eq!(copy, "Mon2", "the next free name");
    let doc = reopen(&doc);
    let all = fields(&doc);
    let (s, c) = (field(&all, "Mon1"), field(&all, &copy));
    assert!(c.has(flags::MULTILINE), "still multiline");
    assert_eq!(look(&doc, c), look(&doc, s), "same look");
    let l = look(&doc, c);
    assert_eq!((l.fill, l.border), (None, None), "still transparent with no border");
    assert_eq!((c.widgets[0].page, c.widgets[0].rect), (Some(1), s.widgets[0].rect), "on page 2, in the same place");
    assert_eq!((s.widgets[0].page, all.len()), (Some(0), 2), "the source stays on page 1");
    let w = doc.get(c.widgets[0].obj);
    let w = w.as_dict().unwrap();
    assert_eq!(w.get(b"F").and_then(Object::as_int), Some(4), "printable, as the source");
    let (sa, ca) = (normal_look(&doc, s).unwrap(), normal_look(&doc, c).unwrap());
    assert_ne!(sa, ca);
    assert_eq!(doc.get(sa), doc.get(ca), "the source's appearance, not a redrawn one");
}

/// A default is the document's own value: clearing the form puts it back even where the field's
/// format would not accept it as typed input.
#[test]
fn clearing_a_form_restores_a_default_its_format_would_refuse() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R] >>".into(),
        "<< /Fields [6 0 R 7 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (amount) /Rect [50 700 250 720] /P 3 0 R /V (50) /DV (0) /AA << /V << /S /JavaScript /JS (AFRange_Validate\\(true, 10, true, 100\\);) >> >> >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [50 600 250 620] /P 3 0 R /V (Grace) /DV (Ada) >>".into(),
    ]);
    assert!(set_value(&mut doc, "amount", &FieldValue::Text("5".into())).is_err(), "typing it is refused");
    reset(&mut doc, None).unwrap();
    let all = fields(&reopen(&doc));
    assert_eq!(field(&all, "amount").value, ["0"]);
    assert_eq!(field(&all, "name").value, ["Ada"]);
}

/// A dropdown whose default is not one of its options is left as it is, and the rest of the form
/// is still cleared.
#[test]
fn clearing_a_form_skips_a_dropdown_whose_default_is_not_an_option() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R 7 0 R] >>".into(),
        "<< /Fields [6 0 R 7 0 R] /DA (/Helv 0 Tf 0 g) /DR << /Font << /Helv 5 0 R >> >> >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Ch /Ff 131072 /T (colour) /Opt [(Red) (Blue)] /Rect [50 700 250 720] /P 3 0 R /V (Red) /DV (Choose) >>".into(),
        "<< /Type /Annot /Subtype /Widget /FT /Tx /T (name) /Rect [50 600 250 620] /P 3 0 R /V (Grace) /DV (Ada) >>".into(),
    ]);
    reset(&mut doc, None).unwrap();
    let all = fields(&reopen(&doc));
    assert_eq!(field(&all, "colour").value, ["Red"]);
    assert_eq!(field(&all, "name").value, ["Ada"]);
}

/// #10370: Properties sets alignment on the field, and a kid widget's own `/Q`, which the drawing reads first, takes
/// the new alignment too, so the text moves.
#[test]
fn properties_alignment_moves_the_text_of_a_kid_widget_with_its_own_alignment() {
    let mut doc = document(&[
        "<< /Type /Catalog /Pages 2 0 R /AcroForm 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 600 800] >>".into(),
        "<< /Type /Page /Parent 2 0 R /Annots [6 0 R] >>".into(),
        "<< /Fields [5 0 R] /DA (/Helv 12 Tf 0 g) /DR << /Font << /Helv 7 0 R >> >> >>".into(),
        "<< /FT /Tx /T (f) /Q 0 /V (AB) /Kids [6 0 R] >>".into(),
        "<< /Type /Annot /Subtype /Widget /Parent 5 0 R /Q 0 /Rect [50 760 150 780] /P 3 0 R >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    ]);
    let text_x = |doc: &Document| {
        let look = saved_look(doc, "f");
        let tm = pdfcraft_content::parse(look.as_bytes()).ops.into_iter().find(|op| op.is("Tm")).expect("the value is drawn");
        tm.operands[4].as_f64().unwrap()
    };
    let left = text_x(&doc);
    set_props(&mut doc, "f", &FieldProps { quadding: Some(2), ..FieldProps::default() }).unwrap();
    let doc = reopen(&doc);
    let right = text_x(&doc);
    assert!(right > left + 50.0, "right alignment moves the text to the right of the 100 pt widget: {left} -> {right}");
}
