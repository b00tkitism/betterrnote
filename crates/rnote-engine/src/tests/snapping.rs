//! Snapping to the key points of strokes.

use crate::Engine;
use crate::pens::PenStyle;
use crate::pens::pensconfig::shaperconfig::ShaperConfig;
use crate::strokes::Stroke;
use p2d::math::Vector2;
use rnote_compose::PenEvent;
use rnote_compose::builders::{PenPathBuilderType, ShapeBuilderType};
use rnote_compose::penpath::Element;
use rnote_compose::shapes::Shape;
use std::collections::HashSet;
use std::time::Instant;

fn pen(engine: &mut Engine, points: &[Vector2]) {
    let now = Instant::now();
    // The pen goes down on every point, and is lifted on the last one.
    for &pos in points {
        let _ = engine.handle_pen_event(
            PenEvent::Down {
                element: Element::new(pos, 0.5),
                modifier_keys: HashSet::new(),
            },
            None,
            now,
        );
    }
    if let Some(&pos) = points.last() {
        let _ = engine.handle_pen_event(
            PenEvent::Up {
                element: Element::new(pos, 0.5),
                modifier_keys: HashSet::new(),
            },
            None,
            now,
        );
    }
}

/// An engine with a brush stroke from (100, 100) to (300, 100), ready to draw lines with the shaper.
fn engine(snap: bool, key_points: bool) -> Engine {
    let mut engine = Engine::default();
    {
        let mut config = engine.config.write();
        config.snap_positions = snap;
        config.snap_key_points = key_points;
        config.pens_config.brush_config.builder_type = PenPathBuilderType::Simple;
        config.pens_config.shaper_config = ShaperConfig::default();
        config.pens_config.shaper_config.builder_type = ShapeBuilderType::Line;
    }
    // No grid, so that only key points can be snapped to.
    engine.document.config.background.pattern = crate::document::background::PatternStyle::None;
    let _ = engine.change_pen_style(PenStyle::Brush);
    let points: Vec<Vector2> = (0..=20)
        .map(|i| Vector2::new(100.0 + 10.0 * i as f64, 100.0))
        .collect();
    pen(&mut engine, &points);
    let _ = engine.change_pen_style(PenStyle::Shaper);
    engine
}

fn drawn_line(engine: &Engine) -> (Vector2, Vector2) {
    engine
        .store
        .stroke_keys_as_rendered()
        .into_iter()
        .find_map(|key| match engine.store.get_stroke_ref(key)? {
            Stroke::ShapeStroke(s) => match &s.shape {
                Shape::Line(line) => Some((line.start, line.end)),
                _ => None,
            },
            _ => None,
        })
        .expect("a line")
}

#[test]
fn a_line_snaps_to_the_ends_of_a_stroke() {
    let mut engine = engine(true, true);
    // Starts 5 away from the end of the stroke, ends far from everything.
    pen(
        &mut engine,
        &[
            Vector2::new(304.0, 103.0),
            Vector2::new(350.0, 200.0),
            Vector2::new(400.0, 333.0),
        ],
    );
    let (start, end) = drawn_line(&engine);
    assert_eq!(start, Vector2::new(300.0, 100.0));
    // Not near a key point: the document grid can still move it a little, but not to the stroke.
    assert!((end - Vector2::new(400.0, 333.0)).length() < 15.0);
}

#[test]
fn the_end_of_a_line_snaps_too_and_the_middle_of_a_stroke_does_not() {
    let mut engine = engine(true, true);
    pen(
        &mut engine,
        &[
            // Above the middle of the stroke, which is no key point.
            Vector2::new(200.0, 104.0),
            Vector2::new(150.0, 250.0),
            Vector2::new(97.0, 95.0),
        ],
    );
    let (start, end) = drawn_line(&engine);
    assert_ne!(start, Vector2::new(200.0, 100.0));
    assert_eq!(end, Vector2::new(100.0, 100.0));
}

#[test]
fn snapping_can_be_turned_off() {
    for (snap, key_points) in [(false, true), (true, false)] {
        let mut engine = engine(snap, key_points);
        pen(
            &mut engine,
            &[Vector2::new(304.0, 103.0), Vector2::new(400.0, 333.0)],
        );
        let (start, _) = drawn_line(&engine);
        assert_ne!(start, Vector2::new(300.0, 100.0), "{snap} {key_points}");
    }
    // It is on by default, but only has an effect together with snapping.
    let config = crate::engine::EngineConfig::default();
    assert!(config.snap_key_points && !config.snap_positions);
}

#[test]
fn the_snap_distance_is_on_screen_and_hidden_layers_are_ignored() {
    let mut engine = engine(true, true);
    // Zoomed in by 4, 12 px on screen are 3 units: 5 units away is too far.
    let _ = engine.camera.zoom_to(4.0);
    assert_eq!(
        engine.store.key_point_near(
            Vector2::new(304.0, 103.0),
            crate::snap::KEY_POINT_SNAP_DIST / engine.camera.total_zoom(),
            &[]
        ),
        None
    );
    let near = engine
        .store
        .key_point_near(Vector2::new(302.0, 101.0), 3.0, &[]);
    assert_eq!(near, Some(Vector2::new(300.0, 100.0)));

    // Strokes that are ignored, hidden, or broken input give nothing.
    let key = engine.store.stroke_keys_as_rendered()[0];
    assert_eq!(
        engine
            .store
            .key_point_near(Vector2::new(302.0, 101.0), 3.0, &[key]),
        None
    );
    assert_eq!(
        engine
            .store
            .key_point_near(Vector2::new(f64::NAN, 0.0), 3.0, &[]),
        None
    );
    assert_eq!(
        engine
            .store
            .key_point_near(Vector2::new(302.0, 101.0), 0.0, &[]),
        None
    );
    let layer = engine.layers().active();
    let _ = engine.layer_set_visible(layer, false);
    assert_eq!(
        engine
            .store
            .key_point_near(Vector2::new(302.0, 101.0), 3.0, &[]),
        None
    );
}

#[test]
fn shapes_have_their_corners_and_centres_as_key_points() {
    use rnote_compose::shapes::{Ellipse, Line, Rectangle};

    let line = Shape::Line(Line {
        start: Vector2::new(0.0, 0.0),
        end: Vector2::new(10.0, 20.0),
    });
    assert!(line.key_points().contains(&Vector2::new(5.0, 10.0)));

    let rect = Shape::Rectangle(Rectangle::from_p2d_aabb(p2d::bounding_volume::Aabb::new(
        Vector2::new(10.0, 10.0),
        Vector2::new(30.0, 50.0),
    )));
    let points = rect.key_points();
    for expected in [
        Vector2::new(10.0, 10.0),
        Vector2::new(30.0, 50.0),
        Vector2::new(20.0, 30.0),
        Vector2::new(20.0, 10.0),
    ] {
        assert!(
            points.iter().any(|p| (*p - expected).length() < 1e-9),
            "{expected:?} not in {points:?}"
        );
    }

    let ellipse = Shape::Ellipse(Ellipse {
        radii: Vector2::new(30.0, 10.0),
        affine: p2d::glamx::DAffine2::from_translation(Vector2::new(100.0, 100.0)),
    });
    let points = ellipse.key_points();
    assert!(points.contains(&Vector2::new(100.0, 100.0)));
    assert!(points.contains(&Vector2::new(130.0, 100.0)));
    assert!(points.contains(&Vector2::new(100.0, 90.0)));
}
