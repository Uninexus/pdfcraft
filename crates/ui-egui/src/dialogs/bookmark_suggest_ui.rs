//! Suggest bookmarks (#6020): the bookmark tree the engine proposes from the document's headings
//! ([`pdfcraft_engine::suggest_outline`]), listed for review with a check box per heading.
//! Add bookmarks writes the checked ones after the existing bookmarks as one undo step. The
//! headings are looked for on the host's job queue; closing the dialog drops the queue, which
//! cancels the search. A review stays as it is if the document changes under it, and Add
//! bookmarks then adds nothing and says why.

use std::borrow::Cow;

use craft::behavior::{ColumnKey, ColumnWidth, DisplayOrder, ItemSource, Selection};
use craft::host::queue::{Cancel, JobQueue, Priority, QueueOptions};
use craft::theme::variant::Tone;
use craft::ui::contract::{
    Bind, CollectionEvent, ColumnSpec, Politeness, Props as _, SelectMode, Show as _, ShowCollection as _, ShowContainer as _, Sizing, SpaceAction,
    ToggleColumn,
};
use craft::ui::dialog::{Dialog, DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::display::{Shade, Spinner, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::list::{List, ListRow, ToggleCell, ToggleState};
use craft::ui::notices::{Notice, NoticeLayout};
use craft::ui::runtime::env::Label;
use craft::ui::runtime::focus::FocusRequest;
use craft::ui::sections::{DialogRole, FooterButton};
use egui::Ui;
use pdfcraft_engine::suggest_outline::{OutlineSource, OutlineSuggestion};
use pdfcraft_engine::{DocId, Edit, OutlineNode};

use crate::PdfCraftApp;
use crate::app::commands::FocusIf as _;
use crate::side_panels::{PanelId, set_panel_visible};

/// The check box column.
const CHECK: ColumnKey = ColumnKey::new("check");
/// The heading column.
const TITLE: ColumnKey = ColumnKey::new("title");
/// The page column.
const PAGE: ColumnKey = ColumnKey::new("page");
/// The deepest level shown indented; deeper rows stay at it.
const MAX_INDENT: usize = 8;
/// Rows shown before the list scrolls.
const LIST_ROWS: u16 = 12;

/// One suggested heading, in the order of the tree (parents before their children).
struct Heading {
    depth: usize,
    title: String,
    /// The page as the page box names it.
    page: String,
    checked: bool,
}

/// A finished suggestion under review.
struct Review {
    tree: Vec<OutlineNode>,
    rows: Vec<Heading>,
    /// The rows picked in the list: Space on one of them sets all their boxes.
    picked: Selection<usize>,
    source: OutlineSource,
    pages: usize,
    pages_read: usize,
    truncated: bool,
}

impl Review {
    fn new(found: &OutlineSuggestion, page_label: impl Fn(usize) -> String) -> Self {
        fn flatten(nodes: &[OutlineNode], depth: usize, page_label: &dyn Fn(usize) -> String, rows: &mut Vec<Heading>) {
            // The tree nests at most 32 levels (`OutlineSuggestion::tree`).
            for node in nodes {
                let page = node.page.map_or_else(String::new, |p| crate::i18n::fmt(tl!("Page {n}"), &[("n", &page_label(p))]));
                rows.push(Heading { depth, title: node.title.clone(), page, checked: true });
                flatten(&node.children, depth.saturating_add(1), page_label, rows);
            }
        }
        let tree = found.tree();
        let mut rows = Vec::new();
        flatten(&tree, 0, &page_label, &mut rows);
        Review {
            tree,
            rows,
            picked: Selection::default(),
            source: found.source,
            pages: found.pages,
            pages_read: found.pages_read,
            truncated: found.truncated,
        }
    }

    fn checked(&self) -> usize {
        self.rows.iter().filter(|r| r.checked).count()
    }

    /// The tree of the checked headings. The headings under an unchecked one take its place.
    fn chosen(&self) -> Vec<OutlineNode> {
        fn keep(nodes: &[OutlineNode], rows: &mut std::slice::Iter<'_, Heading>) -> Vec<OutlineNode> {
            let mut out = Vec::new();
            for node in nodes {
                let checked = rows.next().is_some_and(|r| r.checked);
                let children = keep(&node.children, rows);
                if checked {
                    out.push(OutlineNode { children, ..node.clone() });
                } else {
                    out.extend(children);
                }
            }
            out
        }
        keep(&self.tree, &mut self.rows.iter())
    }
}

impl DisplayOrder<usize> for Review {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn index_of(&self, key: &usize) -> Option<usize> {
        (*key < self.rows.len()).then_some(*key)
    }

    /// The level the list reports; only the indent drawn is capped.
    fn depth(&self, at: usize) -> usize {
        self.rows.get(at).map_or(0, |r| r.depth)
    }

    fn text(&self, at: usize) -> Option<Cow<'_, str>> {
        self.rows.get(at).map(|r| Cow::Borrowed(r.title.as_str()))
    }
}

impl ItemSource<usize> for Review {
    fn toggled(&self, at: usize, column: &ColumnKey) -> bool {
        *column == CHECK && self.rows.get(at).is_some_and(|r| r.checked)
    }
}

/// Where the dialog is.
enum State {
    /// The headings are being looked for.
    Looking,
    Review(Review),
    /// There is nothing to review, for this reason.
    Refused(&'static str),
}

/// What Add bookmarks answers with.
pub(crate) struct Chosen {
    doc: DocId,
    generation: u64,
    bookmarks: Vec<OutlineNode>,
}

/// Suggest bookmarks, owned by the dialog host.
pub(crate) struct SuggestBookmarksDialog {
    id: DialogId,
    doc: DocId,
    /// The document's edit generation the running or finished search read.
    generation: Option<u64>,
    /// Jobs are keyed by the generation they read; a result of any other is stale.
    queue: JobQueue<u64, OutlineSuggestion>,
    state: State,
    /// The document has bookmarks of its own.
    has_bookmarks: bool,
    /// The list takes the keyboard the first time it shows.
    take_focus: bool,
}

impl SuggestBookmarksDialog {
    /// Starts the search, and takes its result when it arrives. A document that changes while it
    /// is searched is searched again; a finished review, with its check boxes, is kept.
    fn update(&mut self, doc: &pdfcraft_engine::Document) {
        let generation = doc.edit_generation();
        self.has_bookmarks = !doc.info.outline.is_empty();
        if self.generation != Some(generation) && matches!(self.state, State::Looking) {
            self.queue.reprioritize(|_, _| None);
            self.generation = Some(generation);
            self.state = if !doc.allows_copying() {
                State::Refused(tl!("The document's security settings don't allow copying text and images"))
            } else if let Some(job) = doc.suggest_outline_job() {
                self.queue.submit(generation, Priority::VISIBLE, move |cancel: &Cancel| job.run(&|| cancel.is_cancelled()));
                State::Looking
            } else {
                State::Refused(tl!("This document can't be read for editing, so no bookmarks can be suggested."))
            };
        }
        if !matches!(self.state, State::Looking) {
            return;
        }
        // Waiting work whose lane the host dropped gets another.
        self.queue.resume();
        // Asked before draining: a job that ends in between has left its result to take.
        let pending = self.queue.contains(&generation);
        while let Some(finished) = self.queue.try_recv() {
            if finished.key == generation {
                let pages = &doc.info.pages;
                let page_label = |p: usize| pages.get(p).map_or_else(|| p.saturating_add(1).to_string(), |page| page.label.clone());
                self.state = State::Review(Review::new(&finished.result, page_label));
                self.take_focus = true;
            }
        }
        // The queue delivers nothing for a job that panicked.
        if !pending && matches!(self.state, State::Looking) {
            self.state = State::Refused(tl!("The search for headings stopped unexpectedly. Nothing was changed."));
        }
    }
}

/// A line that is read out when it appears.
fn announced(ui: &mut Ui, tone: Tone, salt: usize, text: impl Into<Label>) {
    Notice::new(tone, text).layout(NoticeLayout::Inline).announce(Politeness::Polite).id_salt(salt).show(ui);
}

/// What was found, and where it came from.
fn summary(review: &Review) -> String {
    let template = match (review.source, review.rows.len()) {
        (_, 0) => tl!("No headings were found, so there is nothing to add."),
        (OutlineSource::Structure, 1) => tl!("1 heading found in the document's tags."),
        (OutlineSource::Structure, _) => tl!("{n} headings found in the document's tags."),
        (OutlineSource::Layout, 1) => tl!("1 heading found from how the text looks. Check it before adding it."),
        (OutlineSource::Layout, _) => tl!("{n} headings found from how the text looks. Check them before adding them."),
    };
    crate::i18n::fmt(template, &[("n", &review.rows.len().to_string())])
}

/// The review: what was found, what may be missing, what Add bookmarks will do, and the list.
fn review_body(ui: &mut Ui, review: &mut Review, has_bookmarks: bool, take_focus: &mut bool) {
    announced(ui, Tone::Info, 0, summary(review));
    if review.truncated {
        let mut warning = tl!("The list may be incomplete: some headings may have been left out.").to_string();
        if review.pages_read < review.pages {
            warning.push(' ');
            warning.push_str(&crate::i18n::fmt(
                tl!("Only {read} of {pages} pages were read."),
                &[("read", &review.pages_read.to_string()), ("pages", &review.pages.to_string())],
            ));
        }
        announced(ui, Tone::Warn, 1, warning);
    }
    if review.rows.is_empty() {
        Text::new(tl!("New bookmarks from text styles… lets you choose which text becomes a bookmark.")).show(ui);
        return;
    }
    Text::new(tl!("Checked headings are added as bookmarks. Headings under an unchecked one are kept and move up a level."))
        .shade(Shade::Muted)
        .show(ui);
    if has_bookmarks {
        Text::new(tl!("The document's existing bookmarks are kept. The new ones are added after them.")).show(ui);
    }
    let columns = vec![
        ColumnSpec::toggle(CHECK, Label::Empty, ToggleColumn::sweepable()),
        ColumnSpec::new(TITLE, Label::Empty, ColumnWidth::fill(1.0)),
        ColumnSpec::new(PAGE, Label::Empty, ColumnWidth::Content),
    ];
    let take = std::mem::take(take_focus).then_some(FocusRequest::Take);
    // Out of the review while the list also reads it.
    let mut picked = std::mem::take(&mut review.picked);
    let out = List::<usize>::new(tl!("Suggested bookmarks").to_string())
        .focus_if(take)
        .header(false)
        .tree(true)
        .select(SelectMode::Multi)
        .selection(Bind::bound(&mut picked))
        .space(SpaceAction::ToggleCell)
        .sizing(Sizing::Content)
        .max_rows(LIST_ROWS)
        .columns(columns)
        .show_items(ui, &*review, &mut |key, icx| {
            let Some(heading) = review.rows.get(*key) else { return ListRow::new("") };
            ListRow::new(heading.title.clone())
                .depth(heading.depth.min(MAX_INDENT))
                .cells(icx.cells())
                .state(icx.row.clone())
                .toggle(ToggleCell::check(CHECK, ToggleState::of(heading.checked), tl!("Include {row}")))
                .cell(PAGE, heading.page.clone())
        });
    review.picked = picked;
    for event in &out.events {
        if let CollectionEvent::Toggle(edit) = event
            && let Some(cell) = edit.landed()
            && let Some(heading) = review.rows.get_mut(cell.key)
        {
            heading.checked = cell.on;
        }
    }
    Text::new(crate::i18n::fmt(tl!("{n} of {total} checked"), &[("n", &review.checked().to_string()), ("total", &review.rows.len().to_string())]))
        .shade(Shade::Muted)
        .show(ui);
}

impl StackDialog for SuggestBookmarksDialog {
    type Result = Chosen;

    fn id(&self) -> DialogId {
        self.id
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<Chosen>> {
        let Self { doc, generation, state, has_bookmarks, take_focus, .. } = self;
        let buttons = match state {
            State::Looking => vec![FooterButton::new(tl!("Cancel"), DialogRole::Cancel)],
            State::Review(review) if !review.rows.is_empty() => vec![
                FooterButton::new(tl!("Add bookmarks"), DialogRole::Accept).enabled(review.checked() > 0),
                FooterButton::new(tl!("Cancel"), DialogRole::Cancel),
            ],
            State::Review(_) | State::Refused(_) => vec![FooterButton::new(tl!("Close"), DialogRole::Cancel)],
        };
        let shown = Dialog::new(tl!("Suggest bookmarks")).buttons(buttons).show(ui, |ui, _| {
            Stack::new().show(ui, |ui, _| match state {
                State::Looking => {
                    Row::new().show(ui, |ui, _| {
                        Spinner::new().show(ui);
                        Text::new(tl!("Looking for headings…")).show(ui);
                    });
                }
                State::Review(review) => review_body(ui, review, *has_bookmarks, take_focus),
                State::Refused(why) => announced(ui, Tone::Warn, 2, *why),
            });
        });
        shown.output.result(|| Chosen {
            doc: *doc,
            generation: generation.unwrap_or_default(),
            bookmarks: match state {
                State::Review(review) => review.chosen(),
                State::Looking | State::Refused(_) => Vec::new(),
            },
        })
    }
}

impl PdfCraftApp {
    /// Opens Suggest bookmarks for the active document; its headings are looked for in the background.
    pub(crate) fn open_suggest_bookmarks(&mut self) {
        let Some((_, doc)) = self.active_ids() else { return };
        let options = QueueOptions { lanes: 1, name: "suggest-bookmarks", ..QueueOptions::default() };
        let dialog = SuggestBookmarksDialog {
            id: dialog_id("suggest-bookmarks"),
            doc,
            generation: None,
            queue: JobQueue::new(self.host.jobs_shared().clone(), self.wake.clone(), options),
            state: State::Looking,
            has_bookmarks: false,
            take_focus: false,
        };
        crate::dialogs::host::open(self, dialog);
    }

    /// One pass over Suggest bookmarks: feeds it its document, or adds what Add bookmarks chose.
    pub(crate) fn suggest_bookmarks_pass(&mut self, ctx: &egui::Context) {
        if let Some(result) = self.dialogs.take::<SuggestBookmarksDialog>() {
            if let DialogResult::Ok(chosen) = result {
                self.add_suggested_bookmarks(ctx, chosen);
            }
            return;
        }
        let Some(dialog) = self.dialogs.get_mut::<SuggestBookmarksDialog>() else { return };
        match self.session.get(dialog.doc) {
            Some(doc) => dialog.update(doc),
            None => {
                self.dialogs.cancel::<SuggestBookmarksDialog>(ctx);
            }
        }
    }

    fn add_suggested_bookmarks(&mut self, ctx: &egui::Context, chosen: Chosen) {
        if chosen.bookmarks.is_empty() {
            return;
        }
        // The document the headings came from, even if another tab is active by now.
        let Some(i) = self.views.iter().position(|v| v.id == chosen.doc) else { return };
        if self.session.get(chosen.doc).map(|d| d.edit_generation()) != Some(chosen.generation) {
            self.notify_tr("The document changed while the suggestions were shown, so no bookmarks were added.");
            return;
        }
        self.active = Some(i);
        let edit = Edit::ImportBookmarks { parent: Vec::new(), index: usize::MAX, bookmarks: chosen.bookmarks, replace: false };
        if self.apply_edit(ctx, edit) {
            if let (Some(doc), Some(view)) = (self.session.get(chosen.doc), self.views.get_mut(i)) {
                view.bookmarks_open = crate::panels::bookmarks::opened_as_filed(&doc.info.outline);
            }
            set_panel_visible(self, PanelId::Bookmarks, true);
        }
    }
}
