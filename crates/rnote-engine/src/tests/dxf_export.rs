//! Export of the outlines of a drawing as DXF.

use crate::Engine;
use crate::engine::export::{DocExportFormat, DocExportPrefs};
use crate::pens::PenStyle;
use p2d::math::Vector2;
use rnote_compose::builders::PenPathBuilderType;
use rnote_compose::penpath::Element;
use rnote_compose::{Color, PenEvent};
use std::collections::HashSet;
use std::time::Instant;

fn draw_line(engine: &mut Engine, from: Vector2, to: Vector2) {
    engine.config.write().pens_config.brush_config.builder_type = PenPathBuilderType::Simple;
    let _ = engine.change_pen_style(PenStyle::Brush);
    let now = Instant::now();
    for i in 0..=10 {
        let element = Element::new(from.lerp(to, f64::from(i) / 10.0), 0.5);
        let event = if i < 10 {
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

#[test]
fn strokes_become_polylines_in_millimetres_on_their_layers() {
    let mut engine = Engine::default();
    let mm = 25.4 / engine.document.config.format.dpi();
    engine
        .config
        .write()
        .pens_config
        .set_all_stroke_colors(Color::new(0.0, 0.0, 1.0, 1.0));
    draw_line(
        &mut engine,
        Vector2::new(100.0, 100.0),
        Vector2::new(300.0, 100.0),
    );

    let _ = engine.layer_add();
    let active = engine.layers().active();
    let _ = engine.layer_rename(active, "Walls & doors");
    draw_line(
        &mut engine,
        Vector2::new(100.0, 200.0),
        Vector2::new(100.0, 400.0),
    );

    let polylines = engine.dxf_polylines();
    assert_eq!(polylines.len(), 2);
    let first = &polylines[0];
    assert!(!first.closed);
    assert_eq!(first.color, Some(Color::new(0.0, 0.0, 1.0, 1.0)));
    let (start, end) = (first.points[0], *first.points.last().unwrap());
    assert!((start[0] - 100.0 * mm).abs() < 1e-9 && (start[1] - 100.0 * mm).abs() < 1e-9);
    assert!((end[0] - 300.0 * mm).abs() < 1e-9 && (end[1] - 100.0 * mm).abs() < 1e-9);
    assert_eq!(polylines[1].layer, "Walls & doors");
    assert_ne!(polylines[0].layer, polylines[1].layer);

    let dxf = engine.export_doc_as_dxf();
    assert_eq!(dxf.matches("POLYLINE").count(), 2);
    assert!(dxf.contains("WALLS___DOORS"));
    assert!(dxf.ends_with("EOF\n"));
    // Blue is colour 5.
    assert!(dxf.contains(" 62\n5\n"));
}

#[test]
fn hidden_layers_are_left_out_and_the_export_goes_through_the_usual_way() {
    let mut engine = Engine::default();
    draw_line(
        &mut engine,
        Vector2::new(100.0, 100.0),
        Vector2::new(300.0, 100.0),
    );
    let first_layer = engine.layers().active();
    let _ = engine.layer_add();
    draw_line(
        &mut engine,
        Vector2::new(100.0, 200.0),
        Vector2::new(100.0, 400.0),
    );
    let _ = engine.layer_set_visible(first_layer, false);
    assert_eq!(engine.dxf_polylines().len(), 1);

    let prefs = DocExportPrefs {
        export_format: DocExportFormat::Dxf,
        ..Default::default()
    };
    let bytes = futures::executor::block_on(engine.export_doc("drawing".to_string(), Some(prefs)))
        .unwrap()
        .unwrap();
    let dxf = String::from_utf8(bytes).unwrap();
    assert_eq!(dxf.matches("POLYLINE").count(), 1);
    assert_eq!(DocExportFormat::Dxf.file_ext(), "dxf");

    // An empty drawing is still a file a CAD program opens.
    let empty = Engine::default().export_doc_as_dxf();
    assert!(empty.contains("ENTITIES") && empty.ends_with("EOF\n"));
}

/// Writes a DXF file to the path named by `RNOTE_DXF_SAMPLE`, to open it with other programs.
#[test]
#[ignore = "writes a file for a check with other programs"]
fn write_a_sample_file() {
    let Ok(file) = std::env::var("RNOTE_DXF_SAMPLE") else {
        return;
    };
    let mut engine = Engine::default();
    engine
        .config
        .write()
        .pens_config
        .set_all_stroke_colors(Color::new(0.9, 0.0, 0.0, 1.0));
    draw_line(
        &mut engine,
        Vector2::new(100.0, 100.0),
        Vector2::new(300.0, 100.0),
    );
    let _ = engine.layer_add();
    let active = engine.layers().active();
    let _ = engine.layer_rename(active, "Walls & doors");
    draw_line(
        &mut engine,
        Vector2::new(100.0, 200.0),
        Vector2::new(100.0, 400.0),
    );
    std::fs::write(file, engine.export_doc_as_dxf()).unwrap();
}
