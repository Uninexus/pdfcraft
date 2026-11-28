use crate::support::AppHarness as _;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_engine::{Edit, NewField, Session};
use pdfcraft_ui_egui::PdfCraftApp;

/// Sign, Check before signing names a field that runs a script.
#[test]
fn the_check_before_signing_names_a_scripted_field() {
    let bytes = Session::new().create_blank(300.0, 400.0, 1).unwrap();
    let mut h: Harness<'static, PdfCraftApp> = Harness::builder().with_size(egui::vec2(1200.0, 800.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "s.pdf", None, bytes.to_vec()).unwrap();
        app
    });
    crate::support::settle(&mut h);
    let ctx = h.ctx.clone();
    let text = NewField::Text { multiline: false };
    assert!(h.state_mut().apply_edit(&ctx, Edit::AddField { name: Some("total".into()), page: 0, rect: [20.0, 100.0, 200.0, 120.0], kind: text }));
    let script = Edit::SetFieldScript { name: "total".into(), event: "calculate".into(), script: Some("event.value = 1;".into()) };
    assert!(h.state_mut().apply_edit(&ctx, script));
    h.run_steps(2);
    assert!(h.execute("sign.preview"));
    h.run_steps(3);
    h.get_by_role_and_label(egui::accesskit::Role::Dialog, "Check before signing");
    h.get_by_label_contains("Form fields with actions: 1");
    h.get_by_label("total");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.query_by_label_contains("Form fields with actions").is_none());
}
