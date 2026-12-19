//! Measurements of the selection.

use crate::Engine;
use crate::pens::PenStyle;
use crate::store::StrokeKey;
use p2d::math::Vector2;
use rnote_compose::PenEvent;
use rnote_compose::builders::PenPathBuilderType;
use rnote_compose::penpath::Element;
use std::collections::HashSet;
use std::time::Instant;

fn draw(engine: &mut Engine, points: &[Vector2]) -> StrokeKey {
    engine.config.write().pens_config.brush_config.builder_type = PenPathBuilderType::Simple;
    let _ = engine.change_pen_style(PenStyle::Brush);
    let before: HashSet<StrokeKey> = engine.store.keys_unordered().into_iter().collect();
    let now = Instant::now();
    for (i, &pos) in points.iter().enumerate() {
        let element = Element::new(pos, 0.5);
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
    engine
        .store
        .keys_unordered()
        .into_iter()
        .find(|k| !before.contains(k))
        .expect("a new stroke")
}

fn select(engine: &mut Engine, keys: &[StrokeKey]) {
    let all = engine.store.stroke_keys_as_rendered();
    engine.store.set_selected_keys(&all, false);
    engine.store.set_selected_keys(keys, true);
}

/// Millimetres per unit of the document.
fn mm(engine: &Engine) -> f64 {
    25.4 / engine.document.config.format.dpi()
}

fn line(from: Vector2, to: Vector2) -> Vec<Vector2> {
    (0..=20).map(|i| from.lerp(to, i as f64 / 20.0)).collect()
}

#[test]
fn the_length_of_a_stroke_is_measured_in_millimetres() {
    let mut engine = Engine::default();
    let key = draw(
        &mut engine,
        &line(Vector2::new(100.0, 100.0), Vector2::new(400.0, 500.0)),
    );
    assert_eq!(engine.selection_measurements(), None);
    select(&mut engine, &[key]);
    let m = engine.selection_measurements().unwrap();
    assert_eq!(m.count, 1);
    // A 3-4-5 triangle: 500 units long.
    assert!((m.length.unwrap() - 500.0 * mm(&engine)).abs() < 1e-6);
    // An open stroke encloses no area.
    assert_eq!(m.area, None);
    // The bounds include the width of the stroke.
    assert!(m.width >= 300.0 * mm(&engine) && m.width < 330.0 * mm(&engine));
}

#[test]
fn a_closed_stroke_has_an_area() {
    let mut engine = Engine::default();
    // A square with sides of 200.
    let corners = [
        Vector2::new(100.0, 100.0),
        Vector2::new(300.0, 100.0),
        Vector2::new(300.0, 300.0),
        Vector2::new(100.0, 300.0),
        Vector2::new(100.0, 100.0),
    ];
    let points: Vec<Vector2> = corners
        .windows(2)
        .flat_map(|pair| line(pair[0], pair[1]))
        .collect();
    let key = draw(&mut engine, &points);
    select(&mut engine, &[key]);
    let m = engine.selection_measurements().unwrap();
    assert!((m.length.unwrap() - 800.0 * mm(&engine)).abs() < 1e-6);
    assert!((m.area.unwrap() - 40_000.0 * mm(&engine) * mm(&engine)).abs() < 1e-6);
}

#[test]
fn several_strokes_add_up_and_have_no_area() {
    let mut engine = Engine::default();
    let a = draw(
        &mut engine,
        &line(Vector2::new(100.0, 100.0), Vector2::new(200.0, 100.0)),
    );
    let b = draw(
        &mut engine,
        &line(Vector2::new(100.0, 300.0), Vector2::new(350.0, 300.0)),
    );
    select(&mut engine, &[a, b]);
    let m = engine.selection_measurements().unwrap();
    assert_eq!(m.count, 2);
    assert!((m.length.unwrap() - 350.0 * mm(&engine)).abs() < 1e-6);
    assert_eq!(m.area, None);
}

#[test]
fn measurements_do_not_depend_on_the_view() {
    let mut engine = Engine::default();
    let key = draw(
        &mut engine,
        &line(Vector2::new(100.0, 100.0), Vector2::new(400.0, 500.0)),
    );
    select(&mut engine, &[key]);
    let before = engine.selection_measurements().unwrap();
    let _ = engine.camera.zoom_to(3.5);
    let _ = engine.camera.set_rotation(1.1);
    assert_eq!(engine.selection_measurements().unwrap(), before);
}
