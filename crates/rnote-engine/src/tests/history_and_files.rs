//! Undo/redo and file format robustness tests (T-008).

use crate::Engine;
use crate::engine::EngineSnapshot;
use crate::pens::PenStyle;
use p2d::math::Vector2;
use rnote_compose::PenEvent;
use rnote_compose::penpath::Element;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Instant;

fn draw_line(engine: &mut Engine, y: f64) {
    let now = Instant::now();
    for i in 0..30 {
        let _ = engine.handle_pen_event(
            PenEvent::Down {
                element: Element::new(Vector2::new(50.0 + i as f64 * 5.0, y), 0.5),
                modifier_keys: HashSet::new(),
            },
            None,
            now,
        );
    }
    let _ = engine.handle_pen_event(
        PenEvent::Up {
            element: Element::new(Vector2::new(200.0, y), 0.5),
            modifier_keys: HashSet::new(),
        },
        None,
        now,
    );
}

fn brush_engine() -> Engine {
    let mut engine = Engine::default();
    let _ = engine.change_pen_style(PenStyle::Brush);
    engine
}

/// The number of strokes that are not trashed.
fn n_strokes(engine: &Engine) -> usize {
    engine.store.stroke_keys_as_rendered().len()
}

/// The bounds of all visible strokes, as a comparable fingerprint of the document content.
fn content_fingerprint(engine: &Engine) -> Vec<[i64; 4]> {
    let mut bounds: Vec<[i64; 4]> = engine
        .store
        .strokes_bounds(&engine.store.stroke_keys_as_rendered())
        .into_iter()
        .map(|b| [b.mins.x, b.mins.y, b.maxs.x, b.maxs.y].map(|v| (v * 1000.0).round() as i64))
        .collect();
    bounds.sort();
    bounds
}

fn save(engine: &Engine) -> Vec<u8> {
    futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap()
}

fn load(bytes: Vec<u8>) -> anyhow::Result<Engine> {
    let snapshot = futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes))?;
    let mut engine = Engine::default();
    let _ = engine.load_snapshot(snapshot);
    Ok(engine)
}

#[test]
fn undo_redo_restores_each_step() {
    let mut engine = brush_engine();
    let mut fingerprints = vec![content_fingerprint(&engine)];
    for i in 0..5 {
        draw_line(&mut engine, 100.0 + i as f64 * 20.0);
        fingerprints.push(content_fingerprint(&engine));
        assert_eq!(n_strokes(&engine), i + 1);
    }

    for i in (0..5).rev() {
        assert!(engine.can_undo());
        let _ = engine.undo(Instant::now());
        assert_eq!(
            content_fingerprint(&engine),
            fingerprints[i],
            "undo to step {i}"
        );
    }
    assert_eq!(n_strokes(&engine), 0);

    for (i, fingerprint) in fingerprints.iter().enumerate().skip(1) {
        assert!(engine.can_redo());
        let _ = engine.redo(Instant::now());
        assert_eq!(
            &content_fingerprint(&engine),
            fingerprint,
            "redo to step {i}"
        );
    }
    assert!(!engine.can_redo());
}

#[test]
fn new_action_after_undo_discards_redo() {
    let mut engine = brush_engine();
    draw_line(&mut engine, 100.0);
    draw_line(&mut engine, 120.0);
    let _ = engine.undo(Instant::now());
    assert!(engine.can_redo());

    draw_line(&mut engine, 300.0);
    assert!(!engine.can_redo());
    assert_eq!(n_strokes(&engine), 2);
}

#[test]
fn trashing_a_selection_is_undoable() {
    let mut engine = brush_engine();
    draw_line(&mut engine, 100.0);
    draw_line(&mut engine, 120.0);
    let before = content_fingerprint(&engine);

    let _ = engine.select_all_strokes();
    let _ = engine.trash_selection();
    assert_eq!(n_strokes(&engine), 0);

    let _ = engine.undo(Instant::now());
    assert_eq!(content_fingerprint(&engine), before);
}

#[test]
fn file_round_trip_preserves_content() {
    let mut engine = brush_engine();
    for i in 0..10 {
        draw_line(&mut engine, 100.0 + i as f64 * 15.0);
    }
    let loaded = load(save(&engine)).unwrap();
    assert_eq!(content_fingerprint(&loaded), content_fingerprint(&engine));

    // Saving the loaded document again gives the same content once more.
    let reloaded = load(save(&loaded)).unwrap();
    assert_eq!(content_fingerprint(&reloaded), content_fingerprint(&engine));
}

#[test]
fn corrupt_files_are_rejected_without_panicking() {
    let mut engine = brush_engine();
    draw_line(&mut engine, 100.0);
    let bytes = save(&engine);

    assert!(load(vec![]).is_err(), "empty file");
    assert!(load(b"not an rnote file".to_vec()).is_err(), "garbage");
    assert!(
        load(bytes[..bytes.len() / 2].to_vec()).is_err(),
        "truncated"
    );
    for cut in [1, 10, bytes.len() - 1] {
        // Must not panic. Whether it is an error depends on where the cut falls.
        let _ = load(bytes[..cut].to_vec());
    }
    let mut flipped = bytes.clone();
    let mid = flipped.len() / 2;
    flipped[mid] ^= 0xff;
    let _ = load(flipped);
}

/// Files written by older versions, shipped by upstream in `misc/file-tests`.
#[test]
fn files_from_older_versions_load_and_resave() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../misc/file-tests");
    let mut n_files = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rnote") {
            continue;
        }
        n_files += 1;
        let bytes = std::fs::read(&path).unwrap();
        let engine = load(bytes).unwrap_or_else(|e| panic!("loading {path:?} failed: {e:?}"));
        assert!(n_strokes(&engine) > 0, "{path:?} has no strokes");
        // Old documents have no view rotation.
        assert_eq!(engine.camera.rotation(), 0.0, "{path:?}");

        // Migrated documents can be written in the current format and read back.
        // The format rounds numbers to three decimals when saving, so the first save of a full-precision document
        // moves content slightly (most for images, whose scale factor gets rounded). After that it is stable.
        let resaved = load(save(&engine)).unwrap();
        let (before, after) = (content_fingerprint(&engine), content_fingerprint(&resaved));
        assert_eq!(before.len(), after.len(), "{path:?}");
        const TOLERANCE: i64 = 200; // 0.2 document units, in thousandths
        for (b, a) in before.iter().zip(after.iter()) {
            assert!(
                b.iter()
                    .zip(a.iter())
                    .all(|(x, y)| (x - y).abs() <= TOLERANCE),
                "{path:?}: {b:?} vs {a:?}"
            );
        }
        let resaved_again = load(save(&resaved)).unwrap();
        assert_eq!(
            content_fingerprint(&resaved_again),
            after,
            "{path:?}: a second save must not change anything"
        );
    }
    assert!(
        n_files >= 6,
        "expected the upstream test files, found {n_files}"
    );
}

fn only_brushstroke(engine: &Engine) -> &crate::strokes::BrushStroke {
    let keys = engine.store.stroke_keys_as_rendered();
    assert_eq!(keys.len(), 1);
    match engine.store.get_stroke_ref(keys[0]) {
        Some(crate::strokes::Stroke::BrushStroke(b)) => b,
        other => panic!("expected a brush stroke, got {other:?}"),
    }
}

/// Tilt comes with the input elements, the time is recorded by the brush. Both are saved with the stroke.
#[test]
fn tilt_and_time_are_recorded_and_saved() {
    use rnote_compose::builders::PenPathBuilderType;
    use std::time::Duration;

    for builder in [PenPathBuilderType::Simple, PenPathBuilderType::Smoothed] {
        let mut engine = brush_engine();
        engine.config.write().pens_config.brush_config.builder_type = builder;
        let start = Instant::now();
        let n = 40;
        for i in 0..n {
            let element = Element::new(Vector2::new(50.0 + i as f64 * 5.0, 100.0), 0.5)
                .with_tilt(Some(Vector2::new(0.3, -0.2)));
            let now = start + Duration::from_millis(i * 8);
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

        let check = |engine: &Engine, what: &str| {
            let stroke = only_brushstroke(engine);
            let elements: Vec<Element> = match stroke.raw_input() {
                Some(raw) => raw.elements.clone(),
                None => std::iter::once(stroke.path.start)
                    .chain(stroke.path.segments.iter().map(|s| s.end()))
                    .collect(),
            };
            assert!(elements.len() > 10, "{builder:?} {what}");
            assert_eq!(
                elements[0].time(),
                Some(Duration::ZERO),
                "{builder:?} {what}"
            );
            let mut previous = Duration::ZERO;
            for e in &elements {
                assert_eq!(
                    e.tilt(),
                    Some(Vector2::new(0.3, -0.2)),
                    "{builder:?} {what}"
                );
                let t = e
                    .time()
                    .unwrap_or_else(|| panic!("{builder:?} {what}: no time"));
                assert!(t >= previous, "{builder:?} {what}: time goes backwards");
                previous = t;
            }
            assert!(
                previous >= Duration::from_millis(200),
                "{builder:?} {what}: {previous:?}"
            );
            // The rendered path of a smoothed stroke keeps the sample data too.
            assert!(stroke.path.start.time().is_some(), "{builder:?} {what}");
            assert!(
                stroke
                    .path
                    .segments
                    .iter()
                    .all(|s| s.end().tilt().is_some()),
                "{builder:?} {what}"
            );
        };
        check(&engine, "after drawing");
        check(&load(save(&engine)).unwrap(), "after save and load");
    }
}
