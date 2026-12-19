//! The tool slots of the tool wheel.

use crate::Engine;
use crate::pens::PenStyle;
use crate::pens::pensconfig::brushconfig::BrushStyle;
use crate::pens::pensconfig::{ToolSlotKind, ToolSlots};
use crate::strokes::Stroke;
use p2d::math::Vector2;
use rnote_compose::penpath::Element;
use rnote_compose::{PenEvent, Style};
use std::collections::HashSet;
use std::time::Instant;

fn draw_line(engine: &mut Engine, y: f64) {
    let now = Instant::now();
    for i in 0..=10 {
        let element = Element::new(Vector2::new(100.0 + 20.0 * f64::from(i), y), 0.7);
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

fn kinds(engine: &Engine) -> Vec<ToolSlotKind> {
    engine.tool_slots().slots.iter().map(|s| s.kind()).collect()
}

#[test]
fn switching_slots_changes_the_tool_and_what_it_draws() {
    let mut engine = Engine::default();
    assert_eq!(engine.tool_slots().active, 0);
    assert_eq!(engine.current_pen_style_w_override(), PenStyle::Brush);

    // The pencil.
    let flags = engine.activate_tool_slot(1);
    assert!(flags.refresh_ui);
    assert_eq!(engine.tool_slots().active, 1);
    draw_line(&mut engine, 100.0);
    // The eraser: another pen altogether.
    let _ = engine.activate_tool_slot(5);
    assert_eq!(engine.current_pen_style_w_override(), PenStyle::Eraser);
    // Back to the first: the pen.
    let _ = engine.activate_tool_slot(0);
    assert_eq!(engine.current_pen_style_w_override(), PenStyle::Brush);
    draw_line(&mut engine, 300.0);

    let styles: Vec<bool> = engine
        .store
        .stroke_keys_as_rendered()
        .into_iter()
        .filter_map(|key| match engine.store.get_stroke_ref(key) {
            Some(Stroke::BrushStroke(brushstroke)) => {
                Some(matches!(brushstroke.style, Style::Stamp(_)))
            }
            _ => None,
        })
        .collect();
    // The first stroke is a pencil stroke, the second a pen stroke.
    assert_eq!(styles, [true, false]);
}

#[test]
fn a_slot_keeps_its_settings_while_another_is_used() {
    let mut engine = Engine::default();
    // The pen of the first slot gets wider.
    engine
        .config
        .write()
        .pens_config
        .brush_config
        .solid_options
        .stroke_width = 7.5;
    let _ = engine.activate_tool_slot(2);
    assert_eq!(
        engine.config.read().pens_config.brush_config.style,
        BrushStyle::Marker
    );
    // The marker gets wider too, and the pen of this slot is not touched by it.
    {
        let mut config = engine.config.write();
        config.pens_config.brush_config.marker_options.stroke_width = 40.0;
        assert_eq!(
            config.pens_config.brush_config.solid_options.stroke_width,
            2.0
        );
    }

    let _ = engine.activate_tool_slot(0);
    {
        let config = engine.config.read();
        assert_eq!(config.pens_config.brush_config.style, BrushStyle::Solid);
        assert_eq!(
            config.pens_config.brush_config.solid_options.stroke_width,
            7.5
        );
    }
    let _ = engine.activate_tool_slot(2);
    assert_eq!(
        engine
            .config
            .read()
            .pens_config
            .brush_config
            .marker_options
            .stroke_width,
        40.0
    );
}

#[test]
fn the_active_slot_follows_the_tool_that_is_picked_elsewhere() {
    let mut engine = Engine::default();
    let _ = engine.activate_tool_slot(3);
    assert_eq!(kinds(&engine)[3], ToolSlotKind::Airbrush);
    // Picked in the sidebar instead of the wheel.
    let _ = engine.change_pen_style(PenStyle::Typewriter);
    assert_eq!(kinds(&engine)[3], ToolSlotKind::Typewriter);
    // It stays in the slot when the slot is left and entered again.
    let _ = engine.activate_tool_slot(0);
    assert_eq!(kinds(&engine)[3], ToolSlotKind::Typewriter);
    let _ = engine.activate_tool_slot(3);
    assert_eq!(engine.current_pen_style_w_override(), PenStyle::Typewriter);
    // The other slots are as they were.
    assert_eq!(kinds(&engine)[0], ToolSlotKind::Pen);
    assert_eq!(kinds(&engine)[1], ToolSlotKind::Pencil);
}

#[test]
fn slots_out_of_range_are_ignored_and_the_slots_can_be_reset() {
    let mut engine = Engine::default();
    let flags = engine.activate_tool_slot(ToolSlots::COUNT);
    assert!(!flags.refresh_ui);
    assert_eq!(engine.tool_slots().active, 0);

    let _ = engine.activate_tool_slot(4);
    let _ = engine.change_pen_style(PenStyle::Tools);
    engine
        .config
        .write()
        .pens_config
        .brush_config
        .solid_options
        .stroke_width = 50.0;
    let _ = engine.activate_tool_slot(6);

    let flags = engine.reset_tool_slots();
    assert!(flags.refresh_ui);
    assert_eq!(engine.tool_slots().active, 0);
    assert_eq!(engine.current_pen_style_w_override(), PenStyle::Brush);
    assert_eq!(
        kinds(&engine),
        ToolSlots::default()
            .slots
            .iter()
            .map(|s| s.kind())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        engine
            .config
            .read()
            .pens_config
            .brush_config
            .solid_options
            .stroke_width,
        2.0
    );
}

#[test]
fn the_slots_are_saved_with_the_settings() {
    let mut engine = Engine::default();
    let _ = engine.activate_tool_slot(1);
    let _ = engine.change_pen_style(PenStyle::Selector);
    let _ = engine.activate_tool_slot(2);

    let json = serde_json::to_string(&*engine.config.read()).unwrap();
    let loaded: crate::engine::EngineConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded.tool_slots.active, 2);
    assert_eq!(loaded.tool_slots.slots[1].kind(), ToolSlotKind::Selector);

    // Settings from before there were slots get the default ones.
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value.as_object_mut().unwrap().remove("tool_slots");
    let old: crate::engine::EngineConfig = serde_json::from_value(value).unwrap();
    assert_eq!(old.tool_slots.slots.len(), ToolSlots::COUNT);
    assert_eq!(old.tool_slots.slots[0].kind(), ToolSlotKind::Pen);
}

#[test]
fn the_size_and_opacity_of_the_tool_in_use_are_stepped() {
    let mut engine = Engine::default();
    let start = engine
        .config
        .read()
        .pens_config
        .tool_width(PenStyle::Brush)
        .unwrap();
    let (width, flags) = engine.step_active_tool_width(2);
    assert!(flags.refresh_ui);
    let expected = start * Engine::TOOL_WIDTH_STEP.powi(2);
    assert!((width.unwrap() - expected).abs() < 1e-9);
    let (width, _) = engine.step_active_tool_width(-2);
    assert!((width.unwrap() - start).abs() < 1e-9);

    let (opacity, _) = engine.step_active_tool_opacity(-3);
    assert_eq!(opacity, Some(0.7));
    let (opacity, _) = engine.step_active_tool_opacity(5);
    assert_eq!(opacity, Some(1.0));
    // Other slots are not touched.
    let _ = engine.activate_tool_slot(2);
    assert_eq!(
        engine.tool_slots().slots[2].opacity().map(|a| a < 1.0),
        Some(false)
    );

    // A tool without size or colour.
    let _ = engine.change_pen_style(PenStyle::Selector);
    let (width, flags) = engine.step_active_tool_width(1);
    assert_eq!(width, None);
    assert!(!flags.refresh_ui);
    assert_eq!(engine.step_active_tool_opacity(1).0, None);
}
