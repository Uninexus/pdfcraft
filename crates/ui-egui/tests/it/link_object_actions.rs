//! Link Properties' article, menu item and file actions: chosen in the dialog, one undo step each,
//! read back when the dialog opens again, and offered only for a link that exists. The file to
//! open can also be chosen with Browse….

use crate::support::AppHarness as _;
use std::path::PathBuf;
use std::sync::Arc;

use craft::host::{AppInfo, Host, Picked, ScriptedFiles, Wake};
use craft::platform::clipboard::{Clipboard, EventClipboard};
use craft::platform::open::FileIntake;
use craft::platform::watch::FileWatch;
use egui::Pos2;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable};
use pdfcraft_engine::LinkAction;
use pdfcraft_ui_egui::{AppServices, PdfCraftApp};

/// Two threads (the first has two beads, the second one) and a page with a web link in its lower
/// left corner (object 9, `/Rect [10 10 50 50]`) on a 200 pt square page.
fn linked_pdf() -> Vec<u8> {
    linked_pdf_with("/A << /S /URI /URI (http://x.test) >>")
}

/// [`linked_pdf`] with this entry as the link's action.
fn linked_pdf_with(action: &str) -> Vec<u8> {
    pdf_with(action, false)
}

/// [`linked_pdf`] with this entry as the link's action and one file, `inner.pdf`, attached to the document.
fn attached_pdf(action: &str) -> Vec<u8> {
    pdf_with(action, true)
}

fn pdf_with(action: &str, attached: bool) -> Vec<u8> {
    let catalog = if attached {
        "<< /Type /Catalog /Pages 2 0 R /Threads [4 0 R 5 0 R] /Names << /EmbeddedFiles 10 0 R >> >>"
    } else {
        "<< /Type /Catalog /Pages 2 0 R /Threads [4 0 R 5 0 R] >>"
    };
    let link = format!("<< /Type /Annot /Subtype /Link /Rect [10 10 50 50] /Border [0 0 0] {action} >>");
    let mut bodies = vec![
        catalog,
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 200] >>",
        "<< /Type /Page /Parent 2 0 R /Annots [9 0 R] >>",
        "<< /F 6 0 R /I << /Title (Intro) >> >>",
        "<< /F 8 0 R /I << /Title (Second) >> >>",
        "<< /T 4 0 R /P 3 0 R /R [0 0 10 10] /N 7 0 R /V 7 0 R >>",
        "<< /T 4 0 R /P 3 0 R /R [0 0 20 20] /N 6 0 R /V 6 0 R >>",
        "<< /T 5 0 R /P 3 0 R /R [0 0 30 30] /N 8 0 R /V 8 0 R >>",
        link.as_str(),
    ];
    if attached {
        bodies.push("<< /Names [(inner.pdf) 11 0 R] >>");
        bodies.push("<< /Type /Filespec /F (inner.pdf) /UF (inner.pdf) /EF << /F 12 0 R >> >>");
        bodies.push("<< /Type /EmbeddedFile /Length 4 >>\nstream\nabcd\nendstream");
    }
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in bodies.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", bodies.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", bodies.len() + 1).as_bytes());
    out
}

fn harness() -> Harness<'static, PdfCraftApp> {
    harness_on(linked_pdf())
}

fn harness_on(pdf: Vec<u8>) -> Harness<'static, PdfCraftApp> {
    // 60 fps steps, so two clicks fall inside egui's double-click window.
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_step_dt(1.0 / 60.0).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "linked.pdf", None, pdf.clone()).unwrap();
            app.set_option(&egui::Context::default(), "zoom", "150").unwrap();
            app
        }
    });
    h.run_steps(6);
    h
}

/// A point on the page, in points from its top left.
fn at(h: &Harness<'static, PdfCraftApp>, x: f32, y: f32) -> Pos2 {
    let r = h.state().views[0].page_screen_rect(0).unwrap();
    let k = r.width() / 200.0;
    r.min + egui::vec2(x * k, y * k)
}

fn double_click(h: &mut Harness<'static, PdfCraftApp>, c: Pos2) {
    h.hover_at(c);
    h.run_steps(1);
    for _ in 0..2 {
        h.drag_at(c);
        h.step();
        h.drop_at(c);
        h.step();
    }
    h.run_steps(2);
}

fn drag(h: &mut Harness<'static, PdfCraftApp>, a: Pos2, b: Pos2) {
    h.hover_at(a);
    h.run_steps(1);
    h.drag_at(a);
    h.run_steps(1);
    for k in 1..=4 {
        h.hover_at(a + (b - a) * (k as f32 / 4.0));
        h.run_steps(1);
    }
    h.drop_at(b);
    h.run_steps(3);
}

/// Opens Link Properties of the page's one link, with the Link tool.
fn open_properties(h: &mut Harness<'static, PdfCraftApp>) {
    assert!(h.execute("edit.link"));
    h.run_steps(2);
    let c = at(h, 30.0, 170.0);
    double_click(h, c);
    h.get_by_role_and_label(Role::Dialog, "Link Properties");
}

/// Picks `option` in the drop-down named `combo`.
fn choose(h: &mut Harness<'static, PdfCraftApp>, combo: &str, option: &str) {
    h.query_all_by_role_and_label(Role::ComboBox, combo).last().unwrap_or_else(|| panic!("a {combo} drop-down")).click();
    h.run_steps(3);
    h.query_all_by_role_and_label(Role::ListBoxOption, option).last().unwrap_or_else(|| panic!("a {option} choice")).scroll_to_me();
    h.run_steps(3);
    h.query_all_by_role_and_label(Role::ListBoxOption, option).last().unwrap_or_else(|| panic!("a {option} choice")).click();
    h.run_steps(2);
}

fn ok(h: &mut Harness<'static, PdfCraftApp>) {
    h.get_by_label("OK").click();
    h.run_steps(3);
}

fn link(h: &Harness<'static, PdfCraftApp>) -> pdfcraft_engine::LinkItem {
    let s = h.state();
    s.session.get(s.views[0].id).unwrap().links()[0].clone()
}

fn with_doc<T>(h: &Harness<'static, PdfCraftApp>, read: impl FnOnce(&pdfcraft_engine::Document, pdfcraft_cos::ObjRef) -> T) -> T {
    let s = h.state();
    let doc = s.session.get(s.views[0].id).unwrap();
    let obj = doc.links()[0].obj.expect("a link with an object");
    read(doc, obj)
}

fn disabled(h: &Harness<'static, PdfCraftApp>, role: Role, label: &str) -> bool {
    h.query_all_by_role_and_label(role, label).last().unwrap_or_else(|| panic!("a {label}")).accesskit_node().is_disabled()
}

#[test]
fn a_link_is_set_to_go_to_an_article_thread_in_one_undo_step() {
    let mut h = harness();
    assert_eq!(link(&h).action, LinkAction::Uri("http://x.test".into()));
    open_properties(&mut h);
    h.get_by_label("Go to an article thread").click();
    h.run_steps(3);
    choose(&mut h, "Article", "Second");
    ok(&mut h);
    let read = with_doc(&h, |d, o| d.link_thread_action(o));
    assert!(read.is_thread, "the link now has an article action");
    assert_eq!(read.thread, Some(1), "the thread picked, counting from 0");
    h.undo();
    h.run_steps(3);
    assert_eq!(link(&h).action, LinkAction::Uri("http://x.test".into()), "one undo puts the web address back");
    assert!(!with_doc(&h, |d, o| d.link_thread_action(o)).is_thread);
}

#[test]
fn a_link_is_set_to_run_a_menu_item_from_the_safe_list_in_one_undo_step() {
    let mut h = harness();
    open_properties(&mut h);
    h.get_by_label("Run a menu item").click();
    h.run_steps(3);
    choose(&mut h, "Menu item", "Last page");
    ok(&mut h);
    let read = with_doc(&h, |d, o| d.link_named_action(o));
    assert!(read.is_named && read.safe);
    assert_eq!(read.name.as_deref(), Some("LastPage"));
    h.undo();
    h.run_steps(3);
    assert_eq!(link(&h).action, LinkAction::Uri("http://x.test".into()));
    assert!(!with_doc(&h, |d, o| d.link_named_action(o)).is_named);
}

#[test]
fn the_dialog_shows_the_article_action_a_link_already_has() {
    let mut h = harness();
    open_properties(&mut h);
    assert!(disabled(&h, Role::ComboBox, "Article"), "a web link leaves the article choice off");
    h.get_by_label("Go to an article thread").click();
    h.run_steps(3);
    assert!(!disabled(&h, Role::ComboBox, "Article"));
    choose(&mut h, "Article", "Second");
    ok(&mut h);
    open_properties(&mut h);
    assert!(!disabled(&h, Role::ComboBox, "Article"), "the link's own article action is the one chosen");
    assert!(disabled(&h, Role::ComboBox, "Zoom"), "and the page view is not");
    assert_eq!(h.state().dialogs.open_dialogs().len(), 1);
}

#[test]
fn a_file_to_open_is_a_relative_path_to_a_pdf_and_is_set_in_one_undo_step() {
    let mut h = harness();
    open_properties(&mut h);
    h.get_by_label("Open a PDF file").click();
    h.run_steps(3);
    // Nothing typed yet: OK changes nothing and the dialog stays.
    ok(&mut h);
    assert_eq!(h.state().dialogs.open_dialogs().len(), 1, "an empty path is not accepted");
    assert_eq!(link(&h).action, LinkAction::Uri("http://x.test".into()));
    h.query_all_by_role_and_label(Role::TextInput, "File to open").last().expect("the file field").click();
    h.run_steps(2);
    h.query_all_by_role_and_label(Role::TextInput, "File to open").last().expect("the file field").type_text("other.pdf");
    h.run_steps(2);
    h.query_all_by_role_and_label(Role::CheckBox, "Open in a new window").last().expect("the window choice").click();
    h.run_steps(2);
    ok(&mut h);
    let read = with_doc(&h, |d, o| d.link_launch_action(o));
    assert!(read.is_launch);
    assert_eq!(read.file.as_deref(), Some("other.pdf"));
    assert_eq!(read.new_window, Some(true));
    h.undo();
    h.run_steps(3);
    assert!(!with_doc(&h, |d, o| d.link_launch_action(o)).is_launch);
    assert_eq!(link(&h).action, LinkAction::Uri("http://x.test".into()));
}

#[test]
fn a_new_link_offers_the_web_and_page_actions_and_says_why_the_others_wait() {
    let mut h = harness();
    assert!(h.execute("edit.link"));
    h.run_steps(2);
    let (from, to) = (at(&h, 100.0, 40.0), at(&h, 170.0, 70.0));
    drag(&mut h, from, to);
    h.get_by_role_and_label(Role::Dialog, "Create Link");
    for radio in ["Go to an article thread", "Run a menu item", "Open a PDF file", "Go to a page in an attached file"] {
        assert!(disabled(&h, Role::RadioButton, radio), "{radio} needs a link that exists");
    }
    assert!(!disabled(&h, Role::RadioButton, "Go to a page view"));
    h.get_by_label("An article, menu item or file action can be set once the link exists: create it, then open its properties.");
}

#[test]
fn a_media_action_is_kept_unless_the_dialog_is_asked_to_take_it_out() {
    let mut h = harness_on(linked_pdf_with("/A << /S /Sound >>"));
    let media = |h: &Harness<'static, PdfCraftApp>| with_doc(h, |d, o| d.link_media_action(o).is_media);
    assert!(media(&h));
    open_properties(&mut h);
    ok(&mut h);
    assert!(media(&h), "OK alone keeps the action as it is");
    open_properties(&mut h);
    h.query_all_by_role_and_label(Role::CheckBox, "Remove this action").last().expect("the removal choice").click();
    h.run_steps(2);
    ok(&mut h);
    assert!(!media(&h), "the action was taken out");
    h.undo();
    h.run_steps(3);
    assert!(media(&h), "one undo puts it back");
}

#[test]
fn a_link_is_set_to_go_to_a_page_of_an_attached_file_in_one_undo_step() {
    let mut h = harness_on(attached_pdf("/A << /S /URI /URI (http://x.test) >>"));
    open_properties(&mut h);
    assert!(disabled(&h, Role::ComboBox, "Attached file"), "a web link leaves the attached file choice off");
    h.get_by_label("Go to a page in an attached file").click();
    h.run_steps(3);
    assert!(!disabled(&h, Role::ComboBox, "Attached file"));
    ok(&mut h);
    let read = with_doc(&h, |d, o| d.link_embedded_action(o));
    assert!(read.is_goto_embedded, "the link now has an attached-file action");
    assert_eq!(read.embedded_file.as_deref(), Some("inner.pdf"));
    assert_eq!(read.destination_page, Some(1), "the page the dialog showed, counting from 1");
    h.undo();
    h.run_steps(3);
    assert_eq!(link(&h).action, LinkAction::Uri("http://x.test".into()), "one undo puts the web address back");
    assert!(!with_doc(&h, |d, o| d.link_embedded_action(o)).is_goto_embedded);
}

#[test]
fn the_dialog_shows_the_attached_file_action_a_link_already_has() {
    let mut h = harness_on(attached_pdf("/A << /S /GoToE /T << /R /C /N (inner.pdf) >> /D [1 /Fit] >>"));
    open_properties(&mut h);
    assert!(!disabled(&h, Role::ComboBox, "Attached file"), "the link's own attached-file action is the one chosen");
    assert!(disabled(&h, Role::ComboBox, "Zoom"), "and the page view is not");
    ok(&mut h);
    let read = with_doc(&h, |d, o| d.link_embedded_action(o));
    assert!(read.is_goto_embedded, "OK alone keeps the action as it is");
    assert_eq!(read.destination_page, Some(2));
    assert_eq!(h.state().dialogs.open_dialogs().len(), 0);
}

/// The linked document opened as if from `path`, on a host whose file picks the test answers.
fn picking_harness(path: Option<PathBuf>) -> (Harness<'static, PdfCraftApp>, Arc<ScriptedFiles>) {
    let files = Arc::new(ScriptedFiles::held());
    let host = Arc::new(Host::builder(AppInfo { id: "pdfcraft", name: "PdfCraft", version: "0" }).files(files.clone()).build());
    let (intake, _sender) = FileIntake::new(Wake::none());
    let clipboard = Clipboard::new(EventClipboard::new(|| 0, |_| Ok(0)));
    let services = AppServices::new(Wake::none(), clipboard, None, None, intake, FileWatch::new(Wake::none()).inline());
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_step_dt(1.0 / 60.0).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = PdfCraftApp::with_host(host, services);
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        let path = path.map(|p| p.to_string_lossy().into_owned());
        app.open_bytes(&egui::Context::default(), "linked.pdf", path, linked_pdf()).unwrap();
        app.set_option(&egui::Context::default(), "zoom", "150").unwrap();
        app
    });
    h.run_steps(6);
    (h, files)
}

/// Chooses Open a PDF file and presses Browse… from the keyboard.
fn press_browse(h: &mut Harness<'static, PdfCraftApp>) {
    h.get_by_label("Open a PDF file").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Browse…").scroll_to_me();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Browse…").focus();
    h.run_steps(2);
    h.key_press(egui::Key::Space);
    h.run_steps(3);
}

fn answer(h: &mut Harness<'static, PdfCraftApp>, files: &ScriptedFiles, picked: Picked) {
    assert!(files.answer(picked).is_some(), "a pick was open to answer");
    h.run_steps(4);
}

#[test]
fn browse_fills_in_the_path_from_the_documents_folder_and_only_ok_sets_it() {
    // The paths need not exist: nothing is read from the chosen file.
    let folder = std::env::temp_dir().join("matter");
    let (mut h, files) = picking_harness(Some(folder.join("linked.pdf")));
    open_properties(&mut h);
    press_browse(&mut h);
    // Cancelling the picker leaves the dialog and the document as they were.
    answer(&mut h, &files, Picked::Cancelled);
    h.get_by_role_and_label(Role::Dialog, "Link Properties");
    h.get_by_role_and_label(Role::Button, "Browse…").click();
    h.run_steps(3);
    // A file outside the folder is refused with the reason, and OK stays unable to set it.
    answer(&mut h, &files, Picked::Paths(vec![std::env::temp_dir().join("elsewhere.pdf")]));
    h.get_all_by_label_contains("Choose a PDF file in this document's folder").next().expect("the reason is shown");
    ok(&mut h);
    assert_eq!(link(&h).action, LinkAction::Uri("http://x.test".into()));
    h.get_by_role_and_label(Role::Button, "Browse…").click();
    h.run_steps(3);
    answer(&mut h, &files, Picked::Paths(vec![folder.join("exhibits").join("Exhibit A.pdf")]));
    assert!(!with_doc(&h, |d, o| d.link_launch_action(o)).is_launch, "choosing a file changes nothing yet");
    ok(&mut h);
    assert_eq!(with_doc(&h, |d, o| d.link_launch_action(o)).file.as_deref(), Some("exhibits/Exhibit A.pdf"));
}

#[test]
fn browse_in_a_document_without_a_folder_says_to_save_it_first() {
    let (mut h, files) = picking_harness(None);
    open_properties(&mut h);
    press_browse(&mut h);
    h.get_all_by_label_contains("Save this document first").next().expect("the reason is shown");
    assert!(files.answer(Picked::Cancelled).is_none(), "no file was asked for");
}

#[test]
fn a_file_chosen_after_the_dialog_was_closed_changes_nothing() {
    let folder = std::env::temp_dir().join("matter");
    let (mut h, files) = picking_harness(Some(folder.join("linked.pdf")));
    open_properties(&mut h);
    press_browse(&mut h);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.state().dialogs.open_dialogs().is_empty(), "Escape closed the dialog");
    answer(&mut h, &files, Picked::Paths(vec![folder.join("late.pdf")]));
    assert!(h.state().dialogs.open_dialogs().is_empty());
    assert_eq!(link(&h).action, LinkAction::Uri("http://x.test".into()));
}
