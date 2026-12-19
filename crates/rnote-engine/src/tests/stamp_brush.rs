//! The natural (stamp) brush style.

use crate::Engine;
use crate::Image;
use crate::engine::EngineSnapshot;
use crate::pens::PenStyle;
use crate::pens::pensconfig::brushconfig::BrushStyle;
use crate::store::StrokeKey;
use crate::strokes::{BrushStroke, Stroke};
use p2d::math::Vector2;
use rnote_compose::builders::PenPathBuilderType;
use rnote_compose::penpath::Element;
use rnote_compose::shapes::Shapeable;
use rnote_compose::style::stamp::{StampPreset, StampTip};
use rnote_compose::{Color, PenEvent, Style};
use std::collections::HashSet;
use std::time::Instant;

/// Draws a horizontal stroke from x = 100 to 500 at y = 200 with the natural brush.
fn draw(engine: &mut Engine, preset: StampPreset) -> StrokeKey {
    {
        let mut config = engine.config.write();
        let brush_config = &mut config.pens_config.brush_config;
        brush_config.builder_type = PenPathBuilderType::Simple;
        brush_config.style = BrushStyle::Stamp;
        brush_config.apply_stamp_preset(preset);
    }
    let _ = engine.change_pen_style(PenStyle::Brush);
    let before: HashSet<StrokeKey> = engine.store.keys_unordered().into_iter().collect();
    let now = Instant::now();
    for i in 0..=40 {
        let element = Element::new(Vector2::new(100.0 + 10.0 * i as f64, 200.0), 0.8);
        let event = if i < 40 {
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

fn brushstroke(engine: &Engine, key: StrokeKey) -> BrushStroke {
    match engine.store.get_stroke_ref(key) {
        Some(Stroke::BrushStroke(brushstroke)) => brushstroke.clone(),
        other => panic!("not a brush stroke: {other:?}"),
    }
}

/// The ink (added up opacity) of every column of the image, and the x position of the first column.
fn ink_per_column(image: &Image) -> (Vec<f64>, f64) {
    let (width, height) = (image.pixel_width as usize, image.pixel_height as usize);
    assert_eq!(image.data.len(), width * height * 4);
    let columns = (0..width)
        .map(|column| {
            (0..height)
                .map(|row| f64::from(image.data[(row * width + column) * 4 + 3]) / 255.0)
                .sum()
        })
        .collect();
    (columns, image.rectangle.bounds().mins.x)
}

#[test]
fn the_natural_brush_makes_strokes_in_the_stamp_style() {
    let mut engine = Engine::default();
    engine
        .config
        .write()
        .pens_config
        .set_all_stroke_colors(Color::new(0.8, 0.1, 0.1, 1.0));
    let key = draw(&mut engine, StampPreset::Charcoal);
    let stroke = brushstroke(&engine, key);
    let Style::Stamp(options) = &stroke.style else {
        panic!("not the stamp style: {:?}", stroke.style);
    };
    assert_eq!(options.tip, StampTip::Grain);
    assert_eq!(options.stroke_width, 16.0);
    assert_eq!(options.stroke_color, Some(Color::new(0.8, 0.1, 0.1, 1.0)));
    assert!(options.seed.is_some());
    // The bounds hold the path with room for the stamps.
    let bounds = stroke.bounds();
    assert!(bounds.mins.x <= 92.0 && bounds.maxs.x >= 508.0);
    assert!(bounds.mins.y <= 192.0 && bounds.maxs.y >= 208.0);

    // Every stroke gets its own seed.
    let other = draw(&mut engine, StampPreset::Charcoal);
    let Style::Stamp(other_options) = brushstroke(&engine, other).style else {
        panic!("not the stamp style");
    };
    assert_ne!(other_options.seed, options.seed);
}

#[test]
fn stamp_strokes_are_inked_along_the_path_and_render_the_same_every_time() {
    let mut engine = Engine::default();
    for preset in [
        StampPreset::Pencil,
        StampPreset::Charcoal,
        StampPreset::Airbrush,
    ] {
        let key = draw(&mut engine, preset);
        let stroke = brushstroke(&engine, key);
        let render = || {
            Image::gen_with_piet(
                |cx| {
                    use crate::Drawable;
                    stroke.draw(cx, 1.0)
                },
                stroke.bounds(),
                1.0,
            )
            .unwrap()
        };
        let image = render();
        let (columns, origin) = ink_per_column(&image);
        // Ink in every stretch of 10 along the path.
        for x in (110..490).step_by(10) {
            let from = (f64::from(x) - origin) as usize;
            let ink: f64 = columns[from..from + 10].iter().sum();
            assert!(ink > 0.5, "{preset:?}: no ink at x = {x}");
        }
        // The same picture when rendered again.
        assert_eq!(image.data, render().data, "{preset:?}");
    }
}

#[test]
fn the_last_segments_of_a_stamp_stroke_render_on_their_own() {
    let mut engine = Engine::default();
    let key = draw(&mut engine, StampPreset::Charcoal);
    let stroke = brushstroke(&engine, key);
    let image = stroke
        .gen_image_for_last_segments(3, 1.0)
        .unwrap()
        .expect("an image");
    let bounds = image.rectangle.bounds();
    // Only around the end of the stroke.
    assert!(bounds.mins.x > 400.0 && bounds.maxs.x > 500.0, "{bounds:?}");
    let (columns, _) = ink_per_column(&image);
    assert!(columns.iter().sum::<f64>() > 5.0);
}

#[test]
fn stamp_strokes_survive_saving_and_loading() {
    let mut engine = Engine::default();
    let key = draw(&mut engine, StampPreset::Airbrush);
    let Style::Stamp(saved) = brushstroke(&engine, key).style else {
        panic!("not the stamp style");
    };

    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.load_snapshot(snapshot);

    let keys = loaded.store.stroke_keys_as_rendered();
    assert_eq!(keys.len(), 1);
    let Style::Stamp(options) = brushstroke(&loaded, keys[0]).style else {
        panic!("not the stamp style after loading");
    };
    assert_eq!(options.tip, StampTip::Soft);
    assert_eq!(options.seed, saved.seed);
    assert_eq!(options.stroke_width, saved.stroke_width);
    assert!((options.flow - saved.flow).abs() < 1e-3);
    assert!((options.spacing - saved.spacing).abs() < 1e-3);
}

#[test]
fn a_preset_changes_the_brush_but_keeps_its_colour() {
    let engine = Engine::default();
    let mut config = engine.config.write();
    config
        .pens_config
        .set_all_stroke_colors(Color::new(0.1, 0.2, 0.9, 1.0));
    let brush_config = &mut config.pens_config.brush_config;
    brush_config.apply_stamp_preset(StampPreset::Airbrush);
    assert_eq!(brush_config.stamp_preset, StampPreset::Airbrush);
    assert_eq!(brush_config.stamp_options.tip, StampTip::Soft);
    assert_eq!(brush_config.stamp_options.stroke_width, 30.0);
    assert_eq!(
        brush_config.stamp_options.stroke_color,
        Some(Color::new(0.1, 0.2, 0.9, 1.0))
    );
}

/// Writes a picture of the presets to the file named by `RNOTE_STAMP_SAMPLE`, to look at them.
#[test]
#[ignore = "writes a picture for a look by eye"]
fn render_a_sample_of_the_presets() {
    use rnote_compose::penpath::{PenPath, Segment};
    use rnote_compose::style::Composer;
    use rnote_compose::style::stamp::StampOptions;

    let Ok(file) = std::env::var("RNOTE_STAMP_SAMPLE") else {
        return;
    };
    let bounds =
        p2d::bounding_volume::Aabb::new(Vector2::new(0.0, 0.0), Vector2::new(640.0, 330.0));
    let image = Image::gen_with_piet(
        |cx| {
            use piet::RenderContext;
            cx.fill(
                kurbo::Rect::new(0.0, 0.0, 640.0, 330.0),
                &piet::Color::WHITE,
            );
            for (row, preset) in [
                StampPreset::Pencil,
                StampPreset::Charcoal,
                StampPreset::Airbrush,
            ]
            .into_iter()
            .enumerate()
            {
                let y = 60.0 + 105.0 * row as f64;
                // A wave with the pressure rising from light to full.
                let point = |i: usize| {
                    let t = i as f64 / 120.0;
                    Element::new(
                        Vector2::new(40.0 + 560.0 * t, y + 30.0 * (t * 12.0).sin()),
                        0.1 + 0.9 * t,
                    )
                };
                let mut path = PenPath::new(point(0));
                path.segments
                    .extend((1..=120).map(|i| Segment::LineTo { end: point(i) }));
                let mut options = StampOptions {
                    seed: Some(42),
                    ..Default::default()
                };
                options.apply_preset(preset);
                path.draw_composed(cx, &options);
            }
            Ok(())
        },
        bounds,
        2.0,
    )
    .unwrap();
    let bytes = image
        .into_encoded_bytes(image::ImageFormat::Png, None)
        .unwrap();
    std::fs::write(file, bytes).unwrap();
}
