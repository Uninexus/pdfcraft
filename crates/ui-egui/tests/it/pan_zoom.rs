//! The Pan and zoom panel in the real shell.

use egui::Key;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use pdfcraft_engine::Session;
use pdfcraft_ui_egui::PdfCraftApp;

fn overview_says(h: &Harness<'static, PdfCraftApp>) -> String {
    h.get_by_label_contains("Page overview").accesskit_node().value().unwrap_or_default()
}

#[test]
fn the_overview_pans_by_key_and_pointer_and_zooms_without_leaving_the_page() {
    let bytes = Session::new().create_blank(600.0, 800.0, 3).unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "p.pdf", None, bytes.to_vec()).unwrap();
        app.set_option(&egui::Context::default(), "panel", "panzoom").unwrap();
        app
    });
    crate::support::settle(&mut h);
    let zoom = |h: &Harness<'static, PdfCraftApp>| h.state().views[0].zoom();
    for _ in 0..6 {
        assert!(h.state_mut().execute(&egui::Context::default(), "view.zoom.in"));
        h.run_steps(3);
    }
    crate::support::settle(&mut h);
    let zoomed = zoom(&h);
    let before = overview_says(&h);
    assert!(before.starts_with("Showing"), "{before}");

    h.get_by_label_contains("Page overview").focus();
    h.run_steps(2);
    for _ in 0..3 {
        h.key_press(Key::ArrowDown);
        h.run_steps(3);
    }
    crate::support::settle(&mut h);
    let lower = overview_says(&h);
    assert_ne!(lower, before, "an arrow key moves the window");
    assert_eq!(h.state().views[0].current(), 0);

    // Far past the bottom edge: it stops at the page's end instead of turning to the next page.
    for _ in 0..40 {
        h.key_press(Key::ArrowDown);
        h.run_steps(2);
    }
    crate::support::settle(&mut h);
    assert!(overview_says(&h).contains("to 100% down"), "{}", overview_says(&h));
    assert_eq!(h.state().views[0].current(), 0);

    // A click near the top of the picture brings the top back.
    let picture = h.get_by_label_contains("Page overview").rect();
    for pressed in [true, false] {
        let pos = picture.center_top() + egui::vec2(0.0, 3.0);
        h.event(egui::Event::PointerMoved(pos));
        h.event(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
        h.run_steps(2);
    }
    crate::support::settle(&mut h);
    assert!(overview_says(&h).contains(", 0% to"), "{}", overview_says(&h));

    h.get_by_label_contains("Page overview").focus();
    h.run_steps(2);
    h.key_press(Key::Minus);
    h.run_steps(3);
    assert!(zoom(&h) < zoomed, "minus zooms out");
    if let Ok(path) = std::env::var("PDFCRAFT_PAN_ZOOM_SHOT") {
        let _gpu = crate::gpu();
        h.render().unwrap().save(path).unwrap();
    }
}
