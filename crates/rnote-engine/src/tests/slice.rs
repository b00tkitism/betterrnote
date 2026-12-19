//! The slice tool.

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

fn slice_tool(engine: &mut Engine, size: f64) {
    {
        let mut config = engine.config.write();
        config.pens_config.tools_config.style = ToolStyle::Slice;
        config
            .pens_config
            .tools_config
            .slice_tool_config
            .set_size(size);
    }
    let _ = engine.change_pen_style(PenStyle::Tools);
}

fn drag(engine: &mut Engine, from: Vector2, to: Vector2) {
    let now = Instant::now();
    let _ = engine.handle_pen_event(down(from), None, now);
    for i in 1..=4 {
        let _ = engine.handle_pen_event(down(from.lerp(to, i as f64 / 5.0)), None, now);
    }
    let _ = engine.handle_pen_event(up(to), None, now);
}

/// The x-extent of every visible brush stroke, sorted from left to right.
fn extents(engine: &Engine) -> Vec<(f64, f64)> {
    let mut extents: Vec<(f64, f64)> = engine
        .store
        .stroke_keys_as_rendered()
        .into_iter()
        .filter_map(|key| match engine.store.get_stroke_ref(key)? {
            Stroke::BrushStroke(b) => {
                let anchors = b.path.anchors();
                Some((
                    anchors.iter().map(|p| p.x).fold(f64::INFINITY, f64::min),
                    anchors
                        .iter()
                        .map(|p| p.x)
                        .fold(f64::NEG_INFINITY, f64::max),
                ))
            }
            _ => None,
        })
        .collect();
    extents.sort_by(|a, b| a.0.total_cmp(&b.0));
    extents
}

fn assert_extents(engine: &Engine, expected: &[(f64, f64)]) {
    let extents = extents(engine);
    assert_eq!(extents.len(), expected.len(), "{extents:?}");
    for (got, want) in extents.iter().zip(expected) {
        assert!(
            (got.0 - want.0).abs() < 1e-6 && (got.1 - want.1).abs() < 1e-6,
            "{extents:?} != {expected:?}"
        );
    }
}

#[test]
fn a_cut_splits_a_stroke_exactly_at_the_width_of_the_tool() {
    let mut engine = Engine::default();
    let _ = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    slice_tool(&mut engine, 6.0);
    // The cut is at x = 502, between two points of the stroke (they are 5 apart).
    drag(
        &mut engine,
        Vector2::new(502.0, 250.0),
        Vector2::new(502.0, 350.0),
    );
    assert_extents(&engine, &[(100.0, 499.0), (505.0, 900.0)]);
}

#[test]
fn a_cut_is_one_undo_step() {
    let mut engine = Engine::default();
    let _ = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    let _ = draw_line(&mut engine, 320.0, PenPathBuilderType::Simple);
    slice_tool(&mut engine, 6.0);
    // One movement across both strokes.
    drag(
        &mut engine,
        Vector2::new(502.0, 250.0),
        Vector2::new(502.0, 350.0),
    );
    assert_eq!(extents(&engine).len(), 4);

    let _ = engine.undo(Instant::now());
    assert_extents(&engine, &[(100.0, 900.0), (100.0, 900.0)]);
    let _ = engine.redo(Instant::now());
    assert_eq!(extents(&engine).len(), 4);
}

#[test]
fn a_cancelled_cut_restores_the_strokes() {
    let mut engine = Engine::default();
    let _ = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    slice_tool(&mut engine, 6.0);
    let now = Instant::now();
    let _ = engine.handle_pen_event(down(Vector2::new(502.0, 250.0)), None, now);
    let _ = engine.handle_pen_event(down(Vector2::new(502.0, 350.0)), None, now);
    assert_eq!(extents(&engine).len(), 2);
    let _ = engine.handle_pen_event(PenEvent::Cancel, None, now);
    assert_extents(&engine, &[(100.0, 900.0)]);
    // Only the drawing of the stroke is in the history.
    let _ = engine.undo(now);
    assert!(extents(&engine).is_empty());
}

#[test]
fn pressing_without_moving_cuts_nothing() {
    let mut engine = Engine::default();
    let _ = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    slice_tool(&mut engine, 6.0);
    let now = Instant::now();
    let _ = engine.handle_pen_event(down(Vector2::new(500.0, 300.0)), None, now);
    let _ = engine.handle_pen_event(up(Vector2::new(500.0, 300.0)), None, now);
    assert_extents(&engine, &[(100.0, 900.0)]);
}

#[test]
fn a_fast_movement_does_not_skip_strokes() {
    let mut engine = Engine::default();
    for i in 0..5 {
        let _ = draw_line(
            &mut engine,
            300.0 + 40.0 * i as f64,
            PenPathBuilderType::Simple,
        );
    }
    slice_tool(&mut engine, 2.0);
    // A single movement over all five strokes.
    let now = Instant::now();
    let _ = engine.handle_pen_event(down(Vector2::new(500.0, 200.0)), None, now);
    let _ = engine.handle_pen_event(up(Vector2::new(500.0, 600.0)), None, now);
    assert_eq!(extents(&engine).len(), 10);
}

#[test]
fn pieces_keep_their_layer_and_stacking_order() {
    let mut engine = Engine::default();
    let first_layer = engine.layers().active();
    let below = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    let above = draw_line(&mut engine, 303.0, PenPathBuilderType::Simple);
    let _ = engine.layer_add();
    let top = draw_line(&mut engine, 500.0, PenPathBuilderType::Simple);
    slice_tool(&mut engine, 6.0);
    // Only the lower of the two overlapping strokes is cut (the cut ends above the upper one).
    drag(
        &mut engine,
        Vector2::new(502.0, 250.0),
        Vector2::new(502.0, 298.0),
    );

    let rendered = engine.store.stroke_keys_as_rendered();
    assert_eq!(rendered.len(), 4);
    // Both pieces are still below the stroke that was above, and on the first layer.
    let above_pos = rendered.iter().position(|&k| k == above).unwrap();
    assert_eq!(above_pos, 2);
    assert_eq!(rendered[3], top);
    assert!(rendered[..2].contains(&below));
    for &key in &rendered[..3] {
        assert_eq!(engine.store.user_layer_of(key), Some(first_layer));
    }
}

#[test]
fn locked_and_hidden_layers_are_not_cut() {
    let mut engine = Engine::default();
    let _ = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    let layer = engine.layers().active();
    let _ = engine.layer_set_locked(layer, true);
    slice_tool(&mut engine, 6.0);
    drag(
        &mut engine,
        Vector2::new(502.0, 250.0),
        Vector2::new(502.0, 350.0),
    );
    assert_extents(&engine, &[(100.0, 900.0)]);

    let _ = engine.layer_set_locked(layer, false);
    let _ = engine.layer_set_visible(layer, false);
    drag(
        &mut engine,
        Vector2::new(502.0, 250.0),
        Vector2::new(502.0, 350.0),
    );
    let _ = engine.layer_set_visible(layer, true);
    assert_extents(&engine, &[(100.0, 900.0)]);
}

#[test]
fn cutting_a_whole_stroke_away_removes_it() {
    let mut engine = Engine::default();
    let _ = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    slice_tool(&mut engine, 20.0);
    // Along the whole stroke.
    drag(
        &mut engine,
        Vector2::new(90.0, 300.0),
        Vector2::new(910.0, 300.0),
    );
    assert!(extents(&engine).is_empty());
    let _ = engine.undo(Instant::now());
    assert_extents(&engine, &[(100.0, 900.0)]);
}

#[test]
fn the_width_is_on_screen() {
    let mut engine = Engine::default();
    let _ = engine.camera.zoom_to(2.0);
    let _ = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    slice_tool(&mut engine, 6.0);
    drag(
        &mut engine,
        Vector2::new(502.0, 250.0),
        Vector2::new(502.0, 350.0),
    );
    // 6 px on screen are 3 units of the document at a zoom of 2.
    assert_extents(&engine, &[(100.0, 500.5), (503.5, 900.0)]);
}

#[test]
fn pieces_of_a_smoothed_stroke_can_be_smoothed_again_and_saved() {
    let mut engine = Engine::default();
    engine.config.write().pens_config.brush_config.smoothness = 0.3;
    let _ = draw_line(&mut engine, 300.0, PenPathBuilderType::Smoothed);
    slice_tool(&mut engine, 6.0);
    drag(
        &mut engine,
        Vector2::new(502.0, 250.0),
        Vector2::new(502.0, 350.0),
    );
    assert_extents(&engine, &[(100.0, 499.0), (505.0, 900.0)]);

    // Both pieces kept their part of the raw input.
    let _ = engine.select_all_strokes();
    assert!(engine.selection_smoothness().is_some());
    let _ = engine.change_selection_smoothness(0.5, false);
    let extents = extents(&engine);
    assert_eq!(extents.len(), 2);
    assert!((extents[0].1 - 499.0).abs() < 1.0 && (extents[1].0 - 505.0).abs() < 1.0);

    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.load_snapshot(snapshot);
    assert_eq!(self::extents(&loaded).len(), 2);
}

#[test]
fn the_eraser_in_split_mode_cuts_exactly_at_its_edge() {
    use p2d::bounding_volume::Aabb;

    let mut engine = Engine::default();
    let key = draw_line(&mut engine, 300.0, PenPathBuilderType::Simple);
    let half_width = match engine.store.get_stroke_ref(key).unwrap() {
        Stroke::BrushStroke(b) => b.style.stroke_width() * 0.5,
        _ => unreachable!(),
    };
    // The eraser is between two points of the stroke (they are 5 apart).
    let eraser = Aabb::new(Vector2::new(501.0, 290.0), Vector2::new(503.0, 310.0));
    let viewport = Aabb::new(Vector2::new(-1e4, -1e4), Vector2::new(1e4, 1e4));
    let (modified, _) = engine.store.split_colliding_strokes(eraser, viewport);
    assert_eq!(modified.len(), 2);
    // The stroke ends where its edge would touch the eraser.
    assert_extents(
        &engine,
        &[(100.0, 501.0 - half_width), (503.0 + half_width, 900.0)],
    );
    // The pieces are at the place of the original in the stacking order.
    assert_eq!(engine.store.stroke_keys_as_rendered().len(), 2);
}
