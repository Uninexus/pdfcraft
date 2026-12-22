// PLAN: the `craft` dependency in crates/ui-egui/Cargo.toml needs the `text` feature for `craft::text` (owner: pdf-hub-w1).
use craft::behavior::kurbo::Point;
use craft::behavior::overlay::Align;
use craft::pages::ui::{PageTexts as _, TextMark, TextSelection};
use craft::text::find::{FindMatches, FindOptions};
use craft::text::ui::find::{FindBar, FindBarState, FindRequest};
use craft::ui::canvas_controls::TaskBar;
use craft::ui::choice::Checkbox;
use craft::ui::contract::{Bind, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Row;
use craft::ui::runtime::access::{Politeness, announce};

use std::collections::{BTreeMap, HashMap};

use pdfcraft_render::{DestView, OutlineItem, Query, QueryError, QueryMode, QueryRules};

use std::ops::Range;

use super::{DocView, Rect, ViewAction};

/// The first number a comment hit takes as its "page" in [`FindMatches`]: past every real page, so the
/// comments' hits follow the text hits in the count and in Next and Previous. Hit `i` is page `BASE + i`.
const COMMENT_PAGE_BASE: usize = usize::MAX / 2;
/// The most comments one search lists.
const MAX_COMMENT_HITS: usize = 2000;
/// The same for bookmark hits, past every comment's number, so that they come last.
const BOOKMARK_PAGE_BASE: usize = COMMENT_PAGE_BASE + usize::MAX / 4;
/// The most bookmarks one search lists, and the deepest it reads.
const MAX_BOOKMARK_HITS: usize = 2000;
const MAX_BOOKMARK_DEPTH: usize = 256;
/// "Only words near each other" starts at this many words apart.
pub(crate) const NEAR_WORDS: usize = 10;
/// The most characters of a found bookmark's title or comment's line shown.
const SHOWN_CHARS: usize = 80;

/// A comment the search found: its `(page, index)` and where it sits on its page (for scrolling to it).
#[derive(Clone, Debug, PartialEq)]
struct CommentHit {
    key: (usize, usize),
    rect: [f32; 4],
    /// The line of the thread that holds the query, shortened: the Search panel lists it.
    excerpt: String,
}

/// What a match that is not page text stands for, as the Search panel lists it.
pub(crate) enum Listed<'a> {
    /// A comment on page `page` (from 0).
    Comment {
        page: usize,
        excerpt: &'a str,
    },
    Bookmark {
        title: String,
    },
}

/// A bookmark the search found: its title and where it goes.
#[derive(Clone, Debug, PartialEq)]
struct BookmarkHit {
    title: String,
    page: usize,
    view: DestView,
}

/// What the reader chose in the find bar and Advanced Search: kept for the next document and the next run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FindChoices {
    pub match_case: bool,
    pub whole_word: bool,
    pub include_comments: bool,
    pub include_bookmarks: bool,
}

fn escape_id() -> egui::Id {
    egui::Id::unique("pdfcraft-escape-in-frame")
}

/// Notes the frame of an Escape press seen in the raw input, before the runtime and the find bar's field take it.
/// The runtime can hold the press back (after a click into the field, say), so `find_bar` still counts it for the
/// next two frames. Frames, not passes: one frame can run several passes.
pub(crate) fn note_escape(ctx: &egui::Context, pressed: bool) {
    if pressed {
        let frame = ctx.cumulative_frame_nr();
        ctx.data_mut(|d| d.insert_temp(escape_id(), frame));
    }
}

fn escape_in_frame(ctx: &egui::Context) -> bool {
    let seen = ctx.data(|d| d.get_temp::<u64>(escape_id()));
    seen.is_some_and(|at| ctx.cumulative_frame_nr().saturating_sub(at) <= 2)
}

/// The find bar (⌘F): query, matches across the document, current match.
#[derive(Default)]
pub struct Find {
    /// The choices as last handed to the app, so a change made here is told apart from one made elsewhere.
    seen: FindChoices,
    pub query: String,
    /// Find options (Acrobat's: case-sensitive, whole words only).
    pub options: FindOptions,
    /// The matches in document order and the current one; it owns following the search's start page.
    pub matches: FindMatches,
    /// Whether the bar was just asked for (⌘F, Advanced Search), so its field takes the keyboard.
    pub bar: FindBarState,
    /// The query the matches belong to.
    pub case_query: String,
    /// Shown in the Search panel (Advanced Search) instead of the find bar.
    pub in_panel: bool,
    /// The Search panel's "Match any of the words". The find bar has no such choice and drops it.
    pub any_word: bool,
    /// The panel's "Match all of the words": open documents and folders only.
    pub all_words: bool,
    /// The panel's "Boolean query": words joined by `AND`, `OR` and `NOT`. The find bar drops it.
    pub boolean: bool,
    /// The panel's "Other forms of English words". The find bar drops it.
    pub stemming: bool,
    /// The panel's "Only words near each other", for "all of the words" in open documents and folders.
    pub near: bool,
    /// How many words apart they may stand.
    pub distance: usize,
    /// The query's terms found on each page, in the comments and in the bookmarks, for a Boolean query's
    /// verdict on the whole document.
    page_seen: BTreeMap<usize, u64>,
    comment_seen: u64,
    bookmark_seen: u64,
    /// The reason a query can't be run that the Search panel last announced.
    pub(crate) said_error: Option<QueryError>,
    /// Whether the matches are listed: a Boolean query lists none until the document satisfies it.
    holds: bool,
    /// Find and replace (in Edit text mode): the Replace row shows, with what replaces a match.
    pub replacing: bool,
    pub replacement: String,
    /// Replace also where the paragraph's font lacks a letter of the new text, in a substitute
    /// font (off: such a match is left alone and counted).
    pub substitute_font: bool,
    /// Also search the text of the document's comments and replies ("Include comments").
    pub include_comments: bool,
    /// The comments found, in page order; hit `i` stands in `matches` as page `COMMENT_PAGE_BASE + i`.
    comment_hits: Vec<CommentHit>,
    /// A comment the search just moved to, which the bar scrolls to once it has the document.
    reveal_comment: Option<CommentHit>,
    /// Also search the titles of the document's bookmarks ("Include bookmarks").
    pub include_bookmarks: bool,
    /// The bookmarks found, in outline order; hit `i` stands in `matches` as page `BOOKMARK_PAGE_BASE + i`.
    bookmark_hits: Vec<BookmarkHit>,
    /// A bookmark the search just moved to, which the bar follows once it has the document.
    reveal_bookmark: Option<BookmarkHit>,
    /// The match count the find bar last announced.
    said_count: Option<String>,
    /// The selection the search was last taken from (⌘F with text selected), so pressing it again
    /// does not take it over what was typed since.
    pub taken: Option<TextSelection>,
    /// Where the find bar was drawn last pass: a click on its arrows reaches the app as a command, and split view
    /// sends it to the pane whose bar the pointer was on.
    pub bar_rect: Option<egui::Rect>,
    /// The pass [`Find::bar_rect`] was drawn in: a tab in the background keeps the rect from when it was last shown,
    /// so only the bars drawn in the latest pass take a click.
    pub bar_pass: u64,
}

impl Find {
    /// A new search that starts with the reader's `choices`.
    pub(crate) fn with(choices: FindChoices) -> Self {
        let mut find =
            Find { seen: choices, include_comments: choices.include_comments, include_bookmarks: choices.include_bookmarks, ..Default::default() };
        find.options.match_case = choices.match_case;
        find.options.whole_word = choices.whole_word;
        find.distance = NEAR_WORDS;
        find
    }

    /// The query for the active document's pages, comments and bookmarks. ("All of the words" and
    /// nearness are about several documents, so they do not apply here.)
    fn query_for(&self, text: &str) -> Result<Query, QueryError> {
        let mode = if self.boolean {
            QueryMode::Boolean
        } else if self.any_word {
            QueryMode::AnyWord
        } else {
            QueryMode::Phrase
        };
        let rules = QueryRules {
            mode,
            case_sensitive: self.options.match_case,
            whole_words: self.options.whole_word,
            stemming: self.stemming,
            proximity: None,
        };
        Query::new(text, rules)
    }

    /// Why the Boolean query in the field can't be run.
    pub(crate) fn query_error(&self) -> Option<QueryError> {
        (self.boolean && !self.query.trim().is_empty()).then(|| self.query_for(&self.query).err()).flatten()
    }

    /// Whether the document, as far as it has been read, satisfies a Boolean query. Other searches
    /// list what they find as they find it.
    fn verdict(&self, query: &Query, all_read: bool) -> bool {
        if !self.boolean {
            return true;
        }
        let seen = self.page_seen.values().fold(self.comment_seen | self.bookmark_seen, |all, page| all | page);
        query.accepts(seen) && (all_read || !query.excludes())
    }

    /// The choices as they stand, when they changed since the last call.
    pub(crate) fn changed_choices(&mut self) -> Option<FindChoices> {
        let now = FindChoices {
            match_case: self.options.match_case,
            whole_word: self.options.whole_word,
            include_comments: self.include_comments,
            include_bookmarks: self.include_bookmarks,
        };
        (now != self.seen).then(|| {
            self.seen = now;
            now
        })
    }

    /// The matches as highlights for the page view's text marks, the current one stronger.
    pub fn marks(&self) -> Vec<TextMark> {
        let current = self.matches.current();
        let marks = self.matches.matches().iter().enumerate().filter(|(_, m)| m.page < COMMENT_PAGE_BASE);
        marks.map(|(i, m)| TextMark::new(m.page, m.range.clone(), current == Some(i))).collect()
    }

    /// Forget the comments and bookmarks listed among the matches, after the matches were started over.
    pub(super) fn forget_listed_hits(&mut self) {
        self.comment_hits.clear();
        self.bookmark_hits.clear();
    }

    /// The bookmark a match stands for, when it is a bookmark's.
    fn bookmark_at(&self, page: usize) -> Option<&BookmarkHit> {
        self.bookmark_hits.get(page.checked_sub(BOOKMARK_PAGE_BASE)?)
    }

    /// The title of the bookmark that is the current match, shortened to fit the bar.
    fn current_bookmark(&self) -> Option<String> {
        Some(shortened(&self.bookmark_at(self.matches.current_match()?.page)?.title))
    }

    /// The comment or bookmark a match's `page` stands for; `None` for a real page.
    pub(crate) fn listed(&self, page: usize) -> Option<Listed<'_>> {
        if let Some(hit) = self.comment_at(page) {
            return Some(Listed::Comment { page: hit.key.0, excerpt: &hit.excerpt });
        }
        self.bookmark_at(page).map(|hit| Listed::Bookmark { title: shortened(&hit.title) })
    }

    /// The comment a match stands for, when it is a comment's.
    fn comment_at(&self, page: usize) -> Option<&CommentHit> {
        self.comment_hits.get(page.checked_sub(COMMENT_PAGE_BASE)?)
    }
}

/// The longest selection ⌘F takes as the search text, in characters: a selection past a few
/// lines is not something one looks for.
const FIND_PHRASE_MAX: usize = 200;

/// `selected` as a search phrase: its lines and runs of spaces become single spaces, so the
/// one-line find field shows what the page reads as; but no space where the page search reads
/// none at a line end (between Chinese or Japanese characters, after a soft hyphen). `None` for
/// nothing but white space, and for a selection too long to be a search (a Select All).
pub(super) fn find_phrase(selected: &str) -> Option<String> {
    let phrase = pdfcraft_render::text::query_of_lines(selected);
    (!phrase.is_empty() && phrase.chars().count() <= FIND_PHRASE_MAX).then_some(phrase)
}

impl DocView {
    /// Open the find bar (or focus it if already open).
    pub fn open_find(&mut self) {
        let choices = self.find_choices;
        let f = self.find.get_or_insert_with(|| Find::with(choices));
        f.bar.open();
    }

    /// Open the find bar with its Replace row (Edit text mode shows it): the Find field takes the
    /// keyboard while it is empty, else the Replace field.
    pub fn open_replace(&mut self) {
        let choices = self.find_choices;
        let f = self.find.get_or_insert_with(|| Find::with(choices));
        f.in_panel = false;
        f.replacing = true;
        f.bar.open_replace();
    }

    /// ⌘F: [`Self::open_find`], with the text selected in the document as the search, run at
    /// once, as Acrobat, Preview and browsers do (#5141). With nothing selected, the bar opens as
    /// it was: with the last search.
    pub fn open_find_for_selection(&mut self) {
        // The search runs on each page alone, so a selection across pages is no phrase to find:
        // the bar opens with the last search, as for Select All.
        let selection = self.session.text.selection.filter(|s| !self.session.all_text && s.pages().start() == s.pages().end());
        let phrase = selection.and_then(|_| self.selected_text().as_deref().and_then(find_phrase));
        // The page of the selection, which in a two-page view or a scroll that shows two is not
        // always the one the view counts as current.
        let anchor = selection.map_or_else(|| self.current(), |s| s.page);
        // The glyphs of the selection on its page, to start from the match that covers them.
        let glyphs = selection.and_then(|s| s.glyphs_on(s.page, self.doc_texts().page(s.page)?));
        self.open_find();
        if let (Some(phrase), Some(selection), Some(f)) = (phrase, selection, self.find.as_mut()) {
            // A selection already taken as the search is not taken again until it changes: what
            // was typed since stays.
            if f.taken == Some(selection) {
                return;
            }
            f.taken = Some(selection);
            // The same search again keeps its matches and the match the reader is on.
            if f.query != phrase || f.case_query != phrase {
                f.query = phrase;
                // A new search starts from the page of the selection: an earlier one that
                // followed its matches here must not pull this one back to the page it began on.
                f.matches = FindMatches::new(anchor);
                self.rerun_find_covering(glyphs.map(|g| (anchor, g)));
            }
        }
    }

    /// Re-run the search on all pages whose text is known (after the query changed).
    pub fn rerun_find(&mut self) {
        self.rerun_find_covering(None);
    }

    /// [`Self::rerun_find`], with the match that covers `selected` (a page and its glyphs) the
    /// current one when there is one, so a word that also occurs earlier on the page keeps the
    /// reader where the selection is.
    fn rerun_find_covering(&mut self, selected: Option<(usize, Range<usize>)>) {
        let current = self.view.current;
        let Some(f) = self.find.as_mut() else { return };
        f.case_query = f.query.clone();
        // Refining the query keeps the page the reader started searching from, even when an
        // automatic choice has already scrolled them to a match.
        let from = f.matches.from().unwrap_or(current);
        f.matches = FindMatches::new(from);
        // The new matches hold no comments or bookmarks: the next sync adds them again.
        f.forget_listed_hits();
        f.page_seen.clear();
        (f.comment_seen, f.bookmark_seen, f.holds) = (0, 0, false);
        if f.case_query.trim().is_empty() {
            return;
        }
        let Ok(query) = f.query_for(&f.case_query) else { return };
        let mut pages: Vec<usize> = self.session.texts.keys().copied().collect();
        pages.sort();
        let mut found = Vec::new();
        for &p in &pages {
            if let Some(text) = self.session.texts.get(&p) {
                let hits = query.find_in_page(text, usize::MAX);
                f.page_seen.insert(p, hits.found);
                found.push((p, hits.ranges));
            }
        }
        let all_read = self.session.texts.len() + self.session.text_failed.len() >= self.page_sizes.len();
        f.holds = f.verdict(&query, all_read);
        let mut reveal = false;
        if f.holds {
            for (p, ranges) in found {
                reveal |= f.matches.set_page(p, ranges);
            }
        }
        let covering = selected.and_then(|(page, glyphs)| {
            f.matches.matches().iter().position(|m| m.page == page && m.range.start < glyphs.end && glyphs.start < m.range.end)
        });
        if let Some(i) = covering.filter(|&i| f.matches.current() != Some(i)) {
            f.matches.pick(i);
            reveal = true;
        }
        let target = f.matches.current_match().map(|m| m.page).filter(|_| reveal);
        if let Some(p) = target {
            self.flash_match(p);
        }
    }

    pub(super) fn refresh_find_page(&mut self, page: usize) {
        let (Some(f), Some(text)) = (self.find.as_mut(), self.session.texts.get(&page)) else { return };
        if f.case_query.trim().is_empty() {
            return;
        }
        let Ok(query) = f.query_for(&f.case_query) else { return };
        let hits = query.find_in_page(text, usize::MAX);
        f.page_seen.insert(page, hits.found);
        let held = f.holds;
        let all_read = self.session.texts.len() + self.session.text_failed.len() >= self.page_sizes.len();
        f.holds = f.verdict(&query, all_read);
        let mut reveal = f.holds == held && f.holds && f.matches.set_page(page, hits.ranges);
        if f.holds != held {
            reveal = self.place_matches(&query);
        }
        let Some(f) = self.find.as_mut() else { return };
        let target = f.matches.current_match().map(|m| m.page).filter(|_| reveal);
        if let Some(p) = target {
            self.flash_match(p);
        }
    }

    /// Lists the page matches again, or none, after the document's verdict on a Boolean query changed.
    fn place_matches(&mut self, query: &Query) -> bool {
        let Some(f) = self.find.as_mut() else { return false };
        let mut pages: Vec<usize> = self.session.texts.keys().copied().collect();
        pages.sort();
        let mut reveal = false;
        for p in pages {
            if let Some(text) = self.session.texts.get(&p) {
                let ranges = if f.holds { query.find_in_page(text, usize::MAX).ranges } else { Vec::new() };
                reveal |= f.matches.set_page(p, ranges);
            }
        }
        reveal
    }

    /// Takes up a verdict that the comments, the bookmarks or the last unreadable page changed.
    fn settle_find(&mut self) {
        let all_read = self.session.texts.len() + self.session.text_failed.len() >= self.page_sizes.len();
        let Some(f) = self.find.as_mut() else { return };
        if !f.boolean || f.case_query.trim().is_empty() {
            return;
        }
        let Ok(query) = f.query_for(&f.case_query) else { return };
        let holds = f.verdict(&query, all_read);
        if holds != f.holds {
            f.holds = holds;
            if self.place_matches(&query)
                && let Some(p) = self.find.as_ref().and_then(|f| f.matches.current_match()).map(|m| m.page)
            {
                self.flash_match(p);
            }
        }
    }

    /// Keep the comments among the matches in step with the search and the document: with "Include comments" on,
    /// the comments whose text (or a reply's) holds the query, none when comments are hidden or of a hidden type.
    pub(super) fn sync_find_comments(&mut self, doc: &pdfcraft_engine::Document, editing: bool) {
        let Some(f) = self.find.as_mut() else { return };
        // The Search panel lists them also in Edit text mode, where only the find bar (with Replace) leaves them out.
        let on = f.include_comments && (f.in_panel || !editing) && !f.case_query.trim().is_empty();
        let query = on.then(|| f.query_for(&f.case_query).ok()).flatten();
        let (hits, seen) = query.map(|query| find_comment_hits(doc, &query)).unwrap_or_default();
        f.comment_seen = seen;
        self.settle_find();
        let Some(f) = self.find.as_mut() else { return };
        let hits = if f.boolean && !f.holds { Vec::new() } else { hits };
        if hits == f.comment_hits {
            return;
        }
        for i in 0..f.comment_hits.len() {
            f.matches.set_page(COMMENT_PAGE_BASE + i, Vec::<std::ops::Range<usize>>::new());
        }
        for i in 0..hits.len() {
            f.matches.set_page(COMMENT_PAGE_BASE + i, std::iter::once(0usize..1).collect::<Vec<_>>());
        }
        f.comment_hits = hits;
    }

    /// The same for bookmarks: with "Include bookmarks" on, those whose title holds the query.
    pub(super) fn sync_find_bookmarks(&mut self, doc: &pdfcraft_engine::Document, editing: bool) {
        let Some(f) = self.find.as_mut() else { return };
        let on = f.include_bookmarks && (f.in_panel || !editing) && !f.case_query.trim().is_empty();
        let query = on.then(|| f.query_for(&f.case_query).ok()).flatten();
        let (hits, seen) = query.map(|query| find_bookmark_hits(&doc.info.outline, &query)).unwrap_or_default();
        f.bookmark_seen = seen;
        self.settle_find();
        let Some(f) = self.find.as_mut() else { return };
        let hits = if f.boolean && !f.holds { Vec::new() } else { hits };
        if hits == f.bookmark_hits {
            return;
        }
        for i in 0..f.bookmark_hits.len() {
            f.matches.set_page(BOOKMARK_PAGE_BASE + i, Vec::<std::ops::Range<usize>>::new());
        }
        for i in 0..hits.len() {
            f.matches.set_page(BOOKMARK_PAGE_BASE + i, std::iter::once(0usize..1).collect::<Vec<_>>());
        }
        f.bookmark_hits = hits;
    }

    /// Go where the bookmark the search moved to goes, now that the document is at hand.
    fn reveal_found_bookmark(&mut self, info: &pdfcraft_render::DocInfo) {
        let Some(hit) = self.find.as_mut().and_then(|f| f.reveal_bookmark.take()) else { return };
        self.go_to_dest(hit.page, hit.view, info);
    }

    /// Scroll to the comment the search moved to, now that the document is at hand.
    fn reveal_found_comment(&mut self, info: &pdfcraft_render::DocInfo) {
        let Some(hit) = self.find.as_mut().and_then(|f| f.reveal_comment.take()) else { return };
        self.reveal_rect(hit.key.0, hit.rect, info);
        self.session.flash = Some((hit.key.0, hit.rect, 0.0));
    }

    /// Go to match `i` (the Search panel's results).
    pub fn go_to_match(&mut self, i: usize) {
        let Some(f) = self.find.as_mut() else { return };
        if i >= f.matches.len() {
            return;
        }
        f.matches.pick(i);
        self.show_current_match();
    }

    /// Move to the next/previous match.
    pub fn find_step(&mut self, forward: bool) {
        let Some(f) = self.find.as_mut() else { return };
        if f.matches.step(!forward).is_none() {
            return;
        }
        self.show_current_match();
    }

    /// Show the current match, which the matches already chose (the find bar and the Search panel
    /// step or pick it). Only explicit search navigation joins history; background refresh uses
    /// `flash_match` alone.
    pub(super) fn show_current_match(&mut self) {
        let Some(p) = self.find.as_ref().and_then(|f| f.matches.current_match()).map(|m| m.page) else { return };
        // A comment: select it as a click in the Comments panel does, and scroll to it once the bar has the document.
        if let Some(hit) = self.find.as_ref().and_then(|f| f.comment_at(p)).cloned() {
            self.session.comments.select_keys(&[hit.key]);
            self.session.comments.reveal = true;
            self.go_to_page(hit.key.0);
            if let Some(f) = self.find.as_mut() {
                f.reveal_comment = Some(hit);
            }
            return;
        }
        // A bookmark: go where it goes once the bar has the document.
        if let Some(hit) = self.find.as_ref().and_then(|f| f.bookmark_at(p)).cloned() {
            if let Some(f) = self.find.as_mut() {
                f.reveal_bookmark = Some(hit);
            }
            return;
        }
        self.go_to_page(p);
        self.flash_match(p);
    }

    /// The centre of the current match in page points on its displayed page (from the top-left
    /// corner, after the view rotation), where the page view's go-to point takes it.
    fn match_centre(&self) -> Option<Point> {
        let m = self.find.as_ref()?.matches.current_match()?;
        let glyphs = self.session.texts.get(&m.page)?.glyphs.get(m.range.clone())?;
        let [x0, y0, x1, y1] = glyphs.iter().map(|g| g.rect).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])?;
        let &(w, h) = self.page_sizes.get(m.page).filter(|(w, h)| *w > 0.0 && *h > 0.0)?;
        let (w, h) = (f64::from(w), f64::from(h));
        let cx = (f64::from(x0 + x1) / 2.0).clamp(0.0, w);
        let cy = (f64::from(y0 + y1) / 2.0).clamp(0.0, h);
        // Turned clockwise by the view rotation.
        Some(match self.view.rotation % 360 {
            90 => Point::new(h - cy, cx),
            180 => Point::new(w - cx, h - cy),
            270 => Point::new(cy, w - cx),
            _ => Point::new(cx, cy),
        })
    }

    fn flash_match(&mut self, page: usize) {
        if page >= COMMENT_PAGE_BASE {
            return;
        }
        // Put the match's centre at the window's centre, as Acrobat does (#3530) and as a /FitR
        // destination's rectangle is: a page wider or taller than the window no longer leaves it
        // off to one side or near an edge.
        // Finite only: a hostile page's glyphs can span -inf..inf, and NaN survives `clamp`.
        if let Some(centre) = self.match_centre().filter(|c| c.x.is_finite() && c.y.is_finite()) {
            self.view.go_to_point(page, centre, (0.5, 0.5));
        } else {
            // The match line's top, centred on that axis alone (a NaN axis keeps its offset).
            let top = self
                .find
                .as_ref()
                .and_then(|f| f.matches.current_match())
                .and_then(|m| self.session.texts.get(&m.page).and_then(|t| t.glyphs.get(m.range.start)))
                .map(|g| f64::from(g.rect[1]))
                .zip(self.page_sizes.get(page).map(|&(_, h)| f64::from(h)))
                .filter(|(y, h)| y.is_finite() && h.is_finite() && *h > 0.0);
            match top {
                Some((y, h)) => self.view.go_to_point(page, Point::new(f64::NAN, y.clamp(0.0, h)), (0.5, 0.5)),
                None => self.view.go_to(page),
            }
        }
    }

    /// Ends automatic search following after the reader navigated or scrolled the view. A
    /// programmatic search flash never comes through here, so that its own scroll cannot be
    /// mistaken for the reader's.
    pub(super) fn end_find_following(&mut self) {
        if let Some(f) = self.find.as_mut() {
            f.matches.stop_following();
        }
    }
}

/// The comments whose text, or a reply's, holds `query` (matched as page text is), in page order, and which of the
/// query's terms the comments hold. Nothing while comments are hidden; a comment of a hidden type is skipped.
fn find_comment_hits(doc: &pdfcraft_engine::Document, query: &Query) -> (Vec<CommentHit>, u64) {
    let mut seen = 0u64;
    if doc.comments_hidden() {
        return (Vec::new(), seen);
    }
    let info = &doc.info;
    let hidden = doc.hidden_comment_types();
    // Each thread's text: the comment's and its replies' (not status changes).
    let tops = pdfcraft_render::thread_tops(&info.annotations);
    let mut texts: HashMap<(usize, usize), String> = HashMap::new();
    for a in info.annotations.iter().filter(|a| a.state.is_none()) {
        let key = (a.page, a.index);
        if let Some(text) = a.contents.as_deref().filter(|t| !t.is_empty()) {
            let all = texts.entry(tops.get(&key).copied().unwrap_or(key)).or_default();
            if !all.is_empty() {
                all.push('\n');
            }
            all.push_str(text);
        }
    }
    let mut hits: Vec<CommentHit> = info
        .annotations
        .iter()
        .filter(|a| a.is_comment() && !a.is_group_member() && !hidden.contains(&a.subtype))
        .filter_map(|a| {
            let text = texts.get(&(a.page, a.index))?;
            let found = query.find_in_text(text, 1);
            seen |= found.found;
            let first = found.ranges.first()?;
            // A match across two lines has no single line to show: the line it starts on stands for it.
            let line = text
                .lines()
                .find(|line| !query.find_in_text(line, 1).ranges.is_empty())
                .or_else(|| text.get(..first.start).and_then(|before| text.lines().nth(before.matches('\n').count())));
            let rect = a.shown_rect(info.pages.get(a.page).map_or(0, |p| p.rotation));
            Some(CommentHit { key: (a.page, a.index), rect, excerpt: shortened(line.unwrap_or_default()) })
        })
        .collect();
    hits.sort_by_key(|h| h.key);
    hits.truncate(MAX_COMMENT_HITS);
    (hits, seen)
}

/// `text` as one line the bar or the panel can show.
fn shortened(text: &str) -> String {
    let mut shown: String = text.chars().take(SHOWN_CHARS).collect();
    if shown.len() < text.len() {
        shown.push('…');
    }
    shown
}

/// The bookmarks whose title holds `query`, in outline order, and which of the query's terms the titles hold. A
/// bookmark that goes to no page of this document (a web address, another file) is left out: finding it must not run it.
fn find_bookmark_hits(outline: &[OutlineItem], query: &Query) -> (Vec<BookmarkHit>, u64) {
    fn walk(items: &[OutlineItem], depth: usize, query: &Query, out: &mut Vec<BookmarkHit>, seen: &mut u64) {
        if depth >= MAX_BOOKMARK_DEPTH {
            return;
        }
        for item in items {
            if out.len() >= MAX_BOOKMARK_HITS {
                return;
            }
            if let Some(page) = item.page {
                let found = query.find_in_text(&item.title, 1);
                *seen |= found.found;
                if !found.ranges.is_empty() {
                    out.push(BookmarkHit { title: item.title.clone(), page, view: item.view });
                }
            }
            walk(&item.children, depth + 1, query, out, seen);
        }
    }
    let (mut hits, mut seen) = (Vec::new(), 0);
    walk(outline, 0, query, &mut hits, &mut seen);
    (hits, seen)
}

/// The comments and bookmarks of `doc` that hold `query`, for a list of results: where each is and what it says,
/// labelled as the Search panel labels them; and which of the query's terms they hold.
pub(crate) fn listed_matches(
    doc: &pdfcraft_engine::Document,
    query: &Query,
    comments: bool,
    bookmarks: bool,
) -> (Vec<pdfcraft_engine::folder_search::Match>, u64) {
    let listed = |page, kind: &str, text| {
        let from = pdfcraft_engine::folder_search::Found::Page;
        pdfcraft_engine::folder_search::Match { from, page, before: format!("{kind}:"), text, after: String::new() }
    };
    let (mut found, mut seen) = (Vec::new(), 0);
    if comments {
        let (hits, terms) = find_comment_hits(doc, query);
        seen |= terms;
        found.extend(hits.into_iter().map(|hit| listed(hit.key.0, tl!("Comment"), hit.excerpt)));
    }
    if bookmarks {
        let (hits, terms) = find_bookmark_hits(&doc.info.outline, query);
        seen |= terms;
        found.extend(hits.into_iter().map(|hit| listed(hit.page, tl!("Bookmark"), shortened(&hit.title))));
    }
    (found, seen)
}

/// The find bar at the page view's top edge, end-aligned. In Edit text mode (`editing`) it offers a
/// Replace row: Replace changes the highlighted match, Replace all every match, each inside its own
/// paragraph.
pub(super) fn find_bar(view: &mut DocView, doc: &pdfcraft_engine::Document, area: Rect, editing: bool, ui: &mut egui::Ui) {
    let pages = doc.info.pages.len();
    // The search is back in the bar, which only searches for the phrase.
    if view.find.as_mut().is_some_and(|f| !f.in_panel && (f.any_word || f.boolean || f.stemming)) {
        if let Some(f) = view.find.as_mut() {
            (f.any_word, f.boolean, f.stemming) = (false, false, false);
        }
        view.rerun_find();
    }
    view.sync_find_comments(doc, editing);
    view.reveal_found_comment(&doc.info);
    view.sync_find_bookmarks(doc, editing);
    view.reveal_found_bookmark(&doc.info);
    let searched = view.session.texts.len() + view.session.text_failed.len();
    let key = view.pane.key;
    let Some(find) = view.find.as_mut() else { return };
    // The Search panel shows this search.
    if find.in_panel {
        find.bar_rect = None;
        return;
    }
    // The query field clears itself on the first Escape and only passes the next one on. Esc
    // takes the reader back to reading in one press, as in 0.22.0 (#9254), so an Escape that
    // emptied a typed query closes the bar in the same pass.
    let had_query = !find.query.is_empty();
    let escape = escape_in_frame(ui.ctx());
    // One id per pane, so two panes' bars do not share a field id (and so the focus).
    let mut included_changed = false;
    let bookmark = find.current_bookmark();
    let shown = ui
        .push_id(("find-bar", key), |ui| {
            TaskBar::at_edge(tl!("Find"), Align::End).show(ui, area.shrink2(egui::vec2(6.0, 12.0)), |ui, _cx| {
                let Find { query, options, matches, bar, replacement, replacing, substitute_font, include_comments, include_bookmarks, .. } =
                    &mut *find;
                // Read before the bar borrows it: the bar may switch the row on in this pass, and the
                // checkbox then follows on the repaint asked for below.
                let replacing_before = *replacing;
                let mut find_bar = FindBar::new(query, options, matches).state(bar).progress(searched, pages);
                if editing {
                    find_bar = find_bar.replace(replacement, replacing);
                }
                let out = ui
                    .vertical(|ui| {
                        let out = find_bar.show(ui);
                        // The bar's options menu is the framework's, so the Replace-only option sits under
                        // the Replace row: off, a paragraph whose font lacks a letter of the new text is
                        // left alone and counted.
                        if editing && replacing_before {
                            Row::new().show(ui, |ui, _| {
                                Checkbox::new(Bind::bound(&mut *substitute_font))
                                    .label(tl!("Use a substitute font if the font lacks letters").to_string())
                                    .show(ui);
                            });
                        }
                        // Off, a search finds page text only; on, it also finds comments (and replies) or bookmark titles
                        // holding the query.
                        if !editing {
                            let before = (*include_comments, *include_bookmarks);
                            Row::new().show(ui, |ui, _| {
                                Checkbox::new(Bind::bound(&mut *include_comments)).label(tl!("Include comments").to_string()).show(ui);
                            });
                            Row::new().show(ui, |ui, _| {
                                Checkbox::new(Bind::bound(&mut *include_bookmarks)).label(tl!("Include bookmarks").to_string()).show(ui);
                            });
                            included_changed = before != (*include_comments, *include_bookmarks);
                            // A bookmark has no highlight on the page: say which one the current match is.
                            if let Some(title) = &bookmark {
                                Text::new(crate::i18n::fmt(tl!("Bookmark: {title}"), &[("title", title)])).show(ui);
                            }
                        }
                        out
                    })
                    .inner;
                if *replacing != replacing_before {
                    ui.ctx().request_repaint();
                }
                out
            })
        })
        .inner;
    find.bar_rect = Some(shown.response.rect);
    find.bar_pass = ui.ctx().cumulative_pass_nr();
    let Some(out) = shown.inner else { return };
    let cleared_by_escape = escape && had_query && view.find.as_ref().is_some_and(|f| f.query.is_empty());
    if out.closed || cleared_by_escape {
        view.find = None;
        return;
    }
    match out.request {
        Some(FindRequest::Replace { .. }) => view.pending_action = Some(ViewAction::Replace { all: false }),
        Some(FindRequest::ReplaceAll { .. }) => view.pending_action = Some(ViewAction::Replace { all: true }),
        _ => {}
    }
    if out.search || included_changed {
        view.rerun_find();
        view.sync_find_comments(doc, editing);
        view.sync_find_bookmarks(doc, editing);
    }
    if out.stepped {
        // The bar already stepped the matches.
        view.show_current_match();
        // The bookmark line was laid out before this step.
        ui.ctx().request_repaint();
    }
    announce_count(view, pages, ui.ctx());
}

/// Says the bar's match count, which changes while the keyboard stays in the Find field: once every page is read, and
/// again whenever it changes, as by stepping to another match.
fn announce_count(view: &mut DocView, pages: usize, ctx: &egui::Context) {
    let searched = view.session.texts.len() + view.session.text_failed.len();
    let Some(find) = view.find.as_mut() else { return };
    let said = (searched >= pages && !find.query.trim().is_empty()).then(|| {
        if find.matches.is_empty() {
            tl!("No matches").to_string()
        } else {
            let current = find.matches.current().map_or(0, |c| c + 1);
            crate::i18n::fmt(tl!("{c} of {n}"), &[("c", &current.to_string()), ("n", &find.matches.len().to_string())])
        }
    });
    if said != find.said_count {
        if let Some(said) = &said {
            announce(ctx, said.clone(), Politeness::Polite);
        }
        find.said_count = said;
    }
}
