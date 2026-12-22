//! Find and replace from the find bar (Edit text mode): the engine plans the change
//! ([`pdfcraft_engine::Document::plan_replace`]) and it is applied as one edit, so Replace all
//! is one undo step; what was left alone is said, never skipped silently.

use pdfcraft_engine::find_replace::{Replace, Replacement, Which};

use crate::PdfCraftApp;

impl PdfCraftApp {
    /// Replace the find bar's highlighted match (`all` false) or every match in the document, in
    /// view `i`, with its Replace field's text.
    pub(crate) fn replace_found(&mut self, ctx: &egui::Context, i: usize, all: bool) {
        let Some(view) = self.views.get(i) else { return };
        let Some(find) = view.find.as_ref() else { return };
        if find.case_query.trim().is_empty() {
            return;
        }
        let query = Replace {
            find: find.case_query.clone(),
            with: find.replacement.clone(),
            case_sensitive: find.options.match_case,
            whole_words: find.options.whole_word,
            substitute_font: find.substitute_font,
        };
        let Some(doc) = self.session.get(view.id) else { return };
        let (pages, which, found) = if all {
            // What the find bar holds on each page it has searched, so matches no paragraph
            // holds (a form field, a comment) are counted rather than lost.
            // Each by where it is drawn, so one that runs from a paragraph into another is told from one in none.
            let mut found: pdfcraft_engine::find_replace::Found = view.session.texts.keys().map(|p| (*p, Vec::new())).collect();
            for m in find.matches.matches() {
                let ends = view.session.texts.get(&m.page).and_then(|t| pdfcraft_engine::find_replace::match_ends(t, &m.range));
                found.entry(m.page).or_default().push(ends);
            }
            ((0..doc.info.pages.len()).collect::<Vec<_>>(), Which::All, Some(found))
        } else {
            // The highlighted match, by where its first and last glyphs are drawn.
            let Some((page, range)) = find.matches.current_match().map(|m| (m.page, m.range.clone())) else { return };
            let centre = |g: usize| {
                view.session.texts.get(&page).and_then(|t| t.glyphs.get(g)).map(|g| [(g.rect[0] + g.rect[2]) / 2.0, (g.rect[1] + g.rect[3]) / 2.0])
            };
            let (Some(start), Some(end)) = (centre(range.start), centre(range.end.saturating_sub(1))) else { return };
            (vec![page], Which::At { page, start, end }, None)
        };
        let plan = match doc.plan_replace(&pages, &query, which, found.as_ref()) {
            Ok(plan) => plan,
            Err(e) => {
                self.notify_fmt("{label} failed: {e}", &[("label", tl!("Replace")), ("e", &e.to_string())]);
                return;
            }
        };
        if let Some(edit) = plan.edit.clone()
            && !self.apply_edit(ctx, edit)
        {
            return;
        }
        if let Some(message) = outcome(&plan, all, query.substitute_font) {
            self.notify(message);
        }
    }
}

/// What to tell the user: the count and pages after Replace all, what was left and why. Nothing
/// after one match replaced (the page shows it).
fn outcome(plan: &Replacement, all: bool, substitute_font: bool) -> Option<String> {
    let skipped = plan.skipped_total();
    if plan.replaced == 0 && skipped == 0 {
        return Some(tl!("No matches to replace").to_string());
    }
    let why = plan
        .skipped
        .iter()
        .map(|(reason, n)| crate::i18n::fmt(tl!("{why} ({n})"), &[("why", crate::i18n::t(reason.wording())), ("n", &n.to_string())]))
        .collect::<Vec<_>>()
        .join(", ");
    let mut hint = String::new();
    if plan.substituted_paragraphs > 0 {
        let sentence = crate::i18n::trn(
            crate::i18n::current(),
            plan.substituted_paragraphs as u64,
            "{n} paragraph rewritten in a substitute font ({font})",
            "{n} paragraphs rewritten in a substitute font ({font})",
        );
        hint = crate::i18n::fmt(&sentence, &[("font", &plan.substitute_fonts.join(", ")), ("n", &plan.substituted_paragraphs.to_string())]);
    }
    // New rows go below the paragraph and nothing else moves, so say where that can matter.
    if plan.grown > 0 {
        let sentence = crate::i18n::trn(
            crate::i18n::current(),
            plan.grown as u64,
            "{n} paragraph grew and may overlap what follows; Undo to restore",
            "{n} paragraphs grew and may overlap what follows; Undo to restore",
        );
        if !hint.is_empty() {
            hint.push_str(". ");
        }
        hint.push_str(&crate::i18n::fmt(&sentence, &[("n", &plan.grown.to_string())]));
    }
    // The clip of a box is not widened, so a replacement wider than its box loses its end.
    if let Some((_, first)) = plan.cut_off.first() {
        let sentence = crate::i18n::trn(
            crate::i18n::current(),
            plan.cut_off.len() as u64,
            "{n} replaced line is wider than its box and is cut off (\"{text}\"); shorten it or Undo",
            "{n} replaced lines are wider than their boxes and are cut off (first: \"{text}\"); shorten them or Undo",
        );
        if !hint.is_empty() {
            hint.push_str(". ");
        }
        hint.push_str(&crate::i18n::fmt(&sentence, &[("n", &plan.cut_off.len().to_string()), ("text", first)]));
    }
    // Where a font lacked letters and the option was off, say it exists.
    let offer = !substitute_font && plan.skipped.contains_key(&pdfcraft_engine::find_replace::Skip::MissingGlyphs);
    if !all {
        let mut message = if skipped > 0 { crate::i18n::fmt(tl!("Not replaced: {why}"), &[("why", &why)]) } else { String::new() };
        for extra in [hint, if offer { offer_text().to_string() } else { String::new() }] {
            if !extra.is_empty() {
                if !message.is_empty() {
                    message.push_str(". ");
                }
                message.push_str(&extra);
            }
        }
        return (!message.is_empty()).then_some(message);
    }
    let lang = crate::i18n::current();
    let pages = crate::i18n::trn(lang, plan.pages.len() as u64, "{n} page", "{n} pages");
    let mut message = if plan.replaced == 0 {
        tl!("Nothing replaced").to_string()
    } else {
        crate::i18n::fmt(tl!("Replaced {n} on {pages}"), &[("n", &plan.replaced.to_string()), ("pages", &pages)])
    };
    if skipped > 0 {
        message.push_str(". ");
        message.push_str(&crate::i18n::fmt(tl!("{k} skipped: {why}"), &[("k", &skipped.to_string()), ("why", &why)]));
    }
    if !hint.is_empty() {
        message.push_str(". ");
        message.push_str(&hint);
    }
    if offer {
        message.push_str(". ");
        message.push_str(offer_text());
    }
    Some(message)
}

/// Said when matches were left alone for missing letters and the option is off.
fn offer_text() -> &'static str {
    tl!("Turn on \"Use a substitute font if the font lacks letters\" under Replace with to replace anyway")
}
