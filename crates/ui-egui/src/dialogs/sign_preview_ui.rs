//! Sign ▸ Check before signing: what in the document could look or behave differently later.

use craft::ui::contract::{Bind, Show as _};
use craft::ui::dialog::{DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::display::{Shade, Text};
use craft::ui::patterns::form_dialogs::FormDialog;
use craft::ui::sections::{DialogRole, FooterButton};
use egui::Ui;
use pdfcraft_engine::sign_preview::{Finding, sign_preview};

use crate::PdfCraftApp;

/// The report on the document it was opened on.
pub(crate) struct SignPreviewDialog {
    id: DialogId,
    findings: Vec<Finding>,
}

impl StackDialog for SignPreviewDialog {
    type Result = ();

    fn id(&self) -> DialogId {
        self.id
    }

    fn show(&mut self, ui: &mut Ui, _: &DialogStack) -> Option<DialogResult<()>> {
        let findings = &self.findings;
        let close = FooterButton::new(tl!("Close").to_string(), DialogRole::Cancel);
        let mut nothing = ();
        let out = FormDialog::new(tl!("Check before signing").to_string(), Bind::bound(&mut nothing)).shaped(|d| d.buttons([close])).show(
            ui,
            |ui, _, ()| {
                if findings.is_empty() {
                    Text::new(tl!("Nothing was found that could change what the document shows.").to_string()).show(ui);
                }
                for f in findings {
                    let line = crate::i18n::fmt(tl!(f.wording), &[("n", &f.count.to_string())]);
                    Text::new(line).show(ui);
                    if !f.names.is_empty() {
                        Text::new(f.names.join(", ")).shade(Shade::Muted).show(ui);
                    }
                }
                Text::new(tl!("This looks for the usual causes. It is not a guarantee.").to_string()).shade(Shade::Muted).show(ui);
                true
            },
        );
        out.closed.map(|_| DialogResult::Cancel)
    }
}

/// Open the report for the active document.
pub(crate) fn open(app: &mut PdfCraftApp) {
    let Some((_, id)) = app.active_ids() else { return };
    let Some(doc) = app.session.get(id) else { return };
    let findings = sign_preview(&doc.info);
    crate::dialogs::host::open(app, SignPreviewDialog { id: dialog_id("sign.preview"), findings });
}

/// Drops the answer of a closed report.
pub(crate) fn pass(app: &mut PdfCraftApp) {
    let _ = app.dialogs.take::<SignPreviewDialog>();
}
