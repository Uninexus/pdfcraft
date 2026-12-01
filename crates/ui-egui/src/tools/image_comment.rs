//! Add an image as a comment: a picture from a file or the clipboard, put where the user says, and
//! selected, to be moved and resized like any comment. Nothing is added to the custom stamp library.
//!
//! From the page's menu the place is where the menu was opened. From the commands and the Add
//! comments rows the picture first waits ([`PendingPicture`]): a click on a page puts it there, a
//! marker takes the arrows and Enter (it starts at the middle of the current page), and Escape or a
//! right-click lets it go, and so does choosing a tool, Organize pages or full screen. When the
//! command runs with no page view to point at (Organize pages, full screen) the picture goes in the
//! middle of the current page at once.

use std::sync::Arc;

use craft::host::{PickRequest, Picked};
use pdfcraft_engine::{Edit, MarkFile};

use crate::PdfCraftApp;

/// The largest picture file taken.
const MAX_IMAGE_BYTES: usize = 32 << 20;

/// The picture formats offered.
const FORMATS: [&str; 9] = ["png", "jpg", "jpeg", "tif", "tiff", "gif", "bmp", "jp2", "jpx"];

/// A page (0-based) and a user-space point on it where the picture goes; `None` leaves the choice
/// to the user.
type Place = Option<(usize, [f64; 2])>;

/// A picture waiting for its place on the page.
pub(crate) struct PendingPicture {
    name: String,
    bytes: Arc<Vec<u8>>,
    /// The place chosen by a click or the marker, taken by the app after the pass.
    pub(crate) at: Place,
    /// The marker has stood once: it started at the page's middle, and later follows the reader.
    pub(crate) marked: bool,
}

impl PdfCraftApp {
    /// Comment ▸ Add an image, or the page menu's: ask for the picture file.
    pub(crate) fn pick_image_comment(&mut self, at: Place) {
        // A point chosen on a page holds only while that document is in front and unedited.
        let target = at.and_then(|_| self.pick_target(self.active_ids().map(|(_, id)| id)));
        let request = PickRequest::open("comment.image").title(tl!("Choose a picture for the comment")).filter(tl!("Image"), &FORMATS);
        self.pick_file(request, target, move |app, ctx, picked| match picked {
            Picked::Paths(paths) => {
                let Some(path) = paths.into_iter().next() else { return };
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                // The size is checked before the file is read into memory.
                let read =
                    std::fs::metadata(&path).and_then(|m| if m.len() > MAX_IMAGE_BYTES as u64 { Ok(None) } else { std::fs::read(&path).map(Some) });
                match read {
                    Ok(Some(bytes)) => app.add_image_comment(ctx, name, bytes, at),
                    Ok(None) => app.image_comment_too_large(&name),
                    Err(e) => app.notify_fmt("Couldn't read {name}: {e}", &[("name", &name), ("e", &e.to_string())]),
                }
            }
            Picked::Contents(files) => {
                if let Some((name, bytes)) = files.into_iter().next() {
                    app.add_image_comment(ctx, name, bytes, at);
                }
            }
            _ => {}
        });
    }

    /// Comment ▸ Add the clipboard picture, or the page menu's: a screenshot copied elsewhere.
    pub(crate) fn image_comment_from_clipboard(&mut self, ctx: &egui::Context, at: Place) {
        let Some(image) = self.clipboard.read_image().ok().flatten() else {
            self.notify_tr("The clipboard has no picture");
            return;
        };
        match crate::create_ui::png_from_rgba(image.width as usize, image.height as usize, &image.rgba) {
            Ok(png) => self.add_image_comment(ctx, "Clipboard.png".to_string(), png, at),
            Err(e) => self.notify(e),
        }
    }

    fn image_comment_too_large(&mut self, name: &str) {
        self.notify_fmt("{file} is too large for a comment (at most {n} MB)", &[("file", name), ("n", &(MAX_IMAGE_BYTES >> 20).to_string())]);
    }

    /// Put the picture where `at` says, or else let it wait for the user to choose.
    fn add_image_comment(&mut self, ctx: &egui::Context, name: String, bytes: Vec<u8>, at: Place) {
        if bytes.len() > MAX_IMAGE_BYTES {
            self.image_comment_too_large(&name);
            return;
        }
        let Some((i, id)) = self.active_ids() else { return };
        let bytes = Arc::new(bytes);
        let Some(doc) = self.session.get(id) else { return };
        let Some(view) = self.views.get_mut(i) else { return };
        // A refused document goes straight to the edit, which says why.
        if at.is_some() || view.organize || view.presenting() || !doc.allows_annotation() {
            self.put_image_comment(ctx, i, name, bytes, at);
            return;
        }
        let page = view.current();
        let Some(c) = doc.info.pages.get(page).map(|p| p.crop) else { return };
        let (x, y) = ((c[0] + c[2]) / 2.0, (c[1] + c[3]) / 2.0);
        // Show the page's middle, where Enter puts the picture.
        view.session.pending_page = Some((page, Some([x, y, x, y])));
        view.session.comments.clear_selection();
        view.session.comments.paste = None;
        view.session.comments.picture = Some(PendingPicture { name, bytes, at: None, marked: false });
        view.session.take_focus = 2;
        // The waiting picture is what a click does now, so the tool in hand is put down: any
        // tool chosen from here on lets the picture go.
        self.quick_tool = crate::QuickTool::Select;
        self.notify_tr("Click where the picture goes, or move the marker with the arrow keys and press Enter; Escape lets it go");
        ctx.request_repaint();
    }

    /// Let go of every picture waiting for its place, and say so; false when none waited.
    pub(crate) fn drop_pending_pictures(&mut self) -> bool {
        let mut dropped = false;
        for view in &mut self.views {
            dropped |= view.session.comments.picture.take().is_some();
        }
        if dropped {
            self.notify_tr("The picture was not added");
        }
        dropped
    }

    /// A picture waits only while a click on a page would place it: another tool, full screen or
    /// Organize pages lets it go. Run after commands and before the pages take input.
    pub(crate) fn settle_pending_pictures(&mut self) {
        let away = self.quick_tool != crate::QuickTool::Select || self.full_screen();
        let mut dropped = false;
        for view in &mut self.views {
            if away || view.organize || view.presenting() {
                dropped |= view.session.comments.picture.take().is_some();
            }
        }
        if dropped {
            self.notify_tr("The picture was not added");
        }
    }

    /// Put the waiting picture of tab `i` where the user chose.
    pub(crate) fn place_pending_picture(&mut self, ctx: &egui::Context, i: usize, picture: PendingPicture) {
        self.put_image_comment(ctx, i, picture.name, picture.bytes, picture.at);
    }

    /// Put the picture on a page of tab `i` as a stamp comment, and select it; with no `at`, in the
    /// middle of the current page.
    fn put_image_comment(&mut self, ctx: &egui::Context, i: usize, name: String, bytes: Arc<Vec<u8>>, at: Place) {
        let Some((id, current)) = self.views.get(i).map(|v| (v.id, v.current())) else { return };
        let page = at.map_or(current, |(page, _)| page);
        let Some(c) = self.session.get(id).and_then(|d| d.info.pages.get(page)).map(|p| p.crop) else { return };
        let middle = [(f64::from(c[0]) + f64::from(c[2])) / 2.0, (f64::from(c[1]) + f64::from(c[3])) / 2.0];
        let title = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem).to_string();
        // The picture keeps its own size, up to the stamp's limit.
        let edit = Edit::AddImageComment {
            page,
            at: at.map_or(middle, |(_, point)| point),
            name: title,
            file: MarkFile { name, bytes, page: 0 },
            author: self.comment_prefs.author.clone(),
        };
        if !self.apply_edit(ctx, edit) {
            return;
        }
        let added = self.session.get(id).and_then(|d| d.info.annotations.iter().filter(|a| a.page == page).max_by_key(|a| a.index));
        if let (Some((index, rect)), Some(view)) = (added.map(|a| (a.index, a.rect)), self.views.get_mut(i)) {
            self.quick_tool = crate::QuickTool::Select;
            view.session.comments.select_only((page, index));
            // The page's middle can be off the screen: show what was added. A place chosen on
            // the page is on screen already, and the view stays where it is.
            if at.is_none() {
                view.session.pending_page = Some((page, Some(rect)));
            }
        }
    }
}
