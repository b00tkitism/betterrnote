//! User layers.

use crate::Engine;
use crate::engine::EngineSnapshot;
use crate::pens::PenStyle;
use crate::store::{LayerId, StrokeKey};
use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use rnote_compose::PenEvent;
use rnote_compose::penpath::Element;
use std::collections::HashSet;
use std::time::Instant;

fn engine() -> Engine {
    let mut engine = Engine::default();
    let _ = engine.change_pen_style(PenStyle::Brush);
    engine
}

/// Draws a horizontal line at `y` and returns its key.
fn draw(engine: &mut Engine, y: f64) -> StrokeKey {
    let _ = engine.change_pen_style(PenStyle::Brush);
    let before: HashSet<StrokeKey> = engine.store.keys_unordered().into_iter().collect();
    let now = Instant::now();
    let n = 20;
    for i in 0..=n {
        let element = Element::new(Vector2::new(100.0 + 10.0 * i as f64, y), 0.5);
        let event = if i < n {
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

fn layer_ids(engine: &Engine) -> Vec<LayerId> {
    engine.layers().iter().map(|l| l.id()).collect()
}

fn rendered(engine: &Engine) -> Vec<StrokeKey> {
    engine.store.stroke_keys_as_rendered()
}

fn save_and_load(engine: &Engine) -> Engine {
    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.load_snapshot(snapshot);
    loaded
}

#[test]
fn a_new_document_has_one_layer() {
    let engine = engine();
    assert_eq!(engine.layers().len(), 1);
    let layer = engine.layers().active_layer();
    assert_eq!(layer.name, "Layer 1");
    assert!(layer.visible && !layer.locked);
    assert_eq!(layer.opacity(), 1.0);
}

#[test]
fn strokes_go_to_the_active_layer() {
    let mut engine = engine();
    let first = engine.layers().active();
    let a = draw(&mut engine, 100.0);
    let _ = engine.layer_add();
    let second = engine.layers().active();
    assert_ne!(first, second);
    let b = draw(&mut engine, 120.0);
    let _ = engine.layer_set_active(first);
    let c = draw(&mut engine, 140.0);

    assert_eq!(engine.store.user_layer_of(a), Some(first));
    assert_eq!(engine.store.user_layer_of(b), Some(second));
    assert_eq!(engine.store.user_layer_of(c), Some(first));
    // The upper layer is drawn above the lower one, regardless of the drawing order.
    assert_eq!(rendered(&engine), vec![a, c, b]);
}

#[test]
fn reordering_layers_changes_the_stacking() {
    let mut engine = engine();
    let first = engine.layers().active();
    let a = draw(&mut engine, 100.0);
    let _ = engine.layer_add();
    let second = engine.layers().active();
    let b = draw(&mut engine, 120.0);
    assert_eq!(rendered(&engine), vec![a, b]);

    let _ = engine.layer_move(second, 0);
    assert_eq!(layer_ids(&engine), vec![second, first]);
    assert_eq!(rendered(&engine), vec![b, a]);

    // Out of range positions are clamped to the top.
    let _ = engine.layer_move(second, 99);
    assert_eq!(layer_ids(&engine), vec![first, second]);
}

#[test]
fn hidden_layers_are_not_drawn_selected_or_erased() {
    let mut engine = engine();
    let first = engine.layers().active();
    let a = draw(&mut engine, 100.0);
    let _ = engine.layer_add();
    let b = draw(&mut engine, 100.5);

    let _ = engine.layer_set_visible(first, false);
    assert_eq!(rendered(&engine), vec![b]);

    let _ = engine.select_all_strokes();
    assert_eq!(engine.store.selection_keys_as_rendered(), vec![b]);
    let _ = engine.deselect_all_strokes();

    // An eraser over both strokes only removes the visible one.
    let eraser = Aabb::new(Vector2::new(150.0, 90.0), Vector2::new(160.0, 110.0));
    let viewport = Aabb::new(Vector2::splat(-1e4), Vector2::splat(1e4));
    let _ = engine.store.trash_colliding_strokes(eraser, viewport);
    assert_eq!(engine.store.trashed(a), Some(false));
    assert_eq!(engine.store.trashed(b), Some(true));

    let _ = engine.layer_set_visible(first, true);
    assert_eq!(rendered(&engine), vec![a]);
}

#[test]
fn locked_layers_are_drawn_but_not_selected_or_erased() {
    let mut engine = engine();
    let first = engine.layers().active();
    let a = draw(&mut engine, 100.0);
    let _ = engine.select_all_strokes();
    assert_eq!(engine.store.selection_keys_as_rendered(), vec![a]);

    // Locking drops the selection of the layer.
    let _ = engine.layer_set_locked(first, true);
    assert!(engine.store.selection_keys_as_rendered().is_empty());
    assert_eq!(rendered(&engine), vec![a]);
    let _ = engine.select_all_strokes();
    assert!(engine.store.selection_keys_as_rendered().is_empty());

    let eraser = Aabb::new(Vector2::new(150.0, 90.0), Vector2::new(160.0, 110.0));
    let viewport = Aabb::new(Vector2::splat(-1e4), Vector2::splat(1e4));
    let _ = engine.store.trash_colliding_strokes(eraser, viewport);
    let (split, _) = engine.store.split_colliding_strokes(eraser, viewport);
    assert!(split.is_empty());
    assert_eq!(engine.store.trashed(a), Some(false));
    assert_eq!(rendered(&engine), vec![a]);
}

#[test]
fn drawing_never_lands_on_a_locked_or_hidden_layer() {
    let mut engine = engine();
    let first = engine.layers().active();
    let _ = engine.layer_add();
    let second = engine.layers().active();

    // The active layer is locked: the stroke goes to the topmost layer that accepts strokes.
    let _ = engine.layer_set_locked(second, true);
    let a = draw(&mut engine, 100.0);
    assert_eq!(engine.store.user_layer_of(a), Some(first));

    // No layer accepts strokes: a new one is added.
    let _ = engine.layer_set_visible(first, false);
    let b = draw(&mut engine, 120.0);
    let new_layer = engine.store.user_layer_of(b).unwrap();
    assert!(new_layer != first && new_layer != second);
    assert_eq!(engine.layers().len(), 3);
    assert_eq!(rendered(&engine), vec![b]);
}

#[test]
fn removing_a_layer_removes_its_strokes() {
    let mut engine = engine();
    let first = engine.layers().active();
    let a = draw(&mut engine, 100.0);
    let _ = engine.layer_add();
    let second = engine.layers().active();
    let _b = draw(&mut engine, 120.0);

    let _ = engine.layer_remove(second);
    assert_eq!(layer_ids(&engine), vec![first]);
    assert_eq!(engine.layers().active(), first);
    assert_eq!(rendered(&engine), vec![a]);

    // The last layer stays.
    let _ = engine.layer_remove(first);
    assert_eq!(layer_ids(&engine), vec![first]);
    assert_eq!(rendered(&engine), vec![a]);
}

#[test]
fn merging_down_keeps_the_stacking() {
    let mut engine = engine();
    let first = engine.layers().active();
    let a = draw(&mut engine, 100.0);
    let _ = engine.layer_add();
    let second = engine.layers().active();
    let b = draw(&mut engine, 120.0);
    let _ = engine.layer_set_active(first);
    let c = draw(&mut engine, 140.0);
    assert_eq!(rendered(&engine), vec![a, c, b]);

    let _ = engine.layer_merge_down(second);
    assert_eq!(layer_ids(&engine), vec![first]);
    assert_eq!(rendered(&engine), vec![a, c, b]);
    assert!(
        rendered(&engine)
            .iter()
            .all(|&k| engine.store.user_layer_of(k) == Some(first))
    );

    // The bottom layer has nothing below it to merge into.
    let _ = engine.layer_merge_down(first);
    assert_eq!(layer_ids(&engine), vec![first]);
}

#[test]
fn duplicating_a_layer_copies_its_strokes() {
    let mut engine = engine();
    let first = engine.layers().active();
    let _ = draw(&mut engine, 100.0);
    let _ = draw(&mut engine, 120.0);
    let _ = engine.layer_set_opacity(first, 0.5, false);

    let _ = engine.layer_duplicate(first);
    assert_eq!(engine.layers().len(), 2);
    let copy = engine.layers().active();
    assert_ne!(copy, first);
    let copy_layer = engine.layers().get(copy).unwrap();
    assert_eq!(copy_layer.name, "Layer 1 copy");
    assert_eq!(copy_layer.opacity(), 0.5);
    assert_eq!(engine.store.keys_on_layer(first).len(), 2);
    assert_eq!(engine.store.keys_on_layer(copy).len(), 2);
    assert_eq!(layer_ids(&engine), vec![first, copy]);
}

#[test]
fn selection_can_be_moved_to_another_layer() {
    let mut engine = engine();
    let first = engine.layers().active();
    let a = draw(&mut engine, 100.0);
    let b = draw(&mut engine, 120.0);
    let _ = engine.layer_add();
    let second = engine.layers().active();
    let c = draw(&mut engine, 140.0);

    engine.store.set_selected_keys(&[a], true);
    let _ = engine.layer_move_selection_to(second);
    assert_eq!(engine.store.user_layer_of(a), Some(second));
    assert_eq!(engine.store.user_layer_of(b), Some(first));
    // The moved stroke sits on top of the content of its new layer and stays selected.
    assert_eq!(rendered(&engine), vec![b, c, a]);
    assert_eq!(engine.store.selection_keys_as_rendered(), vec![a]);

    let _ = engine.layer_select_contents(second);
    assert_eq!(engine.store.selection_keys_as_rendered(), vec![c, a]);
}

#[test]
fn layer_changes_are_undoable() {
    let mut engine = engine();
    let first = engine.layers().active();
    let a = draw(&mut engine, 100.0);

    let _ = engine.layer_add();
    let second = engine.layers().active();
    let _ = engine.layer_rename(second, "  Sketch ");
    let _ = engine.layer_set_opacity(second, 0.25, false);
    let _b = draw(&mut engine, 120.0);
    let _ = engine.layer_remove(second);
    assert_eq!(layer_ids(&engine), vec![first]);

    // Undo the removal: the layer is back with its name, opacity and stroke.
    let _ = engine.undo(Instant::now());
    assert_eq!(layer_ids(&engine), vec![first, second]);
    let layer = engine.layers().get(second).unwrap();
    assert_eq!(layer.name, "Sketch");
    assert_eq!(layer.opacity(), 0.25);
    assert_eq!(rendered(&engine).len(), 2);

    // Undo the stroke, the opacity, the rename and the added layer.
    for _ in 0..4 {
        let _ = engine.undo(Instant::now());
    }
    assert_eq!(layer_ids(&engine), vec![first]);
    assert_eq!(rendered(&engine), vec![a]);

    let _ = engine.redo(Instant::now());
    assert_eq!(layer_ids(&engine), vec![first, second]);
}

#[test]
fn opacity_is_clamped_and_slider_drags_are_one_undo_step() {
    let mut engine = engine();
    let first = engine.layers().active();
    let _ = draw(&mut engine, 100.0);

    let _ = engine.layer_set_opacity(first, 0.8, false);
    for opacity in [0.6, 0.4, 0.2] {
        let _ = engine.layer_set_opacity(first, opacity, true);
    }
    assert_eq!(engine.layers().get(first).unwrap().opacity(), 0.2);
    let _ = engine.undo(Instant::now());
    assert_eq!(engine.layers().get(first).unwrap().opacity(), 1.0);

    let _ = engine.layer_set_opacity(first, 7.0, false);
    assert_eq!(engine.layers().get(first).unwrap().opacity(), 1.0);
    let _ = engine.layer_set_opacity(first, -1.0, false);
    assert_eq!(engine.layers().get(first).unwrap().opacity(), 0.0);
    let _ = engine.layer_set_opacity(first, f64::NAN, false);
    assert_eq!(engine.layers().get(first).unwrap().opacity(), 0.0);
}

#[test]
fn layers_are_saved_with_the_document() {
    let mut engine = engine();
    let first = engine.layers().active();
    let _ = draw(&mut engine, 100.0);
    let _ = engine.layer_add();
    let second = engine.layers().active();
    let _ = draw(&mut engine, 120.0);
    let _ = draw(&mut engine, 140.0);
    let _ = engine.layer_rename(second, "Ink");
    let _ = engine.layer_set_opacity(second, 0.5, false);
    let _ = engine.layer_set_locked(second, true);
    let _ = engine.layer_set_visible(first, false);
    let _ = engine.layer_move(second, 0);

    let loaded = save_and_load(&engine);
    assert_eq!(loaded.layers(), engine.layers());
    assert_eq!(layer_ids(&loaded), vec![second, first]);
    assert_eq!(loaded.layers().active(), second);
    assert_eq!(loaded.store.keys_on_layer(first).len(), 1);
    assert_eq!(loaded.store.keys_on_layer(second).len(), 2);
    // The hidden layer is still hidden after loading.
    assert_eq!(rendered(&loaded).len(), 2);
}

/// Documents from before layers existed have their strokes on user layer 0.
#[test]
fn older_documents_get_a_single_layer() {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../misc/file-tests/v0-15-0-test.rnote");
    let bytes = std::fs::read(path).unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut engine = Engine::default();
    let _ = engine.load_snapshot(snapshot);

    assert_eq!(engine.layers().len(), 1);
    let only = engine.layers().active();
    assert!(!engine.store.keys_on_layer(only).is_empty());
    // Every stroke on a user layer is on a layer that exists.
    for key in rendered(&engine) {
        if let Some(id) = engine.store.user_layer_of(key) {
            assert!(engine.layers().get(id).is_some());
        }
    }
}
