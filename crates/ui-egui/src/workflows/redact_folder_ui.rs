//! Redact ▸ Redact files in a folder: the dialog (what to look for), the two folders, and the
//! background run with its progress card. The redaction is the engine's
//! ([`pdfcraft_engine::redact_folder`]); what happened to every file is written to a report in the
//! output folder, since a file that was not redacted, or has pages that could not be searched,
//! must not be missed.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use craft::host::PickRequest;
use craft::ui::contract::Bind;
use craft::ui::dialog::{DialogResult, dialog_id};
use craft::ui::patterns::form_dialogs::{DialogFields, FieldValue, HostedParamDialog, Param, ParamDialog, ParamKind};
use craft::ui::runtime::env::Label;
use pdfcraft_engine::redact_folder::{self, FileResult, Options, Outcome, Summary, Target};
use pdfcraft_engine::redact_keep::KEEP_MAX;
use pdfcraft_engine::{REDACT_PATTERNS, REDACTION_CODE_SETS, RedactPattern, RedactRegex, RedactionCodeSet, redact_word_list};

use super::job_count::JobCount;
use crate::PdfCraftApp;
use crate::notices::{self, ProgressKey, ProgressNotice};

const KEY: &str = "redact.folder";

/// What the dialog asked for.
#[derive(Clone, Debug)]
pub struct RedactFolderRequest {
    pub target: Target,
    pub recursive: bool,
    /// Also remove hidden information from the copies.
    pub remove_hidden: bool,
    /// Search scanned pages by text recognition too.
    pub recognize_scans: bool,
    /// Text drawn over each redaction; empty for none.
    pub overlay: String,
    /// Patterns and expressions only: letters or digits left readable at each end of a match.
    pub keep_first: usize,
    pub keep_last: usize,
}

/// A running redaction: the count the job and the progress card share.
pub struct RedactFolderRun {
    pub progress: Arc<JobCount>,
}

/// The letters or digits to keep readable in the field `key`; none for words and phrases.
fn kept(fields: &DialogFields, key: &str) -> usize {
    if !matches!(fields.text("mode"), Some("pattern" | "regex")) {
        return 0;
    }
    fields.int(key).map_or(0, |n| usize::try_from(n.max(0)).map_or(0, |n| n.min(KEEP_MAX)))
}

/// The field of the `i`th code of `set`.
fn code_key(set: RedactionCodeSet, i: usize) -> String {
    format!("code:{}:{i}", set.id)
}

/// The overlay text the fields give: what is typed, or the ticked codes of the chosen set, as
/// Redaction Tool Properties writes them. `None` when codes are asked for and none is ticked.
fn overlay_text(fields: &DialogFields) -> Option<String> {
    if fields.text("overlay_source") != Some("code") {
        return Some(fields.text("overlay").unwrap_or_default().trim().to_string());
    }
    let set = fields.text("code_set").and_then(RedactionCodeSet::from_id)?;
    let ticked = set.codes.iter().enumerate().filter(|(i, _)| fields.bool(&code_key(set, *i)) == Some(true));
    let picked: Vec<&str> = ticked.map(|(_, code)| *code).collect();
    set.overlay(&picked).ok().filter(|text| !text.is_empty())
}

fn params(fields: &DialogFields) -> Vec<Param> {
    let modes = vec![
        ("words".to_string(), tl!("Words or phrases").into()),
        ("pattern".to_string(), tl!("Pattern").into()),
        ("regex".to_string(), tl!("Regular expression").into()),
    ];
    let patterns = REDACT_PATTERNS.iter().map(|p| (p.id().to_string(), tl!(p.label()).into())).collect();
    // As in Find text and redact, only a pattern's or an expression's matches have ends to keep.
    let keep = |key: &str, label: &'static str| {
        Param::new(key, label, ParamKind::int(Some(0), Some(KEEP_MAX as i64), 0))
            .enabled_when_in("mode", [FieldValue::Text("pattern".into()), FieldValue::Text("regex".into())])
    };
    let keeping = kept(fields, "keep_first") > 0 || kept(fields, "keep_last") > 0;
    let sources = vec![("text".to_string(), tl!("Custom text:").into()), ("code".to_string(), tl!("Redaction code:").into())];
    let sets = REDACTION_CODE_SETS.iter().map(|s| (s.id.to_string(), s.name.into())).collect();
    // One tick box per code, shown for the chosen set only.
    let codes = REDACTION_CODE_SETS.iter().flat_map(|&set| {
        set.codes.iter().enumerate().map(move |(i, &code)| {
            Param::new(code_key(set, i), code, ParamKind::bool(false)).visible_when("overlay_source", "code").visible_when("code_set", set.id)
        })
    });
    let mut rows = vec![
        Param::new("mode", tl!("Redact"), ParamKind::radio(modes, Some("words".to_string()))),
        Param::new("words", tl!("Words or phrases, one per line"), ParamKind::text("")).multiline(4).visible_when("mode", "words"),
        Param::new("case", tl!("Case-sensitive"), ParamKind::bool(false)).visible_when("mode", "words"),
        Param::new("whole", tl!("Whole words only"), ParamKind::bool(false)).visible_when("mode", "words"),
        Param::new("pattern", tl!("Pattern"), ParamKind::choice(patterns, Some(RedactPattern::Ssn.id().to_string()))).visible_when("mode", "pattern"),
        // Without a limit of its own the box keeps the first 1,024 characters of a paste; whole, a
        // too-long expression is refused.
        Param::new("regex", tl!("Regular expression"), ParamKind::text("")).max_chars(usize::MAX).visible_when("mode", "regex"),
        keep("keep_first", tl!("Keep first characters readable")),
        keep("keep_last", tl!("Keep last characters readable")),
        Param::read_only_text(
            "keep_note",
            "",
            tl!("A match on or over a picture, such as on a scanned page, is redacted whole: nothing of it stays readable. A match with no more characters than are kept is not redacted. The report counts both."),
        )
        .full_width()
        .shown(keeping),
        Param::new("subfolders", tl!("Include subfolders"), ParamKind::bool(true)),
        Param::new("overlay_source", tl!("Overlay text source"), ParamKind::radio(sources, Some("text".to_string()))),
        Param::new("overlay", tl!("Text over each redaction (optional)"), ParamKind::text("")).visible_when("overlay_source", "text"),
        Param::new("code_set", tl!("Code set"), ParamKind::choice(sets, Some(REDACTION_CODE_SETS[0].id.to_string())))
            .visible_when("overlay_source", "code"),
    ];
    rows.extend(codes);
    rows.extend([
        Param::new("hidden", tl!("Also remove hidden information from the copies"), ParamKind::bool(false)),
        Param::new("scans", tl!("Search scanned pages by text recognition"), ParamKind::bool(true)),
    ]);
    rows
}

/// The request the fields describe, if they name something to look for.
fn request(fields: &DialogFields) -> Option<RedactFolderRequest> {
    let target = if fields.text("mode") == Some("regex") {
        Target::Regex(RedactRegex::new(fields.text("regex").unwrap_or_default(), None).ok()?)
    } else if fields.text("mode") == Some("pattern") {
        Target::Pattern(fields.text("pattern").and_then(RedactPattern::from_id).unwrap_or(RedactPattern::Ssn))
    } else {
        let words = redact_word_list(fields.text("words").unwrap_or_default()).ok()?;
        if words.is_empty() {
            return None;
        }
        Target::Words { words, case_sensitive: fields.bool("case").unwrap_or(false), whole_words: fields.bool("whole").unwrap_or(false) }
    };
    Some(RedactFolderRequest {
        target,
        recursive: fields.bool("subfolders").unwrap_or(true),
        remove_hidden: fields.bool("hidden").unwrap_or(false),
        recognize_scans: fields.bool("scans").unwrap_or(true),
        overlay: overlay_text(fields)?,
        keep_first: kept(fields, "keep_first"),
        keep_last: kept(fields, "keep_last"),
    })
}

/// Pages (0-based, ascending) as "1-3, 5".
fn page_list(pages: &[usize]) -> String {
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for &page in pages {
        match runs.last_mut() {
            Some((_, last)) if *last + 1 == page => *last = page,
            _ => runs.push((page, page)),
        }
    }
    let shown = |(a, b): (usize, usize)| if a == b { (a + 1).to_string() } else { format!("{}-{}", a + 1, b + 1) };
    runs.into_iter().map(shown).collect::<Vec<_>>().join(", ")
}

/// The report's lines: one per file, the ones that need a look first.
fn report(results: &[FileResult], summary: &Summary) -> String {
    let unsearched = |p: &[usize]| {
        if p.is_empty() {
            String::new()
        } else {
            let list = page_list(p);
            format!(" {}", crate::i18n::fmt(tl!("NOT SEARCHED, no text or an unread picture on page(s) {p}: check these by eye."), &[("p", &list)]))
        }
    };
    let read_scans = |p: &[usize]| {
        if p.is_empty() {
            String::new()
        } else {
            let list = page_list(p);
            format!(
                " {}",
                crate::i18n::fmt(tl!("Pictures on page(s) {p} searched by text recognition, which can miss: check these by eye."), &[("p", &list)])
            )
        }
    };
    let mut skipped = Vec::new();
    // Files whose copy still shows some matches, or lost a picture whole: read before the rest.
    let mut partly = Vec::new();
    let mut checked = Vec::new();
    for r in results {
        let name = r.path.display().to_string();
        match &r.outcome {
            Outcome::Skipped(why) => skipped.push(format!("{name}: {} {why}", tl!("NOT REDACTED:"))),
            Outcome::NoMatch { unsearched: p, recognized: r } => {
                checked.push(format!("{name}: {}{}{}", tl!("no match, no copy written."), unsearched(p), read_scans(r)))
            }
            Outcome::AllReadable { matches, unsearched: p, recognized: r } => {
                let why = crate::i18n::fmt(
                    tl!("every match ({n}) has no more characters than are kept, so no copy was written."),
                    &[("n", &matches.to_string())],
                );
                skipped.push(format!("{name}: {} {why}{}{}", tl!("NOT REDACTED:"), unsearched(p), read_scans(r)))
            }
            Outcome::Redacted { output, matches, still_holding, unsearched: p, recognized: r, left_readable, whole, whole_pictures } => {
                let mut line = format!(
                    "{name}: {}",
                    crate::i18n::fmt(tl!("{n} match(es) redacted into {o}."), &[("n", &matches.to_string()), ("o", &output.display().to_string())])
                );
                if *still_holding > 0 {
                    line.push(' ');
                    line.push_str(&crate::i18n::fmt(
                        tl!("{n} bookmark(s), comment(s), attachment(s) or metadata may still hold the text."),
                        &[("n", &still_holding.to_string())],
                    ));
                }
                if *left_readable > 0 {
                    line.push(' ');
                    line.push_str(&crate::i18n::fmt(
                        tl!("{n} match(es) NOT redacted: no more characters than are kept, so they stay readable."),
                        &[("n", &left_readable.to_string())],
                    ));
                }
                if *whole > 0 {
                    line.push(' ');
                    line.push_str(&crate::i18n::fmt(
                        tl!("{n} match(es) redacted whole, keeping nothing readable: on or over a picture, or found by text recognition only."),
                        &[("n", &whole.to_string())],
                    ));
                }
                if !whole_pictures.is_empty() {
                    line.push(' ');
                    line.push_str(&crate::marks_ui::pages_phrase(
                        whole_pictures,
                        tl!("A picture on page {pages} was removed whole because it couldn't be erased in part, which may include parts outside the marks. Check the copy."),
                        tl!(
                            "Pictures on pages {pages} were removed whole because they couldn't be erased in part, which may include parts outside the marks. Check the copy."
                        ),
                    ));
                }
                line.push_str(&unsearched(p));
                line.push_str(&read_scans(r));
                if *left_readable > 0 || !whole_pictures.is_empty() { partly.push(line) } else { checked.push(line) }
            }
        }
    }
    let mut out = Vec::new();
    if summary.cancelled {
        out.push(tl!("The run was cancelled: files not listed here were not looked at.").to_string());
    }
    if let Some(why) = &summary.unrecognized {
        out.push(crate::i18n::fmt(tl!("Scanned pages were not recognized, so they were not searched: {why}"), &[("why", why)]));
    }
    if summary.capped {
        out.push(tl!("The folder holds more than one run takes: files not listed here were not looked at.").to_string());
    }
    out.extend(skipped);
    out.extend(partly);
    out.extend(checked);
    out.join("\n") + "\n"
}

/// What the notice says when a run ends.
fn message(results: &[FileResult], summary: &Summary, report: Option<&Path>) -> String {
    let unsearched = results
        .iter()
        .filter(|r| {
            matches!(&r.outcome, Outcome::Redacted { unsearched, .. } | Outcome::NoMatch { unsearched, .. } | Outcome::AllReadable { unsearched, .. } if !unsearched.is_empty())
        })
        .count();
    let counts =
        [("r", summary.redacted.to_string()), ("m", summary.no_match.to_string()), ("s", summary.skipped.to_string()), ("u", unsearched.to_string())];
    let counts: Vec<(&str, &str)> = counts.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let mut out =
        crate::i18n::fmt(tl!("Redacted {r} file(s). No match: {m}. Not redacted: {s}. With pages that could not be searched: {u}."), &counts);
    if summary.cancelled {
        out = format!("{} {out}", tl!("Cancelled."));
    }
    let read = results
        .iter()
        .filter(|r| {
            matches!(&r.outcome, Outcome::Redacted { recognized, .. } | Outcome::NoMatch { recognized, .. } | Outcome::AllReadable { recognized, .. } if !recognized.is_empty())
        })
        .count();
    if read > 0 {
        out.push(' ');
        out.push_str(&crate::i18n::fmt(tl!("With scanned pages searched by recognition, to check by eye: {n}."), &[("n", &read.to_string())]));
    }
    let partly = results.iter().filter(|r| matches!(&r.outcome, Outcome::Redacted { left_readable, .. } if *left_readable > 0)).count();
    let whole: usize = results.iter().map(|r| if let Outcome::Redacted { whole, .. } = &r.outcome { *whole } else { 0 }).sum();
    let lost = results.iter().filter(|r| matches!(&r.outcome, Outcome::Redacted { whole_pictures, .. } if !whole_pictures.is_empty())).count();
    for (n, said) in [
        (lost, tl!("Copies with a picture removed whole, to check by eye: {n}.")),
        (summary.all_readable, tl!("Not redacted because every match is as short as what is kept: {n}.")),
        (partly, tl!("Copies with some matches left readable: {n}.")),
        (whole, tl!("Matches on pictures or scans redacted whole: {n}.")),
    ] {
        if n > 0 {
            out.push(' ');
            out.push_str(&crate::i18n::fmt(said, &[("n", &n.to_string())]));
        }
    }
    out.push(' ');
    match report {
        Some(path) => out.push_str(&crate::i18n::fmt(tl!("Details: {path}"), &[("path", &path.display().to_string())])),
        None => out.push_str(tl!("The report could not be written.")),
    }
    out
}

/// Write the report into `dir` under a name nothing there has yet.
fn write_report(dir: &Path, text: &str) -> Option<PathBuf> {
    for n in 1..=999 {
        let path = dir.join(if n == 1 { "redaction-report.txt".to_string() } else { format!("redaction-report ({n}).txt") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut file) => return file.write_all(text.as_bytes()).ok().map(|()| path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(_) => return None,
        }
    }
    None
}

/// The whole run, on a worker thread; the result is what the notice says.
fn run(folder: &Path, request: RedactFolderRequest, output: PathBuf, count: &JobCount, wake: &dyn Fn()) -> String {
    let options = Options {
        target: request.target,
        recursive: request.recursive,
        output,
        remove_hidden: request.remove_hidden,
        recognize_scans: request.recognize_scans,
        overlay: request.overlay,
        keep_first: request.keep_first,
        keep_last: request.keep_last,
    };
    let mut results = Vec::new();
    let done = redact_folder::redact_folder(folder, &options, &|| count.cancelled(), &mut |total, result| {
        results.push(result);
        count.set(results.len(), total.max(results.len()));
        wake();
    });
    match done {
        Err(e) => e,
        Ok(summary) if summary.files_found == 0 && results.is_empty() => tl!("There were no PDFs to redact.").to_string(),
        Ok(summary) => {
            let mut text = report(&results, &summary);
            if options.keep_first > 0 || options.keep_last > 0 {
                let kept = [("f", options.keep_first.to_string()), ("l", options.keep_last.to_string())];
                let said = crate::i18n::fmt(
                    tl!("Asked to keep the first {f} and last {l} letters or digits of each match readable."),
                    &[("f", &kept[0].1), ("l", &kept[1].1)],
                );
                text = format!("{said}\n{text}");
            }
            if options.remove_hidden {
                // Said first, so whoever reads the report knows the copies lost more than the words.
                text = format!("{}\n{text}", tl!("Hidden information was removed from the copies, and their form fields were flattened."));
            }
            let written = write_report(&options.output, &text);
            message(&results, &summary, written.as_deref())
        }
    }
}

impl PdfCraftApp {
    pub(crate) fn open_redact_folder(&mut self, ctx: &egui::Context) {
        if cfg!(target_arch = "wasm32") {
            self.notify_tr("Redacting a folder is not available in the browser");
            return;
        }
        let dialog = HostedParamDialog::new(ctx, KEY, DialogFields::new(), |fields| {
            let ready = request(fields).is_some();
            // An expression that can't be used says why, where it is typed.
            let refused = (fields.text("mode") == Some("regex"))
                .then(|| fields.text("regex").unwrap_or_default())
                .filter(|source| !source.is_empty())
                .and_then(|source| RedactRegex::new(source, None).err())
                .map(|e| e.to_string())
                // So does a word list over the limits.
                .or_else(|| {
                    (fields.text("mode") != Some("pattern") && fields.text("mode") != Some("regex"))
                        .then(|| redact_word_list(fields.text("words").unwrap_or_default()).err())
                        .flatten()
                        .map(crate::redact_ui::word_list_problem)
                })
                // Codes asked for and none ticked: say why Choose folders is off.
                .or_else(|| overlay_text(fields).is_none().then(|| tl!("Tick at least one redaction code.").to_string()));
            ParamDialog::new(KEY, tl!("Redact files in a folder"), params(fields))
                .values(Bind::bound(fields))
                .ok_label(Label::from(tl!("Choose folders")))
                .ok_enabled(ready)
                .footer_note(refused.unwrap_or_else(|| tl!(
                    "Next you choose the folder with the PDFs, then a folder for the redacted copies. Originals are not changed. Redaction cannot be undone in the copies. Removing hidden information takes metadata, comments, attachments, bookmarks, hidden text and layers, links and scripts from the copies, and flattens form fields."
                ).to_string()))
        });
        crate::dialogs::host::open(self, dialog);
    }

    pub(crate) fn redact_folder_pass(&mut self, _ctx: &egui::Context) {
        let Some(DialogResult::Ok(answer)) = self.dialogs.take_by_id::<HostedParamDialog>(dialog_id(KEY)) else { return };
        let Some(request) = request(&answer.fields) else { return };
        if self.redact_folder_run.is_some() {
            self.notify_tr("A folder is already being redacted");
            return;
        }
        let ask = PickRequest::folder("redact.folder.input").title(tl!("Choose the folder with the PDFs to redact").to_string());
        self.pick_first(ask, None, move |app, _, folder| {
            let ask = PickRequest::folder("redact.folder.output").title(tl!("Choose a folder for the redacted copies").to_string());
            app.pick_first(ask, None, move |app, _, output| app.run_redact_folder(folder, request, output));
        });
    }

    fn run_redact_folder(&mut self, folder: PathBuf, request: RedactFolderRequest, output: PathBuf) {
        if self.redact_folder_run.is_some() {
            self.notify_tr("A folder is already being redacted");
            return;
        }
        // A result nobody took is not this run's.
        while self.redact_folder_jobs.try_recv().is_some() {}
        let progress = Arc::new(JobCount::default());
        progress.set(0, 0);
        let (count, wake) = (progress.clone(), self.wake.clone());
        // The report and the message are written on a worker thread: in the UI's language.
        let lang = crate::i18n::current();
        self.redact_folder_jobs.submit((), Default::default(), move |_| {
            crate::i18n::set_current(lang);
            run(&folder, request, output, &count, &|| wake.wake())
        });
        self.redact_folder_run = Some(RedactFolderRun { progress });
        self.post_redact_folder_progress();
    }

    pub(crate) fn cancel_redact_folder(&mut self) {
        let Some(run) = &self.redact_folder_run else { return };
        run.progress.cancel();
        self.post_redact_folder_progress();
    }

    fn post_redact_folder_progress(&mut self) {
        let Some(run) = &self.redact_folder_run else { return };
        let (done, total) = run.progress.read();
        let cancelling = run.progress.cancelled();
        let label = if cancelling {
            tl!("Cancelling…").to_string()
        } else if total == 0 {
            tl!("Looking for PDFs…").to_string()
        } else {
            crate::i18n::fmt(tl!("Redacting files… {d} of {t} done"), &[("d", &done.min(total).to_string()), ("t", &total.to_string())])
        };
        let fraction = done.min(total) as f32 / total.max(1) as f32;
        notices::set_progress(self, ProgressKey::RedactFolder, ProgressNotice { label, fraction, cancellable: !cancelling });
    }

    pub(crate) fn poll_redact_folder(&mut self) {
        let Some(run) = self.redact_folder_run.as_ref() else { return };
        let progress = run.progress.clone();
        if let Some(finished) = self.redact_folder_jobs.try_recv() {
            self.redact_folder_run = None;
            notices::end_progress(self, ProgressKey::RedactFolder);
            self.notify(finished.result);
            return;
        }
        // A worker that ended without a result must not leave the card up for ever.
        let counts = self.redact_folder_jobs.counts();
        if counts.queued + counts.running + counts.finished == 0 {
            self.redact_folder_run = None;
            notices::end_progress(self, ProgressKey::RedactFolder);
            self.notify_tr("Redacting stopped unexpectedly. Check the output folder.");
            return;
        }
        if progress.take_change().is_some() {
            self.post_redact_folder_progress();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn page_runs_are_written_as_ranges() {
        assert_eq!(super::page_list(&[0, 1, 2, 4, 6, 7]), "1-3, 5, 7-8");
        assert_eq!(super::page_list(&[]), "");
    }
}
