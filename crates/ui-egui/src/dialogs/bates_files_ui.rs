//! Bates numbering ▸ Add to files…: numbers several files as one run, in list order, each file
//! starting after the last number of the one before. It writes numbered copies and never changes
//! the originals. Nothing is written unless every file can be numbered, and no copy replaces a
//! file. The numbering rules are the engine's ([`pdfcraft_engine::BatesFormat`]). The run works on the
//! host's job queue with a progress card and Cancel, so a long list doesn't hold the window.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use craft::host::{Files, PickRequest, Wake, WriteIntent};
use craft::theme::variant::Tone;
use craft::ui::contract::{Bind, Show as _};
use craft::ui::dialog::dialog_id;
use craft::ui::display::{Shade, Text};
use craft::ui::patterns::form_dialogs::{DialogFields, FieldValue, HostedParamDialog, Param, ParamDialog, ParamKind};
use pdfcraft_engine::{BATES_MAX_BYTES, BATES_MAX_FILES, BatesError, BatesFormat, EditError, Session};
use pdfcraft_render::OpenError;

use crate::notices::{self, ProgressKey, ProgressNotice};
use crate::{JobCount, PdfCraftApp};

/// The dialog's key.
const KEY: &str = "edit.bates_files";
/// The header and footer boxes, in [`BatesFormat::position`] order.
const POSITIONS: [&str; 6] = ["Top left", "Top center", "Top right", "Bottom left", "Bottom center", "Bottom right"];
/// Characters a copy name's ending can't hold on any desktop system.
const NOT_IN_NAMES: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

/// What the dialog's fields ask for.
struct Request {
    files: Vec<PathBuf>,
    format: BatesFormat,
    ending: String,
    /// Whether the copies go in a folder picked after OK, instead of beside each original.
    to_folder: bool,
}

impl Request {
    fn read(fields: &DialogFields) -> Self {
        let files = fields
            .list("files")
            .map(|items| items.iter().filter_map(|item| if let FieldValue::Text(path) = item { Some(PathBuf::from(path)) } else { None }).collect())
            .unwrap_or_default();
        let int = |key, default| fields.int(key).unwrap_or(default);
        let format = BatesFormat {
            start: u64::try_from(int("start", 1)).unwrap_or(0),
            digits: u8::try_from(int("digits", 6)).unwrap_or(0),
            prefix: fields.text("prefix").unwrap_or_default().to_owned(),
            suffix: fields.text("suffix").unwrap_or_default().to_owned(),
            position: fields.text("position").and_then(|p| p.parse().ok()).unwrap_or(5),
        };
        let ending = fields.text("ending").unwrap_or_default().to_owned();
        Request { files, format, ending, to_folder: fields.text("place") == Some("folder") }
    }

    /// Why OK can't run yet, if it can't.
    fn refusal(&self) -> Option<String> {
        if self.files.is_empty() {
            return Some(tl!("Add the files to number.").to_owned());
        }
        if self.files.len() > BATES_MAX_FILES {
            return Some(too_many());
        }
        if let Err(error) = self.format.check() {
            return Some(format_problem(&error));
        }
        if self.ending.contains(NOT_IN_NAMES) || self.ending.chars().any(char::is_control) {
            return Some(tl!("The name ending can't contain / \\ : * ? \" < > |").to_owned());
        }
        if self.ending.is_empty() && !self.to_folder {
            return Some(tl!("Copies beside the originals need a name ending, so they don't replace them.").to_owned());
        }
        None
    }
}

fn too_many() -> String {
    crate::i18n::fmt(tl!("A run numbers at most {n} files."), &[("n", &BATES_MAX_FILES.to_string())])
}

/// What is wrong with a format, in the UI language.
fn format_problem(error: &BatesError) -> String {
    match error {
        BatesError::Start => tl!("The start number must be at least 1.").to_owned(),
        BatesError::Digits => tl!("The number of digits must be from 1 to 12.").to_owned(),
        BatesError::Affix => tl!("The prefix and suffix can have at most 128 characters, and no # or >>.").to_owned(),
        BatesError::Position => tl!("Choose where the number goes.").to_owned(),
        BatesError::Count => too_many(),
        BatesError::NoPages(_) | BatesError::Overflow(_) => error.to_string(),
    }
}

/// The dialog over the values: OK waits for files and a format the Bates number can carry, and the
/// first number is shown as the page will.
fn dialog(fields: &mut DialogFields, open: Vec<PathBuf>) -> ParamDialog<'_> {
    let request = Request::read(fields);
    let refusal = request.refusal();
    let first = request.format.check().ok().map(|()| request.format.label(request.format.start));
    let positions = POSITIONS.iter().enumerate().map(|(i, name)| (i.to_string(), tl!(name).into())).collect();
    let places = vec![("beside".to_owned(), tl!("Beside each original").into()), ("folder".to_owned(), tl!("In a folder I choose").into())];
    let params = vec![
        Param::files("files", tl!("Files, numbered in this order")).open_files(open),
        Param::new("prefix", tl!("Prefix"), ParamKind::text("")),
        Param::new("start", tl!("Start number"), ParamKind::int(Some(1), None, 1)),
        Param::new("digits", tl!("Digits"), ParamKind::int(Some(1), Some(i64::from(pdfcraft_engine::BATES_MAX_DIGITS)), 6)),
        Param::new("suffix", tl!("Suffix"), ParamKind::text("")),
        Param::new("position", tl!("Position"), ParamKind::choice(positions, Some("5".into()))),
        Param::new("ending", tl!("Copy name ending"), ParamKind::text("_Bates")),
        Param::new("place", tl!("Save copies"), ParamKind::choice(places, Some("beside".into()))),
    ];
    let shown = refusal.clone();
    let mut dialog = ParamDialog::new(KEY, tl!("Add Bates Numbering to Files"), params)
        .values(Bind::bound(fields))
        .ok_label(tl!("Number").into())
        .ok_enabled(refusal.is_none())
        .below(move |ui, _| {
            if let Some(line) = &shown {
                Text::new(line.clone()).tone(Tone::Bad).show(ui);
            } else if let Some(first) = &first {
                Text::new(crate::i18n::fmt(tl!("The first page is numbered {label}."), &[("label", first)])).shade(Shade::Muted).show(ui);
            }
            Text::new(tl!("Numbered copies are written; the original files are not changed.")).show(ui);
        });
    if let Some(reason) = refusal {
        dialog = dialog.ok_reason(reason.into());
    }
    dialog
}

/// A file numbered and ready to write.
struct Numbered {
    target: PathBuf,
    bytes: Arc<Vec<u8>>,
}

/// The size of `path`, when it is a file on a disk this process can see.
fn size_on_disk(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().filter(std::fs::Metadata::is_file).map(|meta| meta.len())
}

/// The run's bytes after `read` and `len` more, if they stay within `max_bytes`.
fn within(read: u64, len: u64, max_bytes: u64) -> Option<u64> {
    read.checked_add(len).filter(|total| *total <= max_bytes)
}

fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned())
}

/// Where each copy goes: `<stem><ending>.pdf` beside its original, or in `folder`.
fn targets(files: &[PathBuf], ending: &str, folder: Option<&Path>) -> Vec<PathBuf> {
    files
        .iter()
        .map(|source| {
            let stem = source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            let dir = folder.map_or_else(|| source.parent().map(Path::to_path_buf).unwrap_or_default(), Path::to_path_buf);
            dir.join(format!("{stem}{ending}.pdf"))
        })
        .collect()
}

/// A path as compared for "the same file": letter case is ignored, as on Windows and macOS.
fn same_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

impl PdfCraftApp {
    /// Bates numbering ▸ Add to files…: the dialog, offering the open documents' files.
    pub(crate) fn open_bates_files(&mut self, ctx: &egui::Context) {
        let open: Vec<PathBuf> = self.session.docs().iter().filter_map(|d| d.path.as_ref().map(PathBuf::from)).collect();
        let dialog = HostedParamDialog::new(ctx, KEY, DialogFields::new(), move |fields| dialog(fields, open.clone()));
        crate::dialogs::host::open(self, dialog);
    }

    /// Takes the dialog's answer: Number writes the copies, after asking for the folder when they
    /// go in one.
    pub(crate) fn bates_files_pass(&mut self, _ctx: &egui::Context) {
        let Some(answer) = self.dialogs.take_by_id::<HostedParamDialog>(dialog_id(KEY)) else { return };
        let Some(result) = answer.ok() else { return };
        let request = Request::read(&result.fields);
        if let Some(reason) = request.refusal() {
            self.notify(reason);
            return;
        }
        if request.to_folder {
            let pick = PickRequest::folder("edit.bates_files").title(tl!("Choose a folder for the numbered copies"));
            self.pick_file(pick, None, move |app, _, picked| {
                if let Some(dir) = picked.first_path() {
                    app.start_bates_files(request, Some(dir));
                }
            });
        } else {
            self.start_bates_files(request, None);
        }
    }

    /// Numbers `request`'s files on the job queue, then writes the copies.
    fn start_bates_files(&mut self, request: Request, folder: Option<PathBuf>) {
        if self.bates_files_run.is_some() {
            self.notify_tr("Bates numbering is already running");
            return;
        }
        // A result nobody took is not this run's.
        while self.bates_files_jobs.try_recv().is_some() {}
        let progress = Arc::new(JobCount::default());
        progress.set(0, request.files.len().saturating_mul(STEPS_A_FILE));
        let (count, wake, host) = (progress.clone(), self.wake.clone(), self.host.clone());
        // The message is written on a worker thread: in the UI's language.
        let lang = crate::i18n::current();
        self.bates_files_jobs.submit((), Default::default(), move |_| {
            crate::i18n::set_current(lang);
            let run = Run { files: host.files(), count: &count, wake: &wake, total: request.files.len() };
            run.number_files(&request, folder.as_deref())
        });
        self.bates_files_run = Some(progress);
        self.post_bates_files_progress();
    }

    /// Stops the run at its next file. Copies already written stay.
    pub fn cancel_bates_files(&mut self) {
        let Some(run) = &self.bates_files_run else { return };
        run.cancel();
        self.post_bates_files_progress();
    }

    fn post_bates_files_progress(&mut self) {
        let Some(run) = &self.bates_files_run else { return };
        let (done, total) = run.read();
        let total = total.max(1);
        let cancelling = run.cancelled();
        let label = if cancelling {
            tl!("Cancelling…").to_string()
        } else {
            crate::i18n::fmt(tl!("Numbering files… step {d} of {t}"), &[("d", &(done + 1).min(total).to_string()), ("t", &total.to_string())])
        };
        let fraction = done.min(total) as f32 / total as f32;
        notices::set_progress(self, ProgressKey::BatesFiles, ProgressNotice { label, fraction, cancellable: !cancelling });
    }

    /// Shows the run's progress, and how it ended when it is done.
    pub(crate) fn poll_bates_files(&mut self) {
        let Some(progress) = self.bates_files_run.clone() else { return };
        if let Some(finished) = self.bates_files_jobs.try_recv() {
            self.bates_files_run = None;
            notices::end_progress(self, ProgressKey::BatesFiles);
            self.notify(finished.result);
            return;
        }
        if progress.take_change().is_some() {
            self.post_bates_files_progress();
        }
    }
}

/// The steps the progress card counts for each file: it is read, numbered and written.
const STEPS_A_FILE: usize = 3;

fn cancelled_before_writing() -> String {
    tl!("Bates numbering was cancelled. Nothing was written.").to_owned()
}

/// One run, on a worker thread.
struct Run<'a> {
    files: &'a dyn Files,
    count: &'a JobCount,
    wake: &'a Wake,
    /// How many files the run has.
    total: usize,
}

impl Run<'_> {
    /// Counts `done` steps as finished, or gives `false` once the run is cancelled.
    fn step(&self, done: usize) -> bool {
        self.count.set(done, self.total.saturating_mul(STEPS_A_FILE));
        self.wake.wake();
        !self.count.cancelled()
    }

    /// Numbers `request`'s files and writes the copies, or writes nothing and says why. Gives what
    /// to tell the user.
    fn number_files(&self, request: &Request, folder: Option<&Path>) -> String {
        let targets = targets(&request.files, &request.ending, folder);
        let numbered = self.refuse_targets(&request.files, &targets).and_then(|()| self.number_all(request, targets, BATES_MAX_BYTES));
        let (numbered, first, last) = match numbered {
            Ok(done) => done,
            Err(_) if self.count.cancelled() => return cancelled_before_writing(),
            Err(reason) => return crate::i18n::fmt(tl!("Nothing was numbered: {reason}"), &[("reason", &reason)]),
        };
        for (done, file) in numbered.iter().enumerate() {
            if !self.step(self.total.saturating_mul(2).saturating_add(done)) {
                return if done == 0 {
                    cancelled_before_writing()
                } else {
                    crate::i18n::fmt(
                        tl!("Bates numbering was cancelled. Copies already written: {n}. The rest were not written."),
                        &[("n", &done.to_string())],
                    )
                };
            }
            // Looked at again: the app stays in use while the run works, so a file can appear meanwhile.
            let written = if self.files.exists(&file.target) {
                Err(tl!("a file with that name appeared during the run").to_owned())
            } else {
                self.files.write(&file.target, &file.bytes, WriteIntent::SaveAs).map_err(|e| e.to_string())
            };
            if let Err(e) = written {
                let (n, total) = (done.to_string(), numbered.len().to_string());
                let args = [("n", n.as_str()), ("total", total.as_str()), ("name", &name_of(&file.target)), ("e", &e)];
                return crate::i18n::fmt(
                    if numbered.len() == 1 {
                        tl!("Wrote {n} of 1 numbered copy; couldn't write {name}: {e}")
                    } else {
                        tl!("Wrote {n} of {total} numbered copies; couldn't write {name}: {e}")
                    },
                    &args,
                );
            }
        }
        let n = numbered.len().to_string();
        let next = last.checked_add(1).map_or_else(|| tl!("none").to_owned(), |next| next.to_string());
        let (first, last) = (request.format.label(first), request.format.label(last));
        let args = [("n", n.as_str()), ("first", &first), ("last", &last), ("next", &next)];
        // The next number is what a following run starts from, so the series can go on.
        crate::i18n::fmt(tl!("Numbered {n} files from {first} to {last}. The next start number is {next}."), &args)
    }

    /// Refuses a copy that would land on an original, on another copy, or on a file that exists.
    fn refuse_targets(&self, files: &[PathBuf], targets: &[PathBuf]) -> Result<(), String> {
        let sources: HashSet<String> = files.iter().map(|p| same_key(p)).collect();
        let mut taken = HashSet::new();
        for target in targets {
            let name = name_of(target);
            if sources.contains(&same_key(target)) {
                return Err(crate::i18n::fmt(tl!("the copy {name} would replace an original"), &[("name", &name)]));
            }
            if !taken.insert(same_key(target)) {
                return Err(crate::i18n::fmt(tl!("two copies would be named {name}"), &[("name", &name)]));
            }
            if self.files.exists(target) {
                return Err(crate::i18n::fmt(tl!("{name} already exists"), &[("name", &name)]));
            }
        }
        Ok(())
    }

    /// Reads and numbers every file in a session of its own, so no tab opens, refusing the run once
    /// its sources come to more than `max_bytes`. Gives the copies and the run's first and last numbers.
    fn number_all(&self, request: &Request, targets: Vec<PathBuf>, max_bytes: u64) -> Result<(Vec<Numbered>, u64, u64), String> {
        let mut session = Session::new();
        let mut ids = Vec::with_capacity(request.files.len());
        let mut read = 0u64;
        for (index, source) in request.files.iter().enumerate() {
            if !self.step(index) {
                return Err(cancelled_before_writing());
            }
            ids.push(self.open_source(&mut session, source, &mut read, max_bytes)?);
        }
        let pages: Vec<usize> = ids.iter().map(|&id| session.get(id).map_or(0, |d| d.info.pages.len())).collect();
        let name = |index: usize| request.files.get(index).map(|p| name_of(p)).unwrap_or_default();
        let spans = request.format.spans(&pages).map_err(|error| match error {
            BatesError::NoPages(i) => crate::i18n::fmt(tl!("{name} has no pages"), &[("name", &name(i))]),
            BatesError::Overflow(i) => crate::i18n::fmt(tl!("the numbers run out at {name}"), &[("name", &name(i))]),
            other => other.to_string(),
        })?;
        let mut numbered = Vec::with_capacity(ids.len());
        for (index, ((&id, span), target)) in ids.iter().zip(&spans).zip(targets).enumerate() {
            let failed = |e: EditError| crate::i18n::fmt(tl!("couldn't number {name}: {e}"), &[("name", &name(index)), ("e", &e.to_string())]);
            if !self.step(self.total.saturating_add(index)) {
                return Err(cancelled_before_writing());
            }
            session.add_bates(id, &request.format, span.first).map_err(failed)?;
            let bytes = session.save_full_bytes(id).map_err(failed)?;
            session.check_save(id, &bytes).map_err(failed)?;
            numbered.push(Numbered { target, bytes });
        }
        let first = spans.first().map_or(request.format.start, |s| s.first);
        let last = spans.last().map_or(first, |s| s.last);
        Ok((numbered, first, last))
    }

    /// Opens `source` in `session`, refusing a file that can't be read, needs a password or is
    /// signed (numbering would break its signature), or that takes the run's bytes in `read` past
    /// `max_bytes`.
    fn open_source(&self, session: &mut Session, source: &Path, read: &mut u64, max_bytes: u64) -> Result<pdfcraft_engine::DocId, String> {
        let name = name_of(source);
        // The sources, their documents and the copies are all held until the copies are written.
        let too_big = || {
            let mb = (max_bytes / (1024 * 1024)).to_string();
            crate::i18n::fmt(tl!("the files come to more than {n} MB at {name}"), &[("n", &mb), ("name", &name)])
        };
        // A file on this machine's disk is measured before it is read, so an oversized one is
        // never loaded. A host with no such disk (the browser) is checked on the bytes it gives.
        if size_on_disk(source).is_some_and(|len| within(*read, len, max_bytes).is_none()) {
            return Err(too_big());
        }
        let bytes =
            self.files.read(source).map_err(|e| crate::i18n::fmt(tl!("couldn't read {name}: {e}"), &[("name", &name), ("e", &e.to_string())]))?;
        *read = u64::try_from(bytes.len()).ok().and_then(|len| within(*read, len, max_bytes)).ok_or_else(too_big)?;
        let id = session.open(name.clone(), None, Arc::new(bytes), None).map_err(|e| match e {
            OpenError::NeedsPassword | OpenError::WrongPassword => crate::i18n::fmt(tl!("{name} is password-protected"), &[("name", &name)]),
            other => crate::i18n::fmt(tl!("couldn't open {name}: {e}"), &[("name", &name), ("e", &other.to_string())]),
        })?;
        if session.get(id).is_some_and(pdfcraft_engine::Document::is_signed) {
            return Err(crate::i18n::fmt(tl!("{name} is signed, and numbering it would break the signature"), &[("name", &name)]));
        }
        Ok(id)
    }
}

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod tests {
    use craft::host::{Host, ScriptedFiles};

    use super::*;

    /// A request for `files` that passes every other check.
    fn request(files: Vec<PathBuf>) -> Request {
        let format = BatesFormat { start: 1, digits: 6, prefix: String::new(), suffix: String::new(), position: 5 };
        Request { files, format, ending: "_Bates".into(), to_folder: false }
    }

    /// The app over a host holding only `files` in memory.
    fn app(files: ScriptedFiles) -> PdfCraftApp {
        PdfCraftApp::for_unit_tests_on(Arc::new(Host::builder(crate::APP_INFO).files(Arc::new(files)).build()))
    }

    /// A file of `len` bytes named `name` in a folder of `test`'s own, with the folder.
    fn on_disk(test: &str, name: &str, len: usize) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("pdfcraft-bates-{test}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, vec![0u8; len]).unwrap();
        (dir, path)
    }

    /// Numbers `source` alone, refusing past `max_bytes`, and gives why it stopped.
    fn refusal_for(app: &PdfCraftApp, source: &Path, max_bytes: u64) -> String {
        let request = request(vec![source.to_path_buf()]);
        let targets = targets(&request.files, &request.ending, None);
        let run = Run { files: app.host.files(), count: &JobCount::default(), wake: &app.wake, total: 1 };
        run.number_all(&request, targets, max_bytes).err().expect("the run is refused")
    }

    #[test]
    fn a_run_of_more_files_than_the_cap_is_refused_before_anything_is_read() {
        let files = |n| (0..n).map(|i| PathBuf::from(format!("{i}.pdf"))).collect();
        assert_eq!(request(files(BATES_MAX_FILES)).refusal(), None, "a run of exactly the cap goes ahead");
        assert_eq!(request(files(BATES_MAX_FILES + 1)).refusal(), Some(too_many()));
    }

    #[test]
    fn a_file_on_disk_past_the_byte_cap_is_refused_without_being_read() {
        let (dir, big) = on_disk("past", "big.pdf", 64);
        // The host holds no bytes for the file, so reading it would fail with a different reason.
        let reason = refusal_for(&app(ScriptedFiles::new()), &big, 63);
        std::fs::remove_dir_all(dir).unwrap();
        assert!(reason.contains("more than") && reason.contains("big.pdf"), "{reason}");
    }

    #[test]
    fn a_file_on_disk_exactly_at_the_byte_cap_is_read() {
        let (dir, full) = on_disk("at", "full.pdf", 64);
        // Not a PDF: the run gets past the cap and stops at opening it.
        let reason = refusal_for(&app(ScriptedFiles::new().with_file(&full, [0u8; 64])), &full, 64);
        std::fs::remove_dir_all(dir).unwrap();
        assert!(reason.contains("couldn't open full.pdf"), "{reason}");
    }

    #[test]
    fn bytes_from_a_host_without_a_disk_are_held_to_the_cap_once_read() {
        let path = Path::new("not-on-disk").join("big.pdf");
        let reason = refusal_for(&app(ScriptedFiles::new().with_file(&path, [0u8; 64])), &path, 63);
        assert!(reason.contains("more than") && reason.contains("big.pdf"), "{reason}");
    }

    #[test]
    fn cancel_during_writing_keeps_the_copies_made_and_writes_no_more() {
        let sources: Vec<PathBuf> = ["a.pdf", "b.pdf", "c.pdf"].iter().map(|n| Path::new("case").join(n)).collect();
        let page = b"%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] >> endobj\ntrailer << /Root 1 0 R >>\n%%EOF";
        let files = Arc::new(sources.iter().fold(ScriptedFiles::new(), |files, path| files.with_file(path, page.to_vec())));
        let count = Arc::new(JobCount::default());
        // Cancel arrives as the second copy's step starts, after the first copy is on disk.
        let second_write = sources.len() * 2 + 1;
        let cancel = count.clone();
        let wake = Wake::new(move || {
            if cancel.read().0 == second_write {
                cancel.cancel();
            }
        });
        let run = Run { files: files.as_ref(), count: &count, wake: &wake, total: sources.len() };
        let message = run.number_files(&request(sources.clone()), None);
        assert_eq!(files.written(), vec![Path::new("case").join("a_Bates.pdf")], "{message}");
        assert!(message.contains("cancelled") && message.contains("already written: 1."), "{message}");
    }

    #[test]
    fn the_running_total_stops_at_the_cap_and_never_wraps() {
        assert_eq!(within(0, 64, 64), Some(64));
        assert_eq!(within(1, 64, 64), None);
        assert_eq!(within(u64::MAX, 1, u64::MAX), None);
    }
}
