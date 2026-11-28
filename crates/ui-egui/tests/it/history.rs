use crate::support::AppHarness as _;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_engine::{Edit, Session};
use pdfcraft_ui_egui::PdfCraftApp;

/// Edit, Undo history goes back several steps at once, and forward again.
#[test]
fn the_history_dialog_goes_back_and_forward_several_steps() {
    let bytes = Session::new().create_blank(300.0, 400.0, 1).unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "h.pdf", None, bytes.to_vec()).unwrap();
        app
    });
    crate::support::settle(&mut h);
    let ctx = h.ctx.clone();
    for title in ["one", "two", "three"] {
        assert!(h.state_mut().apply_edit(&ctx, Edit::SetInfo { key: "Title".into(), value: title.into() }));
    }
    h.run_steps(2);
    let title = |h: &Harness<'static, PdfCraftApp>| {
        let s = h.state();
        s.session.get(s.views[0].id).unwrap().info.title.clone()
    };
    assert!(h.execute("edit.history"));
    h.run_steps(3);
    h.get_by_label_contains("Undo 2:").click();
    h.run_steps(2);
    h.get_by_label("Go to this step").click();
    h.run_steps(3);
    assert_eq!(title(&h).as_deref(), Some("one"));
    // One notice for the whole jump, not one for each step.
    assert_eq!(crate::support::shown_notice(&h).as_deref(), Some("Steps taken back: 2"));
    assert_eq!(h.query_all_by_label_contains("Undid").count(), 0);

    assert!(h.execute("edit.history"));
    h.run_steps(3);
    h.get_by_label_contains("Redo 2:").click();
    h.run_steps(2);
    h.get_by_label("Go to this step").click();
    h.run_steps(3);
    assert_eq!(title(&h).as_deref(), Some("three"));
}
