//! Grouping, inverting the selection, aligning and distributing.

use crate::Engine;
use crate::engine::{Alignment, EngineSnapshot};
use crate::pens::PenStyle;
use crate::store::StrokeKey;
use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use rnote_compose::PenEvent;
use rnote_compose::penpath::Element;
use std::collections::HashSet;
use std::time::Instant;

/// Draws a horizontal line of the given length starting at `pos`.
fn draw_line(engine: &mut Engine, pos: Vector2, len: f64) -> StrokeKey {
    let _ = engine.change_pen_style(PenStyle::Brush);
    let before: HashSet<StrokeKey> = engine.store.keys_unordered().into_iter().collect();
    let now = Instant::now();
    let n = 10;
    for i in 0..=n {
        let element = Element::new(pos + Vector2::new(len * i as f64 / n as f64, 0.0), 0.5);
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

fn select(engine: &mut Engine, keys: &[StrokeKey]) {
    let all = engine.store.stroke_keys_as_rendered();
    engine.store.set_selected_keys(&all, false);
    engine.store.set_selected_keys(keys, true);
}

fn selected(engine: &Engine) -> HashSet<StrokeKey> {
    engine
        .store
        .selection_keys_as_rendered()
        .into_iter()
        .collect()
}

fn bounds(engine: &Engine, key: StrokeKey) -> Aabb {
    engine.store.bounds_for_strokes(&[key]).unwrap()
}

fn three_lines(engine: &mut Engine) -> [StrokeKey; 3] {
    [
        draw_line(engine, Vector2::new(100.0, 100.0), 50.0),
        draw_line(engine, Vector2::new(200.0, 300.0), 100.0),
        draw_line(engine, Vector2::new(700.0, 200.0), 30.0),
    ]
}

#[test]
fn selecting_one_stroke_of_a_group_selects_the_group() {
    let mut engine = Engine::default();
    let [a, b, c] = three_lines(&mut engine);
    select(&mut engine, &[a, b]);
    assert!(!engine.selection_has_group());
    let flags = engine.group_selection();
    assert!(flags.store_modified);
    assert!(engine.selection_has_group());

    select(&mut engine, &[b]);
    assert_eq!(selected(&engine), HashSet::from([a, b]));
    select(&mut engine, &[c]);
    assert_eq!(selected(&engine), HashSet::from([c]));
    // Deselecting does not spread to the group.
    select(&mut engine, &[a]);
    engine.store.set_selected(a, false);
    assert_eq!(selected(&engine), HashSet::from([b]));
}

#[test]
fn ungrouping_and_undo() {
    let mut engine = Engine::default();
    let [a, b, _] = three_lines(&mut engine);
    select(&mut engine, &[a, b]);
    let _ = engine.group_selection();
    // Grouping the same group again changes nothing.
    assert!(!engine.group_selection().store_modified);

    let _ = engine.ungroup_selection();
    select(&mut engine, &[a]);
    assert_eq!(selected(&engine), HashSet::from([a]));
    assert!(!engine.ungroup_selection().store_modified);

    // Undo brings the group back.
    let _ = engine.undo(Instant::now());
    select(&mut engine, &[a]);
    assert_eq!(selected(&engine), HashSet::from([a, b]));
}

#[test]
fn a_group_needs_two_strokes_and_absorbs_older_groups() {
    let mut engine = Engine::default();
    let [a, b, c] = three_lines(&mut engine);
    select(&mut engine, &[a]);
    assert!(!engine.group_selection().store_modified);

    select(&mut engine, &[a, b]);
    let _ = engine.group_selection();
    // Selecting c and one of the group selects all three, grouping makes them one group.
    select(&mut engine, &[b, c]);
    assert_eq!(selected(&engine).len(), 3);
    assert!(engine.group_selection().store_modified);
    select(&mut engine, &[c]);
    assert_eq!(selected(&engine), HashSet::from([a, b, c]));
}

#[test]
fn groups_are_saved_and_duplicates_form_their_own_group() {
    let mut engine = Engine::default();
    let [a, b, c] = three_lines(&mut engine);
    select(&mut engine, &[a, b]);
    let _ = engine.group_selection();

    let _ = engine.duplicate_selection();
    let duplicates = selected(&engine);
    assert_eq!(duplicates.len(), 2);
    assert!(!duplicates.contains(&a) && !duplicates.contains(&b));
    // The duplicates are a group, separate from the original one.
    let one = *duplicates.iter().next().unwrap();
    select(&mut engine, &[one]);
    assert_eq!(selected(&engine), duplicates);
    select(&mut engine, &[a]);
    assert_eq!(selected(&engine), HashSet::from([a, b]));

    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.load_snapshot(snapshot);
    let keys = loaded.store.stroke_keys_as_rendered();
    assert_eq!(keys.len(), 5);
    // The first drawn stroke is still grouped with the second one, the third one is alone.
    select(&mut loaded, &[keys[0]]);
    assert_eq!(selected(&loaded).len(), 2);
    let _ = c;
    select(&mut loaded, &[keys[2]]);
    assert_eq!(selected(&loaded).len(), 1);
}

#[test]
fn inverting_the_selection() {
    let mut engine = Engine::default();
    let [a, b, c] = three_lines(&mut engine);
    select(&mut engine, &[a]);
    let _ = engine.invert_selection();
    assert_eq!(selected(&engine), HashSet::from([b, c]));
    let _ = engine.invert_selection();
    assert_eq!(selected(&engine), HashSet::from([a]));
    // With nothing selected, everything gets selected.
    select(&mut engine, &[]);
    let _ = engine.invert_selection();
    assert_eq!(selected(&engine).len(), 3);
}

#[test]
fn aligning_moves_strokes_to_an_edge_or_the_centre_of_the_selection() {
    let mut engine = Engine::default();
    let [a, b, c] = three_lines(&mut engine);
    let all = engine.store.bounds_for_strokes(&[a, b, c]).unwrap();

    select(&mut engine, &[a, b, c]);
    let _ = engine.align_selection(Alignment::Left);
    for key in [a, b, c] {
        assert!((bounds(&engine, key).mins.x - all.mins.x).abs() < 1e-9);
    }
    // Undo also brings back the selection of before, which was empty.
    let _ = engine.undo(Instant::now());
    select(&mut engine, &[a, b, c]);
    let _ = engine.align_selection(Alignment::Bottom);
    for key in [a, b, c] {
        assert!((bounds(&engine, key).maxs.y - all.maxs.y).abs() < 1e-9);
    }
    let _ = engine.undo(Instant::now());
    select(&mut engine, &[a, b, c]);
    let _ = engine.align_selection(Alignment::HorizontalCenter);
    for key in [a, b, c] {
        assert!((bounds(&engine, key).center().x - all.center().x).abs() < 1e-9);
        // The other axis is not touched.
    }
    assert!((bounds(&engine, a).center().y - 100.0).abs() < 1e-9);

    // A single stroke has nothing to align with.
    select(&mut engine, &[a]);
    assert!(!engine.align_selection(Alignment::Right).store_modified);
}

#[test]
fn a_group_is_aligned_as_a_whole() {
    let mut engine = Engine::default();
    let [a, b, c] = three_lines(&mut engine);
    select(&mut engine, &[a, b]);
    let _ = engine.group_selection();
    let offset_in_group = bounds(&engine, b).mins - bounds(&engine, a).mins;

    select(&mut engine, &[a, c]);
    let all = engine.store.selection_bounds().unwrap();
    let _ = engine.align_selection(Alignment::Right);
    // The strokes of the group keep their positions relative to each other.
    let now = bounds(&engine, b).mins - bounds(&engine, a).mins;
    assert!((now - offset_in_group).length() < 1e-9);
    assert!((bounds(&engine, b).maxs.x - all.maxs.x).abs() < 1e-9);
    assert!((bounds(&engine, c).maxs.x - all.maxs.x).abs() < 1e-9);
}

#[test]
fn distributing_makes_the_gaps_equal() {
    let mut engine = Engine::default();
    let [a, b, c] = three_lines(&mut engine);
    let (first, last) = (bounds(&engine, a), bounds(&engine, c));
    select(&mut engine, &[a, b, c]);
    let _ = engine.distribute_selection(true);

    // The outer strokes stay, the middle one is moved so that both gaps are equal.
    assert!((bounds(&engine, a).mins - first.mins).length() < 1e-9);
    assert!((bounds(&engine, c).mins - last.mins).length() < 1e-9);
    let gap_left = bounds(&engine, b).mins.x - bounds(&engine, a).maxs.x;
    let gap_right = bounds(&engine, c).mins.x - bounds(&engine, b).maxs.x;
    assert!(
        (gap_left - gap_right).abs() < 1e-9,
        "{gap_left} {gap_right}"
    );
    // Its height is unchanged.
    assert!((bounds(&engine, b).center().y - 300.0).abs() < 1e-9);

    // Vertically: the order is a (100), c (200), b (300), which is already evenly spaced.
    assert!(!engine.distribute_selection(false).store_modified);
    // Two strokes can not be distributed.
    select(&mut engine, &[a, b]);
    assert!(!engine.distribute_selection(true).store_modified);
}

#[test]
fn shift_click_adds_to_and_removes_from_the_selection() {
    use rnote_compose::penevent::ModifierKey;

    let mut engine = Engine::default();
    let [a, b, c] = three_lines(&mut engine);
    let click = |engine: &mut Engine, pos: Vector2| {
        let element = Element::new(pos, 0.5);
        let modifier_keys = HashSet::from([ModifierKey::KeyboardShift]);
        let now = Instant::now();
        let _ = engine.handle_pen_event(
            PenEvent::Down {
                element,
                modifier_keys: modifier_keys.clone(),
            },
            None,
            now,
        );
        let _ = engine.handle_pen_event(
            PenEvent::Up {
                element,
                modifier_keys,
            },
            None,
            now,
        );
    };

    let _ = engine.select_all_strokes();
    assert_eq!(selected(&engine).len(), 3);
    // Shift-click on a selected stroke takes it out.
    click(&mut engine, Vector2::new(125.0, 100.0));
    assert_eq!(selected(&engine), HashSet::from([b, c]));
    // Shift-click on it again adds it back.
    click(&mut engine, Vector2::new(125.0, 100.0));
    assert_eq!(selected(&engine), HashSet::from([a, b, c]));
    // The last selected stroke is not taken out.
    click(&mut engine, Vector2::new(125.0, 100.0));
    click(&mut engine, Vector2::new(250.0, 300.0));
    assert_eq!(selected(&engine), HashSet::from([c]));
    click(&mut engine, Vector2::new(715.0, 200.0));
    assert_eq!(selected(&engine), HashSet::from([c]));
}

#[test]
fn selecting_strokes_of_the_same_colour_or_kind() {
    use crate::engine::SimilarBy;
    use rnote_compose::Color;

    let mut engine = Engine::default();
    let [a, b, c] = three_lines(&mut engine);
    // b gets another colour.
    select(&mut engine, &[b]);
    let _ = engine.change_selection_stroke_colors(Color::new(0.9, 0.1, 0.1, 1.0));

    select(&mut engine, &[a]);
    let flags = engine.select_similar(SimilarBy::Color);
    assert!(flags.redraw || flags.store_modified || flags.refresh_ui);
    assert_eq!(selected(&engine), HashSet::from([a, c]));
    // Nothing more to add: no change.
    let _ = engine.select_similar(SimilarBy::Color);
    assert_eq!(selected(&engine), HashSet::from([a, c]));

    // All three are brush strokes.
    select(&mut engine, &[b]);
    let _ = engine.select_similar(SimilarBy::Kind);
    assert_eq!(selected(&engine), HashSet::from([a, b, c]));

    // Nothing selected: nothing to compare with.
    select(&mut engine, &[]);
    let _ = engine.select_similar(SimilarBy::Kind);
    assert!(selected(&engine).is_empty());
}
