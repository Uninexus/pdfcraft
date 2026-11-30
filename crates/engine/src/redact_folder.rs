//! Search and redact every PDF in a folder: each file with a match is redacted into a new file in
//! an output folder; the originals are only read.
//!
//! A redaction that misses something is worse than none, so a file is written only when the text
//! of every page could be read in full. Pages that draw a picture (scans, also under a stamp or
//! an earlier text layer) are searched by text recognition when asked, which can miss and
//! misread; they and pages with no text are named in the file's result so a person can check
//! them. Signed files, protected files and files that already hold
//! redaction marks are left alone with the reason.
//!
//! A built-in pattern or expression may leave the ends of each match readable (the last four
//! digits of a number, say), but only where the characters' places are known: a match on or over
//! a picture, or one only text recognition found, is covered whole and counted.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pdfcraft_render::{PageRenderer, PageText, RenderConfig, RenderRequest, RequestKind};

use crate::folder_search::{self, MAX_FILE_BYTES, MAX_FILES, SkipReason};
use crate::redact_keep::{KEEP_MAX, bounds, on_a_picture, picture_areas, trim_kept_ends};
use crate::{Edit, EditError, NewAnnotation, RedactPattern, RedactRegex, Session, Shape, Style, find_pattern, redacted_file_name};

/// What to redact.
#[derive(Clone, Debug)]
pub enum Target {
    /// Every occurrence of any of these words or phrases.
    Words { words: Vec<String>, case_sensitive: bool, whole_words: bool },
    /// Every match of a built-in pattern.
    Pattern(RedactPattern),
    /// Every match of a caller's regular expression.
    Regex(RedactRegex),
}

/// One run: what to redact, in which PDFs, and where the redacted copies go.
#[derive(Clone, Debug)]
pub struct Options {
    pub target: Target,
    /// Redact the PDFs of sub-folders too.
    pub recursive: bool,
    /// Where the redacted copies are written, in the same sub-folders as their originals.
    pub output: PathBuf,
    /// Also remove every category of hidden information ([`crate::HIDDEN`]) from the copies:
    /// metadata, attachments, comments, bookmarks, hidden text and layers, links and scripts,
    /// private data; form fields are flattened. A file it can't be done to gets no copy.
    pub remove_hidden: bool,
    /// Search the pictures of pages that draw any by text recognition too. The copies get no
    /// text layer: the words are only used to find what to black out.
    pub recognize_scans: bool,
    /// Text drawn over each redaction, such as an exemption code; empty for none. It may not
    /// hold what is being redacted.
    pub overlay: String,
    /// Patterns and expressions only: this many letters or digits at the start and end of each
    /// match stay readable, 0 to [`KEEP_MAX`]. A match with no more than that many is left as it
    /// is and counted; one whose characters can't be placed reliably is covered whole.
    pub keep_first: usize,
    pub keep_last: usize,
}

impl Options {
    fn keeps(&self) -> bool {
        self.keep_first > 0 || self.keep_last > 0
    }
}

/// Longest overlay text of a folder run, in characters.
pub const MAX_OVERLAY_CHARS: usize = 200;

/// Why `overlay` can't be used for `target`.
fn check_overlay(overlay: &str, target: &Target) -> Result<(), String> {
    if overlay.chars().count() > MAX_OVERLAY_CHARS {
        return Err(format!("the overlay text is longer than {MAX_OVERLAY_CHARS} characters"));
    }
    if overlay.chars().any(char::is_control) {
        return Err("the overlay text must be one line without control characters".into());
    }
    if let Some(c) = pdfcraft_fonts::first_undrawable(overlay) {
        return Err(format!("the overlay text has a character that can't be drawn ({})", c.escape_default()));
    }
    // As a page's text reads to a pattern: no invisible characters, and every space a plain one.
    let seen: Vec<char> = overlay
        .chars()
        .filter(|c| !matches!(c, '\u{ad}' | '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}'))
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .collect();
    let holds = match target {
        // Matched as pages are searched (invisible characters, spacing, ligatures and letter
        // case do not hide a word), and more strictly: any case, also inside a longer word.
        Target::Words { words, .. } => words.iter().any(|w| !pdfcraft_render::text::find_in_text(overlay, w, false, false, 1).is_empty()),
        Target::Pattern(pattern) => !find_pattern(*pattern, &seen).is_empty(),
        // An expression too busy to run on the overlay counts as matching it.
        Target::Regex(re) => re.find(&seen).map_or(true, |found| !found.is_empty()),
    };
    if holds {
        return Err("the overlay text holds what is being redacted, so every copy would show it".into());
    }
    Ok(())
}

/// What happened to one file.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// A redacted copy was written.
    Redacted {
        output: PathBuf,
        /// Matches redacted.
        matches: usize,
        /// Places (bookmarks, attachments, comments, metadata) that may still hold the text.
        still_holding: usize,
        /// Pages (0-based) with no text, which could not be searched.
        unsearched: Vec<usize>,
        /// Scanned pages (0-based) searched by text recognition only, which can miss.
        recognized: Vec<usize>,
        /// Matches NOT redacted: no more letters or digits than are kept readable.
        left_readable: usize,
        /// Matches covered whole although ends were to be kept: on or over a picture, or found
        /// by text recognition only.
        whole: usize,
        /// Pages (0-based) where a picture went whole from the copy, perhaps past the marks,
        /// because it couldn't be cleared in part ([`pdfcraft_redact::Report::whole_picture_pages`]).
        whole_pictures: Vec<usize>,
    },
    /// Matches were found, but each has no more letters or digits than are kept readable: nothing
    /// was redacted and nothing was written.
    AllReadable { matches: usize, unsearched: Vec<usize>, recognized: Vec<usize> },
    /// Nothing matched, so nothing was written. `unsearched` and `recognized` as above: a scan
    /// may still hold it.
    NoMatch { unsearched: Vec<usize>, recognized: Vec<usize> },
    /// The file was not redacted, and why.
    Skipped(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileResult {
    pub path: PathBuf,
    pub outcome: Outcome,
}

/// How a run went.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub files_found: usize,
    pub redacted: usize,
    pub no_match: usize,
    pub skipped: usize,
    /// Files with matches of which none was redacted ([`Outcome::AllReadable`]).
    pub all_readable: usize,
    /// The folder held more PDFs, or entries, than one run takes: some were never looked at.
    pub capped: bool,
    pub cancelled: bool,
    /// Why scanned pages were not recognized although asked, when they were not.
    pub unrecognized: Option<String>,
}

/// The recognition engines of one run, loaded at the first scanned page: `None` until then.
type Engines = Option<Result<crate::ocr::Recognizers, String>>;

/// Redact the PDFs of `folder` into `options.output`, calling `on_file` after each with the
/// number of PDFs found. `cancel` is asked between files and pages. Errors only when nothing can be run at all: nothing to look
/// for, a folder that cannot be listed or an output folder that cannot be made.
pub fn redact_folder(
    folder: &Path,
    options: &Options,
    cancel: &dyn Fn() -> bool,
    on_file: &mut dyn FnMut(usize, FileResult),
) -> Result<Summary, String> {
    if let Target::Words { words, .. } = &options.target
        && !words.iter().any(|w| !w.trim().is_empty())
    {
        return Err("there is nothing to look for: give at least one word or phrase".into());
    }
    if options.keeps() {
        if matches!(options.target, Target::Words { .. }) {
            return Err("only a pattern or regular expression can leave the ends of a match readable".into());
        }
        if options.keep_first > KEEP_MAX || options.keep_last > KEEP_MAX {
            return Err(format!("at most {KEEP_MAX} letters or digits can be left readable at each end"));
        }
    }
    check_overlay(&options.overlay, &options.target)?;
    let mut listing_options = folder_search::Options::new("-");
    listing_options.recursive = options.recursive;
    let listing = folder_search::list_pdfs(folder, &listing_options, cancel)?;
    std::fs::create_dir_all(&options.output).map_err(|e| format!("{}: {e}", options.output.display()))?;
    let root = folder.canonicalize().map_err(|e| format!("{}: {e}", folder.display()))?;
    let output = options.output.canonicalize().map_err(|e| format!("{}: {e}", options.output.display()))?;
    let mut summary = Summary {
        files_found: listing.files.len(),
        capped: listing.capped || listing.files.len() > MAX_FILES,
        cancelled: listing.cancelled,
        ..Summary::default()
    };
    let mut report = |summary: &mut Summary, path: PathBuf, outcome: Outcome| {
        match &outcome {
            Outcome::Redacted { .. } => summary.redacted += 1,
            Outcome::NoMatch { .. } => summary.no_match += 1,
            Outcome::Skipped(_) => summary.skipped += 1,
            Outcome::AllReadable { .. } => summary.all_readable += 1,
        }
        let found = summary.files_found;
        on_file(found, FileResult { path, outcome });
    };
    for (path, reason) in listing.skipped {
        report(&mut summary, path, Outcome::Skipped(reason.english()));
    }
    for (path, error) in listing.unlistable {
        report(&mut summary, path, Outcome::Skipped(error));
    }
    let mut engines: Engines = None;
    for path in listing.files.into_iter().take(MAX_FILES) {
        if summary.cancelled || cancel() {
            summary.cancelled = true;
            break;
        }
        // Copies from an earlier run into a folder inside this one are not redacted again.
        if output != root && path.canonicalize().is_ok_and(|p| p.starts_with(&output) && output.starts_with(&root)) {
            continue;
        }
        let relative = path.strip_prefix(folder).ok().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        // The folder as the caller named it: the canonical form is only for comparing.
        let destination = options.output.join(relative).join(redacted_file_name(&name));
        let outcome = match crate::guard(|| redact_file(&root, &path, &name, (&output, &destination), options, &mut engines, cancel)) {
            Ok(Some(outcome)) => outcome,
            Ok(None) => {
                summary.cancelled = true;
                break;
            }
            Err(panic) => Outcome::Skipped(SkipReason::Failed(panic).english()),
        };
        report(&mut summary, path, outcome);
    }
    summary.unrecognized = engines.and_then(Result::err);
    Ok(summary)
}

/// Redact one file into `destination`; `None` when cancelled.
fn redact_file(
    root: &Path,
    path: &Path,
    name: &str,
    to: (&Path, &Path),
    options: &Options,
    engines: &mut Engines,
    cancel: &dyn Fn() -> bool,
) -> Option<Outcome> {
    let (output, destination) = to;
    let skip = |why: &str| Some(Outcome::Skipped(why.into()));
    let bytes = match folder_search::read_capped(root, path, MAX_FILE_BYTES, u64::MAX) {
        Ok(bytes) => Arc::new(bytes),
        Err(folder_search::Fail::Skip(reason)) => return Some(Outcome::Skipped(reason.english())),
        Err(folder_search::Fail::Budget) => return skip("it is too large"),
    };
    // A session of its own, with the file's scripts off: nothing in it runs or is remembered.
    let mut session = Session::new();
    session.set_javascript(false);
    let id = match session.open(name, None, bytes, None) {
        Ok(id) => id,
        Err(e) => return Some(Outcome::Skipped(e.to_string())),
    };
    let doc = session.get(id)?;
    if doc.is_signed() {
        return skip("it is signed, and redacting it would break the signature");
    }
    if let Some(why) = &doc.read_only_reason {
        return Some(Outcome::Skipped(why.clone()));
    }
    if doc.redaction_marks() > 0 {
        return skip("it already holds redaction marks; apply or clear them first");
    }
    let mut renderer = PageRenderer::new(doc.bytes.clone(), RenderConfig { password: doc.password.as_deref().map(Arc::from), ..Default::default() });
    let pages = doc.info.pages.len();
    if pages == 0 || renderer.page_count() != pages {
        return skip("its pages could not be read");
    }
    let mut marks = Vec::new();
    let mut matches = 0usize;
    let mut kept = Kept::default();
    // Where a page's pictures are: only needed to keep the ends of matches readable.
    let areas = |doc: &crate::Document, page: usize| if options.keeps() { picture_areas(doc, page) } else { Some(Vec::new()) };
    let mut unsearched = Vec::new();
    // Pages that draw a picture: its words are not the page's text, whatever text the page has.
    let mut pictured = Vec::new();
    for (page, info) in doc.info.pages.iter().enumerate() {
        if cancel() {
            return None;
        }
        let rendered = renderer.render(RenderRequest { page, kind: RequestKind::Text, tile: None, scale: 1.0, tag: 0, preview: false });
        let Some(text) = rendered.text.filter(|t| rendered.error.is_none() && !t.truncated) else {
            return Some(Outcome::Skipped(format!(
                "the text of page {} could not be read in full, so a match there could be missed",
                page.saturating_add(1)
            )));
        };
        if doc.editor.as_ref().is_none_or(|e| pdfcraft_edit::draws_picture(&e.cos, page)) {
            pictured.push(page);
        }
        if text.glyphs.is_empty() {
            unsearched.push(page);
            continue;
        }
        let on = Page { number: page, info, text: &text, pictures: areas(doc, page), recognized: false };
        matches += match mark(&mut marks, &mut kept, on, options) {
            Ok(n) => n,
            Err(e) => return Some(Outcome::Skipped(e)),
        };
    }
    let mut recognized = Vec::new();
    if options.recognize_scans && !pictured.is_empty() {
        let found = match session.ocr_job(id, &pictured, scan_settings()) {
            Some(job) => match engines.get_or_insert_with(|| crate::ocr::recognizers(&job.settings)) {
                Ok(engines) => job.reading_every_word().run(engines, |_, _| !cancel()),
                Err(_) => Vec::new(),
            },
            None => Vec::new(),
        };
        if cancel() {
            return None;
        }
        if found.iter().any(|p| !p.words.is_empty()) {
            // Pages holding only the recognized words, to find where they are.
            let (bytes, config) = match words_only(session.get(id)?, &found) {
                Ok(copy) => copy,
                Err(e) => return Some(Outcome::Skipped(format!("its pictures could not be searched: {e}"))),
            };
            let mut reader = PageRenderer::new(bytes, config);
            for page in found.iter().filter(|p| !p.words.is_empty()).map(|p| p.page) {
                let rendered = reader.render(RenderRequest { page, kind: RequestKind::Text, tile: None, scale: 1.0, tag: 0, preview: false });
                let text = rendered.text.filter(|t| rendered.error.is_none() && !t.truncated);
                let (Some(text), Some(info)) = (text, session.get(id)?.info.pages.get(page)) else {
                    return Some(Outcome::Skipped(format!(
                        "the words recognized on page {} could not be read in full, so a match there could be missed",
                        page.saturating_add(1)
                    )));
                };
                let on = Page { number: page, info, text: &text, pictures: areas(session.get(id)?, page), recognized: true };
                matches += match mark(&mut marks, &mut kept, on, options) {
                    Ok(n) => n,
                    Err(e) => return Some(Outcome::Skipped(e)),
                };
            }
        }
        // A page recognition read counts as searched that way, unless it found nothing on a page
        // that has no text either: that one stays unsearched.
        for page in found.iter().filter(|p| p.skipped.is_none() && (!p.words.is_empty() || !unsearched.contains(&p.page))) {
            recognized.push(page.page);
        }
    }
    // A picture recognition did not read may hold what is looked for.
    unsearched.extend(pictured.iter().filter(|p| !recognized.contains(p)));
    unsearched.sort_unstable();
    unsearched.dedup();
    unsearched.retain(|p| !recognized.contains(p));
    if matches == 0 {
        return Some(match kept.left_readable {
            0 => Outcome::NoMatch { unsearched, recognized },
            matches => Outcome::AllReadable { matches, unsearched, recognized },
        });
    }
    // Pages with a picture painted through a pattern: redaction takes such a painting out whole.
    let painted = |doc: &crate::Document, page: usize| doc.editor.as_ref().is_none_or(|e| pdfcraft_edit::draws_pattern_picture(&e.cos, page));
    let before = session.get(id)?;
    let patterned: Vec<usize> = pictured.iter().copied().filter(|p| painted(before, *p)).collect();
    let applied = session
        .apply(id, Edit::Batch { label: "Mark for redaction".into(), edits: marks })
        .and_then(|_| session.apply(id, Edit::ApplyRedactions { pages: None }));
    if let Err(e) = applied {
        return Some(Outcome::Skipped(e.to_string()));
    }
    // Read now: the next edit's notices replace these.
    let whole_pictures = session.get(id)?.redaction_whole_pictures().to_vec();
    if options.remove_hidden {
        match session.apply(id, Edit::RemoveHidden { which: crate::HIDDEN.to_vec() }) {
            Ok(()) | Err(EditError::Redact(pdfcraft_redact::RedactError::NothingToApply)) => {}
            // Asked for and not done: no copy, rather than one that looks clean.
            Err(e) => return Some(Outcome::Skipped(format!("hidden information could not be removed: {e}"))),
        }
    }
    let after = session.get(id)?;
    if let Some(page) = patterned.iter().find(|p| !painted(after, **p)) {
        return Some(Outcome::Skipped(format!(
            "redacting page {} would remove its whole picture, which is painted through a pattern",
            page.saturating_add(1)
        )));
    }
    let still_holding = session.get(id)?.redaction_elsewhere().map_or(0, |left| left.total());
    // A clean rewrite, so no earlier revision keeps what was removed.
    let redacted = match if options.remove_hidden { session.save_full_bytes(id) } else { session.save_bytes(id) } {
        Ok(redacted) => redacted,
        Err(e) => return Some(Outcome::Skipped(e.to_string())),
    };
    match write_new(output, destination, &redacted) {
        Ok(()) => Some(Outcome::Redacted {
            output: destination.to_path_buf(),
            matches,
            still_holding,
            unsearched,
            recognized,
            left_readable: kept.left_readable,
            whole: kept.whole,
            whole_pictures,
        }),
        Err(e) => Some(Outcome::Skipped(format!("{}: {e}", destination.display()))),
    }
}

/// How far a box found by text recognition is widened on every side, as a share of its height:
/// recognized boxes can sit inside the ink.
const SCAN_PADDING: f32 = 0.2;

/// One page's text as it is searched: its own, or what recognition read on its pictures.
struct Page<'a> {
    number: usize,
    info: &'a pdfcraft_render::PageInfo,
    text: &'a PageText,
    /// Where the page's pictures are, in user space; `None` when that can't be told.
    pictures: Option<Vec<[f64; 4]>>,
    recognized: bool,
}

/// What keeping the ends of matches readable has come to in one file.
#[derive(Default)]
struct Kept {
    /// Matches left unmarked: no more letters or digits than are kept.
    left_readable: usize,
    /// Matches covered whole because the part to keep can't be placed reliably.
    whole: usize,
    /// Page and boxes of each whole match of a page's own text away from pictures, so that
    /// recognition reading the same words again leaves them as they were dealt with.
    typed: Vec<(usize, Vec<[f64; 4]>)>,
}

impl Kept {
    /// Whether every box of `found` lies in one typed match of `page`, give or take a line height.
    fn dealt_with(&self, page: usize, found: &[[f64; 4]]) -> bool {
        self.typed.iter().filter(|(on, _)| *on == page).any(|(_, typed)| {
            found.iter().all(|f| {
                typed.iter().any(|t| {
                    let slack = (t[2] - t[0]).min(t[3] - t[1]).max(0.0);
                    f[0] >= t[0] - slack && f[1] >= t[1] - slack && f[2] <= t[2] + slack && f[3] <= t[3] + slack
                })
            })
        })
    }
}

/// The boxes of `range` on `on`, widened by `padding` times their height.
fn quads_of(on: &Page<'_>, range: std::ops::Range<usize>, padding: f32) -> Vec<[f64; 8]> {
    on.text
        .line_rects(range)
        .into_iter()
        .map(|[x0, y0, x1, y1]| {
            let by = (y1 - y0).abs() * padding;
            on.info.view_rect_to_quad([x0 - by, y0 - by, x1 + by, y1 + by])
        })
        .collect()
}

/// Add a redaction mark over each match of the target on `on`, the boxes of recognized words
/// widened by [`SCAN_PADDING`]. Returns how many matches were at places not already marked; an
/// error when the page's matches can't all be taken, so the file is not marked only in part.
fn mark(marks: &mut Vec<Edit>, kept: &mut Kept, on: Page<'_>, options: &Options) -> Result<usize, String> {
    let page = on.number;
    let padding = if on.recognized { SCAN_PADDING } else { 0.0 };
    let mut new = 0;
    for range in found(on.text, &options.target).map_err(|e| format!("page {}: {e}", page.saturating_add(1)))? {
        let mut quads = quads_of(&on, range.clone(), padding);
        if quads.is_empty() {
            continue;
        }
        let mut whole = false;
        // The whole match, when only part of it is covered.
        let mut matched = Vec::new();
        if options.keeps() {
            let pictured = on_a_picture(&quads, on.pictures.as_deref());
            let unpadded: Vec<[f64; 4]> = quads_of(&on, range.clone(), 0.0).iter().map(bounds).collect();
            if pictured || (on.recognized && !kept.dealt_with(page, &unpadded)) {
                // Recognition too only estimates where characters are (see [`on_a_picture`]).
                whole = true;
            } else if on.recognized {
                continue;
            } else {
                kept.typed.push((page, unpadded));
                let Some(rest) = trim_kept_ends(on.text, range, options.keep_first, options.keep_last) else {
                    kept.left_readable += 1;
                    continue;
                };
                let rest = quads_of(&on, rest, padding);
                // Nothing to draw a box from would leave the match readable: cover it all.
                if rest.is_empty() {
                    whole = true;
                } else {
                    matched = std::mem::replace(&mut quads, rest);
                }
            }
        }
        // Marked all the same (the picture's box may reach further than the text's), but a place
        // already marked is one match, and its overlay text is drawn once.
        let again = quads.iter().all(|q| marks.iter().any(|m| covers(m, page, q)));
        if !again {
            new += 1;
            if whole {
                kept.whole += 1;
            }
        }
        let overlay = if again { String::new() } else { options.overlay.clone() };
        let shape = Shape::Redact { quads, overlay, look: Default::default(), matched };
        let style = Style::default_for(&shape);
        marks.push(Edit::AddAnnotation(NewAnnotation { page, shape, style, contents: String::new(), author: String::new() }));
    }
    Ok(new)
}

/// Whether the mark `edit` on `page` already covers the middle of `quad`.
fn covers(edit: &Edit, page: usize, quad: &[f64; 8]) -> bool {
    let Edit::AddAnnotation(NewAnnotation { page: on, shape: Shape::Redact { quads, .. }, .. }) = edit else { return false };
    let (x, y) = ((quad[0] + quad[2] + quad[4] + quad[6]) / 4.0, (quad[1] + quad[3] + quad[5] + quad[7]) / 4.0);
    *on == page
        && quads.iter().any(|q| {
            let xs = [q[0], q[2], q[4], q[6]];
            let ys = [q[1], q[3], q[5], q[7]];
            xs.iter().any(|v| *v <= x) && xs.iter().any(|v| *v >= x) && ys.iter().any(|v| *v <= y) && ys.iter().any(|v| *v >= y)
        })
}

/// How the pictures of a page are read for a search: whatever text the page has, comments left
/// out of the picture.
fn scan_settings() -> crate::ocr::OcrSettings {
    crate::ocr::OcrSettings { skip_text_pages: false, native_text_only: true, ..Default::default() }
}

/// A copy of `doc` whose pages in `found` hold only the recognized words, to search them
/// without the page's own text getting in the way. Never written to disk.
fn words_only(doc: &crate::Document, found: &[crate::ocr::OcrPage]) -> Result<(Arc<Vec<u8>>, RenderConfig), String> {
    let mut cos = doc.editor.as_ref().ok_or("the document can't be read")?.cos.clone();
    let pages = pdfcraft_model::pages(&cos);
    for page in found.iter().filter(|p| !p.words.is_empty()) {
        let object = pages.get(page.page).ok_or("a page is missing")?.obj;
        cos.update_dict(object, |d| {
            d.remove(b"Contents");
            d.remove(b"Annots");
        })
        .map_err(|e| e.to_string())?;
        crate::ocr::layer::add_text(&mut cos, page.page, &page.words).map_err(|e| e.to_string())?;
    }
    let bytes = pdfcraft_cos::write_incremental(&cos, &pdfcraft_cos::SaveOptions::default()).map_err(|e| e.to_string())?;
    Ok((Arc::new(bytes), doc.config.clone()))
}

/// The ranges of `text` that `target` names.
fn found(text: &PageText, target: &Target) -> Result<Vec<std::ops::Range<usize>>, String> {
    Ok(match target {
        Target::Pattern(pattern) => text.find_with(|chars| find_pattern(*pattern, chars)),
        Target::Words { words, case_sensitive, whole_words } => {
            words.iter().filter(|w| !w.trim().is_empty()).flat_map(|w| text.find_opts(w, *case_sensitive, *whole_words)).collect()
        }
        Target::Regex(re) => {
            let failure = std::cell::RefCell::new(None);
            let ranges = text.find_with(|chars| {
                re.find(chars).unwrap_or_else(|e| {
                    *failure.borrow_mut() = Some(e.to_string());
                    Vec::new()
                })
            });
            match failure.into_inner() {
                Some(e) => return Err(e),
                None => ranges,
            }
        }
    })
}

/// Write `bytes` to a file that must not exist yet, inside `output` (canonical): a link among
/// its sub-folders can't take the copy elsewhere. A partly written file is removed.
fn write_new(output: &Path, path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
        if !parent.canonicalize()?.starts_with(output) {
            return Err(std::io::Error::other("the folder leads outside the output folder"));
        }
    }
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    if written.is_err() {
        drop(file);
        let _ = std::fs::remove_file(path);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One page drawing `content`.
    fn pdf(content: &str) -> Vec<u8> {
        built(content, "", &[])
    }

    /// One page drawing `content`, with a tiling pattern `/P0` whose cell draws `cell`.
    fn patterned(content: &str, cell: &str) -> Vec<u8> {
        let pattern = format!(
            "<< /Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 612 792] /XStep 612 /YStep 792 /Resources << >> /Length {} >>
stream
{cell}
endstream",
            cell.len()
        );
        built(content, "/Pattern << /P0 6 0 R >>", &[pattern])
    }

    /// One page drawing `content`, with `resources` besides its font and the objects `more` from 6 on.
    fn built(content: &str, resources: &str, more: &[String]) -> Vec<u8> {
        let mut objs = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> {resources} >> >>"),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
        ];
        objs.extend_from_slice(more);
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

    fn says(text: &str) -> Vec<u8> {
        pdf(&format!("BT /F1 14 Tf 72 700 Td ({text}) Tj ET"))
    }

    #[test]
    fn only_matching_files_get_a_redacted_copy_and_originals_are_never_touched() {
        let dir = std::env::temp_dir().join(format!("pdfcraft-redact-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let secret = says("call Zebedee today");
        std::fs::write(dir.join("a.pdf"), &secret).unwrap();
        std::fs::write(dir.join("b.pdf"), says("nothing here")).unwrap();
        std::fs::write(dir.join("c.pdf"), pdf("0 0 100 100 re f")).unwrap();
        std::fs::write(dir.join("d.pdf"), b"not a PDF").unwrap();
        std::fs::write(dir.join("sub").join("e.pdf"), says("ZEBEDEE again")).unwrap();
        // Inside the folder being redacted: a second run must not redact the copies.
        let out = dir.join("out");
        let options = Options {
            target: Target::Words { words: vec!["zebedee".into()], case_sensitive: false, whole_words: false },
            recursive: true,
            output: out.clone(),
            remove_hidden: false,
            recognize_scans: false,
            overlay: String::new(),
            keep_first: 0,
            keep_last: 0,
        };
        let run = || {
            let mut results = Vec::new();
            let summary = redact_folder(&dir, &options, &|| false, &mut |_, r| results.push(r)).unwrap();
            (summary, results)
        };
        let (summary, results) = run();
        assert_eq!((summary.redacted, summary.no_match, summary.skipped), (2, 2, 1), "{results:?}");
        let of = |name: &str| &results.iter().find(|r| r.path.ends_with(name)).unwrap().outcome;
        assert!(matches!(of("c.pdf"), Outcome::NoMatch { unsearched, .. } if unsearched == &[0]), "a page without text is named");
        assert!(matches!(of("d.pdf"), Outcome::Skipped(_)));
        let copy = std::fs::read(out.join("a_Redacted.pdf")).unwrap();
        assert!(!copy.windows(8).any(|w| w.eq_ignore_ascii_case(b"Zebedee ")), "no earlier revision keeps the words");
        let mut session = Session::new();
        let id = session.open("x.pdf", None, Arc::new(copy.clone()), None).unwrap();
        let mut renderer = PageRenderer::new(session.get(id).unwrap().bytes.clone(), RenderConfig::default());
        let text = renderer.render(RenderRequest { page: 0, kind: RequestKind::Text, tile: None, scale: 1.0, tag: 0, preview: false }).text.unwrap();
        assert!(text.find_opts("zebedee", false, false).is_empty());
        assert!(!text.find_opts("today", false, false).is_empty(), "the rest of the line stays");
        assert!(out.join("sub").join("e_Redacted.pdf").exists());
        assert_eq!(std::fs::read(dir.join("a.pdf")).unwrap(), secret, "the original is untouched");

        // Again: the copies are not read as input, and none is overwritten.
        let (again, results) = run();
        assert_eq!((again.redacted, again.skipped), (0, 3), "{results:?}");
        assert_eq!(std::fs::read(out.join("a_Redacted.pdf")).unwrap(), copy);

        assert!(
            redact_folder(
                &dir,
                &Options { target: Target::Words { words: vec![" ".into()], case_sensitive: false, whole_words: false }, ..options.clone() },
                &|| false,
                &mut |_, _| {}
            )
            .is_err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hidden_information_goes_from_the_copies_when_asked() {
        let dir = std::env::temp_dir().join(format!("pdfcraft-redact-folder-hidden-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("in")).unwrap();
        // A title that says nothing of the word: redacting alone has no reason to touch it.
        let mut titled = Session::new();
        let id = titled.open("a.pdf", None, Arc::new(says("call Zebedee today")), None).unwrap();
        titled.apply(id, Edit::SetInfo { key: "Title".into(), value: "Client file".into() }).unwrap();
        std::fs::write(dir.join("in").join("a.pdf"), titled.save_bytes(id).unwrap().as_slice()).unwrap();
        let title = |remove_hidden: bool, out: &str| {
            let options = Options {
                target: Target::Words { words: vec!["zebedee".into()], case_sensitive: false, whole_words: false },
                recursive: false,
                output: dir.join(out),
                remove_hidden,
                recognize_scans: false,
                overlay: String::new(),
                keep_first: 0,
                keep_last: 0,
            };
            redact_folder(&dir.join("in"), &options, &|| false, &mut |_, _| {}).unwrap();
            let copy = std::fs::read(dir.join(out).join("a_Redacted.pdf")).unwrap();
            let gone = !copy.windows(11).any(|w| w == b"Client file");
            let mut s = Session::new();
            let id = s.open("x.pdf", None, Arc::new(copy), None).unwrap();
            (s.get(id).unwrap().info.title.clone(), gone)
        };
        assert_eq!(title(false, "kept").0.as_deref(), Some("Client file"));
        assert_eq!(title(true, "clean"), (None, true), "not even in an earlier revision");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A scanned page is searched by recognition: the word goes from the picture, the rest of
    /// the page stays readable, the copy gets no text layer and the page is named for a check.
    #[test]
    fn a_scanned_page_is_searched_by_text_recognition() {
        if crate::ocr::recognizers(&crate::ocr::OcrSettings::default()).is_err() {
            eprintln!("skipped: OCR models not installed");
            return;
        }
        let dir = std::env::temp_dir().join(format!("pdfcraft-redact-folder-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("in")).unwrap();
        // A typed page, drawn as a picture, as a scanner would.
        let mut s = Session::new();
        let id = s.open("typed.pdf", None, Arc::new(says("Invoice for Zebedee dated Friday")), None).unwrap();
        let mut exporter = crate::export::Exporter::new(s.get(id).unwrap());
        let mut pictures = Vec::new();
        exporter
            .images(&[0], 200.0, crate::export::ImageFormat::Png, |_, png| {
                pictures.push(("scan.png".to_string(), png));
                Ok(())
            })
            .unwrap();
        std::fs::write(dir.join("in").join("scan.pdf"), s.create_from_images(&pictures).unwrap().as_slice()).unwrap();
        let options = Options {
            target: Target::Words { words: vec!["zebedee".into()], case_sensitive: false, whole_words: false },
            recursive: false,
            output: dir.join("out"),
            remove_hidden: false,
            recognize_scans: true,
            overlay: String::new(),
            keep_first: 0,
            keep_last: 0,
        };
        let mut results = Vec::new();
        redact_folder(&dir.join("in"), &options, &|| false, &mut |_, r| results.push(r)).unwrap();
        assert!(
            matches!(&results[0].outcome, Outcome::Redacted { matches: 1, unsearched, recognized, .. } if unsearched.is_empty() && recognized == &[0]),
            "{results:?}"
        );
        let copy = std::fs::read(dir.join("out").join("scan_Redacted.pdf")).unwrap();
        let mut after = Session::new();
        let id = after.open("x.pdf", None, Arc::new(copy), None).unwrap();
        let mut renderer = PageRenderer::new(after.get(id).unwrap().bytes.clone(), RenderConfig::default());
        let text = renderer.render(RenderRequest { page: 0, kind: RequestKind::Text, tile: None, scale: 1.0, tag: 0, preview: false }).text.unwrap();
        assert!(text.glyphs.is_empty(), "no text layer is added to the copy");
        // Reading the copy again: the name is gone from the picture, its neighbours are not.
        let read = after.recognize_text(id, &[], crate::ocr::OcrSettings::default()).unwrap();
        let said: String = read.iter().flat_map(|p| &p.words).map(|w| w.text.to_lowercase()).collect::<Vec<_>>().join(" ");
        assert!(!said.contains("zeb") && said.contains("invoice") && said.contains("friday"), "{said}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A picture under typed text (a stamp, a header, an old text layer) is still searched, and
    /// without recognition such a page is named as unread.
    #[test]
    fn a_picture_on_a_page_with_text_is_searched_too() {
        if crate::ocr::recognizers(&crate::ocr::OcrSettings::default()).is_err() {
            eprintln!("skipped: OCR models not installed");
            return;
        }
        let dir = std::env::temp_dir().join(format!("pdfcraft-redact-folder-mixed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("in")).unwrap();
        let mut s = Session::new();
        let id = s.open("typed.pdf", None, Arc::new(says("Invoice for Zebedee dated Friday")), None).unwrap();
        let mut exporter = crate::export::Exporter::new(s.get(id).unwrap());
        let mut pictures = Vec::new();
        exporter
            .images(&[0], 200.0, crate::export::ImageFormat::Png, |_, png| {
                pictures.push(("scan.png".to_string(), png));
                Ok(())
            })
            .unwrap();
        let scan = s.create_from_images(&pictures).unwrap();
        // A header typed over the scan, as a scanner or a stamp adds one.
        let id = s.open("scan.pdf", None, scan, None).unwrap();
        let header = crate::HeaderFooter {
            text: ["Received".into(), String::new(), String::new(), String::new(), String::new(), String::new()],
            ..Default::default()
        };
        s.apply(id, Edit::AddHeaderFooter { pages: vec![0], settings: header, replace: false }).unwrap();
        std::fs::write(dir.join("in").join("scan.pdf"), s.save_bytes(id).unwrap().as_slice()).unwrap();
        let run = |recognize_scans: bool, out: &str| {
            let options = Options {
                target: Target::Words { words: vec!["zebedee".into()], case_sensitive: false, whole_words: false },
                recursive: false,
                output: dir.join(out),
                remove_hidden: false,
                recognize_scans,
                overlay: String::new(),
                keep_first: 0,
                keep_last: 0,
            };
            let mut results = Vec::new();
            redact_folder(&dir.join("in"), &options, &|| false, &mut |_, r| results.push(r)).unwrap();
            results.remove(0).outcome
        };
        let without = run(false, "plain");
        assert!(matches!(&without, Outcome::NoMatch { unsearched, .. } if unsearched == &[0]), "{without:?}");
        let with = run(true, "read");
        assert!(matches!(&with, Outcome::Redacted { matches: 1, recognized, .. } if recognized == &[0]), "{with:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A picture drawn inline, under typed text, counts as one: unread, its page is named.
    #[test]
    fn an_inline_picture_is_not_overlooked() {
        let dir = std::env::temp_dir().join(format!("pdfcraft-redact-folder-inline-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("in")).unwrap();
        let page = pdf("q 100 0 0 100 72 500 cm BI /W 1 /H 1 /BPC 8 /CS /G ID A EI Q BT /F1 14 Tf 72 700 Td (Received) Tj ET");
        std::fs::write(dir.join("in").join("a.pdf"), page).unwrap();
        let options = Options {
            target: Target::Words { words: vec!["zebedee".into()], case_sensitive: false, whole_words: false },
            recursive: false,
            output: dir.join("out"),
            remove_hidden: false,
            recognize_scans: false,
            overlay: String::new(),
            keep_first: 0,
            keep_last: 0,
        };
        let mut results = Vec::new();
        redact_folder(&dir.join("in"), &options, &|| false, &mut |_, r| results.push(r)).unwrap();
        assert!(matches!(&results[0].outcome, Outcome::NoMatch { unsearched, .. } if unsearched == &[0]), "{results:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A picture painted through a tiling pattern counts as one: unread, its page is named, and a
    /// match over it is covered whole.
    #[test]
    fn a_picture_in_a_tiling_pattern_is_not_overlooked() {
        let cell = "q 612 0 0 792 0 0 cm BI /W 1 /H 1 /BPC 8 /CS /G ID A EI Q";
        let page = "/Pattern cs /P0 scn 0 0 612 792 re f 0 g BT /F1 14 Tf 72 700 Td (SSN 123-45-6789) Tj ET";
        let dir = folder_with("pattern", &patterned(page, cell));
        let mut options = last_four(&dir, "out", false);
        options.target = Target::Words { words: vec!["zebedee".into()], case_sensitive: false, whole_words: false };
        options.keep_last = 0;
        let (_, outcome) = only(&dir, &options);
        assert!(matches!(&outcome, Outcome::NoMatch { unsearched, .. } if unsearched == &[0]), "{outcome:?}");
        let mut s = Session::new();
        let id = s.open("a.pdf", None, Arc::new(patterned(page, cell)), None).unwrap();
        assert_eq!(picture_areas(s.get(id).unwrap(), 0), None, "where it paints is not known, so no match is cut");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A match in the text over a pattern-painted picture would take the whole painting with it: no
    /// copy is written, and the reason says so.
    #[test]
    fn a_copy_that_would_lose_a_pattern_painted_picture_is_not_written() {
        let cell = "q 612 0 0 792 0 0 cm BI /W 1 /H 1 /BPC 8 /CS /G ID A EI Q";
        let page = "/Pattern cs /P0 scn 0 0 612 792 re f 0 g BT 3 Tr /F1 14 Tf 72 700 Td (call Zebedee today) Tj ET";
        let dir = folder_with("pattern-lost", &patterned(page, cell));
        let mut options = last_four(&dir, "out", false);
        options.target = Target::Words { words: vec!["zebedee".into()], case_sensitive: false, whole_words: false };
        options.keep_last = 0;
        let (summary, outcome) = only(&dir, &options);
        assert!(matches!(&outcome, Outcome::Skipped(why) if why.contains("pattern")), "{outcome:?}");
        assert_eq!((summary.redacted, summary.skipped), (0, 1));
        assert!(!dir.join("out").join("a_Redacted.pdf").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Recognition reads a scan painted through a tiling pattern. Redacting can't blank part of a
    /// pattern's cell and would take the whole painting out, so no copy is written.
    #[test]
    fn a_scan_in_a_tiling_pattern_is_searched_by_text_recognition() {
        if crate::ocr::recognizers(&crate::ocr::OcrSettings::default()).is_err() {
            eprintln!("skipped: OCR models not installed");
            return;
        }
        // A typed page's pixels, drawn only by the pattern's cell.
        let shot = PageRenderer::new(Arc::new(says("Invoice for Zebedee dated Friday")), RenderConfig::default()).render(RenderRequest {
            page: 0,
            scale: 2.0,
            ..Default::default()
        });
        let hex: String = shot.rgba.as_chunks::<4>().0.iter().map(|p| format!("{:02x}", p[0])).collect();
        let image = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /ASCIIHexDecode /Length {} >>
stream
{hex}>
endstream",
            shot.width,
            shot.height,
            hex.len() + 1
        );
        let cell = "q 612 0 0 792 0 0 cm /Im Do Q";
        let pattern = format!(
            "<< /Type /Pattern /PatternType 1 /PaintType 1 /TilingType 1 /BBox [0 0 612 792] /XStep 612 /YStep 792 /Resources << /XObject << /Im 7 0 R >> >> /Length {} >>
stream
{cell}
endstream",
            cell.len()
        );
        let scan = built("/Pattern cs /P0 scn 0 0 612 792 re f", "/Pattern << /P0 6 0 R >>", &[pattern, image]);
        let dir = folder_with("pattern-read", &scan);
        let mut options = last_four(&dir, "out", true);
        options.keep_last = 0;
        let words = |word: &str| Target::Words { words: vec![word.into()], case_sensitive: false, whole_words: false };
        options.target = words("zebedee");
        let (_, outcome) = only(&dir, &options);
        assert!(matches!(&outcome, Outcome::Skipped(why) if why.contains("pattern")), "{outcome:?}");
        assert!(!dir.join("out").join("a_Redacted.pdf").exists());
        // Nothing found: the page was read, not passed over.
        options.target = words("quartz");
        let (_, outcome) = only(&dir, &options);
        assert!(matches!(&outcome, Outcome::NoMatch { unsearched, recognized } if unsearched.is_empty() && recognized == &[0]), "{outcome:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The overlay text is drawn on the copy where the word was, and may not repeat the word.
    #[test]
    fn overlay_text_marks_each_redaction_and_may_not_repeat_the_word() {
        let dir = std::env::temp_dir().join(format!("pdfcraft-redact-folder-overlay-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("in")).unwrap();
        std::fs::write(dir.join("in").join("a.pdf"), says("call Zebedee today")).unwrap();
        let mut options = Options {
            target: Target::Words { words: vec!["zebedee".into()], case_sensitive: false, whole_words: false },
            recursive: false,
            output: dir.join("out"),
            remove_hidden: false,
            recognize_scans: false,
            overlay: "(b)(6)".into(),
            keep_first: 0,
            keep_last: 0,
        };
        redact_folder(&dir.join("in"), &options, &|| false, &mut |_, _| {}).unwrap();
        let copy = std::fs::read(dir.join("out").join("a_Redacted.pdf")).unwrap();
        let mut s = Session::new();
        let id = s.open("x.pdf", None, Arc::new(copy), None).unwrap();
        let mut renderer = PageRenderer::new(s.get(id).unwrap().bytes.clone(), RenderConfig::default());
        let text = renderer.render(RenderRequest { page: 0, kind: RequestKind::Text, tile: None, scale: 1.0, tag: 0, preview: false }).text.unwrap();
        assert!(!text.find_opts("(b)(6)", false, false).is_empty() && text.find_opts("zebedee", false, false).is_empty());

        options.output = dir.join("never");
        // The word in another case, with an invisible character in the list or in the overlay;
        // and a character no face here draws.
        let hidden = "Zebe\u{ad}dee";
        for (word, overlay) in [("zebedee", "Mr ZEBEDEE"), (hidden, "Zebedee"), ("zebedee", hidden), ("zebedee", "\u{2192}")] {
            options.target = Target::Words { words: vec![word.into()], case_sensitive: true, whole_words: true };
            options.overlay = overlay.into();
            assert!(redact_folder(&dir.join("in"), &options, &|| false, &mut |_, _| {}).is_err(), "{word:?} {overlay:?}");
        }
        assert!(!options.output.exists(), "refused before anything is written");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A caller's expression is searched for in each file, and an overlay it matches is refused.
    #[test]
    fn a_regular_expression_is_redacted_across_a_folder() {
        let dir = std::env::temp_dir().join(format!("pdfcraft-redact-folder-regex-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("in")).unwrap();
        std::fs::write(dir.join("in").join("a.pdf"), says("Case CV-2026-00417 is open")).unwrap();
        let mut options = Options {
            target: Target::Regex(RedactRegex::new(r"CV-\d{4}-\d{5}", None).unwrap()),
            recursive: false,
            output: dir.join("out"),
            remove_hidden: false,
            recognize_scans: false,
            overlay: String::new(),
            keep_first: 0,
            keep_last: 0,
        };
        let summary = redact_folder(&dir.join("in"), &options, &|| false, &mut |_, _| {}).unwrap();
        assert_eq!(summary.redacted, 1);
        let copy = std::fs::read(dir.join("out").join("a_Redacted.pdf")).unwrap();
        let mut s = Session::new();
        let id = s.open("x.pdf", None, Arc::new(copy), None).unwrap();
        let said = crate::export::Exporter::new(s.get(id).unwrap()).text_of(&[0]).unwrap();
        assert!(!said.contains("00417") && said.contains("is open"), "{said}");

        options.output = dir.join("never");
        for (expression, overlay) in [(r"CV-\d{4}-\d{5}", "see CV-2000-00001"), ("John Smith", "John\u{a0}Smith")] {
            options.target = Target::Regex(RedactRegex::new(expression, None).unwrap());
            options.overlay = overlay.into();
            assert!(redact_folder(&dir.join("in"), &options, &|| false, &mut |_, _| {}).is_err(), "{overlay:?}");
        }
        assert!(!options.output.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The options of a run that keeps the last four digits of each Social Security number.
    fn last_four(dir: &Path, out: &str, recognize_scans: bool) -> Options {
        Options {
            target: Target::Pattern(RedactPattern::Ssn),
            recursive: false,
            output: dir.join(out),
            remove_hidden: false,
            recognize_scans,
            overlay: String::new(),
            keep_first: 0,
            keep_last: 4,
        }
    }

    /// The only file of `dir`/in redacted with `options`.
    fn only(dir: &Path, options: &Options) -> (Summary, Outcome) {
        let mut results = Vec::new();
        let summary = redact_folder(&dir.join("in"), options, &|| false, &mut |_, r| results.push(r)).unwrap();
        assert_eq!(results.len(), 1, "{results:?}");
        (summary, results.remove(0).outcome)
    }

    fn said_by(copy: &Path) -> String {
        let mut s = Session::new();
        let id = s.open("x.pdf", None, Arc::new(std::fs::read(copy).unwrap()), None).unwrap();
        crate::export::Exporter::new(s.get(id).unwrap()).text_of(&[0]).unwrap()
    }

    fn folder_with(name: &str, file: &[u8]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pdfcraft-redact-folder-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("in")).unwrap();
        std::fs::write(dir.join("in").join("a.pdf"), file).unwrap();
        dir
    }

    /// The ends of a match stay readable and nothing else of it does; a match too short for that
    /// is counted, and a file holding only such matches is not reported as redacted.
    #[test]
    fn the_ends_of_a_match_can_stay_readable() {
        let dir = folder_with("keep", &says("SSN 123-45-6789 on file"));
        let mut options = last_four(&dir, "out", false);
        let (summary, outcome) = only(&dir, &options);
        assert!(matches!(outcome, Outcome::Redacted { matches: 1, left_readable: 0, whole: 0, .. }), "{outcome:?}");
        assert_eq!(summary.redacted, 1);
        let said = said_by(&dir.join("out").join("a_Redacted.pdf"));
        assert!(said.contains("6789") && said.contains("on file"), "{said}");
        assert!(!said.contains("123") && !said.contains("45"), "{said}");

        // One match long enough to cut, one not: both are counted.
        std::fs::write(dir.join("in").join("a.pdf"), says("ids ID-123456 and ID-9")).unwrap();
        options.target = Target::Regex(RedactRegex::new(r"ID-\d+", None).unwrap());
        options.output = dir.join("some");
        let (_, outcome) = only(&dir, &options);
        assert!(matches!(outcome, Outcome::Redacted { matches: 1, left_readable: 1, .. }), "{outcome:?}");

        // Every match as short as what is kept: no copy, and neither "redacted" nor "no match".
        options.keep_last = 8;
        options.output = dir.join("none");
        let (summary, outcome) = only(&dir, &options);
        assert!(matches!(outcome, Outcome::AllReadable { matches: 2, .. }), "{outcome:?}");
        assert_eq!((summary.redacted, summary.no_match, summary.all_readable), (0, 0, 1));
        assert!(!dir.join("none").join("a_Redacted.pdf").exists());

        // Nothing to keep for typed words, and no more than the most that can be kept.
        options.output = dir.join("never");
        let words = Target::Words { words: vec!["ids".into()], case_sensitive: false, whole_words: false };
        for bad in [Options { target: words, ..options.clone() }, Options { keep_first: KEEP_MAX + 1, ..options.clone() }] {
            assert!(redact_folder(&dir.join("in"), &bad, &|| false, &mut |_, _| {}).is_err(), "{bad:?}");
        }
        assert!(!options.output.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A match on or over a picture is covered whole, since where its characters are is not
    /// known; a picture elsewhere on the page changes nothing.
    #[test]
    fn a_match_over_a_picture_is_redacted_whole() {
        let page = |at: &str| pdf(&format!("q {at} cm BI /W 1 /H 1 /BPC 8 /CS /G ID A EI Q BT /F1 14 Tf 72 700 Td (SSN 123-45-6789) Tj ET"));
        let dir = folder_with("keep-pictured", &page("400 0 0 60 50 680"));
        // Hidden information goes after the redaction, which must not lose what the latter said.
        let (_, outcome) = only(&dir, &Options { remove_hidden: true, ..last_four(&dir, "under", false) });
        assert!(matches!(&outcome, Outcome::Redacted { matches: 1, whole: 1, whole_pictures, .. } if whole_pictures == &[0]), "{outcome:?}");
        let said = said_by(&dir.join("under").join("a_Redacted.pdf"));
        assert!(said.contains("SSN") && !said.contains("6789") && !said.contains("123"), "{said}");

        std::fs::write(dir.join("in").join("a.pdf"), page("40 0 0 40 500 40")).unwrap();
        let (_, outcome) = only(&dir, &last_four(&dir, "apart", false));
        assert!(matches!(&outcome, Outcome::Redacted { matches: 1, whole: 0, whole_pictures, .. } if whole_pictures.is_empty()), "{outcome:?}");
        assert!(said_by(&dir.join("apart").join("a_Redacted.pdf")).contains("6789"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With recognition on, typed text read again beside a small picture keeps its ends, and a
    /// scan's match is covered whole.
    #[test]
    fn recognition_covers_scanned_matches_whole_and_leaves_typed_ones_as_cut() {
        if crate::ocr::recognizers(&crate::ocr::OcrSettings::default()).is_err() {
            eprintln!("skipped: OCR models not installed");
            return;
        }
        let logo = "q 40 0 0 40 500 40 cm BI /W 1 /H 1 /BPC 8 /CS /G ID A EI Q BT /F1 14 Tf 72 700 Td (Number 123-45-6789 on file) Tj ET";
        let dir = folder_with("keep-read", &pdf(logo));
        let (_, outcome) = only(&dir, &last_four(&dir, "typed", true));
        assert!(
            matches!(&outcome, Outcome::Redacted { matches: 1, whole: 0, left_readable: 0, recognized, .. } if recognized == &[0]),
            "{outcome:?}"
        );
        assert!(said_by(&dir.join("typed").join("a_Redacted.pdf")).contains("6789"));

        let mut s = Session::new();
        let id = s.open("typed.pdf", None, Arc::new(says("Number 123-45-6789 on file")), None).unwrap();
        let mut exporter = crate::export::Exporter::new(s.get(id).unwrap());
        let mut pictures = Vec::new();
        exporter
            .images(&[0], 200.0, crate::export::ImageFormat::Png, |_, png| {
                pictures.push(("scan.png".to_string(), png));
                Ok(())
            })
            .unwrap();
        std::fs::write(dir.join("in").join("a.pdf"), s.create_from_images(&pictures).unwrap().as_slice()).unwrap();
        let (_, outcome) = only(&dir, &last_four(&dir, "scan", true));
        assert!(matches!(outcome, Outcome::Redacted { matches: 1, whole: 1, .. }), "{outcome:?}");
        let copy = std::fs::read(dir.join("scan").join("a_Redacted.pdf")).unwrap();
        let id = s.open("copy.pdf", None, Arc::new(copy), None).unwrap();
        let read = s.recognize_text(id, &[], crate::ocr::OcrSettings::default()).unwrap();
        let said = read.iter().flat_map(|p| &p.words).map(|w| w.text.to_lowercase()).collect::<Vec<_>>().join(" ");
        assert!(said.contains("number") && said.contains("file"), "{said}");
        assert!(!said.contains("6789") && !said.contains("123"), "{said}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Keeping the ends readable covers only the middle, but the whole value is still looked for
    /// elsewhere: here a one-character middle, with the value in the title and in a bookmark.
    #[test]
    fn the_whole_value_is_scrubbed_and_counted_when_its_ends_are_kept() {
        let mut made = Session::new();
        let id = made.open("a.pdf", None, Arc::new(says("id 123456789 end")), None).unwrap();
        made.apply(id, Edit::SetInfo { key: "Title".into(), value: "File of 123456789".into() }).unwrap();
        made.apply(id, Edit::SetInfo { key: "Subject".into(), value: "Client file".into() }).unwrap();
        made.apply(id, Edit::AddBookmark { parent: Vec::new(), index: 0, title: "Case 123456789".into(), page: 0, left: None, top: None }).unwrap();
        let dir = folder_with("keep-elsewhere", &made.save_bytes(id).unwrap());
        let mut options = last_four(&dir, "out", false);
        options.target = Target::Regex(RedactRegex::new(r"\d{9}", None).unwrap());
        options.keep_first = 4;
        let (_, outcome) = only(&dir, &options);
        assert!(matches!(outcome, Outcome::Redacted { matches: 1, still_holding: 1, whole: 0, .. }), "{outcome:?}");
        let mut s = Session::new();
        let copy = std::fs::read(dir.join("out").join("a_Redacted.pdf")).unwrap();
        let id = s.open("x.pdf", None, Arc::new(copy), None).unwrap();
        assert_eq!(s.get(id).unwrap().info.title, None, "the title held the whole value");
        assert_eq!(s.get(id).unwrap().info.subject.as_deref(), Some("Client file"), "other metadata stays");
        let page = said_by(&dir.join("out").join("a_Redacted.pdf"));
        assert!(page.contains("1234") && page.contains("6789") && !page.contains("123456789"), "{page}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
