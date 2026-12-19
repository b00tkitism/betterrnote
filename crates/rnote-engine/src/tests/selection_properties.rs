//! Changing the width and opacity of strokes after they were drawn.

use crate::Engine;
use crate::engine::EngineSnapshot;
use crate::pens::PenStyle;
use crate::store::StrokeKey;
use crate::strokes::Stroke;
use p2d::math::Vector2;
use rnote_compose::PenEvent;
use rnote_compose::penpath::Element;
use rnote_compose::shapes::Shapeable;
use std::collections::HashSet;
use std::time::Instant;

fn draw_line(engine: &mut Engine, y: f64) -> StrokeKey {
    let _ = engine.change_pen_style(PenStyle::Brush);
    let before: HashSet<StrokeKey> = engine.store.keys_unordered().into_iter().collect();
    let now = Instant::now();
    let n = 40;
    for i in 0..=n {
        let element = Element::new(Vector2::new(100.0 + 5.0 * i as f64, y), 0.5);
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

fn brush(engine: &Engine, key: StrokeKey) -> &crate::strokes::BrushStroke {
    match engine.store.get_stroke_ref(key).unwrap() {
        Stroke::BrushStroke(b) => b,
        _ => panic!("not a brush stroke"),
    }
}

fn width(engine: &Engine, key: StrokeKey) -> f64 {
    brush(engine, key).style.stroke_width()
}

fn alpha(engine: &Engine, key: StrokeKey) -> f64 {
    brush(engine, key).style.stroke_color().unwrap().a
}

#[test]
fn the_width_of_the_selection_can_be_changed() {
    let mut engine = Engine::default();
    let a = draw_line(&mut engine, 100.0);
    let b = draw_line(&mut engine, 200.0);
    let original = width(&engine, a);
    let anchors = brush(&engine, a).path.anchors();
    let bounds = brush(&engine, a).bounds();
    engine.store.set_selected_keys(&[a], true);
    assert_eq!(engine.selection_stroke_width(), Some(original));

    let _ = engine.change_selection_stroke_width(original + 12.0, false);
    assert_eq!(width(&engine, a), original + 12.0);
    assert_eq!(engine.selection_stroke_width(), Some(original + 12.0));
    // Only the selection changes, and its path stays the same.
    assert_eq!(width(&engine, b), original);
    assert_eq!(brush(&engine, a).path.anchors(), anchors);
    // The bounds grow with the width.
    let grown = brush(&engine, a).bounds();
    assert!(grown.mins.y < bounds.mins.y - 5.0 && grown.maxs.y > bounds.maxs.y + 5.0);

    let _ = engine.undo(Instant::now());
    assert_eq!(width(&engine, a), original);
    let _ = engine.redo(Instant::now());
    assert_eq!(width(&engine, a), original + 12.0);
}

#[test]
fn the_width_is_kept_within_the_brush_limits() {
    let mut engine = Engine::default();
    let a = draw_line(&mut engine, 100.0);
    engine.store.set_selected_keys(&[a], true);
    let _ = engine.change_selection_stroke_width(1e9, false);
    assert_eq!(width(&engine, a), 500.0);
    let _ = engine.change_selection_stroke_width(-3.0, false);
    assert_eq!(width(&engine, a), 0.1);
    let _ = engine.change_selection_stroke_width(f64::NAN, false);
    assert_eq!(width(&engine, a), 0.1);
}

#[test]
fn the_opacity_of_the_selection_can_be_changed() {
    let mut engine = Engine::default();
    let a = draw_line(&mut engine, 100.0);
    let b = draw_line(&mut engine, 200.0);
    let color = brush(&engine, a).style.stroke_color().unwrap();
    engine.store.set_selected_keys(&[a], true);
    assert_eq!(engine.selection_opacity(), Some(color.a));

    let _ = engine.change_selection_opacity(0.25, false);
    let changed = brush(&engine, a).style.stroke_color().unwrap();
    assert_eq!(changed.a, 0.25);
    // The colour itself is kept.
    assert_eq!(
        (changed.r, changed.g, changed.b),
        (color.r, color.g, color.b)
    );
    assert_eq!(alpha(&engine, b), color.a);

    let _ = engine.change_selection_opacity(7.0, false);
    assert_eq!(alpha(&engine, a), 1.0);
    let _ = engine.change_selection_opacity(-1.0, false);
    assert_eq!(alpha(&engine, a), 0.0);
}

#[test]
fn a_slider_drag_is_one_undo_step() {
    let mut engine = Engine::default();
    let a = draw_line(&mut engine, 100.0);
    let (original_width, original_alpha) = (width(&engine, a), alpha(&engine, a));
    engine.store.set_selected_keys(&[a], true);

    let _ = engine.change_selection_stroke_width(5.0, false);
    for w in [6.0, 7.0, 8.0] {
        let _ = engine.change_selection_stroke_width(w, true);
    }
    let _ = engine.change_selection_opacity(0.8, false);
    for o in [0.6, 0.4] {
        let _ = engine.change_selection_opacity(o, true);
    }
    assert_eq!((width(&engine, a), alpha(&engine, a)), (8.0, 0.4));

    let _ = engine.undo(Instant::now());
    assert_eq!(
        (width(&engine, a), alpha(&engine, a)),
        (8.0, original_alpha)
    );
    let _ = engine.undo(Instant::now());
    assert_eq!(
        (width(&engine, a), alpha(&engine, a)),
        (original_width, original_alpha)
    );
}

#[test]
fn nothing_selected_changes_nothing() {
    let mut engine = Engine::default();
    let a = draw_line(&mut engine, 100.0);
    let _ = engine.deselect_all_strokes();
    let original = width(&engine, a);
    assert_eq!(engine.selection_stroke_width(), None);
    assert_eq!(engine.selection_opacity(), None);
    let flags = engine.change_selection_stroke_width(30.0, false);
    assert!(!flags.store_modified);
    let flags = engine.change_selection_opacity(0.5, false);
    assert!(!flags.store_modified);
    assert_eq!(width(&engine, a), original);
    // Setting the value it already has is no change either.
    engine.store.set_selected_keys(&[a], true);
    let flags = engine.change_selection_stroke_width(original, false);
    assert!(!flags.store_modified);
}

#[test]
fn changed_properties_are_saved() {
    let mut engine = Engine::default();
    let a = draw_line(&mut engine, 100.0);
    engine.store.set_selected_keys(&[a], true);
    let _ = engine.change_selection_stroke_width(17.5, false);
    let _ = engine.change_selection_opacity(0.5, false);

    let bytes = futures::executor::block_on(engine.save_as_rnote_bytes("test.rnote".into()))
        .unwrap()
        .unwrap();
    let snapshot =
        futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes)).unwrap();
    let mut loaded = Engine::default();
    let _ = loaded.load_snapshot(snapshot);
    let key = loaded.store.stroke_keys_as_rendered()[0];
    assert_eq!(width(&loaded, key), 17.5);
    assert_eq!(alpha(&loaded, key), 0.5);
}

#[test]
fn the_colour_picker_reports_the_colour_under_the_pen() {
    use crate::pens::pensconfig::toolsconfig::ToolStyle;
    use rnote_compose::Color;

    let mut engine = Engine::default();
    let a = draw_line(&mut engine, 100.0);
    let b = draw_line(&mut engine, 100.0);
    // The upper stroke is green, the lower one keeps the brush colour.
    let green = Color::new(0.0, 0.8, 0.2, 1.0);
    engine.store.set_selected_keys(&[b], true);
    let _ = engine.change_selection_stroke_colors(green);
    let _ = engine.deselect_all_strokes();
    let _ = a;

    engine.config.write().pens_config.tools_config.style = ToolStyle::ColorPicker;
    let _ = engine.change_pen_style(PenStyle::Tools);
    let now = Instant::now();
    let press = |engine: &mut Engine, pos: Vector2| {
        let element = Element::new(pos, 0.5);
        let (_, flags) = engine.handle_pen_event(
            PenEvent::Down {
                element,
                modifier_keys: HashSet::new(),
            },
            None,
            now,
        );
        // Nothing is picked before the pen is lifted.
        assert_eq!(flags.picked_color, None);
        let (_, flags) = engine.handle_pen_event(
            PenEvent::Up {
                element,
                modifier_keys: HashSet::new(),
            },
            None,
            now,
        );
        flags.picked_color.map(Color::from)
    };

    // On the strokes: the colour of the topmost one.
    let picked = press(&mut engine, Vector2::new(200.0, 100.0)).unwrap();
    assert!((picked.g - 0.8).abs() < 0.01 && picked.r < 0.01);
    // Beside them: the background colour.
    let background = engine.document.config.background.color;
    let picked = press(&mut engine, Vector2::new(200.0, 400.0)).unwrap();
    assert!((picked.r - background.r).abs() < 0.01 && (picked.b - background.b).abs() < 0.01);
    // Picking does not change the document.
    assert_eq!(engine.store.stroke_keys_as_rendered().len(), 2);
}
