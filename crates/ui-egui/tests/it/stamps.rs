//! Add a stamp: the palette and placing stamps on the page.

use crate::support::AppHarness as _;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_ui_egui::QuickTool;

#[test]
fn choosing_and_placing_stamps() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
            app.set_option(&egui::Context::default(), "zoom", "150").unwrap();
            app
        }
    });
    h.run_steps(6);
    assert!(h.execute("comment.stamp"));
    h.run_steps(2);
    h.get_by_label("Stamps");
    h.get_all_by_label("APPROVED").next().expect("dynamic approved").click();
    h.run_steps(2);
    assert_eq!(h.state().quick_tool, QuickTool::Stamp(pdfcraft_engine::StampKind::DynApproved));
    let p = {
        let r = h.state().views[0].page_screen_rect(0).unwrap();
        r.min + egui::vec2(r.width() * 0.5, r.height() * 0.85)
    };
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p);
    h.run_steps(1);
    h.drop_at(p);
    h.run_steps(4);
    let s = h.state();
    let doc = s.session.get(s.views[0].id).unwrap();
    let stamps: Vec<_> = doc.info.annotations.iter().filter(|a| a.subtype == "Stamp").collect();
    assert_eq!(stamps.len(), 1);
    assert_eq!(s.quick_tool, QuickTool::Select, "back to selecting after one stamp");
}

#[test]
fn natural_image_stamps_keep_displayed_bounds_on_rotated_pages() {
    for degrees in [0, 90, 180, 270] {
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
            crate::support::install_runtime(&cc.egui_ctx);
            {
                let mut app = crate::control::new_app();
                app.set_option(&egui::Context::default(), "language", "en").unwrap();
                app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
                let id = app.views[0].id;
                app.session.apply(id, pdfcraft_engine::Edit::RotatePages { pages: vec![0], degrees }).unwrap();
                app.set_option(&egui::Context::default(), "zoom", "100").unwrap();
                app
            }
        });
        h.run_steps(6);
        assert!(h.execute("comment.stamp"));
        let mut png = Vec::new();
        image::RgbImage::from_pixel(80, 40, image::Rgb([20, 120, 220]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let ctx = h.ctx.clone();
        h.state_mut().start_custom_stamp(&ctx, "rectangle.png".into(), png);
        h.run_steps(2);
        h.get_by_label("OK").click();
        h.run_steps(2);
        let page = h.state().views[0].page_screen_rect(0).unwrap();
        let at = page.min + egui::vec2(page.width() * 0.5, page.height() * 0.6);
        h.hover_at(at);
        h.run_steps(1);
        h.drag_at(at);
        h.run_steps(1);
        h.drop_at(at);
        h.run_steps(4);
        let app = h.state();
        let doc = app.session.get(app.views[0].id).unwrap();
        assert_eq!(app.quick_tool, QuickTool::Select);
        let stamp = doc.info.annotations.iter().find(|a| a.subtype == "Stamp").unwrap();
        let info = &doc.info.pages[0];
        let a = info.user_to_view(stamp.rect[0], stamp.rect[1]);
        let b = info.user_to_view(stamp.rect[2], stamp.rect[3]);
        assert!(((a[0] - b[0]).abs() - 80.0).abs() < 0.001, "rotation {degrees}: {a:?}, {b:?}");
        assert!(((a[1] - b[1]).abs() - 40.0).abs() < 0.001, "rotation {degrees}: {a:?}, {b:?}");
        assert_eq!(doc.can_undo(), Some("Add stamp"));
    }
}

#[test]
fn creating_placing_and_keeping_custom_stamps() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
            app.set_option(&egui::Context::default(), "zoom", "150").unwrap();
            app
        }
    });
    h.run_steps(6);
    assert!(h.execute("comment.stamp"));
    h.run_steps(2);
    // An image becomes a stamp: Create ▸ category and name.
    let mut png = Vec::new();
    image::RgbImage::from_pixel(60, 20, image::Rgb([20, 120, 220])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let ctx = h.ctx.clone();
    h.state_mut().start_custom_stamp(&ctx, "logo.png".into(), png);
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Create Custom Stamp");
    h.get_by_label("Category").click();
    h.run_steps(1);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.get_by_label("Category").type_text("Company");
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(2);
    assert_eq!(h.state().quick_tool, QuickTool::CustomStamp(0));
    h.get_by_label("Company").scroll_to_me();
    h.run_steps(2);
    h.get_by_label("Company");
    h.get_by_label("logo");
    // Place it.
    let p = {
        let r = h.state().views[0].page_screen_rect(0).unwrap();
        r.min + egui::vec2(r.width() * 0.5, r.height() * 0.85)
    };
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p);
    h.run_steps(1);
    h.drop_at(p);
    h.run_steps(4);
    let s = h.state();
    let doc = s.session.get(s.views[0].id).unwrap();
    let stamps: Vec<_> = doc.info.annotations.iter().filter(|a| a.subtype == "Stamp").collect();
    assert_eq!(stamps.len(), 1);
    let r = stamps[0].rect;
    assert!(((r[2] - r[0]) / (r[3] - r[1]) - 3.0).abs() < 0.05, "keeps the picture's shape: {r:?}");
    assert_eq!(doc.can_undo(), Some("Add stamp"));
    // The library is kept with the app's settings.
    let saved = s.settings_snapshot();
    let mut again = crate::control::new_app();
    again.set_option(&egui::Context::default(), "language", "en").unwrap();
    again.apply_settings(&saved);
    assert_eq!(again.custom_stamps.len(), 1);
    assert_eq!((again.custom_stamps[0].category.as_str(), again.custom_stamps[0].name.as_str()), ("Company", "logo"));
    assert_eq!(again.custom_stamps[0].data, s.custom_stamps[0].data);
}

/// A custom stamp with a line filled in when it is placed (#1741): chosen in the Create dialog,
/// kept in the library, and placed with the band under the picture.
#[test]
fn a_dynamic_custom_stamp_keeps_its_line_and_fills_it_in_when_placed() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        {
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
            app.set_option(&egui::Context::default(), "zoom", "150").unwrap();
            app.set_option(&egui::Context::default(), "author", "Ada").unwrap();
            app
        }
    });
    h.run_steps(6);
    assert!(h.execute("comment.stamp"));
    h.run_steps(2);
    let mut png = Vec::new();
    image::RgbImage::from_pixel(60, 20, image::Rgb([20, 120, 220])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let ctx = h.ctx.clone();
    h.state_mut().start_custom_stamp(&ctx, "logo.png".into(), png);
    h.run_steps(2);
    // The dialog's body scrolls; the check box may sit below the room it shows.
    h.get_by_label("Add a line filled in when the stamp is placed").scroll_to_me();
    h.run_steps(3);
    h.get_by_label("Add a line filled in when the stamp is placed").click();
    h.run_steps(2);

    h.get_by_label("OK").click();
    h.run_steps(2);
    assert_eq!(h.state().custom_stamps[0].line.as_deref(), Some("By {name} at {time}, {date}"));
    let p = {
        let r = h.state().views[0].page_screen_rect(0).unwrap();
        r.min + egui::vec2(r.width() * 0.5, r.height() * 0.85)
    };
    h.hover_at(p);
    h.run_steps(1);
    h.drag_at(p);
    h.run_steps(1);
    h.drop_at(p);
    h.run_steps(4);
    let s = h.state();
    let saved = s.session.save_bytes(s.views[0].id).unwrap();
    let pdf = pdfcraft_cos::Document::open(saved).unwrap();
    let line = pdf
        .scan_objects()
        .find_map(|(_, object)| match object.as_ref() {
            pdfcraft_cos::Object::Dict(dict) => dict.get(b"PCByLine").and_then(pdfcraft_cos::Object::as_string).map(pdfcraft_cos::PdfString::to_text),
            _ => None,
        })
        .expect("placed custom stamp stores PCByLine in the PDF");
    assert!(line.starts_with("By Ada at "), "expanded stamp line: {line:?}");
    assert!(
        !line.contains("{name}") && !line.contains("{date}") && !line.contains("{time}"),
        "the saved stamp line must not contain unexpanded placeholders: {line:?}"
    );

    let doc = s.session.get(s.views[0].id).unwrap();
    let r = doc.info.annotations.iter().find(|a| a.subtype == "Stamp").expect("placed").rect;
    let aspect = (r[2] - r[0]) / (r[3] - r[1]);
    // A band under the 3:1 picture (so less wide than 3:1), at least as wide as the picture.
    assert!(aspect > 3.0 * (1.0 - 0.22) - 0.05 && aspect < 3.0 - 0.05, "a band under the 3:1 picture: {r:?}");
    let mut again = crate::control::new_app();
    again.apply_settings(&s.settings_snapshot());
    assert_eq!(again.custom_stamps[0].line, s.custom_stamps[0].line, "kept with the library");
}

/// The tool lists' rows for tools that work are not dimmed as planned: a click on each one does its job.
#[test]
fn tool_list_rows_for_working_tools_run_them() {
    use pdfcraft_ui_egui::LeftPanel;
    let open = |group: &'static str, row: &str| {
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
            crate::support::install_runtime(&cc.egui_ctx);
            let mut app = crate::control::new_app();
            app.set_option(&egui::Context::default(), "language", "en").unwrap();
            app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
            app
        });
        h.run_steps(4);
        h.state_mut().left = LeftPanel::Tool(group);
        h.run_steps(4);
        h.get_by_label(row).click();
        h.run_steps(4);
        h
    };
    assert!(format!("{:?}", open("comment", "Cloud").state().quick_tool).contains("Cloud"));
    assert_eq!(open("comment", "Stamp").state().left, LeftPanel::Tool("stamp"));
    for (group, row, shown) in [
        ("javascript", "Console", "JavaScript Console"),
        ("javascript", "Document JavaScripts", "Document JavaScripts"),
        ("compress", "Audit space usage", "Space Audit"),
        ("actions", "Make accessible", "Make Accessible"),
    ] {
        let h = open(group, row);
        assert!(h.query_by_role_and_label(egui::accesskit::Role::Dialog, shown).is_some(), "{row} opens {shown}");
    }
}

#[test]
fn an_image_from_a_file_or_the_clipboard_becomes_a_selected_comment() {
    use craft::host::{Picked, ScriptedFiles};
    use craft::platform::clipboard::ClipboardImage;

    let mut png = Vec::new();
    image::RgbImage::from_pixel(60, 20, image::Rgb([20, 120, 220])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let picture = std::env::temp_dir().join(format!("pdfcraft-image-comment-{}.png", std::process::id()));
    std::fs::write(&picture, png).unwrap();
    let files = ScriptedFiles::answering([Picked::Paths(vec![picture.clone()])]);
    let clipboard =
        crate::support::RecordingClipboard::holding_image(ClipboardImage { width: 40, height: 20, rgba: [200u8, 30, 30, 255].repeat(40 * 20) });
    let mut app = pdfcraft_ui_egui::PdfCraftApp::with_host(crate::support::host_with_files(files), crate::support::services(clipboard));
    app.set_option(&egui::Context::default(), "language", "en").unwrap();
    app.open_bytes(&egui::Context::default(), "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        app
    });
    h.run_steps(6);
    // The middle and the shape of every stamp, and the page's middle.
    let stamps = |h: &Harness<'static, pdfcraft_ui_egui::PdfCraftApp>| {
        let s = h.state();
        let doc = s.session.get(s.views[0].id).unwrap();
        let c = doc.info.pages[0].crop;
        let all: Vec<_> = doc
            .info
            .annotations
            .iter()
            .filter(|a| a.subtype == "Stamp")
            .map(|a| {
                (
                    (a.rect[0] + a.rect[2]) / 2.0 - (c[0] + c[2]) / 2.0,
                    (a.rect[1] + a.rect[3]) / 2.0 - (c[1] + c[3]) / 2.0,
                    (a.rect[2] - a.rect[0]) / (a.rect[3] - a.rect[1]),
                )
            })
            .collect();
        all
    };
    for (n, command) in ["comment.image_clipboard", "comment.image"].into_iter().enumerate() {
        assert!(h.execute(command), "{command}");
        h.run_steps(5);
        let placed = stamps(&h);
        assert_eq!(placed.len(), n + 1, "{command}");
        let (dx, dy, shape) = placed[n];
        assert!(dx.abs() < 2.0 && dy.abs() < 2.0, "{command}: in the middle of the page: {placed:?}");
        assert!(shape > 1.5, "{command}: the picture keeps its shape: {placed:?}");
        assert_eq!(h.state().quick_tool, QuickTool::Select);
        assert_eq!(h.state().session.get(h.state().views[0].id).unwrap().can_undo(), Some("Add stamp"));
    }
    assert!(h.state().custom_stamps.is_empty(), "the library is left alone");
    // Delete removes the selected comment: the one just added.
    h.key_press(egui::Key::Delete);
    h.run_steps(4);
    assert_eq!(stamps(&h).len(), 1, "the new comment was selected");
    let _ = std::fs::remove_file(&picture);
}

/// The middle of a tall page can be below what is on screen: the view goes to the new picture.
#[test]
fn an_image_comment_is_scrolled_into_view() {
    use craft::platform::clipboard::ClipboardImage;

    let clipboard =
        crate::support::RecordingClipboard::holding_image(ClipboardImage { width: 40, height: 20, rgba: [200u8, 30, 30, 255].repeat(40 * 20) });
    let mut app = crate::support::app_with_clipboard(clipboard);
    app.set_option(&egui::Context::default(), "language", "en").unwrap();
    let tall = {
        let s = pdfcraft_engine::Session::new();
        s.create_blank(144.0, 2000.0, 1).unwrap()
    };
    app.open_bytes(&egui::Context::default(), "tall.pdf", None, tall.to_vec()).unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        app
    });
    h.run_steps(6);
    h.state_mut().set_option(&egui::Context::default(), "zoom", "300").unwrap();
    h.run_steps(6);
    assert!(h.execute("comment.image_clipboard"));
    h.run_steps(12);
    let view = h.state().views[0].viewport_rect();
    let page = h.state().views[0].page_screen_rect(0).expect("the page is shown");
    let middle = egui::pos2(page.center().x, page.center().y);
    assert!(view.contains(middle), "the new comment, at the page's middle {middle:?}, is in the view {view:?}");
}

/// The page menu's two picture rows put the comment where the menu was opened: by right-click,
/// at the pointer; by the Menu key, where the menu hangs, not where a pointer last opened it.
#[test]
fn the_page_menu_puts_an_image_comment_where_it_was_opened() {
    use craft::host::{Picked, ScriptedFiles};
    use craft::platform::clipboard::ClipboardImage;

    let mut png = Vec::new();
    image::RgbImage::from_pixel(30, 10, image::Rgb([20, 120, 220])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let picture = std::env::temp_dir().join(format!("pdfcraft-image-comment-here-{}.png", std::process::id()));
    std::fs::write(&picture, png).unwrap();
    let files = ScriptedFiles::answering([Picked::Paths(vec![picture.clone()])]);
    let clipboard =
        crate::support::RecordingClipboard::holding_image(ClipboardImage { width: 30, height: 10, rgba: [200u8, 30, 30, 255].repeat(30 * 10) });
    let mut app = pdfcraft_ui_egui::PdfCraftApp::with_host(crate::support::host_with_files(files), crate::support::services(clipboard));
    app.set_option(&egui::Context::default(), "language", "en").unwrap();
    let blank = pdfcraft_engine::Session::new().create_blank(300.0, 400.0, 1).unwrap();
    app.open_bytes(&egui::Context::default(), "blank.pdf", None, blank.to_vec()).unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        app
    });
    h.run_steps(6);
    h.state_mut().set_option(&egui::Context::default(), "zoom", "100").unwrap();
    h.run_steps(8);

    let page = h.state().views[0].page_screen_rect(0).expect("the page is shown");
    // The screen point of a place on the page, given as fractions from its left and top.
    let on_screen = |x: f32, y: f32| egui::pos2(page.left() + page.width() * x, page.top() + page.height() * y);
    // The middle of the newest comment, as the same fractions.
    let newest = |h: &Harness<'static, pdfcraft_ui_egui::PdfCraftApp>| {
        let s = h.state();
        let a = s.session.get(s.views[0].id).unwrap().info.annotations.iter().max_by_key(|a| a.index).unwrap().clone();
        assert_eq!(a.subtype, "Stamp");
        ((a.rect[0] + a.rect[2]) / 600.0, 1.0 - (a.rect[1] + a.rect[3]) / 800.0)
    };
    let right_click = |h: &mut Harness<'static, pdfcraft_ui_egui::PdfCraftApp>, pos: egui::Pos2| {
        h.hover_at(pos);
        h.run_steps(1);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
            h.run_steps(1);
        }
        h.run_steps(3);
    };
    for (row, x, y) in [("Add clipboard picture here", 0.3, 0.25), ("Add image comment here…", 0.7, 0.6)] {
        right_click(&mut h, on_screen(x, y));
        h.get_by_label(row).click();
        h.run_steps(6);
        let (mx, my) = newest(&h);
        assert!((mx - x).abs() < 0.02 && (my - y).abs() < 0.02, "{row}: at ({x}, {y}), not ({mx}, {my})");
        assert_eq!(h.state().quick_tool, QuickTool::Select);
        // The added comment is selected; let it go, so the next menu is the page's.
        h.key_press(egui::Key::Escape);
        h.run_steps(4);
    }

    // A right-click far from the middle, closed again, then the menu by its key.
    right_click(&mut h, on_screen(0.1, 0.9));
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::F10);
    h.run_steps(4);
    h.get_by_label("Add clipboard picture here").click();
    h.run_steps(6);
    let (mx, my) = newest(&h);
    let view = h.state().views[0].viewport_rect();
    let hung = ((view.center().x - page.left()) / page.width(), (view.center().y - page.top()) / page.height());
    assert!((mx - hung.0).abs() < 0.05 && (my - hung.1).abs() < 0.05, "at the view's middle {hung:?}, not ({mx}, {my})");
    let _ = std::fs::remove_file(&picture);
}

/// Where the middle of the view is between pages, the page menu opened by its key still has a
/// place: what is on screen of the current page. A two-page spread has the pages' gap there, and
/// so can a continuous view.
#[test]
fn the_menu_key_between_pages_puts_an_image_comment_on_the_current_page() {
    use craft::platform::clipboard::ClipboardImage;

    for layout in ["two-up", "continuous"] {
        let clipboard =
            crate::support::RecordingClipboard::holding_image(ClipboardImage { width: 30, height: 10, rgba: [200u8, 30, 30, 255].repeat(30 * 10) });
        let mut app = crate::support::app_with_clipboard(clipboard);
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        let blank = pdfcraft_engine::Session::new().create_blank(300.0, 400.0, 2).unwrap();
        app.open_bytes(&egui::Context::default(), "blank.pdf", None, blank.to_vec()).unwrap();
        let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
            crate::support::install_runtime(&cc.egui_ctx);
            app
        });
        h.run_steps(6);
        h.state_mut().set_option(&egui::Context::default(), "layout", layout).unwrap();
        h.run_steps(8);
        if layout == "continuous" {
            h.state_mut().set_option(&egui::Context::default(), "zoom", "100").unwrap();
            h.run_steps(8);
            // Scroll until the gap between the pages is in the middle of the view.
            let middle = h.state().views[0].viewport_rect().center();
            h.hover_at(middle);
            for _ in 0..4 {
                let s = h.state();
                let (Some(first), Some(second)) = (s.views[0].page_screen_rect(0), s.views[0].page_screen_rect(1)) else { break };
                let off = (first.bottom() + second.top()) / 2.0 - middle.y;
                if off.abs() < 1.0 {
                    break;
                }
                h.event(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, -off),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::NONE,
                    source: egui::MouseWheelSource::Unknown,
                });
                h.run_steps(30);
            }
        }
        let view = h.state().views[0].viewport_rect();
        // A click in the gap gives the page view the keys.
        h.hover_at(view.center());
        h.run_steps(1);
        for pressed in [true, false] {
            let pos = view.center();
            h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
            h.run_steps(1);
        }
        h.run_steps(4);
        let current = h.state().views[0].current();
        let pages: Vec<_> = (0..2).filter_map(|p| h.state().views[0].page_screen_rect(p)).collect();
        assert_eq!(pages.len(), 2, "{layout}: both pages are on screen");
        assert!(!pages.iter().any(|p| p.contains(view.center())), "{layout}: the view's middle {:?} is between {pages:?}", view.center());
        let page = pages[current];
        let shown = page.intersect(view);

        h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::F10);
        h.run_steps(4);
        h.get_by_label("Add clipboard picture here").click();
        h.run_steps(6);
        let s = h.state();
        let annotations = &s.session.get(s.views[0].id).unwrap().info.annotations;
        assert_eq!(annotations.len(), 1, "{layout}: the picture was added");
        let a = &annotations[0];
        assert_eq!(a.page, current, "{layout}: on the current page");
        let at =
            egui::pos2(page.left() + page.width() * (a.rect[0] + a.rect[2]) / 600.0, page.bottom() - page.height() * (a.rect[1] + a.rect[3]) / 800.0);
        assert!(shown.contains(at), "{layout}: on the part on screen {shown:?}, not {at:?}");
        assert!((at - shown.center()).length() < shown.size().min_elem() / 4.0, "{layout}: towards its middle, {shown:?}, not {at:?}");
    }
}
