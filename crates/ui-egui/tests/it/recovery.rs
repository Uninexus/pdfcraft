//! Autosave and crash recovery: a session is "crashed" by dropping the app without a clean
//! quit, and a new session must offer, recover or discard what was autosaved.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::support::AppHarness as _;
use craft::host::{AppInfo, Host, ManualJobs, Picked, ScriptedFiles, Wake};
use craft::platform::autosave::RecoveryStore;
use craft::ui::runtime::env::WindowKey;
use craft::ui::runtime::toast;
use egui::Key;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use pdfcraft_engine::Edit;
use pdfcraft_ui_egui::{AppServices, PdfCraftApp};

fn fixture(n: usize) -> Vec<u8> {
    let mut objs: Vec<String> = vec!["<< /Type /Catalog /Pages 2 0 R >>".into()];
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    objs.push(format!("<< /Type /Pages /Kids [{}] /Count {n} /MediaBox [0 0 200 300] >>", kids.join(" ")));
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    for i in 0..n {
        objs.push(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>", 5 + 2 * i));
        let body = format!("BT /F1 24 Tf 20 150 Td (Confidential {}) Tj ET", i + 1);
        objs.push(format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len()));
    }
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
    out
}

/// A recovery folder of this test's own, empty.
fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pdfcraft-recovery-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Snapshot files (the copy and its sidecar), not the running instances' lock files.
fn files_in(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .map(|d| d.flatten().filter(|e| e.path().extension().and_then(std::ffi::OsStr::to_str) != Some("lock")).count())
        .unwrap_or(0)
}

/// The path of the file with `extension` in `dir`.
fn file_with(dir: &Path, extension: &str) -> PathBuf {
    std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().and_then(|x| x.to_str()) == Some(extension)).unwrap()
}

/// What the harness drives: the app's host services.
struct Rig {
    files: Arc<ScriptedFiles>,
    jobs: Arc<ManualJobs>,
}

/// An app with recovery in `dir`, built through the host the way the application builds it.
fn new_app(dir: &Path) -> (PdfCraftApp, Rig) {
    app_with(Some(dir))
}

/// [`new_app`], or an app with recovery off (`None`).
fn app_with(dir: Option<&Path>) -> (PdfCraftApp, Rig) {
    let files = Arc::new(ScriptedFiles::new());
    let jobs = Arc::new(ManualJobs::new());
    let info = AppInfo { id: "pdfcraft", name: "PdfCraft", version: env!("CARGO_PKG_VERSION") };
    let host = Host::builder(info).jobs(jobs.clone()).files(files.clone()).build();
    let wake = Wake::none();
    let clipboard = craft::platform::clipboard::Clipboard::new(craft::platform::clipboard::MemoryClipboard::default());
    let (intake, _) = craft::platform::open::FileIntake::new(wake.clone());
    let watch = craft::platform::watch::FileWatch::new(wake.clone());
    // A recovery folder turns autosave and recovery on.
    let services = AppServices::new(wake, clipboard, dir.map(Path::to_path_buf), None, intake, watch);
    let mut app = PdfCraftApp::with_host(Arc::new(host), services);
    app.set_option(&egui::Context::default(), "language", "en").unwrap();
    (app, Rig { files, jobs })
}

fn harness_of(app: PdfCraftApp) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        app
    });
    h.run_steps(4);
    h
}

/// Steps the harness, running the background jobs, until `done` holds.
fn settle(h: &mut Harness<'static, PdfCraftApp>, rig: &Rig, what: &str, done: impl Fn(&PdfCraftApp) -> bool) {
    for _ in 0..400 {
        rig.jobs.run_all();
        h.step();
        if done(h.state()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("{what} never happened");
}

/// A session that edits a document, autosaves, and then "crashes" (is dropped).
fn crashed_session(dir: &Path, bytes: Vec<u8>, password: Option<&str>, path: Option<&str>) {
    let (app, rig) = new_app(dir);
    let mut h = harness_of(app);
    let ctx_h = h.ctx.clone();
    h.state_mut().open_bytes(&ctx_h, "work.pdf", path.map(str::to_string), bytes).unwrap();
    if let Some(pw) = password {
        // The open is queued: the prompt comes when the worker finds the document locked.
        settle(&mut h, &rig, "the password prompt", |app| app.password_prompt.is_some());
        h.submit_password(Some(pw.to_string()));
    }
    settle(&mut h, &rig, "the document opening", |app| app.views.len() == 1);
    let ctx_h = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx_h, Edit::DeletePages { pages: vec![0] }));
    h.state_mut().autosave_now();
    // Dropped without a clean quit: the recovery entry stays.
}

/// What a store opened after the crash lists.
fn leftovers(dir: &Path) -> Vec<craft::platform::autosave::RecoveryEntry> {
    RecoveryStore::open(dir).unwrap().leftovers()
}

/// The label of the question's "don't save" button on this platform.
fn dont_save() -> &'static str {
    // craft-libs fixes the buttons' words on every platform (`DialogWords::unsaved_dont_save`); literal here as the catalog's English.
    "Don't Save"
}

#[test]
fn a_crashed_session_is_offered_and_recovered_unsaved() {
    let dir = folder("recover");
    crashed_session(&dir, fixture(3), None, Some("/docs/work.pdf"));
    assert_eq!(leftovers(&dir).len(), 1);
    let (app, rig) = new_app(&dir);
    let mut h = harness_of(app);
    h.get_by_role_and_label(Role::Dialog, "Recover Unsaved Work");
    h.get_by_label_contains("work.pdf");
    h.get_by_label("Recover").click();
    settle(&mut h, &rig, "recovered document", |app| app.views.len() == 1);
    let app = h.state();
    let doc = app.session.get(app.views[0].id).unwrap();
    assert!(doc.dirty, "recovered changes are unsaved");
    assert_eq!(doc.path.as_deref(), Some("/docs/work.pdf"), "the original path is kept, as what Save offers (#3923)");
    assert_eq!(doc.info.pages.len(), 2, "the edit survived the crash");
    assert_eq!(files_in(&dir), 2, "the entry stays until the document is saved or closed");
}

#[test]
fn discarding_removes_the_autosaves() {
    let dir = folder("discard");
    crashed_session(&dir, fixture(2), None, None);
    let (app, _rig) = new_app(&dir);
    let mut h = harness_of(app);
    h.get_by_label("Discard").click();
    h.run_steps(3);
    assert!(h.state().views.is_empty());
    assert_eq!(files_in(&dir), 0);
}

#[test]
fn saving_or_closing_clears_the_entry_and_nothing_is_written_for_clean_documents() {
    let dir = folder("save");
    let (app, rig) = new_app(&dir);
    let mut h = harness_of(app);
    let ctx_h = h.ctx.clone();
    h.state_mut().open_bytes(&ctx_h, "a.pdf", None, fixture(2)).unwrap();
    settle(&mut h, &rig, "the document opening", |app| app.views.len() == 1);
    h.state_mut().autosave_now();
    assert_eq!(files_in(&dir), 0, "no changes, no autosave");
    let ctx_h = h.ctx.clone();
    h.state_mut().apply_edit(&ctx_h, Edit::RotatePages { pages: vec![0], degrees: 90 });
    h.state_mut().autosave_now();
    assert_eq!(files_in(&dir), 2);
    let out = std::env::temp_dir().join(format!("pdfcraft-recovery-saved-{}.pdf", std::process::id()));
    rig.files.queue(Picked::Saved { path: out.clone(), file_type: None });
    let ctx_h = h.ctx.clone();
    h.state_mut().save_active(&ctx_h, pdfcraft_ui_egui::SaveTarget::InPlace);
    settle(&mut h, &rig, "the save clearing the entry", |_| files_in(&dir) == 0);
    // Edit again, autosave, then close and discard.
    let ctx_h = h.ctx.clone();
    h.state_mut().apply_edit(&ctx_h, Edit::RotatePages { pages: vec![0], degrees: 90 });
    h.state_mut().autosave_now();
    assert_eq!(files_in(&dir), 2);
    h.state_mut().close_tab(0);
    assert_eq!(files_in(&dir), 0, "closed: nothing to recover");
    let _ = std::fs::remove_file(out);
}

/// Whether any recovery snapshot in `dir` holds `text`, in its bytes or in a decoded stream.
fn snapshot_holds(dir: &Path, text: &[u8]) -> bool {
    let found = |data: &[u8]| data.windows(text.len()).any(|w| w == text);
    let copies = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "pdf"));
    copies.filter_map(|p| std::fs::read(p).ok()).any(|bytes| {
        found(&bytes)
            || pdfcraft_cos::Document::open(Arc::new(bytes)).is_ok_and(|doc| {
                doc.scan_objects().any(|(_, o)| matches!(&*o, pdfcraft_cos::Object::Stream(st) if st.decoded().is_ok_and(|d| found(&d))))
            })
    })
}

/// Applying redactions replaces the recovery snapshot at once: the one autosaved before still holds
/// what the marks covered, until the next autosave, and for good after a crash.
#[test]
fn applying_redactions_replaces_the_recovery_snapshot_at_once() {
    let dir = folder("redact");
    let (app, rig) = new_app(&dir);
    let mut h = harness_of(app);
    let ctx_h = h.ctx.clone();
    h.state_mut().open_bytes(&ctx_h, "a.pdf", None, fixture(1)).unwrap();
    settle(&mut h, &rig, "the document opening", |app| app.views.len() == 1);
    let ctx_h = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx_h, Edit::RotatePages { pages: vec![0], degrees: 90 }));
    h.state_mut().autosave_now();
    assert!(snapshot_holds(&dir, b"Confidential"), "the autosave before the redaction holds the page's text");
    // Redact pages: the current page, then apply.
    assert!(h.execute("redact.mark"));
    h.run_steps(2);
    h.execute("redact.pages");
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(3);
    h.execute("redact.apply");
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(4);
    assert!(!snapshot_holds(&dir, b"Confidential"), "a recovery snapshot still holds the redacted text");
    assert_eq!(files_in(&dir), 2, "the redacted document is autosaved in its place");
}

/// Mark the current page and apply, through the commands and their dialogs.
fn redact_page(h: &mut Harness<'static, PdfCraftApp>) {
    assert!(h.execute("redact.mark"));
    h.run_steps(2);
    h.execute("redact.pages");
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(3);
    h.execute("redact.apply");
    h.run_steps(2);
    h.get_by_label("Apply").click();
    h.run_steps(4);
}

/// A never-saved document with unsaved changes, whose recovery copy holds its text.
fn autosaved_unsaved_document(dir: &Path) -> (Harness<'static, PdfCraftApp>, Rig) {
    let (app, rig) = new_app(dir);
    let mut h = harness_of(app);
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "a.pdf", None, fixture(1)).unwrap();
    settle(&mut h, &rig, "the document opening", |app| app.views.len() == 1);
    edit_and_autosave(&mut h);
    assert!(snapshot_holds(dir, b"Confidential"), "the autosave before the removal holds the page's text");
    (h, rig)
}

/// Redone, a redaction replaces the snapshot as it does the first time: one autosaved after Undo
/// holds the text again.
#[test]
fn redoing_a_redaction_replaces_the_recovery_snapshot_at_once() {
    let dir = folder("redo");
    let (mut h, _rig) = autosaved_unsaved_document(&dir);
    redact_page(&mut h);
    let ctx = h.ctx.clone();
    h.state_mut().undo(&ctx);
    h.state_mut().autosave_now();
    assert!(snapshot_holds(&dir, b"Confidential"), "undone, the text is part of the document again");
    h.state_mut().redo(&ctx);
    assert!(!snapshot_holds(&dir, b"Confidential"), "a recovery snapshot still holds the redacted text");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The plaintext snapshot autosaved before a password was added is replaced at once, not at the
/// next autosave.
#[test]
fn adding_a_password_replaces_the_plaintext_recovery_snapshot_at_once() {
    let dir = folder("protect");
    let (mut h, _rig) = autosaved_unsaved_document(&dir);
    h.execute("protect.password");
    h.run_steps(3);
    for label in ["Type Password", "Re-type Password"] {
        let field = h.get_by_role_and_label(Role::PasswordInput, label);
        field.focus();
        field.type_text("open sesame");
        h.run_steps(2);
    }
    h.get_by_label("Apply").click();
    h.run_steps(4);
    assert!(!snapshot_holds(&dir, b"Confidential"), "a recovery snapshot still holds the unprotected text");
    assert!(has_snapshot(&dir), "the protected document is autosaved in its place");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Whether `dir` has a snapshot file at all.
fn has_snapshot(dir: &Path) -> bool {
    std::fs::read_dir(dir).unwrap().flatten().any(|e| e.path().extension().is_some_and(|x| x == "pdf"))
}

/// Holds `path` open as another program might: it can't be deleted or replaced, and can only be
/// written to when `share` includes writing.
#[cfg(windows)]
fn hold(path: &Path, share: u32) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().read(true).share_mode(share).open(path).unwrap()
}

#[cfg(windows)]
const SHARE_READ: u32 = 1;
#[cfg(windows)]
const SHARE_READ_WRITE: u32 = 3;

#[cfg(windows)]
const STILL_HOLDS: &str = "An earlier recovery copy still holds removed content";

/// A copy that can be neither deleted nor replaced is emptied, so the redacted text goes.
#[cfg(windows)]
#[test]
fn a_recovery_copy_that_cant_be_deleted_is_emptied_of_the_redacted_text() {
    let dir = folder("held");
    let (mut h, _rig) = autosaved_unsaved_document(&dir);
    let held = hold(&file_with(&dir, "pdf"), SHARE_READ_WRITE);
    redact_page(&mut h);
    assert!(!snapshot_holds(&dir, b"Confidential"), "a recovery snapshot still holds the redacted text");
    assert_eq!(count(&h, STILL_HOLDS), 0, "nothing is left to warn about: {:?}", notices(&h));
    drop(held);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A copy that can't be cleared at all is said, with where it is, until it can be: closing the
/// document doesn't end that, and the removal is tried again.
#[cfg(windows)]
#[test]
fn a_recovery_copy_that_cant_be_cleared_is_said_until_it_is_cleared() {
    let dir = folder("stuck");
    let (mut h, _rig) = autosaved_unsaved_document(&dir);
    let copy = file_with(&dir, "pdf");
    let held = hold(&copy, SHARE_READ);
    redact_page(&mut h);
    assert!(snapshot_holds(&dir, b"Confidential"), "the held copy can't be changed");
    assert_eq!(count(&h, STILL_HOLDS), 1, "{:?}", notices(&h));
    let card =
        toast::cards(&h.ctx, &WindowKey::main()).into_iter().find(|c| c.toast.title.as_ref().is_some_and(|t| t.as_str() == STILL_HOLDS)).unwrap();
    assert_eq!(card.toast.timeout, None, "it stays until dismissed");
    assert_eq!(card.toast.tone, craft::theme::variant::Tone::Bad, "announced at once");
    assert!(card.toast.message.as_str().contains(&copy.display().to_string()), "it says where: {}", card.toast.message.as_str());

    h.state_mut().close_tab(0);
    h.run_steps(2);
    assert_eq!(count(&h, STILL_HOLDS), 1, "closing doesn't end it: {:?}", notices(&h));

    drop(held);
    h.state_mut().autosave_now();
    h.run_steps(2);
    assert!(!snapshot_holds(&dir, b"Confidential"), "the removal is tried again");
    assert_eq!(count(&h, STILL_HOLDS), 0, "the warning is taken down: {:?}", notices(&h));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A recovered document's snapshot is the one the crashed run left, under that run's name: a
/// redaction clears it even when it can't be deleted and the next snapshot gets a new name.
#[cfg(windows)]
#[test]
fn redacting_a_recovered_document_clears_the_snapshot_it_came_from() {
    let dir = folder("held-recovered");
    crashed_session(&dir, fixture(3), None, None);
    let copy = leftovers(&dir).remove(0).path;
    let (app, rig) = new_app(&dir);
    let mut h = harness_of(app);
    h.get_by_label("Recover").click();
    settle(&mut h, &rig, "recovered document", |app| app.views.len() == 1);
    let held = hold(&copy, SHARE_READ_WRITE);
    redact_page(&mut h);
    let old = std::fs::read(&copy).unwrap();
    assert!(!old.windows(14).any(|w| w == b"Confidential 2"), "the snapshot it came from still holds the redacted text");
    drop(held);
    let _ = std::fs::remove_dir_all(&dir);
}

/// An autosave that could not be written leaves the document due, so the next one writes it.
/// Renewing the snapshot after a redaction removes the old one first, so nothing else is left.
#[cfg(unix)]
#[test]
fn a_failed_autosave_is_written_by_the_next_one() {
    let dir = folder("retry");
    let (app, rig) = new_app(&dir);
    let mut h = harness_of(app);
    let ctx_h = h.ctx.clone();
    h.state_mut().open_bytes(&ctx_h, "a.pdf", None, fixture(1)).unwrap();
    settle(&mut h, &rig, "the document opening", |app| app.views.len() == 1);
    let ctx_h = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx_h, Edit::RotatePages { pages: vec![0], degrees: 90 }));
    // A file where the folder belongs: the folder can't be made, so nothing can be written.
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::write(&dir, b"").unwrap();
    h.state_mut().autosave_now();
    assert!(dir.is_file(), "the folder can't be made");
    std::fs::remove_file(&dir).unwrap();
    h.state_mut().autosave_now();
    assert_eq!(files_in(&dir), 2, "the snapshot that failed is written by the next autosave");
}

/// The titles of the notices on screen.
fn notices(h: &Harness<'_, PdfCraftApp>) -> Vec<String> {
    toast::cards(&h.ctx, &WindowKey::main()).into_iter().filter_map(|c| c.toast.title.map(|t| t.as_str().to_owned())).collect()
}

/// How many of the notices on screen are titled `title`.
fn count(h: &Harness<'_, PdfCraftApp>, title: &str) -> usize {
    notices(h).iter().filter(|t| *t == title).count()
}

/// Edit the open document, autosave at once and draw.
fn edit_and_autosave(h: &mut Harness<'static, PdfCraftApp>) {
    let ctx = h.ctx.clone();
    assert!(h.state_mut().apply_edit(&ctx, Edit::RotatePages { pages: vec![0], degrees: 90 }));
    h.state_mut().autosave_now();
    h.run_steps(2);
}

const NOT_SAVED: &str = "Recovery copies aren't being saved";
const SAVED_AGAIN: &str = "Recovery copies are being saved again";

/// A recovery copy that can't be written is said once, however often it fails, and said to be
/// over once a copy is written; a later failure is said again.
#[test]
fn a_recovery_write_that_fails_is_said_once_until_it_works_again() {
    let dir = folder("write-fails");
    let (app, rig) = new_app(&dir);
    let mut h = harness_of(app);
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "a.pdf", None, fixture(1)).unwrap();
    settle(&mut h, &rig, "the document opening", |app| app.views.len() == 1);
    edit_and_autosave(&mut h);
    assert!(notices(&h).iter().all(|t| t != NOT_SAVED), "nothing to say while copies are written");

    // A folder with something in it where the copy goes: the copy can't replace it.
    let copy = file_with(&dir, "pdf");
    let block = || {
        std::fs::remove_file(&copy).unwrap();
        std::fs::create_dir(&copy).unwrap();
        std::fs::write(copy.join("held"), b"x").unwrap();
    };
    block();
    edit_and_autosave(&mut h);
    assert_eq!(count(&h, NOT_SAVED), 1, "{:?}", notices(&h));
    h.state_mut().autosave_now();
    h.run_steps(2);
    edit_and_autosave(&mut h);
    assert_eq!(count(&h, NOT_SAVED), 1, "one notice however often it fails: {:?}", notices(&h));
    let card =
        toast::cards(&h.ctx, &WindowKey::main()).into_iter().find(|c| c.toast.title.as_ref().is_some_and(|t| t.as_str() == NOT_SAVED)).unwrap();
    assert_eq!(card.toast.timeout, None, "it stays until dismissed");
    // The toast host announces each new card once; this tone makes that announcement assertive.
    assert_eq!(card.toast.tone, craft::theme::variant::Tone::Bad, "announced at once");

    std::fs::remove_dir_all(&copy).unwrap();
    h.state_mut().autosave_now();
    h.run_steps(2);
    assert!(copy.is_file(), "the copy is written");
    assert_eq!(count(&h, NOT_SAVED), 0, "the warning is taken down: {:?}", notices(&h));
    assert_eq!(count(&h, SAVED_AGAIN), 1, "{:?}", notices(&h));

    block();
    edit_and_autosave(&mut h);
    assert_eq!(count(&h, NOT_SAVED), 1, "a new failure is said: {:?}", notices(&h));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A recovery folder that can't be made turns recovery off, which is said at start; an app that
/// has no recovery folder at all says nothing.
#[test]
fn an_unusable_recovery_folder_is_said_at_start() {
    const OFF: &str = "Crash recovery is off";
    let parent = folder("unusable");
    std::fs::create_dir_all(&parent).unwrap();
    let file = parent.join("a-file");
    std::fs::write(&file, b"").unwrap();
    let (app, _rig) = new_app(&file.join("recovery"));
    let h = harness_of(app);
    assert_eq!(count(&h, OFF), 1, "{:?}", notices(&h));

    let (app, _rig) = app_with(None);
    let h = harness_of(app);
    assert!(notices(&h).is_empty(), "{:?}", notices(&h));
    let _ = std::fs::remove_dir_all(&parent);
}

#[test]
fn quitting_cleanly_leaves_nothing_behind() {
    let dir = folder("quit");
    let (mut app, rig) = new_app(&dir);
    app.open_bytes(&egui::Context::default(), "q.pdf", None, fixture(2)).unwrap();
    let mut h = harness_of(app);
    settle(&mut h, &rig, "the document opening", |app| app.views.len() == 1);
    let ctx_h = h.ctx.clone();
    h.state_mut().apply_edit(&ctx_h, Edit::RotatePages { pages: vec![0], degrees: 90 });
    h.state_mut().autosave_now();
    assert_eq!(files_in(&dir), 2);
    // The window's close → the question → "Don't Save" → the app closes and the autosave is removed.
    h.input_mut().viewports.entry(egui::ViewportId::ROOT).or_default().events.push(egui::ViewportEvent::Close);
    h.run_steps(2);
    h.get_by_label(dont_save()).click();
    h.run_steps(6);
    assert!(h.state().views.is_empty());
    assert_eq!(files_in(&dir), 0);
}

/// `bytes` protected with an open password (AES-256).
fn encrypted(bytes: Vec<u8>, password: &str) -> Vec<u8> {
    let mut doc = pdfcraft_cos::Document::open(Arc::new(bytes)).unwrap();
    doc.set_encryption(&pdfcraft_cos::NewEncryption {
        algorithm: pdfcraft_cos::Algorithm::Aes256,
        user_password: password,
        owner_password: "owner",
        permissions: -1,
        encrypt_metadata: true,
        seed: [2; 32],
    })
    .unwrap();
    pdfcraft_cos::write_full(&doc, &Default::default()).unwrap()
}

/// Types `password` into the password prompt and submits it.
fn type_password(h: &mut Harness<'static, PdfCraftApp>, password: &str) {
    // The prompt is laid out in the pass after the one that set it.
    for _ in 0..10 {
        if h.query_by_role_and_label(Role::PasswordInput, "Password").is_some() {
            break;
        }
        h.run_steps(1);
    }
    let field = h.get_by_role_and_label(Role::PasswordInput, "Password");
    field.focus();
    field.type_text(password);
    h.run_steps(2);
    h.key_press(Key::Enter);
}

/// Check that an encrypted document is autosaved without plaintext and recovered only after the
/// password is entered.
#[test]
fn encrypted_documents_are_autosaved_encrypted_and_recovered_with_the_password() {
    let dir = folder("encrypted");
    crashed_session(&dir, encrypted(fixture(2), "pw"), Some("pw"), None);
    let entry = leftovers(&dir).remove(0);
    assert!(entry.meta.protected);
    let saved = std::fs::read(&entry.path).unwrap();
    assert!(!String::from_utf8_lossy(&saved).contains("Confidential"), "no plaintext on disk");
    let (app, rig) = new_app(&dir);
    let mut h = harness_of(app);
    h.get_by_label_contains("Password-protected");
    h.get_by_label("Recover").click();
    settle(&mut h, &rig, "recovery password prompt", |app| app.password_prompt.is_some());
    type_password(&mut h, "pw");
    settle(&mut h, &rig, "unlocked recovery", |app| app.views.len() == 1);
    let app = h.state();
    let d = app.session.get(app.views[0].id).unwrap();
    assert!(d.dirty);
    assert_eq!(d.info.pages.len(), 1);
}

/// #813: cancelling the password prompt of a recovered snapshot must not hand its path and
/// recovery entry to the next encrypted document that is unlocked (Save would then overwrite
/// the snapshot's original file and delete the snapshot).
#[test]
fn a_cancelled_recovery_password_does_not_attach_to_the_next_unlocked_document() {
    let dir = folder("cancelled");
    crashed_session(&dir, encrypted(fixture(2), "pw-a"), Some("pw-a"), Some("/docs/A.pdf"));
    assert_eq!(leftovers(&dir).len(), 1);
    let (app, rig) = new_app(&dir);
    let mut h = harness_of(app);
    h.get_by_label("Recover").click();
    settle(&mut h, &rig, "recovery password prompt", |app| app.password_prompt.is_some());
    // The new modal registers its layer before its controls become interactive.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while h.query_by_label("Cancel").is_none_or(|node| node.accesskit_node().is_disabled()) {
        h.step();
        assert!(std::time::Instant::now() < deadline, "the password Cancel button did not become enabled");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert!(h.state().password_prompt.is_none());
    assert!(h.state().views.is_empty());

    let app = h.state_mut();
    app.open_bytes(&egui::Context::default(), "B.pdf", Some("/docs/B.pdf".into()), encrypted(fixture(1), "pw-b")).unwrap();
    settle(&mut h, &rig, "B's password prompt", |app| app.password_prompt.is_some());
    h.submit_password(Some("pw-b".into()));
    settle(&mut h, &rig, "unlocked B", |app| app.views.len() == 1);
    let app = h.state();
    let b = app.session.get(app.views[0].id).unwrap();
    assert_eq!(b.path.as_deref(), Some("/docs/B.pdf"), "B keeps its own path");
    assert!(!b.dirty, "B is clean: it is not the recovered document");
    assert_eq!(files_in(&dir), 2, "A's snapshot is still in the store");
    h.run_steps(3);
    assert!(h.query_by_label("Recover").is_some(), "and on offer again");

    // Closing B (clean, so no prompt) must not remove A's snapshot either.
    h.execute("file.close");
    h.run_steps(3);
    assert!(h.state().views.is_empty());
    assert_eq!(files_in(&dir), 2, "A's snapshot survives closing B");
}

#[test]
fn missing_or_corrupt_metadata_recovers_the_snapshot_without_an_original_path() {
    for case in ["missing", "corrupt"] {
        let dir = folder(case);
        crashed_session(&dir, fixture(3), None, Some("original.pdf"));
        let entry = leftovers(&dir).remove(0);
        let saved = std::fs::read(&entry.path).unwrap();
        let sidecar = file_with(&dir, "json");
        match case {
            "missing" => std::fs::remove_file(&sidecar).unwrap(),
            _ => std::fs::write(&sidecar, b"{ not json").unwrap(),
        }
        let (app, rig) = new_app(&dir);
        let mut h = harness_of(app);
        h.get_by_label("Recover").click();
        settle(&mut h, &rig, "recovery without valid metadata", |app| app.views.len() == 1);
        let app = h.state();
        let doc = app.session.get(app.views[0].id).unwrap();
        assert!(doc.dirty);
        assert_eq!(doc.path, None, "{case}");
        assert_eq!(doc.info.pages.len(), 2, "the edit survived missing metadata: {case}");
        assert_eq!(std::fs::read(&entry.path).unwrap(), saved, "{case}");
        // The damaged sidecar was replaced with metadata for the recovered snapshot.
        let json: serde_json::Value = serde_json::from_slice(&std::fs::read(file_with(&dir, "json")).unwrap()).unwrap();
        assert!(json.get("original").is_none_or(serde_json::Value::is_null), "{case}");
        assert!(json.get("name").is_some(), "{case}");
    }
}

/// Check that an encrypted snapshot without metadata still asks for its password and is recovered without
/// rewriting its bytes.
#[test]
fn an_encrypted_snapshot_without_metadata_still_requires_its_password() {
    let dir = folder("encrypted-orphan");
    crashed_session(&dir, encrypted(fixture(2), "pw"), Some("pw"), Some("original.pdf"));
    let entry = leftovers(&dir).remove(0);
    let saved = std::fs::read(&entry.path).unwrap();
    std::fs::remove_file(file_with(&dir, "json")).unwrap();
    let (app, rig) = new_app(&dir);
    let mut h = harness_of(app);
    h.get_by_label("Recover").click();
    settle(&mut h, &rig, "orphan recovery password prompt", |app| app.password_prompt.is_some());
    assert!(h.state().views.is_empty());
    type_password(&mut h, "pw");
    settle(&mut h, &rig, "unlocked orphan recovery", |app| app.views.len() == 1);
    let app = h.state();
    let doc = app.session.get(app.views[0].id).unwrap();
    assert!(doc.dirty);
    assert_eq!(doc.path, None);
    assert_eq!(doc.info.pages.len(), 1);
    assert_eq!(std::fs::read(&entry.path).unwrap(), saved, "recovery must not rewrite encrypted bytes");
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(file_with(&dir, "json")).unwrap()).unwrap();
    assert_eq!(json["protected"], true, "the replacement metadata records that the snapshot is encrypted");
}
