use super::PdfCraftApp;

use craft::ui::runtime::frame::FrameInput;
use craft::ui::shell::embed;

impl PdfCraftApp {
    /// The app's part of [`eframe::App::raw_input_hook`], before egui reads the frame's input:
    /// the runtime hands over what it gathered since the last frame (the commands fired) and takes this frame's root values,
    /// command states and host. eframe calls the hook once per frame, before the first pass, so
    /// a second pass of the same frame runs on what this call set and fires nothing twice.
    pub(super) fn prepare_raw_input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        // The find bar's field takes the first Escape to clear itself, and the runtime drops the event before
        // the bar is drawn. Note it here, ahead of both, so the bar can close in the same press (#9254).
        let escape = raw.events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::Escape, pressed: true, .. }));
        crate::canvas::note_escape(ctx, escape);
        for event in &raw.events {
            match event {
                egui::Event::Key { pressed: true, .. } => self.keyboard_last = true,
                egui::Event::PointerButton { pressed: true, .. } => self.keyboard_last = false,
                _ => {}
            }
        }
        crate::comments::take_text_box_keys(self, ctx, raw);
        raw.events.retain(|event| {
            let egui::Event::Key { key, pressed: true, modifiers, .. } = event else { return true };
            !crate::link_ui::view_key(self, *key, *modifiers) && !crate::side_panels::pan_zoom_key(self, ctx, *key, *modifiers)
        });
        self.return_focus_after_dialogs(ctx);
        // A panel opened by keys takes the focus a couple of passes later, after the palette or menu has given its own back.
        if let Some((panel, passes)) = self.panel_focus {
            self.panel_focus = passes.checked_sub(1).map(|left| (panel, left));
            ctx.request_repaint();
        }
        // The toolkit gives the undecorated window its caption back whenever it changes the window's flags (maximize,
        // restore, ...): take it off again before the frame is laid out.
        #[cfg(target_os = "windows")]
        if let Some(window_frame) = self.window_frame.as_mut() {
            window_frame();
        }
        // Preferences and the control channel only change `title_bar_choice`; the window follows on the
        // next frame. Asking the policy again when nothing changed would re-read the platform each frame.
        if self.applied_title_bar != Some(self.title_bar_choice) {
            self.applied_title_bar = Some(self.title_bar_choice);
            self.set_title_bar_choice(ctx, self.title_bar_choice);
        }
        self.control_before_input(ctx);
        let typing_refused = std::mem::take(&mut self.typing_refused);
        embed::before_input(ctx, |output| {
            for fired in &output.fired {
                // A key pressed with typing the field refused (⌘S right after Enter) goes with the refusal.
                if typing_refused && fired.source == craft::ui::runtime::commands::FireSource::Key {
                    continue;
                }
                self.run_fired(ctx, fired);
            }
            for declined in &output.declined {
                self.run_declined(declined);
            }
            self.sync_host_locale();
            let commands = crate::commands::catalog::command_input(self, ctx);
            FrameInput::new(self.root_env(ctx)).commands(commands).host(self.host.clone())
        });
        self.last_frame_active = self.active_ids().map(|(_, id)| id);
    }

    /// Keeps what had the focus while no dialog is open, and puts the focus back there after the last one closes when
    /// nothing else took it: what opened it is off while the dialog is up, so the framework forgets it.
    fn return_focus_after_dialogs(&mut self, ctx: &egui::Context) {
        if self.modal_open() {
            self.dialog_return = Some(2);
            return;
        }
        // The command palette's own field is gone once a command it ran has opened a dialog.
        if self.palette_open {
            return;
        }
        let focused = ctx.memory(|memory| memory.focused());
        match self.dialog_return {
            // Kept over passes with no focus, such as the one between the palette closing and its dialog opening.
            None => self.focus_before_dialog = focused.or(self.focus_before_dialog),
            Some(0) => {
                self.dialog_return = None;
                if focused.is_none()
                    && let Some(id) = self.focus_before_dialog
                {
                    craft::ui::runtime::focus::request(ctx, craft::ui::runtime::focus::FocusTarget::Id(id));
                }
            }
            Some(passes) => {
                self.dialog_return = Some(passes - 1);
                ctx.request_repaint();
            }
        }
    }

    fn sync_host_locale(&mut self) {
        let Some(catalogs) = self.host.i18n() else { return };
        let language = crate::i18n::Lang::from_pref(&self.language);
        let date_language = self.session.date_language().unwrap_or(language.code());
        if self.host_date_language.as_deref() != Some(date_language) {
            catalogs.set_dates(craft_i18n::DateFormat::new(&craft_i18n::Region::from_tag(date_language)));
            self.host_date_language = Some(date_language.to_string());
        }
        let lang = catalogs.from_code(language.code()).unwrap_or(craft_i18n::Lang::EN);
        if self.host.lang() != lang {
            self.host = std::sync::Arc::new(self.host.with_lang(lang));
        }
    }
}
