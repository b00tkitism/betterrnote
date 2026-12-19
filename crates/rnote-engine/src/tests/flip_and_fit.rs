//! Mirroring the selection and fitting content into the view.

use crate::engine::EngineSnapshot;
use crate::pens::PenStyle;
use crate::store::StrokeKey;
use crate::strokes::Stroke;
use crate::{Camera, Engine};
use p2d::bounding_volume::{Aabb, BoundingVolume};
use p2d::math::Vector2;
use rnote_compose::PenEvent;
use rnote_compose::penpath::Element;
use rnote_compose::shapes::Shapeable;
use std::collections::HashSet;
use std::time::Instant;

/// Draws a stroke through the given points and returns its key.
fn draw(engine: &mut Engine, points: &[(f64, f64)]) -> StrokeKey {
    let _ = engine.change_pen_style(PenStyle::Brush);
    let before: HashSet<StrokeKey> = engine.store.keys_unordered().into_iter().collect();
    let now = Instant::now();
    // Enough samples between the points for every path builder.
    let mut samples = vec![];
    for pair in points.windows(2) {
        for i in 0..10 {
            let t = i as f64 / 10.0;
            samples.push(Vector2::new(
                pair[0].0 + (pair[1].0 - pair[0].0) * t,
                pair[0].1 + (pair[1].1 - pair[0].1) * t,
            ));
        }
    }
    let last = points[points.len() - 1];
    samples.push(Vector2::new(last.0, last.1));
    let n = samples.len();
    for (i, pos) in samples.into_iter().enumerate() {
        let element = Element::new(pos, 0.5);
        let event = if i + 1 < n {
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

fn bounds(engine: &Engine, key: StrokeKey) -> Aabb {
    engine.store.get_stroke_ref(key).unwrap().bounds()
}

fn stroke_width(engine: &Engine, key: StrokeKey) -> f64 {
    match engine.store.get_stroke_ref(key).unwrap() {
        Stroke::BrushStroke(b) => b.style.stroke_width(),
        _ => panic!("not a brush stroke"),
    }
}

fn first_pos(engine: &Engine, key: StrokeKey) -> Vector2 {
    match engine.store.get_stroke_ref(key).unwrap() {
        Stroke::BrushStroke(b) => b.path.start.pos,
        _ => panic!("not a brush stroke"),
    }
}

fn assert_close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

#[test]
fn flipping_mirrors_about_the_selection_centre() {
    let mut engine = Engine::default();
    // An "L": starts at the top left, ends at the bottom right.
    let a = draw(
        &mut engine,
        &[(100.0, 100.0), (100.0, 300.0), (200.0, 300.0)],
    );
    let b = draw(&mut engine, &[(400.0, 100.0), (500.0, 120.0)]);
    let width = stroke_width(&engine, a);
    let before_a = bounds(&engine, a);
    let before_b = bounds(&engine, b);
    let start = first_pos(&engine, a);
    engine.store.set_selected_keys(&[a, b], true);
    let selection = engine.selection_bounds().unwrap();
    let cx = selection.center().x;

    let _ = engine.flip_selection(true);

    // The selection as a whole stays where it is, the strokes swap sides.
    let after = engine.selection_bounds().unwrap();
    assert_close(after.mins.x, selection.mins.x);
    assert_close(after.maxs.x, selection.maxs.x);
    assert_close(after.mins.y, selection.mins.y);
    assert_close(after.maxs.y, selection.maxs.y);
    assert_close(bounds(&engine, a).maxs.x, 2.0 * cx - before_a.mins.x);
    assert_close(bounds(&engine, b).mins.x, 2.0 * cx - before_b.maxs.x);
    assert_close(first_pos(&engine, a).x, 2.0 * cx - start.x);
    assert_close(first_pos(&engine, a).y, start.y);
    // Mirroring keeps the stroke width (a negative scale must not turn it into NaN).
    assert_close(stroke_width(&engine, a), width);

    // Flipping twice gives the original back.
    let _ = engine.flip_selection(true);
    assert_close(first_pos(&engine, a).x, start.x);
    assert_close(bounds(&engine, a).mins.x, before_a.mins.x);
}

#[test]
fn flipping_vertically_and_undo() {
    let mut engine = Engine::default();
    let a = draw(&mut engine, &[(100.0, 100.0), (150.0, 300.0)]);
    let start = first_pos(&engine, a);
    engine.store.set_selected_keys(&[a], true);
    let cy = engine.selection_bounds().unwrap().center().y;

    let _ = engine.flip_selection(false);
    assert_close(first_pos(&engine, a).x, start.x);
    assert_close(first_pos(&engine, a).y, 2.0 * cy - start.y);
    assert!(stroke_width(&engine, a).is_finite());

    let _ = engine.undo(Instant::now());
    assert_close(first_pos(&engine, a).y, start.y);
    let _ = engine.redo(Instant::now());
    assert_close(first_pos(&engine, a).y, 2.0 * cy - start.y);
}

#[test]
fn a_flipped_stroke_survives_save_and_load() {
    let mut engine = Engine::default();
    let a = draw(
        &mut engine,
        &[(100.0, 100.0), (150.0, 300.0), (400.0, 320.0)],
    );
    engine.store.set_selected_keys(&[a], true);
    let _ = engine.flip_selection(true);
    let flipped = bounds(&engine, a);
    let width = stroke_width(&engine, a);

    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.load_snapshot(snapshot);
    let key = loaded.store.stroke_keys_as_rendered()[0];
    assert!((bounds(&loaded, key).mins - flipped.mins).length() < 0.01);
    assert!((stroke_width(&loaded, key) - width).abs() < 0.01);
}

#[test]
fn flipping_nothing_does_nothing() {
    let mut engine = Engine::default();
    let a = draw(&mut engine, &[(100.0, 100.0), (150.0, 300.0)]);
    let start = first_pos(&engine, a);
    let _ = engine.deselect_all_strokes();
    let flags = engine.flip_selection(true);
    assert!(!flags.store_modified);
    assert_close(first_pos(&engine, a).x, start.x);
}

fn fit(engine: &mut Engine, bounds: Aabb) {
    let zoom = engine.zoom_for_fit(bounds);
    let _ = engine.camera.zoom_to(zoom);
    let _ = engine.camera.set_viewport_center(bounds.center());
}

#[test]
fn fitting_puts_the_bounds_inside_the_view() {
    for rotation in [0.0, 0.5, std::f64::consts::FRAC_PI_2, -2.2] {
        for (w, h) in [(4000.0, 300.0), (50.0, 5000.0), (20.0, 20.0)] {
            let mut engine = Engine::default();
            let _ = engine.camera.set_size(Vector2::new(1200.0, 800.0));
            let _ = engine.camera_set_rotation_w_pivot(rotation, None);
            let bounds = Aabb::new(
                Vector2::new(300.0, -700.0),
                Vector2::new(300.0 + w, -700.0 + h),
            );

            fit(&mut engine, bounds);

            let viewport = engine.camera.viewport();
            assert!(viewport.contains(&bounds), "rotation {rotation}, {w}x{h}");
            // Every corner is on the surface, and the bounds fill 90 % of the view in one direction.
            let surface = Aabb::new(Vector2::ZERO, Vector2::new(1200.0, 800.0));
            let on_surface = engine.camera.transform_bounds(bounds);
            assert!(
                surface.contains(&on_surface),
                "rotation {rotation}, {w}x{h}"
            );
            let fill = (on_surface.extents().x / 1200.0).max(on_surface.extents().y / 800.0);
            assert!(
                (fill - Engine::FIT_VIEW_FRACTION).abs() < 1e-6,
                "fill {fill}"
            );
            // Centred.
            assert!((on_surface.center() - Vector2::new(600.0, 400.0)).length() < 1e-6);
        }
    }
}

#[test]
fn fit_zoom_stays_within_the_zoom_limits() {
    let mut engine = Engine::default();
    let _ = engine.camera.set_size(Vector2::new(1200.0, 800.0));
    let tiny = Aabb::new(Vector2::new(5.0, 5.0), Vector2::new(5.0, 5.0));
    assert_eq!(engine.zoom_for_fit(tiny), Camera::ZOOM_MAX);
    let huge = Aabb::new(Vector2::splat(-1e9), Vector2::splat(1e9));
    assert_eq!(engine.zoom_for_fit(huge), Camera::ZOOM_MIN);
    // A view without a size yet.
    let _ = engine.camera.set_size(Vector2::ZERO);
    let zoom = engine.zoom_for_fit(Aabb::new(Vector2::ZERO, Vector2::new(100.0, 100.0)));
    assert!((Camera::ZOOM_MIN..=Camera::ZOOM_MAX).contains(&zoom));
}

#[test]
fn content_and_selection_bounds() {
    let mut engine = Engine::default();
    assert!(engine.content_bounds().is_none());
    assert!(engine.selection_bounds().is_none());
    let a = draw(&mut engine, &[(100.0, 100.0), (150.0, 300.0)]);
    let b = draw(&mut engine, &[(900.0, 100.0), (950.0, 300.0)]);
    let content = engine.content_bounds().unwrap();
    assert!(content.contains(&bounds(&engine, a)) && content.contains(&bounds(&engine, b)));
    engine.store.set_selected_keys(&[b], true);
    let selection = engine.selection_bounds().unwrap();
    assert!(selection.contains(&bounds(&engine, b)));
    assert!(!selection.contains(&bounds(&engine, a)));
}
