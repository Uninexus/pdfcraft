//! Keyboard-only operation: the main workflows driven by keys alone (parity a11y.keyboard-only).

use std::sync::Arc;

use craft::host::{Picked, ScriptedFiles};
use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use pdfcraft_ui_egui::PdfCraftApp;

use crate::support;

type H = Harness<'static, PdfCraftApp>;

/// Three pages and two bookmarks, the second to the last page.
fn book() -> Vec<u8> {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /Outlines 6 0 R >>",
        "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 /MediaBox [0 0 300 400] >>",
        "<< /Type /Page /Parent 2 0 R >>",
        "<< /Type /Page /Parent 2 0 R >>",
        "<< /Type /Page /Parent 2 0 R >>",
        "<< /Type /Outlines /First 7 0 R /Last 8 0 R /Count 2 >>",
        "<< /Title (Start) /Parent 6 0 R /Next 8 0 R /Dest [3 0 R /Fit] >>",
        "<< /Title (Finish) /Parent 6 0 R /Prev 7 0 R /Dest [5 0 R /Fit] >>",
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    out
}

fn start(files: ScriptedFiles) -> H {
    let files = Arc::new(files);
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::app_with_files(files);
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app
    });
    h.run_steps(4);
    h
}

fn open(bytes: Vec<u8>) -> H {
    let mut h = start(ScriptedFiles::new());
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "book.pdf", None, bytes).unwrap();
    h.run_steps(8);
    h
}

fn key(h: &mut H, modifiers: Modifiers, key: Key) {
    h.key_press_modifiers(modifiers, key);
    h.run_steps(4);
}

fn press(h: &mut H, pressed: Key) {
    key(h, Modifiers::NONE, pressed);
}

fn command(h: &mut H, pressed: Key) {
    key(h, Modifiers::COMMAND, pressed);
}

fn type_text(h: &mut H, text: &str) {
    h.event(egui::Event::Text(text.into()));
    h.run_steps(4);
}

/// The focused control's role and name.
fn focused(h: &H) -> Option<(Role, String)> {
    h.query_by(|n| n.is_focused()).map(|n| (n.accesskit_node().role(), n.accesskit_node().label().unwrap_or_default()))
}

/// Presses Tab until the control with this role and name has the focus.
fn tab_to(h: &mut H, role: Role, name: &str) {
    for _ in 0..150 {
        press(h, Key::Tab);
        if focused(h).is_some_and(|(r, n)| r == role && n == name) {
            return;
        }
    }
    panic!("Tab never reached {role:?} {name:?}");
}

/// Runs the command the palette lists first for `query`.
fn palette(h: &mut H, query: &str) {
    command(h, Key::K);
    type_text(h, query);
    press(h, Key::Enter);
    h.run_steps(8);
}

fn dirty(h: &H) -> bool {
    let app = h.state();
    app.session.get(app.views[0].id).unwrap().dirty
}

fn zoom(h: &H) -> f64 {
    h.state().views[0].canvas_view().unwrap().zoom
}

/// Whether a ring is painted round the page view.
fn ringed(h: &H) -> bool {
    let view = h.state().views[0].viewport_rect();
    h.output().shapes.iter().any(|clipped| match &clipped.shape {
        egui::Shape::Rect(shape) => {
            shape.stroke.width > 0.0
                && shape.fill.a() == 0
                && (shape.rect.min - view.min).length() < 4.0
                && (shape.rect.max - view.max).length() < 4.0
        }
        _ => false,
    })
}

/// The command palette runs what it lists; every row used to be disabled while it was open.
#[test]
fn the_command_palette_runs_the_command_it_lists() {
    let mut h = open(book());
    let before = zoom(&h);
    palette(&mut h, "view.zoom.in");
    assert!(zoom(&h) > before, "{before} then {}", zoom(&h));
    assert!(!h.state().palette_open);
}

/// The page view shows a ring when keys bring the focus to it, and none after a click.
#[test]
fn the_page_view_shows_where_the_keyboard_is() {
    let mut h = open(book());
    assert!(!ringed(&h));
    tab_to(&mut h, Role::Canvas, "Pages");
    assert!(ringed(&h), "no ring round the focused page view");
    let at = h.state().views[0].viewport_rect().center();
    h.hover_at(at);
    h.drag_at(at);
    h.run_steps(2);
    h.drop_at(at);
    h.run_steps(4);
    assert!(!ringed(&h), "a click shows no ring");
}

#[test]
fn open_read_zoom_use_the_menu_and_a_tool_then_switch_tabs_and_save_by_keys() {
    let path = std::env::temp_dir().join(format!("pdfcraft-keys-{}.pdf", std::process::id()));
    std::fs::write(&path, book()).unwrap();
    let mut h = start(ScriptedFiles::answering([Picked::Paths(vec![path.clone()])]).with_file(&path, book()));

    // Open from Home.
    tab_to(&mut h, Role::Button, "Open…");
    press(&mut h, Key::Enter);
    assert!(support::step_until(&mut h, |h| h.state().active.is_some()), "nothing opened");
    h.run_steps(8);

    // Pages and zoom.
    tab_to(&mut h, Role::Canvas, "Pages");
    press(&mut h, Key::PageDown);
    assert_eq!(h.state().views[0].current(), 1);
    let before = zoom(&h);
    command(&mut h, Key::Plus);
    assert!(zoom(&h) > before);
    command(&mut h, Key::Minus);

    // The menu bar, and back to the page.
    press(&mut h, Key::F10);
    assert_eq!(focused(&h), Some((Role::MenuItem, "File".into())));
    press(&mut h, Key::ArrowRight);
    assert_eq!(focused(&h), Some((Role::MenuItem, "Edit".into())));
    press(&mut h, Key::ArrowDown);
    assert!(focused(&h).is_some_and(|(_, name)| name != "Edit"), "the menu opened on a row");
    press(&mut h, Key::Escape);
    press(&mut h, Key::Escape);

    // The Tools pane.
    tab_to(&mut h, Role::List, "All tools");
    press(&mut h, Key::ArrowDown);
    press(&mut h, Key::ArrowDown);
    press(&mut h, Key::ArrowDown);
    assert_eq!(focused(&h), Some((Role::ListItem, "Edit a PDF".into())));
    press(&mut h, Key::Enter);
    assert!(matches!(&h.state().left, pdfcraft_ui_egui::LeftPanel::Tool(id) if *id == "edit"));

    // Switch tabs and back, then save.
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "two.pdf", None, crate::control::fixture(2)).unwrap();
    h.run_steps(6);
    assert_eq!(h.state().active, Some(1));
    key(&mut h, Modifiers::CTRL, Key::Tab);
    assert_eq!(h.state().active, Some(0));
    command(&mut h, Key::S);
    h.run_steps(8);
    assert!(support::shown_notice(&h).is_some_and(|n| n.starts_with("Saved")), "{:?}", support::shown_notice(&h));
    let _ = std::fs::remove_file(path);
}

#[test]
fn comment_fill_a_form_and_use_the_side_panels_and_dialogs_by_keys() {
    // Bookmarks: the panel from the palette, a row by arrows and Enter.
    let mut h = open(book());
    palette(&mut h, "Bookmarks");
    tab_to(&mut h, Role::List, "Bookmarks");
    press(&mut h, Key::ArrowDown);
    press(&mut h, Key::ArrowDown);
    press(&mut h, Key::Enter);
    h.run_steps(20);
    assert_eq!(h.state().views[0].current(), 2);

    // A sticky note, written in the Comments panel.
    let mut h = open(book());
    palette(&mut h, "Comments");
    tab_to(&mut h, Role::TextInput, "Add a comment");
    type_text(&mut h, "By keyboard");
    press(&mut h, Key::Enter);
    h.run_steps(8);
    assert!(dirty(&h), "the note was added");
    press(&mut h, Key::Tab);
    assert!(focused(&h).is_some_and(|(role, name)| role == Role::TreeItem && name.contains("By keyboard")), "{:?}", focused(&h));

    // Highlight the selected text of a one-page document.
    let mut h = open(crate::control::fixture(1));
    support::settle(&mut h);
    command(&mut h, Key::A);
    support::settle(&mut h);
    palette(&mut h, "comment.highlight");
    assert!(dirty(&h), "the selection was highlighted");

    // A form: type in a field, Tab on, tick the box.
    let mut h = open(include_bytes!("../data/form.pdf").to_vec());
    tab_to(&mut h, Role::MultilineTextInput, "name");
    type_text(&mut h, "Ada");
    press(&mut h, Key::Tab);
    press(&mut h, Key::Space);
    let doc = h.state().session.get(h.state().views[0].id).unwrap();
    let value = |name: &str| doc.form.iter().find(|f| f.name == name).unwrap().value.clone();
    assert_eq!(value("name"), ["Ada"]);
    assert_eq!(value("agree"), ["Yes"]);

    // Preferences and Print open, take Tab, and close back to where the keyboard was.
    let mut h = open(book());
    tab_to(&mut h, Role::Canvas, "Pages");
    command(&mut h, Key::Comma);
    h.run_steps(8);
    assert_eq!(focused(&h), Some((Role::TextInput, "Search settings".into())));
    press(&mut h, Key::Tab);
    assert!(focused(&h).is_some());
    press(&mut h, Key::Escape);
    assert_eq!(focused(&h), Some((Role::Canvas, "Pages".into())));
    command(&mut h, Key::P);
    h.run_steps(8);
    assert_eq!(focused(&h), Some((Role::SpinButton, "Copies".into())));
    press(&mut h, Key::Escape);
    assert_eq!(focused(&h), Some((Role::Canvas, "Pages".into())));
}

/// Preferences opened with the title bar's button gives the keyboard back to that button.
#[test]
fn closing_preferences_returns_the_focus_to_its_opener() {
    let mut h = open(book());
    tab_to(&mut h, Role::Button, "Preferences…");
    press(&mut h, Key::Enter);
    h.run_steps(8);
    assert_eq!(focused(&h), Some((Role::TextInput, "Search settings".into())));
    press(&mut h, Key::Escape);
    h.run_steps(8);
    assert_eq!(focused(&h), Some((Role::Button, "Preferences…".into())));
}

/// Enter after typing a search in Preferences is not OK: the window stays open with the search.
#[test]
fn enter_in_the_preferences_search_keeps_the_window_open() {
    let mut h = open(book());
    command(&mut h, Key::Comma);
    h.run_steps(8);
    type_text(&mut h, "units");
    press(&mut h, Key::Enter);
    h.run_steps(8);
    assert!(h.query_by_role(Role::Dialog).is_some(), "Preferences closed");
    assert_eq!(focused(&h), Some((Role::TextInput, "Search settings".into())));
}

/// Select All of a continuous view of several pages, then a text markup tool, marks the text of every page.
#[test]
fn markup_after_select_all_marks_every_page() {
    for command_id in ["comment.highlight", "comment.underline", "comment.strikeout"] {
        let mut h = open(crate::control::fixture(3));
        support::settle(&mut h);
        command(&mut h, Key::A);
        support::settle(&mut h);
        palette(&mut h, command_id);
        support::settle(&mut h);
        let app = h.state();
        let mut pages: Vec<usize> = app.session.get(app.views[0].id).unwrap().info.annotations.iter().map(|a| a.page).collect();
        pages.sort_unstable();
        pages.dedup();
        assert_eq!(pages, [0, 1, 2], "{command_id}");
    }
}

/// A side panel opened by keys takes the keyboard: its list where it has one, else the start of the panel.
#[test]
fn opening_a_side_panel_by_keys_moves_the_focus_into_it() {
    // By the palette.
    let mut h = open(book());
    palette(&mut h, "Bookmarks");
    h.run_steps(8);
    assert_eq!(focused(&h), Some((Role::List, "Bookmarks".into())), "palette");
    // F4 closes it and brings it back.
    press(&mut h, Key::F4);
    press(&mut h, Key::F4);
    h.run_steps(8);
    assert_eq!(focused(&h), Some((Role::List, "Bookmarks".into())), "F4");
    // By the View menu's command.
    let mut h = open(book());
    palette(&mut h, "Comments");
    h.run_steps(8);
    assert_eq!(focused(&h).map(|(_, name)| name), Some("Comments panel".into()), "comments");
    press(&mut h, Key::Tab);
    assert!(focused(&h).is_some_and(|(_, name)| name != "Comments panel"));
}

/// How many outlines are painted about the focused control: stroked rects within a ring's reach of its edges.
fn outlines_about(h: &H, rect: egui::Rect) -> usize {
    h.output()
        .shapes
        .iter()
        .filter(|clipped| match &clipped.shape {
            egui::Shape::Rect(shape) => {
                shape.stroke.width > 0.0 && rect.expand(6.0).contains_rect(shape.rect) && shape.rect.expand(6.0).contains_rect(rect)
            }
            _ => false,
        })
        .count()
}

/// The side panel rail's buttons open and close their panel by Enter and Space and are ringed while focused, as is the
/// All tools list before a row of it is chosen.
#[test]
fn the_side_rail_opens_panels_by_enter_and_space_and_shows_focus() {
    use pdfcraft_ui_egui::RightPanel;
    let mut h = open(book());
    let panel = |h: &H| crate::ui::right(h.state());
    // A document with bookmarks opens on them.
    assert_eq!(panel(&h), Some(RightPanel::Bookmarks));
    let rail = |h: &H, name: &str| h.get_by_role_and_label(Role::Button, name).rect();
    let (bookmarks, tools) = (rail(&h, "Bookmarks"), h.get_by_role_and_label(Role::List, "All tools").rect());
    let (plain_button, plain_list) = (outlines_about(&h, bookmarks), outlines_about(&h, tools));

    tab_to(&mut h, Role::List, "All tools");
    assert!(outlines_about(&h, tools) > plain_list, "the focused Tools list shows no ring");

    tab_to(&mut h, Role::Button, "Bookmarks");
    assert!(outlines_about(&h, bookmarks) > plain_button, "the focused rail button shows no ring");
    press(&mut h, Key::Enter);
    assert_eq!(panel(&h), None, "Enter on the open panel's button did not close it");
    press(&mut h, Key::Space);
    assert_eq!(panel(&h), Some(RightPanel::Bookmarks), "Space did not open the panel");
    h.get_by_label("Finish");

    tab_to(&mut h, Role::Button, "Layers");
    press(&mut h, Key::Enter);
    assert_eq!(panel(&h), Some(RightPanel::Layers), "Enter did not open the panel");
}

/// One page with two lines of text.
fn lines() -> Vec<u8> {
    let content = "BT /F1 14 Tf 20 150 Td (The quick brown fox) Tj 0 -24 Td (jumps over the dog) Tj ET";
    format!(
        "%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >> endobj
4 0 obj << /Length {} >> stream
{content}
endstream endobj
5 0 obj << /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >> endobj
trailer << /Root 1 0 R >>
%%EOF",
        content.len()
    )
    .into_bytes()
}

fn selected(h: &H) -> String {
    h.state().views[0].selected_text().unwrap_or_default().trim_end().to_owned()
}

/// Whether pressing the key puts `said` in the live region. The region holds an announcement for the frame that made
/// it, so the press is stepped one frame at a time.
fn announces(h: &mut H, modifiers: Modifiers, pressed: Key, said: &str) -> bool {
    h.input_mut().events.push(egui::Event::Key { key: pressed, physical_key: None, pressed: true, repeat: false, modifiers });
    let mut heard = false;
    for _ in 0..4 {
        h.step();
        heard |= h.query_all_by(|node| node.label().is_some_and(|label| label.contains(said))).next().is_some();
    }
    h.input_mut().events.push(egui::Event::Key { key: pressed, physical_key: None, pressed: false, repeat: false, modifiers });
    h.run_steps(4);
    heard
}

fn shift(h: &mut H, pressed: Key) {
    key(h, Modifiers::SHIFT, pressed);
}

/// Caret browsing: F7 puts a caret on the page's text; arrows move it, Shift selects, and Copy and the markup tools act
/// on the selection.
#[test]
fn caret_browsing_selects_part_of_a_page_by_keys() {
    let clipboard = support::RecordingClipboard::default();
    let writes = clipboard.clone();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        support::install_runtime(&cc.egui_ctx);
        let mut app = support::app_with_clipboard(clipboard);
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "lines.pdf", None, lines()).unwrap();
        app
    });
    h.run_steps(4);
    support::settle(&mut h);
    let caret = |h: &H| h.state().views[0].caret_screen_rect();
    assert!(caret(&h).is_none());

    // Without the caret, Shift and an arrow selects nothing.
    tab_to(&mut h, Role::Canvas, "Pages");
    shift(&mut h, Key::ArrowRight);
    assert_eq!(selected(&h), "");

    press(&mut h, Key::F7);
    let start = caret(&h).expect("a caret at the start of the page's text");
    assert_eq!(focused(&h), Some((Role::Canvas, "Pages".into())));

    press(&mut h, Key::ArrowRight);
    assert!(caret(&h).unwrap().center().x > start.center().x);
    press(&mut h, Key::ArrowDown);
    assert!(caret(&h).unwrap().center().y > start.center().y);
    press(&mut h, Key::ArrowUp);
    press(&mut h, Key::Home);
    assert_eq!(caret(&h), Some(start));

    // By character, by word, to the line's end, and onto the next line.
    for _ in 0..2 {
        shift(&mut h, Key::ArrowRight);
    }
    assert!(announces(&mut h, Modifiers::SHIFT, Key::ArrowRight, "Selected: The"), "the selection is announced");
    assert_eq!(selected(&h), "The");
    key(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::ArrowRight);
    key(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::ArrowRight);
    assert_eq!(selected(&h), "The quick");
    shift(&mut h, Key::End);
    assert_eq!(selected(&h), "The quick brown fox");
    shift(&mut h, Key::ArrowDown);
    assert!(selected(&h).starts_with("The quick brown fox\njumps"), "{:?}", selected(&h));

    // A plain arrow goes to that end of the selection and drops it.
    press(&mut h, Key::ArrowLeft);
    assert_eq!(selected(&h), "");
    assert_eq!(caret(&h), Some(start));
    press(&mut h, Key::ArrowDown);
    press(&mut h, Key::End);
    key(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::ArrowLeft);
    assert!(!selected(&h).is_empty() && !selected(&h).contains(' '), "{:?}", selected(&h));
    press(&mut h, Key::Home);
    shift(&mut h, Key::End);
    let line = selected(&h);
    assert_eq!(line, "jumps over the dog");

    h.event(egui::Event::Copy);
    h.run_steps(6);
    assert_eq!(writes.copied().as_deref(), Some(line.as_str()));
    assert!(!dirty(&h));
    palette(&mut h, "comment.underline");
    assert!(dirty(&h), "the selection was underlined");

    // F7 again takes the caret away.
    tab_to(&mut h, Role::Canvas, "Pages");
    press(&mut h, Key::F7);
    assert!(caret(&h).is_none());
    shift(&mut h, Key::ArrowRight);
    assert_eq!(selected(&h), "");
}

/// The caret runs on into the next page, and so does its selection; the view follows it.
#[test]
fn caret_browsing_selects_across_pages() {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 /MediaBox [0 0 300 800] /Resources << /Font << /F1 7 0 R >> >> >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /Contents 5 0 R >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /Contents 6 0 R >>".to_string(),
    ];
    for words in ["one", "two"] {
        let content = format!("BT /F1 14 Tf 20 750 Td ({words}) Tj ET");
        objects.push(format!("<< /Length {} >> stream\n{content}\nendstream", content.len()));
    }
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string());
    let mut pdf = "%PDF-1.7\n".to_string();
    for (i, object) in objects.iter().enumerate() {
        pdf.push_str(&format!("{} 0 obj {object} endobj\n", i + 1));
    }
    pdf.push_str("trailer << /Root 1 0 R >>\n%%EOF");
    let mut h = open(pdf.into_bytes());
    support::settle(&mut h);
    tab_to(&mut h, Role::Canvas, "Pages");
    press(&mut h, Key::F7);
    support::settle(&mut h);
    shift(&mut h, Key::End);
    assert_eq!(selected(&h), "one");
    shift(&mut h, Key::ArrowRight);
    shift(&mut h, Key::ArrowRight);
    assert_eq!(selected(&h), "one\nt");
    assert_eq!(h.state().views[0].current(), 1, "the view followed the caret");
    shift(&mut h, Key::ArrowLeft);
    shift(&mut h, Key::ArrowLeft);
    assert_eq!(selected(&h), "one");
}

/// The page's comments as (subtype, contents, rect in user space).
fn page_comments(h: &H) -> Vec<(String, Option<String>, [f32; 4])> {
    let app = h.state();
    let doc = app.session.get(app.views[0].id).unwrap();
    doc.info.annotations.iter().map(|a| (a.subtype.clone(), a.contents.clone(), a.rect)).collect()
}

fn marker(h: &H) -> Option<egui::Pos2> {
    h.state().views[0].note_marker_screen_pos()
}

/// The Sticky note tool by keys: a marker in the middle of the page view, moved by the arrows, further with Shift, and
/// announced; Escape puts it away and leaves the tool.
#[test]
fn a_sticky_note_marker_moves_by_keys_and_escape_cancels_it() {
    let mut h = open(lines());
    support::settle(&mut h);
    assert!(marker(&h).is_none());
    tab_to(&mut h, Role::Canvas, "Pages");
    palette(&mut h, "comment.note");
    assert_eq!(focused(&h), Some((Role::Canvas, "Pages".into())));
    let start = marker(&h).expect("a marker on the page");
    assert!(h.state().views[0].viewport_rect().shrink(40.0).contains(start), "{start:?} is not mid view");

    assert!(announces(&mut h, Modifiers::NONE, Key::ArrowRight, "Note marker: page 1, middle"), "the place is announced");
    let near = marker(&h).unwrap();
    assert!(near.x > start.x && near.y == start.y, "{start:?} {near:?}");
    shift(&mut h, Key::ArrowRight);
    let far = marker(&h).unwrap();
    assert!(far.x - near.x > near.x - start.x, "Shift steps further: {start:?} {near:?} {far:?}");
    press(&mut h, Key::ArrowUp);
    assert!(marker(&h).unwrap().y < far.y);
    for _ in 0..40 {
        shift(&mut h, Key::ArrowLeft);
    }
    for _ in 0..40 {
        shift(&mut h, Key::ArrowUp);
    }
    assert!(announces(&mut h, Modifiers::NONE, Key::ArrowUp, "Note marker: page 1, top left"), "it stays on the page");

    press(&mut h, Key::Escape);
    h.run_steps(4);
    assert!(marker(&h).is_none());
    assert_eq!(h.state().quick_tool, pdfcraft_ui_egui::QuickTool::Select);
    assert!(page_comments(&h).is_empty());
}

/// Enter places the note at the marker and opens its text, as a click does; with caret browsing on the marker starts at
/// the caret.
#[test]
fn a_sticky_note_is_placed_at_the_caret_by_keys() {
    let mut h = open(lines());
    support::settle(&mut h);
    tab_to(&mut h, Role::Canvas, "Pages");
    press(&mut h, Key::F7);
    press(&mut h, Key::ArrowDown);
    press(&mut h, Key::End);

    palette(&mut h, "comment.note");
    // The Comments panel opens beside the pages, which moves them: the caret is read where it stands now.
    let caret = h.state().views[0].caret_screen_rect().expect("a caret");
    let at = marker(&h).expect("a marker on the page");
    assert!(at.distance(caret.center_top()) < 3.0, "{at:?} is not at the caret {caret:?}");
    press(&mut h, Key::Enter);
    h.run_steps(4);
    assert!(marker(&h).is_none(), "the note's text is being written");
    assert!(h.state().views[0].session.comments.composer.is_some(), "the composer opened");
    type_text(&mut h, "Here");
    command(&mut h, Key::Enter);
    h.run_steps(8);
    let comments = page_comments(&h);
    assert_eq!(comments.len(), 1, "{comments:?}");
    let (subtype, contents, rect) = &comments[0];
    assert_eq!((subtype.as_str(), contents.as_deref()), ("Text", Some("Here")));
    // The second line stands about 126 points up the 200 point page, and its end is right of the middle.
    assert!(rect[0] > 100.0 && rect[3] > 110.0 && rect[3] < 160.0, "{rect:?}");
}

/// Help ▸ Keyboard shortcuts lists the keys no command binds: moving around the window, the text caret and placing a
/// sticky note.
#[test]
fn the_shortcuts_window_lists_the_keys_no_command_binds() {
    let mut h = open(lines());
    h.ctx.set_os(egui::os::OperatingSystem::Windows);
    for (query, rows) in [
        ("control", &["Next / previous control: Tab / Shift+Tab"][..]),
        ("focused", &["Press the focused button: Enter / "][..]),
        (
            "caret",
            &["Move the caret by character and line: ← → ↑ ↓", "Move the caret by word: Ctrl+← →", "Extend the selection with the caret: Shift+"][..],
        ),
        ("marker", &["Move the placing marker (Shift: further): ← → ↑ ↓", "Place the note or box at the marker: Enter"][..]),
        ("tool", &["Leave a comment tool: Esc"][..]),
    ] {
        assert!(h.state_mut().execute(&egui::Context::default(), "help.shortcuts"));
        h.run_steps(3);
        // Keys outside the commands are listed under Fixed Keys.
        h.get_all_by_label("Show:").last().expect("the Show list").click();
        h.run_steps(3);
        h.get_by_label("Fixed Keys").click();
        h.run_steps(3);
        h.get_by_role_and_label(Role::TextInput, "Search:").focus();
        h.run_steps(2);
        h.get_by_role_and_label(Role::TextInput, "Search:").type_text(query);
        h.run_steps(4);
        for row in rows {
            assert!(h.query_all_by_label_contains(row).next().is_some(), "{query:?} does not list {row:?}");
        }
        press(&mut h, Key::Escape);
        h.run_steps(3);
        if h.query_by_label("Search:").is_some() {
            press(&mut h, Key::Escape);
            h.run_steps(3);
        }
        assert!(h.query_by_label("Search:").is_none(), "the window closed");
    }
}

/// The Text box tool by keys: the same marker, and Enter opens a text box there as a click does.
#[test]
fn a_text_box_is_placed_at_the_marker_by_keys() {
    let mut h = open(lines());
    support::settle(&mut h);
    tab_to(&mut h, Role::Canvas, "Pages");
    palette(&mut h, "comment.freetext");
    assert_eq!(focused(&h), Some((Role::Canvas, "Pages".into())));
    let start = marker(&h).expect("a marker on the page");
    assert!(announces(&mut h, Modifiers::NONE, Key::ArrowDown, "Text box marker: page 1, "), "the place is announced");
    assert!(marker(&h).unwrap().y > start.y);
    press(&mut h, Key::Enter);
    h.run_steps(4);
    assert!(marker(&h).is_none(), "the box's text is being written");
    type_text(&mut h, "Typed");
    command(&mut h, Key::Enter);
    h.run_steps(8);
    let comments = page_comments(&h);
    assert_eq!(comments.len(), 1, "{comments:?}");
    assert_eq!((comments[0].0.as_str(), comments[0].1.as_deref()), ("FreeText", Some("Typed")));

    // Escape puts the marker away and leaves the tool.
    tab_to(&mut h, Role::Canvas, "Pages");
    palette(&mut h, "comment.freetext");
    assert!(marker(&h).is_some());
    press(&mut h, Key::Escape);
    h.run_steps(4);
    assert!(marker(&h).is_none());
    assert_eq!(h.state().quick_tool, pdfcraft_ui_egui::QuickTool::Select);
    assert_eq!(page_comments(&h).len(), 1);
}

/// The text box bar by keys: Tab leaves the text for Bold, Space toggles it and goes back to the text, Escape from the
/// bar goes back too, and Cmd+Enter commits from the bar.
#[test]
fn the_text_box_bar_is_reached_and_left_by_keys() {
    let mut h = open(lines());
    support::settle(&mut h);
    tab_to(&mut h, Role::Canvas, "Pages");
    palette(&mut h, "comment.freetext");
    press(&mut h, Key::Enter);
    h.run_steps(4);
    let in_text = focused(&h);
    assert!(in_text.is_some(), "the text has the keyboard");
    type_text(&mut h, "one ");

    press(&mut h, Key::Tab);
    h.run_steps(2);
    assert!(focused(&h).is_some_and(|(_, name)| name == "Bold"), "{:?}", focused(&h));
    press(&mut h, Key::Space);
    h.run_steps(4);
    assert_eq!(focused(&h), in_text, "back to the text");
    type_text(&mut h, "two");

    for back in [(Modifiers::NONE, Key::Escape), (Modifiers::SHIFT, Key::Tab)] {
        press(&mut h, Key::Tab);
        h.run_steps(2);
        assert!(focused(&h).is_some_and(|(_, name)| name == "Bold"), "{:?}", focused(&h));
        key(&mut h, back.0, back.1);
        h.run_steps(4);
        assert_eq!(focused(&h), in_text, "{back:?}");
        assert!(h.state().views[0].session.comments.rich.is_some(), "{back:?} keeps the box");
    }

    press(&mut h, Key::Tab);
    h.run_steps(2);
    press(&mut h, Key::Tab);
    h.run_steps(2);
    assert!(focused(&h).is_some_and(|(_, name)| name == "Italic"), "{:?}", focused(&h));
    command(&mut h, Key::Enter);
    h.run_steps(8);
    let comments = page_comments(&h);
    assert_eq!(comments.len(), 1, "{comments:?}");
    assert_eq!(comments[0].1.as_deref(), Some("one two"));
    let id = h.state().views[0].id;
    let runs = h.state().session.get(id).unwrap().comment_text_runs(0, 0);
    assert_eq!(runs.iter().map(|r| (r.start, r.end, r.bold)).collect::<Vec<_>>(), [(4, 7, true)]);
}

/// Closing a dialog with Esc puts the focus back where it was, however the dialog was opened by keys.
#[test]
fn closing_a_dialog_gives_the_focus_back() {
    let mut h = open(book());
    tab_to(&mut h, Role::Canvas, "Pages");
    let before = focused(&h);

    command(&mut h, Key::D);
    h.run_steps(8);
    assert!(h.query_by_role(Role::Dialog).is_some(), "Properties did not open");
    press(&mut h, Key::Escape);
    h.run_steps(8);
    assert_eq!(focused(&h), before, "after a dialog opened by its shortcut");

    palette(&mut h, "file.properties");
    assert!(h.query_by_role(Role::Dialog).is_some(), "Properties did not open from the palette");
    press(&mut h, Key::Escape);
    h.run_steps(8);
    assert_eq!(focused(&h), before, "after a dialog opened from the command palette");
}

/// Advanced search's word options by keys alone: Tab reaches each under its name, Space sets it, Enter runs a folder
/// search, and a Boolean query that can't be read says why, on screen and to a screen reader.
#[test]
fn the_search_options_work_from_the_keyboard() {
    let dir = crate::folder_search::folder();
    let mut h = start(ScriptedFiles::answering([Picked::Paths(vec![dir.path().to_path_buf()])]));
    let ctx = h.ctx.clone();
    h.state_mut().open_bytes(&ctx, "book.pdf", None, book()).unwrap();
    h.run_steps(8);
    palette(&mut h, "edit.search_folder");
    let find = |h: &H| {
        let f = h.state().views[0].find.as_ref().unwrap();
        (f.boolean, f.stemming, f.all_words, f.near, f.distance)
    };
    let tick = |h: &mut H, name: &str| {
        tab_to(h, Role::CheckBox, name);
        press(h, Key::Space);
    };
    // Replaces the query and runs it: Enter in the field.
    let search = |h: &mut H, query: &str| {
        tab_to(h, Role::TextInput, "Search");
        command(h, Key::A);
        type_text(h, query);
        press(h, Key::Enter);
    };
    let results = |h: &mut H| {
        assert!(support::step_until(h, |h| !h.state().folder_search.running() && h.state().folder_search.summary.is_some()), "searched");
        h.state().folder_search.found()
    };

    tick(&mut h, "Other forms of English words");
    tick(&mut h, "Match all of the words");
    tick(&mut h, "Only words near each other");
    assert_eq!(find(&h), (false, true, true, true, 10));
    tab_to(&mut h, Role::SpinButton, "Words apart");
    // "invoices" reaches "invoice" only as another form of it.
    search(&mut h, "alpha invoices");
    assert_eq!(results(&mut h), 2, "both words, side by side, in one.pdf");

    tick(&mut h, "Boolean query (AND, OR, NOT)");
    let (boolean, stemming, all_words, ..) = find(&h);
    assert!(boolean && stemming && !all_words, "Boolean replaces all of the words");
    let reason = "The parentheses don't pair up";
    let shown = |h: &H| h.query_all_by(|n| n.label().is_some_and(|l| l == reason) || n.value().is_some_and(|v| v == reason)).count();
    // Deleting the closing parenthesis breaks the query: the reason shows, and the live region says it once.
    tab_to(&mut h, Role::TextInput, "Search");
    command(&mut h, Key::A);
    type_text(&mut h, "(alpha OR gamma)");
    assert_eq!(shown(&h), 0);
    // The release is held back, so each step is one frame and the announcement's own is seen.
    let backspace = |pressed| egui::Event::Key { key: Key::Backspace, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
    h.input_mut().events.push(backspace(true));
    let mut heard = 0;
    for _ in 0..4 {
        h.step();
        heard = heard.max(shown(&h));
    }
    h.input_mut().events.push(backspace(false));
    assert_eq!(heard, 2, "on screen and in the live region");
    h.run_steps(4);
    assert_eq!(shown(&h), 1, "announced once, still on screen");
    // Enter starts nothing: the last results stay and no failure is reported.
    press(&mut h, Key::Enter);
    let folder = &h.state().folder_search;
    assert!(!folder.running() && folder.error.is_none() && folder.found() == 2, "{:?}", folder.error);
    search(&mut h, "(alpha OR gamma)");
    assert_eq!(shown(&h), 0);
    assert_eq!(results(&mut h), 2, "one.pdf's alpha and two.pdf's gamma");
}

/// Tab and Shift+Tab stay in an open Preferences or Print window however often they are pressed,
/// and Escape then gives the keyboard back to the page.
#[test]
fn tab_stays_inside_the_preferences_and_print_windows() {
    for chord in [Key::Comma, Key::P] {
        let mut h = open(book());
        tab_to(&mut h, Role::Canvas, "Pages");
        command(&mut h, chord);
        h.run_steps(8);
        for modifiers in [Modifiers::NONE, Modifiers::SHIFT] {
            // More presses than either window has controls, so the walk goes right round.
            for i in 0..90 {
                key(&mut h, modifiers, Key::Tab);
                let inside = h.query_by_role(Role::Dialog).and_then(|d| d.query_by(|n| n.is_focused()).map(|_| ())).is_some();
                assert!(inside, "{chord:?} {modifiers:?} press {i}: the focus left the window: {:?}", focused(&h));
            }
        }
        press(&mut h, Key::Escape);
        h.run_steps(8);
        assert!(h.query_by_role(Role::Dialog).is_none(), "{chord:?}: Escape left the window open");
        assert_eq!(focused(&h), Some((Role::Canvas, "Pages".into())), "{chord:?}");
    }
}

/// The find bar's count changes while the keyboard stays in the Find field, so it is announced:
/// when a search finishes, when Enter steps to another match and when nothing matches.
#[test]
fn the_find_bar_announces_its_match_count() {
    let mut h = open(crate::control::fixture(3));
    command(&mut h, Key::F);
    h.run_steps(8);
    // A live region, not the count drawn in the bar.
    let announced = |h: &mut H, event: egui::Event| {
        h.input_mut().events.push(event);
        let mut said = Vec::new();
        for _ in 0..30 {
            h.step();
            said.extend(
                h.query_all_by(|n| n.live() != egui::accesskit::Live::Off)
                    .filter_map(|n| n.accesskit_node().label().or_else(|| n.accesskit_node().value())),
            );
        }
        said
    };
    let said = announced(&mut h, egui::Event::Text("Page".into()));
    assert!(said.iter().any(|s| s.starts_with("1 of ")), "{said:?}");
    let enter = egui::Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
    let said = announced(&mut h, enter);
    assert!(said.iter().any(|s| s.starts_with("2 of ")), "{said:?}");
    let said = announced(&mut h, egui::Event::Text("zzzz".into()));
    assert!(said.iter().any(|s| s == "No matches"), "{said:?}");
}
