use super::settings::{self, PdfCraftSettings};
use super::{PdfCraftApp, RedactPrefs, Session, actions_ui, canvas, combine_ui, fill_sign, i18n, print_paper, print_ui, stamps_ui, ui_scale};
use craft::theme::ModeChoice;
use craft::window::policy::TitleBarPref;
use pdfcraft_engine::print::names as print_names;

/// [`PdfCraftApp::date_text`] for callers that already borrow other parts of the app.
pub(crate) fn date_text(session: &Session, fmt: Option<&str>) -> Result<String, String> {
    let lang = session.date_language().unwrap_or(i18n::current().code());
    session.today_text(fmt, Some(lang))
}

/// Today in Preferences ▸ Date format for stamping into a PDF; refused when it has characters
/// Fill & Sign can't write yet (see [`pdfcraft_engine::dates::unwritable`]).
pub(crate) fn date_text_for_pdf(session: &Session) -> Result<String, String> {
    let lang = session.date_language().unwrap_or(i18n::current().code());
    session.today_text_for_pdf(None, Some(lang))
}

/// The longest author name kept (Preferences ▸ Identity, restored settings).
pub(crate) const MAX_AUTHOR_CHARS: usize = 200;

/// The saved text of a JSON-text setting, parsed; `None` when absent or not JSON.
fn parsed(text: &Option<String>) -> Option<serde_json::Value> {
    text.as_deref().and_then(|t| serde_json::from_str(t).ok())
}

/// `value` as the JSON text a setting keeps; `None` when it cannot be written.
fn json_text(value: &impl serde::Serialize) -> Option<String> {
    serde_json::to_string(value).ok()
}

/// The name a unit-variant value serialises as (a side, a sort order); `None` for any other shape.
fn name_of(value: &impl serde::Serialize) -> Option<String> {
    serde_json::to_value(value).ok()?.as_str().map(str::to_string)
}

/// The value a saved name stands for; `None` for a name that is not one of its variants.
fn from_name<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(name.to_string())).ok()
}

impl PdfCraftApp {
    /// The author new comments, stamps, measurements and redaction marks carry: the login name
    /// when Preferences ▸ Identity asks for it and one is set (the same session state the
    /// `identity` tool writes), else the name.
    pub(crate) fn comment_author(&self) -> String {
        let id = self.session.identity();
        if id.author_from_login_name && !id.login_name.is_empty() { id.login_name.clone() } else { self.comment_prefs.author.clone() }
    }

    pub(crate) fn set_selection_footer_percent(&mut self, percent: u8) {
        self.selection_footer_percent = percent.min(100);
        for view in &mut self.views {
            view.session.selection_footer_percent = self.selection_footer_percent;
        }
    }

    /// The canvas's navigation choices: the scroll speed, the middle-button direction and whether zooms and wheel
    /// notches ease. The rest keep the framework's defaults.
    pub(crate) fn navigation_options(&self) -> craft::ui::canvas::NavigationOptions {
        let mut options = craft::ui::canvas::NavigationOptions::default();
        options.wheel_line = self.scroll_speed.wheel_line();
        options.key_line = self.scroll_speed.key_line();
        options.invert_middle = self.invert_middle_drag;
        // PdfCraft's Hand stops at release; it does not coast after a drag.
        options.flick_panning = false;
        // Linux latches a middle-click auto-scroll; the other platforms drag the view.
        if cfg!(target_os = "linux") {
            options.middle_button = craft::behavior::MiddleButton::AutoScroll;
        }
        // Production's autoscroll: the speed grows with the pointer's whole distance from the mark, a release inside a
        // short hold keeps it running, and it ends when the page view loses the keys.
        options.middle_autoscroll = craft::ui::canvas::MiddleAutoscrollFeel::Reader;
        let eased = !self.animation_effects.reduced(None);
        options.animated_zoom = eased;
        options.eased_wheel = eased;
        // A ⌘/Ctrl-wheel notch zooms over about a quarter of a second, as production's egui wheel did, whatever the
        // animation setting.
        options.eased_wheel_zoom = true;
        options
    }

    /// Sets the user's interface theme preference (Light, Dark, or System); the next frame's
    /// [`Self::root_env`] carries it.
    pub fn set_theme_preference(&mut self, preference: ModeChoice) {
        self.theme_preference = preference;
    }

    /// Sets Preferences ▸ Animation effects; the next frame's [`Self::root_env`] carries it and
    /// the next [`Self::save_settings`] keeps it.
    pub fn set_motion(&mut self, motion: craft::theme::MotionChoice) {
        self.animation_effects = motion;
    }

    /// The suite as Preferences ▸ Appearance shows it: the app's own mode and motion over the
    /// in-memory suite's themes.
    pub(crate) fn suite_view(&self) -> craft::theme_store::SuiteView {
        let mut view = self.suite.view();
        view.shown.mode = Some(self.theme_preference);
        view.shown.theme_light = Some(self.theme_light.clone());
        view.shown.theme_dark = Some(self.theme_dark.clone());
        view.shown.motion = Some(self.animation_effects);
        view
    }

    /// Applies what the Appearance page changed to the app's own settings.
    pub(crate) fn apply_selection(&mut self, change: craft::theme_store::SelectionChange) {
        if let Some(mode) = change.mode {
            self.set_theme_preference(mode);
        }
        if let Some(theme) = change.theme_light {
            self.theme_light = theme;
        }
        if let Some(theme) = change.theme_dark {
            self.theme_dark = theme;
        }
        if let Some(motion) = change.motion {
            self.set_motion(motion);
        }
    }

    /// Preferences > Forms > Remove all remembered entries (`prefs.forms.forget_entries`): forgets what Auto-Complete
    /// remembered and writes the settings at once, so a crash cannot leave the entries on disk.
    pub(crate) fn forget_form_entries(&mut self) {
        self.session.clear_form_entries();
        self.save_settings();
        self.notify_fmt("Remembered entries removed", &[]);
    }

    /// Preferences > Comment > Reset comment tool colours and sizes (`prefs.comment.reset_defaults`).
    pub(crate) fn reset_comment_defaults(&mut self) {
        self.comment_prefs.reset_defaults();
        self.save_settings();
        self.notify_fmt("Comment tool defaults reset", &[]);
    }

    /// Hands the preferences to the settings store and writes them if they changed. A write that
    /// fails is logged: the preferences stay in the app and the next save tries again.
    pub(crate) fn save_settings(&mut self) {
        let snapshot = self.settings_snapshot();
        if let Some(store) = self.settings.as_mut() {
            store.set(snapshot);
            if let Err(e) = store.flush() {
                log::warn!("the preferences could not be written: {e}");
            }
        }
    }

    /// The app-wide reading-colours preference: sets it and applies it to every open document,
    /// not just the active one (Preferences ▸ Reading colours, Acrobat's Replace Document
    /// Colors). A document the change actually touches re-renders.
    pub fn set_reading_colors(&mut self, colors: pdfcraft_render::ReadingColors) {
        self.reading_colors = colors;
        for i in 0..self.views.len() {
            // Idempotent per document: the engine says whether anything changed.
            if self.session.set_reading_colors(self.views[i].id, colors) {
                self.views[i].invalidate_content();
            }
        }
    }

    /// Today in `fmt` (or Preferences ▸ Date format), with month and weekday names in the date
    /// language, or the interface language when it follows that.
    pub fn date_text(&self, fmt: Option<&str>) -> Result<String, String> {
        date_text(&self.session, fmt)
    }

    /// The user's persistent state as the typed settings the store writes. Local only.
    pub fn settings_snapshot(&self) -> PdfCraftSettings {
        let trusted: Vec<String> = self.session.trusted_certificates().iter().map(pdfcraft_engine::sign::x509::to_pem).collect();
        let d = &self.print_draft;
        let size = d.paper_size();
        let layout = settings::Layout {
            reopen_last_session: Some(self.reopen_last_session),
            restore_last_view: Some(self.restore_last_view),
            last_views: json_text(&self.last_views_to_save()),
            system_title_bar: Some(self.title_bar_choice == TitleBarPref::System),
            reload_changed_files: Some(self.reload_changed_files),
            autosave_minutes: Some(self.autosave_minutes),
            update_check_at_start: Some(self.update_check_at_start),
            last_update_prompt_day: self.last_update_prompt_day,
            show_secured_notice: Some(self.show_secured_notice),
            show_signature_badges: Some(self.show_signature_badges),
            text_links: Some(self.text_links),
            caret_on_open: Some(self.caret_on_open),
            tabs_follow_structure: Some(self.session.tabs_follow_structure()),
            selection_footer_percent: Some(self.selection_footer_percent),
            pinned_folders: json_text(&self.pinned.folders),
            pinned_folders_collapsed: json_text(&self.pinned.collapsed),
            pinned_tools: Some(self.pinned_tools.clone()),
            theme: Some(self.theme_preference),
            theme_light: Some(self.theme_light.as_str().to_string()),
            theme_dark: Some(self.theme_dark.as_str().to_string()),
            scroll_speed: Some(self.scroll_speed),
            invert_middle_drag: Some(self.invert_middle_drag),
            single_key_accelerators: Some(self.single_key_accelerators),
            animation_effects: Some(self.animation_effects),
            default_mode: Some(self.default_mode),
            default_layout: Some(canvas::display_token(self.view_defaults.display, self.view_defaults.continuous).to_string()),
            combine_columns: Some(self.combine_columns.clone()),
            combine_view: Some(self.combine_view.as_str().to_string()),
            combine_zoom: Some(self.combine_zoom),
            organize_zoom: Some(self.organize_zoom),
        };
        let print = settings::Print {
            print_custom_papers: json_text(&d.custom_papers),
            // Canonical names survive changes to the order of PAPERS and do not depend on UI
            // language; a custom paper is stored by the name it was given.
            print_paper: (d.paper < d.paper_count()).then(|| d.paper_name().to_string()),
            print_paper_size: Some([size.0, size.1]),
            print_paper_overridden: Some(d.paper_overridden),
            print_printers: json_text(&crate::print_ui::setups_to_json(&d.setups)),
            duplex: Some(print_names::duplex(d.own_duplex()).to_string()),
            grayscale: Some(d.grayscale),
            collate: Some(d.collate),
            custom_scale: Some(d.custom_scale),
            size: Some(print_names::size_mode(d.own_size()).to_string()),
            comments_forms: Some(print_names::content(d.content).to_string()),
            binding: Some(print_names::binding(d.binding).to_string()),
            as_image: Some(d.as_image),
            black_only: Some(d.black_only),
            dpi: Some(d.dpi),
        };
        let grid = self.session.grid_preference();
        let behavior = settings::Behavior {
            default_page_gaps: Some(self.view_defaults.page_gaps),
            full_screen_fill: Some(self.full_screen_fill),
            full_screen_advance: Some(self.full_screen_advance),
            full_screen_background: Some(self.full_screen_background.id().to_string()),
            find_match_case: Some(self.find_choices.match_case),
            find_whole_words: Some(self.find_choices.whole_word),
            find_include_comments: Some(self.find_choices.include_comments),
            find_include_bookmarks: Some(self.find_choices.include_bookmarks),
            split_template: Some(self.split_template.clone()),
            white_margins_padding: Some(self.white_margins_draft.padding),
            full_screen_escape_exits: Some(self.full_screen_escape_exits),
            units: Some(self.units),
            grid_spacing: grid.map(|g| g.spacing),
            grid_subdivisions: grid.map(|g| g.subdivisions),
            grid_offset_x: grid.map(|g| g.offset_x),
            grid_offset_y: grid.map(|g| g.offset_y),
            grid_unit: Some(self.grid_unit),
            blank_paper: Some(self.blank_paper.token().to_string()),
            show_page_boxes: Some(self.show_page_boxes),
            always_default_view: Some(self.always_default_view),
            show_form_field_reminder: Some(self.show_form_field_reminder),
            highlight_fields: Some(self.highlight_fields),
            identity_email: Some(self.identity_email.clone()),
            login_name: Some(self.session.identity().login_name.clone()),
            author_from_login_name: Some(self.session.identity().author_from_login_name),
            form_tooltips: Some(self.form_tooltips),
            form_autocomplete: Some(self.session.form_autocomplete()),
            form_entries: self.remember_entries_on_disk.then(|| json_text(&self.session.form_entries().entries())).flatten(),
            field_highlight_color: self.field_highlight_color,
            required_field_color: self.required_field_color,
            comments_panel_closed: Some(self.comments_panel_closed),
            right_panel_closed: Some(self.right_panel_closed),
            ocr: json_text(&self.ocr_draft.to_pref()),
            export_images: json_text(&self.export_draft.to_pref()),
            reduce_quality: Some(self.reduce_quality.name().to_string()),
            default_zoom: Some(self.view_defaults.zoom_name().to_string()),
            language: Some(self.language.clone()),
            flatten_fill_sign: Some(self.flatten_fill_sign_on_save),
            ask_to_lock_signatures: Some(self.ask_to_lock_signatures),
            fill_text_size: Some(self.fill_text_size),
            fill_text_color: Some(self.fill_text_color),
            show_page_edge_shadows: Some(self.show_page_edge_shadows),
            show_rulers: Some(self.show_rulers),
            fill_text_border: Some(self.fill_text_default.width),
            fill_text_border_shape: Some(self.fill_text_default.shape.name().to_string()),
            // Absent is "the text's colour": TOML has no null.
            fill_text_border_color: self.fill_text_default.color,
            redact_prefs: json_text(&self.redact_defaults.to_json()),
            compare_ignore_case: Some(self.compare_ignore_case),
            compare_ignore_punctuation: Some(self.compare_ignore_punctuation),
            compare_recognize_scans: Some(self.compare_recognize_scans),
            // A default threshold is left out, so it does not overwrite a choice made since.
            readiness_ink_limit: self.readiness_options.ink_limit,
            readiness_min_bleed_mm: self.readiness_options.min_bleed_mm,
            readiness_min_ppi: self.readiness_options.min_ppi,
        };
        let view = settings::View {
            reading_colors: Some(self.reading_colors),
            ui_scale: self.ui_scale.map(f64::from),
            date_format: Some(self.session.date_format().to_string()),
            date_language: self.session.date_language().map(str::to_string),
            author: Some(self.comment_prefs.author.clone()),
            hide_empty_highlight_hover: Some(self.comment_prefs.hide_empty_highlight_hover),
            connector_lines: Some(self.comment_prefs.connector_lines),
            popup_text_size: Some(self.comment_prefs.popup_text.name().to_string()),
            comment_tool_pinned: Some(self.comment_prefs.pinned),
        };
        let styles: Vec<serde_json::Value> = self
            .comment_prefs
            .styles()
            .map(|(t, s)| {
                serde_json::json!({
                    "tool": t.command(),
                    "color": s.color,
                    "opacity": s.opacity,
                    "fill_opacity": s.fill_opacity,
                    "text_opacity": s.text_opacity,
                    "width": s.width,
                    "fill": s.fill,
                    "border_color": s.border_color,
                    "border_shape": s.border_shape.name(),
                })
            })
            .collect();
        let font_sizes: Vec<serde_json::Value> =
            self.comment_prefs.font_sizes().map(|(t, size)| serde_json::json!({ "tool": t.command(), "font_size": size })).collect();
        let comment = settings::Comment { comment_styles: json_text(&styles), comment_font_sizes: json_text(&font_sizes) };
        let signature = settings::Signature {
            pad_coordinates: Some(true),
            signatures: Some({
                let mut slots = craft::review::ui::signature::SignatureSettings::default();
                slots.signature = self.signature.clone();
                slots.initials = self.initials.clone();
                slots
            }),
            sign_graphic: Some(self.sign_graphic.clone()),
            // Always written, so that a removed background stays removed.
            sign_background: Some(self.sign_background.iter().cloned().collect()),
            // macOS Keychain and Windows store identities are read from their OS key stores each time.
            digital_ids: Some(
                self.digital_ids.iter().filter(|e| !e.path.starts_with("keychain:") && !e.path.starts_with("windows:")).cloned().collect(),
            ),
            trusted: Some(trusted),
            custom_stamps: json_text(&stamps_ui::encode(&self.custom_stamps)),
            security_policies: json_text(&serde_json::Value::Array(self.security_policies.iter().map(|p| p.to_json()).collect())),
            sign_presets: json_text(&self.sign_presets),
            actions: json_text(&actions_ui::encode(&self.custom_actions)),
            javascript: Some(self.session.javascript()),
        };
        // PLAN: assumed app fields `dock`, `rail_side`, `recent_view`, `recent_sort` (chrome-w13, chrome-w16)
        let dock =
            settings::Dock { dock: json_text(&*self.dock), rail_side: name_of(&self.rail_side), rail_controls_top: Some(self.rail_controls_top) };
        let recent = settings::Recent {
            recent: json_text(&self.recent.iter().take(self.recent_limit).collect::<Vec<_>>()),
            recent_limit: u32::try_from(self.recent_limit).ok(),
            recent_view: name_of(&self.recent_view),
            recent_sort: name_of(&self.recent_sort),
        };
        let hotbar = settings::Hotbar { tools: Some(self.hotbar.tools.clone()) };
        // Kept only while the preference is on.
        let session = settings::Session { last_session: self.reopen_last_session.then(|| json_text(&self.session_to_save())).flatten() };
        PdfCraftSettings { layout, print, behavior, view, comment, signature, dock, recent, hotbar, session }
    }

    /// Hands the app the settings store it saves the preferences to from now on (the launch opens it).
    pub fn attach_settings(&mut self, store: settings::Store) {
        self.settings = Some(store);
    }

    /// Applies settings the store or an import produced. A value that is absent keeps what the app
    /// has; a value out of range is clamped or refused as the dialogs would.
    pub fn apply_settings(&mut self, s: &PdfCraftSettings) {
        self.apply_hotbar(&s.hotbar);
        self.apply_dock(&s.dock);
        self.apply_recent(&s.recent);
        self.apply_layout(&s.layout);
        self.apply_behavior(&s.behavior);
        self.apply_print(&s.print);
        self.apply_view(&s.view);
        self.apply_comment(&s.comment);
        self.apply_signature(&s.signature);
        self.apply_session(&s.session);
    }

    fn apply_hotbar(&mut self, s: &settings::Hotbar) {
        if let Some(tools) = &s.tools {
            self.hotbar.tools = tools.clone();
        }
    }

    fn apply_dock(&mut self, s: &settings::Dock) {
        if let Some(side) = s.rail_side.as_deref().and_then(from_name) {
            self.rail_side = side;
        }
        if let Some(mut workspace) = parsed(&s.dock).and_then(|v| serde_json::from_value(v).ok()) {
            crate::panels::side_panels::fit_saved(&mut workspace, self.rail_side);
            std::sync::Arc::make_mut(&mut self.dock).replace(workspace);
        }
        if let Some(workspace) = parsed(&s.dock).and_then(|v| serde_json::from_value(v).ok()) {
            let dock = std::sync::Arc::make_mut(&mut self.dock);
            dock.replace(workspace);
            crate::side_panels::fit_restored(dock, self.rail_side);
            self.toolbar_restored = true;
        }
        if let Some(top) = s.rail_controls_top {
            self.rail_controls_top = top;
        }
    }

    /// The recent files, how Home lists them and how many are kept.
    fn apply_recent(&mut self, s: &settings::Recent) {
        if let Some(entries) = parsed(&s.recent).as_ref().and_then(serde_json::Value::as_array) {
            let files: Vec<crate::RecentFile> = entries.iter().filter_map(|e| serde_json::from_value(e.clone()).ok()).collect();
            // Entries whose files are gone leave once the window is up: asking here could block
            // startup on a mount that has stopped answering (#5682).
            self.recent_check.restored(files.iter().map(|f| f.path.clone()).collect());
            self.recent = files;
        }
        // Nonsense keeps the limit it had; settings from before the limit have none.
        if let Some(limit) = s.recent_limit {
            self.recent_limit = usize::try_from(limit).map_or(crate::RECENT_FILES_MAX, |n| n.min(crate::RECENT_FILES_MAX));
        }
        self.recent.truncate(self.recent_limit);
        if let Some(view) = s.recent_view.as_deref().and_then(from_name) {
            self.recent_view = view;
        }
        if let Some(sort) = s.recent_sort.as_deref().and_then(from_name) {
            self.recent_sort = sort;
        }
    }

    /// The Last-session choice, window chrome, theme and the grids' zoom.
    fn apply_layout(&mut self, s: &settings::Layout) {
        if let Some(columns) = &s.combine_columns {
            self.combine_columns = columns.clone();
        }
        if let Some(view) = s.combine_view.as_deref().and_then(combine_ui::CombineView::parse) {
            self.combine_view = view;
        }
        if let Some(zoom) = s.combine_zoom {
            self.set_combine_zoom(zoom);
        }
        // Clamped like any grid zoom; nonsense keeps the usual size.
        if let Some(zoom) = s.organize_zoom.filter(|z| z.is_finite()) {
            let range = craft::pages::ui::ORGANIZE_ZOOM.range();
            self.organize_zoom = zoom.clamp(*range.start(), *range.end());
        }
        if let Some(on) = s.reopen_last_session {
            self.reopen_last_session = on;
        }
        if let Some(on) = s.restore_last_view {
            self.restore_last_view = on;
        }
        self.restore_last_views(&parsed(&s.last_views).unwrap_or(serde_json::Value::Null));
        if let Some(on) = s.system_title_bar {
            // The window follows in the next frame (`prepare_raw_input`).
            self.title_bar_choice = if on { TitleBarPref::System } else { TitleBarPref::Integrated };
        }
        if let Some(on) = s.reload_changed_files {
            self.reload_changed_files = on;
        }
        if let Some(minutes) = s.autosave_minutes {
            self.set_autosave_minutes(minutes);
        }
        self.last_update_prompt_day = s.last_update_prompt_day;
        if let Some(on) = s.update_check_at_start {
            self.update_check_at_start = on;
        }
        if let Some(on) = s.show_secured_notice {
            self.show_secured_notice = on;
        }
        if let Some(on) = s.show_signature_badges {
            self.show_signature_badges = on;
        }
        if let Some(percent) = s.selection_footer_percent {
            self.set_selection_footer_percent(percent);
        }
        if let Some(on) = s.text_links {
            self.text_links = on;
        }
        if let Some(on) = s.caret_on_open {
            self.caret_on_open = on;
        }
        if let Some(on) = s.tabs_follow_structure {
            self.session.set_tabs_follow_structure(on);
        }
        self.pinned.restore(&parsed(&s.pinned_folders).unwrap_or(serde_json::Value::Null));
        self.pinned.restore_collapsed(&parsed(&s.pinned_folders_collapsed).unwrap_or(serde_json::Value::Null));
        if let Some(items) = &s.pinned_tools {
            let mut tools: Vec<String> = Vec::new();
            for id in items {
                if pdfcraft_engine::catalog::group(id).is_some() && !tools.iter().any(|t| t == id) {
                    tools.push(id.clone());
                }
            }
            self.pinned_tools = tools;
        }
        if let Some(preference) = s.theme {
            self.set_theme_preference(preference);
        }
        if let Some(theme) = s.theme_light.as_deref().and_then(|id| theme_from_id(id, false)) {
            self.theme_light = theme;
        }
        if let Some(theme) = s.theme_dark.as_deref().and_then(|id| theme_from_id(id, true)) {
            self.theme_dark = theme;
        }
        if let Some(speed) = s.scroll_speed {
            self.scroll_speed = speed;
        }
        if let Some(invert) = s.invert_middle_drag {
            self.invert_middle_drag = invert;
        }
        if let Some(on) = s.single_key_accelerators {
            self.single_key_accelerators = on;
        }
        if let Some(effects) = s.animation_effects {
            self.animation_effects = effects;
        }
        if let Some(mode) = s.default_mode {
            self.default_mode = mode;
        }
        if let Some((layout, continuous)) = s.default_layout.as_deref().and_then(canvas::parse_display_token) {
            (self.view_defaults.display, self.view_defaults.continuous) = (layout, continuous);
        }
    }

    /// The windows to reopen. Absent clears them, as the choice is saved only while reopening is on.
    fn apply_session(&mut self, s: &settings::Session) {
        let value = parsed(&s.last_session).unwrap_or(serde_json::Value::Null);
        self.last_session = craft::platform::session::Session::from_json(&value);
    }

    /// The Print dialog's papers, each printer's setup and the choices it keeps (#2001).
    fn apply_print(&mut self, p: &settings::Print) {
        // The Print dialog's own paper sizes; settings are untrusted, so each custom paper is
        // checked as if it were typed.
        if let Some(papers) = parsed(&p.print_custom_papers) {
            self.print_draft.custom_papers = print_paper::read_custom(&papers);
        }
        // After the custom papers, so a custom paper chosen last time is found by its name.
        if let Some(name) = p.print_paper.as_deref() {
            let saved_size =
                p.print_paper_size.and_then(|[w, h]| if w >= 72.0 && h >= 72.0 && w.is_finite() && h.is_finite() { Some((w, h)) } else { None });
            let size_ok = |s: &(f64, f64)| match saved_size {
                Some(sz) => (s.0 - sz.0).abs() <= 1.0 && (s.1 - sz.1).abs() <= 1.0,
                None => true,
            };
            let matched_pos = self
                .print_draft
                .papers
                .iter()
                .position(|(n, s)| n == name && size_ok(s))
                .or_else(|| pdfcraft_engine::print::PAPERS.iter().position(|(canonical, s)| *canonical == name && size_ok(s)))
                .or_else(|| self.print_draft.paper_index(name));
            let overridden = p.print_paper_overridden.unwrap_or(false);
            if let Some(paper) = matched_pos {
                self.print_draft.paper = paper;
                self.print_draft.paper_overridden = overridden;
            } else if let Some(size) = saved_size {
                self.print_draft.papers.push((name.to_string(), size));
                self.print_draft.paper = self.print_draft.papers.len() - 1;
                self.print_draft.paper_overridden = overridden;
            }
        }
        if let Some(setups) = parsed(&p.print_printers).and_then(|v| crate::print_ui::setups_from_json(&v)) {
            self.print_draft.setups = setups;
        }
        // The Print dialog's remembered choices (#2001). Settings are untrusted: an unknown name
        // or a scale outside the dialog's range keeps the default. The scale is applied before the
        // size mode, which carries it.
        let draft = &mut self.print_draft;
        if let Some(duplex) = p.duplex.as_deref().and_then(print_names::parse_duplex) {
            draft.duplex = duplex;
            draft.chose_duplex();
        }
        if let Some(on) = p.grayscale {
            draft.grayscale = on;
        }
        if let Some(on) = p.collate {
            draft.collate = on;
        }
        if let Some(scale) = p.custom_scale.filter(|s| print_ui::CUSTOM_SCALE.contains(s)) {
            draft.custom_scale = scale;
        }
        if let Some(size) = p.size.as_deref().and_then(|name| print_names::parse_size_mode(name, draft.custom_scale)) {
            draft.size = size;
            draft.chose_size();
        }
        if let Some(content) = p.comments_forms.as_deref().and_then(print_names::parse_content) {
            draft.content = content;
        }
        // A booklet's binding side, as Acrobat keeps it (#2707).
        if let Some(binding) = p.binding.as_deref().and_then(print_names::parse_binding) {
            draft.binding = binding;
        }
        // Print as image and its resolution (#6392), so a printer that needs pictures keeps getting
        // them; a resolution the dialog doesn't offer keeps the default.
        if let Some(on) = p.as_image {
            draft.as_image = on;
        }
        if let Some(on) = p.black_only {
            draft.black_only = on;
        }
        if let Some(dpi) = p.dpi.filter(|d| print_ui::IMAGE_DPI.contains(d)) {
            draft.dpi = dpi;
        }
    }

    /// The page grid and the unit its Preferences page shows it in.
    fn apply_grid(&mut self, b: &settings::Behavior) {
        if let Some(unit) = b.grid_unit {
            self.grid_unit = unit;
        }
        // Settings are untrusted: a grid the engine refuses is dropped and the default stays.
        if let Some(spacing) = b.grid_spacing {
            let grid = pdfcraft_engine::guides::Grid {
                spacing,
                subdivisions: b.grid_subdivisions.unwrap_or(1),
                offset_x: b.grid_offset_x.unwrap_or(0.0),
                offset_y: b.grid_offset_y.unwrap_or(0.0),
            };
            if self.session.set_grid_preference(Some(grid)).is_err() {
                log::warn!("ignoring a saved grid the engine refuses");
            }
        }
    }

    /// The login name and whether new comments are authored with it; a key that is missing keeps what is set.
    fn apply_login_name(&mut self, b: &settings::Behavior) {
        if b.login_name.is_some() || b.author_from_login_name.is_some() {
            let now = self.session.identity().clone();
            let login = b.login_name.as_deref().map_or(now.login_name.as_str(), str::trim);
            let login: String = login.chars().take(MAX_AUTHOR_CHARS).collect();
            self.session.set_login_name(&login, b.author_from_login_name.unwrap_or(now.author_from_login_name));
        }
    }

    fn apply_full_screen(&mut self, b: &settings::Behavior) {
        self.full_screen_fill = b.full_screen_fill.unwrap_or(self.full_screen_fill);
        self.full_screen_advance = b.full_screen_advance.map_or(self.full_screen_advance, |s| s.min(crate::FULL_SCREEN_ADVANCE_MAX));
        // Settings are untrusted: a name that is none of the colours keeps the current one.
        self.full_screen_background =
            b.full_screen_background.as_deref().and_then(crate::FullScreenBackground::from_id).unwrap_or(self.full_screen_background);
        self.full_screen_escape_exits = b.full_screen_escape_exits.unwrap_or(self.full_screen_escape_exits);
    }

    fn apply_find_choices(&mut self, b: &settings::Behavior) {
        let find = &mut self.find_choices;
        find.match_case = b.find_match_case.unwrap_or(find.match_case);
        find.whole_word = b.find_whole_words.unwrap_or(find.whole_word);
        find.include_comments = b.find_include_comments.unwrap_or(find.include_comments);
        find.include_bookmarks = b.find_include_bookmarks.unwrap_or(find.include_bookmarks);
    }

    /// What Split and Remove white margins were last run with; a value neither dialog would take is left out.
    fn apply_page_tool_choices(&mut self, b: &settings::Behavior) {
        if let Some(template) = b.split_template.as_deref()
            && (template.trim().is_empty() || pdfcraft_engine::split_name::Template::parse(template).is_ok())
        {
            self.split_template = template.to_string();
        }
        if let Some(padding) = b.white_margins_padding.filter(|p| (0.0..=pdfcraft_engine::white_margins::MAX_PADDING).contains(p)) {
            self.white_margins_draft.padding = padding;
        }
    }

    /// Switches for reopening, window chrome and file watching.
    #[allow(clippy::cognitive_complexity)]
    fn apply_behavior(&mut self, b: &settings::Behavior) {
        if let Some(quality) = &b.reduce_quality {
            self.reduce_quality = pdfcraft_engine::optimize::ReduceQuality::from_name(quality).unwrap_or_default();
        }
        if let Some(show) = b.default_page_gaps {
            self.view_defaults.page_gaps = show;
        }
        self.apply_full_screen(b);
        self.apply_find_choices(b);
        self.apply_page_tool_choices(b);
        if let Some(units) = b.units {
            self.units = units;
        }
        self.apply_grid(b);
        // Settings are untrusted: a name that is neither paper keeps the current one.
        if let Some(paper) = b.blank_paper.as_deref().and_then(crate::paper::Paper::from_token) {
            self.blank_paper = paper;
        }
        if let Some(on) = b.show_page_boxes {
            self.show_page_boxes = on;
        }
        if let Some(on) = b.always_default_view {
            self.always_default_view = on;
        }
        if let Some(show) = b.show_form_field_reminder {
            self.show_form_field_reminder = show;
        }
        if let Some(on) = b.highlight_fields {
            self.highlight_fields = on;
        }
        // Settings are untrusted: the email is trimmed and cut like the name.
        if let Some(email) = b.identity_email.as_deref() {
            self.identity_email = email.trim().chars().take(MAX_AUTHOR_CHARS).collect();
        }
        self.apply_login_name(b);
        if let Some(on) = b.form_tooltips {
            self.form_tooltips = on;
        }
        if let Some(on) = b.form_autocomplete {
            self.session.set_form_autocomplete(on);
        }
        // Not an array, or not text in it: nothing remembered, never an error (see `FormEntries::restored`).
        if self.remember_entries_on_disk
            && let Some(list) = parsed(&b.form_entries).as_ref().and_then(serde_json::Value::as_array)
        {
            self.session.set_form_entries(pdfcraft_engine::form_entries::FormEntries::restored(list.iter().filter_map(serde_json::Value::as_str)));
        }
        if let Some(colour) = b.field_highlight_color {
            self.field_highlight_color = Some(colour);
        }
        // A missing or mistyped colour keeps the current one.
        if let Some(colour) = b.required_field_color {
            self.required_field_color = Some(colour);
        }
        if let Some(closed) = b.comments_panel_closed {
            self.comments_panel_closed = closed;
        }
        if let Some(closed) = b.right_panel_closed {
            self.right_panel_closed = closed;
        }
        // Scan & OCR choices (language, engine, strategy, output mode, preprocessing and skip
        // flags); unknown or malformed values keep the defaults.
        self.ocr_draft.apply_pref(&parsed(&b.ocr).unwrap_or(serde_json::Value::Null));
        self.export_draft.apply_pref(&parsed(&b.export_images).unwrap_or(serde_json::Value::Null));
        if let Some(defaults) = b.default_zoom.as_deref().and_then(|zoom| self.view_defaults.with_zoom(zoom)) {
            self.view_defaults = defaults;
        }
        if let Some(language) = b.language.as_deref().and_then(i18n::normalize_pref) {
            self.language = language.to_string();
        }
        if let Some(on) = b.flatten_fill_sign {
            self.flatten_fill_sign_on_save = on;
        }
        if let Some(on) = b.ask_to_lock_signatures {
            self.ask_to_lock_signatures = on;
        }
        if let Some(size) = b.fill_text_size.and_then(fill_sign::valid_text_size) {
            self.fill_text_size = size;
        }
        if let Some(color) = b.fill_text_color.and_then(fill_sign::valid_text_color) {
            self.fill_text_color = color;
        }
        if let Some(show) = b.show_page_edge_shadows {
            self.show_page_edge_shadows = show;
        }
        if let Some(show) = b.show_rulers {
            self.show_rulers = show;
        }
        if let Some(width) = b.fill_text_border.and_then(fill_sign::valid_text_border) {
            self.fill_text_default.width = width;
        }
        if let Some(shape) = b.fill_text_border_shape.as_deref().and_then(pdfcraft_engine::BorderShape::parse) {
            self.fill_text_default.shape = shape;
        }
        // Absent is a saved "the text's colour".
        self.fill_text_default.color = b.fill_text_border_color.map(|c| c.map(|x| x.clamp(0.0, 1.0)));
        // Fill & Sign text starts from the saved border.
        self.fill_text_border = self.fill_text_default.width;
        self.fill_text_border_color = self.fill_text_default.color;
        self.fill_text_border_shape = self.fill_text_default.shape;
        // The Compare dialog's Ignore checkboxes; each one is read alone, so a missing value keeps
        // the current choice.
        if let Some(on) = b.compare_ignore_case {
            self.compare_ignore_case = on;
        }
        if let Some(on) = b.compare_recognize_scans {
            self.compare_recognize_scans = on;
        }
        if let Some(on) = b.compare_ignore_punctuation {
            self.compare_ignore_punctuation = on;
        }
        // The Print readiness thresholds; each one is read alone, and anything that is not a number the engine accepts
        // keeps the current choice.
        for (saved, field) in [
            (b.readiness_ink_limit, crate::readiness_ui::ReadinessField::InkLimit),
            (b.readiness_min_bleed_mm, crate::readiness_ui::ReadinessField::MinBleed),
            (b.readiness_min_ppi, crate::readiness_ui::ReadinessField::MinPpi),
        ] {
            if let Some(n) = saved
                && field.accepts(n)
            {
                // `-0` is read as 0.
                self.readiness_options.set(field, Some(n + 0.0));
            }
        }
        if let Some(prefs) = parsed(&b.redact_prefs).and_then(|v| RedactPrefs::from_json(&v)) {
            self.redact_prefs = prefs.clone();
            self.redact_defaults = prefs;
        }
    }

    /// Display defaults, units, language and the author.
    fn apply_view(&mut self, v: &settings::View) {
        if let Some(colors) = v.reading_colors {
            self.reading_colors = colors;
        }
        // A size out of range follows the system, and so does none: TOML has no null to save it as.
        self.ui_scale = v.ui_scale.and_then(ui_scale::valid);
        // Settings are untrusted: an unusable pattern keeps the default.
        if let Some(f) = v.date_format.as_deref() {
            let _ = self.session.set_date_format(f);
        }
        if let Some(l) = v.date_language.as_deref() {
            let _ = self.session.set_date_language(Some(l));
        }
        // A saved name replaces the login-name default, an empty one too: a reader may sign new
        // comments with no name at all (#8497). Only a missing one keeps the default. Settings are
        // untrusted, so the name is trimmed and cut to a sane length.
        if let Some(author) = v.author.as_deref() {
            self.comment_prefs.author = author.trim().chars().take(MAX_AUTHOR_CHARS).collect();
        }
        if let Some(hide) = v.hide_empty_highlight_hover {
            self.comment_prefs.hide_empty_highlight_hover = hide;
        }
        if let Some(on) = v.connector_lines {
            self.comment_prefs.connector_lines = on;
        }
        if let Some(size) = v.popup_text_size.as_deref().and_then(crate::comments::PopupText::from_name) {
            self.comment_prefs.popup_text = size;
        }
        if let Some(pinned) = v.comment_tool_pinned {
            self.comment_prefs.pinned = pinned;
        }
    }

    /// The per-tool comment styles and font sizes.
    fn apply_comment(&mut self, c: &settings::Comment) {
        // Per-tool comment styles (#340): each field goes through its clamping setter, so a
        // malformed or hostile entry is clamped or ignored rather than trusted.
        if let Some(styles) = parsed(&c.comment_styles).as_ref().and_then(serde_json::Value::as_array) {
            for e in styles {
                let Some(tool) = e["tool"].as_str().and_then(crate::comments::CommentTool::from_command) else { continue };
                if let Some(c) = settings::rgb_triple(&e["color"]) {
                    self.comment_prefs.set_color(tool, c);
                }
                if let Some(o) = e["opacity"].as_f64() {
                    self.comment_prefs.set_opacity(tool, o);
                }
                // The fill's and text's own opacities, where saved (older settings have none).
                self.comment_prefs.set_part_opacity(tool, e["fill_opacity"].as_f64(), e["text_opacity"].as_f64());
                if let Some(w) = e["width"].as_f64() {
                    self.comment_prefs.set_width(tool, w);
                }
                // `"fill": null` is a saved "no fill", which clears a tool's default fill; a
                // missing or malformed fill keeps it.
                let fill = match e.get("fill") {
                    Some(serde_json::Value::Null) => Some(None),
                    Some(v) => settings::rgb_triple(v).map(Some),
                    None => None,
                };
                if let Some(fill) = fill {
                    let mut s = self.comment_prefs.style(tool);
                    s.fill = fill;
                    self.comment_prefs.set_style(tool, s);
                }
                // `"border_color": null` is a saved "Same as text", which clears a tool's own border
                // colour; a missing or malformed one keeps it.
                match e.get("border_color") {
                    Some(serde_json::Value::Null) => self.comment_prefs.set_border_color(tool, None),
                    Some(c) => {
                        if let Some(c) = settings::rgb_triple(c) {
                            self.comment_prefs.set_border_color(tool, Some(c));
                        }
                    }
                    None => {}
                }
                if let Some(shape) = e["border_shape"].as_str().and_then(pdfcraft_engine::BorderShape::parse) {
                    self.comment_prefs.set_border_shape(tool, shape);
                }
            }
        }
        // Default font sizes (#5767), clamped by the setter; a missing or malformed size keeps
        // the tool's own.
        if let Some(sizes) = parsed(&c.comment_font_sizes).as_ref().and_then(serde_json::Value::as_array) {
            for e in sizes {
                let Some(tool) = e["tool"].as_str().and_then(crate::comments::CommentTool::from_command) else { continue };
                if let Some(size) = e["font_size"].as_f64() {
                    self.comment_prefs.set_font_size(tool, size);
                }
            }
        }
    }

    /// Saved signatures, stamps, actions and trusted certificates.
    fn apply_signature(&mut self, s: &settings::Signature) {
        if let Some(slots) = s.restored_slots() {
            self.signature = slots.signature;
            self.initials = slots.initials;
        }
        // An unreadable choice (a damaged image) falls back to the name.
        self.sign_graphic = s.sign_graphic.clone().unwrap_or_default();
        if let Some(kept) = &s.sign_background {
            self.sign_background = kept.first().cloned();
        }
        if let Some(ids) = &s.digital_ids {
            self.digital_ids = ids.clone();
        }
        // A list that can't be read back is dropped, never an error; a longer one is cut to the limit.
        if let Some(text) = &s.sign_presets {
            self.sign_presets = serde_json::from_str(text).unwrap_or_default();
            self.sign_presets.truncate(crate::sign_ui::MAX_SIGN_PRESETS);
        }
        if let Some(list) = parsed(&s.security_policies).as_ref().and_then(serde_json::Value::as_array) {
            use pdfcraft_engine::security_policy::{MAX_POLICIES, SecurityPolicy, save_policy};
            self.security_policies.clear();
            // A damaged entry is left out rather than read as something looser.
            for policy in list.iter().take(MAX_POLICIES).filter_map(SecurityPolicy::from_json) {
                // The list has room: no more than it holds are read.
                let _ = save_policy(&mut self.security_policies, policy);
            }
        }
        if let Some(stamps) = parsed(&s.custom_stamps) {
            self.custom_stamps = stamps_ui::decode(&stamps);
        }
        if let Some(actions) = parsed(&s.actions) {
            self.custom_actions = actions_ui::decode(&actions);
        }
        if let Some(on) = s.javascript {
            self.session.set_javascript(on);
        }
        if let Some(pems) = &s.trusted {
            let certs = pems.iter().filter_map(|p| pdfcraft_engine::sign::x509::load_certificates(p.as_bytes()).ok()).flatten().collect();
            self.apply_trusted_certificates(certs);
        }
    }
}

/// The theme PdfCraft wears until another is picked.
pub(crate) fn default_theme() -> craft::theme::ThemeId {
    craft::theme::ThemeId::parse("craft.graphite").unwrap_or_else(|_| craft::theme::ThemeId::suite_default())
}

/// The built-in theme called `id` that may be worn in dark (`dark`) or light mode, or `None` when
/// this build has none by that name or it fails contrast there.
pub(crate) fn theme_from_id(id: &str, dark: bool) -> Option<craft::theme::ThemeId> {
    craft::theme::builtins().iter().find(|theme| theme.id.as_str() == id && !hidden_themes(dark).contains(&theme.id)).map(|theme| theme.id.clone())
}

/// The built-in themes PdfCraft doesn't offer for dark (`dark`) or light mode: those with a pair
/// below the standard-contrast minimum there, by the theme's own rules with PdfCraft's colours.
/// The default theme is always offered.
pub(crate) fn hidden_themes(dark: bool) -> &'static [craft::theme::ThemeId] {
    use craft::theme::{Appearance, Contrast, Mode, Size, TextSize};
    static HIDDEN: std::sync::OnceLock<[Vec<craft::theme::ThemeId>; 2]> = std::sync::OnceLock::new();
    let hidden = HIDDEN.get_or_init(|| {
        let app = craft::theme::AppId::parse("pdfcraft").ok();
        [Mode::Light, Mode::Dark].map(|mode| {
            let appearance =
                Appearance { mode, contrast: Contrast::Standard, size: Size::Comfortable, text_size: TextSize::default(), reduced_motion: false };
            craft::theme::builtins()
                .iter()
                .filter(|theme| theme.id != default_theme() && !craft::theme::resolve(theme, appearance, app.as_ref()).warnings.is_empty())
                .map(|theme| theme.id.clone())
                .collect()
        })
    });
    &hidden[usize::from(dark)]
}
