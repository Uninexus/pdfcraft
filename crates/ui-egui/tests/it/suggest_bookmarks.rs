//! #6020: Suggest bookmarks… in the app: the proposed tree is reviewed with a check box per
//! heading, and the checked ones are added as one undo step.

use std::sync::Arc;

use crate::support;
use crate::support::AppHarness as _;
use craft::host::{ManualJobs, ScriptedFiles};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use pdfcraft_engine::Edit;
use pdfcraft_ui_egui::{PdfCraftApp, RightPanel};

/// A PDF of these objects (object n = `objs[n - 1]`), the first the catalog.
fn pdf(objs: &[String]) -> Vec<u8> {
    let mut bytes = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = bytes.len();
    bytes.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        bytes.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    bytes
}

/// Two untagged pages: a chapter (Introduction) with a section (Background) under it, then a
/// second chapter (Results), set apart from the body text by size and weight.
fn report() -> Vec<u8> {
    let body = |y: u32| format!("BT /FR 11 Tf 72 {y} Td (Body text runs on for a good many characters across the page.) Tj ET ");
    let heading = |size: u32, y: u32, text: &str| format!("BT /FB {size} Tf 72 {y} Td ({text}) Tj ET ");
    let page1 = [heading(20, 740, "Introduction"), body(700), body(686), heading(14, 640, "Background"), body(610), body(596)].concat();
    let page2 = [heading(20, 740, "Results"), body(700), body(686)].concat();
    let stream = |s: &str| format!("<< /Length {} >>\nstream\n{s}\nendstream", s.len());
    pdf(&[
        "<< /Type /Catalog /Pages 2 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 612 792] /Resources << /Font << /FB 7 0 R /FR 8 0 R >> >> >>".into(),
        "<< /Type /Page /Parent 2 0 R /Contents 5 0 R >>".into(),
        "<< /Type /Page /Parent 2 0 R /Contents 6 0 R >>".into(),
        stream(&page1),
        stream(&page2),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    ])
}

/// A tagged document with one heading in reach and one nested too deep to be read.
fn cut_short() -> Vec<u8> {
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /StructTreeRoot 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 400] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        "<< /Type /StructTreeRoot /K [5 0 R 6 0 R] >>".into(),
        "<< /S /H1 /Pg 3 0 R /ActualText (Shallow) >>".into(),
    ];
    // Object 6 opens a chain of 300 sections, each holding the next, around one H1.
    let first = objs.len() + 1;
    objs.extend((0..300).map(|i| format!("<< /S /Sect /K {} 0 R >>", first + i + 1)));
    objs.push("<< /S /H1 /Pg 3 0 R /ActualText (Deep) >>".into());
    pdf(&objs)
}

/// [`report`], encrypted so that it may be assembled (bookmarks made) but not copied from.
fn no_copying() -> Vec<u8> {
    let mut doc = pdfcraft_cos::Document::open(Arc::new(report())).unwrap();
    doc.set_encryption(&pdfcraft_cos::NewEncryption {
        algorithm: pdfcraft_cos::Algorithm::Aes256,
        user_password: "",
        owner_password: "owner",
        // Table 22: bit 4 (modify) and bit 11 (assemble), not bit 5 (copy).
        permissions: 0b0100_0000_1000,
        encrypt_metadata: true,
        seed: [7; 32],
    })
    .unwrap();
    pdfcraft_cos::write_full(&doc, &Default::default()).unwrap()
}

/// The app over `bytes`, its background jobs waiting in `jobs`.
fn harness(bytes: Vec<u8>, jobs: &Arc<ManualJobs>) -> Harness<'static, PdfCraftApp> {
    let host = support::host_with(jobs.clone(), Arc::new(ScriptedFiles::new()));
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        support::install_runtime(&cc.egui_ctx);
        let mut app = support::test_app(host);
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "report.pdf", None, bytes).expect("opens");
        app.set_option(&egui::Context::default(), "left", "closed").unwrap();
        app.set_option(&egui::Context::default(), "panel", "bookmarks").unwrap();
        app
    });
    run(&mut h, jobs);
    h
}

/// Runs the waiting jobs and lets the frames take their results.
fn run(h: &mut Harness<'static, PdfCraftApp>, jobs: &ManualJobs) {
    for _ in 0..3 {
        h.run_steps(2);
        jobs.run_all();
    }
    h.run_steps(3);
}

/// Opens the dialog from the command, and runs its search.
fn suggest(h: &mut Harness<'static, PdfCraftApp>, jobs: &ManualJobs) {
    assert!(h.execute("bookmark.suggest"));
    run(h, jobs);
}

/// (title, page, depth) of every bookmark.
fn outline(h: &Harness<'static, PdfCraftApp>) -> Vec<(String, Option<usize>, usize)> {
    fn flat(items: &[pdfcraft_render::OutlineItem], depth: usize, out: &mut Vec<(String, Option<usize>, usize)>) {
        for i in items {
            out.push((i.title.clone(), i.page, depth));
            flat(&i.children, depth + 1, out);
        }
    }
    let mut out = Vec::new();
    flat(&h.state().session.get(h.state().views[0].id).unwrap().info.outline, 0, &mut out);
    out
}

fn press(h: &mut Harness<'static, PdfCraftApp>, key: Key) {
    h.key_press(key);
    h.run_steps(3);
}

/// Whether anything on screen says `text`.
fn shows(h: &Harness<'static, PdfCraftApp>, text: &str) -> bool {
    h.query_all_by(|n| n.label().is_some_and(|l| l.contains(text)) || n.value().is_some_and(|v| v.contains(text))).next().is_some()
}

/// The name of the control with the keyboard.
fn focused(h: &Harness<'static, PdfCraftApp>) -> String {
    h.query_by(|n| n.is_focused()).and_then(|n| n.accesskit_node().label()).unwrap_or_default()
}

#[test]
fn suggested_headings_are_reviewed_by_keyboard_and_added_as_one_step() {
    let jobs = Arc::new(ManualJobs::new());
    let mut h = harness(report(), &jobs);
    let ctx_h = h.ctx.clone();
    h.state_mut().apply_edit(&ctx_h, Edit::AddBookmark { parent: vec![], index: 0, title: "Cover".into(), page: 0, left: None, top: None });
    h.run_steps(3);

    h.get_by_role_and_label(Role::Button, "Panel Menu").click();
    h.run_steps(2);
    h.get_by_label("Suggest bookmarks…").click();
    h.run_steps(4);
    // The search runs as a background job: until it has, the dialog only says it is looking.
    h.get_by_role_and_label(Role::Dialog, "Suggest bookmarks");
    assert!(shows(&h, "Looking for headings"));
    assert!(!shows(&h, "Include Introduction"));
    run(&mut h, &jobs);

    assert!(shows(&h, "3 headings found from how the text looks"));
    assert!(shows(&h, "existing bookmarks are kept"));
    assert!(shows(&h, "Page 1") && shows(&h, "Page 2"));
    for title in ["Include Introduction", "Include Background", "Include Results"] {
        h.get_by_role_and_label(Role::CheckBox, title);
    }
    assert!(shows(&h, "3 of 3 checked"));
    assert_eq!(outline(&h).len(), 1, "nothing is added before Add bookmarks");

    // The list has the keyboard: Space clears the first heading's box.
    press(&mut h, Key::Home);
    press(&mut h, Key::Space);
    assert!(shows(&h, "2 of 3 checked"));
    // Tab leaves the list for the buttons.
    for _ in 0..6 {
        if focused(&h) == "Add bookmarks" {
            break;
        }
        press(&mut h, Key::Tab);
    }
    assert_eq!(focused(&h), "Add bookmarks");
    press(&mut h, Key::Enter);

    assert!(!support::dialog_open(&h));
    // The existing bookmark stays first; the section under the unchecked chapter moved up.
    assert_eq!(outline(&h), [("Cover".into(), Some(0), 0), ("Background".into(), Some(0), 0), ("Results".into(), Some(1), 0)]);
    assert_eq!(support::right(h.state()), Some(RightPanel::Bookmarks));
    h.undo();
    h.run_steps(3);
    assert_eq!(outline(&h), [("Cover".into(), Some(0), 0)], "one undo step takes them all back");
}

#[test]
fn cancelling_adds_nothing_and_with_every_heading_unchecked_there_is_nothing_to_add() {
    let jobs = Arc::new(ManualJobs::new());
    let mut h = harness(report(), &jobs);
    suggest(&mut h, &jobs);
    // Rows picked together take one Space: every box clears.
    press(&mut h, Key::Home);
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
    h.run_steps(3);
    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowDown);
    h.run_steps(3);
    press(&mut h, Key::Space);
    assert!(shows(&h, "0 of 3 checked"));
    h.get_by_role_and_label(Role::Button, "Add bookmarks").click();
    h.run_steps(3);
    assert!(support::dialog_open(&h), "there is nothing to add");
    h.get_by_role_and_label(Role::Button, "Cancel").click();
    h.run_steps(3);
    assert!(!support::dialog_open(&h));
    assert!(outline(&h).is_empty());

    // Esc closes it as well.
    suggest(&mut h, &jobs);
    press(&mut h, Key::Escape);
    assert!(!support::dialog_open(&h));
    assert!(outline(&h).is_empty());
}

#[test]
fn says_when_nothing_is_found_the_list_is_cut_short_or_copying_is_not_allowed() {
    const BLANK: &[u8] = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 400] >> endobj
3 0 obj << /Type /Page /Parent 2 0 R >> endobj
trailer << /Root 1 0 R >>
%%EOF";
    let jobs = Arc::new(ManualJobs::new());
    let mut h = harness(BLANK.to_vec(), &jobs);
    suggest(&mut h, &jobs);
    assert!(shows(&h, "No headings were found"));
    assert!(!shows(&h, "may be incomplete"));
    assert!(h.query_by_label("Add bookmarks").is_none());

    let jobs = Arc::new(ManualJobs::new());
    let mut h = harness(cut_short(), &jobs);
    suggest(&mut h, &jobs);
    h.get_by_role_and_label(Role::CheckBox, "Include Shallow");
    assert!(shows(&h, "may be incomplete"));

    let jobs = Arc::new(ManualJobs::new());
    let mut h = harness(no_copying(), &jobs);
    suggest(&mut h, &jobs);
    assert!(shows(&h, "allow copying"));
    assert!(!shows(&h, "Introduction"), "none of the document's text is listed");
    assert!(h.query_by_label("Add bookmarks").is_none());
}

#[test]
fn an_edit_under_the_review_keeps_the_check_boxes_and_add_refuses() {
    let jobs = Arc::new(ManualJobs::new());
    let mut h = harness(report(), &jobs);
    suggest(&mut h, &jobs);
    press(&mut h, Key::Home);
    press(&mut h, Key::Space);
    assert!(shows(&h, "2 of 3 checked"));

    let ctx_h = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx_h, Edit::RotatePages { pages: vec![0], degrees: 90 }));
    run(&mut h, &jobs);
    assert!(shows(&h, "2 of 3 checked"), "the review is kept");
    assert!(!shows(&h, "Looking for headings"));

    h.get_by_role_and_label(Role::Button, "Add bookmarks").click();
    h.run_steps(3);
    assert!(!support::dialog_open(&h));
    assert!(outline(&h).is_empty());
    assert!(support::shown_notice(&h).is_some_and(|said| said.contains("changed")), "it says why nothing was added");
}

#[test]
fn closing_the_document_closes_the_review() {
    let jobs = Arc::new(ManualJobs::new());
    let mut h = harness(report(), &jobs);
    suggest(&mut h, &jobs);
    assert!(support::dialog_open(&h));
    h.state_mut().close_tab(0);
    run(&mut h, &jobs);
    assert!(h.state().views.is_empty());
    assert!(!support::dialog_open(&h));
}

/// A tagged page: A (level 1), B (2) with C and D (3) under it, then E (2).
fn nested() -> Vec<u8> {
    let mut objs: Vec<String> = vec![
        "<< /Type /Catalog /Pages 2 0 R /StructTreeRoot 4 0 R >>".into(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 400] >>".into(),
        "<< /Type /Page /Parent 2 0 R >>".into(),
        "<< /Type /StructTreeRoot /K [5 0 R 6 0 R 7 0 R 8 0 R 9 0 R] >>".into(),
    ];
    let headings = [(1, "A"), (2, "B"), (3, "C"), (3, "D"), (2, "E")];
    objs.extend(headings.iter().map(|(level, title)| format!("<< /S /H{level} /Pg 3 0 R /ActualText ({title}) >>")));
    pdf(&objs)
}

#[test]
fn unchecking_a_middle_level_moves_its_headings_up_under_the_one_above() {
    let jobs = Arc::new(ManualJobs::new());
    let mut h = harness(nested(), &jobs);
    suggest(&mut h, &jobs);
    press(&mut h, Key::Home);
    press(&mut h, Key::ArrowDown);
    press(&mut h, Key::Space);
    assert!(shows(&h, "4 of 5 checked"));
    h.get_by_role_and_label(Role::Button, "Add bookmarks").click();
    h.run_steps(3);
    let found: Vec<(String, usize)> = outline(&h).into_iter().map(|(title, _, depth)| (title, depth)).collect();
    assert_eq!(found, [("A".into(), 0), ("C".into(), 1), ("D".into(), 1), ("E".into(), 1)]);
}
