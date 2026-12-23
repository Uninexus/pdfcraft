use craft::ui::contract::{BodyCx, Props as _, Show as _};

use super::bookmarks::BmAction;
use super::{Nav, PdfCraftApp, RightPanel};
use crate::canvas::page_end::PageEnd;

/// What a side panel's body asked for. The post-pass of [`panel_body`] applies it, so one pass makes one edit.
#[derive(Default)]
pub(crate) struct PanelResult {
    /// Where the view goes.
    pub nav: Option<Nav>,
    /// One engine edit.
    pub edit: Option<pdfcraft_engine::Edit>,
    /// A bookmark action.
    pub bookmark: Option<BmAction>,
    /// The form field and widget whose properties open.
    pub field_properties: Option<(String, usize)>,
    /// An attachment and whether to open it instead of saving it.
    pub attachment: Option<(usize, bool)>,
    /// A layer and its new visibility.
    pub layer: Option<(usize, bool)>,
    /// A command to run, by id.
    pub command: Option<&'static str>,
    /// A notice to show, an English key.
    pub notice: Option<&'static str>,
}

/// Draw the body of side panel `panel` and apply its navigation, layer, bookmark or edit actions. The dock shows the
/// panel's tab, header and menu.
pub fn panel_body(app: &mut PdfCraftApp, ui: &mut egui::Ui, cx: &mut BodyCx<'_>, panel: RightPanel) {
    let ctx = ui.ctx().clone();
    let Some((index, id)) = app.active_ids() else { return };
    // The start of the panel, for one opened by keys that has no list to take the focus.
    let waiting = app.panel_focus.is_some_and(|(wanted, passes)| wanted == panel && passes <= 1);
    let start = (waiting || app.panel_stop == Some(panel)).then(|| {
        let name = crate::i18n::fmt(tl!("{name} panel"), &[("name", &crate::side_panels::side_label(panel))]);
        let at = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), 1.0));
        let whole = ui.max_rect();
        let stop = PageEnd::new(name).id(egui::Id::unique(("pdfcraft-panel-start", crate::side_panels::PanelId::from(panel).name())));
        let stop = stop.show_at(ui, at);
        if stop.focused {
            crate::canvas::page_end::ring(ui, whole);
        }
        stop
    });
    // PLAN: the replies line of Comments and the "{n} pages selected" note of Pages are the first line of those
    // bodies (L-86): `comments_panel::show` (pdf-comments-w12) and `pages::body` (pdf-chrome-w14) draw them.
    let mut result = match panel {
        RightPanel::Bookmarks => super::bookmarks::body(app, ui),
        RightPanel::Pages => super::pages::body(app, ui),
        RightPanel::Layers => super::layers::show(app, ui),
        RightPanel::Attachments => super::attachments::show(app, ui, cx),
        RightPanel::Fields => super::fields::show(app, ui),
        RightPanel::Search => super::search_ui::show(app, ui),
        RightPanel::Destinations => super::destinations::show(app, ui, cx),
        RightPanel::Articles => super::articles::show(app, ui, cx),
        RightPanel::History => super::history::show(app, ui, cx),
        RightPanel::PanZoom => super::pan_zoom::body(app, ui),
        _ => PanelResult::default(),
    };
    let mut sig_action: Option<crate::sign_ui::PanelAction> = None;
    let mut a11y_action: Option<crate::a11y_ui::PanelAction> = None;
    let mut compare_action: Option<crate::compare_ui::PanelAction> = None;
    let mut file_action: Option<crate::properties_panel::FileAction> = None;
    let mut adopt: Option<crate::edit_text_ui::ImageSelection> = None;
    {
        let Some(doc) = app.session.get(id) else { return };
        let view = &mut app.views[index];
        let prefs = &app.comment_prefs;
        let sig_open = &mut app.sig_open;
        let a11y = &mut app.a11y;
        let tags_state = &mut app.tags_state;
        let units = app.units;
        let compare = &app.compare;
        let comment_allowed = doc.allows_annotation();
        match panel {
            RightPanel::Comments => {
                if let Some(e) = crate::comments_panel::show(ui, doc, view, prefs, comment_allowed, &mut result.nav) {
                    result.edit = Some(e);
                }
            }
            RightPanel::Signatures => {
                sig_action = crate::sign_ui::panel(ui, &doc.signatures, sig_open);
            }
            RightPanel::Accessibility => {
                // Review decisions belong to a saved version, so unsaved changes give no generation.
                a11y_action = crate::a11y_ui::panel(ui, a11y, id, (!doc.dirty).then(|| doc.edit_generation()));
            }
            RightPanel::Tags => {
                let tags = tags_state.tags(doc);
                let content = tags_state.content(doc);
                let (page, edit) = crate::tags_ui::panel(ui, id, &tags, &content, tags_state, doc.allows_modification());
                if let Some(page) = page {
                    result.nav = Some(Nav::Page(page));
                }
                result.edit = edit;
            }
            RightPanel::Compare => compare_action = crate::compare_ui::panel(ui, compare, id),
            RightPanel::Properties => {
                let picked = view.session.objects.single_image().map(|(page, index)| crate::edit_text_ui::ImageSelection::at(page, index));
                let selection = view.session.image_selection.as_ref().or(picked.as_ref());
                let page_turn = selection.and_then(|s| doc.info.pages.get(s.page)).map_or(0, |p| p.rotation % 360);
                let cx = crate::properties_panel::Context {
                    doc,
                    selection,
                    objects: view.session.objects.count(),
                    units,
                    rotation: (view.view.rotation % 360 + page_turn) % 360,
                    key: view.page_input_id().with("properties-panel"),
                    revisions: &view.revisions,
                };
                let out = crate::properties_panel::show(ui, &cx);
                if out.edit.is_some() && view.session.image_selection.is_none() {
                    adopt = picked;
                }
                result.edit = out.edit;
                file_action = out.action;
            }
            _ => {}
        }
    }
    if let Some(selection) = adopt {
        // The edit clears an object selection that is not pending; the single picture stays selected as a picture.
        app.views[index].session.image_selection = Some(selection);
    }
    if let Some(e) = result.edit {
        app.apply_edit(ui.ctx(), e);
    }
    if let Some((name, widget)) = result.field_properties {
        crate::prepare::dialog::open(app, &name, widget, crate::prepare::FieldTab::General);
    }
    match file_action {
        Some(crate::properties_panel::FileAction::Replace(page, i)) => app.replace_page_image_dialog(page, i),
        Some(crate::properties_panel::FileAction::Save(page, i)) => app.save_page_image(page, i),
        None => {}
    }
    if let Some(a) = a11y_action {
        app.a11y_action(&ctx, index, a);
    }
    if let Some(a) = compare_action {
        app.compare_action(ui.ctx(), index, a);
    }
    match sig_action {
        Some(crate::sign_ui::PanelAction::Validate) => app.run_command(&ctx, "sign.validate"),
        Some(crate::sign_ui::PanelAction::Properties(field)) => app.open_signature_properties(Some(field)),
        Some(crate::sign_ui::PanelAction::GoTo(p)) => app.views[index].go_to_page(p),
        Some(crate::sign_ui::PanelAction::Trust(c)) => app.trust_certificate(*c),
        Some(crate::sign_ui::PanelAction::ViewCertificate(chain)) => crate::sign_ui::cert_viewer::open(app, chain),
        Some(crate::sign_ui::PanelAction::ViewSigned { len, revision }) => app.view_signed_version(len, revision),
        Some(crate::sign_ui::PanelAction::Sign(field)) => {
            let page = app.views[index].current();
            app.start_signing(&ctx, page, None, Some(field), None);
        }
        Some(crate::sign_ui::PanelAction::ExportCertificate(c)) => {
            app.export_certificate(&c);
        }
        None => {}
    }
    if let Some((p, i)) = app.views.get_mut(index).and_then(|v| v.session.comments.default_request.take()) {
        app.make_comment_default(p, i);
    }
    if let Some((p, i, open)) = app.views.get_mut(index).and_then(|v| v.session.comments.attachment_request.take()) {
        app.comment_attachment_action(ui.ctx(), id, p, i, open);
    }
    if let Some((p, i)) = app.views.get_mut(index).and_then(|v| v.session.comments.props_request.take()) {
        app.open_comment_props(&ctx, p, i);
    }
    if let Some(text) = app.views.get_mut(index).and_then(|v| v.session.comments.copy_text_request.take()) {
        app.put_text(&text);
    }
    if let Some(notice) = result.notice {
        app.notify_tr(notice);
    }
    if let Some(command) = result.command {
        app.run_command(&ctx, command);
    }
    if let Some(a) = result.bookmark {
        app.bookmark_action(ui.ctx(), a);
    }
    if let Some((ai, open)) = result.attachment {
        app.attachment_action(ui.ctx(), id, ai, open);
    }
    if let Some((layer, visible)) = result.layer
        && app.session.set_layer_visible(id, layer, visible)
    {
        app.views[index].invalidate_content();
    }
    match result.nav {
        Some(Nav::Page(p)) => app.views[index].go_to_page(p),
        Some(Nav::Dest(p, dest)) => match app.session.get(id) {
            Some(doc) => app.views[index].go_to_dest(p, dest, &doc.info),
            None => app.views[index].go_to_page(p),
        },
        Some(Nav::Action(target)) => {
            if let Some(open) = crate::canvas::follow_link(app, index, Some(target)) {
                crate::canvas::open_link(app, &ctx, open);
            }
        }
        Some(Nav::Flash(p, r)) => {
            let v = &mut app.views[index];
            if let Some(doc) = app.session.get(id) {
                v.reveal_rect(p, r, &doc.info);
            } else {
                v.go_to_page(p);
            }
            v.session.flash = Some((p, r, 0.0));
        }
        None => {}
    }
    if let Some(start) = start {
        let visible = ui.is_visible();
        if waiting && app.panel_focus.is_some_and(|(wanted, _)| wanted == panel) {
            app.panel_focus = None;
            app.panel_stop = Some(panel);
            app.panel_stop_tries = 6;
            craft::ui::runtime::focus::request(&ctx, craft::ui::runtime::focus::FocusTarget::Id(start.response.id));
        } else if visible && start.focused {
            app.panel_stop_tries = 0;
        } else if !visible {
            // A hidden sizing pass: the stop holds nothing in it, and says nothing of where the focus is.
        } else if app.panel_stop_tries > 0 {
            // Not on the stop yet: ask again.
            app.panel_stop_tries -= 1;
            craft::ui::runtime::focus::request(&ctx, craft::ui::runtime::focus::FocusTarget::Id(start.response.id));
        } else {
            app.panel_stop = None;
        }
    }
}
