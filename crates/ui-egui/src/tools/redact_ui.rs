//! Redact a PDF (execution plan M8.5–M8.6): mark text and areas with the Redact tool (drag across
//! text to mark it, drag elsewhere to mark a box), mark whole pages, find text or patterns and
//! mark every match, set the default box colour and overlay text, and apply all marks (with a
//! confirmation, as Acrobat asks) or clear them.

use craft::host::{PickRequest, WriteIntent};
use pdfcraft_engine::{
    Edit, NewAnnotation, REDACT_MAX_WORD_CHARS, REDACT_MAX_WORDS, REDACTION_CODE_SETS, RedactPattern, RedactRegex, RedactValidator,
    RedactWordListError, RedactionCodeSet, Rgb, Shape, Style, rect_quad,
};

use crate::{FilePurpose, PdfCraftApp};

pub(crate) mod dialogs;
pub(crate) mod tool;

/// Redaction Tool Properties: what new marks look like once applied.
#[derive(Clone, Debug, PartialEq)]
pub struct RedactPrefs {
    /// Box colour (`None` = no box, the content just disappears).
    pub fill: Option<Rgb>,
    pub use_overlay: bool,
    pub overlay: String,
    /// The overlay text is the picked redaction codes instead of `overlay`.
    pub use_code: bool,
    pub code_set: RedactionCodeSet,
    pub codes: Vec<&'static str>,
    /// Overlay text font, size (0 = auto), colour, alignment and repetition.
    pub look: pdfcraft_engine::OverlayLook,
    /// How an unapplied mark looks on the page: its outline colour (`/C`), the fill shown while
    /// the pointer is over it (a preference, not written to the file) and its opacity (`/CA`).
    pub outline: Rgb,
    pub hover_fill: Rgb,
    pub opacity: f64,
    /// "Make properties default": OK also keeps these values for the next run. Off, they last
    /// for this run only and the saved defaults stay what they were.
    pub remember: bool,
}

impl Default for RedactPrefs {
    fn default() -> Self {
        Self {
            fill: Some([0.0, 0.0, 0.0]),
            use_overlay: false,
            overlay: String::new(),
            use_code: false,
            // Infallible: a non-empty constant array.
            code_set: REDACTION_CODE_SETS[0],
            codes: Vec::new(),
            look: Default::default(),
            outline: [0.89, 0.13, 0.13],
            hover_fill: [0.89, 0.13, 0.13],
            opacity: 1.0,
            remember: true,
        }
    }
}

impl RedactPrefs {
    pub fn overlay_text(&self) -> String {
        match (self.use_overlay, self.use_code) {
            (false, _) => String::new(),
            (true, false) => self.overlay.clone(),
            // `codes` only ever holds codes of `code_set`, so this can't fail.
            (true, true) => self.code_set.overlay(&self.codes).unwrap_or_default(),
        }
    }

    pub fn mark(&self, page: usize, quads: Vec<[f64; 8]>, author: &str) -> Edit {
        self.mark_part(page, quads, Vec::new(), author)
    }

    /// [`Self::mark`] over part of a match: `matched` are the boxes of the whole of it, empty
    /// when `quads` cover it all.
    fn mark_part(&self, page: usize, quads: Vec<[f64; 8]>, matched: Vec<[f64; 8]>, author: &str) -> Edit {
        let shape = Shape::Redact { quads, overlay: self.overlay_text(), look: self.look, matched };
        let mut style = Style::default_for(&shape);
        style.fill = self.fill;
        style.color = self.outline;
        style.opacity = self.opacity.clamp(0.0, 1.0);
        Edit::AddAnnotation(NewAnnotation { page, shape, style, contents: String::new(), author: author.to_string() })
    }

    /// The settings as saved between runs (`"redact_prefs"` in the settings file): the values
    /// the dialog's last OK with "Make properties default" ticked left.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "fill": self.fill,
            "use_overlay": self.use_overlay,
            "overlay": self.overlay,
            "use_code": self.use_code,
            "code_set": self.code_set.id,
            "codes": self.codes,
            "font": self.look.font.resource(),
            "size": self.look.size,
            "color": self.look.color,
            "align": self.look.align,
            "repeat": self.look.repeat,
            "outline": self.outline,
            "hover_fill": self.hover_fill,
            "opacity": self.opacity,
        })
    }

    /// Settings are untrusted: each value is taken only when it reads as what it should be;
    /// anything else keeps the default. `None` when nothing was saved.
    pub fn from_json(v: &serde_json::Value) -> Option<Self> {
        if !v.is_object() {
            return None;
        }
        let rgb = |x: &serde_json::Value| -> Option<Rgb> {
            let a = x.as_array()?;
            if a.len() != 3 {
                return None;
            }
            let mut out = [0.0f64; 3];
            for (slot, n) in out.iter_mut().zip(a) {
                *slot = n.as_f64().filter(|n| (0.0..=1.0).contains(n))?;
            }
            Some(out)
        };
        let mut d = Self::default();
        // `"fill": null` is a saved "no colour"; a missing or malformed fill keeps the default.
        match v.get("fill") {
            Some(serde_json::Value::Null) => d.fill = None,
            Some(x) => {
                if let Some(c) = rgb(x) {
                    d.fill = Some(c);
                }
            }
            None => {}
        }
        if let Some(b) = v["use_overlay"].as_bool() {
            d.use_overlay = b;
        }
        if let Some(t) = v["overlay"].as_str() {
            d.overlay = t.chars().take(1000).collect();
        }
        if let Some(b) = v["use_code"].as_bool() {
            d.use_code = b;
        }
        if let Some(set) = v["code_set"].as_str().and_then(RedactionCodeSet::from_id) {
            d.code_set = set;
        }
        if let Some(codes) = v["codes"].as_array() {
            // Only codes of the saved set, each once, in the set's order.
            d.codes = d.code_set.codes.iter().copied().filter(|c| codes.iter().any(|x| x.as_str() == Some(c))).collect();
        }
        if let Some(f) = v["font"].as_str() {
            d.look.font = pdfcraft_engine::OverlayFont::from_resource(f);
        }
        if let Some(n) = v["size"].as_f64().filter(|n| (0.0..=400.0).contains(n)) {
            d.look.size = n;
        }
        if let Some(c) = rgb(&v["color"]) {
            d.look.color = c;
        }
        if let Some(a) = v["align"].as_u64().filter(|a| *a <= 2) {
            d.look.align = a as u8;
        }
        if let Some(b) = v["repeat"].as_bool() {
            d.look.repeat = b;
        }
        if let Some(c) = rgb(&v["outline"]) {
            d.outline = c;
        }
        if let Some(c) = rgb(&v["hover_fill"]) {
            d.hover_fill = c;
        }
        if let Some(o) = v["opacity"].as_f64().filter(|o| (0.0..=1.0).contains(o)) {
            d.opacity = o;
        }
        Some(d)
    }
}

/// What Find text and redact looks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchMode {
    #[default]
    Phrase,
    /// Every word or phrase of a list, one per line.
    Words,
    Patterns,
    /// A caller-written regular expression, optionally with a check-digit test.
    Regex,
}

/// Find text and redact.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchDraft {
    pub mode: SearchMode,
    pub text: String,
    /// The word list, one word or phrase per line.
    pub words: String,
    pub case_sensitive: bool,
    pub whole_words: bool,
    pub pattern: RedactPattern,
    /// The regular expression of the Regex mode.
    pub regex: String,
    /// The checksum a Regex match must pass (`None` keeps every match).
    pub validator: Option<RedactValidator>,
    /// Patterns and regular expressions: this many letters or digits at the start and end of each match stay readable.
    pub keep_first: usize,
    pub keep_last: usize,
    /// Matches the last search left unmarked because all of each would have stayed readable.
    pub left_readable: usize,
    /// Matches the last search covered whole although ends were to be kept: their characters' places are not known.
    pub marked_whole: usize,
    /// Why the last search was refused (the expression is invalid, too long, matches nothing
    /// but the empty string, or matches too often); nothing was marked then.
    pub error: Option<String>,
    /// The result of the last search (matches marked), shown in the dialog.
    pub found: Option<usize>,
}

impl Default for SearchDraft {
    fn default() -> Self {
        Self {
            mode: SearchMode::Phrase,
            text: String::new(),
            words: String::new(),
            case_sensitive: false,
            whole_words: false,
            pattern: RedactPattern::Phone,
            regex: String::new(),
            validator: None,
            keep_first: 0,
            keep_last: 0,
            left_readable: 0,
            marked_whole: 0,
            error: None,
            found: None,
        }
    }
}

/// The matches of `re` on one page; fails when the page has more than the engine marks, so a
/// page is never marked only in part.
fn regex_hits(re: &RedactRegex, text: &pdfcraft_render::PageText) -> Result<Vec<std::ops::Range<usize>>, String> {
    let failure = std::cell::RefCell::new(None);
    let found = text.find_with(|chars| {
        re.find(chars).unwrap_or_else(|e| {
            *failure.borrow_mut() = Some(e.to_string());
            Vec::new()
        })
    });
    match failure.into_inner() {
        Some(e) => Err(e),
        None => Ok(found),
    }
}

/// Why a word list can't be used, in the interface's language.
pub(crate) fn word_list_problem(e: RedactWordListError) -> String {
    match e {
        RedactWordListError::TooMany { count } => crate::i18n::fmt(
            tl!("The list has {n} different words or phrases; at most {max} can be redacted at once."),
            &[("n", &count.to_string()), ("max", &REDACT_MAX_WORDS.to_string())],
        ),
        RedactWordListError::TooLong { line, chars, entries } => crate::i18n::fmt(
            tl!("Entries longer than {max} characters: {n}. The first is on line {line}, with {chars} characters."),
            &[("max", &REDACT_MAX_WORD_CHARS.to_string()), ("n", &entries.to_string()), ("line", &line.to_string()), ("chars", &chars.to_string())],
        ),
    }
}

/// The largest word list file Import list accepts.
pub(crate) const MAX_WORD_LIST_BYTES: usize = 1 << 20;

impl PdfCraftApp {
    /// Mark every match of the search draft on every page; returns how many were marked.
    pub fn redact_search(&mut self, ctx: &egui::Context) -> usize {
        let Some((_, id)) = self.active_ids() else { return 0 };
        let Some(doc) = self.session.get(id) else { return 0 };
        let d = self.redact_search.clone();
        self.redact_search.error = None;
        self.redact_search.left_readable = 0;
        self.redact_search.marked_whole = 0;
        let needles = match d.mode {
            SearchMode::Phrase if !d.text.trim().is_empty() => vec![d.text.clone()],
            // A list over the limits marks nothing; the dialog says why under the box.
            SearchMode::Words => pdfcraft_engine::redact_word_list(&d.words).unwrap_or_default(),
            SearchMode::Phrase | SearchMode::Patterns | SearchMode::Regex => Vec::new(),
        };
        if !matches!(d.mode, SearchMode::Patterns | SearchMode::Regex) && needles.is_empty() {
            return 0;
        }
        // A refused expression names its reason in the dialog and marks nothing.
        let user_re = match (d.mode, RedactRegex::new(&d.regex, d.validator)) {
            (SearchMode::Regex, Ok(re)) => Some(re),
            (SearchMode::Regex, Err(e)) => {
                self.redact_search.error = Some(e.to_string());
                return 0;
            }
            _ => None,
        };
        let config = pdfcraft_render::RenderConfig { password: doc.password.as_deref().map(std::sync::Arc::from), ..Default::default() };
        let mut r = pdfcraft_render::PageRenderer::new(doc.bytes.clone(), config);
        let mut edits = Vec::new();
        let mut left_readable = 0usize;
        let mut marked_whole = 0usize;
        // Only a pattern's or an expression's matches have ends worth keeping (a typed word would simply show).
        let (keep_first, keep_last) = match d.mode {
            SearchMode::Patterns | SearchMode::Regex => (d.keep_first, d.keep_last),
            SearchMode::Phrase | SearchMode::Words => (0, 0),
        };
        let author = self.comment_author();
        for (page, page_info) in doc.info.pages.iter().enumerate() {
            let out = r.render(pdfcraft_render::RenderRequest { page, kind: pdfcraft_render::RequestKind::Text, scale: 1.0, ..Default::default() });
            let Some(text) = out.text else { continue };
            let hits = match (d.mode, &user_re) {
                (SearchMode::Regex, Some(re)) => match regex_hits(re, &text) {
                    Ok(hits) => hits,
                    Err(e) => {
                        // Marking only the first matches would leave the rest readable.
                        self.redact_search.error = Some(e);
                        return 0;
                    }
                },
                (SearchMode::Patterns, _) => text.find_with(|c| pdfcraft_engine::find_pattern(d.pattern, c)),
                _ => needles.iter().flat_map(|w| text.find_opts(w, d.case_sensitive, d.whole_words)).collect(),
            };
            // Only keeping the ends of matches needs to know where the page's pictures are.
            let pictures =
                if (keep_first > 0 || keep_last > 0) && !hits.is_empty() { pdfcraft_engine::redact_keep::picture_areas(doc, page) } else { None };
            for h in hits {
                let quads_of = |h| text.line_rects(h).into_iter().map(|r| page_info.view_rect_to_quad(r)).collect::<Vec<[f64; 8]>>();
                let Some(cover) = pdfcraft_engine::redact_keep::cover_match(&text, h, keep_first, keep_last, pictures.as_deref(), quads_of) else {
                    left_readable += 1;
                    continue;
                };
                if !cover.quads.is_empty() {
                    marked_whole += usize::from(cover.whole);
                    edits.push(self.redact_prefs.mark_part(page, cover.quads, cover.matched, &author));
                }
            }
        }
        self.redact_search.left_readable = left_readable;
        self.redact_search.marked_whole = marked_whole;
        let n = edits.len();
        if n > 0 {
            self.apply_edit(ctx, Edit::Batch { label: "Mark for redaction".into(), edits });
        }
        n
    }

    /// Find text and redact ▸ Export list: save the word list box, as typed, to the UTF-8 text
    /// file the user names, for Import list to read again. The text is taken when asked.
    pub(crate) fn export_word_list(&mut self) {
        let mut text = self.redact_search.words.clone();
        if !text.ends_with('\n') {
            text.push('\n');
        }
        // Import list would refuse the file.
        if text.len() > MAX_WORD_LIST_BYTES {
            self.notify_tr("The word list is too large to export (at most 1 MB).");
            return;
        }
        let request = PickRequest::save(FilePurpose::RedactWords.key())
            .title(tl!("Export word list"))
            .file_name("redaction-words.txt")
            .filter(tl!("Text"), &["txt"]);
        self.pick_file(request, None, move |app, _, picked| {
            let Some(path) = picked.first_path() else { return };
            let name = path.display().to_string();
            match app.host.files().write(&path, text.as_bytes(), WriteIntent::SaveAs) {
                Ok(_) => app.notify_fmt("Exported to {path}", &[("path", &name)]),
                Err(e) => app.notify_fmt("Couldn't write {name}: {e}", &[("name", &name), ("e", &e.to_string())]),
            }
        });
    }

    /// Mark whole `pages` (0-based) with the current redaction properties.
    pub fn redact_pages(&mut self, ctx: &egui::Context, pages: &[usize]) {
        let Some((_, id)) = self.active_ids() else { return };
        let Some(doc) = self.session.get(id) else { return };
        let author = self.comment_author();
        let edits: Vec<Edit> = pages
            .iter()
            .filter_map(|&p| {
                let c = doc.info.pages.get(p)?.crop;
                Some(self.redact_prefs.mark(p, vec![rect_quad([c[0] as f64, c[1] as f64, c[2] as f64, c[3] as f64])], &author))
            })
            .collect();
        match <[Edit; 1]>::try_from(edits) {
            Ok([one]) => {
                self.apply_edit(ctx, one);
            }
            Err(edits) if edits.is_empty() => {}
            Err(edits) => {
                self.apply_edit(ctx, Edit::Batch { label: "Mark pages for redaction".into(), edits });
            }
        }
    }
}

/// Remove Hidden Information: each category with what was found, checked by default when
/// something was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HiddenDraft {
    pub found: Vec<(pdfcraft_engine::Hidden, usize, bool)>,
}

impl PdfCraftApp {
    pub fn open_remove_hidden(&mut self) {
        let Some((_, id)) = self.active_ids() else { return };
        let Some(doc) = self.session.get(id) else { return };
        self.hidden_draft = Some(HiddenDraft { found: doc.hidden_info().into_iter().map(|(h, n)| (h, n, n > 0)).collect() });
    }
}

/// The Apply redactions prompt was confirmed: apply every mark, count the step for the
/// `_Redacted` save rules, and say what the removed text left behind.
pub(crate) fn finish_apply(ctx: &egui::Context, app: &mut PdfCraftApp) {
    let marks = app.active_ids().and_then(|(_, id)| app.session.get(id)).map_or(0, |d| d.redaction_marks());
    if !app.apply_edit(ctx, Edit::ApplyRedactions { pages: None }) {
        return;
    }
    if let Some(view) = app.active.and_then(|i| app.views.get_mut(i)) {
        let delivered_undone = view.redactions_applied < view.redactions_downloaded;
        view.redactions_applied = view.redactions_applied.saturating_add(1);
        // A new step clears the redo history, so the undone saved steps can't come back.
        if view.redactions_undone_after_save > 0 || delivered_undone {
            view.redactions_undone_after_save = 0;
            view.saved_redactions_cut_off = true;
        }
    }
    if let Some((_, id)) = app.active_ids() {
        app.renew_recovery(id);
    }
    let applied = if marks == 1 {
        tl!("Applied 1 redaction mark. Save to remove the content from the file.").to_string()
    } else {
        crate::i18n::fmt(tl!("Applied {n} redaction marks. Save to remove the content from the file."), &[("n", &marks.to_string())])
    };
    // Where the removed text is still held that applying leaves as it is, and what
    // became of a PDF/A or PDF/UA claim in the document XMP it removed: said in the
    // same notification, so neither can replace the first sentence.
    let doc = app.active_ids().and_then(|(_, id)| app.session.get(id));
    let whole = doc.map(|d| d.redaction_whole_pictures()).filter(|p| !p.is_empty()).map(whole_pictures_note);
    let left = doc.and_then(|d| d.redaction_elsewhere()).and_then(|e| still_holding_note(&e));
    let id = doc.and_then(|d| d.redaction_identification()).and_then(|id| identification_note(&id));
    let message = [Some(applied), whole, left, id].into_iter().flatten().collect::<Vec<_>>().join(" ");
    app.notify(message);
}

/// The Sanitize prompt was confirmed: remove every kind of hidden information.
pub(crate) fn finish_sanitize(ctx: &egui::Context, app: &mut PdfCraftApp) {
    if app.apply_edit(ctx, Edit::Sanitize) {
        if let Some((_, id)) = app.active_ids() {
            app.renew_recovery(id);
        }
        app.notify_tr("Document sanitized. Save to finish: saving rewrites the whole file.");
    }
}

/// The sentence telling the user that applying redactions removed a picture whole on `pages`
/// (0-based, ascending), perhaps past the marks.
pub(crate) fn whole_pictures_note(pages: &[usize]) -> String {
    crate::marks_ui::pages_phrase(
        pages,
        tl!(
            "A picture on page {pages} was removed whole because it couldn't be erased in part, which may include parts outside the marks. Undo brings it back."
        ),
        tl!(
            "Pictures on pages {pages} were removed whole because they couldn't be erased in part, which may include parts outside the marks. Undo brings them back."
        ),
    )
}

/// The sentence telling the user where the removed text is still held that applying redactions
/// leaves as it is, or `None` when it is nowhere else. When the text couldn't be searched for,
/// the places are those holding any text, and the sentence says they may hold it.
pub(crate) fn still_holding_note(e: &pdfcraft_engine::RedactionElsewhere) -> Option<String> {
    let count = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(tl!(one).to_string()),
        n => Some(crate::i18n::fmt(tl!(many), &[("n", &n.to_string())])),
    };
    let places: Vec<String> = [
        count(e.bookmarks, "1 bookmark title", "{n} bookmark titles"),
        count(e.attachments, "1 attachment", "{n} attachments"),
        count(e.comments, "1 comment", "{n} comments"),
        count(e.xmp, "1 other metadata stream", "{n} other metadata streams"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let (last, rest) = places.split_last()?;
    let list = if rest.is_empty() { last.clone() } else { crate::i18n::fmt(tl!("{list} and {last}"), &[("list", &rest.join(", ")), ("last", last)]) };
    let template = if e.unsearched {
        "The redacted text couldn't be searched for, so {places} may still hold it. Remove hidden information removes them."
    } else {
        "The redacted text also appears in {places}, which redaction doesn't change. Remove hidden information removes them."
    };
    Some(crate::i18n::fmt(tl!(template), &[("places", &list)]))
}

/// The sentence telling the user what became of the document's PDF/A or PDF/UA identification
/// when applying redactions removed the XMP packet that held it (and the redacted text), or
/// `None` when no such packet was removed.
pub(crate) fn identification_note(id: &pdfcraft_engine::RedactionIdentification) -> Option<String> {
    use pdfcraft_engine::RedactionClaim as Claim;
    let named = |claim: Claim| -> Option<String> {
        match (id.pdfa == claim, id.pdfua == claim) {
            (true, true) => Some(tl!("PDF/A and PDF/UA").to_string()),
            (true, false) => Some("PDF/A".to_string()),
            (false, true) => Some("PDF/UA".to_string()),
            (false, false) => None,
        }
    };
    let kept = named(Claim::Kept).map(|s| crate::i18n::fmt(tl!("Its {standard} identification was written back on its own."), &[("standard", &s)]));
    let lost = named(Claim::Lost).map(|s| {
        crate::i18n::fmt(
            tl!("Its {standard} identification couldn't be kept, so the file no longer says it conforms to {standard}."),
            &[("standard", &s)],
        )
    });
    if kept.is_none() && lost.is_none() {
        return None;
    }
    let head = tl!("The document's XMP metadata held the redacted text and was removed.").to_string();
    Some([Some(head), kept, lost].into_iter().flatten().collect::<Vec<_>>().join(" "))
}
