//! Action Wizard in the real shell (egui_kittest): run a built-in action on files, create an
//! action, and remember it.

use std::path::Path;
use std::sync::Arc;

use craft::host::{ManualJobs, Picked, ScriptedFiles};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_engine::Session;
use pdfcraft_engine::actions::{Action, Step};
use pdfcraft_ui_egui::PdfCraftApp;

use crate::support;
use crate::support::AppHarness as _;

/// An app over the scripted file service and manual jobs.
fn harness(files: &Arc<ScriptedFiles>, jobs: &Arc<ManualJobs>) -> Harness<'static, PdfCraftApp> {
    let host = support::host_with(jobs.clone(), files.clone());
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = support::test_app(host);
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app
        }
    });
    h.run_steps(2);
    h
}

/// Runs the queued job and lets the frame take its result.
fn finish(h: &mut Harness<'static, PdfCraftApp>, jobs: &ManualJobs) {
    h.run_steps(3);
    jobs.run_all();
    h.run_steps(3);
}

#[test]
fn run_and_create_actions() {
    let src = Session::new().create_from_text("t", "Draft report").unwrap();
    let picks = || [Picked::Paths(vec!["/in/r.pdf".into()]), Picked::Paths(vec!["/out".into()])];
    let files = Arc::new(ScriptedFiles::answering(picks().into_iter().chain(picks())).with_file("/in/r.pdf", src.to_vec()));
    let jobs = Arc::new(ManualJobs::new());
    let mut h = harness(&files, &jobs);
    assert!(h.execute("actions.distribution"));
    h.run_steps(2);
    h.get_by_role_and_label(Role::Dialog, "Action Wizard");
    // The chosen action's description lists its numbered steps, one per line.
    h.get_by_label_contains("1. Remove hidden information");
    h.get_by_label("Start").click();
    finish(&mut h, &jobs);
    assert_eq!(support::shown_notice(&h).as_deref(), Some("Prepare for Distribution: 1 file done"));
    assert!(files.file(Path::new("/out/r.pdf")).unwrap().starts_with(b"%PDF"));

    // A new action of our own, made with the controls.
    assert!(h.execute("actions.wizard"));
    h.run_steps(2);
    let name = h.get_by_role_and_label(Role::TextInput, "Action name");
    name.focus();
    name.type_text("Stamp drafts");
    h.run_steps(2);
    h.get_by_label("Create").click();
    h.run_steps(3);
    h.get_by_label("Step to add").click();
    h.run_steps(2);
    h.get_by_label("Add watermark").click();
    h.run_steps(2);
    h.get_by_label("Add Step").click();
    h.run_steps(2);
    let arg = h.get_by_role_and_label(Role::TextInput, "1. Add watermark");
    arg.focus();
    arg.type_text("DRAFT");
    h.run_steps(2);
    // Exiting overlays remain in the accessibility tree while hidden during their fade.
    h.get_by(|node| node.role() == Role::Button && !node.is_hidden() && node.label().as_deref() == Some("Save")).click();
    h.run_steps(3);
    assert_eq!(h.state().custom_actions.len(), 1);
    h.get_by_label("1. Add watermark: DRAFT");
    let saved = h.state().settings_snapshot();
    let mut fresh = crate::control::new_app();
    fresh.set_option(&egui::Context::default(), "language", "en").unwrap();
    fresh.apply_settings(&saved);
    assert_eq!(fresh.custom_actions, h.state().custom_actions);
    h.get_by_label("Start").click();
    finish(&mut h, &jobs);
    assert_eq!(support::shown_notice(&h).as_deref(), Some("Stamp drafts: 1 file done"));
}

#[test]
fn desktop_actions_preserve_duplicate_names_and_results_from_earlier_runs() {
    let three_pages = Session::new().create_blank(200.0, 300.0, 3).unwrap();
    let one_page = Session::new().create_blank(200.0, 300.0, 1).unwrap();
    let picks = || [Picked::Paths(vec!["/first/report.PDF".into(), "/second/report.PDF".into()]), Picked::Paths(vec!["/out".into()])];
    let files = Arc::new(
        ScriptedFiles::answering(picks().into_iter().chain(picks()))
            .with_file("/first/report.PDF", three_pages.to_vec())
            .with_file("/second/report.PDF", one_page.to_vec())
            // A previous output must survive too, not just the first file in this batch.
            .with_file("/out/report.PDF", one_page.to_vec()),
    );
    let jobs = Arc::new(ManualJobs::new());
    let mut h = harness(&files, &jobs);
    for (first, second) in [(2, 3), (4, 5)] {
        // Start closes the wizard: reopen it just as a user does for the next run.
        h.execute("actions.distribution");
        h.run_steps(2);
        h.get_by_label("Start").click();
        finish(&mut h, &jobs);
        assert_eq!(support::shown_notice(&h).as_deref(), Some("Prepare for Distribution: 2 files done"));
        for (number, pages) in [(first, 3), (second, 1)] {
            let bytes = files.file(Path::new(&format!("/out/report ({number}).PDF"))).unwrap();
            let mut reopened = Session::new();
            let id = reopened.open(format!("report ({number}).PDF"), None, Arc::new(bytes), None).unwrap();
            assert_eq!(reopened.get(id).unwrap().info.pages.len(), pages);
        }
    }
    assert!(files.file(Path::new("/out/report (6).PDF")).is_none());
    assert_eq!(files.file(Path::new("/out/report.PDF")).unwrap(), one_page.to_vec());
    assert_eq!(files.file(Path::new("/first/report.PDF")).unwrap(), three_pages.to_vec());
    assert_eq!(files.file(Path::new("/second/report.PDF")).unwrap(), one_page.to_vec());
}

#[test]
fn archive_documents_opens_the_wizard_on_its_action_and_writes_pdfa() {
    let src = Session::new().create_blank(200.0, 300.0, 1).unwrap();
    let picks = [Picked::Paths(vec!["/in/r.pdf".into()]), Picked::Paths(vec!["/out".into()])];
    let files = Arc::new(ScriptedFiles::answering(picks).with_file("/in/r.pdf", src.to_vec()));
    let jobs = Arc::new(ManualJobs::new());
    let mut h = harness(&files, &jobs);
    assert!(h.execute("actions.archive"));
    h.run_steps(2);
    h.get_by_label_contains("2. Save as PDF/A-2b");
    h.get_by_label("Start").click();
    finish(&mut h, &jobs);
    assert_eq!(support::shown_notice(&h).as_deref(), Some("Archive Documents: 1 file done"));
    let bytes = files.file(Path::new("/out/r.pdf")).unwrap();
    let mut reopened = Session::new();
    let id = reopened.open("r.pdf", None, Arc::new(bytes), None).unwrap();
    assert!(reopened.get(id).unwrap().pdfa_verify(pdfcraft_engine::pdfa::Level::A2b).unwrap().is_empty());
}

#[test]
fn the_wizard_duplicates_exports_and_imports_actions() {
    let picks = [Picked::Paths(vec!["/out/a.json".into()]), Picked::Paths(vec!["/out/a.json".into()])];
    let files = Arc::new(ScriptedFiles::answering(picks));
    let jobs = Arc::new(ManualJobs::new());
    let mut h = harness(&files, &jobs);

    // Duplicate a built-in action: the editor opens on a copy, which saves as one of our own.
    assert!(h.execute("actions.distribution"));
    h.run_steps(2);
    h.get_by_label("Duplicate").click();
    h.run_steps(3);
    h.get_by(|node| node.role() == Role::Button && !node.is_hidden() && node.label().as_deref() == Some("Save")).click();
    h.run_steps(3);
    let copy = h.state().custom_actions[0].clone();
    assert_eq!((copy.name.as_str(), copy.steps.len(), copy.builtin), ("Prepare for Distribution copy", 3, false));

    h.get_by_label("Export…").click();
    h.run_steps(3);
    assert!(files.file(Path::new("/out/a.json")).is_some());

    // Importing the same file adds it again under a free name.
    assert!(h.execute("actions.wizard"));
    h.run_steps(2);
    h.get_by_label("Import…").click();
    h.run_steps(3);
    let own = &h.state().custom_actions;
    assert_eq!(own.len(), 2);
    assert_eq!(own[1].name, "Prepare for Distribution copy 2");
    assert_eq!(own[1].steps, own[0].steps);
}

#[test]
fn importing_an_action_with_a_script_says_so() {
    let file = br#"[{"name":"Scripted","steps":[["run_javascript","var x = 1;"]]}]"#;
    let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec!["/in/s.json".into()])]).with_file("/in/s.json", file.to_vec()));
    let jobs = Arc::new(ManualJobs::new());
    let mut h = harness(&files, &jobs);
    assert!(h.execute("actions.wizard"));
    h.run_steps(2);
    h.get_by_label("Import…").click();
    h.run_steps(3);
    assert_eq!(h.state().custom_actions.len(), 1);
    assert!(support::shown_notice(&h).is_some_and(|n| n.contains("JavaScript step")), "{:?}", support::shown_notice(&h));
    // The wizard is modal over the notice, so its description of the action says it too.
    h.get_by_label_contains("Includes a JavaScript step");
}

#[test]
fn an_action_shows_its_instructions_and_asks_for_blank_arguments() {
    let src = Session::new().create_blank(200.0, 300.0, 1).unwrap();
    let picks = [Picked::Paths(vec!["/in/r.pdf".into()]), Picked::Paths(vec!["/out".into()])];
    let files = Arc::new(ScriptedFiles::answering(picks).with_file("/in/r.pdf", src.to_vec()));
    let jobs = Arc::new(ManualJobs::new());
    let mut h = harness(&files, &jobs);
    let steps = vec![Step::Instruction("Have the contract number ready.".into()), Step::SetTitle(String::new())];
    h.state_mut().custom_actions.push(Action { name: "Title it".into(), description: String::new(), steps, builtin: false });
    assert!(h.execute("actions.wizard"));
    h.run_steps(2);
    h.get_by_label("Title it").click();
    h.run_steps(2);
    h.get_by_label_contains("(asked when the action starts)");
    h.get_by_label("Start").click();
    h.run_steps(3);
    h.get_by_label_contains("Have the contract number ready.");
    let title = h.get_by_role_and_label(Role::TextInput, "2. Set document title");
    title.focus();
    title.type_text("Contract 7");
    h.run_steps(2);
    h.get_by_label("Continue").click();
    finish(&mut h, &jobs);
    assert_eq!(support::shown_notice(&h).as_deref(), Some("Title it: 1 file done"));
    let mut reopened = Session::new();
    let bytes = files.file(Path::new("/out/r.pdf")).unwrap();
    let id = reopened.open("r.pdf", None, Arc::new(bytes), None).unwrap();
    assert_eq!(reopened.get(id).unwrap().info.title.as_deref(), Some("Contract 7"));
}

/// Start on folder runs the action on every PDF directly in the folder picked, and on nothing
/// else there.
#[test]
fn start_on_folder_runs_every_pdf_in_the_folder() {
    let input = std::env::temp_dir().join(format!("pdfcraft-ui-action-folder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&input);
    std::fs::create_dir_all(input.join("sub")).unwrap();
    let src = Session::new().create_blank(200.0, 300.0, 1).unwrap();
    for name in ["a.pdf", "b.pdf", "notes.txt", "sub/deeper.pdf"] {
        std::fs::write(input.join(name), src.as_slice()).unwrap();
    }
    // The folder is read from disk; the files in it and the results go through the host.
    let picks = [Picked::Paths(vec![input.clone()]), Picked::Paths(vec!["/out".into()])];
    let files = Arc::new(ScriptedFiles::answering(picks).with_file(input.join("a.pdf"), src.to_vec()).with_file(input.join("b.pdf"), src.to_vec()));
    let jobs = Arc::new(ManualJobs::new());
    let mut h = harness(&files, &jobs);
    assert!(h.execute("actions.distribution"));
    h.run_steps(2);
    h.get_by_label("Start on folder…").click();
    finish(&mut h, &jobs);
    assert_eq!(support::shown_notice(&h).as_deref(), Some("Prepare for Distribution: 2 files done"));
    assert!(files.file(Path::new("/out/a.pdf")).is_some() && files.file(Path::new("/out/b.pdf")).is_some());
    assert!(files.file(Path::new("/out/deeper.pdf")).is_none(), "sub-folders are not taken");
    let _ = std::fs::remove_dir_all(&input);
}
