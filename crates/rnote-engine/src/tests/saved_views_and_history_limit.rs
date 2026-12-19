//! Saved views of the canvas, and the limit of the undo history.

use crate::engine::{EngineConfig, EngineSnapshot};
use crate::pens::PenStyle;
use crate::{Camera, Engine};
use p2d::math::Vector2;
use rnote_compose::PenEvent;
use rnote_compose::penpath::Element;
use std::collections::HashSet;
use std::time::Instant;

fn engine() -> Engine {
    let mut engine = Engine::default();
    let _ = engine.camera.set_size(Vector2::new(800.0, 600.0));
    let _ = engine.change_pen_style(PenStyle::Brush);
    engine
}

fn draw_line(engine: &mut Engine, y: f64) {
    let now = Instant::now();
    for (i, x) in [100.0, 150.0, 200.0, 250.0].into_iter().enumerate() {
        let element = Element::new(Vector2::new(x, y), 0.5);
        let event = if i < 3 {
            PenEvent::Down {
                element,
                modifier_keys: HashSet::new(),
            }
        } else {
            PenEvent::Up {
                element,
                modifier_keys: HashSet::new(),
            }
        };
        let _ = engine.handle_pen_event(event, None, now);
    }
}

fn view(engine: &Engine) -> (Vector2, f64, f64) {
    (
        engine.camera.viewport_center(),
        engine.camera.total_zoom(),
        engine.camera.rotation(),
    )
}

fn assert_same_view(a: (Vector2, f64, f64), b: (Vector2, f64, f64)) {
    assert!((a.0 - b.0).length() < 1e-6, "{a:?} != {b:?}");
    assert!((a.1 - b.1).abs() < 1e-9, "{a:?} != {b:?}");
    assert!((a.2 - b.2).abs() < 1e-9, "{a:?} != {b:?}");
}

#[test]
fn a_saved_view_brings_back_position_zoom_and_rotation() {
    let mut engine = engine();
    let _ = engine.camera.zoom_to(2.5);
    let _ = engine.camera.set_rotation(0.6);
    let _ = engine
        .camera
        .set_viewport_center(Vector2::new(1234.0, -567.0));
    let saved = view(&engine);
    let (index, flags) = engine.save_viewport(None);
    assert_eq!(index, 0);
    assert!(flags.store_modified);
    assert_eq!(engine.saved_viewports()[0].name, "View 1");

    // Somewhere else entirely.
    let _ = engine.camera.zoom_to(0.4);
    let _ = engine.camera.set_rotation(-1.2);
    let _ = engine.camera.set_viewport_center(Vector2::new(-50.0, 90.0));
    let _ = engine.go_to_viewport(0);
    assert_same_view(view(&engine), saved);

    // A view that does not exist changes nothing.
    let flags = engine.go_to_viewport(7);
    assert!(!flags.redraw && !flags.store_modified);
    assert_same_view(view(&engine), saved);
}

#[test]
fn views_are_named_renamed_and_removed() {
    let mut engine = engine();
    let _ = engine.save_viewport(None);
    let _ = engine.save_viewport(Some("  Detail  ".to_string()));
    let _ = engine.save_viewport(Some("   ".to_string()));
    let names = |engine: &Engine| -> Vec<String> {
        engine
            .saved_viewports()
            .iter()
            .map(|viewport| viewport.name.clone())
            .collect()
    };
    assert_eq!(names(&engine), ["View 1", "Detail", "View 2"]);

    assert!(engine.rename_viewport(0, "Overview").store_modified);
    assert!(!engine.rename_viewport(0, "  ").store_modified);
    assert!(!engine.rename_viewport(9, "Nope").store_modified);
    assert_eq!(names(&engine), ["Overview", "Detail", "View 2"]);

    assert!(engine.remove_viewport(1).store_modified);
    assert!(!engine.remove_viewport(5).store_modified);
    assert_eq!(names(&engine), ["Overview", "View 2"]);
    // The free number is used again.
    let _ = engine.save_viewport(None);
    assert_eq!(names(&engine), ["Overview", "View 2", "View 1"]);

    assert!(engine.clear_viewports().store_modified);
    assert!(!engine.clear_viewports().store_modified);
    assert!(engine.saved_viewports().is_empty());
}

#[test]
fn views_are_saved_with_the_document_and_bad_ones_are_harmless() {
    let mut engine = engine();
    let _ = engine.camera.zoom_to(1.75);
    let _ = engine
        .camera
        .set_viewport_center(Vector2::new(300.0, 400.0));
    let _ = engine.save_viewport(Some("Corner".to_string()));
    let expected = engine.saved_viewports().to_vec();

    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.camera.set_size(Vector2::new(800.0, 600.0));
    let _ = loaded.load_snapshot(snapshot);
    assert_eq!(loaded.saved_viewports(), expected);

    // Values that make no sense, as a broken file could hold them.
    loaded.document.viewports[0].zoom = f64::NAN;
    loaded.document.viewports[0].rotation = f64::INFINITY;
    loaded.document.viewports[0].center = [f64::NAN, 5.0];
    let before = view(&loaded);
    let _ = loaded.go_to_viewport(0);
    let after = view(&loaded);
    assert!(after.0.x.is_finite() && after.0.y.is_finite());
    assert!((after.1 - Camera::ZOOM_DEFAULT * loaded.camera.scale_factor()).abs() < 1e-9);
    assert_eq!(after.2, before.2);
}

#[test]
fn the_history_holds_as_many_steps_as_the_setting_says() {
    let mut engine = engine();
    engine.config.write().history_limit = 12;
    for i in 0..30 {
        draw_line(&mut engine, 100.0 + 10.0 * f64::from(i));
    }
    assert_eq!(engine.store.stroke_keys_as_rendered().len(), 30);
    assert_eq!(engine.undo_steps(), 12);
    // Exactly that many strokes can be taken back.
    let mut undone = 0;
    while engine.can_undo() {
        let _ = engine.undo(Instant::now());
        undone += 1;
    }
    assert_eq!(undone, 12);
    assert_eq!(engine.store.stroke_keys_as_rendered().len(), 18);
}

#[test]
fn lowering_the_limit_drops_the_oldest_steps_and_the_limit_stays_in_range() {
    let mut engine = engine();
    engine.config.write().history_limit = 50;
    for i in 0..20 {
        draw_line(&mut engine, 100.0 + 10.0 * f64::from(i));
    }
    assert_eq!(engine.undo_steps(), 20);

    // Below the allowed range: the smallest limit applies, with the next recorded step.
    engine.config.write().history_limit = 0;
    draw_line(&mut engine, 500.0);
    assert_eq!(engine.undo_steps(), EngineConfig::HISTORY_LIMIT_MIN);
    // The newest steps are the ones that are kept.
    let _ = engine.undo(Instant::now());
    assert_eq!(engine.store.stroke_keys_as_rendered().len(), 20);

    // Above it: the largest.
    engine.config.write().history_limit = usize::MAX;
    draw_line(&mut engine, 600.0);
    assert!(engine.undo_steps() <= EngineConfig::HISTORY_LIMIT_MAX);
}
