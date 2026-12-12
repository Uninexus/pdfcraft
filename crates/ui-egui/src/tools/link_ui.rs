//! Edit a PDF ▸ Link: drag a rectangle to create a link, then choose its appearance and action
//! (go to a page, open a web page) in Link Properties; with the Link tool, existing links show
//! their outlines, a click selects one, a double-click edits it and Delete removes it. Open a
//! PDF file takes a typed relative path or, on the desktop, a file chosen with Browse….

use craft::behavior::kurbo::{BezPath, Point};
use std::path::{Component, Path};

use craft::behavior::{CancelReason, Cursor, CursorIcon, PointerButton, PressPhase, PressState};
use craft::host::PickRequest;
use craft::pages::ui::{PageBody, PlacedPage};
use craft::theme::Srgba;
use craft::ui::buttons::Button;
use craft::ui::canvas::{CanvasTool, ToolAction, ToolClaims, ToolContext, ToolKey, ToolPath, ToolPointer};
use craft::ui::canvas_controls::{SelectionOutline, TaskBar};
use craft::ui::choice::{Checkbox, Radio, RadioGroup};
use craft::ui::contract::{Bind, Entry, Politeness, Props as _, Show as _, ShowContainer as _};
use craft::ui::dialog::{DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::display::{Shade, Text};
use craft::ui::form::{Field, FieldGroup, Help};
use craft::ui::layout_components::Row;
use craft::ui::patterns::form_dialogs::FormDialog;
use craft::ui::pickers::Select;
use craft::ui::primitives::Draw;
use craft::ui::runtime::access::announce;
use craft::ui::runtime::focus::FocusRequest;
use craft::ui::runtime::requests::ColorRequest;
use craft::ui::text::{NumberField, TextField};
use egui::{Pos2, Rect};
use pdfcraft_cos::ObjRef;
use pdfcraft_engine::links::{BlockedLink, MAX_DOCUMENT_URL, document_url};
use pdfcraft_engine::{
    Edit, EmbeddedTarget, LaunchTarget, LinkAction, LinkHighlight, LinkItem, LinkStyle, LinkZoom, MAX_EMBEDDED_PAGE, NamedTarget, SAFE_MENU_NAMES,
    ThreadTarget,
};
use pdfcraft_render::{DocInfo, LinkTarget};

use crate::PdfCraftApp;
use crate::canvas::PageSession;
use crate::canvas::page_overlays::LinkEvent;
use crate::colour_picker::PickerHost;
use crate::comments::{RecentColours, palette, to_rgb};

/// How far around a link (screen points) the Link tool finds it, so a thin one can be picked.
pub(crate) const LINK_TOOL_MARGIN: f32 = 2.0;

/// The least size (screen points, each side) a dragged rectangle has to become a link.
const MIN_LINK_SIDE: f32 = 4.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinkView {
    pub selected: Option<(usize, usize)>,
    /// The link the last right-click on a page hit (page, index), if any: the canvas
    /// context menu shows the link items only for it, so a right-click elsewhere (on a
    /// comment, say) keeps its own menu even while a link stays selected.
    pub context: Option<(usize, usize)>,
    /// Ask the app to open Link Properties for a new rect (page, user rect) or an existing
    /// link (page, index).
    pub open_new: Option<(usize, [f64; 4])>,
    pub open_existing: Option<(usize, usize)>,
    /// Link Properties put away while the user scrolls and zooms to the view the link should show.
    pub picking: Option<Box<LinkDraft>>,
    /// The view bar's answer: take the view (`true`) or leave the link as it was.
    pub picked: Option<bool>,
    /// The view bar button with the keyboard: 0 Set link view, 1 Cancel.
    pub bar_focus: Option<usize>,
    /// The view bar button to give the keyboard to in the next pass.
    pub bar_wanted: Option<usize>,
}

/// The bar shown while the user chooses a link's view: Set link view takes what is on screen, Cancel or Escape goes
/// back to Link Properties as it was.
pub(crate) fn view_bar(ui: &mut egui::Ui, body: &PageBody<'_>, links: &mut LinkView) {
    links.bar_focus = None;
    if links.picking.is_none() {
        return;
    }
    let top = body.rect.center_top() + egui::vec2(0.0, 8.0);
    let anchor = [body.view.to_doc(top)];
    let wanted = links.bar_wanted.take();
    TaskBar::fixed(tl!("Link view"), &anchor).show(ui, body.rect, |ui, _| {
        let mut set = Button::new(tl!("Set link view"));
        let mut cancel = Button::new(tl!("Cancel"));
        match wanted {
            Some(0) => set = set.request_focus(FocusRequest::Take),
            Some(_) => cancel = cancel.request_focus(FocusRequest::Take),
            None => {}
        }
        for (place, button) in [set, cancel].into_iter().enumerate() {
            let answer = button.show(ui);
            if answer.clicked() {
                links.picked = Some(place == 0);
            }
            if answer.response.has_focus() {
                links.bar_focus = Some(place);
            }
        }
    });
    if links.picked.is_some() {
        ui.ctx().request_repaint();
    }
}

/// The keys the view bar takes before the app reads them, from the keyboard or the control channel: Escape goes back
/// to Link Properties, and Tab and Shift+Tab move between its two buttons (past either end they go on as usual). True
/// when the key was taken.
pub(crate) fn view_key(app: &mut PdfCraftApp, key: egui::Key, modifiers: egui::Modifiers) -> bool {
    if app.modal_open() || app.palette_open {
        return false;
    }
    let Some(view) = app.active.and_then(|i| app.views.get_mut(i)).filter(|v| v.session.links.picking.is_some()) else { return false };
    let links = &mut view.session.links;
    match (key, links.bar_focus) {
        (egui::Key::Escape, _) if modifiers.is_none() => links.picked = Some(false),
        (egui::Key::Tab, Some(0)) if modifiers.is_none() => links.bar_wanted = Some(1),
        (egui::Key::Tab, Some(1)) if modifiers.shift_only() => links.bar_wanted = Some(0),
        _ => return false,
    }
    true
}

/// What a link does, as Link Properties' Link Action group offers it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LinkKind {
    /// Open a web page.
    #[default]
    Web,
    /// Go to a page view.
    Page,
    /// Go to an article thread (and a bead of it).
    Thread,
    /// Run a menu item from the safe list.
    Menu,
    /// Open another PDF file by a relative path.
    File,
    /// Go to a page of a PDF file attached to this document.
    Embedded,
}

/// Link Properties' working copy.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkDraft {
    pub page: usize,
    pub rect: [f64; 4],
    /// `None` for a new link.
    pub index: Option<usize>,
    /// The link's object, for the actions that are set on an object (article, menu item, file).
    /// `None` for a new link and for an inline one.
    pub obj: Option<ObjRef>,
    /// Keep an existing action that Link Properties cannot edit.
    pub preserve_action: bool,
    pub kind: LinkKind,
    pub url: String,
    /// 1-based target page.
    pub target: usize,
    /// How the target page is shown.
    pub zoom: LinkZoom,
    /// The article thread's position in the catalog's `/Threads`, counting from 0.
    pub thread: usize,
    /// The bead of that thread: 0 for the thread as a whole, else the bead's position counting from 1.
    pub bead: usize,
    /// The menu item, as a position in `SAFE_MENU_NAMES`.
    pub menu: usize,
    /// The file to open, a relative path to a PDF.
    pub file: String,
    /// Whether the file opens in a new window.
    pub new_window: bool,
    /// The link's action when the dialog opened (`None` for a new link). OK rewrites the action
    /// only when it changed, so an appearance edit keeps a destination's position and kind
    /// (`/XYZ left top`, `/FitR`…) that the dialog doesn't show.
    pub current: Option<LinkAction>,
    /// The article action the link had when the dialog opened: its thread and bead (counting from 0).
    pub current_thread: Option<(usize, Option<usize>)>,
    /// The menu item the link had when the dialog opened, as a position in `SAFE_MENU_NAMES`.
    pub current_menu: Option<usize>,
    /// The file the link opened when the dialog opened, and whether in a new window.
    pub current_file: Option<(String, bool)>,
    /// The document's attached files, which the go-to-an-attached-file action chooses among.
    pub attachments: Vec<AttachmentChoice>,
    /// The attached file to go to, as a position in `attachments`.
    pub embedded: usize,
    /// The page of that file, counting from 1.
    pub embedded_page: usize,
    /// The attached file and page (counting from 1) the link went to when the dialog opened.
    pub current_embedded: Option<(String, usize)>,
    /// The kind of sound, movie, rendition or rich-media action the link has, which the dialog can
    /// take out but not write.
    pub media: Option<&'static str>,
    /// Take that action out when OK is pressed.
    pub remove_media: bool,
    pub style: LinkStyle,
}

/// The draft of a new link: a web link to `https://`, with the default style.
impl Default for LinkDraft {
    fn default() -> Self {
        LinkDraft {
            page: 0,
            rect: [0.0; 4],
            index: None,
            obj: None,
            preserve_action: false,
            kind: LinkKind::Web,
            url: "https://".into(),
            target: 1,
            zoom: LinkZoom::FitPage,
            thread: 0,
            bead: 0,
            menu: 0,
            file: String::new(),
            new_window: false,
            current: None,
            current_thread: None,
            current_menu: None,
            current_file: None,
            attachments: Vec::new(),
            embedded: 0,
            embedded_page: 1,
            current_embedded: None,
            media: None,
            remove_media: false,
            style: LinkStyle::default(),
        }
    }
}

/// One attached file the Link Action group offers to go to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttachmentChoice {
    /// Its key in the document's `/EmbeddedFiles`, which the action names it by.
    pub key: String,
    /// Whether it is a PDF file, by its name.
    pub pdf: bool,
}

/// One article thread the Link Action group offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadChoice {
    /// Position in the catalog's `/Threads`, counting from 0.
    pub index: usize,
    /// Its title, or a number when it has none.
    pub label: String,
    /// How many beads it has.
    pub beads: usize,
}

/// The zooms Link Properties offers for a page view.
const ZOOMS: [LinkZoom; 12] = [
    LinkZoom::FitPage,
    LinkZoom::FitWidth,
    LinkZoom::FitHeight,
    LinkZoom::FitVisible,
    LinkZoom::Percent(100.0),
    LinkZoom::Inherit,
    LinkZoom::Percent(50.0),
    LinkZoom::Percent(75.0),
    LinkZoom::Percent(125.0),
    LinkZoom::Percent(150.0),
    LinkZoom::Percent(200.0),
    LinkZoom::Percent(400.0),
];

fn zoom_label(zoom: LinkZoom) -> String {
    match zoom {
        LinkZoom::FitPage => tl!("Fit Page").to_string(),
        LinkZoom::FitWidth => tl!("Fit Width").to_string(),
        LinkZoom::FitHeight => tl!("Fit Height").to_string(),
        LinkZoom::FitVisible => tl!("Fit Visible").to_string(),
        LinkZoom::Inherit => tl!("Inherit Zoom").to_string(),
        LinkZoom::View { percent, .. } => crate::i18n::fmt(tl!("Chosen view ({zoom}%)"), &[("zoom", &format!("{percent:.0}"))]).to_string(),
        LinkZoom::Percent(p) if (p - 100.0).abs() < 1e-9 => tl!("Actual Size").to_string(),
        // Another writer's factor can be anything up to f64::MAX, or a tiny fraction: exponent
        // form keeps it short.
        LinkZoom::Percent(p) if !(0.01..1e6).contains(&p) => format!("{p:.1e}%"),
        // A fractional one (another writer's 0.5% or 62.5%) shows up to two places, so it agrees
        // with what link_list reports instead of rounding to 0%.
        LinkZoom::Percent(p) if p.fract() != 0.0 => {
            let places = format!("{p:.2}");
            format!("{}%", places.trim_end_matches('0').trim_end_matches('.'))
        }
        LinkZoom::Percent(p) => format!("{p:.0}%"),
    }
}

/// A user-space rectangle of `placed`'s page on screen.
pub(crate) fn screen_rect(placed: &PlacedPage, info: &DocInfo, r: [f64; 4]) -> Option<Rect> {
    let page = info.pages.get(placed.page)?;
    let [x0, y0] = page.user_to_view(r[0] as f32, r[1] as f32);
    let [x1, y1] = page.user_to_view(r[2] as f32, r[3] as f32);
    Some(Rect::from_two_pos(placed.to_screen(Point::new(f64::from(x0), f64::from(y0))), placed.to_screen(Point::new(f64::from(x1), f64::from(y1)))))
}

/// The user-space point of `placed`'s page under the screen point `p`.
pub(crate) fn to_user(placed: &PlacedPage, info: &DocInfo, p: Pos2) -> Option<[f64; 2]> {
    let at = placed.to_page(p);
    let u = info.pages.get(placed.page)?.view_to_user(at.x as f32, at.y as f32);
    Some([f64::from(u[0]), f64::from(u[1])])
}

/// What a link's tip says it goes to.
pub(crate) fn target_label(info: &DocInfo, target: &LinkTarget) -> String {
    match target {
        LinkTarget::Page(n, _) => crate::i18n::fmt(tl!("Go to page {p}"), &[("p", info.pages.get(*n).map(|p| p.label.as_str()).unwrap_or("?"))]),
        LinkTarget::Uri(u) => u.clone(),
        LinkTarget::SetLayers { .. } => tl!("Set layer visibility").to_string(),
        LinkTarget::RemoteGoTo { file, .. } => file.clone(),
        // The attachment's name, as the Attachments panel lists it.
        LinkTarget::EmbeddedGoTo { source, .. } => info
            .attachments
            .iter()
            .find(|a| a.source == *source)
            .map_or_else(|| crate::i18n::fmt(tl!("{s} action"), &[("s", "GoToE")]), |a| a.name.clone()),
        LinkTarget::JavaScript(_) => crate::i18n::fmt(tl!("{s} action"), &[("s", "JavaScript")]),
        LinkTarget::Named(item) => crate::prepare::menu_item_label(item).map_or_else(|| item.clone(), |label| tl!(label).to_string()),
        LinkTarget::Other(s) => crate::i18n::fmt(tl!("{s} action"), &[("s", s)]),
    }
}

/// The Link tool: a drag from free page space draws the rectangle of a new link, Delete removes the
/// selected link and Escape unselects it. A press on a link is the page overlay's (`PageLinks` in
/// edit mode, read by [`link_edit_press`]); a drag that starts on one passes to this tool.
pub(crate) struct LinkTool<'a> {
    session: &'a mut PageSession,
    pages: &'a [PlacedPage],
    info: &'a DocInfo,
    /// The canvas background's press of this pass: where a drawn rectangle began.
    press: PressState,
}

impl<'a> LinkTool<'a> {
    /// The tool over the pages on screen this pass.
    pub(crate) fn new(session: &'a mut PageSession, pages: &'a [PlacedPage], info: &'a DocInfo, press: PressState) -> Self {
        LinkTool { session, pages, info, press }
    }

    fn placed(&self, page: usize) -> Option<&PlacedPage> {
        self.pages.iter().find(|p| p.page == page)
    }

    /// The rectangle from the press to `pointer`, held to the page it began on.
    fn drawn(&self, pointer: Pos2) -> Option<(usize, Rect)> {
        let start = self.press.phase.start()?;
        if start.button != PointerButton::Primary {
            return None;
        }
        // A press off every page is no page's.
        let placed = self.pages.iter().find(|p| p.rect.contains(start.origin))?;
        Some((placed.page, Rect::from_two_pos(start.origin, pointer).intersect(placed.rect)))
    }
}

impl CanvasTool for LinkTool<'_> {
    fn press(&mut self, pointer: &ToolPointer, _cx: &mut ToolContext<'_>) -> ToolAction {
        if self.pages.iter().any(|p| p.rect.contains(pointer.pos)) { ToolAction::Claimed } else { ToolAction::Ignored }
    }

    fn drag(&mut self, _pointer: &ToolPointer, _cx: &mut ToolContext<'_>) {}

    fn release(&mut self, pointer: &ToolPointer, _cx: &mut ToolContext<'_>) {
        let Some((page, r)) = self.drawn(pointer.pos) else { return };
        // A click that moved nothing draws nothing and leaves the page's selection empty.
        if r.width() < MIN_LINK_SIDE || r.height() < MIN_LINK_SIDE {
            self.session.links.selected = None;
            return;
        }
        let Some(placed) = self.placed(page) else { return };
        let (Some(a), Some(b)) = (to_user(placed, self.info, r.min), to_user(placed, self.info, r.max)) else { return };
        self.session.links.open_new = Some((page, [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])]));
    }

    fn cancel(&mut self, _reason: CancelReason, _cx: &mut ToolContext<'_>) {}

    fn claims(&self) -> ToolClaims {
        if self.session.links.selected.is_some() { ToolClaims::NONE.deletes() } else { ToolClaims::NONE }
    }

    fn key(&mut self, key: &ToolKey, _cx: &mut ToolContext<'_>) -> bool {
        match key {
            ToolKey::Delete { .. } => {
                let Some((page, index)) = self.session.links.selected.take() else { return false };
                self.session.pending_edit = Some(Edit::DeleteLink { page, index });
                true
            }
            ToolKey::Cancel => self.session.links.selected.take().is_some(),
            _ => false,
        }
    }

    fn paint(&self, _draw: &Draw<'_>, cx: &ToolContext<'_>) {
        // Only a press that is down shows the rectangle; the release pass has committed it.
        if !matches!(self.press.phase, PressPhase::Held { .. } | PressPhase::DragStart { .. } | PressPhase::Drag { .. }) {
            return;
        }
        let Some(pointer) = cx.pointer else { return };
        let Some((_, r)) = self.drawn(pointer.pos) else { return };
        cx.marching_ants(&[r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()], true);
    }

    fn cursor(&self, _cx: &ToolContext<'_>) -> Cursor {
        Cursor::System(CursorIcon::Crosshair)
    }

    fn command_form(&self) -> ToolPath {
        ToolPath::Command("the Link command")
    }
}

/// Applies the press the page's link parts reported with the Link tool: a click selects the link, a
/// second click opens its properties, a secondary press selects it for its menu.
pub(crate) fn link_edit_press(view: &mut LinkView, event: &LinkEvent) {
    match *event {
        LinkEvent::Select { page, index, clicks } => {
            view.selected = Some((page, index));
            if clicks >= 2 {
                view.open_existing = Some((page, index));
            }
        }
        LinkEvent::Context { page, index } => {
            view.selected = Some((page, index));
            view.context = Some((page, index));
        }
        // Following a link is the page's (`canvas` reads it into the output); it selects nothing.
        LinkEvent::Follow { .. } => {}
    }
}

/// Outlines of the document's links over the pages: the selected one solid, the others faint. Shown
/// under the Link tool only.
pub(crate) fn link_outlines(ui: &mut egui::Ui, body: &PageBody<'_>, view: &LinkView, links: &[LinkItem], info: &DocInfo) {
    // A pass with no tool run measures only; the outlines need the pages placed.
    let (mut selected, mut others) = (Vec::new(), Vec::new());
    for l in links {
        let Some(placed) = body.pages.iter().find(|p| p.page == l.page) else { continue };
        let Some(r) = screen_rect(placed, info, l.rect) else { continue };
        let mut path = BezPath::new();
        let [a, b, c, d] = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].map(|p| body.view.to_doc(p));
        path.move_to(a);
        path.line_to(b);
        path.line_to(c);
        path.line_to(d);
        path.close_path();
        if view.selected == Some((l.page, l.index)) { selected.push(path) } else { others.push(path) }
    }
    SelectionOutline::faint(tl!("Links").to_string(), &others).show_at(ui, body.rect);
    SelectionOutline::solid(tl!("Selected link").to_string(), &selected).show_at(ui, body.rect);
}

/// Link Properties: the draft of a new or existing link over a form dialog; OK answers the edit it makes.
pub(crate) struct LinkPropsDialog {
    id: DialogId,
    draft: LinkDraft,
    /// The document's page count, which bounds the Go to a page view target.
    pages: usize,
    /// The document's base URI, which a relative web address is resolved against.
    base: Option<String>,
    /// The document's article threads, which the Go to an article thread action chooses among.
    threads: Vec<ThreadChoice>,
    /// Whether the dialog is open: bound to the form's open state, so the host's dialog closes with it.
    open: bool,
    /// The custom-colour request the Color row raised, for the app to open the colour picker.
    colour_request: Option<ColorRequest>,
    /// The session's recent custom colours, which the Color row offers.
    recent: RecentColours,
    /// Browse… was clicked, for the app to ask for a file.
    browse_request: bool,
    /// Why the file last chosen with Browse… was not taken, and the path field as it then was: the
    /// reason is shown until the field changes.
    file_note: Option<(String, String)>,
}

/// What Link Properties answers.
pub(crate) enum LinkAnswer {
    /// OK: the edit it makes.
    Edit(Box<Edit>),
    /// Choose the view in the document, then come back with this draft.
    ChooseView(Box<LinkDraft>),
}

impl LinkPropsDialog {
    /// The dialog editing `draft` in a document of `pages` pages, this base URI and these article threads.
    pub(crate) fn new(draft: LinkDraft, pages: usize, base: Option<String>, threads: Vec<ThreadChoice>, recent: RecentColours) -> Self {
        LinkPropsDialog {
            id: dialog_id("linkProps"),
            draft,
            pages,
            base,
            threads,
            open: true,
            colour_request: None,
            recent,
            browse_request: false,
            file_note: None,
        }
    }

    /// Sets the link's colour: the colour picker's answer.
    pub(crate) fn set_colour(&mut self, colour: [f64; 3]) {
        self.draft.style.color = colour;
    }

    /// The link whose file Browse… asked for since the last call.
    fn take_browse_request(&mut self) -> Option<ObjRef> {
        std::mem::take(&mut self.browse_request).then_some(self.draft.obj).flatten()
    }

    /// Takes Browse…'s answer for `link` (the path to name, or why there is none), unless the
    /// dialog has since been opened for another link. A refusal leaves the typed path as it was.
    fn browsed(&mut self, link: ObjRef, answer: Result<String, String>) -> bool {
        if self.draft.obj != Some(link) {
            return false;
        }
        match answer {
            Ok(file) => {
                self.draft.file = file;
                self.file_note = None;
            }
            Err(why) => self.file_note = Some((self.draft.file.clone(), why)),
        }
        true
    }

    /// The custom-colour request raised since the last call.
    pub(crate) fn take_colour_request(&mut self) -> Option<ColorRequest> {
        self.colour_request.take()
    }
}

/// Whether a draft can be accepted: a web link needs an address, an article action a thread to go
/// to and a file action a path `LaunchTarget` takes.
fn draft_ok(d: &LinkDraft, has_threads: bool) -> bool {
    d.preserve_action
        || match d.kind {
            LinkKind::Web => draft_ok_url(&d.url),
            LinkKind::Page | LinkKind::Menu => true,
            LinkKind::Thread => has_threads,
            LinkKind::File => LaunchTarget::new(d.file.trim(), None).is_ok(),
            LinkKind::Embedded => embedded_problem(d).is_none(),
        }
}

/// The target an attached-file draft goes to: a PDF attachment and a page the engine takes.
fn embedded_target(d: &LinkDraft) -> Option<EmbeddedTarget> {
    let choice = d.attachments.get(d.embedded).filter(|a| a.pdf)?;
    EmbeddedTarget::new(&choice.key, u32::try_from(d.embedded_page).ok()?, None).ok()
}

/// Why an attached-file draft cannot be accepted, or `None` when it can.
fn embedded_problem(d: &LinkDraft) -> Option<String> {
    let Some(choice) = d.attachments.get(d.embedded) else {
        return Some(tl!("This document has no attachments.").to_string());
    };
    if !choice.pdf {
        return Some(tl!("Choose an attached file that is a PDF file.").to_string());
    }
    if !u32::try_from(d.embedded_page).is_ok_and(|p| (1..=MAX_EMBEDDED_PAGE).contains(&p)) {
        return Some(crate::i18n::fmt(tl!("Type a page number from 1 to {max}."), &[("max", &MAX_EMBEDDED_PAGE.to_string())]).to_string());
    }
    embedded_target(d)
        .is_none()
        .then(|| tl!("A link cannot name this attached file: its name may have only letters, digits, . _ - ( ) and space.").to_string())
}

/// Why OK is not available, for the kind of action the draft has.
fn ok_reason(d: &LinkDraft, has_threads: bool) -> String {
    match d.kind {
        LinkKind::Thread if !has_threads => tl!("This document has no article threads.").to_string(),
        LinkKind::File => tl!("Type a relative path to a PDF file, such as folder/other.pdf.").to_string(),
        LinkKind::Embedded => embedded_problem(d).unwrap_or_default(),
        _ => tl!("Type the web address.").to_string(),
    }
}

fn entries<T: Clone + PartialEq + std::fmt::Debug + Send + Sync + 'static>(rows: impl IntoIterator<Item = (T, String)>) -> Vec<Entry<T>> {
    rows.into_iter().map(|(value, label)| Entry::new(value, label)).collect()
}

/// A row of a labelled select over `rows`: the value picked this pass, if it is not `current`.
fn pick<T: Clone + PartialEq + std::fmt::Debug + Send + Sync + 'static>(
    ui: &mut egui::Ui,
    label: String,
    current: T,
    rows: Vec<(T, String)>,
) -> Option<T> {
    select_row(ui, label, current, rows, true)
}

/// [`pick`] that can be switched off, with the row's own field.
fn select_row<T: Clone + PartialEq + std::fmt::Debug + Send + Sync + 'static>(
    ui: &mut egui::Ui,
    label: String,
    current: T,
    rows: Vec<(T, String)>,
    on: bool,
) -> Option<T> {
    let list = entries(rows);
    let mut picked = None;
    Field::new(label.clone()).enabled(on).show(ui, |ui, _| {
        picked = Select::new(label.clone(), Bind::given(current.clone()), &list).enabled(on).show(ui).value().cloned();
    });
    picked.filter(|p| *p != current)
}

/// The Link Appearance group.
fn appearance(ui: &mut egui::Ui, d: &mut LinkDraft, request: &mut Option<ColorRequest>, recent: &RecentColours) {
    FieldGroup::new(tl!("Link Appearance").to_string()).show(ui, |ui, _| {
        Text::new(tl!("Link Appearance").to_uppercase()).shade(Shade::Muted).show(ui);
        let visible = [(true, tl!("Visible Rectangle").to_string()), (false, tl!("Invisible Rectangle").to_string())];
        if let Some(v) = pick(ui, tl!("Link Type").to_string(), d.style.visible, visible.to_vec()) {
            d.style.visible = v;
        }
        let highlights = LinkHighlight::ALL.into_iter().map(|h| (h, tl!(h.label()).to_string())).collect();
        if let Some(h) = pick(ui, tl!("Highlight Style").to_string(), d.style.highlight, highlights) {
            d.style.highlight = h;
        }
        if !d.style.visible {
            return;
        }
        let thickness = if d.style.width <= 1.0 {
            0
        } else if d.style.width <= 2.0 {
            1
        } else {
            2
        };
        let widths = vec![(0usize, tl!("Thin").to_string()), (1, tl!("Medium").to_string()), (2, tl!("Thick").to_string())];
        if let Some(w) = pick(ui, tl!("Line Thickness").to_string(), thickness, widths) {
            d.style.width = (w + 1) as f64;
        }
        let line = if d.style.dashed {
            1
        } else if d.style.underline {
            2
        } else {
            0
        };
        let lines = vec![(0usize, tl!("Solid").to_string()), (1, tl!("Dashed").to_string()), (2, tl!("Underline").to_string())];
        if let Some(l) = pick(ui, tl!("Line Style").to_string(), line, lines) {
            d.style.dashed = l == 1;
            d.style.underline = l == 2;
        }
        let out = palette(ui, tl!("Color"), Some(d.style.color), "link.colour", recent);
        // A repeat click on the bound colour changes nothing.
        if let Some(picked) = out.picked.filter(|c| *c != d.style.color) {
            d.style.color = picked;
        }
        if out.request.is_some() {
            *request = out.request;
        }
    });
}

/// What the Link Action group needs besides the draft.
struct ActionCx<'a> {
    /// The document's page count.
    pages: usize,
    /// The document's base URI.
    base: Option<&'a str>,
    /// The document's article threads.
    threads: &'a [ThreadChoice],
    /// Why Browse…'s last file was not taken, and the path field as it then was.
    file_note: Option<&'a (String, String)>,
}

/// The Link Action group. True when the user asked to choose the view in the document.
fn action(ui: &mut egui::Ui, d: &mut LinkDraft, cx: &ActionCx<'_>, browse: &mut bool) -> bool {
    let mut choose = false;
    FieldGroup::new(tl!("Link Action").to_string()).show(ui, |ui, _| {
        Text::new(tl!("Link Action").to_uppercase()).shade(Shade::Muted).show(ui);
        if d.preserve_action {
            Field::new(tl!("Action").to_string())
                .help(Help::Text(tl!("The existing action will be preserved.").to_string().into()))
                .show(ui, |_, _| {});
            if d.media.is_some() {
                Checkbox::new(Bind::bound(&mut d.remove_media)).label(tl!("Remove this action").to_owned()).show(ui);
            }
            return;
        }
        let kind = d.kind;
        // The article, menu item and file actions are set on the link's object, which a new link has not got yet.
        let existing = d.obj.is_some();
        let can_embed = existing && !d.attachments.is_empty();
        let embedded_hint = if kind == LinkKind::Embedded && existing { embedded_problem(d) } else { None };
        RadioGroup::new(tl!("Link Action").to_string(), Bind::bound(&mut d.kind)).show(ui, |ui, _| {
            Radio::new(LinkKind::Web).label(tl!("Open a web page").to_string()).show(ui);
            web_rows(ui, &mut d.url, cx.base, kind == LinkKind::Web);
            Radio::new(LinkKind::Page).label(tl!("Go to a page view").to_string()).show(ui);
            choose = page_rows(ui, &mut d.target, &mut d.zoom, cx.pages, kind == LinkKind::Page);
            Radio::new(LinkKind::Thread).label(tl!("Go to an article thread").to_string()).enabled(existing).show(ui);
            thread_rows(ui, &mut d.thread, &mut d.bead, cx.threads, kind == LinkKind::Thread && existing);
            Radio::new(LinkKind::Menu).label(tl!("Run a menu item").to_string()).enabled(existing).show(ui);
            menu_rows(ui, &mut d.menu, kind == LinkKind::Menu && existing);
            Radio::new(LinkKind::File).label(tl!("Open a PDF file").to_string()).enabled(existing).show(ui);
            let note = cx.file_note.filter(|(typed, _)| *typed == d.file).map(|(_, why)| why.as_str());
            *browse |= file_rows(ui, &mut d.file, &mut d.new_window, note, kind == LinkKind::File && existing);
            Radio::new(LinkKind::Embedded).label(tl!("Go to a page in an attached file").to_string()).enabled(can_embed).show(ui);
            let at = EmbeddedAt { attachments: &d.attachments, hint: embedded_hint.as_deref(), on: kind == LinkKind::Embedded && can_embed };
            embedded_rows(ui, &at, &mut d.embedded, &mut d.embedded_page);
        });
        if !existing {
            Text::new(tl!("An article, menu item or file action can be set once the link exists: create it, then open its properties.").to_string())
                .shade(Shade::Muted)
                .show(ui);
        }
    });
    choose
}

/// Why PdfCraft would not open a link to `url` in a document with this base URI: the check a click
/// makes. OK is still offered, as another reader may take the address.
fn address_warning(url: &str, base: Option<&str>) -> Option<String> {
    let opened = pdfcraft_render::resolve_uri(base, url).unwrap_or_else(|| url.to_string());
    let why = match document_url(&opened) {
        Ok(_) => return None,
        Err(BlockedLink::TooLong(n)) => crate::i18n::fmt(
            tl!("PdfCraft won't open this address: it is {n} characters long, and the most it opens is {max}."),
            &[("n", &n.to_string()), ("max", &MAX_DOCUMENT_URL.to_string())],
        )
        .to_string(),
        Err(BlockedLink::Hidden) => tl!("PdfCraft won't open this address: it contains hidden or invisible characters.").to_string(),
        Err(_) => tl!("PdfCraft won't open this address. Use a complete one, such as https://example.org or mailto:name@example.org.").to_string(),
    };
    Some(why)
}

/// The web address row of the Link Action group.
fn web_rows(ui: &mut egui::Ui, url: &mut String, base: Option<&str>, on: bool) {
    let mut field = Field::new(tl!("Link URL").to_string());
    if on {
        let help = if draft_ok_url(url) { address_warning(url, base) } else { Some(tl!("Type the web address.").to_string()) };
        if let Some(help) = help {
            field = field.help(Help::Text(help.into()));
        }
    }
    field.show(ui, |ui, _| {
        // No limit: a single-line box would otherwise keep only the first 1,024 characters of a
        // pasted address, and the link would open the wrong one.
        TextField::new(tl!("Link URL").to_string(), Bind::bound(&mut *url)).placeholder("https://example.org").limit(None).enabled(on).show(ui);
    });
}

/// The page and zoom rows of the Link Action group. True when the user asked to choose the view in the document.
fn page_rows(ui: &mut egui::Ui, target: &mut usize, zoom: &mut LinkZoom, pages: usize, on: bool) -> bool {
    Field::new(tl!("Page").to_string()).show(ui, |ui, _| {
        Row::new().show(ui, |ui, _| {
            let page = NumberField::new(tl!("Page").to_string(), Bind::given(Some(*target as f64)))
                .range(1.0..=pages.max(1) as f64)
                .step(1.0)
                .enabled(on)
                .show(ui);
            if let Some(n) = page.edit.events.landed().cloned().flatten() {
                let n = (n.round().max(1.0) as usize).min(pages.max(1));
                // A chosen view's position belongs to its page: another page keeps only its zoom.
                if n != *target
                    && let LinkZoom::View { percent, .. } = *zoom
                {
                    *zoom = LinkZoom::Percent(percent);
                }
                *target = n;
            }
            Text::new(crate::i18n::fmt(tl!("of {pages}"), &[("pages", &pages.max(1).to_string())]).to_string()).shade(Shade::Muted).show(ui);
        });
    });
    // The destination's own zoom, past what the dialog offers, stays a choice.
    let mut zooms = ZOOMS.to_vec();
    if !zooms.contains(&*zoom) {
        zooms.push(*zoom);
    }
    let current = zooms.iter().position(|z| z == &*zoom).unwrap_or(0);
    let rows: Vec<(usize, String)> = zooms.iter().enumerate().map(|(i, z)| (i, zoom_label(*z))).collect();
    let list = entries::<usize>(rows);
    Field::new(tl!("Zoom").to_string()).show(ui, |ui, _| {
        let picked = Select::new(tl!("Zoom").to_string(), Bind::given(current), &list).enabled(on).show(ui).value().copied();
        if let Some(z) = picked.and_then(|i| zooms.get(i)) {
            *zoom = *z;
        }
    });
    Button::new(tl!("Choose the view in the document…").to_string()).enabled(on).show(ui).clicked()
}

/// The article thread and bead rows of the Link Action group.
fn thread_rows(ui: &mut egui::Ui, thread: &mut usize, bead: &mut usize, threads: &[ThreadChoice], on: bool) {
    if threads.is_empty() {
        Field::new(tl!("Article").to_string()).help(Help::Text(tl!("This document has no article threads.").to_string().into())).show(ui, |_, _| {});
        return;
    }
    let rows = threads.iter().map(|t| (t.index, t.label.clone())).collect();
    if let Some(t) = select_row(ui, tl!("Article").to_string(), *thread, rows, on) {
        *thread = t;
        *bead = 0;
    }
    let beads = threads.iter().find(|t| t.index == *thread).map_or(0, |t| t.beads).min(pdfcraft_engine::MAX_ACTION_BEADS);
    *bead = (*bead).min(beads);
    let can_pick = on && beads > 0;
    Field::new(tl!("Bead").to_string()).help(Help::Text(tl!("0 goes to the whole article.").to_string().into())).enabled(can_pick).show(
        ui,
        |ui, _| {
            let edit = NumberField::new(tl!("Bead").to_string(), Bind::given(Some(*bead as f64)))
                .range(0.0..=beads as f64)
                .step(1.0)
                .enabled(can_pick)
                .show(ui);
            if let Some(n) = edit.edit.events.landed().cloned().flatten() {
                *bead = (n.round().max(0.0) as usize).min(beads);
            }
        },
    );
}

/// The menu item row of the Link Action group: the safe list, nothing typed.
fn menu_rows(ui: &mut egui::Ui, menu: &mut usize, on: bool) {
    let rows = SAFE_MENU_NAMES
        .iter()
        .copied()
        .enumerate()
        .map(|(i, name)| (i, tl!(crate::prepare::menu_item_label(name).unwrap_or(name)).to_string()))
        .collect();
    if let Some(m) = select_row(ui, tl!("Menu item").to_string(), *menu, rows, on) {
        *menu = m;
    }
}

/// The file and window rows of the Link Action group.
/// True when Browse… was clicked; `note` says why the file it last gave was not taken.
fn file_rows(ui: &mut egui::Ui, file: &mut String, new_window: &mut bool, note: Option<&str>, on: bool) -> bool {
    let mut field = Field::new(tl!("File to open").to_string());
    if let Some(why) = note.filter(|_| on) {
        field = field.help(Help::Text(why.to_string().into()));
    } else if on && LaunchTarget::new(file.trim(), None).is_err() {
        field = field.help(Help::Text(tl!("Type a relative path to a PDF file, such as folder/other.pdf.").to_string().into()));
    }
    field.show(ui, |ui, _| {
        TextField::new(tl!("File to open").to_string(), Bind::bound(&mut *file)).placeholder("other.pdf").enabled(on).show(ui);
    });
    // A browser gives a chosen file's name, never where it is, so there is no path to work out.
    let browse = cfg!(not(target_arch = "wasm32")) && Button::new(tl!("Browse…")).enabled(on).show(ui).clicked();
    Checkbox::new(Bind::bound(&mut *new_window)).label(tl!("Open in a new window").to_owned()).enabled(on).show(ui);
    browse
}

/// The path a link in the document at `document` names `chosen` by: relative to the document's
/// folder, with `/` separators. A file outside that folder, or one whose path a link cannot
/// hold ([`LaunchTarget::new`]), gives the reason instead; nothing is shortened or renamed.
fn relative_link_path(document: &Path, chosen: &Path) -> Result<String, String> {
    let outside = || tl!("The file wasn't set. Choose a PDF file in this document's folder, or in a folder inside it.").to_string();
    let folder = document.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let relative = match chosen.strip_prefix(folder) {
        Ok(relative) => relative.to_path_buf(),
        // The same folder can be written two ways (a relative document path, letter case on
        // Windows, a linked folder), so compare where both really are.
        Err(_) => {
            let (Ok(folder), Ok(chosen)) = (folder.canonicalize(), chosen.canonicalize()) else { return Err(outside()) };
            chosen.strip_prefix(folder).map_err(|_| outside())?.to_path_buf()
        }
    };
    let unnameable = || {
        tl!("The file wasn't set. A link can name a PDF file only if its name and folders use the letters A to Z, digits, . _ - and space, none starts with -, and the whole path is at most 255 characters.")
            .to_string()
    };
    let mut parts = Vec::new();
    for part in relative.components() {
        let Component::Normal(name) = part else { return Err(outside()) };
        parts.push(name.to_str().ok_or_else(unnameable)?);
    }
    let path = parts.join("/");
    LaunchTarget::new(&path, None).map_err(|_| unnameable())?;
    Ok(path)
}

/// What the attached-file rows of the Link Action group show.
struct EmbeddedAt<'a> {
    /// The document's attached files.
    attachments: &'a [AttachmentChoice],
    /// Why the draft cannot be accepted, when it is this action and cannot.
    hint: Option<&'a str>,
    /// Whether this action is the one chosen.
    on: bool,
}

/// The attached file and page rows of the Link Action group.
fn embedded_rows(ui: &mut egui::Ui, at: &EmbeddedAt<'_>, chosen: &mut usize, page: &mut usize) {
    if at.attachments.is_empty() {
        Field::new(tl!("Attached file").to_string())
            .help(Help::Text(tl!("This document has no attachments.").to_string().into()))
            .show(ui, |_, _| {});
        return;
    }
    let rows = at.attachments.iter().enumerate().map(|(i, a)| (i, a.key.clone())).collect();
    if let Some(i) = select_row(ui, tl!("Attached file").to_string(), *chosen, rows, at.on) {
        *chosen = i;
    }
    let mut field = Field::new(tl!("Page in the attached file").to_string()).enabled(at.on);
    if let Some(why) = at.hint {
        field = field.help(Help::Text(why.to_string().into()));
    }
    field.show(ui, |ui, _| {
        let edit = NumberField::new(tl!("Page in the attached file").to_string(), Bind::given(Some(*page as f64)))
            .range(1.0..=f64::from(MAX_EMBEDDED_PAGE))
            .step(1.0)
            .enabled(at.on)
            .show(ui);
        if let Some(n) = edit.edit.events.landed().cloned().flatten() {
            *page = (n.round().max(1.0) as usize).min(MAX_EMBEDDED_PAGE as usize);
        }
    });
}

/// Whether a typed web address is one a link can take.
fn draft_ok_url(url: &str) -> bool {
    url.trim().len() > 3 && url.trim() != "https://"
}

impl StackDialog for LinkPropsDialog {
    type Result = LinkAnswer;

    fn id(&self) -> DialogId {
        self.id
    }

    fn show(&mut self, ui: &mut egui::Ui, _: &DialogStack) -> Option<DialogResult<LinkAnswer>> {
        let title = if self.draft.index.is_some() { tl!("Link Properties") } else { tl!("Create Link") };
        let LinkPropsDialog { draft, pages, base, threads, open, colour_request, recent, browse_request, file_note, .. } = self;
        let has_threads = !threads.is_empty();
        let reason = ok_reason(draft, has_threads);
        let form = FormDialog::new(title.to_string(), Bind::bound(&mut *draft)).opened(Bind::bound(open)).ok_reason(reason);
        let cx = ActionCx { pages: *pages, base: base.as_deref(), threads: threads.as_slice(), file_note: file_note.as_ref() };
        let mut choose = None;
        let shown = form.show(ui, |ui, _, d| {
            appearance(ui, d, colour_request, recent);
            if action(ui, d, &cx, browse_request) {
                choose = Some(Box::new(d.clone()));
            }
            draft_ok(d, has_threads)
        });
        if let Some(draft) = choose {
            return Some(DialogResult::Ok(LinkAnswer::ChooseView(draft)));
        }
        match (shown.accepted, shown.closed) {
            (Some(d), _) => Some(DialogResult::Ok(LinkAnswer::Edit(Box::new(edit_for(&d))))),
            (None, Some(_)) => Some(DialogResult::Cancel),
            (None, None) => None,
        }
    }

    fn key(&self) -> Option<&str> {
        Some("linkProps")
    }
}

impl PdfCraftApp {
    /// Open Link Properties for a new link area or an existing link.
    pub(crate) fn open_link_props(&mut self, page: usize, rect: Option<[f64; 4]>, index: Option<usize>) {
        let Some((_, id)) = self.active_ids() else { return };
        let existing = index.and_then(|i| self.session.get(id).and_then(|d| d.links().iter().find(|l| l.page == page && l.index == i).cloned()));
        let draft = match (existing, self.session.get(id)) {
            (Some(l), Some(doc)) => existing_draft(doc, &l, page, index),
            _ => LinkDraft { page, rect: rect.unwrap_or_default(), ..LinkDraft::default() },
        };
        let (pages, base, threads) =
            self.session.get(id).map_or((1, None, Vec::new()), |d| (d.info.pages.len(), d.info.uri_base.clone(), thread_choices(d)));
        // Properties opened afresh replace a view still being chosen.
        if let Some(view) = self.active.and_then(|i| self.views.get_mut(i)) {
            view.session.links.picking = None;
        }
        crate::dialogs::host::open(self, LinkPropsDialog::new(draft, pages, base, threads, self.recent_colours.clone()));
    }

    /// One pass of Link Properties for the app: opens the colour picker the Color row asked for, and
    /// applies the edit OK answered.
    // PLAN: pdf-hub-w2's `dialogs/host.rs::results` calls `app.link_props_pass(ctx)`; the pass needs no context, so it calls it without.
    pub(crate) fn link_props_pass(&mut self, ctx: &egui::Context) {
        if let Some(request) = self.dialogs.get_mut::<LinkPropsDialog>().and_then(|d| d.take_colour_request()) {
            self.open_colour_picker(PickerHost::App, request, |app: &mut PdfCraftApp, _: &egui::Context, picked: Srgba| {
                if let Some(d) = app.dialogs.get_mut::<LinkPropsDialog>() {
                    d.set_colour(to_rgb(picked));
                }
            });
        }
        if let Some(link) = self.dialogs.get_mut::<LinkPropsDialog>().and_then(|d| d.take_browse_request()) {
            self.browse_link_file(ctx, link);
        }
        match self.dialogs.take::<LinkPropsDialog>() {
            Some(DialogResult::Ok(LinkAnswer::Edit(edit))) => {
                self.apply_edit(ctx, *edit);
            }
            Some(DialogResult::Ok(LinkAnswer::ChooseView(draft))) => {
                if let Some(view) = self.active.and_then(|i| self.views.get_mut(i)) {
                    view.session.links.picking = Some(draft);
                    announce(ctx, tl!("Scroll and zoom to the view, then choose Set link view").to_string(), Politeness::Polite);
                }
            }
            _ => {}
        }
        self.finish_link_view(ctx);
    }

    /// Link Properties ▸ Browse…: ask for the PDF file `link` is to open. The answer fills the
    /// dialog's path field; only OK changes the document.
    fn browse_link_file(&mut self, ctx: &egui::Context, link: ObjRef) {
        let Some((_, id)) = self.active_ids() else { return };
        let Some(path) = self.session.get(id).and_then(|d| d.path.clone()) else {
            let why = tl!("Save this document first: the link names the file from the document's folder.").to_string();
            self.link_file_browsed(ctx, link, Err(why));
            return;
        };
        let mut request = PickRequest::open("link.file").title(tl!("Choose a PDF file to open").to_string()).filter("PDF", &["pdf"]);
        if let Some(folder) = Path::new(&path).parent().filter(|p| !p.as_os_str().is_empty()) {
            request = request.default_directory(folder.to_path_buf());
        }
        let target = self.pick_target(Some(id));
        self.pick_first(request, target, move |app, ctx, chosen| {
            // Where the document is now: it may have been saved elsewhere meanwhile.
            let Some(path) = app.session.get(id).and_then(|d| d.path.clone()) else { return };
            app.link_file_browsed(ctx, link, relative_link_path(Path::new(&path), &chosen));
        });
    }

    /// Hands Browse…'s answer to Link Properties, if it is still open for `link`, and says it.
    fn link_file_browsed(&mut self, ctx: &egui::Context, link: ObjRef, answer: Result<String, String>) {
        let said = match &answer {
            Ok(file) => crate::i18n::fmt(tl!("File to open: {file}"), &[("file", file)]).to_string(),
            Err(why) => why.clone(),
        };
        if self.dialogs.get_mut::<LinkPropsDialog>().is_some_and(|d| d.browsed(link, answer)) {
            announce(ctx, said, Politeness::Polite);
            ctx.request_repaint();
        }
    }

    /// Reopens Link Properties once the view bar is answered, with the view on screen when it was taken.
    fn finish_link_view(&mut self, ctx: &egui::Context) {
        let Some(view) = self.active.and_then(|i| self.views.get_mut(i)) else { return };
        let Some(take) = view.session.links.picked.take() else { return };
        let Some(mut draft) = view.session.links.picking.take() else { return };
        let Some(doc) = self.session.get(view.id) else { return };
        // An undo or delete while scrolling may have taken the link away, or moved another into its place.
        let gone = draft.index.is_some_and(|index| !doc.links().iter().any(|l| l.page == draft.page && l.index == index && l.obj == draft.obj));
        if gone {
            self.notify_tr("The link changed while the view was being chosen: open its properties again");
            return;
        }
        if take {
            if let Some((page, [left, top], percent)) = view.shown_view(&doc.info) {
                draft.kind = LinkKind::Page;
                draft.preserve_action = false;
                draft.target = page + 1;
                draft.zoom = LinkZoom::View { left, top, percent };
            } else {
                self.notify_tr("That view could not be read: scroll to a page and try again");
                return;
            }
        }
        let (pages, base, threads) = (doc.info.pages.len(), doc.info.uri_base.clone(), thread_choices(doc));
        crate::dialogs::host::open(self, LinkPropsDialog::new(*draft, pages, base, threads, self.recent_colours.clone()));
        ctx.request_repaint();
    }

    /// Create links from URLs in the text of every page.
    pub fn links_from_urls(&mut self, ctx: &egui::Context) {
        let Some((_, id)) = self.active_ids() else { return };
        let found = self.session.find_urls(id);
        if found.is_empty() {
            self.notify_tr("No unlinked web addresses were found in the text");
            return;
        }
        let n = found.len();
        if self.apply_edit(ctx, Edit::AddLinks { links: found, style: LinkStyle::default() }) {
            if n == 1 {
                self.notify_tr("Created 1 link");
            } else {
                self.notify_fmt("Created {n} links", &[("n", &n.to_string())]);
            }
        }
    }

    /// Remove every link in the active document.
    pub fn remove_all_links(&mut self, ctx: &egui::Context) {
        let Some((_, id)) = self.active_ids() else { return };
        let count = self.session.get(id).map_or(0, |d| d.links().len());
        if count == 0 {
            self.notify_tr("No links to remove");
            return;
        }
        if self.apply_edit(ctx, Edit::RemoveLinks { pages: None }) {
            if count == 1 {
                self.notify_tr("Removed 1 link");
            } else {
                self.notify_fmt("Removed {n} links", &[("n", &count.to_string())]);
            }
        }
    }
}

/// The article threads of `doc`, for the Link Action group to choose among.
fn thread_choices(doc: &pdfcraft_engine::Document) -> Vec<ThreadChoice> {
    doc.article_threads()
        .threads
        .into_iter()
        .map(|t| ThreadChoice {
            label: t
                .title
                .filter(|title| !title.trim().is_empty())
                .unwrap_or_else(|| crate::i18n::fmt(tl!("Article {n}"), &[("n", &(t.index + 1).to_string())])),
            index: t.index,
            beads: t.beads,
        })
        .collect()
}

/// The attached files of `doc` that are in its `/EmbeddedFiles`, for the Link Action group to choose among.
fn attachment_choices(doc: &pdfcraft_engine::Document) -> Vec<AttachmentChoice> {
    let pdf = |s: &str| s.to_lowercase().ends_with(".pdf");
    doc.info
        .attachments
        .iter()
        .filter_map(|a| match &a.source {
            pdfcraft_render::AttachmentSource::Document { key } => Some(AttachmentChoice { key: key.clone(), pdf: pdf(&a.name) || pdf(key) }),
            pdfcraft_render::AttachmentSource::Annotation { .. } => None,
        })
        .collect()
}

/// The draft of an existing link: its page or web address, and, for an article, menu item or file
/// action the dialog edits, that action. Any other action is kept as it is.
fn existing_draft(doc: &pdfcraft_engine::Document, l: &LinkItem, page: usize, index: Option<usize>) -> LinkDraft {
    let mut d = LinkDraft {
        page,
        rect: l.rect,
        index,
        obj: l.obj,
        preserve_action: matches!(l.action, LinkAction::Other(_)),
        kind: if matches!(l.action, LinkAction::Uri(_)) { LinkKind::Web } else { LinkKind::Page },
        url: match &l.action {
            LinkAction::Uri(u) => u.clone(),
            _ => "https://".into(),
        },
        target: match l.action {
            LinkAction::Page { page, .. } => page + 1,
            _ => 1,
        },
        zoom: match l.action {
            LinkAction::Page { zoom, .. } => zoom,
            _ => LinkZoom::FitPage,
        },
        current: Some(l.action.clone()),
        attachments: attachment_choices(doc),
        style: l.style,
        ..LinkDraft::default()
    };
    if let (LinkAction::Other(name), Some(obj)) = (&l.action, l.obj) {
        read_object_action(doc, obj, name, &mut d);
    }
    d
}

/// Takes the link's article, menu item or file action (`name` is its `/S`) into the draft, when the
/// dialog can edit it as it stands; otherwise the draft keeps the action as it is.
fn read_object_action(doc: &pdfcraft_engine::Document, obj: ObjRef, name: &str, d: &mut LinkDraft) {
    match name {
        "Thread" => {
            let read = doc.link_thread_action(obj);
            if let (true, false, Some(thread)) = (read.settable, read.remote, read.thread) {
                d.preserve_action = false;
                d.kind = LinkKind::Thread;
                d.thread = thread;
                d.bead = read.bead.map_or(0, |b| b + 1);
                d.current_thread = Some((thread, read.bead));
            }
        }
        "Named" => {
            let read = doc.link_named_action(obj);
            let at = read.name.as_deref().and_then(|n| SAFE_MENU_NAMES.iter().position(|safe| *safe == n));
            if let (true, true, Some(at)) = (read.settable, read.safe, at) {
                d.preserve_action = false;
                d.kind = LinkKind::Menu;
                d.menu = at;
                d.current_menu = Some(at);
            }
        }
        "Sound" | "Movie" | "Rendition" | "RichMediaExecute" => {
            let read = doc.link_media_action(obj);
            if let (true, true, Some(kind)) = (read.settable, read.is_media, read.kind) {
                d.media = Some(kind);
            }
        }
        "Launch" => {
            let read = doc.link_launch_action(obj);
            if let (true, false, Some(file)) = (read.settable, read.url, read.file.clone())
                && LaunchTarget::new(&file, None).is_ok()
            {
                let new_window = read.new_window.unwrap_or(false);
                d.preserve_action = false;
                d.kind = LinkKind::File;
                d.current_file = Some((file.clone(), new_window));
                d.file = file;
                d.new_window = new_window;
            }
        }
        "GoToE" => read_embedded(doc, obj, d),
        _ => {}
    }
}

/// Takes the link's go-to-an-attached-file action into the draft, when it is one the dialog writes:
/// a page of a PDF attachment of this document, named by its key, and nothing else in it.
fn read_embedded(doc: &pdfcraft_engine::Document, obj: ObjRef, d: &mut LinkDraft) {
    let read = doc.link_embedded_action(obj);
    let (Some(name), Some(page)) = (read.embedded_file.as_deref(), read.destination_page) else { return };
    let shaped = read.settable
        && read.exact
        && read.is_goto_embedded
        && read.has_target
        && read.relationship.as_deref() == Some("C")
        && !read.has_annotation_target
        && !read.has_nested_target
        && read.file_kind.is_none()
        && read.destination_kind == Some("array");
    let at = d.attachments.iter().position(|a| a.pdf && a.key == name);
    let page = usize::try_from(page).ok().filter(|p| (1..=MAX_EMBEDDED_PAGE as usize).contains(p));
    if let (true, Some(at), Some(page)) = (shaped, at, page) {
        d.preserve_action = false;
        d.kind = LinkKind::Embedded;
        d.embedded = at;
        d.embedded_page = page;
        d.current_embedded = Some((name.to_string(), page));
    }
}

/// The action a confirmed web or page draft sets.
fn action_for(d: &LinkDraft) -> LinkAction {
    if d.kind == LinkKind::Web {
        LinkAction::Uri(d.url.trim().to_string())
    } else {
        LinkAction::Page { page: d.target.saturating_sub(1), zoom: d.zoom }
    }
}

/// The edit that sets the article, menu item or file action a confirmed draft of an existing link
/// has, with the name of its undo step, when it differs from the one the link had.
fn object_action_edit(d: &LinkDraft) -> Option<(&'static str, Edit)> {
    let link = d.obj?;
    if d.preserve_action {
        return (d.media.is_some() && d.remove_media).then_some(("Remove link media action", Edit::RemoveLinkMediaAction { link }));
    }
    match d.kind {
        LinkKind::Web | LinkKind::Page => None,
        LinkKind::Thread => {
            let target = ThreadTarget::new(d.thread, d.bead.checked_sub(1)).ok()?;
            (d.current_thread != Some((target.thread(), target.bead())))
                .then_some(("Set link article action", Edit::SetLinkThreadAction { link, target: Some(target) }))
        }
        LinkKind::Menu => {
            let target = NamedTarget::new(SAFE_MENU_NAMES.get(d.menu)?).ok()?;
            (d.current_menu != Some(d.menu)).then_some(("Set link menu action", Edit::SetLinkNamedAction { link, target: Some(target) }))
        }
        LinkKind::File => {
            let file = d.file.trim();
            let target = LaunchTarget::new(file, Some(d.new_window)).ok()?;
            (d.current_file.as_ref() != Some(&(file.to_string(), d.new_window)))
                .then_some(("Set link file action", Edit::SetLinkLaunchAction { link, target: Some(target) }))
        }
        LinkKind::Embedded => {
            let target = embedded_target(d)?;
            let now = (target.name().to_string(), d.embedded_page);
            (d.current_embedded.as_ref() != Some(&now))
                .then_some(("Set link attached-file action", Edit::SetLinkEmbeddedAction { link, target: Some(target) }))
        }
    }
}

/// The edit for a confirmed draft: one undo step, whatever it changes of the link.
pub(crate) fn edit_for(d: &LinkDraft) -> Edit {
    match d.index {
        None => Edit::AddLink { page: d.page, rect: d.rect, action: action_for(d), style: d.style },
        Some(index) => {
            let by_value = matches!(d.kind, LinkKind::Web | LinkKind::Page) && !d.preserve_action;
            let set = Edit::SetLink {
                page: d.page,
                index,
                rect: None,
                action: by_value.then(|| action_for(d)).filter(|a| d.current.as_ref() != Some(a)),
                style: Some(d.style),
            };
            match object_action_edit(d) {
                Some((label, edit)) => Edit::Batch { label: label.into(), edits: vec![set, edit] },
                None => set,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LinkDraft, LinkKind, address_warning, edit_for, zoom_label};
    use pdfcraft_engine::{Edit, LinkAction, LinkStyle, LinkZoom};

    #[test]
    fn a_relative_address_the_base_uri_completes_is_not_warned_about() {
        assert!(address_warning("page.html", None).is_some());
        assert!(address_warning("page.html", Some("https://example.org/docs/")).is_none());
    }

    fn draft(current: LinkAction) -> LinkDraft {
        LinkDraft {
            index: Some(3),
            preserve_action: matches!(current, LinkAction::Other(_)),
            kind: LinkKind::Page,
            url: String::new(),
            current: Some(current),
            ..LinkDraft::default()
        }
    }

    #[test]
    fn appearance_edit_preserves_an_existing_unsupported_action() {
        let style = LinkStyle::default();
        let draft = draft(LinkAction::Other("named destination".into()));
        assert_eq!(edit_for(&draft), Edit::SetLink { page: 0, index: 3, rect: None, action: None, style: Some(style) });
    }

    #[test]
    fn a_browsed_file_is_named_from_the_documents_folder_or_refused() {
        let folder = std::env::temp_dir().join("matter");
        let document = folder.join("brief.pdf");
        let named = |chosen: &std::path::Path| super::relative_link_path(&document, chosen);
        assert_eq!(named(&folder.join("Exhibit A.pdf")).as_deref(), Ok("Exhibit A.pdf"));
        assert_eq!(named(&folder.join("exhibits").join("b.pdf")).as_deref(), Ok("exhibits/b.pdf"));
        // Elsewhere, climbing out, or a name a link cannot hold: no path, never a shortened one.
        for refused in [
            std::env::temp_dir().join("other.pdf"),
            folder.join("..").join("other.pdf"),
            folder.join("Exhibit (signed).pdf"),
            folder.join("notes.txt"),
            folder.join("x".repeat(300) + ".pdf"),
        ] {
            assert!(named(&refused).is_err(), "{}", refused.display());
        }
    }

    #[test]
    fn only_a_changed_destination_is_rewritten() {
        // A page view the dialog shows as it is: OK leaves the destination (and its position) alone.
        let mut d = draft(LinkAction::Page { page: 0, zoom: LinkZoom::Percent(200.0) });
        d.zoom = LinkZoom::Percent(200.0);
        assert!(matches!(edit_for(&d), Edit::SetLink { action: None, .. }));
        d.zoom = LinkZoom::FitWidth;
        assert!(matches!(edit_for(&d), Edit::SetLink { action: Some(LinkAction::Page { page: 0, zoom: LinkZoom::FitWidth }), .. }));
        d.zoom = LinkZoom::Percent(200.0);
        d.target = 2;
        assert!(matches!(edit_for(&d), Edit::SetLink { action: Some(LinkAction::Page { page: 1, .. }), .. }));
    }

    fn with_object(kind: LinkKind) -> LinkDraft {
        LinkDraft {
            index: Some(0),
            obj: Some(pdfcraft_cos::ObjRef::new(9, 0)),
            kind,
            current: Some(LinkAction::Uri("http://x.test".into())),
            ..LinkDraft::default()
        }
    }

    /// The edits of the one undo step a confirmed draft makes: the link's own, then the object action.
    fn steps(d: &LinkDraft) -> Vec<Edit> {
        match edit_for(d) {
            Edit::Batch { edits, .. } => edits,
            one => vec![one],
        }
    }

    #[test]
    fn an_article_action_is_one_step_with_the_link_and_names_its_bead_from_one() {
        let mut d = with_object(LinkKind::Thread);
        d.thread = 1;
        d.bead = 2;
        let edits = steps(&d);
        assert!(matches!(edits[0], Edit::SetLink { action: None, .. }), "the web address is left for the article action to replace");
        let Some(Edit::SetLinkThreadAction { target: Some(t), .. }) = edits.get(1) else { panic!("{edits:?}") };
        assert_eq!((t.thread(), t.bead()), (1, Some(1)), "the dialog counts beads from 1, the file from 0");
        d.bead = 0;
        let edits = steps(&d);
        let Some(Edit::SetLinkThreadAction { target: Some(t), .. }) = edits.get(1) else { panic!("{edits:?}") };
        assert_eq!(t.bead(), None, "0 is the whole article");
        // An article action left as it was is not written again.
        d.current_thread = Some((1, None));
        assert!(matches!(edit_for(&d), Edit::SetLink { .. }));
    }

    #[test]
    fn a_menu_item_is_taken_from_the_safe_list_and_written_once() {
        let mut d = with_object(LinkKind::Menu);
        d.menu = 3;
        let edits = steps(&d);
        let Some(Edit::SetLinkNamedAction { target: Some(t), .. }) = edits.get(1) else { panic!("{edits:?}") };
        assert_eq!(t.name(), pdfcraft_engine::SAFE_MENU_NAMES[3]);
        d.current_menu = Some(3);
        assert!(matches!(edit_for(&d), Edit::SetLink { .. }), "unchanged: not written again");
        d.menu = 99;
        assert!(matches!(edit_for(&d), Edit::SetLink { .. }), "a position past the list writes nothing");
    }

    #[test]
    fn a_file_to_open_is_written_only_when_it_is_a_relative_pdf_path() {
        let mut d = with_object(LinkKind::File);
        d.file = " docs/other.pdf ".into();
        d.new_window = true;
        let edits = steps(&d);
        let Some(Edit::SetLinkLaunchAction { target: Some(_), .. }) = edits.get(1) else { panic!("{edits:?}") };
        for bad in ["", "/etc/passwd", "..\\x.pdf", "a.exe", "http://x.test/a.pdf"] {
            d.file = bad.into();
            assert!(matches!(edit_for(&d), Edit::SetLink { .. }), "{bad:?} is not written");
            assert!(!super::draft_ok(&d, true), "{bad:?} is not accepted");
        }
    }

    #[test]
    fn a_new_link_and_an_inline_link_have_no_object_to_hold_an_action() {
        let mut d = with_object(LinkKind::Menu);
        d.obj = None;
        assert!(matches!(edit_for(&d), Edit::SetLink { .. }));
        d.index = None;
        assert!(matches!(edit_for(&d), Edit::AddLink { .. }));
    }

    #[test]
    fn an_article_action_needs_a_thread_to_go_to() {
        let d = with_object(LinkKind::Thread);
        assert!(!super::draft_ok(&d, false));
        assert!(super::draft_ok(&d, true));
    }

    #[test]
    fn a_media_action_is_taken_out_only_when_asked_and_never_written() {
        let mut d = draft(LinkAction::Other("Sound".into()));
        d.obj = Some(pdfcraft_cos::ObjRef::new(9, 0));
        d.media = Some("sound");
        assert!(matches!(edit_for(&d), Edit::SetLink { action: None, .. }), "kept as it is");
        d.remove_media = true;
        let edits = steps(&d);
        assert!(matches!(edits.get(1), Some(Edit::RemoveLinkMediaAction { .. })), "{edits:?}");
        d.media = None;
        assert!(matches!(edit_for(&d), Edit::SetLink { .. }), "an action that is not media is not taken out by this");
    }

    fn attached(d: &mut LinkDraft) {
        d.attachments =
            vec![super::AttachmentChoice { key: "notes.txt".into(), pdf: false }, super::AttachmentChoice { key: "inner.pdf".into(), pdf: true }];
        d.embedded = 1;
        d.embedded_page = 3;
    }

    #[test]
    fn an_attached_file_page_is_one_step_with_the_link_and_counts_from_one() {
        let mut d = with_object(LinkKind::Embedded);
        attached(&mut d);
        let edits = steps(&d);
        assert!(matches!(edits[0], Edit::SetLink { action: None, .. }), "the web address is left for the attached-file action to replace");
        let Some(Edit::SetLinkEmbeddedAction { target: Some(t), .. }) = edits.get(1) else { panic!("{edits:?}") };
        assert_eq!((t.name(), t.page()), ("inner.pdf", 3), "the dialog and the target both count pages from 1");
        // An action left as it was is not written again; a changed page is.
        d.current_embedded = Some(("inner.pdf".into(), 3));
        assert!(matches!(edit_for(&d), Edit::SetLink { .. }));
        d.embedded_page = 4;
        assert!(matches!(steps(&d).get(1), Some(Edit::SetLinkEmbeddedAction { .. })));
    }

    #[test]
    fn an_attached_file_is_written_only_when_it_is_a_pdf_the_engine_takes() {
        let mut d = with_object(LinkKind::Embedded);
        assert!(!super::draft_ok(&d, true), "a document with no attachments has nothing to go to");
        assert!(matches!(edit_for(&d), Edit::SetLink { .. }));
        attached(&mut d);
        assert!(super::draft_ok(&d, true));
        d.embedded = 0;
        assert!(!super::draft_ok(&d, true), "an attachment that is not a PDF is refused");
        assert!(super::embedded_problem(&d).is_some());
        assert!(matches!(edit_for(&d), Edit::SetLink { .. }));
        d.embedded = 1;
        for page in [0, pdfcraft_engine::MAX_EMBEDDED_PAGE as usize + 1] {
            d.embedded_page = page;
            assert!(!super::draft_ok(&d, true), "page {page} is refused");
            assert!(matches!(edit_for(&d), Edit::SetLink { .. }), "page {page} writes nothing");
        }
        d.embedded_page = 1;
        d.attachments[1].key = "a/b.pdf".into();
        assert!(!super::draft_ok(&d, true), "a name the engine refuses is not accepted");
        assert!(matches!(edit_for(&d), Edit::SetLink { .. }));
    }

    #[test]
    fn a_zoom_label_stays_short_for_any_factor() {
        assert_eq!(zoom_label(LinkZoom::Percent(200.0)), "200%");
        // The destination's own zoom, past what PdfCraft writes, is shown as it is.
        assert_eq!(zoom_label(LinkZoom::Percent(10000.0)), "10000%");
        assert_eq!(zoom_label(LinkZoom::Percent(f64::MAX)), "1.8e308%");
        // A fractional zoom keeps its places instead of rounding to 0%.
        assert_eq!(zoom_label(LinkZoom::Percent(0.5)), "0.5%");
        assert_eq!(zoom_label(LinkZoom::Percent(62.5)), "62.5%");
        assert_eq!(zoom_label(LinkZoom::Percent(33.333)), "33.33%");
        assert_eq!(zoom_label(LinkZoom::Percent(0.001)), "1.0e-3%");
    }
}
