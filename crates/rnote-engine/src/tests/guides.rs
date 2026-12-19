//! Shape guides.

use crate::Engine;
use crate::engine::EngineSnapshot;
use crate::guide::{Guide, GuideKind};
use crate::pens::PenStyle;
use crate::pens::pensconfig::toolsconfig::ToolStyle;
use crate::strokes::Stroke;
use p2d::math::Vector2;
use rnote_compose::PenEvent;
use rnote_compose::builders::PenPathBuilderType;
use rnote_compose::penpath::Element;
use std::collections::HashSet;
use std::time::Instant;

fn pen(engine: &mut Engine, points: &[Vector2]) {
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
}

fn brush_engine() -> Engine {
    let mut engine = Engine::default();
    engine.config.write().pens_config.brush_config.builder_type = PenPathBuilderType::Simple;
    let _ = engine.change_pen_style(PenStyle::Brush);
    engine
}

fn anchors(engine: &Engine) -> Vec<Vector2> {
    let keys = engine.store.stroke_keys_as_rendered();
    assert_eq!(keys.len(), 1);
    match engine.store.get_stroke_ref(keys[0]).unwrap() {
        Stroke::BrushStroke(b) => b.path.anchors(),
        _ => panic!("not a brush stroke"),
    }
}

/// A wavy stroke from x = 100 to 500 around y = 200.
fn wavy() -> Vec<Vector2> {
    (0..=40)
        .map(|i| {
            Vector2::new(
                100.0 + 10.0 * i as f64,
                200.0 + 15.0 * (i as f64 * 0.7).sin(),
            )
        })
        .collect()
}

#[test]
fn strokes_follow_a_line_guide() {
    let mut engine = brush_engine();
    engine.document.guide = Some(Guide::Line {
        start: Vector2::new(150.0, 180.0),
        end: Vector2::new(450.0, 180.0),
    });
    pen(&mut engine, &wavy());
    for p in anchors(&engine) {
        // On the guide, and not beyond its ends.
        assert!((p.y - 180.0).abs() < 1e-9, "{p:?}");
        assert!((150.0..=450.0).contains(&p.x), "{p:?}");
    }
}

#[test]
fn strokes_follow_an_ellipse_guide_and_are_free_without_one() {
    let mut engine = brush_engine();
    let (center, radii) = (Vector2::new(300.0, 200.0), Vector2::new(220.0, 60.0));
    engine.document.guide = Some(Guide::Ellipse { center, radii });
    pen(&mut engine, &wavy());
    for p in anchors(&engine) {
        assert!(
            (((p - center) / radii).length() - 1.0).abs() < 1e-6,
            "{p:?}"
        );
    }

    let mut free = brush_engine();
    pen(&mut free, &wavy());
    let mut drawn = anchors(&free);
    drawn.dedup();
    assert_eq!(drawn, wavy());
}

#[test]
fn choosing_a_guide_puts_it_into_the_view() {
    let mut engine = Engine::default();
    assert_eq!(engine.guide_kind(), None);
    let flags = engine.set_guide(Some(GuideKind::Rectangle));
    assert!(flags.redraw && flags.store_modified);
    let guide = engine.document.guide.unwrap();
    let viewport = engine.camera.viewport();
    assert!((guide.bounds().center() - viewport.center()).length() < 1e-9);

    // Choosing the same kind again keeps the guide where it is.
    engine
        .document
        .guide
        .as_mut()
        .unwrap()
        .translate(Vector2::new(40.0, 0.0));
    let moved = engine.document.guide;
    assert!(!engine.set_guide(Some(GuideKind::Rectangle)).redraw);
    assert_eq!(engine.document.guide, moved);
    // Another kind replaces it, `None` hides it.
    let _ = engine.set_guide(Some(GuideKind::Line));
    assert_eq!(engine.guide_kind(), Some(GuideKind::Line));
    let _ = engine.set_guide(None);
    assert_eq!(engine.document.guide, None);
    assert!(!engine.set_guide(None).redraw);
}

#[test]
fn the_guide_tool_drags_handles_and_moves_the_guide() {
    let mut engine = Engine::default();
    engine.document.guide = Some(Guide::Line {
        start: Vector2::new(100.0, 100.0),
        end: Vector2::new(300.0, 100.0),
    });
    engine.config.write().pens_config.tools_config.style = ToolStyle::Guide;
    let _ = engine.change_pen_style(PenStyle::Tools);

    // Grabbing near the end handle moves only that end.
    pen(
        &mut engine,
        &[
            Vector2::new(305.0, 104.0),
            Vector2::new(350.0, 200.0),
            Vector2::new(400.0, 250.0),
        ],
    );
    assert_eq!(
        engine.document.guide,
        Some(Guide::Line {
            start: Vector2::new(100.0, 100.0),
            end: Vector2::new(400.0, 250.0)
        })
    );
    // Dragging away from the handles moves the whole guide.
    pen(
        &mut engine,
        &[
            Vector2::new(600.0, 600.0),
            Vector2::new(610.0, 590.0),
            Vector2::new(630.0, 570.0),
        ],
    );
    assert_eq!(
        engine.document.guide,
        Some(Guide::Line {
            start: Vector2::new(130.0, 70.0),
            end: Vector2::new(430.0, 220.0)
        })
    );
    // Without a guide the tool does nothing.
    engine.document.guide = None;
    pen(
        &mut engine,
        &[Vector2::new(1.0, 1.0), Vector2::new(50.0, 50.0)],
    );
    assert_eq!(engine.document.guide, None);
    assert!(engine.store.stroke_keys_as_rendered().is_empty());
}

#[test]
fn the_guide_is_saved_with_the_document() {
    let mut engine = Engine::default();
    let guide = Guide::Ellipse {
        center: Vector2::new(123.5, 77.25),
        radii: Vector2::new(40.0, 12.0),
    };
    engine.document.guide = Some(guide);
    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.load_snapshot(snapshot);
    assert_eq!(loaded.document.guide, Some(guide));
}

#[test]
fn strokes_snap_to_the_perspective_grid() {
    use crate::perspective::{PerspectiveGrid, PerspectivePreset};

    let mut engine = brush_engine();
    engine.document.perspective = Some(PerspectiveGrid::from_preset(
        PerspectivePreset::TwoPointCentered,
        Vector2::new(300.0, 100.0),
        1.0,
    ));
    // Roughly towards the right vanishing point at (650, 100), with a wobble.
    let start = Vector2::new(200.0, 300.0);
    let points: Vec<Vector2> = (0..=30)
        .map(|i| {
            start
                + Vector2::new(10.0 * i as f64, -4.0 * i as f64)
                + Vector2::new(0.0, 6.0 * (i as f64).sin())
        })
        .collect();
    pen(&mut engine, &points);
    let dir = (Vector2::new(650.0, 100.0) - start).normalize();
    for p in anchors(&engine) {
        let off_line = (p - start).perp_dot(dir).abs();
        assert!(off_line < 1e-6, "{p:?}");
    }

    // Without snapping the stroke is drawn as it is.
    let mut engine = brush_engine();
    let mut grid = PerspectiveGrid::from_preset(
        PerspectivePreset::TwoPointCentered,
        Vector2::new(300.0, 100.0),
        1.0,
    );
    grid.snap = false;
    engine.document.perspective = Some(grid);
    pen(&mut engine, &points);
    assert!(
        anchors(&engine)
            .iter()
            .any(|p| (*p - start).perp_dot(dir).abs() > 1.0)
    );
}

#[test]
fn the_guide_tool_drags_vanishing_points() {
    use crate::perspective::{PerspectiveGrid, PerspectivePreset};

    let mut engine = Engine::default();
    engine.document.perspective = Some(PerspectiveGrid::from_preset(
        PerspectivePreset::TwoPointCentered,
        Vector2::ZERO,
        1.0,
    ));
    engine.config.write().pens_config.tools_config.style = ToolStyle::Guide;
    let _ = engine.change_pen_style(PenStyle::Tools);
    // Grab the left point, near enough.
    pen(
        &mut engine,
        &[
            Vector2::new(-345.0, 3.0),
            Vector2::new(-300.0, 50.0),
            Vector2::new(-200.0, 100.0),
        ],
    );
    let grid = engine.document.perspective.as_ref().unwrap();
    assert_eq!(grid.vanishing_points[0], Vector2::new(-200.0, 100.0));
    assert_eq!(grid.vanishing_points[1], Vector2::new(350.0, 0.0));

    // Away from the points the whole grid is moved.
    pen(
        &mut engine,
        &[Vector2::new(0.0, 300.0), Vector2::new(10.0, 320.0)],
    );
    let grid = engine.document.perspective.as_ref().unwrap();
    assert_eq!(grid.vanishing_points[1], Vector2::new(360.0, 20.0));
}
