//! A single-line box keeps 1,024 characters unless told otherwise and drops the rest of a paste.
//! Where the rest matters (a page range, a password, text written into the file) each box holds
//! the whole of it; these paste past that length and check what comes out.

use std::sync::Arc;

use craft::host::{ManualJobs, Picked, ScriptedFiles};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_engine::actions::{Action, Step};
use pdfcraft_engine::{Edit, Session};
use pdfcraft_ui_egui::{PdfCraftApp, SignStep};

use crate::support;
use crate::support::AppHarness as _;

/// An app showing a document of `pages` pages.
fn harness(pages: usize) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1000.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "pages.pdf", None, support::fixtures::pdf_pages(pages)).expect("opens");
            app
        }
    });
    h.run_steps(6);
    h
}

/// Replaces what the text box called `label` holds with `text`, as a paste does.
fn paste(h: &mut Harness<'static, PdfCraftApp>, label: &str, text: &str) {
    // A box that holds several lines is a multiline input, any other a single-line one.
    let role = if h.query_by_role_and_label(Role::MultilineTextInput, label).is_some() { Role::MultilineTextInput } else { Role::TextInput };
    h.get_by_role_and_label(role, label).scroll_to_me();
    h.run_steps(2);
    h.get_by_role_and_label(role, label).focus();
    h.run_steps(2);
    paste_here(h, text);
}

/// As [`paste`], for a masked box.
fn paste_masked(h: &mut Harness<'static, PdfCraftApp>, label: &str, text: &str) {
    h.get_by_role_and_label(Role::PasswordInput, label).focus();
    h.run_steps(2);
    paste_here(h, text);
}

/// Replaces what the focused box holds with `text`.
fn paste_here(h: &mut Harness<'static, PdfCraftApp>, text: &str) {
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.event(egui::Event::Paste(text.to_owned()));
    h.run_steps(3);
}

fn ok(h: &mut Harness<'static, PdfCraftApp>) {
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(4);
}

/// Text of some 1,800 characters that ends in a word of its own.
fn long_text(word: &str) -> String {
    format!("{}{word} END", "word ".repeat(360))
}

/// A list of pages well past 1,024 characters whose last entry is `last`: cut short it takes only page 1.
fn long_range(last: &str) -> String {
    format!("{}{last}", "1,".repeat(700))
}

fn page_texts(h: &Harness<'static, PdfCraftApp>, view: usize) -> usize {
    let app = h.state();
    app.session.get(app.views[view].id).unwrap().info.pages.len()
}

#[test]
fn print_takes_the_whole_page_range() {
    let mut h = harness(3);
    assert!(h.execute("print.dialog"));
    h.run_steps(6);
    let range = long_range("3");
    h.get_by_role_and_label(Role::RadioButton, "Pages").click();
    h.run_steps(4);
    paste(&mut h, "Pages", &range);
    assert_eq!(h.state().print_draft.range, range);
}

#[test]
fn combine_takes_the_whole_page_range() {
    let mut h = harness(1);
    h.set_option("combine-view", "list").unwrap();
    h.execute("page.combine");
    let ctx = h.ctx.clone();
    h.state_mut().use_files(&ctx, pdfcraft_ui_egui::FilePurpose::Combine, vec![("extra.pdf".into(), support::fixtures::pdf_pages(3))]);
    h.run_steps(4);
    let range = long_range("3");
    let row = h.state().combine_draft.iter().position(|f| f.name == "extra.pdf").expect("listed");
    h.get_all_by_role_and_label(Role::TextInput, "Pages").nth(row).expect("the file's Pages box").click();
    h.run_steps(2);
    paste_here(&mut h, &range);
    assert_eq!(h.state().combine_draft[row].range, range);
}

#[test]
fn extract_takes_every_page_of_a_long_range() {
    let mut h = harness(3);
    assert!(h.execute("page.extract"));
    h.run_steps(4);
    paste(&mut h, "Pages", &long_range("3"));
    h.get_by_label("2 pages selected.");
}

#[test]
fn inserting_a_long_page_range_inserts_every_page_of_it() {
    let mut h = harness(1);
    let ctx = h.ctx.clone();
    h.state_mut().use_files(&ctx, pdfcraft_ui_egui::FilePurpose::InsertPageRange, vec![("extra.pdf".into(), support::fixtures::pdf_pages(3))]);
    h.run_steps(4);
    paste(&mut h, "Pages (such as 1-3, 6; empty for all)", &long_range("3"));
    ok(&mut h);
    assert_eq!(page_texts(&h, 0), 3, "pages 1 and 3 went in");
}

#[test]
fn document_properties_keep_long_pastes_whole() {
    let mut h = harness(1);
    h.set_option("dialog", "properties").unwrap();
    h.run_steps(4);
    for label in ["Title", "Author", "Subject", "Keywords"] {
        paste(&mut h, label, &long_text(label));
    }
    ok(&mut h);
    let doc = h.state().session.get(h.state().views[0].id).unwrap();
    for key in ["Title", "Author", "Subject", "Keywords"] {
        assert_eq!(doc.info_value(key), Some(long_text(key)), "{key}");
    }
}

#[test]
fn custom_properties_and_advanced_rows_keep_long_pastes_whole() {
    let mut h = harness(1);
    h.set_option("dialog", "custom").unwrap();
    h.run_steps(4);
    paste(&mut h, "Name:", "Matter");
    let value = long_text("Matter");
    paste(&mut h, "Value:", &value);
    h.get_by_role_and_label(Role::Button, "Add").click();
    h.run_steps(3);
    h.set_option("dialog", "advanced").unwrap();
    h.run_steps(4);
    let base = format!("https://example.org/{}/", "a".repeat(1500));
    paste(&mut h, "Base URL", &base);
    // 150 ranges, every one of them page 1, written out long.
    let ranges = vec!["000001-000001"; 150].join(",");
    paste(&mut h, "Page ranges to print", &ranges);
    ok(&mut h);
    let doc = h.state().session.get(h.state().views[0].id).unwrap();
    assert_eq!(doc.custom_info().into_iter().find(|(k, _)| k == "Matter").map(|(_, v)| v), Some(value));
    assert_eq!(doc.base_url().0, Some(base));
    assert_eq!(doc.print_presets().0.page_ranges.len(), 150);
}

#[test]
fn comment_author_and_subject_are_kept_whole() {
    let mut h = harness(1);
    let ctx = h.ctx.clone();
    let mark = h.state().redact_prefs.mark(0, vec![pdfcraft_engine::rect_quad([10.0, 10.0, 90.0, 40.0])], "T");
    assert!(h.state_mut().apply_edit(&ctx, mark));
    h.run_steps(3);
    h.state_mut().open_comment_props(&ctx, 0, 0);
    h.run_steps(3);
    h.get_by_label("General").click();
    h.run_steps(3);
    paste(&mut h, "Author", &long_text("author"));
    paste(&mut h, "Subject", &long_text("subject"));
    ok(&mut h);
    let doc = h.state().session.get(h.state().views[0].id).unwrap();
    let p = doc.comment_props(0, 0).unwrap();
    assert_eq!((p.author, p.subject), (long_text("author"), long_text("subject")));
}

#[test]
fn an_attachment_description_is_kept_whole() {
    let mut h = harness(1);
    let ctx = h.ctx.clone();
    let add = Edit::AddAttachment { name: "notes.txt".into(), bytes: b"hello".to_vec(), description: None, mime: None };
    assert!(h.state_mut().apply_edit(&ctx, add));
    h.set_option("panel", "attachments").unwrap();
    h.run_steps(6);
    h.get_by_label_contains("notes.txt").click_secondary();
    h.run_steps(3);
    h.get_by_role(Role::Menu).get_by_label("Edit description").click();
    h.run_steps(3);
    let text = long_text("attachment");
    paste(&mut h, "Description", &text);
    ok(&mut h);
    let doc = h.state().session.get(h.state().views[0].id).unwrap();
    assert_eq!(doc.info.attachments[0].description.as_deref(), Some(text.as_str()));
}

#[test]
fn an_associated_files_description_is_kept_whole() {
    let dir = std::env::temp_dir().join(format!("pdfcraft-long-af-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("orders.csv");
    std::fs::write(&path, b"id\n1\n").unwrap();
    let files = Arc::new(ScriptedFiles::answering([Picked::Paths(vec![path])]));
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_step_dt(1.0 / 60.0).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::app_with_files(files);
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "pages.pdf", None, support::fixtures::pdf_pages(1)).expect("opens");
            app.set_option(&egui::Context::default(), "panel", "attachments").unwrap();
            app
        }
    });
    h.run_steps(6);
    assert!(h.execute("attachment.associate"));
    h.run_steps(6);
    let text = long_text("associated");
    paste(&mut h, "Description", &text);
    ok(&mut h);
    let doc = h.state().session.get(h.state().views[0].id).unwrap();
    assert_eq!(doc.associated_files()[0].description.as_deref(), Some(text.as_str()));
}

/// The redaction overlay is kept whole, both as typed and when the settings are read back.
#[test]
fn redaction_overlay_text_is_kept_whole() {
    let mut h = harness(1);
    assert!(h.execute("redact.properties"));
    h.run_steps(4);
    h.get_by_label("Use overlay text").scroll_to_me();
    h.run_steps(3);
    h.get_by_label("Use overlay text").click();
    h.run_steps(2);
    let text = long_text("overlay");
    paste(&mut h, "Custom text", &text);
    h.get_by_label("Make properties default").click();
    h.run_steps(2);
    ok(&mut h);
    assert_eq!(h.state().redact_prefs.overlay, text);
    let saved = h.state().settings_snapshot();
    let mut fresh = crate::control::new_app();
    fresh.apply_settings(&saved);
    assert_eq!(fresh.redact_prefs.overlay, text);
}

/// A password cut at 1,024 characters would lock the saved ID against its owner.
#[test]
fn sign_boxes_keep_long_pastes_whole() {
    let mut h = harness(1);
    assert!(h.execute("sign.digital"));
    h.run_steps(2);
    let rect = h.state().views[0].page_screen_rect(0).expect("page 1 on screen");
    let (a, b) = (rect.min + rect.size() * 0.2, rect.min + rect.size() * 0.5);
    h.hover_at(a);
    h.run_steps(1);
    h.drag_at(a);
    h.run_steps(1);
    h.hover_at(b);
    h.run_steps(1);
    h.drop_at(b);
    h.run_steps(4);
    assert_eq!(h.state().sign_draft.as_ref().map(|d| d.step), Some(SignStep::Configure));
    h.state_mut().sign_draft.as_mut().unwrap().new_id.create = true;
    h.run_steps(3);
    let text = long_text("id");
    for label in ["Name", "Organizational Unit", "Organization Name", "Email Address"] {
        paste(&mut h, label, &text);
    }
    paste_masked(&mut h, "Password", &text);
    paste_masked(&mut h, "Confirm Password", &text);
    let new_id = &h.state().sign_draft.as_ref().unwrap().new_id;
    for (what, value) in [
        ("name", &new_id.name),
        ("unit", &new_id.unit),
        ("organization", &new_id.organization),
        ("email", &new_id.email),
        ("password", &new_id.password),
        ("confirm", &new_id.confirm),
    ] {
        assert_eq!(value, &text, "{what}");
    }
    h.state_mut().sign_draft.as_mut().unwrap().new_id.create = false;
    h.run_steps(3);
    paste(&mut h, "File (.p12, .pfx)", &text);
    paste_masked(&mut h, "Password", &text);
    let new_id = &h.state().sign_draft.as_ref().unwrap().new_id;
    assert_eq!((&new_id.file, &new_id.file_password), (&text, &text));

    // Sign as: reason, location and the chosen ID's password.
    h.state_mut().digital_ids.push(pdfcraft_ui_egui::DigitalIdEntry {
        name: "Grace Hopper".into(),
        sign_name: "Grace Hopper".into(),
        path: "/nowhere/grace.p12".into(),
        subject: "CN=Grace Hopper".into(),
        issuer: String::new(),
        email: String::new(),
        expires: String::new(),
        unusable: None,
    });
    let draft = h.state_mut().sign_draft.as_mut().unwrap();
    draft.selected = Some(0);
    draft.step = SignStep::SignAs;
    h.run_steps(4);
    paste(&mut h, "Reason", &text);
    paste(&mut h, "Location", &text);
    h.get_by_role_and_label(Role::PasswordInput, "Digital ID password").scroll_to_me();
    h.run_steps(2);
    paste_masked(&mut h, "Digital ID password", &text);
    let draft = h.state().sign_draft.as_ref().unwrap();
    assert_eq!((&draft.reason, &draft.location, &draft.password), (&text, &text, &text));
}

#[test]
fn an_actions_asked_value_and_its_editor_keep_long_pastes_whole() {
    let src = Session::new().create_blank(200.0, 300.0, 1).unwrap();
    let picks = [Picked::Paths(vec!["/in/r.pdf".into()]), Picked::Paths(vec!["/out".into()])];
    let files = Arc::new(ScriptedFiles::answering(picks).with_file("/in/r.pdf", src.to_vec()));
    let jobs = Arc::new(ManualJobs::new());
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
    let steps = vec![Step::SetTitle(String::new())];
    h.state_mut().custom_actions.push(Action { name: "Title it".into(), description: String::new(), steps, builtin: false });
    assert!(h.execute("actions.wizard"));
    h.run_steps(2);
    h.get_by_label("Title it").click();
    h.run_steps(2);
    h.get_by_label("Start").click();
    h.run_steps(3);
    let title = long_text("title");
    paste(&mut h, "1. Set document title", &title);
    h.get_by_label("Continue").click();
    h.run_steps(3);
    jobs.run_all();
    h.run_steps(3);
    let mut reopened = Session::new();
    let bytes = files.file(std::path::Path::new("/out/r.pdf")).unwrap();
    let id = reopened.open("r.pdf", None, Arc::new(bytes), None).unwrap();
    assert_eq!(reopened.get(id).unwrap().info.title.as_deref(), Some(title.as_str()));

    // The editor: the description and a step's own value.
    assert!(h.execute("actions.wizard"));
    h.run_steps(3);
    h.get_by_label("Title it").click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Edit").click();
    h.run_steps(3);
    let description = long_text("description");
    paste(&mut h, "Description:", &description);
    paste(&mut h, "1. Set document title", &title);
    h.get_by(|node| node.role() == Role::Button && !node.is_hidden() && node.label().as_deref() == Some("Save")).click();
    h.run_steps(3);
    let saved = &h.state().custom_actions[0];
    assert_eq!(saved.description, description);
    assert_eq!(saved.steps, [Step::SetTitle(title)]);
}

#[test]
fn the_advanced_search_box_keeps_a_long_paste_whole() {
    let mut h = harness(1);
    assert!(h.execute("edit.advanced_search"));
    h.run_steps(4);
    let query = long_text("query");
    paste(&mut h, "Search", &query);
    assert_eq!(h.state().views[0].find.as_ref().unwrap().query, query);
}

#[test]
fn a_tag_title_is_kept_whole() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "figures.pdf", None, crate::accessibility::FIGURES.to_vec()).unwrap();
            app
        }
    });
    h.run_steps(4);
    assert!(h.execute("a11y.tags"));
    h.run_steps(2);
    h.get_by_label("Figure · 7").click();
    h.run_steps(3);
    let title = long_text("tag");
    paste(&mut h, "Title", &title);
    h.get_by_label("Save tag properties").click();
    h.run_steps(3);
    let doc = h.state().session.get(h.state().views[0].id).unwrap();
    assert_eq!(doc.tags()[1].title.as_deref(), Some(title.as_str()));
}

// The next three boxes are craft-libs widgets, with no limit to set from here.

#[test]
fn the_find_bar_searches_for_the_whole_of_a_long_paste() {
    let mut h = harness(1);
    assert!(h.execute("edit.find"));
    h.run_steps(4);
    let query = long_text("query");
    paste(&mut h, "Find text", &query);
    let find = h.state().views[0].find.as_ref().unwrap();
    assert_eq!((&find.query, &find.case_query), (&query, &query));
}

#[test]
fn replace_with_writes_the_whole_of_a_long_paste() {
    let mut h = harness(1);
    assert!(h.execute("edit.replace"));
    h.run_steps(4);
    paste(&mut h, "Find text", "fox");
    // The page's text loads in the background before its match is listed.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while h.state().views[0].find.as_ref().is_none_or(|f| f.matches.is_empty()) {
        assert!(std::time::Instant::now() < deadline, "no match for fox");
        h.run_steps(1);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let with = long_text("replacement");
    paste(&mut h, "Replace with:", &with);
    // The row may settle over a few frames once the status text changes its width.
    h.run_steps(8);
    h.get_by_label("Replace All").click();
    h.run_steps(4);
    let doc = h.state().session.get(h.state().views[0].id).unwrap();
    // The paragraph wraps the new text over many lines.
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let written = words(&doc.text_blocks(0).into_iter().map(|b| b.text).collect::<Vec<_>>().join(" "));
    assert!(written.contains(&words(&with)), "{} characters written of {}", written.len(), with.len());
}

#[test]
fn renaming_a_bookmark_keeps_a_long_title_whole() {
    let mut h = harness(1);
    h.set_option("panel", "bookmarks").unwrap();
    h.run_steps(4);
    let title = |h: &Harness<'static, PdfCraftApp>| h.state().session.get(h.state().views[0].id).unwrap().info.outline[0].title.clone();
    // A new bookmark opens its rename box.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::B);
    h.run_steps(3);
    let long = long_text("bookmark");
    paste_here(&mut h, &long);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(title(&h), long);
    // Renaming it again and typing at its end keeps what was there.
    h.get_by_label(&long).click_secondary();
    h.run_steps(3);
    h.get_by_label("Rename").click();
    h.run_steps(3);
    h.key_press(egui::Key::End);
    h.run_steps(1);
    h.event(egui::Event::Text("!".to_owned()));
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert_eq!(title(&h), format!("{long}!"));
}
