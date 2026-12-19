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

/// Rendering of the solid brush: width at low pressure and tapered ends.
mod solid_rendering {
    use crate::Image;
    use p2d::math::Vector2;
    use rnote_compose::penpath::{Element, PenPath, Segment};
    use rnote_compose::style::Composer;
    use rnote_compose::style::PressureCurve;
    use rnote_compose::style::smooth::SmoothOptions;

    /// A horizontal path from x = 0 to 400 at y = 50 with the given pressure, made of short lines.
    fn path(pressure: f64) -> PenPath {
        let mut path = PenPath::new(Element::new(Vector2::new(0.0, 50.0), pressure));
        path.segments.extend((1..=80).map(|i| Segment::LineTo {
            end: Element::new(Vector2::new(5.0 * i as f64, 50.0), pressure),
        }));
        path
    }

    /// The thickness of the ink at the given x positions.
    fn thickness(path: &PenPath, options: &SmoothOptions, xs: &[f64]) -> Vec<f64> {
        let bounds = path.composed_bounds(options);
        let image = Image::gen_with_piet(
            |cx| {
                path.draw_composed(cx, options);
                Ok(())
            },
            bounds,
            1.0,
        )
        .unwrap();
        let (width, height) = (image.pixel_width as usize, image.pixel_height as usize);
        assert_eq!(image.data.len(), width * height * 4);
        xs.iter()
            .map(|&x| {
                let column = ((x - bounds.mins.x).round() as usize).min(width - 1);
                // The coverage of every pixel of the column, added up.
                (0..height)
                    .map(|row| f64::from(image.data[(row * width + column) * 4 + 3]) / 255.0)
                    .sum()
            })
            .collect()
    }

    fn options(width: f64) -> SmoothOptions {
        SmoothOptions {
            stroke_width: width,
            pressure_curve: PressureCurve::Linear,
            ..Default::default()
        }
    }

    #[test]
    fn the_minimum_width_applies_at_low_pressure() {
        let mut options = options(20.0);
        // Without a minimum, a tenth of the pressure gives a tenth of the width.
        let thin = thickness(&path(0.1), &options, &[200.0])[0];
        assert!((thin - 2.0).abs() < 0.6, "{thin}");
        // With a minimum of half: 50 % + 10 % of the remaining half.
        options.pressure_min = 0.5;
        let thick = thickness(&path(0.1), &options, &[200.0])[0];
        assert!((thick - 11.0).abs() < 0.6, "{thick}");
        // Full pressure gives the full width either way.
        let full = thickness(&path(1.0), &options, &[200.0])[0];
        assert!((full - 20.0).abs() < 0.6, "{full}");
        assert_eq!(options.width_for_pressure(1.0), 20.0);
        // Values that make no sense are handled.
        options.pressure_min = f64::NAN;
        assert_eq!(options.width_for_pressure(0.0), 0.0);
        options.pressure_min = 7.0;
        assert_eq!(options.width_for_pressure(0.0), 20.0);
        assert_eq!(options.width_for_pressure(-3.0), 20.0);
    }

    #[test]
    fn tapered_ends_get_thinner_and_the_middle_keeps_its_width() {
        let mut options = options(20.0);
        options.taper_start = 100.0;
        options.taper_end = 40.0;
        let t = thickness(
            &path(1.0),
            &options,
            &[10.0, 50.0, 100.0, 200.0, 360.0, 380.0, 395.0],
        );
        // The start grows over 100: a tenth, half, full.
        assert!((t[0] - 2.0).abs() < 0.8, "{t:?}");
        assert!((t[1] - 10.0).abs() < 0.8, "{t:?}");
        assert!((t[2] - 20.0).abs() < 0.8, "{t:?}");
        assert!((t[3] - 20.0).abs() < 0.8, "{t:?}");
        // The end shrinks over the last 40.
        assert!((t[4] - 20.0).abs() < 0.8, "{t:?}");
        assert!((t[5] - 10.0).abs() < 0.8, "{t:?}");
        assert!((t[6] - 2.5).abs() < 0.8, "{t:?}");

        // Without tapers the width is the same everywhere.
        let plain = thickness(
            &path(1.0),
            &super::solid_rendering::options(20.0),
            &[10.0, 200.0, 390.0],
        );
        for value in plain {
            assert!((value - 20.0).abs() < 0.8, "{value}");
        }
        // The factor itself, also for values that make no sense.
        assert_eq!(options.taper_factor(50.0, 400.0), 0.5);
        assert_eq!(options.taper_factor(390.0, 400.0), 0.25);
        options.taper_start = f64::NAN;
        options.taper_end = -5.0;
        assert_eq!(options.taper_factor(1.0, 400.0), 1.0);
    }

    #[test]
    fn a_part_of_a_path_that_is_still_drawn_tapers_only_at_its_start() {
        let mut options = options(20.0);
        options.taper_start = 100.0;
        options.taper_end = 100.0;
        // The part from x = 50 on, of a path that goes on.
        let mut part = PenPath::new(Element::new(Vector2::new(50.0, 50.0), 1.0));
        part.segments.extend((11..=40).map(|i| Segment::LineTo {
            end: Element::new(Vector2::new(5.0 * i as f64, 50.0), 1.0),
        }));
        let bounds = part.composed_bounds(&options);
        let image = Image::gen_with_piet(
            |cx| {
                part.draw_composed_part(cx, &options, 50.0, false);
                Ok(())
            },
            bounds,
            1.0,
        )
        .unwrap();
        let (width, height) = (image.pixel_width as usize, image.pixel_height as usize);
        let at = |x: f64| -> f64 {
            let column = ((x - bounds.mins.x).round() as usize).min(width - 1);
            (0..height)
                .map(|row| f64::from(image.data[(row * width + column) * 4 + 3]) / 255.0)
                .sum()
        };
        // It continues the taper of the start where the part before it left off, and is not thinner at its end.
        assert!((at(55.0) - 11.0).abs() < 0.8, "{}", at(55.0));
        assert!((at(150.0) - 20.0).abs() < 0.8, "{}", at(150.0));
        assert!((at(195.0) - 20.0).abs() < 0.8, "{}", at(195.0));
    }
}
