//! Add an image as a comment: a picture from a file or the clipboard, put in the middle of the
//! current page and selected, to be moved and resized like any comment. Nothing is added to the
//! custom stamp library.

use std::sync::Arc;

use craft::host::{PickRequest, Picked};
use pdfcraft_engine::{Edit, MarkFile};

use crate::PdfCraftApp;

/// The largest picture file taken.
const MAX_IMAGE_BYTES: usize = 32 << 20;

/// The picture formats offered.
const FORMATS: [&str; 9] = ["png", "jpg", "jpeg", "tif", "tiff", "gif", "bmp", "jp2", "jpx"];

impl PdfCraftApp {
    /// Comment ▸ Add an image: ask for the picture file.
    pub(crate) fn pick_image_comment(&mut self) {
        let request = PickRequest::open("comment.image").title(tl!("Choose a picture for the comment")).filter(tl!("Image"), &FORMATS);
        self.pick_file(request, None, |app, ctx, picked| match picked {
            Picked::Paths(paths) => {
                let Some(path) = paths.into_iter().next() else { return };
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                // The size is checked before the file is read into memory.
                let read =
                    std::fs::metadata(&path).and_then(|m| if m.len() > MAX_IMAGE_BYTES as u64 { Ok(None) } else { std::fs::read(&path).map(Some) });
                match read {
                    Ok(Some(bytes)) => app.add_image_comment(ctx, name, bytes),
                    Ok(None) => app.image_comment_too_large(&name),
                    Err(e) => app.notify_fmt("Couldn't read {name}: {e}", &[("name", &name), ("e", &e.to_string())]),
                }
            }
            Picked::Contents(files) => {
                if let Some((name, bytes)) = files.into_iter().next() {
                    app.add_image_comment(ctx, name, bytes);
                }
            }
            _ => {}
        });
    }

    /// Comment ▸ Add the clipboard picture: a screenshot copied elsewhere.
    pub(crate) fn image_comment_from_clipboard(&mut self, ctx: &egui::Context) {
        let Some(image) = self.clipboard.read_image().ok().flatten() else {
            self.notify_tr("The clipboard has no picture");
            return;
        };
        match crate::create_ui::png_from_rgba(image.width as usize, image.height as usize, &image.rgba) {
            Ok(png) => self.add_image_comment(ctx, "Clipboard.png".to_string(), png),
            Err(e) => self.notify(e),
        }
    }

    fn image_comment_too_large(&mut self, name: &str) {
        self.notify_fmt("{file} is too large for a comment (at most {n} MB)", &[("file", name), ("n", &(MAX_IMAGE_BYTES >> 20).to_string())]);
    }

    /// Put the picture in the middle of the current page, as a stamp comment, and select it.
    pub(crate) fn add_image_comment(&mut self, ctx: &egui::Context, name: String, bytes: Vec<u8>) {
        if bytes.len() > MAX_IMAGE_BYTES {
            self.image_comment_too_large(&name);
            return;
        }
        let Some((i, id)) = self.active_ids() else { return };
        let page = self.views.get(i).map_or(0, |v| v.current());
        let Some(c) = self.session.get(id).and_then(|d| d.info.pages.get(page)).map(|p| p.crop) else { return };
        let (x, y) = ((f64::from(c[0]) + f64::from(c[2])) / 2.0, (f64::from(c[1]) + f64::from(c[3])) / 2.0);
        let title = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem).to_string();
        let edit = Edit::AddCustomStamp {
            page,
            // A point: the picture keeps its own size, up to the stamp's limit, centred on it.
            rect: [x, y, x, y],
            name: title,
            file: MarkFile { name, bytes: Arc::new(bytes), page: 0 },
            author: self.comment_prefs.author.clone(),
            line: None,
        };
        if !self.apply_edit(ctx, edit) {
            return;
        }
        let added = self.session.get(id).and_then(|d| d.info.annotations.iter().filter(|a| a.page == page).max_by_key(|a| a.index));
        if let (Some((index, rect)), Some(view)) = (added.map(|a| (a.index, a.rect)), self.views.get_mut(i)) {
            self.quick_tool = crate::QuickTool::Select;
            view.session.comments.select_only((page, index));
            // The page's middle can be off the screen: show what was added.
            view.session.pending_page = Some((page, Some(rect)));
        }
    }
}
