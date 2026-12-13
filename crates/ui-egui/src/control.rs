//! The UI control channel: lets an agent see and drive the running app.
//!
//! **Opt-in only.** Nothing here runs unless the app is started with `--control <file>`, the
//! ArtCraft Launcher's AI agents switch lets agents into the window ([`crate::agents`], whose
//! requests run held to the agent folders), or a test attaches a [`ControlChannel`]. The transport
//! is the framework's `server::listen`: loopback only, and every connection must first prove it
//! holds the token.
//!
//! The channel, the injected-input queue, the screenshot queue and the access tree belong to the
//! framework (`craft::automation`). This module is the app's method table over it: the framework's
//! methods first, then the app's own (`requests`).
//!
//! Methods (JSON in, JSON out):
//! - `ui.state`: open documents, active document, page, zoom, page errors, mode, panels, dialog,
//!   notice and observed window dimensions in logical points.
//! - `ui.inspect {query?, role?, focused?, limit?}`: widgets in tree order with `id` (a string), `role`, `label`,
//!   `value`, `rect` (points), `enabled`, `toggled`, `selected`, `clickable`, `focusable`, `focused`, `depth`, and
//!   the `dock` workspace.
//! - `ui.click {id}` | `{label}` | `{x, y, button?, count?, hold?}`: click a widget (through its declared
//!   action) or a point (`button`: primary, secondary, or middle).
//! - `ui.focus {id}` | `{label}`: focus one enabled widget through its action.
//! - `ui.move {x, y}`, `ui.release`, `ui.wheel`, `ui.key`, `ui.type`: pointer and keyboard input. A drag is
//!   `ui.click {hold: true}`, `ui.move`, `ui.release`; `ui.state` reports `pages_on_screen` to aim at.
//! - `ui.dialog.*`: read and answer the open dialogs.
//! - `ui.pick {files | folder | save | cancel}`: answer the next file pick.
//! - `ui.window {maximized}`: maximize or restore the window.
//! - `ui.dock.apply {action}`: apply one dock action; `ui.dock.reset` and `ui.panel` drive the side panels.
//! - `ui.resize {width, height}`: request a native window size (320–8192 logical points per dimension).
//!   The window manager may constrain it; `ui.state.window` reports the observed result.
//! - `ui.quit {}`: normal native exit, or `quitting: false, needs_confirmation: true` and the
//!   existing save prompt when any document has unsaved edits or typing. No discard parameter.
//! - `ui.command {id}`: run a registry command (as the menu would). `ui.commands` lists them.
//! - `ui.set {key, value}`: view options (`--page`, `--zoom`, …), plus persistent preferences.
//!   `select` accepts physical page numbers and ranges such as `1,12,16-18`; blank clears the
//!   explicit selection. `ui.state.active.selected_pages` reports it.
//!   `default-mode=all|read|edit|convert|sign` applies to future PDF opens; `mode` overrides it
//!   for this session without changing the saved preference. `ui.state.default_mode` reports it.
//!   `theme=light|dark|system` changes the saved theme preference; `ui.state.theme_preference`
//!   reports the choice and `ui.state.theme` reports the resolved light/dark colours.
//!   `theme_light=<id>` and `theme_dark=<id>` pick the built-in theme each mode wears, for example
//!   `craft.graphite`; a theme that fails standard contrast in that mode is refused. `ui.state.theme_light` and `ui.state.theme_dark` report them, and `ui.state.theme_shown`
//!   the one the window wears now.
//!   `form-reminder=on|off` persists ordinary form reminders. `ui.state.show_form_field_reminder` reports the setting.
//!   `show_page_edge_shadows=true|false` controls page decoration app-wide.
//!   `guides=on|off` shows or hides the active tab's ruler guides (View > Guides > Show Guides,
//!   `view.show_guides`); `ui.state.active.show_guides` and `.guides` (how many the document has) report it.
//!   `grid=on|off` shows or hides the active tab's page grid (View > Show Grid, `view.show_grid`; the grid is
//!   Preferences > Grid); `ui.state.active.show_grid` reports it.
//!   `rulers=on|off` shows or hides horizontal and vertical canvas rulers (View > Show/Hide > Rulers, `view.rulers`),
//!   the strips along the top and left of the document area that guides are dragged out of; `ui.state.rulers` reports it.
//!   `comment-tool-pinned=true|false` remembers the annotation quick bar's pin across restarts.
//!   `identity-email=<address>` sets Preferences > Identity > Email (the contact information of new
//!   digital signatures), `form-tooltips=true|false` shows or hides a field's tooltip, and
//!   `field-highlight-color=#RRGGBB|default` sets the colour Highlight fields draws and
//!   `required-field-color=#RRGGBB|default` the border of a required field (`default` follows the
//!   theme); `ui.state` reports `identity_email`, `form_tooltips`, `field_highlight_color` and
//!   `required_field_color` (null while one follows the theme). `form-autocomplete=off|basic` sets
//!   Preferences > Forms > Auto-Complete; `ui.state` reports `form_autocomplete` and
//!   `form_entry_count`.
//!   `units=in|mm|cm|pt` and `blank-paper=letter|a4` set Preferences > Documents and view > Units
//!   (the unit page sizes and margins are shown in) and Paper for new blank pages (what Create >
//!   Blank page uses); `ui.state.units` and `ui.state.blank_paper` report them.
//!   `reset-comment-defaults=true` forgets every comment tool's remembered colour, opacity, width
//!   and font size (Preferences > Comment).
//!   `compare-ignore-case=true|false` and `compare-ignore-punctuation=true|false` set the Compare
//!   dialog's Ignore checkboxes, which persist; `ui.state.compare_ignore` reports `case` and
//!   `punctuation`.
//!   `readiness-ink-limit=<100-400>`, `readiness-min-bleed-mm=<0-50>` and `readiness-min-ppi=<36-1200>`
//!   set the thresholds of Print production > Print readiness (the `ink_limit`, `min_bleed_mm` and
//!   `min_ppi` of the `print_readiness` tool; `default` restores one; any other value is refused and
//!   changes nothing); they persist, and `ui.state.print_readiness` reports each as a number or null
//!   for the default.
//!   `folder-collapsed=<folder>=on|off` folds a pinned folder on Home down to its heading or
//!   opens it again; `ui.state.pinned_folders` lists each pinned folder and whether it is.
//! - `ui.open {path}`: open a file. A file whose tab is already open focuses it
//!   (`"focused": true`) instead of adding a tab; native opens report `pending: true` until
//!   they complete and are listed in `ui.state.pending_opens`; only a failed open replies `Err`.
//! - `ui.screenshot {region?}`: PNG of the window (base64 in `base64`), optionally cropped to a rect.

use std::sync::atomic::{AtomicU64, Ordering};

use craft::automation::dialogs::dialog_method;
use craft::automation::screenshot::{DocumentId, ScreenshotParams, settle_ms};
use craft::automation::synthetic::{KeyPress, input_method};
use craft::automation::{ControlRequest, Reply, access};
use craft::ui::dialog::{FieldRefusal, dialog_id};
use craft::ui::patterns::form_dialogs::HostedParamDialog;
use craft::ui::runtime::motion;
use craft::ui::runtime::windows::WindowHost;
use egui::ViewportId;
use serde_json::Value;

use crate::PdfCraftApp;
use crate::marks_ui::{WATERMARK_DIALOG_KEY, WATERMARK_TEXT_KEY};

mod host;
mod requests;

/// The token the next `ui.screenshot` is admitted under; each differs from every pending one.
static NEXT_CAPTURE: AtomicU64 = AtomicU64::new(1);

impl PdfCraftApp {
    /// The document and dialog identity a screenshot is attributed to.
    fn capture_document(&self) -> DocumentId {
        DocumentId::new(self.capture_epoch(), 0)
    }

    /// Answers the control requests of this frame and finishes the screenshots that are due. Runs in the
    /// logic phase; the runtime and fonts are installed at creation (L-227), so every frame can answer.
    pub(crate) fn control_logic(&mut self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        crate::agents::sync(self, ctx);
        let Some(mut channel) = self.control.take() else { return };
        let host = WindowHost::of(ctx);
        let document = Some(self.capture_document());
        channel.captures.note_windows(&host, document);
        let finished = channel.captures.drain(motion::now(), document);
        channel.finish_captures(finished, &mut |_path, _png| Err("ui.screenshot writes no files; omit path".to_string()));
        channel.poll_input(&host);
        // The agents link's requests run held to the agent folders; the launch options' as before.
        let guard = self.agent_guard.clone();
        while let Some(req) = channel.next_request() {
            let reply = crate::agent_scope::confine(guard.as_ref(), || self.answer(ctx, &req));
            if let Some(guard) = &guard
                && matches!(reply, Reply::AfterInput)
            {
                self.hold_agent_input(guard.clone());
            }
            let settle = settle_ms(ctx.global_style().animation_time);
            channel.settle(req, reply, document, settle);
        }
        self.control = Some(channel);
    }

    /// Counts the pass that just ran and issues the captures admitted for it. Call at the end of every UI pass.
    pub(crate) fn control_ui_pass(&mut self, ctx: &egui::Context) {
        // A discarded pass is layout work, not a frame an agent can observe.
        if ctx.will_discard() {
            return;
        }
        let document = Some(self.capture_document());
        let Some(channel) = self.control.as_mut() else { return };
        let host = WindowHost::of(ctx);
        channel.captures.note_pass();
        let finished = channel.captures.issue(&host, motion::now(), document);
        channel.finish_captures(finished, &mut |_path, _png| Err("ui.screenshot writes no files; omit path".to_string()));
    }

    /// Withdraws the queued synthetic input when its document or dialog changed since the last pass. Runs from
    /// the raw input hook, where the framework takes the withdrawal; a focus move is the framework's own to
    /// withdraw on, and a step that moved the focus keeps the rest of its request.
    pub(crate) fn control_before_input(&mut self, ctx: &egui::Context) {
        if self.control.is_none() {
            return;
        }
        let epoch = self.capture_epoch();
        if epoch != self.control_epoch {
            self.control_epoch = epoch;
            WindowHost::of(ctx).withdraw_injected(ViewportId::ROOT);
        }
    }

    /// A `ui.key` press that a text box being typed into, or the link view bar, takes before the app's shortcuts, as
    /// they take the keyboard's. Anything else, a held key or a request the framework refuses goes on as input.
    fn text_box_key(&mut self, ctx: &egui::Context, params: &Value) -> bool {
        // The framework's own check of the request comes first: what it refuses goes on to be refused.
        if !KeyPress::from_params(params).is_ok_and(|press| !press.hold) {
            return false;
        }
        let Some(key) = params.get("key").and_then(Value::as_str).and_then(egui::Key::from_name) else { return false };
        // Modifiers come as fields of their own or under `modifiers`.
        let down = |name: &str| [Some(params), params.get("modifiers")].iter().flatten().any(|p| p.get(name).and_then(Value::as_bool) == Some(true));
        let (ctrl, mac) = (down("ctrl"), cfg!(target_os = "macos"));
        // As the keyboard reports them: Ctrl is also the command modifier, except on macOS.
        let command = down("command");
        let modifiers = egui::Modifiers {
            alt: down("alt"),
            shift: down("shift"),
            ctrl: ctrl || command && !mac,
            mac_cmd: command && mac,
            command: command || ctrl && !mac,
        };
        crate::comments::text_box_control_key(self, ctx, key, modifiers) || crate::link_ui::view_key(self, key, modifiers)
    }

    /// The reply to one request: the framework's methods, then the app's.
    fn answer(&mut self, ctx: &egui::Context, req: &ControlRequest) -> Reply {
        let (method, params) = (req.method.as_str(), &req.params);
        // An agent's request bound to the agent folders it was checked against (`crate::agents`).
        #[cfg(not(target_arch = "wasm32"))]
        if method == crate::agents::BOUND_CALL {
            return match crate::agents::bound_request(self, params) {
                Ok((method, params)) => self.answer(ctx, &ControlRequest::new(method, params).0),
                Err(e) => Reply::from_result(Err(e)),
            };
        }
        let host = WindowHost::of(ctx);
        if method == "ui.key" && self.text_box_key(ctx, params) {
            ctx.request_repaint();
            return Reply::AfterInput;
        }
        if let Some(queued) = input_method(method, params, &host, ViewportId::ROOT, &|_, _| None) {
            return match queued {
                Ok(()) => {
                    self.control_epoch = self.capture_epoch();
                    Reply::AfterInput
                }
                Err(e) => Reply::from_result(Err(e)),
            };
        }
        // The custom watermark editor still exposes a text field to automation.
        let watermark_dialog = dialog_id(WATERMARK_DIALOG_KEY);
        if method == "ui.dialog.set"
            && params.get("field").and_then(Value::as_str) == Some(WATERMARK_TEXT_KEY)
            && !params.get("value").is_some_and(Value::is_string)
            && params.as_object().is_some_and(|fields| fields.keys().all(|key| matches!(key.as_str(), "dialog" | "field" | "value")))
            && craft::automation::dialogs::dialog_id(&self.dialogs, params).ok() == Some(watermark_dialog)
            && self.dialogs.get_by_id::<HostedParamDialog>(watermark_dialog).is_some_and(|dialog| dialog.fields().text("source") == Some("text"))
        {
            let value = params.get("value").unwrap_or(&Value::Null);
            return Reply::from_result(Err(FieldRefusal::Rejects(value).message(WATERMARK_TEXT_KEY)));
        }
        if let Some(result) = dialog_method(&mut self.dialogs, ctx, method, params) {
            return Reply::from_result(result);
        }
        match method {
            "ui.inspect" => Reply::from_result(access::inspect(&host, ViewportId::ROOT, params).map(|mut found| {
                if let Value::Object(fields) = &mut found {
                    fields.insert("dock".into(), crate::side_panels::dock_inspect(self));
                }
                found
            })),
            "ui.screenshot" => match ScreenshotParams::from_params(params) {
                Ok(shot) => {
                    ctx.request_repaint();
                    Reply::screenshot(NEXT_CAPTURE.fetch_add(1, Ordering::Relaxed), shot, ViewportId::ROOT)
                }
                Err(e) => Reply::from_result(Err(e)),
            },
            _ => requests::handle(self, ctx, method, params),
        }
    }
}
