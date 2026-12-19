//! Shape recognition when a brush stroke is finished.

use crate::Engine;
use crate::engine::EngineSnapshot;
use crate::pens::PenStyle;
use crate::strokes::{BrushStroke, Stroke};
use p2d::math::Vector2;
use rnote_compose::PenEvent;
use rnote_compose::builders::PenPathBuilderType;
use rnote_compose::penpath::Element;
use std::collections::HashSet;
use std::time::Instant;

fn draw(engine: &mut Engine, points: &[Vector2]) {
    let _ = engine.change_pen_style(PenStyle::Brush);
    let now = Instant::now();
    for (i, &pos) in points.iter().enumerate() {
        let element = Element::new(pos, 0.6);
        let event = if i + 1 < points.len() {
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

fn only_stroke(engine: &Engine) -> &BrushStroke {
    let keys = engine.store.stroke_keys_as_rendered();
    assert_eq!(keys.len(), 1);
    match engine.store.get_stroke_ref(keys[0]).unwrap() {
        Stroke::BrushStroke(b) => b,
        _ => panic!("not a brush stroke"),
    }
}

/// A hand-drawn circle around (300, 300) with a radius of about 100.
fn wobbly_circle() -> Vec<Vector2> {
    (0..=80)
        .map(|i| {
            let t = std::f64::consts::TAU * i as f64 / 80.0;
            let r = 100.0 + 4.0 * (t * 5.0).sin();
            Vector2::new(300.0 + r * t.cos(), 300.0 + r * t.sin())
        })
        .collect()
}

fn engine(recognize: bool, builder: PenPathBuilderType) -> Engine {
    let engine = Engine::default();
    {
        let mut config = engine.config.write();
        config.pens_config.brush_config.shape_recognition = recognize;
        config.pens_config.brush_config.builder_type = builder;
    }
    engine
}

#[test]
fn a_drawn_circle_is_replaced_by_a_circle() {
    for builder in [PenPathBuilderType::Simple, PenPathBuilderType::Smoothed] {
        let mut engine = engine(true, builder);
        draw(&mut engine, &wobbly_circle());
        let stroke = only_stroke(&engine);
        let anchors = stroke.path.anchors();
        // Every point is on one circle, the stroke is closed.
        let center = anchors[..anchors.len() - 1]
            .iter()
            .copied()
            .sum::<Vector2>()
            / (anchors.len() - 1) as f64;
        assert!(
            (center - Vector2::new(300.0, 300.0)).length() < 5.0,
            "{center:?}"
        );
        let radius = (anchors[0] - center).length();
        assert!((radius - 100.0).abs() < 5.0, "{radius}");
        for p in &anchors {
            assert!(((*p - center).length() - radius).abs() < 1e-6);
        }
        assert_eq!(anchors.first(), anchors.last());
        // The shape is not what was drawn, so there is no raw input to smooth again.
        assert!(stroke.raw_input().is_none());
        // The pressure of the stroke is kept.
        assert!((stroke.path.start.pressure - 0.6).abs() < 0.05);
    }
}

#[test]
fn recognition_is_off_by_default_and_one_undo_step() {
    let mut off = Engine::default();
    assert!(!off.config.read().pens_config.brush_config.shape_recognition);
    off.config.write().pens_config.brush_config.builder_type = PenPathBuilderType::Simple;
    draw(&mut off, &wobbly_circle());
    // The stroke is as drawn (the builder repeats the first point).
    let as_drawn = only_stroke(&off).path.anchors().len();
    assert!(as_drawn >= 81);

    let mut on = engine(true, PenPathBuilderType::Simple);
    draw(&mut on, &wobbly_circle());
    assert_eq!(only_stroke(&on).path.anchors().len(), 73);
    // Drawing and recognizing is a single step.
    let _ = on.undo(Instant::now());
    assert!(on.store.stroke_keys_as_rendered().is_empty());
}

#[test]
fn strokes_that_are_no_shape_stay_as_drawn() {
    let mut engine = engine(true, PenPathBuilderType::Simple);
    // A wave.
    let wave: Vec<Vector2> = (0..=60)
        .map(|i| {
            Vector2::new(
                100.0 + 8.0 * i as f64,
                300.0 + 60.0 * (i as f64 * 0.4).sin(),
            )
        })
        .collect();
    draw(&mut engine, &wave);
    let mut anchors = only_stroke(&engine).path.anchors();
    anchors.dedup();
    assert_eq!(anchors, wave);
}

#[test]
fn a_recognized_shape_is_saved() {
    let mut engine = engine(true, PenPathBuilderType::Simple);
    let line: Vec<Vector2> = (0..=40)
        .map(|i| Vector2::new(100.0 + 10.0 * i as f64, 200.0 + (i as f64).sin() * 3.0))
        .collect();
    draw(&mut engine, &line);
    assert_eq!(only_stroke(&engine).path.anchors().len(), 2);

    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.load_snapshot(snapshot);
    let anchors = only_stroke(&loaded).path.anchors();
    assert_eq!(anchors.len(), 2);
    assert!((anchors[0] - line[0]).length() < 0.01 && (anchors[1] - line[40]).length() < 0.01);
}
