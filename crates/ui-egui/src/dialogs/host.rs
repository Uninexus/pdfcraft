//! The app's dialog host: runs the stack dialogs and the windows beside them each pass, then hands each area its
//! results. Every area opens its dialogs through [`open`] or [`open_over`] and reads its answers in its own pass.

use craft::review::ui::signature::SignaturePadDialog;
use craft::ui::dialog::{DialogId, StackDialog, dialog_id};
use craft::ui::patterns::form_dialogs::{DialogFields, HostedParamDialog};

use crate::PdfCraftApp;

/// Runs the dialogs for one pass: the stack dialogs, then the windows that are not stack dialogs, then the results.
/// Each pass of a frame shows every dialog again and applies only its own input (`DialogHost::run`); a result is
/// stored on the pass its dialog finished and taken once, so a second pass routes nothing twice.
pub(crate) fn run(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    // Keep Sign first, not with the other windows below: the signature pad it opens runs on the host over it. Dialogs
    // are told apart by the order they are shown in, and the modal shown last takes the focus, so shown after the host
    // Sign would change identity when the pad appears and keep the focus under it.
    let draw_signature = crate::sign_ui::dialog::show(app, ui);
    // The pad Sign opened goes with its draft: left open, it would no longer say whose signature it replaces.
    if app.signature_pad_for_signing && app.sign_draft.is_none() {
        app.dialogs.cancel::<SignaturePadDialog>(&ctx);
    }
    // Before the host draws: an open Space Audit must not paint the figures of a document no longer in front.
    crate::optimize_ui::follow_space_audit(app);
    #[cfg(not(target_arch = "wasm32"))]
    let update_was_open = app.dialogs.is_open::<craft::update::stack_dialogs::UpdatePromptDialog>();
    app.dialogs.run(ui);
    // Opened after the host ran, so the pad shows from the next pass and sees none of the input that asked for it.
    if draw_signature {
        super::signature::open_for_signing(app);
        ctx.request_repaint();
    }
    // Record a visible offer, even when the user closes the app without answering it. A check that
    // failed, found nothing or is queued behind another startup dialog has shown no prompt.
    #[cfg(not(target_arch = "wasm32"))]
    if !update_was_open && app.dialogs.is_open::<craft::update::stack_dialogs::UpdatePromptDialog>() {
        app.last_update_prompt_day = Some(app.session.today());
        app.save_settings();
    }
    windows(app, ui);
    results(app, &ctx);
}

/// Opens `dialog` on the host. Opening a dialog ends the Sign window's password draft.
pub(crate) fn open<D: StackDialog>(app: &mut PdfCraftApp, dialog: D) -> DialogId {
    let id = app.dialogs.open(dialog);
    super::discard_inactive_password_drafts(app);
    id
}

/// Opens `dialog` above the dialog on top of the stack, which stays open under it; with none open, as [`open`].
pub(crate) fn open_over<D: StackDialog>(app: &mut PdfCraftApp, dialog: D) -> DialogId {
    let id = match app.dialogs.stack().top() {
        Some(parent) => app.dialogs.open_child(dialog, parent),
        None => app.dialogs.open(dialog),
    };
    super::discard_inactive_password_drafts(app);
    id
}

/// The windows the app keeps beside the host: movable, so the page under them stays in view.
fn windows(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    app.show_preferences(ui);
    app.show_shortcuts(ui);
    app.password_pass(ui);
    crate::workflows::js_dialogs::show(app, ui);
    super::readiness_ui::show(app, ui);
    super::ai_ui::show(app, ui);
    super::javascripts_ui::show(app, ui);
    super::model3d_ui::show(app, ui);
    super::signing_plan_ui::show(app, ui);
    super::signature_report_ui::show(app, ui);
    crate::redact_ui::dialogs::show_props(app, ui);
    crate::redact_ui::dialogs::show_search(app, ui);
    crate::redact_ui::dialogs::show_hidden(app, ui);

    crate::sign_ui::cert_viewer::show(app, ui);
}

/// Hands each area the answers its dialogs gave. `DialogHost::take` yields a result only once its dialog finished,
/// so every pass runs whatever is open.
fn results(app: &mut PdfCraftApp, ctx: &egui::Context) {
    // Dialogs.
    app.rename_pass(ctx);
    app.properties_pass(ctx);
    app.page_dialogs_pass(ctx);

    app.page_props_pass(ctx);
    app.bookmarks_from_styles_pass(ctx);
    app.suggest_bookmarks_pass(ctx);
    app.about_pass(ctx);
    app.pin_tools_pass(ctx);
    app.marks_pass(ctx);
    app.bates_files_pass(ctx);
    app.printer_marks_pass(ctx);
    app.convert_colours_pass(ctx);
    app.fix_hairlines_pass(ctx);
    app.page_boxes_pass(ctx);
    app.page_transitions_pass(ctx);
    app.page_scale_pass(ctx);
    app.page_scale_shared_pass(ctx);
    app.protect_pass(ctx);
    app.pdfa_pass(ctx);
    app.pdfx_verify_pass();
    app.pdf20_structure_pass();
    app.reference_xobjects_pass(ctx);
    app.ink_manager_pass(ctx);
    app.media_actions_pass(ctx);
    app.word_count_pass(ctx);
    app.signature_properties_pass(ctx);
    app.prompts_pass(ctx);
    app.attachment_description_pass(ctx);
    // Comments.
    app.comment_props_pass(ctx);
    app.create_stamp_pass(ctx);
    app.summarize_pass();

    crate::colour_picker::colour_picker_pass(app, ctx);
    // Forms.
    if let Some(result) = app.dialogs.take::<SignaturePadDialog>() {
        super::signature::finish(app, result);
    }
    crate::prepare::dialog::finish(ctx, app);
    crate::bulk_fields::finish(ctx, app);
    crate::field_table_ui::pass(app, ctx);
    if let Some(fields) = param_ok(app, "redact.pages") {
        crate::redact_ui::dialogs::finish_pages(ctx, app, &fields);
    }
    if let Some(fields) = param_ok(app, super::bookmark_url_ui::KEY) {
        super::bookmark_url_ui::finish(ctx, app, &fields);
    }
    if let Some(fields) = param_ok(app, super::field_copies_ui::KEY) {
        super::field_copies_ui::finish(ctx, app, &fields);
    }
    if let Some(fields) = param_ok(app, super::role_class_map::ROLE_KEY) {
        super::role_class_map::finish_role_map(ctx, app, &fields);
    }
    if let Some(fields) = param_ok(app, super::role_class_map::CLASS_KEY) {
        super::role_class_map::finish_class_map(ctx, app, &fields);
    }
    if let Some(fields) = param_ok(app, super::associated_files::ATTACH_KEY) {
        super::associated_files::finish_attach(ctx, app, &fields);
    }
    if let Some(fields) = param_ok(app, super::associated_files::RELATIONSHIP_KEY) {
        super::associated_files::finish_relationship(ctx, app, &fields);
    }
    if let Some(fields) = param_ok(app, "form.duplicate_field") {
        super::duplicate_field::finish(ctx, app, &fields);
    }
    // Edit.
    app.link_props_pass(ctx);
    if let Some(fields) = param_ok(app, crate::bates_remove::KEY) {
        crate::bates_remove::finish(ctx, app, &fields);
    }
    // Print and OCR.
    app.print_pass(ctx);
    app.recognize_text_pass(ctx);
    app.enhance_scan_pass(ctx);
    app.flatten_transparency_pass(ctx);
    app.white_margins_pass(ctx);
    app.optimize_batch_pass(ctx);
    app.redact_folder_pass(ctx);
    // Workflows.
    crate::optimize_ui::pass(app, ctx);
    crate::create_ui::pass(app, ctx);
    crate::a11y_ui::pass(ctx, app);
    crate::actions_ui::pass(app);
    crate::sign_preview_ui::pass(app);
    crate::history_ui::pass(app, ctx);
    crate::export_ui::pass(ctx, app);
    crate::compare_ui::pass(app, ctx);
    // Shell.
    app.recovery_pass(ctx);
    app.close_guard_pass(ctx);
    app.save_flow_pass(ctx);
}

/// The confirmed values of the parameter dialog opened for `key`, once. A `HostedParamDialog`'s id is
/// `dialog_id(key)` and it keeps its result apart by that id, so no other owner's take reaches it.
fn param_ok(app: &mut PdfCraftApp, key: &str) -> Option<DialogFields> {
    let result = app.dialogs.take_by_id::<HostedParamDialog>(dialog_id(key))?;
    result.ok().map(|r| r.fields)
}
