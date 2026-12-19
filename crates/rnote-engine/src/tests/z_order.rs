//! Stacking order of strokes (z-order).

use crate::Engine;
use crate::pens::PenStyle;
use crate::store::{StrokeKey, ZOrderChange};
use p2d::math::Vector2;
use rnote_compose::PenEvent;
use rnote_compose::penpath::Element;
use std::collections::HashSet;
use std::time::Instant;

/// Draws a horizontal line from `x0` to `x1` and returns its key.
fn draw_line(engine: &mut Engine, x0: f64, x1: f64, y: f64) -> StrokeKey {
    let before: HashSet<StrokeKey> = engine.store.stroke_keys_unordered().into_iter().collect();
    let now = Instant::now();
    let n = 20;
    for i in 0..=n {
        let element = Element::new(Vector2::new(x0 + (x1 - x0) * i as f64 / n as f64, y), 0.5);
        let event = if i < n {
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
    engine
        .store
        .stroke_keys_unordered()
        .into_iter()
        .find(|k| !before.contains(k))
        .expect("a new stroke")
}

/// Four strokes, drawn in the order a, b, c, d. a, b and d overlap each other, c is far away.
fn setup() -> (Engine, [StrokeKey; 4]) {
    let mut engine = Engine::default();
    let _ = engine.change_pen_style(PenStyle::Brush);
    let a = draw_line(&mut engine, 100.0, 300.0, 100.0);
    let b = draw_line(&mut engine, 100.0, 300.0, 101.0);
    let c = draw_line(&mut engine, 100.0, 300.0, 600.0);
    let d = draw_line(&mut engine, 100.0, 300.0, 102.0);
    (engine, [a, b, c, d])
}

fn order(engine: &Engine) -> Vec<StrokeKey> {
    engine.store.stroke_keys_as_rendered()
}

fn select(engine: &mut Engine, keys: &[StrokeKey]) {
    let all = engine.store.stroke_keys_unordered();
    engine.store.set_selected_keys(&all, false);
    engine.store.set_selected_keys(keys, true);
}

#[test]
fn strokes_are_stacked_in_drawing_order() {
    let (engine, [a, b, c, d]) = setup();
    assert_eq!(order(&engine), vec![a, b, c, d]);
}

#[test]
fn to_front_and_to_back() {
    let (mut engine, [a, b, c, d]) = setup();
    select(&mut engine, &[a]);
    let _ = engine.change_selection_z_order(ZOrderChange::ToFront);
    assert_eq!(order(&engine), vec![b, c, d, a]);

    select(&mut engine, &[d]);
    let _ = engine.change_selection_z_order(ZOrderChange::ToBack);
    assert_eq!(order(&engine), vec![d, b, c, a]);
}

#[test]
fn several_strokes_keep_their_relative_order() {
    let (mut engine, [a, b, c, d]) = setup();
    select(&mut engine, &[a, c]);
    let _ = engine.change_selection_z_order(ZOrderChange::ToFront);
    assert_eq!(order(&engine), vec![b, d, a, c]);

    select(&mut engine, &[d, c]);
    let _ = engine.change_selection_z_order(ZOrderChange::ToBack);
    assert_eq!(order(&engine), vec![d, c, b, a]);
}

#[test]
fn forward_and_backward_step_over_overlapping_strokes() {
    let (mut engine, [a, b, c, d]) = setup();
    select(&mut engine, &[a]);
    let _ = engine.change_selection_z_order(ZOrderChange::Forward);
    assert_eq!(order(&engine), vec![b, a, c, d]);
    // The next stroke above (c) does not overlap, so one step goes above d, where the change is visible.
    let _ = engine.change_selection_z_order(ZOrderChange::Forward);
    assert_eq!(order(&engine), vec![b, c, d, a]);
    // Already on top.
    let _ = engine.change_selection_z_order(ZOrderChange::Forward);
    assert_eq!(order(&engine), vec![b, c, d, a]);

    let _ = engine.change_selection_z_order(ZOrderChange::Backward);
    assert_eq!(order(&engine), vec![b, c, a, d]);
    let _ = engine.change_selection_z_order(ZOrderChange::Backward);
    assert_eq!(order(&engine), vec![a, b, c, d]);
}

#[test]
fn a_stroke_without_overlap_steps_over_its_neighbour() {
    let (mut engine, [a, b, c, d]) = setup();
    select(&mut engine, &[c]);
    let _ = engine.change_selection_z_order(ZOrderChange::Backward);
    assert_eq!(order(&engine), vec![a, c, b, d]);
    let _ = engine.change_selection_z_order(ZOrderChange::Forward);
    assert_eq!(order(&engine), vec![a, b, c, d]);
}

#[test]
fn z_order_changes_are_undoable_and_saved() {
    let (mut engine, [a, b, c, d]) = setup();
    select(&mut engine, &[a]);
    let _ = engine.record(Instant::now());
    let _ = engine.change_selection_z_order(ZOrderChange::ToFront);
    assert_eq!(order(&engine), vec![b, c, d, a]);

    // The order is part of the saved document. Keys change on load, so compare the vertical positions.
    let ys = |engine: &Engine| -> Vec<i64> {
        engine
            .store
            .strokes_bounds(&engine.store.stroke_keys_as_rendered())
            .iter()
            .map(|b| b.center().y.round() as i64)
            .collect()
    };
    let expected = ys(&engine);
    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(crate::engine::EngineSnapshot::load_from_rnote_bytes(bytes))
            .unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.load_snapshot(snapshot);
    assert_eq!(ys(&loaded), expected);

    let _ = engine.undo(Instant::now());
    assert_eq!(order(&engine), vec![a, b, c, d]);
    let _ = engine.redo(Instant::now());
    assert_eq!(order(&engine), vec![b, c, d, a]);
}

#[test]
fn nothing_selected_changes_nothing() {
    let (mut engine, [a, b, c, d]) = setup();
    select(&mut engine, &[]);
    let _ = engine.change_selection_z_order(ZOrderChange::ToBack);
    assert_eq!(order(&engine), vec![a, b, c, d]);
}
