//! Add a stamp: the palette and placing stamps on the page.

use crate::support::AppHarness as _;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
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

#[test]
fn first_custom_stamp_uses_the_current_language_then_keeps_the_saved_category() {
    if crate::support::skip_without_catalogs("first_custom_stamp_uses_the_current_language_then_keeps_the_saved_category") {
        return;
    }
    use pdfcraft_ui_egui::i18n::{Lang, tr};
    let Some(romanian) = Lang::from_code("ro") else {
        eprintln!(
            "skipping first_custom_stamp_uses_the_current_language_then_keeps_the_saved_category: Romanian interface language is not available"
        );
        return;
    };
    let expected = tr(romanian, "My stamps").to_owned();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "ro").unwrap();
        app
    });
    h.run_steps(4);
    let mut png = Vec::new();
    image::RgbImage::from_pixel(8, 8, image::Rgb([20, 120, 220])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    let create = |h: &mut Harness<'static, pdfcraft_ui_egui::PdfCraftApp>, category: Option<&str>| {
        let ctx = h.ctx.clone();
        h.state_mut().start_custom_stamp(&ctx, "sample.png".into(), png.clone());
        h.run_steps(2);
        let id = h.state().dialogs.open_dialogs().last().expect("stamp dialog").id;
        if let Some(category) = category {
            h.state_mut().dialogs.set_json_field(&ctx, id, "category", serde_json::json!(category)).unwrap();
        }
        h.state_mut().dialogs.confirm_by_id(&ctx, id);
        h.run_steps(3);
    };
    create(&mut h, None);
    assert_eq!(h.state().custom_stamps[0].category, expected);
    h.set_option("language", "en").unwrap();
    h.run_steps(4);
    create(&mut h, None);
    assert_eq!(h.state().custom_stamps[1].category, expected, "the stored category is not translated again");
    create(&mut h, Some("Company"));
    h.set_option("language", "ro").unwrap();
    h.run_steps(4);
    create(&mut h, None);
    assert_eq!(h.state().custom_stamps[2].category, "Company");
    assert_eq!(h.state().custom_stamps[3].category, "Company", "the most recent explicit category wins");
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
        // The picture waits for its place; Enter takes the page's middle.
        h.key_press(egui::Key::Enter);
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
    h.key_press(egui::Key::Enter);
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

/// The command, as the Add comments rows run it, lets the user choose the place: a click on any
/// page shown, or the marker moved by the arrows. Escape, a right-click and a click between pages
/// add nothing. The page menu between pages has no place for "Add comment" either.
#[test]
fn an_image_comment_from_the_command_goes_where_the_user_chooses() {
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
        h.state_mut().set_option(&egui::Context::default(), "zoom", "50").unwrap();
        h.run_steps(8);

        // Each comment's page and its middle in user space.
        let comments = |h: &Harness<'static, pdfcraft_ui_egui::PdfCraftApp>| {
            let s = h.state();
            let doc = s.session.get(s.views[0].id).unwrap();
            doc.info.annotations.iter().map(|a| (a.page, (a.rect[0] + a.rect[2]) / 2.0, (a.rect[1] + a.rect[3]) / 2.0)).collect::<Vec<_>>()
        };
        let click = |h: &mut Harness<'static, pdfcraft_ui_egui::PdfCraftApp>, pos: egui::Pos2, button: egui::PointerButton| {
            h.hover_at(pos);
            h.run_steps(1);
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE });
                h.run_steps(1);
            }
            h.run_steps(4);
        };
        let choose = |h: &mut Harness<'static, pdfcraft_ui_egui::PdfCraftApp>| {
            assert!(h.execute("comment.image_clipboard"));
            h.run_steps(8);
            assert!(comments(h).is_empty(), "the picture waits for its place");
        };
        let first = h.state().views[0].page_screen_rect(0).expect("the first page is shown");
        let second = h.state().views[0].page_screen_rect(1).expect("the second page is shown");
        let gap = if layout == "two-up" {
            egui::pos2((first.right() + second.left()) / 2.0, first.center().y)
        } else {
            egui::pos2(first.center().x, (first.bottom() + second.top()) / 2.0)
        };
        assert!(!first.contains(gap) && !second.contains(gap), "{layout}: {gap:?} is between {first:?} and {second:?}");
        let on_second = egui::pos2(second.left() + second.width() * 0.25, second.top() + second.height() * 0.2);
        assert!(h.state().views[0].viewport_rect().contains(on_second), "{layout}: {on_second:?} is on screen");

        choose(&mut h);
        h.key_press(egui::Key::Escape);
        h.run_steps(4);
        click(&mut h, on_second, egui::PointerButton::Primary);
        assert!(comments(&h).is_empty(), "{layout}: Escape let the picture go");

        choose(&mut h);
        click(&mut h, on_second, egui::PointerButton::Secondary);
        h.key_press(egui::Key::Escape);
        h.run_steps(4);
        click(&mut h, on_second, egui::PointerButton::Primary);
        assert!(comments(&h).is_empty(), "{layout}: a right-click let the picture go");

        choose(&mut h);
        click(&mut h, gap, egui::PointerButton::Primary);
        assert!(comments(&h).is_empty(), "{layout}: there is no page between the pages");
        click(&mut h, on_second, egui::PointerButton::Primary);
        let placed = comments(&h);
        assert_eq!(placed.len(), 1, "{layout}: the click placed it");
        let (page, x, y) = placed[0];
        assert_eq!(page, 1, "{layout}: on the page clicked, which was not the current one");
        assert!((x - 75.0).abs() < 6.0 && (y - 320.0).abs() < 6.0, "{layout}: centred on the click, not at ({x}, {y})");
        h.key_press(egui::Key::Delete);
        h.run_steps(5);
        assert!(comments(&h).is_empty(), "{layout}: it was selected");

        // By keys alone: the marker starts at the current page's middle and the arrows move it.
        choose(&mut h);
        let page = h.state().views[0].current();
        let start = h.state().views[0].note_marker_screen_pos().expect("a marker shows where Enter would put it");
        for _ in 0..3 {
            h.key_press(egui::Key::ArrowRight);
            h.run_steps(2);
        }
        h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowDown);
        h.run_steps(2);
        let moved = h.state().views[0].note_marker_screen_pos().expect("the marker");
        assert!(moved.x > start.x && moved.y > start.y, "{layout}: the arrows move it: {start:?} to {moved:?}");
        h.key_press(egui::Key::Enter);
        h.run_steps(6);
        let placed = comments(&h);
        assert_eq!(placed.len(), 1, "{layout}: Enter placed it");
        let (on, x, y) = placed[0];
        assert_eq!(on, page, "{layout}: on the marker's page");
        assert!(x > 155.0 && y < 195.0, "{layout}: right of and below the page's middle, not at ({x}, {y})");
        assert!(h.state().views[0].note_marker_screen_pos().is_none(), "{layout}: the marker is gone");

        // The comments just added are in the way of nothing between the pages.
        h.key_press(egui::Key::Escape);
        h.run_steps(4);
        let first = h.state().views[0].page_screen_rect(0).expect("the first page");
        let second = h.state().views[0].page_screen_rect(1).expect("the second page");
        let gap = if layout == "two-up" {
            egui::pos2((first.right() + second.left()) / 2.0, first.center().y)
        } else {
            egui::pos2(first.center().x, (first.bottom() + second.top()) / 2.0)
        };
        click(&mut h, gap, egui::PointerButton::Secondary);
        assert!(h.get_by_label("Add comment").accesskit_node().is_disabled(), "{layout}: no place for a comment between pages");
        h.key_press(egui::Key::Escape);
        h.run_steps(4);
        click(&mut h, first.left_top() + egui::vec2(20.0, 20.0), egui::PointerButton::Secondary);
        assert!(!h.get_by_label("Add comment").accesskit_node().is_disabled(), "{layout}: on a page there is");
    }
}

/// The Add comments row itself: the page view takes the keys from the row, so Enter places the
/// picture at once and Escape lets it go.
#[test]
fn the_add_comments_picture_row_hands_the_keys_to_the_page() {
    use craft::platform::clipboard::ClipboardImage;
    use pdfcraft_ui_egui::LeftPanel;

    let clipboard =
        crate::support::RecordingClipboard::holding_image(ClipboardImage { width: 30, height: 10, rgba: [200u8, 30, 30, 255].repeat(30 * 10) });
    let mut app = crate::support::app_with_clipboard(clipboard);
    app.set_option(&egui::Context::default(), "language", "en").unwrap();
    let blank = pdfcraft_engine::Session::new().create_blank(300.0, 400.0, 1).unwrap();
    app.open_bytes(&egui::Context::default(), "blank.pdf", None, blank.to_vec()).unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        app
    });
    h.run_steps(6);
    h.state_mut().left = LeftPanel::Tool("comment");
    h.run_steps(6);
    let count = |h: &Harness<'static, pdfcraft_ui_egui::PdfCraftApp>| {
        let s = h.state();
        s.session.get(s.views[0].id).unwrap().info.annotations.len()
    };
    for (key, added) in [(egui::Key::Escape, 0), (egui::Key::Enter, 1)] {
        h.get_by_label("Clipboard picture").click();
        h.run_steps(8);
        assert_eq!(count(&h), 0, "the picture waits");
        h.key_press(key);
        h.run_steps(6);
        assert_eq!(count(&h), added, "{key:?}");
    }
    // The row run by its key: that press places nothing by itself.
    h.get_by_label("Clipboard picture").focus();
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(8);
    assert_eq!(count(&h), 1, "the picture waits");
    h.key_press(egui::Key::Enter);
    h.run_steps(6);
    assert_eq!(count(&h), 2);
}

/// A blank two-page document with a picture on the clipboard, in a window.
fn picture_harness(width: f32, height: f32, pages: usize) -> Harness<'static, pdfcraft_ui_egui::PdfCraftApp> {
    use craft::platform::clipboard::ClipboardImage;

    let clipboard =
        crate::support::RecordingClipboard::holding_image(ClipboardImage { width: 30, height: 10, rgba: [200u8, 30, 30, 255].repeat(30 * 10) });
    let mut app = crate::support::app_with_clipboard(clipboard);
    app.set_option(&egui::Context::default(), "language", "en").unwrap();
    let blank = pdfcraft_engine::Session::new().create_blank(f64::from(width), f64::from(height), pages).unwrap();
    app.open_bytes(&egui::Context::default(), "blank.pdf", None, blank.to_vec()).unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        app
    });
    h.run_steps(6);
    h
}

/// The picture comments in the first document.
fn pictures(h: &Harness<'static, pdfcraft_ui_egui::PdfCraftApp>) -> usize {
    let s = h.state();
    s.session.get(s.views[0].id).unwrap().info.annotations.iter().filter(|a| a.subtype == "Stamp").count()
}

/// A click on the first page, near its top left.
fn click_page(h: &mut Harness<'static, pdfcraft_ui_egui::PdfCraftApp>) {
    let page = h.state().views[0].page_screen_rect(0).expect("the first page is shown");
    let pos = page.left_top() + egui::vec2(page.width() * 0.2, page.height() * 0.2);
    h.hover_at(pos);
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        h.run_steps(1);
    }
    h.run_steps(6);
}

fn wait_for_place(h: &mut Harness<'static, pdfcraft_ui_egui::PdfCraftApp>) {
    assert!(h.execute("comment.image_clipboard"));
    h.run_steps(8);
    assert_eq!(pictures(h), 0, "the picture waits for its place");
    assert!(h.state().views[0].note_marker_screen_pos().is_some(), "with its marker");
}

/// Full screen entered while a picture waits: a click there turns the page and adds nothing, the
/// arrows move no marker, and the picture is still gone on leaving.
#[test]
fn full_screen_lets_a_waiting_picture_go() {
    let mut h = picture_harness(300.0, 400.0, 2);
    wait_for_place(&mut h);
    assert!(h.execute("view.full_screen"));
    h.run_steps(8);
    assert!(h.state().views[0].note_marker_screen_pos().is_none(), "no marker in full screen");
    click_page(&mut h);
    assert_eq!(pictures(&h), 0, "a click in full screen adds nothing");
    assert!(h.execute("view.full_screen"));
    h.run_steps(8);
    h.state_mut().views[0].go_to_page(0);
    h.run_steps(6);
    click_page(&mut h);
    assert_eq!(pictures(&h), 0, "nor afterwards");
}

/// Organize pages entered while a picture waits: back at the pages, a click adds nothing.
#[test]
fn organize_pages_lets_a_waiting_picture_go() {
    let mut h = picture_harness(300.0, 400.0, 2);
    wait_for_place(&mut h);
    h.state_mut().views[0].open_organize();
    h.run_steps(6);
    h.state_mut().views[0].organize = false;
    h.run_steps(8);
    click_page(&mut h);
    assert_eq!(pictures(&h), 0);
}

/// Choosing any tool, the Select tool included, lets the waiting picture go.
#[test]
fn choosing_a_tool_lets_a_waiting_picture_go() {
    for command in ["view.select_tool", "view.hand_tool", "comment.ink", "comment.note", "view.marquee_zoom", "edit.text"] {
        let mut h = picture_harness(300.0, 400.0, 1);
        wait_for_place(&mut h);
        assert!(h.execute(command), "{command}");
        h.run_steps(8);
        let chosen = h.state().quick_tool;
        click_page(&mut h);
        assert_eq!(pictures(&h), 0, "{command}: the click was the tool's");
        if !matches!(chosen, QuickTool::MarqueeZoom | QuickTool::AddText) {
            assert_eq!(h.state().quick_tool, chosen, "{command}: the tool stays chosen");
        }
    }
}

/// Escape lets the picture go when the keyboard has left the page view, and still belongs to an
/// open dialog first.
#[test]
fn escape_away_from_the_page_lets_a_waiting_picture_go() {
    use pdfcraft_ui_egui::LeftPanel;

    let mut h = picture_harness(300.0, 400.0, 1);
    h.state_mut().left = LeftPanel::Tool("comment");
    h.run_steps(6);
    wait_for_place(&mut h);
    h.get_by_label("Clipboard picture").focus();
    h.run_steps(3);
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    click_page(&mut h);
    assert_eq!(pictures(&h), 0, "Escape from the panel let it go");

    wait_for_place(&mut h);
    assert!(h.execute("file.properties"));
    h.run_steps(8);
    let dialog = |h: &Harness<'static, pdfcraft_ui_egui::PdfCraftApp>| h.query_all_by_role(egui::accesskit::Role::Dialog).next().is_some();
    assert!(dialog(&h), "the dialog is open");
    // The Properties dialog keeps the focus where it was; Escape belongs to it once the focus is inside.
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Cancel").focus();
    h.run_steps(3);
    h.key_press(egui::Key::Escape);
    h.run_steps(8);
    assert!(!dialog(&h), "Escape closed the dialog");
    click_page(&mut h);
    assert_eq!(pictures(&h), 1, "and the picture still waited");
}

/// A marker moved past the edge of the view takes the view with it, the right way: the picture's,
/// the sticky note's, and on a turned page.
#[test]
fn a_marker_moved_off_the_screen_is_followed() {
    for turned in [false, true] {
        for command in ["comment.image_clipboard", "comment.note"] {
            let mut h = picture_harness(144.0, 2000.0, 1);
            if turned {
                assert!(h.execute("page.rotate"));
                h.run_steps(8);
            }
            h.state_mut().set_option(&egui::Context::default(), "zoom", "300").unwrap();
            h.run_steps(8);
            assert!(h.execute(command), "{command}");
            h.run_steps(8);
            if command == "comment.note" {
                // The marker shows while the page view has the keys.
                h.get_by_role_and_label(egui::accesskit::Role::Canvas, "Pages").focus();
                h.run_steps(8);
            }
            // Turned a quarter, the long side runs across.
            let key = if turned { egui::Key::ArrowRight } else { egui::Key::ArrowDown };
            let start = h.state().views[0].page_screen_rect(0).expect("the page");
            for step in 0..30 {
                h.key_press_modifiers(egui::Modifiers::SHIFT, key);
                h.run_steps(4);
                let view = h.state().views[0].viewport_rect();
                let at = h.state().views[0].note_marker_screen_pos().expect("the marker");
                assert!(view.expand(1.0).contains(at), "{command}, turned {turned}, step {step}: the marker {at:?} left the view {view:?}");
            }
            let end = h.state().views[0].page_screen_rect(0).expect("the page");
            let (before, after) = if turned { (start.left(), end.left()) } else { (start.top(), end.top()) };
            assert!(after < before - 100.0, "{command}, turned {turned}: the view followed ({before} to {after})");
        }
    }
}

#[test]
fn enter_chooses_and_places_a_focused_custom_stamp() {
    enter_places_focused_stamp(true);
}

#[test]
fn enter_chooses_and_places_a_focused_builtin_stamp() {
    enter_places_focused_stamp(false);
}

fn enter_places_focused_stamp(custom: bool) {
    use crate::support::input::one_frame;

    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 1600.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&cc.egui_ctx, "language", "en").unwrap();
        app.open_bytes(&cc.egui_ctx, "form.pdf", None, include_bytes!("../data/form.pdf").to_vec()).unwrap();
        app.set_option(&cc.egui_ctx, "zoom", "100").unwrap();
        app
    });
    h.run_steps(6);
    assert!(h.execute("comment.stamp"));
    h.run_steps(2);

    let (label, tool) = if custom {
        let mut png = Vec::new();
        image::RgbImage::from_pixel(60, 20, image::Rgb([20, 120, 220]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let ctx = h.ctx.clone();
        h.state_mut().start_custom_stamp(&ctx, "keyboard-stamp.png".into(), png);
        h.run_steps(2);
        h.get_by_label("OK").click();
        h.run_steps(2);
        ("keyboard-stamp", QuickTool::CustomStamp(0))
    } else {
        h.get_all_by_label("APPROVED").next().expect("built-in dynamic stamp").click();
        h.run_steps(2);
        ("APPROVED", QuickTool::Stamp(pdfcraft_engine::StampKind::DynApproved))
    };
    assert_eq!(h.state().quick_tool, tool);

    let page = h.state().views[0].page_screen_rect(0).unwrap();
    let first = page.min + egui::vec2(page.width() * 0.35, page.height() * 0.85);
    let second = page.min + egui::vec2(page.width() * 0.68, page.height() * 0.85);
    let click = |h: &mut Harness<'_, pdfcraft_ui_egui::PdfCraftApp>, pos| {
        one_frame(h, [egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            one_frame(h, [egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }]);
        }
        h.run_steps(4);
    };
    let stamp_count = |h: &Harness<'_, pdfcraft_ui_egui::PdfCraftApp>| {
        let app = h.state();
        let doc = app.session.get(app.views[0].id).unwrap();
        doc.info.annotations.iter().filter(|a| a.subtype == "Stamp").count()
    };
    click(&mut h, first);
    assert_eq!(stamp_count(&h), 1, "the first stamp was placed");
    assert_eq!(h.state().quick_tool, QuickTool::Select, "placing once clears the stamp selection");

    let key = |h: &mut Harness<'_, pdfcraft_ui_egui::PdfCraftApp>, key| {
        for pressed in [true, false] {
            one_frame(h, [egui::Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers: egui::Modifiers::NONE }]);
        }
    };
    key(&mut h, egui::Key::F6);
    // Move the focus lead to the row without making the selection that pointer choice or arrows can make.
    h.get_all_by_label(label).next().unwrap().focus();
    h.run_steps(2);
    let parent = if custom { "Custom stamps" } else { "Stamps" };
    assert!(
        h.get_by_label(parent).is_focused() || h.get_all_by_label(label).next().unwrap().is_focused(),
        "the keyboard focus is in the stamp collection"
    );
    assert_eq!(h.state().quick_tool, QuickTool::Select, "focusing a row does not choose it");
    key(&mut h, egui::Key::Enter);
    let chosen = h.state().quick_tool;
    click(&mut h, second);

    assert_eq!((chosen, stamp_count(&h)), (tool, 2), "Enter chooses the focused stamp and the next page click places it");
    assert_eq!(h.state().quick_tool, QuickTool::Select);
}

#[test]
fn custom_stamp_creation_refuses_restricted_pdfs_but_keeps_unrestricted_pdfs_and_images() {
    use crate::support::{dialog_open, shown_notice};
    use egui_kittest::kittest::Queryable;

    let source = crate::editing::encrypted(crate::support::fixtures::pdf_pages(1), pdfcraft_cos::Algorithm::Aes256, "", "owner", -1 ^ 0b1_0000);
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "destination.pdf", None, crate::support::fixtures::pdf_pages(1)).unwrap();
        app
    });
    h.run_steps(6);
    assert!(h.execute("comment.stamp"));
    let ctx = h.ctx.clone();
    h.state_mut().start_custom_stamp(&ctx, "restricted.pdf".into(), source);
    h.run_steps(2);
    assert!(h.state().custom_stamps.is_empty(), "a restricted PDF cannot enter the stamp library");
    assert!(!dialog_open(&h), "refusal happens before the Create Custom Stamp dialog opens");
    let notice = shown_notice(&h).expect("the user is told why this file cannot be a custom stamp");
    assert!(notice.contains("restricted.pdf"), "the notice names the source: {notice}");
    assert!(notice.to_lowercase().contains("security settings don't allow copying pages"), "the notice gives the placement restriction: {notice}");

    let add = |h: &mut Harness<'static, pdfcraft_ui_egui::PdfCraftApp>, name: &str, bytes: Vec<u8>| {
        let ctx = h.ctx.clone();
        h.state_mut().start_custom_stamp(&ctx, name.into(), bytes);
        h.run_steps(2);
        h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Create Custom Stamp");
        h.get_by_label("OK").click();
        h.run_steps(2);
    };

    add(&mut h, "allowed.pdf", crate::support::fixtures::pdf_pages(1));
    assert_eq!(h.state().custom_stamps.len(), 1, "an unrestricted PDF still reaches the library");

    let mut png = Vec::new();
    image::RgbImage::from_pixel(24, 12, image::Rgb([40, 100, 180])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
    add(&mut h, "image.png", png);
    assert_eq!(h.state().custom_stamps.len(), 2, "an image still reaches the library");
}
