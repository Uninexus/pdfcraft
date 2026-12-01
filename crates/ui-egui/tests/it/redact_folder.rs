//! Redact ▸ Redact files in a folder in the real shell: the dialog, the two folder picks, the
//! redacted copies and the report that names what was not redacted.

use std::sync::Arc;

use crate::support::{AppHarness as _, fixtures, shown_notice};
use craft::host::{ManualJobs, Picked, ScriptedFiles};
use craft::ui::dialog::dialog_id;
use craft::ui::patterns::form_dialogs::{FieldValue, HostedParamDialog};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

#[test]
fn a_folder_is_redacted_into_copies_and_the_report_names_what_was_not() {
    let root = std::env::temp_dir().join(format!("pdfcraft-ui-redact-folder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (input, output) = (root.join("in"), root.join("out"));
    std::fs::create_dir_all(&input).unwrap();
    std::fs::write(input.join("a.pdf"), fixtures::pdf_pages(2)).unwrap();
    std::fs::write(input.join("bad.pdf"), b"not a PDF").unwrap();
    // The engine reads and writes the disk; only the folder picker is scripted.
    let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec![input.clone()]), Picked::Paths(vec![output.clone()])]));
    let jobs = Arc::new(ManualJobs::new());
    let app = crate::support::test_app(crate::support::host_with(jobs.clone(), files));
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = app;
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app
    });
    h.run_steps(4);
    assert!(h.execute("redact.folder"), "needs no open document");
    h.run_steps(3);
    let dialog = h.state_mut().dialogs.get_mut_by_id::<HostedParamDialog>(dialog_id("redact.folder")).expect("the dialog is open");
    dialog.set_field("words", FieldValue::Text("quick".into()));
    dialog.set_field("hidden", FieldValue::Bool(true));
    dialog.set_field("overlay", FieldValue::Text("(b)(6)".into()));
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Choose folders").click();
    for _ in 0..4 {
        h.run_steps(3);
        jobs.run_all();
    }
    h.run_steps(4);
    assert!(output.join("a_Redacted.pdf").is_file(), "{:?}", shown_notice(&h));
    let copy = std::fs::read(output.join("a_Redacted.pdf")).unwrap();
    let mut session = pdfcraft_engine::Session::new();
    let id = session.open("copy.pdf", None, Arc::new(copy), None).unwrap();
    let said = pdfcraft_engine::export::Exporter::new(session.get(id).unwrap()).text_of(&[0]).unwrap();
    assert!(said.contains("(b)(6)"), "the dialog's overlay text is on the copy: {said:?}");
    assert!(!output.join("bad_Redacted.pdf").exists());
    let report = std::fs::read_to_string(output.join("redaction-report.txt")).unwrap();
    assert!(report.contains("NOT REDACTED") && report.contains("bad.pdf") && report.contains("a.pdf"), "{report}");
    assert!(report.find("bad.pdf") < report.find("a.pdf: "), "what needs a look comes first: {report}");
    assert!(report.starts_with("Hidden information was removed"), "the report says the copies lost more than the words: {report}");
    let said = shown_notice(&h).unwrap_or_default();
    assert!(said.contains("Redacted 1 file(s)") && said.contains("Not redacted: 1"), "{said}");
    let _ = std::fs::remove_dir_all(&root);
}

/// The dialog takes a regular expression, and keeps Choose folders off while it can't be used.
#[test]
fn the_dialog_takes_a_regular_expression() {
    let jobs = Arc::new(ManualJobs::new());
    let files = Arc::new(ScriptedFiles::answering([]));
    let app = crate::support::test_app(crate::support::host_with(jobs, files));
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = app;
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app
    });
    h.run_steps(4);
    assert!(h.execute("redact.folder"));
    h.run_steps(3);
    let set = |h: &mut Harness<'_, pdfcraft_ui_egui::PdfCraftApp>, name: &str, value: &str| {
        let dialog = h.state_mut().dialogs.get_mut_by_id::<HostedParamDialog>(dialog_id("redact.folder")).expect("open");
        dialog.set_field(name, FieldValue::Text(value.into()));
        h.run_steps(3);
    };
    set(&mut h, "mode", "regex");
    set(&mut h, "regex", "(");
    assert!(h.get_by_role_and_label(Role::Button, "Choose folders").accesskit_node().is_disabled());
    h.get_by_label_contains("invalid or too complex regex");
    set(&mut h, "regex", r"CV-\d+");
    assert!(!h.get_by_role_and_label(Role::Button, "Choose folders").accesskit_node().is_disabled());
}

/// A word list over the limits keeps Choose folders off and says why, so no folder is redacted
/// with a shortened list.
#[test]
fn the_dialog_refuses_a_word_list_over_the_limits() {
    let jobs = Arc::new(ManualJobs::new());
    let files = Arc::new(ScriptedFiles::answering([]));
    let app = crate::support::test_app(crate::support::host_with(jobs, files));
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = app;
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app
    });
    h.run_steps(4);
    assert!(h.execute("redact.folder"));
    h.run_steps(3);
    let many: String = (0..1001).map(|i| format!("w{i}\n")).collect();
    for (list, reason) in [(many, "The list has 1001 different words"), (format!("Ada\n{}", "x".repeat(257)), "on line 2, with 257 characters")] {
        let dialog = h.state_mut().dialogs.get_mut_by_id::<HostedParamDialog>(dialog_id("redact.folder")).expect("open");
        dialog.set_field("words", FieldValue::Text(list));
        h.run_steps(3);
        assert!(h.get_by_role_and_label(Role::Button, "Choose folders").accesskit_node().is_disabled(), "{reason}");
        h.get_by_label_contains(reason);
    }
}

/// A long paste reaches the folder dialog whole, so it is refused or searched for as written,
/// never a first part of it over a whole folder.
#[test]
fn the_dialog_never_takes_part_of_a_long_paste() {
    let jobs = Arc::new(ManualJobs::new());
    let files = Arc::new(ScriptedFiles::answering([]));
    let app = crate::support::test_app(crate::support::host_with(jobs, files));
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = app;
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app
    });
    h.run_steps(4);
    assert!(h.execute("redact.folder"));
    h.run_steps(3);
    let paste = |h: &mut Harness<'static, pdfcraft_ui_egui::PdfCraftApp>, role: Role, name: &str, key: &str, text: &str| {
        h.get_by_role_and_label(role, name).click();
        h.run_steps(3);
        h.event(egui::Event::Paste(text.to_owned()));
        h.run_steps(3);
        let dialog = h.state_mut().dialogs.get_mut_by_id::<HostedParamDialog>(dialog_id("redact.folder")).expect("open");
        assert_eq!(dialog.fields().text(key).map(str::len), Some(text.len()), "the {key} box holds the whole paste");
    };
    let list: String = (0..1500)
        .map(|i| {
            format!(
                "word{i}
"
            )
        })
        .collect();
    paste(&mut h, Role::MultilineTextInput, "Words or phrases, one per line", "words", &list);
    h.get_by_label_contains("The list has 1500 different words");
    let dialog = h.state_mut().dialogs.get_mut_by_id::<HostedParamDialog>(dialog_id("redact.folder")).expect("open");
    dialog.set_field("mode", FieldValue::Text("regex".into()));
    h.run_steps(3);
    // Cut at 1,024 characters this would be accepted, and miss "Ada" in every file.
    let expression = format!("beta{}|Ada", "|x".repeat(600));
    paste(&mut h, Role::TextInput, "Regular expression", "regex", &expression);
    assert!(h.get_by_role_and_label(Role::Button, "Choose folders").accesskit_node().is_disabled());
    h.get_by_label_contains("at most 1024 are allowed");
}

/// A folder run can leave the last digits of each match readable; a file where that leaves every
/// match readable gets no copy, and the notice and the report say so.
#[test]
fn the_dialog_keeps_the_last_characters_of_a_match_readable() {
    let root = std::env::temp_dir().join(format!("pdfcraft-ui-redact-folder-keep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (input, output) = (root.join("in"), root.join("out"));
    std::fs::create_dir_all(&input).unwrap();
    let made = pdfcraft_engine::Session::new();
    for (name, text) in [("a.pdf", "SSN 123-45-6789 on file"), ("short.pdf", "code 98-76 here")] {
        std::fs::write(input.join(name), made.create_from_text("t", text).unwrap().as_slice()).unwrap();
    }
    let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec![input.clone()]), Picked::Paths(vec![output.clone()])]));
    let jobs = Arc::new(ManualJobs::new());
    let app = crate::support::test_app(crate::support::host_with(jobs.clone(), files));
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = app;
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app
    });
    h.run_steps(4);
    assert!(h.execute("redact.folder"));
    h.run_steps(3);
    // The field is there, named, and off while words are searched for.
    assert!(h.query_all_by_label_contains("Keep last characters readable").any(|n| n.accesskit_node().is_disabled()));
    let dialog = h.state_mut().dialogs.get_mut_by_id::<HostedParamDialog>(dialog_id("redact.folder")).expect("the dialog is open");
    dialog.set_field("mode", FieldValue::Text("regex".into()));
    dialog.set_field("regex", FieldValue::Text(r"\d[\d-]+\d".into()));
    dialog.set_field("keep_last", FieldValue::Int(4));
    h.run_steps(3);
    assert!(!h.query_all_by_label_contains("Keep last characters readable").any(|n| n.accesskit_node().is_disabled()));
    h.get_by_label_contains("is redacted whole");
    h.get_by_role_and_label(Role::Button, "Choose folders").click();
    for _ in 0..4 {
        h.run_steps(3);
        jobs.run_all();
    }
    h.run_steps(4);
    let copy = std::fs::read(output.join("a_Redacted.pdf")).unwrap_or_else(|e| panic!("{e}: {:?}", shown_notice(&h)));
    let mut session = pdfcraft_engine::Session::new();
    let id = session.open("copy.pdf", None, Arc::new(copy), None).unwrap();
    let said = pdfcraft_engine::export::Exporter::new(session.get(id).unwrap()).text_of(&[0]).unwrap();
    assert!(said.contains("6789") && !said.contains("123"), "{said}");
    assert!(!output.join("short_Redacted.pdf").exists());
    let report = std::fs::read_to_string(output.join("redaction-report.txt")).unwrap();
    let short = report.lines().find(|l| l.contains("short.pdf")).unwrap_or_default();
    assert!(short.contains("NOT REDACTED") && short.contains("no copy"), "{report}");
    let said = shown_notice(&h).unwrap_or_default();
    assert!(said.contains("Redacted 1 file(s)") && said.contains("as short as what is kept: 1"), "{said}");
    let _ = std::fs::remove_dir_all(&root);
}

/// The dialog, with everything it can show at once, keeps its buttons inside the smallest window.
#[test]
fn the_dialog_fits_the_smallest_window() {
    let jobs = Arc::new(ManualJobs::new());
    let files = Arc::new(ScriptedFiles::answering([]));
    let app = crate::support::test_app(crate::support::host_with(jobs, files));
    let size = egui::Vec2::from(pdfcraft_ui_egui::MIN_WINDOW_SIZE);
    let mut h = Harness::builder().with_size(size).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = app;
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app
    });
    h.run_steps(4);
    assert!(h.execute("redact.folder"));
    h.run_steps(3);
    let dialog = h.state_mut().dialogs.get_mut_by_id::<HostedParamDialog>(dialog_id("redact.folder")).expect("open");
    dialog.set_field("mode", FieldValue::Text("pattern".into()));
    dialog.set_field("keep_last", FieldValue::Int(4));
    dialog.set_field("overlay_source", FieldValue::Text("code".into()));
    h.run_steps(5);
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
    for button in ["Choose folders", "Cancel"] {
        let rect = h.get_by_role_and_label(Role::Button, button).rect();
        assert!(window.contains_rect(rect), "{button}: {rect:?}");
    }
}

/// Codes ticked in a built-in set become the text over each redaction, in the set's order;
/// asking for codes and ticking none keeps Choose folders off.
#[test]
fn ticked_redaction_codes_become_the_overlay_text_of_the_copies() {
    let root = std::env::temp_dir().join(format!("pdfcraft-ui-redact-folder-codes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (input, output) = (root.join("in"), root.join("out"));
    std::fs::create_dir_all(&input).unwrap();
    std::fs::write(input.join("a.pdf"), fixtures::pdf_pages(1)).unwrap();
    let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec![input.clone()]), Picked::Paths(vec![output.clone()])]));
    let jobs = Arc::new(ManualJobs::new());
    let app = crate::support::test_app(crate::support::host_with(jobs.clone(), files));
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1400.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = app;
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app
    });
    h.run_steps(4);
    assert!(h.execute("redact.folder"));
    h.run_steps(3);
    let dialog = h.state_mut().dialogs.get_mut_by_id::<HostedParamDialog>(dialog_id("redact.folder")).expect("the dialog is open");
    dialog.set_field("words", FieldValue::Text("quick".into()));
    // Typed first, then codes asked for instead: the typed text is not used.
    dialog.set_field("overlay", FieldValue::Text("typed".into()));
    dialog.set_field("overlay_source", FieldValue::Text("code".into()));
    h.run_steps(3);
    assert!(h.get_by_role_and_label(Role::Button, "Choose folders").accesskit_node().is_disabled());
    h.get_by_label_contains("Tick at least one redaction code");
    for code in ["(b)(7)(C)", "(b)(6)"] {
        h.get_by_label(code).scroll_to_me();
        h.run_steps(3);
        h.get_by_label(code).click();
        h.run_steps(3);
    }
    h.get_by_role_and_label(Role::Button, "Choose folders").click();
    for _ in 0..4 {
        h.run_steps(3);
        jobs.run_all();
    }
    h.run_steps(4);
    let copy = std::fs::read(output.join("a_Redacted.pdf")).unwrap_or_else(|e| panic!("{e}: {:?}", shown_notice(&h)));
    let mut session = pdfcraft_engine::Session::new();
    let id = session.open("copy.pdf", None, Arc::new(copy), None).unwrap();
    let said = pdfcraft_engine::export::Exporter::new(session.get(id).unwrap()).text_of(&[0]).unwrap();
    assert!(said.contains("(b)(6), (b)(7)(C)") && !said.contains("typed"), "{said}");
    let _ = std::fs::remove_dir_all(&root);
}

/// An inline image partly under a match goes whole from the copy: the notice and the report say so.
#[test]
fn a_copy_that_lost_a_picture_whole_is_said() {
    let root = std::env::temp_dir().join(format!("pdfcraft-ui-redact-folder-picture-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (input, output) = (root.join("in"), root.join("out"));
    std::fs::create_dir_all(&input).unwrap();
    // Typed text over an inline image across the page. No xref: the reader rebuilds it.
    let content = "q 300 0 0 300 0 0 cm BI /W 1 /H 1 /CS /G /BPC 8 ID A EI Q BT /F1 14 Tf 40 160 Td (Zebedee) Tj ET";
    let pdf = format!(
        "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n\
         3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 400] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>\nendobj\n\
         4 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n\
         5 0 obj\n<< /Length {} >>\nstream\n{content}\nendstream\nendobj\ntrailer\n<< /Size 6 /Root 1 0 R >>\n%%EOF\n",
        content.len()
    );
    std::fs::write(input.join("a.pdf"), pdf).unwrap();
    let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec![input.clone()]), Picked::Paths(vec![output.clone()])]));
    let jobs = Arc::new(ManualJobs::new());
    let app = crate::support::test_app(crate::support::host_with(jobs.clone(), files));
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = app;
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app
    });
    h.run_steps(4);
    assert!(h.execute("redact.folder"));
    h.run_steps(3);
    let dialog = h.state_mut().dialogs.get_mut_by_id::<HostedParamDialog>(dialog_id("redact.folder")).expect("the dialog is open");
    dialog.set_field("words", FieldValue::Text("Zebedee".into()));
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Choose folders").click();
    for _ in 0..4 {
        h.run_steps(3);
        jobs.run_all();
    }
    h.run_steps(4);
    let report = std::fs::read_to_string(output.join("redaction-report.txt")).unwrap_or_else(|e| panic!("{e}: {:?}", shown_notice(&h)));
    assert!(report.contains("page 1 was removed whole"), "{report}");
    let said = shown_notice(&h).unwrap_or_default();
    assert!(said.contains("picture removed whole"), "{said}");
    let _ = std::fs::remove_dir_all(&root);
}
