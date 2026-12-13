//! Edit ▸ Undo history: the active document's steps, and going back (or forward) to one of them.

use craft::ui::dialog::{DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::patterns::form_dialogs::{ListManager, ListManagerAction, ListManagerChoice, ListManagerEntry, ListManagerWords};
use craft::ui::runtime::env::Env;
use egui::Ui;
use pdfcraft_engine::{DocId, Label};

use crate::PdfCraftApp;

/// The most steps listed each way: more would not be a list anyone reads.
const MAX_LISTED: usize = 200;

/// The list of steps, for the document it was opened on.
pub(crate) struct HistoryDialog {
    id: DialogId,
    doc: DocId,
    /// How many steps there were each way, so an answer to an outdated list does nothing.
    depth: (usize, usize),
    entries: Vec<ListManagerEntry>,
}

impl StackDialog for HistoryDialog {
    type Result = (DocId, (usize, usize), String);

    fn id(&self) -> DialogId {
        self.id
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<Self::Result>> {
        let words = Env::of(ui).words::<ListManagerWords>();
        let mut go = ListManagerAction::run(&words);
        go.label = tl!("Go to this step").into();
        let actions = [go];
        let shown = ListManager::new(tl!("Undo history"), tl!("Step"), self.entries.as_slice(), actions.as_slice()).show(ui);
        match (shown.choice, shown.closed) {
            (Some(ListManagerChoice { entry: Some(entry), .. }), _) => Some(DialogResult::Ok((self.doc, self.depth, entry))),
            (Some(_), _) | (None, Some(_)) => Some(DialogResult::Cancel),
            (None, None) => None,
        }
    }
}

/// An entry: `u3` takes back the three latest steps, `r2` puts two taken back ones in again.
fn entry(id: String, wording: &str, description: &str, step: &Label, number: usize) -> ListManagerEntry {
    let n = number.to_string();
    let name = crate::i18n::fmt(wording, &[("n", &n), ("step", &step.said(tl!(step.wording)))]);
    ListManagerEntry::new(id, name).description(crate::i18n::fmt(description, &[("n", &n)]))
}

/// Lists the active document's steps: those to redo (furthest first), then those to undo.
pub(crate) fn open(app: &mut PdfCraftApp) {
    let Some((_, id)) = app.active_ids() else { return };
    let Some(doc) = app.session.get(id) else { return };
    let (undo, redo) = doc.history();
    if undo.is_empty() && redo.is_empty() {
        return app.notify_tr("There is nothing to undo or redo yet");
    }
    let mut entries: Vec<ListManagerEntry> = redo
        .iter()
        .take(MAX_LISTED)
        .enumerate()
        .map(|(i, l)| entry(format!("r{}", i + 1), tl!("Redo {n}: {step}"), tl!("Steps this puts back: {n}"), l, i + 1))
        .collect();
    entries.reverse();
    entries.extend(
        undo.iter()
            .take(MAX_LISTED)
            .enumerate()
            .map(|(i, l)| entry(format!("u{}", i + 1), tl!("Undo {n}: {step}"), tl!("Steps this takes back: {n}"), l, i + 1)),
    );
    let depth = (undo.len(), redo.len());
    crate::dialogs::host::open(app, HistoryDialog { id: dialog_id("edit.history"), doc: id, depth, entries });
}

/// Takes the dialog's answer: step one at a time, stopping at the first step that doesn't apply.
pub(crate) fn pass(app: &mut PdfCraftApp, ctx: &egui::Context) {
    let Some(DialogResult::Ok((id, depth, entry))) = app.dialogs.take::<HistoryDialog>() else { return };
    let now = app.session.get(id).map(|d| {
        let (undo, redo) = d.history();
        (undo.len(), redo.len())
    });
    if app.active_ids().map(|(_, active)| active) != Some(id) || now != Some(depth) {
        return app.notify_tr("The document changed; open the undo history again");
    }
    let (direction, count) = entry.split_at(entry.len().min(1));
    let Ok(count) = count.parse::<usize>() else { return };
    go(app, ctx, direction == "u", count);
}

/// Takes back (`undo`) or puts back `count` steps, one at a time, stopping at the first step that
/// doesn't apply.
pub(crate) fn go(app: &mut PdfCraftApp, ctx: &egui::Context, undo: bool, count: usize) {
    let mut done = 0;
    while done < count && app.history_step(ctx, undo, count == 1) {
        done += 1;
    }
    // One notice for the whole jump, with what was really done if a step stopped it.
    if count > 1 && done > 0 {
        let n = done.to_string();
        app.notify_fmt(if undo { "Steps taken back: {n}" } else { "Steps put back: {n}" }, &[("n", &n)]);
    }
}
