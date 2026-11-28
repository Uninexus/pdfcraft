//! Before signing: what in a document could make it look or behave differently later than it does
//! to the person signing it.

use pdfcraft_render::{DocInfo, LinkTarget};

/// Most names listed for one finding.
const MAX_NAMES: usize = 20;

/// Annotation kinds that play or run something rather than show a fixed picture.
const MEDIA: [&str; 5] = ["Screen", "Movie", "Sound", "RichMedia", "3D"];

/// One thing found. `id` is stable (tools); `wording` is English with a `{n}` hole for `count`.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub id: &'static str,
    pub wording: &'static str,
    pub count: usize,
    /// Which fields, layers, files or fonts, up to [`MAX_NAMES`].
    pub names: Vec<String>,
}

/// What there is to know about `info` before signing it; empty when none of it was found.
pub fn sign_preview(info: &DocInfo) -> Vec<Finding> {
    let mut found = Vec::new();
    let mut add = |id, wording, count: usize, mut names: Vec<String>| {
        if count > 0 {
            names.truncate(MAX_NAMES);
            found.push(Finding { id, wording, count, names });
        }
    };
    add("javascript", "The document has JavaScript, which can change what is shown", usize::from(info.has_javascript), Vec::new());
    add("xfa", "The form is an XFA form, laid out again by each viewer", usize::from(info.xfa.is_some()), Vec::new());
    let scripted: Vec<String> = info.fields.iter().filter(|f| f.has_actions).map(|f| f.name.clone()).collect();
    add("field_actions", "Form fields with actions: {n}", scripted.len(), scripted);
    let acting = info.links.iter().filter(|l| !matches!(l.target, LinkTarget::Page(..))).count();
    add("link_actions", "Links that do more than go to a page: {n}", acting, Vec::new());
    let media = info.annotations.iter().filter(|a| MEDIA.contains(&a.subtype.as_str())).count();
    add("media", "Sound, video or 3D content: {n}", media, Vec::new());
    let comments = info.annotations.len().saturating_sub(media);
    add("comments", "Comments, which others can still add to or hide: {n}", comments, Vec::new());
    let layers: Vec<String> = info.layers.iter().map(|l| l.name.clone()).collect();
    add("layers", "Layers, which can be shown or hidden: {n}", layers.len(), layers);
    let files: Vec<String> = info.attachments.iter().map(|a| a.name.clone()).collect();
    add("attachments", "Attached files, which are signed along but not shown: {n}", files.len(), files);
    let mut fonts: Vec<String> = info.fonts.iter().filter(|f| !f.embedded).map(|f| f.name.clone()).collect();
    fonts.sort();
    fonts.dedup();
    add("fonts_not_embedded", "Fonts not embedded, drawn with a substitute: {n}", fonts.len(), fonts);
    found
}
