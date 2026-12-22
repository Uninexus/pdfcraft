//! Edit ▸ Advanced Search (⇧⌘F): the search in a side panel that lists every match with its
//! context, page by page; click a result to go to it. It shares the find bar's search.
// PLAN: assumed `super::right::PanelResult` (pdf-chrome-w13).

use std::collections::HashMap;

use crate::canvas::Find;
use craft::behavior::{DisplayOrder, ItemSource, Selection, SelectionChange};
use craft::ui::buttons::Button;
use craft::ui::choice::Checkbox;
use craft::ui::contract::Politeness;
use craft::ui::contract::{Bind, CollectionEvent, Props as _, SelectMode, Show as _, ShowCollection as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Row;
use craft::ui::list::{List, ListRow};
use craft::ui::runtime::access::announce;
use craft::ui::runtime::env::Label;
use craft::ui::runtime::focus::{self, FocusTarget};
use craft::ui::style::Span;
use craft::ui::text::NumberField;
use craft::ui::text::TextField;
use pdfcraft_render::PageInfo;
use pdfcraft_render::QueryError;

use super::right::PanelResult;
use crate::PdfCraftApp;
use crate::canvas::Listed;
use crate::folder_search_ui::Action;
use crate::open_docs_search_ui::Action as OpenDocsAction;

/// Glyphs of context shown on each side of a match.
const CONTEXT: usize = 36;
/// The most results listed.
const MAX_RESULTS: usize = 2000;

/// A row of the results: a page's heading, the comments' or bookmarks' heading, or a match by its index in the search's
/// matches.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Hit {
    Page(usize),
    Comments,
    Bookmarks,
    Match(usize),
}

/// The results in display order.
struct Results {
    rows: Vec<Hit>,
    at: HashMap<Hit, usize>,
}

impl DisplayOrder<Hit> for Results {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn key(&self, at: usize) -> Hit {
        self.rows.get(at).cloned().unwrap_or(Hit::Page(0))
    }

    fn index_of(&self, key: &Hit) -> Option<usize> {
        self.at.get(key).copied()
    }
}

impl ItemSource<Hit> for Results {}

/// Why a Boolean query can't be read, in the interface language.
pub(crate) fn query_reason(error: QueryError) -> &'static str {
    match error {
        QueryError::OpenQuote => tl!("A quotation mark has no closing one"),
        QueryError::Parenthesis => tl!("The parentheses don't pair up"),
        QueryError::Operator => tl!("AND, OR and NOT each need words to work on"),
        QueryError::NothingToFind => tl!("Add a word to find: words after NOT are only excluded"),
        QueryError::TooComplex => tl!("This query is too long or too deeply nested"),
    }
}

/// How the query's words are matched: any or all of them, a Boolean query, other forms of words,
/// and nearness. `several` is true where several documents are searched.
fn word_options(ui: &mut egui::Ui, find: &mut Find, several: bool) {
    let before = (find.any_word, find.boolean, find.stemming);
    Row::new().show(ui, |ui, _| {
        Checkbox::new(Bind::bound(&mut find.any_word)).label(tl!("Match any of the words").to_string()).show(ui);
    });
    // "All" and nearness are about whole documents, so they are offered where several are searched.
    if several {
        let all_before = find.all_words;
        Row::new().show(ui, |ui, _| {
            Checkbox::new(Bind::bound(&mut find.all_words)).label(tl!("Match all of the words").to_string()).show(ui);
        });
        if find.all_words && !all_before {
            (find.any_word, find.boolean) = (false, false);
        }
        if find.all_words {
            Row::new().show(ui, |ui, _| {
                Checkbox::new(Bind::bound(&mut find.near)).label(tl!("Only words near each other").to_string()).show(ui);
            });
            if find.near {
                let mut distance = Some(find.distance as f64);
                NumberField::new(tl!("Words apart").to_string(), Bind::bound(&mut distance))
                    .range(1.0..=pdfcraft_render::MAX_PROXIMITY as f64)
                    .step(1.0)
                    .show(ui);
                if let Some(distance) = distance {
                    find.distance = (distance.round() as usize).clamp(1, pdfcraft_render::MAX_PROXIMITY);
                }
            }
        }
    }
    let boolean_before = find.boolean;
    Row::new().show(ui, |ui, _| {
        Checkbox::new(Bind::bound(&mut find.boolean)).label(tl!("Boolean query (AND, OR, NOT)").to_string()).show(ui);
    });
    Row::new().show(ui, |ui, _| {
        Checkbox::new(Bind::bound(&mut find.stemming)).label(tl!("Other forms of English words").to_string()).show(ui);
    });
    // One way of combining words at a time.
    if find.boolean && !boolean_before {
        (find.any_word, find.all_words) = (false, false);
    }
    if find.any_word && !before.0 {
        (find.all_words, find.boolean) = (false, false);
    }
    if before != (find.any_word, find.boolean, find.stemming) {
        find.case_query.clear();
    }
    // Why a Boolean query can't be run: on screen while it holds, and said once when it appears.
    let error = find.query_error();
    if let Some(error) = error {
        if find.said_error != Some(error) {
            announce(ui.ctx(), query_reason(error), Politeness::Polite);
        }
        Text::new(query_reason(error).to_string()).show(ui);
    }
    find.said_error = error;
}

/// Says the result line of a search of `query`, which appears while the keyboard stays where it is: once the search
/// has finished, and again when the query or the result changes. `line` is `None` while a search runs, so progress is
/// not said and a search run again says its result again.
pub(crate) fn announce_result(ctx: &egui::Context, query: &str, line: Option<&str>) {
    let id = egui::Id::unique("search-panel-result");
    let now = line.map(|line| (query.to_owned(), line.to_owned()));
    if ctx.data(|data| data.get_temp::<Option<(String, String)>>(id)).flatten() == now {
        return;
    }
    if let Some((_, line)) = &now {
        announce(ctx, line.clone(), Politeness::Polite);
    }
    ctx.data_mut(|data| data.insert_temp(id, now));
}

/// Draw the Search panel with its query, options, progress and clickable result excerpts.
pub(crate) fn show(app: &mut PdfCraftApp, ui: &mut egui::Ui) -> PanelResult {
    let mut result = PanelResult::default();
    let Some((index, id)) = app.active_ids() else { return result };
    let page_info: &[PageInfo] = app.session.get(id).map_or(&[], |d| &d.info.pages);
    let pages = page_info.len();
    let names: Vec<(u64, String)> = if app.open_docs_search.on {
        (0..app.views.len()).filter_map(|i| Some((app.views.get(i)?.view_key(), crate::canvas::tab_label(app, i)?))).collect()
    } else {
        Vec::new()
    };
    let folder = &mut app.folder_search;
    let open_docs = &mut app.open_docs_search;
    let Some(view) = app.views.get_mut(index) else { return result };
    let searched = view.session.texts.len() + view.session.text_failed.len();
    let Some(find) = view.find.as_mut() else { return result };
    find.in_panel = true;
    Text::new(tl!("What word or phrase would you like to search for?").to_string()).show(ui);
    let field = TextField::search(tl!("Search").to_string(), Bind::bound(&mut find.query))
        .placeholder(tl!("Search"))
        .limit(None)
        .select_on_focus()
        .submits()
        .show(ui);
    // The bar was asked for (⇧⌘F, also with the panel open): the field takes the focus once.
    if find.bar.taken() {
        focus::request(ui.ctx(), FocusTarget::Id(field.response.id));
    }
    let before = (find.options.whole_word, find.options.match_case);
    Row::new().show(ui, |ui, _| {
        Checkbox::new(Bind::bound(&mut find.options.whole_word)).label(tl!("Whole words only").to_string()).show(ui);
        Checkbox::new(Bind::bound(&mut find.options.match_case)).label(tl!("Case-sensitive").to_string()).show(ui);
    });
    if before != (find.options.whole_word, find.options.match_case) {
        find.case_query.clear();
    }
    word_options(ui, find, open_docs.on || folder.on);
    let before = (find.include_comments, find.include_bookmarks);
    Row::new().show(ui, |ui, _| {
        Checkbox::new(Bind::bound(&mut find.include_comments)).label(tl!("Include comments").to_string()).show(ui);
        Checkbox::new(Bind::bound(&mut find.include_bookmarks)).label(tl!("Include bookmarks").to_string()).show(ui);
    });
    // The page view lists them on its next pass.
    if before != (find.include_comments, find.include_bookmarks) {
        ui.ctx().request_repaint();
    }
    if open_docs.on {
        let (query, case, whole) = (find.query.clone(), find.options.match_case, find.options.whole_word);
        let can_search = !query.trim().is_empty() && find.query_error().is_none();
        let wanted = crate::open_docs_search_ui::Wanted {
            query,
            match_case: case,
            whole_word: whole,
            any_word: find.any_word,
            all_words: find.all_words,
            boolean: find.boolean,
            stemming: find.stemming,
            proximity: (find.near && find.all_words).then_some(find.distance),
            comments: find.include_comments,
            bookmarks: find.include_bookmarks,
        };
        // A tab not shown yet has nowhere to read its pages from.
        for view in &mut app.views {
            let ctx = ui.ctx().clone();
            view.ensure_text_queue(app.host.jobs_shared().clone(), craft::host::Wake::new(move || ctx.request_repaint()));
        }
        open_docs.pass(&mut app.views, &app.session, &names, &wanted);
        let action = crate::open_docs_search_ui::section(ui, open_docs, can_search);
        return apply_open_docs(app, action, result);
    }
    if folder.on {
        let can_search = !find.query.trim().is_empty() && find.query_error().is_none();
        let submitted = field.submitted && can_search && folder.folder.is_some() && !folder.running();
        let mut action = crate::folder_search_ui::section(ui, folder, can_search);
        if submitted && action.is_none() {
            action = Some(Action::Search);
        }
        return apply(app, action, result);
    }
    if Button::new(tl!("Search all PDFs in a folder…").to_string()).show(ui).clicked() {
        result.command = Some("edit.search_folder");
    }
    if Button::new(tl!("Search all open documents").to_string()).show(ui).clicked() {
        open_docs.on = true;
    }
    if find.query != find.case_query {
        view.rerun_find();
    }
    let Some(find) = view.find.as_ref() else { return result };
    let matches = find.matches.matches();
    // A query that can't be read has its reason above, not a count.
    let status = if find.query.trim().is_empty() || find.query_error().is_some() {
        String::new()
    } else if matches.is_empty() && searched < pages {
        crate::i18n::fmt(
            if pages == 1 { tl!("Searching… {s} of 1 page") } else { tl!("Searching… {s} of {p} pages") },
            &[("s", &searched.to_string()), ("p", &pages.to_string())],
        )
    } else {
        let n = matches.len();
        let more = if searched < pages {
            crate::i18n::fmt(
                if pages == 1 { tl!(" (searching… {s} of 1 page)") } else { tl!(" (searching… {s} of {p} pages)") },
                &[("s", &searched.to_string()), ("p", &pages.to_string())],
            )
        } else {
            String::new()
        };
        // English keeps its singular; Chinese has no plural.
        let count = if n == 1 { crate::i18n::fmt(tl!("1 instance"), &[]) } else { crate::i18n::fmt(tl!("{n} instances"), &[("n", &n.to_string())]) };
        format!("{count}{more}")
    };
    announce_result(ui.ctx(), &find.query, (searched >= pages && !status.is_empty()).then_some(status.as_str()));
    if !status.is_empty() {
        Text::new(status).show(ui);
    }
    let mut rows = Vec::new();
    let mut last_heading = None;
    for (i, m) in matches.iter().enumerate().take(MAX_RESULTS) {
        let heading = match find.listed(m.page) {
            Some(Listed::Comment { .. }) => Hit::Comments,
            Some(Listed::Bookmark { .. }) => Hit::Bookmarks,
            None if view.session.texts.contains_key(&m.page) => Hit::Page(m.page),
            None => continue,
        };
        if last_heading.as_ref() != Some(&heading) {
            rows.push(heading.clone());
            last_heading = Some(heading);
        }
        rows.push(Hit::Match(i));
    }
    let at = rows.iter().cloned().enumerate().map(|(i, h)| (h, i)).collect();
    let results = Results { rows, at };
    let current = find.matches.current().map(|i| Selection::single(Hit::Match(i))).unwrap_or_default();
    let flat = |s: String| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let out = List::<Hit>::new(tl!("Search results").to_string())
        .select(SelectMode::Single)
        .selection(Bind::given(current))
        .natural_height(true)
        .show_items(ui, &results, &mut |key, _| match key {
            Hit::Page(p) => {
                // The page's label (iv, A-1), as the page box and the other panels show it.
                let label = page_info.get(*p).map_or_else(|| (p + 1).to_string(), |info| info.label.clone());
                ListRow::new(crate::i18n::fmt(tl!("Page {label}"), &[("label", &label)])).section_heading()
            }
            Hit::Comments => ListRow::new(tl!("Comments").to_string()).section_heading(),
            Hit::Bookmarks => ListRow::new(tl!("Bookmarks").to_string()).section_heading(),
            Hit::Match(i) => {
                let Some(m) = matches.get(*i) else { return ListRow::new(Label::Empty) };
                let tip = tl!("Go to this result").to_string();
                match find.listed(m.page) {
                    Some(Listed::Comment { page, excerpt }) => {
                        let on = crate::i18n::fmt(tl!("Page {label}"), &[("label", &(page + 1).to_string())]);
                        return ListRow::new(format!("{on}: {excerpt}")).tooltip(tip);
                    }
                    Some(Listed::Bookmark { title }) => return ListRow::new(title).tooltip(tip),
                    None => {}
                }
                let Some(text) = view.session.texts.get(&m.page) else { return ListRow::new(Label::Empty) };
                let n = text.glyphs.len();
                let range = &m.range;
                let before = flat(text.text_of(range.start.saturating_sub(CONTEXT)..range.start.min(n)));
                let hit = flat(text.text_of(range.start.min(n)..range.end.min(n)));
                let after = flat(text.text_of(range.end.min(n)..range.end.saturating_add(CONTEXT).min(n)));
                let name = format!("…{before} {hit} {after}…");
                ListRow::new(Label::Empty)
                    .lines(vec![
                        Span::new(format!("…{before} ")).muted(),
                        Span::new(hit).highlight().strong(),
                        Span::new(format!(" {after}…")).muted(),
                    ])
                    .accessible_name(name)
                    .tooltip(tl!("Go to this result").to_string())
            }
        });
    let mut go = None;
    for event in &out.events {
        match event {
            CollectionEvent::Selection { change: SelectionChange::Set(keys), .. } => {
                if let Some(Hit::Match(i)) = keys.last() {
                    go = Some(*i);
                }
            }
            CollectionEvent::Activate(Hit::Match(i)) => go = Some(*i),
            _ => {}
        }
    }
    if let Some(i) = go {
        view.go_to_match(i);
    }
    result
}

/// What the folder scope's buttons asked for, done. The panel can't open files itself, and choosing a folder goes
/// through the registered command.
fn apply(app: &mut PdfCraftApp, action: Option<Action>, mut result: PanelResult) -> PanelResult {
    match action {
        Some(Action::Choose) => result.command = Some("edit.search_folder"),
        Some(Action::Search) => app.start_folder_search(),
        Some(Action::Stop) => app.cancel_folder_search(),
        Some(Action::ThisDocument) => app.folder_search.on = false,
        Some(Action::OpenDocuments) => {
            app.folder_search.on = false;
            app.open_docs_search.on = true;
        }
        Some(Action::Open(path, page)) => app.open_search_result(&path, page),
        None => {}
    }
    result
}

/// What the All open documents scope's buttons and results asked for, done.
fn apply_open_docs(app: &mut PdfCraftApp, action: Option<OpenDocsAction>, result: PanelResult) -> PanelResult {
    match action {
        Some(OpenDocsAction::ThisDocument) => {
            app.open_docs_search.on = false;
            for view in &mut app.views {
                view.session.hold_text = false;
            }
        }
        Some(OpenDocsAction::Go(key, page)) => app.go_to_open_doc_result(key, page),
        None => {}
    }
    result
}
