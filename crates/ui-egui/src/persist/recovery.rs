//! Autosave and crash recovery.
//!
//! While documents have unsaved changes, the framework's `Autosave` decides when each is due
//! (every `AUTOSAVE_SECS`) and its working file is written through the framework's
//! `RecoveryStore` to the recovery folder. Saving, discarding or closing a document removes its
//! entry. At startup the app offers what a crashed run left, one document at a time; entries with
//! missing or damaged metadata recover without an original path, so saving asks for a
//! destination. A recovered document's original path is only a suggestion: anyone who can write
//! the folder can name any file in a sidecar, so the first Save after recovering asks where,
//! starting at that path, and later saves write where the user chose (#3923).
//!
//! Encrypted documents are stored encrypted (the working file is), so recovery never writes
//! plaintext of a protected document to disk. The web build has no recovery store.
//!
//! A recovery folder that can't be used, or a copy that can't be written, is told to the user
//! ([`RecoveryHealth`]): otherwise they would take unsaved work to be protected.
//!
//! An edit that takes content out, or adds a password, leaves no earlier copy of what was there
//! ([`PdfCraftApp::renew_recovery`]). A copy that can't be deleted is emptied; one that can't be
//! emptied either is said to the user, with its path, and tried again (`StaleCopies`).

#[cfg(not(target_arch = "wasm32"))]
use std::ffi::OsString;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::time::SystemTime;

#[cfg(not(target_arch = "wasm32"))]
use craft::platform::autosave::{AutosaveDoc, RecoveryEntry, SettingsMode, adopt_legacy_recovery, recovery_dir};
#[cfg(not(target_arch = "wasm32"))]
use craft::theme::variant::Tone;
use craft::ui::dialog::{DialogResult, RecoveredDocument, RecoveryAnswer, RecoveryDialog};
#[cfg(not(target_arch = "wasm32"))]
use craft::ui::notices::{NoticeCenter, PostedNotice};
#[cfg(not(target_arch = "wasm32"))]
use craft::ui::runtime::toast::ToastId;

use crate::PdfCraftApp;

/// How often unsaved changes are written to the recovery folder, unless Preferences say otherwise.
pub const AUTOSAVE_SECS: f64 = 60.0;
/// The longest interval Preferences offer, in minutes; the shortest is one. Recovery copies can't be turned off.
pub const AUTOSAVE_MINUTES_MAX: u32 = 60;
/// How often a copy that couldn't be removed is tried again.
#[cfg(not(target_arch = "wasm32"))]
const STALE_RETRY: std::time::Duration = std::time::Duration::from_secs(5);

/// The folder an earlier PdfCraft kept its recovery entries in (the portable data folder's
/// `Recovery`, else `~/Library/Application Support/PdfCraft/Recovery` on macOS,
/// `%LOCALAPPDATA%\PdfCraft\Recovery` on Windows, `$XDG_DATA_HOME/pdfcraft/recovery` elsewhere).
/// What a crash left there is adopted into the current folder.
pub fn default_dir() -> Option<PathBuf> {
    if let Some(root) = crate::settings::nightly_profile_root() {
        return Some(root.join("autosave"));
    }
    if let Some(dir) = crate::settings::portable_dir() {
        return Some(dir.join("Recovery"));
    }
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support/PdfCraft/Recovery"))
    } else if cfg!(windows) {
        env("LOCALAPPDATA").map(|d| d.join("PdfCraft").join("Recovery"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share"))).map(|d| d.join("pdfcraft/recovery"))
    }
}

/// The recovery folder of this machine, after moving what the old folder ([`default_dir`]) holds
/// into it. The app's constructor takes it through its services.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn prepare_platform_recovery_dir() -> Option<PathBuf> {
    if let Some(root) = crate::settings::nightly_profile_root() {
        return Some(root.join("autosave"));
    }
    prepare_recovery_dir(crate::settings::portable_dir(), default_dir(), |k| std::env::var_os(k))
}

/// [`prepare_platform_recovery_dir`] over the portable data folder, the old folder and the
/// environment.
#[cfg(not(target_arch = "wasm32"))]
fn prepare_recovery_dir(portable: Option<PathBuf>, legacy: Option<PathBuf>, env: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let mode = if portable.is_some() { SettingsMode::SelfContained } else { SettingsMode::Platform };
    // The framework puts macOS recovery in the settings folder it is given: the portable data
    // folder, else the per-user folder the old `Recovery` is in. Without one, a normal install on
    // macOS would have no recovery at all.
    let config = portable.as_deref().or_else(|| legacy.as_deref().and_then(Path::parent));
    let dir = recovery_dir("PdfCraft", "pdfcraft", config, mode, env)?;
    if let Some(legacy) = legacy {
        let _ = adopt_legacy_recovery(&legacy, &dir);
    }
    Some(dir)
}

/// The OCR Verify screen's per-language user dictionary folder, next to the recovery store:
/// the portable data folder's `Dictionary` in portable mode, otherwise
/// `…/PdfCraft/Dictionary` in the platform's per-user data folder. `None` where files are not
/// kept (the web build).
pub fn default_dictionary_dir() -> Option<PathBuf> {
    if let Some(root) = crate::settings::nightly_profile_root() {
        return Some(root.join("dictionary"));
    }
    if let Some(dir) = crate::settings::portable_dir() {
        return Some(dir.join("Dictionary"));
    }
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support/PdfCraft/Dictionary"))
    } else if cfg!(windows) {
        env("LOCALAPPDATA").map(|d| d.join("PdfCraft").join("Dictionary"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share"))).map(|d| d.join("pdfcraft/dictionary"))
    }
}

/// Whether recovery copies are being written, and the notice that says when they aren't.
///
/// One notice per outage, however many autosaves fail. The outage ends when a copy is written
/// and no changed document is left whose last write failed.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(crate) struct RecoveryHealth {
    /// Changed documents whose last recovery write failed.
    failing: std::collections::HashSet<u64>,
    /// This outage has been told to the user.
    told: bool,
    /// What to say at the next UI pass, which is when the interface language is known.
    unsaid: Option<RecoveryProblem>,
    /// The notice of this outage, which may since have been dismissed.
    card: Option<ToastId>,
    /// A notice to take down: its outage ended.
    retired: Option<ToastId>,
    /// Earlier copies that should be gone and aren't.
    stale: StaleCopies,
}

/// Copies made before content was taken out or protected, which couldn't be removed.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct StaleCopies {
    /// Files still to remove, and whether each still holds its content (else it is empty).
    files: Vec<(PathBuf, bool)>,
    /// The notice is out of date.
    unsaid: bool,
    /// The notice on them, which may since have been dismissed.
    card: Option<ToastId>,
    /// When to try again.
    retry: Option<web_time::Instant>,
}

#[cfg(not(target_arch = "wasm32"))]
impl StaleCopies {
    /// Remove, or else empty, `paths` and everything tried before.
    fn clear(&mut self, paths: Vec<PathBuf>) {
        let before: Vec<PathBuf> = self.holding().cloned().collect();
        // A new removal that fails is said again, even if an earlier notice was dismissed.
        let new = !paths.is_empty();
        for path in paths {
            if !self.files.iter().any(|(p, _)| *p == path) {
                self.files.push((path, true));
            }
        }
        self.files.retain_mut(|(path, holds)| match remove_or_empty(path) {
            Remains::Nothing => false,
            left => {
                *holds = left == Remains::Content;
                true
            }
        });
        self.unsaid |= !self.holding().eq(before.iter()) || (new && self.holding().next().is_some());
    }

    /// A new copy was written over `path`: what was there is gone.
    fn replaced(&mut self, path: &Path) {
        let held = self.holding().any(|p| p == path);
        self.files.retain(|(p, _)| p != path);
        self.unsaid |= held;
    }

    /// The files that still hold their content.
    fn holding(&self) -> impl Iterator<Item = &PathBuf> {
        self.files.iter().filter(|(_, holds)| *holds).map(|(p, _)| p)
    }

    /// Try again when it is time. How long until the next try, while there is something to try.
    fn tick(&mut self, now: web_time::Instant) -> Option<std::time::Duration> {
        if self.files.is_empty() {
            self.retry = None;
            return None;
        }
        match self.retry {
            Some(at) if now < at => return Some(at.saturating_duration_since(now)),
            Some(_) => self.clear(Vec::new()),
            None => {}
        }
        self.retry = Some(now + STALE_RETRY);
        Some(STALE_RETRY)
    }

    /// Post, update or take down the notice.
    fn show(&mut self, ctx: &egui::Context, notices: &NoticeCenter) {
        if !std::mem::take(&mut self.unsaid) {
            return;
        }
        let shown = self.card.take();
        if let Some(id) = shown {
            notices.remove(ctx, id);
        }
        let paths = self.holding().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ");
        if paths.is_empty() {
            if shown.is_some() {
                notices.post(ctx, &PostedNotice::new(tl!("The earlier recovery copy no longer holds the removed content")), &[]);
            }
            return;
        }
        let message = tl!(
            "It holds the document as it was before content was removed or a password added. It couldn't be deleted or emptied, and may be offered when PdfCraft next starts. PdfCraft keeps trying while it is open. If this stays, delete the file yourself: {path}"
        );
        let notice = PostedNotice::new(tl!("An earlier recovery copy still holds removed content"))
            .message(crate::i18n::fmt(message, &[("path", &paths)]))
            .tone(Tone::Bad)
            .sticky();
        self.card = notices.post(ctx, &notice, &[]);
    }
}

/// What is left of a copy after trying to be rid of it.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Remains {
    Nothing,
    /// The file, with nothing in it.
    EmptyFile,
    /// The file and its content.
    Content,
}

/// Delete the file at `path`, or empty it where deleting is refused.
#[cfg(not(target_arch = "wasm32"))]
fn remove_or_empty(path: &Path) -> Remains {
    let gone = |e: &std::io::Error| e.kind() == std::io::ErrorKind::NotFound;
    match std::fs::remove_file(path) {
        Ok(()) => return Remains::Nothing,
        Err(e) if gone(&e) => return Remains::Nothing,
        Err(e) => log::warn!("couldn't remove an earlier recovery copy {}: {e}", path.display()),
    }
    match std::fs::symlink_metadata(path) {
        // Only a plain file is a copy, and only one is opened: writing through a link would change
        // a file elsewhere.
        Ok(m) if !m.is_file() => Remains::Nothing,
        Ok(m) if m.len() == 0 => Remains::EmptyFile,
        Ok(_) => match std::fs::OpenOptions::new().write(true).truncate(true).open(path) {
            Ok(_) => Remains::EmptyFile,
            Err(e) => {
                log::warn!("couldn't empty an earlier recovery copy {}: {e}", path.display());
                Remains::Content
            }
        },
        Err(e) if gone(&e) => Remains::Nothing,
        Err(_) => Remains::Content,
    }
}

/// The files of the entry `key` in `dir` that may hold a document: all but its sidecar.
#[cfg(not(target_arch = "wasm32"))]
fn copies_of(dir: &Path, key: &str) -> Vec<PathBuf> {
    // The copy autosave writes is named, so it is tried even if the folder can't be listed.
    let mut out = vec![dir.join(format!("{key}.pdf"))];
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        if name.to_str().and_then(|n| n.split_once('.')).is_some_and(|(stem, ext)| stem == key && !matches!(ext, "pdf" | "json" | "lock")) {
            out.push(entry.path());
        }
    }
    out
}

/// Why unsaved work is not protected, with the error's own text.
#[cfg(not(target_arch = "wasm32"))]
enum RecoveryProblem {
    /// The recovery folder can't be used: recovery is off for this run.
    Folder(String),
    /// A copy couldn't be written; the next autosave tries again.
    Write(String),
}

#[cfg(not(target_arch = "wasm32"))]
impl RecoveryHealth {
    /// The health of a run whose recovery folder can't be used.
    pub(crate) fn unusable(error: String) -> Self {
        Self { told: true, unsaid: Some(RecoveryProblem::Folder(error)), ..Self::default() }
    }

    /// A copy of document `id` couldn't be written.
    fn failed(&mut self, id: u64, error: String) {
        self.failing.insert(id);
        if !self.told {
            self.told = true;
            self.unsaid = Some(RecoveryProblem::Write(error));
        }
    }

    /// A copy of document `id` was written. `true` when that ends an outage the user has seen.
    fn written(&mut self, id: u64) -> bool {
        self.failing.remove(&id);
        if !self.told || !self.failing.is_empty() {
            return false;
        }
        self.told = false;
        self.retired = self.card.take();
        self.unsaid.take().is_none()
    }

    /// Post the outage's notice, or take down the one of an outage that ended.
    pub(crate) fn show(&mut self, ctx: &egui::Context, notices: &NoticeCenter) {
        self.stale.show(ctx, notices);
        if let Some(id) = self.retired.take() {
            notices.remove(ctx, id);
        }
        let Some(problem) = self.unsaid.take() else { return };
        let (title, message, error) = match problem {
            RecoveryProblem::Folder(error) => (
                tl!("Crash recovery is off"),
                tl!(
                    "The recovery folder can't be used, so unsaved changes would be lost if PdfCraft closed unexpectedly. Save your work often. ({e})"
                ),
                error,
            ),
            RecoveryProblem::Write(error) => (
                tl!("Recovery copies aren't being saved"),
                tl!("Unsaved changes may be lost if PdfCraft closes unexpectedly. Save your work. ({e})"),
                error,
            ),
        };
        let notice = PostedNotice::new(title).message(crate::i18n::fmt(message, &[("e", &error)])).tone(Tone::Bad).sticky();
        self.card = notices.post(ctx, &notice, &[]);
    }
}

impl PdfCraftApp {
    /// Write snapshots of every document with unsaved changes now (a frame panicked, or a
    /// snapshot must replace an older one).
    pub fn autosave_now(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.recovery_health.stale.clear(Vec::new());
        self.autosave.autosave_now();
        self.autosave_pass(web_time::Instant::now());
    }

    /// Writes recovery copies every `minutes` (1 to [`AUTOSAVE_MINUTES_MAX`]) from now on. Without a recovery folder
    /// there is nothing to time.
    pub fn set_autosave_minutes(&mut self, minutes: u32) {
        self.autosave_minutes = minutes.clamp(1, AUTOSAVE_MINUTES_MAX);
        if self.recovery.is_some() {
            self.autosave.set_interval(Some(std::time::Duration::from_secs_f64(f64::from(self.autosave_minutes) * AUTOSAVE_SECS)));
        }
    }

    /// Decide what is due at `now` and write it. Whatever the timer stops tracking (a saved,
    /// undone-clean or closed document) loses its copy.
    fn autosave_pass(&mut self, now: web_time::Instant) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(store) = self.recovery.clone() else { return };
            let docs: Vec<AutosaveDoc> =
                self.session.autosave_docs().map(|(id, revision, dirty)| AutosaveDoc { id: id.0, revision, dirty }).collect();
            // A document that was saved, undone clean or closed has nothing left unprotected.
            self.recovery_health.failing.retain(|id| docs.iter().any(|d| d.id == *id && d.dirty));
            let due = self.autosave.due(now, docs.iter().cloned());
            for id in due.discard {
                if let Err(e) = store.discard(id) {
                    log::warn!("couldn't remove a recovery copy: {e}");
                }
            }
            for id in due.save {
                let revision = docs.iter().find(|d| d.id == id).map_or(0, |d| d.revision);
                let result = match self.session.recovery_snapshot(pdfcraft_engine::DocId(id)) {
                    Some(snap) => {
                        let meta = craft::platform::autosave::RecoveryMeta {
                            name: snap.name,
                            original: snap.path.map(PathBuf::from),
                            extension: "pdf".into(),
                            revision,
                            protected: snap.encrypted,
                        };
                        store.write(id, &meta, &snap.bytes).map_err(|e| e.to_string())
                    }
                    None => Err(tl!("the document could not be copied without its password fields").to_string()),
                };
                match &result {
                    Ok(()) => {
                        self.recovery_health.stale.replaced(&store.dir().join(format!("{}.pdf", store.key(id))));
                        if self.recovery_health.written(id) {
                            self.notify_tr("Recovery copies are being saved again");
                        }
                    }
                    Err(error) => self.recovery_health.failed(id, error.clone()),
                }
                // A failure leaves the document due again at the next interval.
                if let Some(message) = self.autosave.finished(id, revision, result) {
                    log::warn!("{message}");
                }
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = now;
    }

    /// Drop a document's recovery entry (it was saved, discarded or closed).
    pub(crate) fn forget_recovery(&mut self, doc: pdfcraft_engine::DocId) {
        // Saved (to a destination the user chose), closed or reloaded from its file: the path is
        // no longer only what the sidecar said.
        self.recovered_paths.remove(&doc);
        self.autosave.forget(doc.0);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(store) = &self.recovery {
            if let Err(e) = store.discard(doc.0) {
                log::warn!("couldn't remove a recovery copy: {e}");
            }
            self.recovery_health.stale.clear(Vec::new());
        }
    }

    /// Replace a document's recovery snapshot with its current state now. After an edit that takes
    /// content out (Apply Redactions, Sanitize, Remove Hidden Information) or adds a password, the
    /// last snapshot still holds what went, or holds it unprotected, until the next autosave, and
    /// for good if the app is killed before then.
    pub(crate) fn renew_recovery(&mut self, doc: pdfcraft_engine::DocId) {
        // Taken first: discarding forgets the name a recovered document's snapshot has, even
        // when the file stays.
        #[cfg(not(target_arch = "wasm32"))]
        let old = self.recovery.as_ref().map(|store| (store.dir().to_path_buf(), store.key(doc.0)));
        self.forget_recovery(doc);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some((dir, key)) = old {
            self.recovery_health.stale.clear(copies_of(&dir, &key));
        }
        self.autosave_now();
    }

    /// Autosave when the interval has passed (called by `logic`, which also runs while hidden).
    ///
    /// The deadline is monotonic (`web_time::Instant`): egui's input clock does not advance
    /// during a hidden `run_logic`, so using it would stall autosave or restart its interval.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn autosave_tick(&mut self, ctx: &egui::Context, now: web_time::Instant) {
        if self.recovery.is_none() {
            return;
        }
        self.autosave_pass(now);
        if let Some(wait) = self.recovery_health.stale.tick(now) {
            ctx.request_repaint_after(wait);
        }
        // An idle native window has no input-driven frames: wake it at the timer's deadline,
        // which exists only while a changed document waits for its write.
        if let Some(deadline) = self.autosave.deadline() {
            ctx.request_repaint_after(deadline.saturating_duration_since(now));
        }
    }

    /// The web keeps no recovery folder: nothing is autosaved.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn autosave_tick(&mut self, _ctx: &egui::Context, _now: web_time::Instant) {}

    /// Opens the offer for the first entry a previous run left, once nothing else (a password
    /// prompt of an entry just recovered) is in front, and acts on the answer. Called once per
    /// frame with the dialogs' other results.
    pub(crate) fn recovery_pass(&mut self, _ctx: &egui::Context) {
        if let Some(result) = self.dialogs.take::<RecoveryDialog>() {
            #[cfg(not(target_arch = "wasm32"))]
            match result {
                DialogResult::Ok(choice) => {
                    let keys: Vec<String> = if choice.apply_to_all {
                        self.recovered.iter().map(|e| e.key.clone()).collect()
                    } else {
                        self.recovered.first().map(|e| e.key.clone()).into_iter().collect()
                    };
                    match choice.answer {
                        RecoveryAnswer::Recover => self.recover(&keys),
                        RecoveryAnswer::Discard => self.discard_recovered(&keys),
                        // An answer this app doesn't know keeps the copy, like Escape.
                        _ => self.skip_offer(),
                    }
                }
                // Escape keeps the copy for the next launch and stops offering it in this run.
                _ => self.skip_offer(),
            }
            #[cfg(target_arch = "wasm32")]
            let _ = result;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.password_prompt.is_none()
            && !self.dialogs.is_open::<RecoveryDialog>()
            && let Some(entry) = self.recovered.first()
        {
            let age = SystemTime::now().duration_since(entry.saved).unwrap_or_default();
            let mut document = RecoveredDocument::new(entry.key.clone(), entry.meta.name.clone(), age);
            if entry.meta.protected {
                document = document.protected();
            }
            let dialog = RecoveryDialog::new(document).remaining(self.recovered.len());
            let _ = self.dialogs.open(dialog);
        }
    }

    /// Stops offering the first entry in this run; its copy stays for the next launch.
    #[cfg(not(target_arch = "wasm32"))]
    fn skip_offer(&mut self) {
        if !self.recovered.is_empty() {
            self.recovered.remove(0);
        }
    }

    /// Reopen recovered documents (`keys`), as unsaved changes at their original paths.
    pub fn recover(&mut self, keys: &[String]) {
        #[cfg(not(target_arch = "wasm32"))]
        for key in keys {
            let Some(at) = self.recovered.iter().position(|e| &e.key == key) else { continue };
            let entry = self.recovered.remove(at);
            self.startup_superseded = true;
            self.schedule_open(crate::OpenRequest {
                name: entry.meta.name.clone(),
                path: None,
                stamp: None,
                input: crate::open_worker::Input::Recovery(entry.path.clone()),
                password: None,
                activate: true,
                after_open: None,
                recovered: Some(entry.clone()),
                then: None,
                priority: craft::host::queue::Priority::VISIBLE,
                target_group: None,
            });
        }
        #[cfg(target_arch = "wasm32")]
        let _ = keys;
    }

    /// The most recently opened tab came from `entry`: keep its recovery entry and path. The
    /// store replaces the old copy with this document's autosaves, and a sidecar that was
    /// missing or damaged is written again now, over the same bytes.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn finish_recovery(&mut self, entry: &RecoveryEntry) {
        let Some(id) = self.views.last().map(|v| v.id) else { return };
        let path = entry.meta.original.as_ref().map(|p| p.to_string_lossy().into_owned());
        self.session.mark_recovered(id, path.clone());
        if path.is_some() {
            self.recovered_paths.insert(id);
        }
        let revision = self.session.autosave_docs().find(|d| d.0 == id).map_or(0, |d| d.1);
        // The copy is already on disk: the timer waits for the next edit.
        self.autosave.mark_autosaved(id.0, revision);
        let Some(store) = self.recovery.clone() else { return };
        store.adopt(id.0, entry);
        let mut meta = entry.meta.clone();
        meta.revision = revision;
        meta.protected |= self.session.get(id).is_some_and(|d| d.info.encrypted);
        match std::fs::read(&entry.path) {
            Ok(bytes) => {
                if let Err(e) = store.write(id.0, &meta, &bytes) {
                    log::warn!("couldn't replace recovery metadata of {}: {e}", entry.path.display());
                }
            }
            Err(e) => log::warn!("couldn't read recovery copy {}: {e}", entry.path.display()),
        }
    }

    /// Delete recovery entries the user chose not to recover.
    pub fn discard_recovered(&mut self, keys: &[String]) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(store) = &self.recovery {
                for entry in self.recovered.iter().filter(|e| keys.contains(&e.key)) {
                    if let Err(e) = store.remove(entry) {
                        log::warn!("couldn't remove recovery entry {}: {e}", entry.key);
                    }
                }
            }
            self.recovered.retain(|e| !keys.contains(&e.key));
        }
        #[cfg(target_arch = "wasm32")]
        let _ = keys;
    }

    /// Clean shutdown: documents were saved or discarded, so nothing needs recovering.
    pub fn shutdown_recovery(&mut self) {
        // The last try at a copy that couldn't be removed.
        #[cfg(not(target_arch = "wasm32"))]
        self.recovery_health.stale.clear(Vec::new());
        #[cfg(not(target_arch = "wasm32"))]
        if self.first_dirty().is_none()
            && let Some(store) = &self.recovery
        {
            for view in &self.views {
                if let Err(e) = store.discard(view.id.0) {
                    log::warn!("couldn't remove a recovery copy: {e}");
                }
            }
        }
    }
}

#[cfg(test)]
mod idle_tests {
    use super::*;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use craft::host::{AppInfo, Host, ManualJobs, ScriptedFiles};

    pub(super) struct TestDir(PathBuf);

    impl TestDir {
        /// A new folder of this test's own. The tests run on parallel threads of one process, and
        /// two can read the same clock time (it moves in microseconds on macOS), so a counter
        /// tells their folders apart; the time keeps runs of the process apart.
        pub(super) fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
            let path = std::env::temp_dir().join(format!("pdfcraft-idle-recovery-{}-{nonce}-{n}", std::process::id()));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }

        /// The folder.
        pub(super) fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TestDir {
        /// Remove the folder and what the test left in it.
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// An app whose services name `recovery` as the recovery folder (none: recovery is off), and
    /// the host's scripted files and manual jobs.
    pub(super) fn app_in(recovery: Option<&Path>) -> (PdfCraftApp, Arc<ScriptedFiles>, Arc<ManualJobs>) {
        let files = Arc::new(ScriptedFiles::new());
        let jobs = Arc::new(ManualJobs::new());
        let info = AppInfo { id: "pdfcraft", name: "PdfCraft", version: env!("CARGO_PKG_VERSION") };
        let host = Host::builder(info).jobs(jobs.clone()).files(files.clone()).build();
        let wake = craft::host::Wake::none();
        let clipboard = craft::platform::clipboard::Clipboard::new(craft::platform::clipboard::MemoryClipboard::default());
        let (intake, _) = craft::platform::open::FileIntake::new(wake.clone());
        let watch = craft::platform::watch::FileWatch::new(wake.clone());
        let services = crate::AppServices::new(wake, clipboard, recovery.map(Path::to_path_buf), None, intake, watch);
        (PdfCraftApp::with_host(Arc::new(host), services), files, jobs)
    }

    /// An install that isn't portable has a recovery folder where the platform takes it from the
    /// settings folder (macOS): the folder the old one named, so a copy left there stays and is
    /// offered. An environment without variables takes that same path on every platform.
    #[test]
    fn a_normal_install_keeps_its_recovery_folder_beside_the_settings() {
        use craft::platform::autosave::{RecoveryMeta, RecoveryStore};

        let dir = TestDir::new();
        let old = dir.path().join("PdfCraft").join("Recovery");
        let meta = RecoveryMeta { name: "work.pdf".into(), original: None, extension: "pdf".into(), revision: 1, protected: false };
        RecoveryStore::open(&old).unwrap().write(1, &meta, b"%PDF-1.7\n").unwrap();

        let used = super::prepare_recovery_dir(None, Some(old.clone()), |_| None).expect("a normal install has a recovery folder");
        assert_eq!(used, old);
        assert_eq!(RecoveryStore::open(used).unwrap().leftovers().len(), 1, "the earlier copy is still offered");
    }

    /// The copies in `dir`.
    fn copies(dir: &Path) -> Vec<PathBuf> {
        let read = std::fs::read_dir(dir).unwrap();
        read.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "pdf")).collect()
    }

    fn frame(app: &mut PdfCraftApp, ctx: &egui::Context, now: web_time::Instant) -> Duration {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.autosave_tick(ui.ctx(), now);
        });
        // Headless timer test: acknowledge texture uploads without a GPU backend.
        out.textures_delta.clear();
        out.viewport_output[&egui::ViewportId::ROOT].repaint_delay
    }

    /// #3923 (review on #4327): a copy that is not a regular file is refused before it is
    /// opened. The store lists a FIFO in the recovery folder as an entry, and reading it would
    /// hold the recovery until something wrote to it.
    #[cfg(unix)]
    #[test]
    fn a_snapshot_that_is_not_a_regular_file_is_refused_at_once() {
        use craft::platform::autosave::RecoveryStore;

        let dir = TestDir::new();
        let folder = dir.path().join("recovery");
        let meta = |name: &str| craft::platform::autosave::RecoveryMeta {
            name: name.into(),
            original: None,
            extension: "pdf".into(),
            revision: 1,
            protected: false,
        };
        let first = RecoveryStore::open(&folder).unwrap();
        first.write(1, &meta("fifo.pdf"), b"%PDF-1.7\n").unwrap();
        first.write(2, &meta("folder.pdf"), b"%PDF-1.7\n").unwrap();
        let fifo = folder.join(format!("{}.pdf", first.key(1)));
        let planted = folder.join(format!("{}.pdf", first.key(2)));
        std::fs::remove_file(&fifo).unwrap();
        match std::process::Command::new("mkfifo").arg(&fifo).status() {
            Ok(s) if s.success() => {}
            _ => return, // No mkfifo here: nothing to plant.
        }
        std::fs::remove_file(&planted).unwrap();
        std::fs::create_dir(&planted).unwrap();
        drop(first);
        let entries = RecoveryStore::open(&folder).unwrap().leftovers();
        assert_eq!(entries.len(), 2);
        for entry in entries {
            let (tx, rx) = std::sync::mpsc::channel();
            let path = entry.path.clone();
            std::thread::spawn(move || {
                let _ = tx.send(crate::open_worker::read_recovery_copy(&path).map(|b| b.len()));
            });
            let read = rx.recv_timeout(Duration::from_secs(5)).expect("the read returned instead of waiting on the FIFO");
            assert_eq!(read.map_err(|e| e.kind()), Err(std::io::ErrorKind::InvalidInput), "{}", entry.path.display());
        }
    }

    /// Check that an edit after autosave is not written before its deadline, is written at it
    /// into the same entry, and lets the window sleep after.
    #[test]
    fn second_edit_after_autosave_schedules_next_deadline_and_updates_snapshot() {
        let dir = TestDir::new();
        let (mut app, ..) = app_in(Some(&dir.path().join("recovery")));
        let folder = dir.path().join("recovery");
        let bytes = app.session.create_blank(200.0, 300.0, 1).unwrap();
        let id = app.session.open_new("Untitled.pdf", bytes).unwrap();
        let ctx = egui::Context::default();
        let base = web_time::Instant::now();
        frame(&mut app, &ctx, base);
        frame(&mut app, &ctx, base + Duration::from_secs(60));
        let entries = copies(&folder);
        assert_eq!(entries.len(), 1);
        let copy = entries[0].clone();
        let first = std::fs::read(&copy).unwrap();
        let mut delay = Duration::ZERO;
        for _ in 0..4 {
            delay = frame(&mut app, &ctx, base + Duration::from_secs(61));
        }
        assert_eq!(delay, Duration::MAX);

        app.session.apply(id, pdfcraft_engine::Edit::SetInfo { key: "Title".into(), value: "Second edit".into() }).unwrap();
        for _ in 0..4 {
            delay = frame(&mut app, &ctx, base + Duration::from_secs(75));
        }
        assert!(delay > Duration::ZERO && delay <= Duration::from_secs(45), "second edit wakes by 120 seconds: {delay:?}");
        assert_eq!(std::fs::read(&copy).unwrap(), first, "editing does not overwrite the snapshot before its deadline");
        frame(&mut app, &ctx, base + Duration::from_secs(119));
        assert_eq!(std::fs::read(&copy).unwrap(), first);
        frame(&mut app, &ctx, base + Duration::from_secs(120));
        assert_eq!(copies(&folder), std::slice::from_ref(&copy), "the same document replaces its existing snapshot");
        let second = std::fs::read(&copy).unwrap();
        assert_ne!(second, first);
        let mut recovered = pdfcraft_engine::Session::new();
        let restored = recovered.open("Snapshot.pdf", None, second.into(), None).unwrap();
        assert_eq!(recovered.get(restored).unwrap().info_value("Title"), Some("Second edit".into()));
        assert!(app.session.get(id).unwrap().dirty);
        for _ in 0..4 {
            delay = frame(&mut app, &ctx, base + Duration::from_secs(121));
        }
        assert_eq!(delay, Duration::MAX, "the second snapshot also lets the window sleep");
    }

    /// The interval chosen in Preferences times the next copy.
    #[test]
    fn a_longer_interval_waits_that_long_for_the_copy() {
        let dir = TestDir::new();
        let folder = dir.path().join("recovery");
        let (mut app, ..) = app_in(Some(&folder));
        app.set_autosave_minutes(5);
        let bytes = app.session.create_blank(200.0, 300.0, 1).unwrap();
        app.session.open_new("Untitled.pdf", bytes).unwrap();
        let ctx = egui::Context::default();
        let base = web_time::Instant::now();
        frame(&mut app, &ctx, base);
        frame(&mut app, &ctx, base + Duration::from_secs(299));
        assert!(copies(&folder).is_empty(), "not before five minutes");
        frame(&mut app, &ctx, base + Duration::from_secs(300));
        assert_eq!(copies(&folder).len(), 1);
    }

    /// Check that a clean document and a document with recovery disabled never schedule an autosave.
    #[test]
    fn clean_documents_and_disabled_recovery_do_not_schedule_autosave() {
        for recovery_enabled in [false, true] {
            let dir = TestDir::new();
            let folder = dir.path().join("recovery");
            let (mut app, ..) = app_in(recovery_enabled.then_some(folder.as_path()));
            let bytes = app.session.create_blank(200.0, 300.0, 1).unwrap();
            if recovery_enabled {
                app.session.open("Clean.pdf", None, bytes, None).unwrap();
            } else {
                app.session.open_new("Unsaved.pdf", bytes).unwrap();
            }
            let ctx = egui::Context::default();
            let base = web_time::Instant::now();
            let mut delay = Duration::ZERO;
            for _ in 0..4 {
                delay = frame(&mut app, &ctx, base + Duration::from_secs(15));
            }
            assert_eq!(delay, Duration::MAX);
        }
    }
}

#[cfg(test)]
mod sidecar_tests {
    use super::idle_tests::{TestDir, app_in};

    use crate::SaveTarget;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use std::time::Duration;

    /// #3923: a sidecar names a file the user can write (here, one that is not the document's).
    /// After Recover, Save asks where instead of writing that file; the file the user picks is
    /// the document's file from then on.
    #[test]
    fn the_first_save_after_recovering_asks_instead_of_writing_the_sidecars_path() {
        let _ctx = &egui::Context::default();
        let ctx = &egui::Context::default();
        let dir = TestDir::new();
        let folder = dir.path().join("recovery");
        let named = dir.path().join("named.pdf");
        std::fs::write(&named, b"someone else's file").unwrap();
        {
            let (mut crashed, ..) = app_in(Some(&folder));
            let bytes = crashed.session.create_blank(200.0, 300.0, 1).unwrap();
            crashed.open_bytes(ctx, "work.pdf", Some(named.to_string_lossy().into_owned()), bytes.to_vec()).unwrap();
            assert!(crashed.apply_edit(ctx, pdfcraft_engine::Edit::RotatePages { pages: vec![0], degrees: 90 }));
            crashed.autosave_now();
        }

        let (mut app, files, jobs) = app_in(Some(&folder));
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        assert_eq!(app.recovered.len(), 1);
        let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).build_eframe(move |cc| {
            crate::PdfCraftApp::install_runtime(&cc.egui_ctx);
            app
        });
        h.run_steps(4);
        h.get_by_label("Recover").click();
        for _ in 0..200 {
            jobs.run_all();
            h.step();
            if h.state().views.len() == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(h.state().views.len(), 1);
        let chosen = dir.path().join("chosen.pdf");
        files.queue(craft::host::Picked::Saved { path: chosen.clone(), file_type: None });

        assert!(!h.state_mut().save_active(ctx, SaveTarget::InPlace), "Save asks instead of writing the sidecar's path");
        for _ in 0..20 {
            jobs.run_all();
            h.step();
        }
        // Saves go through the host's files, which hold what is written in memory.
        assert!(files.file(&named).is_none(), "the named file is untouched");
        assert!(files.file(&chosen).expect("the save wrote the chosen file").starts_with(b"%PDF"), "the document went where the user chose");

        // The chosen file is the document's file now: the next Save writes it without asking.
        let ctx_h = h.ctx.clone();
        assert!(h.state_mut().apply_edit(&ctx_h, pdfcraft_engine::Edit::RotatePages { pages: vec![0], degrees: 90 }));
        assert!(h.state_mut().save_active(ctx, SaveTarget::InPlace));
    }
}
