//! Masks: strokes that hide the ink on their layer without deleting it.

use crate::Engine;
use crate::engine::EngineSnapshot;
use crate::pens::PenStyle;
use crate::pens::pensconfig::brushconfig::BrushStyle;
use crate::strokes::Stroke;
use p2d::math::Vector2;
use rnote_compose::builders::PenPathBuilderType;
use rnote_compose::penpath::Element;
use rnote_compose::style::PressureCurve;
use rnote_compose::{Color, PenEvent};
use std::collections::HashSet;
use std::time::Instant;

const BLACK: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

fn engine() -> Engine {
    let mut engine = Engine::default();
    {
        let mut config = engine.config.write();
        config.pens_config.set_all_stroke_colors(BLACK);
        let brush_config = &mut config.pens_config.brush_config;
        brush_config.builder_type = PenPathBuilderType::Simple;
        brush_config.style = BrushStyle::Solid;
        // The same width everywhere.
        brush_config.solid_options.pressure_curve = PressureCurve::Const;
        brush_config.solid_options.stroke_width = 10.0;
    }
    let _ = engine.change_pen_style(PenStyle::Brush);
    engine
}

/// Draws a line with the brush, as ink or as a mask.
fn draw(engine: &mut Engine, from: Vector2, to: Vector2, mask: bool, width: f64) {
    {
        let mut config = engine.config.write();
        config.pens_config.brush_config.mask = mask;
        config.pens_config.brush_config.solid_options.stroke_width = width;
    }
    let _ = engine.change_pen_style(PenStyle::Brush);
    let now = Instant::now();
    for i in 0..=20 {
        let element = Element::new(from.lerp(to, f64::from(i) / 20.0), 1.0);
        let event = if i < 20 {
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

fn ink(engine: &mut Engine, from: (f64, f64), to: (f64, f64)) {
    draw(engine, from.into(), to.into(), false, 10.0);
}

fn mask(engine: &mut Engine, from: (f64, f64), to: (f64, f64)) {
    draw(engine, from.into(), to.into(), true, 30.0);
}

/// The drawing as it is exported (without the background): the opacity of the ink at positions of the document.
struct Picture {
    data: Vec<u8>,
    stride: usize,
}

impl Picture {
    const SIZE: i32 = 600;

    fn of(engine: &Engine) -> Self {
        let mut surface =
            cairo::ImageSurface::create(cairo::Format::ARgb32, Self::SIZE, Self::SIZE).unwrap();
        {
            let cx = cairo::Context::new(&surface).unwrap();
            engine
                .extract_document_content()
                .draw_to_cairo(&cx, false, false, false, 0.0, 1.0)
                .unwrap();
        }
        surface.flush();
        let stride = surface.stride() as usize;
        let data = surface.data().unwrap().to_vec();
        Self { data, stride }
    }

    /// The opacity at the position, in the range [0.0, 1.0].
    fn at(&self, x: f64, y: f64) -> f64 {
        let (x, y) = (x.round() as usize, y.round() as usize);
        f64::from(self.data[y * self.stride + x * 4 + 3]) / 255.0
    }
}

fn n_strokes(engine: &Engine) -> usize {
    engine.store.stroke_keys_as_rendered().len()
}

#[test]
fn a_mask_hides_the_ink_under_it_without_deleting_anything() {
    let mut engine = engine();
    ink(&mut engine, (100.0, 200.0), (500.0, 200.0));
    let before = Picture::of(&engine);
    assert!(before.at(200.0, 200.0) > 0.95);
    assert!(before.at(300.0, 200.0) > 0.95);

    mask(&mut engine, (300.0, 100.0), (300.0, 300.0));
    let after = Picture::of(&engine);
    // Gone where the mask is, untouched elsewhere.
    assert!(after.at(300.0, 200.0) < 0.02, "{}", after.at(300.0, 200.0));
    assert!(after.at(308.0, 200.0) < 0.02);
    assert!(after.at(200.0, 200.0) > 0.95);
    assert!(after.at(400.0, 200.0) > 0.95);
    // The mask itself is not drawn.
    assert!(after.at(300.0, 120.0) < 0.02);

    // Both strokes are there, and the ink stroke still has its whole path.
    assert_eq!(n_strokes(&engine), 2);
    assert_eq!(engine.mask_count(), 1);
    let ink_stroke = engine
        .store
        .stroke_keys_as_rendered()
        .into_iter()
        .find_map(|key| match engine.store.get_stroke_ref(key) {
            Some(Stroke::BrushStroke(brushstroke)) if !brushstroke.mask => {
                Some(brushstroke.clone())
            }
            _ => None,
        })
        .unwrap();
    let last = ink_stroke.path.segments.last().unwrap().end().pos;
    assert_eq!(ink_stroke.path.start.pos, Vector2::new(100.0, 200.0));
    assert_eq!(last, Vector2::new(500.0, 200.0));
}

#[test]
fn ink_that_is_drawn_after_a_mask_is_not_hidden_by_it() {
    let mut engine = engine();
    ink(&mut engine, (100.0, 200.0), (500.0, 200.0));
    mask(&mut engine, (300.0, 100.0), (300.0, 300.0));
    // Over the masked spot again, a bit lower so that both can be told apart.
    ink(&mut engine, (250.0, 206.0), (350.0, 206.0));
    let picture = Picture::of(&engine);
    assert!(
        picture.at(300.0, 208.0) > 0.95,
        "{}",
        picture.at(300.0, 208.0)
    );
    // The first line is still hidden there.
    assert!(picture.at(300.0, 197.0) < 0.02);

    // A second mask hides the new ink too, and what was hidden stays hidden.
    mask(&mut engine, (300.0, 150.0), (300.0, 250.0));
    let picture = Picture::of(&engine);
    assert!(picture.at(300.0, 208.0) < 0.02);
    assert!(picture.at(300.0, 197.0) < 0.02);
    assert!(picture.at(260.0, 208.0) > 0.95);
}

#[test]
fn a_mask_only_works_on_its_own_layer() {
    let mut engine = engine();
    ink(&mut engine, (100.0, 200.0), (500.0, 200.0));
    let _ = engine.layer_add();
    ink(&mut engine, (100.0, 400.0), (500.0, 400.0));
    // On the new layer, across both lines.
    mask(&mut engine, (300.0, 100.0), (300.0, 500.0));
    let picture = Picture::of(&engine);
    assert!(picture.at(300.0, 400.0) < 0.02);
    assert!(picture.at(300.0, 200.0) > 0.95);
}

#[test]
fn a_half_opaque_mask_hides_half() {
    let mut engine = engine();
    ink(&mut engine, (100.0, 200.0), (500.0, 200.0));
    engine
        .config
        .write()
        .pens_config
        .set_all_stroke_colors(Color::new(0.0, 0.0, 0.0, 0.5));
    mask(&mut engine, (300.0, 100.0), (300.0, 300.0));
    let picture = Picture::of(&engine);
    let left = picture.at(300.0, 200.0);
    assert!((left - 0.5).abs() < 0.05, "{left}");
}

#[test]
fn clearing_the_masks_brings_the_ink_back_and_can_be_undone() {
    let mut engine = engine();
    ink(&mut engine, (100.0, 200.0), (500.0, 200.0));
    mask(&mut engine, (300.0, 100.0), (300.0, 300.0));
    mask(&mut engine, (400.0, 100.0), (400.0, 300.0));
    assert_eq!(engine.mask_count(), 2);

    let flags = engine.clear_masks();
    assert!(flags.store_modified && flags.redraw);
    assert_eq!(engine.mask_count(), 0);
    assert_eq!(n_strokes(&engine), 1);
    let picture = Picture::of(&engine);
    assert!(picture.at(300.0, 200.0) > 0.95 && picture.at(400.0, 200.0) > 0.95);
    // Nothing to clear: nothing happens.
    assert!(!engine.clear_masks().store_modified);

    let _ = engine.undo(Instant::now());
    assert_eq!(engine.mask_count(), 2);
    assert!(Picture::of(&engine).at(300.0, 200.0) < 0.02);

    // Undoing a mask itself brings the ink back as well.
    let _ = engine.undo(Instant::now());
    assert_eq!(engine.mask_count(), 1);
    let picture = Picture::of(&engine);
    assert!(picture.at(400.0, 200.0) > 0.95 && picture.at(300.0, 200.0) < 0.02);
}

#[test]
fn masks_are_not_selected_and_are_left_out_of_outline_exports() {
    let mut engine = engine();
    ink(&mut engine, (100.0, 200.0), (500.0, 200.0));
    mask(&mut engine, (300.0, 100.0), (300.0, 300.0));

    let all = engine.store.stroke_keys_as_rendered();
    engine.store.set_selected_keys(&all, true);
    let selected = engine.store.selection_keys_as_rendered();
    assert_eq!(selected.len(), 1);
    assert!(!engine.store.is_mask(selected[0]));
    engine.store.set_selected_keys(&all, false);

    assert_eq!(engine.dxf_polylines().len(), 1);
}

#[test]
fn masks_survive_saving_and_loading() {
    let mut engine = engine();
    ink(&mut engine, (100.0, 200.0), (500.0, 200.0));
    mask(&mut engine, (300.0, 100.0), (300.0, 300.0));

    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.load_snapshot(snapshot);

    assert_eq!(n_strokes(&loaded), 2);
    assert_eq!(loaded.mask_count(), 1);
    let picture = Picture::of(&loaded);
    assert!(picture.at(300.0, 200.0) < 0.02 && picture.at(200.0, 200.0) > 0.95);
}

#[test]
fn the_svg_of_a_masked_drawing_uses_masks_and_no_filters() {
    let mut engine = engine();
    ink(&mut engine, (100.0, 200.0), (500.0, 200.0));
    let plain = engine
        .extract_document_content()
        .gen_svg(false, false, false, 0.0)
        .unwrap()
        .unwrap()
        .to_document();
    assert!(!plain.contains("<mask"));

    mask(&mut engine, (300.0, 100.0), (300.0, 300.0));
    ink(&mut engine, (250.0, 230.0), (350.0, 230.0));
    mask(&mut engine, (320.0, 100.0), (320.0, 300.0));
    let svg = engine
        .extract_document_content()
        .gen_svg(false, false, false, 0.0)
        .unwrap()
        .unwrap()
        .to_document();
    // One mask element per run of masks, nested, and none of the filters that renderers do not display.
    assert_eq!(svg.matches("<mask ").count(), 2);
    assert_eq!(svg.matches("mask=\"url(#").count(), 2);
    assert!(!svg.contains("<filter") && !svg.contains("feComposite") && !svg.contains("feImage"));
    // The Svg is well formed.
    assert!(roxmltree::Document::parse(&svg).is_ok());
}

/// Writes a masked drawing as Svg to the file named by `RNOTE_MASK_SVG`, to look at it with other programs.
#[test]
#[ignore = "writes a file for a check with other programs"]
fn write_a_sample_svg() {
    let Ok(file) = std::env::var("RNOTE_MASK_SVG") else {
        return;
    };
    let mut engine = engine();
    ink(&mut engine, (100.0, 200.0), (500.0, 200.0));
    mask(&mut engine, (300.0, 100.0), (300.0, 300.0));
    ink(&mut engine, (250.0, 230.0), (350.0, 230.0));
    let svg = engine
        .extract_document_content()
        .gen_svg(false, false, false, 0.0)
        .unwrap()
        .unwrap();
    std::fs::write(file, svg.to_document()).unwrap();
}
