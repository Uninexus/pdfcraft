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

/// The Undo history panel names a state, goes back through the steps, and restores the checkpoint
/// as one undoable step, all from buttons and list rows.
#[test]
fn the_history_panel_takes_and_restores_checkpoints() {
    let bytes = Session::new().create_blank(300.0, 400.0, 1).unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "h.pdf", None, bytes.to_vec()).unwrap();
        app.set_option(&egui::Context::default(), "panel", "history").unwrap();
        app
    });
    crate::support::settle(&mut h);
    let ctx = h.ctx.clone();
    let title = |h: &Harness<'static, PdfCraftApp>| {
        let s = h.state();
        s.session.get(s.views[0].id).unwrap().info.title.clone()
    };
    let set = |h: &mut Harness<'static, PdfCraftApp>, value: &str| {
        assert!(h.state_mut().apply_edit(&ctx, Edit::SetInfo { key: "Title".into(), value: value.into() }));
        h.run_steps(2);
    };
    set(&mut h, "one");
    h.get_by_label("Add checkpoint").click();
    h.run_steps(3);
    assert_eq!(crate::support::shown_notice(&h).as_deref(), Some("Checkpoint added: Checkpoint 1"));
    set(&mut h, "two");
    set(&mut h, "three");

    h.get_by_label_contains("Undo 2:").click();
    h.run_steps(2);
    h.get_by_label("Go to this step").click();
    h.run_steps(3);
    assert_eq!(title(&h).as_deref(), Some("one"));
    assert!(h.execute("edit.redo"));
    assert!(h.execute("edit.redo"));
    h.run_steps(2);
    assert_eq!(title(&h).as_deref(), Some("three"));

    // Taking it selected it, so its buttons act on it.
    h.get_by_label("Restore checkpoint").click();
    h.run_steps(3);
    assert_eq!(title(&h).as_deref(), Some("one"));
    assert!(h.execute("edit.undo"));
    h.run_steps(2);
    assert_eq!(title(&h).as_deref(), Some("three"), "restoring is one step, and Undo takes it back");

    h.get_by_label("Delete checkpoint").click();
    h.run_steps(3);
    assert_eq!(h.state().session.get(h.state().views[0].id).unwrap().checkpoints().len(), 0);
    assert!(!h.execute("edit.checkpoint_restore"), "nothing is selected any more");
}

/// A step that takes content out drops the checkpoints, and says so.
#[test]
fn removing_hidden_content_discards_the_checkpoints_and_says_so() {
    let bytes = Session::new().create_blank(300.0, 400.0, 1).unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "h.pdf", None, bytes.to_vec()).unwrap();
        app
    });
    crate::support::settle(&mut h);
    let ctx = h.ctx.clone();
    assert!(h.execute("edit.checkpoint"));
    h.run_steps(2);
    assert_eq!(h.state().session.get(h.state().views[0].id).unwrap().checkpoints(), ["Checkpoint 1"]);
    assert!(h.state_mut().apply_edit(&ctx, Edit::Sanitize));
    h.run_steps(2);
    assert!(h.state().session.get(h.state().views[0].id).unwrap().checkpoints().is_empty());
    let notice = crate::support::shown_notice(&h).unwrap_or_default();
    assert!(notice.starts_with("Checkpoints were discarded"), "{notice}");
}

/// The panel by keyboard alone: Tab reaches its controls in order, arrows choose a step and
/// Enter goes to it.
#[test]
fn the_history_panel_works_by_keyboard() {
    use egui_kittest::kittest::NodeT;
    let bytes = Session::new().create_blank(300.0, 400.0, 1).unwrap();
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 900.0)).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "h.pdf", None, bytes.to_vec()).unwrap();
        app.set_option(&egui::Context::default(), "panel", "history").unwrap();
        app
    });
    crate::support::settle(&mut h);
    let ctx = h.ctx.clone();
    for title in ["one", "two"] {
        assert!(h.state_mut().apply_edit(&ctx, Edit::SetInfo { key: "Title".into(), value: title.into() }));
    }
    h.run_steps(3);
    let focused = |h: &Harness<'static, PdfCraftApp>| {
        h.root().children_recursive().find(|n| n.is_focused()).and_then(|n| n.accesskit_node().label()).unwrap_or_default()
    };
    let tab_to = |h: &mut Harness<'static, PdfCraftApp>, name: &str| {
        for _ in 0..90 {
            h.key_press(egui::Key::Tab);
            h.run_steps(2);
            if focused(h) == name {
                return;
            }
        }
        panic!("Tab never reached {name:?}");
    };
    tab_to(&mut h, "Checkpoint name");
    tab_to(&mut h, "Add checkpoint");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    let id = h.state().views[0].id;
    assert_eq!(h.state().session.get(id).unwrap().checkpoints(), ["Checkpoint 1"]);
    tab_to(&mut h, "Undo history");
    for key in [egui::Key::Home, egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::Enter] {
        h.key_press(key);
        h.run_steps(3);
    }
    assert_eq!(h.state().session.get(id).unwrap().history().1.len(), 2, "both changes are taken back");
}
