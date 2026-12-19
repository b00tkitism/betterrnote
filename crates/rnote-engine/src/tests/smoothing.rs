use crate::engine::EngineSnapshot;
use crate::pens::PenStyle;
use crate::strokes::Stroke;
use crate::strokes::brushstroke::BrushStroke;
use crate::{Engine, store::StrokeKey};
use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use rnote_compose::PenEvent;
use rnote_compose::builders::PenPathBuilderType;
use rnote_compose::penpath::Element;
use std::collections::HashSet;
use std::time::Instant;

fn engine_with_smoothed_brush(smoothness: f64) -> Engine {
    let mut engine = Engine::default();
    {
        let mut config = engine.config.write();
        config.pens_config.brush_config.builder_type = PenPathBuilderType::Smoothed;
        config.pens_config.brush_config.smoothness = smoothness;
    }
    let _ = engine.change_pen_style(PenStyle::Brush);
    engine
}

fn draw_zigzag(engine: &mut Engine, y0: f64) {
    let now = Instant::now();
    for i in 0..200 {
        let y = y0 + if i % 2 == 0 { 0.0 } else { 4.0 };
        let _ = engine.handle_pen_event(
            PenEvent::Down {
                element: Element::new(Vector2::new(100.0 + i as f64 * 2.0, y), 0.5),
                modifier_keys: HashSet::new(),
            },
            None,
            now,
        );
    }
    let _ = engine.handle_pen_event(
        PenEvent::Up {
            element: Element::new(Vector2::new(500.0, y0), 0.5),
            modifier_keys: HashSet::new(),
        },
        None,
        now,
    );
}

fn brushstroke(engine: &Engine, key: StrokeKey) -> &BrushStroke {
    match engine.store.get_stroke_ref(key) {
        Some(Stroke::BrushStroke(b)) => b,
        other => panic!("expected brush stroke, got {other:?}"),
    }
}

fn only_key(engine: &Engine) -> StrokeKey {
    let keys = engine.store.stroke_keys_unordered();
    assert_eq!(keys.len(), 1);
    keys[0]
}

#[test]
fn smoothed_strokes_retain_raw_input() {
    let mut engine = engine_with_smoothed_brush(0.4);
    draw_zigzag(&mut engine, 100.0);
    let stroke = brushstroke(&engine, only_key(&engine));
    let raw = stroke.raw_input().expect("raw input retained");
    assert_eq!(raw.elements.len(), stroke.n_path_elements());
    assert_eq!(raw.smoothness, 0.4);
    // Raw input is the unmodified input.
    assert_eq!(raw.elements[1].pos, Vector2::new(102.0, 104.0));
}

#[test]
fn other_builders_do_not_retain_raw_input() {
    let mut engine = engine_with_smoothed_brush(0.4);
    engine.config.write().pens_config.brush_config.builder_type = PenPathBuilderType::Simple;
    draw_zigzag(&mut engine, 100.0);
    assert!(
        brushstroke(&engine, only_key(&engine))
            .raw_input()
            .is_none()
    );
}

#[test]
fn change_selection_smoothness_is_undoable() {
    let mut engine = engine_with_smoothed_brush(0.0);
    draw_zigzag(&mut engine, 100.0);
    let key = only_key(&engine);
    let original = brushstroke(&engine, key).path.clone().into_elements();

    let _ = engine.select_all_strokes();
    assert_eq!(engine.selection_smoothness(), Some(0.0));
    let _ = engine.change_selection_smoothness(0.3, false);
    // Coalesced changes (e.g. slider drags) only produce a single history entry.
    let _ = engine.change_selection_smoothness(0.6, true);
    assert_eq!(engine.selection_smoothness(), Some(0.6));
    let smoothed = brushstroke(&engine, key).path.clone().into_elements();
    assert_ne!(smoothed, original);

    let _ = engine.undo(Instant::now());
    assert_eq!(
        brushstroke(&engine, key).path.clone().into_elements(),
        original
    );
    let _ = engine.redo(Instant::now());
    assert_eq!(
        brushstroke(&engine, key).path.clone().into_elements(),
        smoothed
    );
}

#[test]
fn raw_input_survives_rnote_file_round_trip() {
    let mut engine = engine_with_smoothed_brush(0.4);
    draw_zigzag(&mut engine, 100.0);
    let raw = brushstroke(&engine, only_key(&engine))
        .raw_input()
        .unwrap()
        .clone();

    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.load_snapshot(snapshot);

    let loaded_raw = brushstroke(&loaded, only_key(&loaded))
        .raw_input()
        .unwrap()
        .clone();
    assert_eq!(loaded_raw.elements.len(), raw.elements.len());
    assert_eq!(loaded_raw.smoothness, raw.smoothness);
    assert_eq!(loaded_raw.zoom, raw.zoom);
}

#[test]
fn eraser_split_keeps_raw_input_slices() {
    let mut engine = engine_with_smoothed_brush(0.2);
    draw_zigzag(&mut engine, 100.0);
    // Erase in the middle of the stroke.
    let eraser = Aabb::new(Vector2::new(295.0, 90.0), Vector2::new(305.0, 115.0));
    let viewport = Aabb::new(Vector2::new(-1e4, -1e4), Vector2::new(1e4, 1e4));
    let _ = engine.store.split_colliding_strokes(eraser, viewport);

    let keys = engine.store.stroke_keys_unordered();
    assert!(
        keys.len() >= 2,
        "stroke should be split, got {} strokes",
        keys.len()
    );
    for key in keys {
        let stroke = brushstroke(&engine, key);
        let raw = stroke
            .raw_input()
            .expect("split strokes keep their raw input");
        // Each piece has the part of the raw input outside of the eraser.
        assert!(raw.elements.len() >= 2);
        assert!(
            raw.elements
                .iter()
                .all(|e| e.pos.x <= 295.5 || e.pos.x >= 304.5)
        );
    }
}
