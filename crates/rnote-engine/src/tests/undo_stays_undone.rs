//! Undone strokes must stay undone: whatever happens next, they do not come back by themselves.

use crate::Engine;
use crate::pens::PenStyle;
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

fn hover(engine: &mut Engine) {
    let _ = engine.handle_pen_event(
        PenEvent::Proximity {
            element: Element::new(Vector2::new(400.0, 400.0), 0.0),
            modifier_keys: HashSet::new(),
        },
        None,
        Instant::now(),
    );
}

fn n_strokes(engine: &Engine) -> usize {
    engine.store.stroke_keys_as_rendered().len()
}

#[test]
fn hovering_and_drawing_after_an_undo_do_not_bring_strokes_back() {
    let mut engine = engine();
    for i in 0..3 {
        draw_line(&mut engine, 100.0 * (i + 1) as f64);
    }
    let _ = engine.undo(Instant::now());
    let _ = engine.undo(Instant::now());
    assert_eq!(n_strokes(&engine), 1);
    hover(&mut engine);
    assert_eq!(n_strokes(&engine), 1);
    draw_line(&mut engine, 500.0);
    assert_eq!(n_strokes(&engine), 2);
    hover(&mut engine);
    draw_line(&mut engine, 600.0);
    assert_eq!(n_strokes(&engine), 3);
    let _ = engine.undo(Instant::now());
    assert_eq!(n_strokes(&engine), 2);
}

#[test]
fn switching_tools_after_an_undo_does_not_bring_strokes_back() {
    let mut engine = engine();
    for i in 0..3 {
        draw_line(&mut engine, 100.0 * (i + 1) as f64);
    }
    let _ = engine.undo(Instant::now());
    assert_eq!(n_strokes(&engine), 2);
    for slot in [1, 5, 6, 7, 0] {
        let _ = engine.activate_tool_slot(slot);
        hover(&mut engine);
        assert_eq!(n_strokes(&engine), 2, "after activating slot {slot}");
    }
    for style in [
        PenStyle::Eraser,
        PenStyle::Selector,
        PenStyle::Shaper,
        PenStyle::Brush,
    ] {
        let _ = engine.change_pen_style(style);
        hover(&mut engine);
        assert_eq!(n_strokes(&engine), 2, "after changing to {style:?}");
    }
}

#[test]
fn undoing_with_a_short_history_does_not_bring_strokes_back() {
    let mut engine = engine();
    engine.config.write().history_limit = 10;
    for i in 0..30 {
        draw_line(&mut engine, 20.0 * i as f64);
    }
    assert_eq!(n_strokes(&engine), 30);
    for expected in (20..30).rev() {
        let _ = engine.undo(Instant::now());
        assert_eq!(n_strokes(&engine), expected);
        hover(&mut engine);
        assert_eq!(n_strokes(&engine), expected);
    }
    // nothing more to undo
    let _ = engine.undo(Instant::now());
    assert_eq!(n_strokes(&engine), 20);
    draw_line(&mut engine, 900.0);
    assert_eq!(n_strokes(&engine), 21);
}

#[test]
fn undoing_a_deletion_and_undoing_again_keep_counts_right() {
    let mut engine = engine();
    for i in 0..4 {
        draw_line(&mut engine, 100.0 * (i + 1) as f64);
    }
    let _ = engine.select_all_strokes();
    let _ = engine.trash_selection();
    assert_eq!(n_strokes(&engine), 0);
    hover(&mut engine);
    assert_eq!(n_strokes(&engine), 0);
    let _ = engine.undo(Instant::now());
    assert_eq!(n_strokes(&engine), 4);
    let _ = engine.redo(Instant::now());
    assert_eq!(n_strokes(&engine), 0);
    hover(&mut engine);
    assert_eq!(n_strokes(&engine), 0);
}

#[test]
fn the_pen_keeps_the_pressure_it_is_drawn_with() {
    use crate::strokes::Stroke;
    for smoothed in [false, true] {
        let mut engine = engine();
        engine.config.write().pens_config.brush_config.style =
            crate::pens::pensconfig::brushconfig::BrushStyle::Solid;
        let _ = engine.set_active_tool_smoothness(if smoothed { 0.5 } else { 0.0 });
        let now = Instant::now();
        for i in 0..40 {
            let _ = engine.handle_pen_event(
                PenEvent::Down {
                    element: Element::new(
                        Vector2::new(50.0 + i as f64 * 6.0, 100.0),
                        0.1 + 0.9 * i as f64 / 39.0,
                    ),
                    modifier_keys: HashSet::new(),
                },
                None,
                now,
            );
        }
        let _ = engine.handle_pen_event(
            PenEvent::Up {
                element: Element::new(Vector2::new(290.0, 100.0), 1.0),
                modifier_keys: HashSet::new(),
            },
            None,
            now,
        );
        let key = engine.store.stroke_keys_as_rendered()[0];
        let stroke = engine.store.get_stroke_ref(key).unwrap();
        let Stroke::BrushStroke(brush) = stroke else {
            panic!("not a brush stroke");
        };
        let pressures: Vec<f64> = std::iter::once(brush.path.start.pressure)
            .chain(brush.path.segments.iter().map(|s| s.end().pressure))
            .collect();
        let (min, max) = pressures
            .iter()
            .fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
        eprintln!(
            "smoothed={smoothed} n={} min={min} max={max}",
            pressures.len()
        );
        assert!(
            max - min > 0.5,
            "smoothed={smoothed}: pressure flattened to {min}..{max}"
        );
    }
}
