//! The artboard: a frame on the canvas that the drawing is exported in.

use crate::Engine;
use crate::document::artboard::{ARTBOARD_PRESETS, Artboard};
use crate::engine::EngineSnapshot;
use crate::engine::export::{DocExportFormat, DocExportPrefs};
use crate::strokes::{BrushStroke, Stroke};
use p2d::math::Vector2;
use rnote_compose::penpath::{Element, Segment};
use rnote_compose::style::smooth::SmoothOptions;
use rnote_compose::{PenPath, Style};

fn add_line(engine: &mut Engine, from: Vector2, to: Vector2) {
    let path = PenPath::new_w_segments(
        Element::new(from, 0.5),
        [Segment::LineTo {
            end: Element::new(to, 0.5),
        }],
    );
    let stroke = Stroke::BrushStroke(BrushStroke::from_penpath(
        path,
        Style::Smooth(SmoothOptions::default()),
    ));
    let _ = engine.store.insert_stroke(stroke, None);
}

#[test]
fn an_artboard_is_put_in_the_view_and_keeps_its_centre() {
    let mut engine = Engine::default();
    assert_eq!(engine.artboard(), None);
    let view_center = engine.camera.viewport().center();

    let flags = engine.set_artboard_to_preset(0);
    assert!(flags.redraw && flags.store_modified);
    let artboard = engine.artboard().unwrap();
    assert_eq!((artboard.width, artboard.height), (1024.0, 768.0));
    assert!((artboard.center() - view_center).length() < 1e-9);

    // Another preset keeps the orientation: A4 is portrait, the artboard is landscape.
    let _ = engine.set_artboard_to_preset(1);
    let a4 = engine.artboard().unwrap();
    assert!(a4.is_landscape());
    assert!((a4.width - ARTBOARD_PRESETS[1].height).abs() < 1e-9);
    assert!((a4.center() - view_center).length() < 1e-9);

    let _ = engine.flip_artboard();
    assert!(!engine.artboard().unwrap().is_landscape());

    let _ = engine.move_artboard_to(Vector2::new(5000.0, -300.0));
    assert_eq!(
        engine.artboard().unwrap().center(),
        Vector2::new(5000.0, -300.0)
    );

    let _ = engine.set_artboard_size(10.0, 20.0);
    let small = engine.artboard().unwrap();
    assert_eq!((small.width, small.height), (10.0, 20.0));
    assert_eq!(small.center(), Vector2::new(5000.0, -300.0));

    // Setting what is there already changes nothing.
    assert!(!engine.set_artboard_size(10.0, 20.0).redraw);
    // Unknown presets are ignored.
    assert!(!engine.set_artboard_to_preset(ARTBOARD_PRESETS.len()).redraw);

    let flags = engine.remove_artboard();
    assert!(flags.redraw);
    assert_eq!(engine.artboard(), None);
}

#[test]
fn the_artboard_can_be_what_is_in_view() {
    let mut engine = Engine::default();
    let _ = engine.set_artboard_to_screen();
    let artboard = engine.artboard().unwrap();
    let viewport = engine.camera.viewport();
    assert!((artboard.bounds().mins - viewport.mins).length() < 1e-6);
    assert!((artboard.bounds().maxs - viewport.maxs).length() < 1e-6);
}

#[test]
fn exports_are_cut_to_the_artboard() {
    let mut engine = Engine::default();
    add_line(
        &mut engine,
        Vector2::new(10.0, 10.0),
        Vector2::new(90.0, 90.0),
    );
    add_line(
        &mut engine,
        Vector2::new(2000.0, 2000.0),
        Vector2::new(2100.0, 2100.0),
    );
    // Without an artboard everything is exported.
    let _ = engine.doc_resize_to_fit_content();
    let all = engine.extract_document_content();
    assert!(all.bounds().unwrap().maxs.x >= 2100.0);

    engine.document.artboard = Some(Artboard::centered(Vector2::new(50.0, 50.0), 200.0, 100.0));
    let content = engine.extract_document_content();
    assert_eq!(content.bounds(), Some(engine.artboard().unwrap().bounds()));
    let pages = engine.extract_pages_content(rnote_compose::SplitOrder::default());
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].bounds(), Some(engine.artboard().unwrap().bounds()));

    // A pdf has one page of the size of the artboard.
    let prefs = DocExportPrefs {
        export_format: DocExportFormat::Pdf,
        ..Default::default()
    };
    let bytes = futures::executor::block_on(engine.export_doc("test".into(), Some(prefs)))
        .unwrap()
        .unwrap();
    assert!(bytes.starts_with(b"%PDF"));
    // The page size is checked with a pdf reader, see `write_artboard_pdf_sample`.

    // An svg has the size of the artboard.
    let prefs = DocExportPrefs {
        export_format: DocExportFormat::Svg,
        ..Default::default()
    };
    let bytes = futures::executor::block_on(engine.export_doc("test".into(), Some(prefs)))
        .unwrap()
        .unwrap();
    let svg = String::from_utf8_lossy(&bytes);
    assert!(
        svg.contains("width=\"200") && svg.contains("height=\"100"),
        "svg size"
    );
}

#[test]
fn the_artboard_is_saved_with_the_drawing() {
    let mut engine = Engine::default();
    engine.document.artboard = Some(Artboard::centered(Vector2::new(10.0, 20.0), 300.0, 400.0));
    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.load_snapshot(snapshot);
    assert_eq!(loaded.artboard(), engine.artboard());

    // Drawings without one stay without one.
    let engine = Engine::default();
    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.load_snapshot(snapshot);
    assert_eq!(loaded.artboard(), None);
}

/// Writes a pdf of a drawing with an artboard of 200 × 100 units, to check its pages with a pdf reader:
/// `RNOTE_ARTBOARD_PDF=path cargo test -p rnote-engine write_artboard_pdf_sample -- --ignored`.
#[test]
#[ignore]
fn write_artboard_pdf_sample() {
    let Ok(path) = std::env::var("RNOTE_ARTBOARD_PDF") else {
        return;
    };
    let mut engine = Engine::default();
    add_line(
        &mut engine,
        Vector2::new(10.0, 10.0),
        Vector2::new(90.0, 90.0),
    );
    add_line(
        &mut engine,
        Vector2::new(2000.0, 2000.0),
        Vector2::new(2100.0, 2100.0),
    );
    engine.document.artboard = Some(Artboard::centered(Vector2::new(50.0, 50.0), 200.0, 100.0));
    let prefs = DocExportPrefs {
        export_format: DocExportFormat::Pdf,
        ..Default::default()
    };
    let bytes = futures::executor::block_on(engine.export_doc("test".into(), Some(prefs)))
        .unwrap()
        .unwrap();
    std::fs::write(path, bytes).unwrap();
}
