//! The nudge tool.

use crate::Engine;
use crate::engine::EngineSnapshot;
use crate::pens::PenStyle;
use crate::pens::pensconfig::toolsconfig::ToolStyle;
use crate::store::StrokeKey;
use crate::strokes::Stroke;
use p2d::math::Vector2;
use rnote_compose::PenEvent;
use rnote_compose::builders::PenPathBuilderType;
use rnote_compose::penpath::Element;
use std::collections::HashSet;
use std::time::Instant;

fn down(pos: Vector2) -> PenEvent {
    PenEvent::Down {
        element: Element::new(pos, 0.5),
        modifier_keys: HashSet::new(),
    }
}

fn up(pos: Vector2) -> PenEvent {
    PenEvent::Up {
        element: Element::new(pos, 0.5),
        modifier_keys: HashSet::new(),
    }
}

/// Draws a horizontal line from x = 100 to x = 900 at `y` and returns its key.
fn draw_line(engine: &mut Engine, y: f64, builder: PenPathBuilderType) -> StrokeKey {
    engine.config.write().pens_config.brush_config.builder_type = builder;
    let _ = engine.change_pen_style(PenStyle::Brush);
    let before: HashSet<StrokeKey> = engine.store.keys_unordered().into_iter().collect();
    let now = Instant::now();
    let n = 160;
    for i in 0..=n {
        let pos = Vector2::new(100.0 + 5.0 * i as f64, y);
        let event = if i < n { down(pos) } else { up(pos) };
        let _ = engine.handle_pen_event(event, None, now);
    }
    engine
        .store
        .keys_unordered()
        .into_iter()
        .find(|k| !before.contains(k))
        .expect("a new stroke")
}

fn nudge_tool(engine: &mut Engine) {
    engine.config.write().pens_config.tools_config.style = ToolStyle::Nudge;
    let _ = engine.change_pen_style(PenStyle::Tools);
}

/// Drags the pen from `from` to `to` in a few steps.
fn drag(engine: &mut Engine, from: Vector2, to: Vector2) {
    let now = Instant::now();
    let _ = engine.handle_pen_event(down(from), None, now);
    for i in 1..=4 {
        let _ = engine.handle_pen_event(down(from.lerp(to, i as f64 / 5.0)), None, now);
    }
    let _ = engine.handle_pen_event(up(to), None, now);
}

fn anchors(engine: &Engine, key: StrokeKey) -> Vec<Vector2> {
    match engine.store.get_stroke_ref(key).unwrap() {
        Stroke::BrushStroke(b) => b.path.anchors(),
        _ => panic!("not a brush stroke"),
    }
}

/// The position on the stroke with the given x, by linear interpolation between anchors.
fn y_at(points: &[Vector2], x: f64) -> f64 {
    for pair in points.windows(2) {
        if pair[0].x <= x && x <= pair[1].x && pair[1].x > pair[0].x {
            let t = (x - pair[0].x) / (pair[1].x - pair[0].x);
            return pair[0].y + (pair[1].y - pair[0].y) * t;
        }
    }
    panic!("no anchor pair around x = {x}");
}

#[test]
fn pulling_a_stroke_bends_it_and_keeps_its_ends() {
    let mut engine = Engine::default();
    let key = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    let before = anchors(&engine, key);
    nudge_tool(&mut engine);

    drag(
        &mut engine,
        Vector2::new(500.0, 300.0),
        Vector2::new(500.0, 360.0),
    );

    let after = anchors(&engine, key);
    assert_eq!(after.len(), before.len());
    // The grabbed place follows the pen.
    assert!((y_at(&after, 500.0) - 360.0).abs() < 1e-6);
    // Both ends are where they were.
    assert!((after[0] - before[0]).length() < 1e-9);
    assert!((after[after.len() - 1] - before[before.len() - 1]).length() < 1e-9);
    // The pull falls off with the distance along the stroke, the same on both sides, and only moves along the drag.
    let near = y_at(&after, 540.0) - 300.0;
    let far = y_at(&after, 620.0) - 300.0;
    assert!(60.0 > near && near > far && far > 0.0, "{near} {far}");
    assert!((y_at(&after, 460.0) - 300.0 - near).abs() < 1e-6);
    for (a, b) in after.iter().zip(&before) {
        assert!((a.x - b.x).abs() < 1e-9);
    }
    // Default size 40: sigma = 20 / 0.3, so one sigma away the pull is about exp(-0.5) of the drag.
    let sigma = 20.0 / 0.3;
    let one_sigma = (y_at(&after, 500.0 + sigma) - 300.0) / 60.0;
    assert!((one_sigma - (-0.5f64).exp()).abs() < 0.01, "{one_sigma}");
}

#[test]
fn a_pull_is_one_undo_step() {
    let mut engine = Engine::default();
    let key = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    let before = anchors(&engine, key);
    nudge_tool(&mut engine);
    drag(
        &mut engine,
        Vector2::new(500.0, 300.0),
        Vector2::new(520.0, 380.0),
    );
    let nudged = anchors(&engine, key);
    assert_ne!(nudged, before);

    let _ = engine.undo(Instant::now());
    assert_eq!(anchors(&engine, key), before);
    let _ = engine.redo(Instant::now());
    assert_eq!(anchors(&engine, key), nudged);
}

#[test]
fn a_cancelled_pull_restores_the_stroke() {
    let mut engine = Engine::default();
    let key = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    let before = anchors(&engine, key);
    nudge_tool(&mut engine);
    let now = Instant::now();
    let _ = engine.handle_pen_event(down(Vector2::new(500.0, 300.0)), None, now);
    let _ = engine.handle_pen_event(down(Vector2::new(500.0, 350.0)), None, now);
    assert_ne!(anchors(&engine, key), before);
    let _ = engine.handle_pen_event(PenEvent::Cancel, None, now);
    assert_eq!(anchors(&engine, key), before);
    // Nothing to undo but the drawing of the stroke.
    let _ = engine.undo(now);
    assert!(engine.store.stroke_keys_as_rendered().is_empty());
}

#[test]
fn only_a_stroke_under_the_pen_is_grabbed() {
    let mut engine = Engine::default();
    let a = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    let b = draw_line(&mut engine, 312.0, PenPathBuilderType::Simple);
    let (before_a, before_b) = (anchors(&engine, a), anchors(&engine, b));
    nudge_tool(&mut engine);

    // Far from any stroke and moving away: nothing moves.
    drag(
        &mut engine,
        Vector2::new(500.0, 400.0),
        Vector2::new(500.0, 500.0),
    );
    assert_eq!(anchors(&engine, a), before_a);
    assert_eq!(anchors(&engine, b), before_b);

    // Between the two strokes, nearer to the second: only that one is pulled.
    drag(
        &mut engine,
        Vector2::new(500.0, 308.0),
        Vector2::new(500.0, 350.0),
    );
    assert_eq!(anchors(&engine, a), before_a);
    assert_ne!(anchors(&engine, b), before_b);
}

#[test]
fn strokes_on_locked_or_hidden_layers_are_not_grabbed() {
    let mut engine = Engine::default();
    let key = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    let before = anchors(&engine, key);
    let layer = engine.layers().active();

    let _ = engine.layer_set_locked(layer, true);
    nudge_tool(&mut engine);
    drag(
        &mut engine,
        Vector2::new(500.0, 300.0),
        Vector2::new(500.0, 360.0),
    );
    assert_eq!(anchors(&engine, key), before);

    let _ = engine.layer_set_locked(layer, false);
    let _ = engine.layer_set_visible(layer, false);
    drag(
        &mut engine,
        Vector2::new(500.0, 300.0),
        Vector2::new(500.0, 360.0),
    );
    assert_eq!(anchors(&engine, key), before);

    let _ = engine.layer_set_visible(layer, true);
    drag(
        &mut engine,
        Vector2::new(500.0, 300.0),
        Vector2::new(500.0, 360.0),
    );
    assert_ne!(anchors(&engine, key), before);
}

#[test]
fn the_reach_follows_the_tool_size_and_the_zoom() {
    let pulled_at = |size: f64, zoom: f64| {
        let mut engine = Engine::default();
        let _ = engine.camera.zoom_to(zoom);
        let key = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
        engine
            .config
            .write()
            .pens_config
            .tools_config
            .nudge_tool_config
            .set_size(size);
        nudge_tool(&mut engine);
        drag(
            &mut engine,
            Vector2::new(500.0, 300.0),
            Vector2::new(500.0, 330.0),
        );
        (y_at(&anchors(&engine, key), 560.0) - 300.0) / 30.0
    };
    let small = pulled_at(20.0, 1.0);
    let large = pulled_at(80.0, 1.0);
    assert!(large > small + 0.2, "{small} {large}");
    // The size is on screen: zoomed in, the same tool reaches half as far on the document.
    let zoomed = pulled_at(80.0, 2.0);
    let half = pulled_at(40.0, 1.0);
    assert!((zoomed - half).abs() < 1e-6, "{zoomed} {half}");
}

#[test]
fn a_nudged_smoothed_stroke_keeps_its_shape_when_smoothed_again() {
    let mut engine = Engine::default();
    engine.config.write().pens_config.brush_config.smoothness = 0.3;
    let key = draw_line(&mut engine, 300.0, PenPathBuilderType::Smoothed);
    nudge_tool(&mut engine);
    drag(
        &mut engine,
        Vector2::new(500.0, 300.0),
        Vector2::new(500.0, 360.0),
    );
    let nudged = y_at(&anchors(&engine, key), 500.0);
    assert!((nudged - 360.0).abs() < 1e-6);

    // Smoothing again works from the raw input, which was pulled along.
    engine.store.set_selected_keys(&[key], true);
    let _ = engine.change_selection_smoothness(0.35, false);
    let resmoothed = y_at(&anchors(&engine, key), 500.0);
    assert!(resmoothed > 345.0, "{resmoothed}");

    // And the nudged stroke survives a save and load.
    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.load_snapshot(snapshot);
    let loaded_key = loaded.store.stroke_keys_as_rendered()[0];
    assert!((y_at(&anchors(&loaded, loaded_key), 500.0) - resmoothed).abs() < 0.01);
}

fn distance_to_stroke(points: &[Vector2], pos: Vector2) -> f64 {
    rnote_compose::penpath::nudge::nearest_on_polyline(points, pos)
        .unwrap()
        .1
}

#[test]
fn pushing_moves_a_stroke_ahead_of_the_tool() {
    let mut engine = Engine::default();
    let key = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    let before = anchors(&engine, key);
    nudge_tool(&mut engine);
    // Default size 40: radius 20. Start well above the stroke and move down across where it was.
    let end = Vector2::new(500.0, 340.0);
    drag(&mut engine, Vector2::new(500.0, 240.0), end);

    let after = anchors(&engine, key);
    // The stroke is pushed down, ahead of the tool, and sits on the edge of the circle.
    let pushed = y_at(&after, 500.0);
    assert!((pushed - 360.0).abs() < 0.5, "{pushed}");
    assert!((distance_to_stroke(&after, end) - 20.0).abs() < 0.5);
    // Nothing was pushed upwards, and the ends did not move.
    assert!(after.iter().all(|p| p.y >= 300.0 - 1e-9));
    assert!((after[0] - before[0]).length() < 1e-9);
    assert!((after[after.len() - 1] - before[before.len() - 1]).length() < 1e-9);
    // The bump falls off to the sides.
    assert!(y_at(&after, 600.0) < y_at(&after, 540.0) && y_at(&after, 540.0) < pushed);

    // One push is one undo step.
    let _ = engine.undo(Instant::now());
    assert_eq!(anchors(&engine, key), before);
}

#[test]
fn a_fast_push_does_not_jump_over_the_stroke() {
    let mut engine = Engine::default();
    let key = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    nudge_tool(&mut engine);
    // A single large movement from far above to far below the stroke.
    let now = Instant::now();
    let _ = engine.handle_pen_event(down(Vector2::new(500.0, 200.0)), None, now);
    let _ = engine.handle_pen_event(up(Vector2::new(500.0, 420.0)), None, now);
    let pushed = y_at(&anchors(&engine, key), 500.0);
    assert!((pushed - 440.0).abs() < 0.5, "{pushed}");
}

#[test]
fn a_cancelled_push_restores_the_stroke() {
    let mut engine = Engine::default();
    let key = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    let before = anchors(&engine, key);
    nudge_tool(&mut engine);
    let now = Instant::now();
    let _ = engine.handle_pen_event(down(Vector2::new(500.0, 250.0)), None, now);
    let _ = engine.handle_pen_event(down(Vector2::new(500.0, 320.0)), None, now);
    assert_ne!(anchors(&engine, key), before);
    let _ = engine.handle_pen_event(PenEvent::Cancel, None, now);
    assert_eq!(anchors(&engine, key), before);
}

#[test]
fn pushing_only_moves_the_first_stroke_it_touches() {
    let mut engine = Engine::default();
    let a = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    let b = draw_line(&mut engine, 400.0, PenPathBuilderType::Simple);
    let before_b = anchors(&engine, b);
    nudge_tool(&mut engine);
    // Push the first stroke down onto and past the second one.
    drag(
        &mut engine,
        Vector2::new(500.0, 240.0),
        Vector2::new(500.0, 420.0),
    );
    assert!(y_at(&anchors(&engine, a), 500.0) > 430.0);
    assert_eq!(anchors(&engine, b), before_b);
}
