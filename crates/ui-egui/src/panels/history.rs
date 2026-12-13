//! The Undo history panel: the steps Undo and Redo would take, and the checkpoints of the
//! document. A double click or Enter on a step goes to it, and on a checkpoint restores it.
//! Restoring is itself a step, so Undo takes it back. Checkpoints last until the document is closed.

use crate::app::commands::{FocusIf as _, list_focus};
use craft::behavior::{DisplayOrder, ItemSource, SelectionChange};
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, BodyCx, CollectionEvent, Props as _, SelectMode, Show as _, ShowCollection as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Row;
use craft::ui::list::{List, ListRow};
use craft::ui::text::TextField;
use pdfcraft_engine::DocId;

use super::right::PanelResult;
use crate::PdfCraftApp;

/// What the panel keeps between frames.
#[derive(Default)]
pub(crate) struct State {
    /// The name typed for the next checkpoint.
    name: String,
    /// The selected checkpoint, by name, in its document.
    checkpoint: Option<(DocId, String)>,
    /// The selected step: its row, in its document, while there are as many steps each way.
    step: Option<(DocId, usize, (usize, usize))>,
}

/// Rows keyed by their position.
struct Rows(usize);

impl DisplayOrder<usize> for Rows {
    fn len(&self) -> usize {
        self.0
    }
    fn key(&self, at: usize) -> usize {
        at
    }
    fn index_of(&self, key: &usize) -> Option<usize> {
        (*key < self.0).then_some(*key)
    }
}

impl ItemSource<usize> for Rows {}

/// A row of the steps: what it says, and how many steps reach it (`true` takes back).
struct Step {
    text: String,
    go: Option<(bool, usize)>,
}

/// The steps to redo (furthest first), the current state, then those to undo.
fn steps(doc: &pdfcraft_engine::Document) -> Vec<Step> {
    let (undo, redo) = doc.history();
    let said = |wording: &str, label: &pdfcraft_engine::Label, n: usize| {
        crate::i18n::fmt(wording, &[("n", &n.to_string()), ("step", &label.said(tl!(label.wording)))])
    };
    let mut rows: Vec<Step> =
        redo.iter().enumerate().map(|(i, l)| Step { text: said(tl!("Redo {n}: {step}"), l, i + 1), go: Some((false, i + 1)) }).collect();
    rows.reverse();
    rows.push(Step { text: tl!("Current state").to_string(), go: None });
    rows.extend(undo.iter().enumerate().map(|(i, l)| Step { text: said(tl!("Undo {n}: {step}"), l, i + 1), go: Some((true, i + 1)) }));
    rows
}

/// Show the panel for the active document.
pub(crate) fn show(app: &mut PdfCraftApp, ui: &mut egui::Ui, _: &mut BodyCx<'_>) -> PanelResult {
    let mut result = PanelResult::default();
    let Some((_, id)) = app.active_ids() else { return result };
    let Some(doc) = app.session.get(id) else { return result };
    let editable = doc.editable();
    let checkpoints: Vec<String> = doc.checkpoints().into_iter().map(str::to_owned).collect();
    let rows = steps(doc);
    let (undo, redo) = doc.history();
    let depth = (undo.len(), redo.len());
    let take = list_focus(&mut app.panel_focus, crate::RightPanel::History, true);

    let field = TextField::new(tl!("Checkpoint name").to_string(), Bind::bound(&mut app.history_panel.name))
        .placeholder(tl!("Checkpoint name"))
        .limit(Some(pdfcraft_engine::MAX_CHECKPOINT_NAME_CHARS))
        .submits()
        .show(ui);
    if (Button::new(tl!("Add checkpoint").to_string()).enabled(editable).show(ui).clicked() || field.submitted) && editable {
        result.command = Some("edit.checkpoint");
    }

    let selected = app.history_panel.checkpoint.as_ref().filter(|(d, name)| *d == id && checkpoints.contains(name)).map(|(_, name)| name.clone());
    if checkpoints.is_empty() {
        Text::new(tl!("No checkpoints yet. A checkpoint lasts until the document is closed.").to_string()).show(ui);
    } else {
        let out = List::<usize>::new(tl!("Checkpoints").to_string()).natural_height(true).select(SelectMode::Single).show_items(
            ui,
            &Rows(checkpoints.len()),
            &mut |key, _| {
                let Some(name) = checkpoints.get(*key) else { return ListRow::new("") };
                ListRow::new(name.clone())
            },
        );
        let pick = |app: &mut PdfCraftApp, key: usize| {
            if let Some(name) = checkpoints.get(key) {
                app.history_panel.checkpoint = Some((id, name.clone()));
            }
        };
        for event in &out.events {
            match event {
                CollectionEvent::Selection(SelectionChange::Set(keys)) => {
                    if let Some(key) = keys.last() {
                        pick(app, *key);
                    }
                }
                CollectionEvent::Activate(key) => {
                    pick(app, *key);
                    result.command = Some("edit.checkpoint_restore");
                }
                _ => {}
            }
        }
    }
    Row::new().show(ui, |ui, _| {
        if Button::new(tl!("Restore checkpoint").to_string()).enabled(selected.is_some()).show(ui).clicked() {
            result.command = Some("edit.checkpoint_restore");
        }
        if Button::new(tl!("Delete checkpoint").to_string()).enabled(selected.is_some()).show(ui).clicked() {
            result.command = Some("edit.checkpoint_delete");
        }
    });

    let step = app.history_panel.step.filter(|(d, row, seen)| *d == id && *seen == depth && *row < rows.len()).map(|(_, row, _)| row);
    let out = List::<usize>::new(tl!("Undo history").to_string()).focus_if(take).natural_height(true).select(SelectMode::Single).show_items(
        ui,
        &Rows(rows.len()),
        &mut |key, _| {
            let Some(row) = rows.get(*key) else { return ListRow::new("") };
            ListRow::new(row.text.clone())
        },
    );
    let mut go = None;
    for event in &out.events {
        match event {
            CollectionEvent::Selection(SelectionChange::Set(keys)) => {
                if let Some(key) = keys.last() {
                    app.history_panel.step = Some((id, *key, depth));
                }
            }
            CollectionEvent::Activate(key) => go = rows.get(*key).and_then(|r| r.go),
            _ => {}
        }
    }
    let chosen = step.and_then(|row| rows.get(row)).and_then(|r| r.go);
    if Button::new(tl!("Go to this step").to_string()).enabled(chosen.is_some()).show(ui).clicked() {
        go = chosen;
    }
    if let Some((undo, count)) = go {
        app.history_panel.step = None;
        crate::history_ui::go(app, ui.ctx(), undo, count);
    }
    result
}

impl PdfCraftApp {
    /// The selected checkpoint of the active document: the document and the checkpoint's index.
    pub(crate) fn selected_checkpoint(&self) -> Option<(DocId, usize)> {
        let (_, id) = self.active_ids()?;
        let (of, name) = self.history_panel.checkpoint.as_ref()?;
        let at = self.session.get(id)?.checkpoints().iter().position(|s| s == name)?;
        (*of == id).then_some((id, at))
    }

    /// Edit ▸ Add checkpoint: under the name typed in the panel, or a numbered one.
    pub(crate) fn add_checkpoint(&mut self, ctx: &egui::Context) {
        let Some((i, id)) = self.active_ids() else { return };
        // What is being typed on the page belongs to the state being kept.
        if !self.close_text_editors(ctx, i, id) {
            return;
        }
        let Some(doc) = self.session.get(id) else { return };
        let mut name = self.history_panel.name.trim().to_owned();
        if name.is_empty() {
            let used = doc.checkpoints();
            name = (1..=used.len() + 1)
                .map(|n| crate::i18n::fmt(tl!("Checkpoint {n}"), &[("n", &n.to_string())]))
                .find(|name| !used.contains(&name.as_str()))
                .unwrap_or_default();
        }
        match self.session.add_checkpoint(id, &name) {
            Ok(_) => {
                self.history_panel.name.clear();
                self.history_panel.checkpoint = Some((id, name.clone()));
                self.set_right(Some(crate::RightPanel::History));
                self.notify_fmt("Checkpoint added: {name}", &[("name", &name)]);
            }
            Err(e) => self.notify_error(e),
        }
    }

    pub(crate) fn restore_selected_checkpoint(&mut self, ctx: &egui::Context) {
        let Some((_, at)) = self.selected_checkpoint() else { return };
        if let Some(label) = self.travel(ctx, |session, id| session.restore_checkpoint(id, at)) {
            let name = label.value.unwrap_or_default();
            self.notify_fmt("Restored checkpoint: {name}", &[("name", &name)]);
        }
    }

    pub(crate) fn delete_selected_checkpoint(&mut self) {
        let Some((id, at)) = self.selected_checkpoint() else { return };
        match self.session.remove_checkpoint(id, at) {
            Ok(name) => {
                self.history_panel.checkpoint = None;
                self.notify_fmt("Deleted checkpoint: {name}", &[("name", &name)]);
            }
            Err(e) => self.notify_error(e),
        }
    }
}
