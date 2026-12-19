//! The tool wheel: the tool slots on a ring around a hub with the properties of the tool in use.
//!
//! Each wedge of the ring is a slot and shows its tool in its colour, with its size. The wedge of the slot in use is
//! filled with its colour. The hub shows the size (top), the smoothing (left), the opacity (right) and the colour
//! (centre) of the tool in use: dragging sideways or scrolling over the first three changes them, tapping the
//! colour opens the colour wheel. Undo and redo sit in the gap of the ring.

// Imports
use crate::RnAppWindow;
use crate::colorwheel::ColorWheel;
use gettextrs::gettext;
use gtk4::{
    Align, Button, DrawingArea, EventControllerMotion, EventControllerScroll,
    EventControllerScrollFlags, Fixed, GestureDrag, IconLookupFlags, IconPaintable, IconTheme,
    Label, MenuButton, Popover, TextDirection, cairo, gdk, glib, glib::clone, prelude::*,
};
use rnote_compose::Color;
use rnote_engine::pens::PenStyle;
use rnote_engine::pens::pensconfig::{ToolSlotKind, ToolSlots};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// Size of the wheel.
const SIZE: f64 = 248.0;
/// Centre of the wheel.
const MID: f64 = SIZE * 0.5;
/// The ring of the slots.
const RING_OUTER: f64 = 112.0;
const RING_INNER: f64 = 64.0;
/// How far the wedge of the slot in use sticks out.
const ACTIVE_OUTER: f64 = 122.0;
/// The hub.
const HUB: f64 = 58.0;
/// The colour in the centre of the hub.
const COLOR_RADIUS: f64 = 19.0;
/// The angle of one slot, in degrees.
const SLOT_ANGLE: f64 = 36.0;
/// Where the first slot starts, in degrees clockwise from the top. The slots leave a gap on the left for undo and
/// redo.
const FIRST_SLOT: f64 = 306.0;
/// The distance to the edges of the canvas when the wheel is in its corner.
const MARGIN: i32 = 12;
/// How far the docked wheel reaches down from the top of the canvas.
pub(crate) const DOCKED_EXTENT: i32 = MARGIN + SIZE as i32;

/// A point at an angle (degrees clockwise from the top) and a distance from the centre.
fn polar(angle: f64, radius: f64) -> (f64, f64) {
    let a = angle.to_radians();
    (MID + radius * a.sin(), MID - radius * a.cos())
}

/// The angle of a slot's middle.
fn slot_mid(index: usize) -> f64 {
    FIRST_SLOT + SLOT_ANGLE * (index as f64 + 0.5)
}

/// What is under a point of the wheel.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Region {
    Slot(usize),
    Color,
    Width,
    Smoothness,
    Opacity,
}

fn region_at(x: f64, y: f64) -> Option<Region> {
    let (dx, dy) = (x - MID, y - MID);
    let r = dx.hypot(dy);
    if r <= COLOR_RADIUS + 3.0 {
        return Some(Region::Color);
    }
    if r <= HUB {
        return Some(if dy < -COLOR_RADIUS + 4.0 {
            Region::Width
        } else if dx < 0.0 {
            Region::Smoothness
        } else {
            Region::Opacity
        });
    }
    if (RING_INNER..=ACTIVE_OUTER).contains(&r) {
        let angle = dx.atan2(-dy).to_degrees().rem_euclid(360.0);
        let from_first = (angle - FIRST_SLOT).rem_euclid(360.0);
        let index = (from_first / SLOT_ANGLE) as usize;
        if index < ToolSlots::COUNT {
            return Some(Region::Slot(index));
        }
    }
    None
}

fn luminance(color: &Color) -> f64 {
    0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b
}

/// A size as it is shown on a slot.
fn format_size(width: f64) -> String {
    if width < 10.0 {
        format!("{width:.1}")
    } else {
        format!("{width:.0}")
    }
}

/// What the wheel shows of a slot.
#[derive(Debug, Clone, PartialEq)]
struct SlotView {
    kind: ToolSlotKind,
    color: Option<Color>,
    width: Option<f64>,
    opacity: Option<f64>,
    smoothness: Option<f64>,
}

#[derive(Debug, Default)]
struct WheelState {
    /// The icons of the tools, looked up once.
    icons: HashMap<&'static str, IconPaintable>,
    slots: Vec<SlotView>,
    active: usize,
    /// What is under the pointer, to show what a tap or drag would do.
    hover: Option<Region>,
    /// What is pressed right now.
    pressed: Option<Region>,
}

/// A drag that changes a property of the tool in use.
#[derive(Debug, Clone, Copy)]
struct PropertyDrag {
    region: Region,
    start_value: f64,
    moved: bool,
}

/// The tool wheel.
#[derive(Debug, Clone)]
pub(crate) struct ToolWheel {
    root: Fixed,
    area: DrawingArea,
    width_label: Label,
    smoothness_label: Label,
    opacity_label: Label,
    color_button: MenuButton,
    colorwheel: ColorWheel,
    state: Rc<RefCell<WheelState>>,
    /// Whether the wheel is shown where the pointer was instead of in its corner.
    floating: Rc<Cell<bool>>,
    /// Whether the wheel is shown in its corner.
    docked_visible: Rc<Cell<bool>>,
}

impl ToolWheel {
    pub(crate) fn new() -> Self {
        let root = Fixed::builder()
            .width_request(SIZE as i32)
            .height_request(SIZE as i32)
            .halign(Align::Start)
            .valign(Align::Start)
            .margin_start(MARGIN)
            .margin_end(MARGIN)
            .margin_top(MARGIN)
            .margin_bottom(MARGIN)
            .css_classes(["toolwheel"])
            .build();
        let area = DrawingArea::builder()
            .content_width(SIZE as i32)
            .content_height(SIZE as i32)
            .has_tooltip(true)
            .build();
        root.put(&area, 0.0, 0.0);

        let place = |widget: &gtk4::Widget, x: f64, y: f64, width: i32, height: i32| {
            widget.set_size_request(width, height);
            root.put(
                widget,
                x - f64::from(width) * 0.5,
                y - f64::from(height) * 0.5,
            );
        };

        let hub_label = |x: f64, y: f64, width: i32| {
            let label = Label::builder()
                .can_target(false)
                .css_classes(["toolwheel_hub_label"])
                .build();
            place(label.upcast_ref(), x, y, width, 16);
            label
        };
        let width_label = hub_label(MID + 7.0, MID - 37.0, 64);
        let smoothness_label = hub_label(MID - 34.0, MID + 26.0, 40);
        let opacity_label = hub_label(MID + 34.0, MID + 26.0, 40);

        for (angle, icon, action, tooltip) in [
            (
                FIRST_SLOT - 18.0,
                "edit-undo-symbolic",
                "win.undo",
                gettext("Undo"),
            ),
            (
                FIRST_SLOT - 54.0,
                "edit-redo-symbolic",
                "win.redo",
                gettext("Redo"),
            ),
        ] {
            let button = Button::builder()
                .icon_name(icon)
                .action_name(action)
                .tooltip_text(tooltip)
                .css_classes(["circular", "flat", "toolwheel_button"])
                .build();
            let (x, y) = polar(angle, 98.0);
            place(button.upcast_ref(), x, y, 32, 32);
        }

        // The colour wheel opens from the centre. A menu button places its popover where it is.
        let colorwheel = ColorWheel::new();
        let popover = Popover::builder()
            .child(colorwheel.widget())
            .position(gtk4::PositionType::Right)
            .build();
        let color_button = MenuButton::builder()
            .popover(&popover)
            .can_target(false)
            .can_focus(false)
            .css_classes(["toolwheel_anchor"])
            .build();
        // At the right edge, so that the colour panel opens beside the wheel and does not cover it.
        place(color_button.upcast_ref(), SIZE - 4.0, MID, 2, 2);

        Self {
            root,
            area,
            width_label,
            smoothness_label,
            opacity_label,
            color_button,
            colorwheel,
            state: Rc::new(RefCell::new(WheelState::default())),
            floating: Rc::new(Cell::new(false)),
            docked_visible: Rc::new(Cell::new(true)),
        }
    }

    pub(crate) fn widget(&self) -> &Fixed {
        &self.root
    }

    pub(crate) fn init(&self, appwindow: &RnAppWindow) {
        let state = self.state.clone();
        self.area.set_draw_func(move |area, cx, _, _| {
            draw(area, cx, &mut state.borrow_mut());
        });

        self.area.connect_query_tooltip(clone!(
            #[strong(rename_to=wheel)]
            self,
            move |_, x, y, _, tooltip| {
                let Some(region) = region_at(f64::from(x), f64::from(y)) else {
                    return false;
                };
                let text = match region {
                    Region::Slot(index) => {
                        let state = wheel.state.borrow();
                        let name = state
                            .slots
                            .get(index)
                            .map(|slot| kind_icon_and_name(slot.kind).1)
                            .unwrap_or_default();
                        format!(
                            "{} {}: {name} (Alt+{})",
                            gettext("Tool"),
                            index + 1,
                            index + 1
                        )
                    }
                    Region::Color => gettext("Colour"),
                    Region::Width => gettext("Size: drag sideways or scroll"),
                    Region::Smoothness => gettext("Smoothing: drag sideways or scroll"),
                    Region::Opacity => gettext("Opacity: drag sideways or scroll"),
                };
                tooltip.set_text(Some(&text));
                true
            }
        ));

        // Taps and drags.
        let drag = GestureDrag::new();
        let property_drag = Rc::new(Cell::new(None::<PropertyDrag>));
        let pressed = Rc::new(Cell::new(None::<Region>));
        drag.connect_drag_begin(clone!(
            #[strong(rename_to=wheel)]
            self,
            #[strong]
            property_drag,
            #[strong]
            pressed,
            move |_, x, y| {
                let region = region_at(x, y);
                pressed.set(region);
                wheel.state.borrow_mut().pressed = region;
                wheel.area.queue_draw();
                property_drag.set(region.and_then(|region| {
                    wheel
                        .property_value(region)
                        .map(|start_value| PropertyDrag {
                            region,
                            start_value,
                            moved: false,
                        })
                }));
            }
        ));
        drag.connect_drag_update(clone!(
            #[weak]
            appwindow,
            #[strong(rename_to=wheel)]
            self,
            #[strong]
            property_drag,
            move |_, dx, _| {
                let Some(mut current) = property_drag.get() else {
                    return;
                };
                if !current.moved && dx.abs() < 4.0 {
                    return;
                }
                current.moved = true;
                property_drag.set(Some(current));
                let value = match current.region {
                    // Sizes change in proportion, so that small and large ones are as easy to set.
                    Region::Width => current.start_value * (dx / 90.0).exp(),
                    _ => current.start_value + dx / 200.0,
                };
                wheel.set_property_value(current.region, value, &appwindow);
            }
        ));
        drag.connect_drag_end(clone!(
            #[weak]
            appwindow,
            #[strong(rename_to=wheel)]
            self,
            #[strong]
            property_drag,
            #[strong]
            pressed,
            move |_, _, _| {
                wheel.state.borrow_mut().pressed = None;
                wheel.area.queue_draw();
                let moved = property_drag.take().is_some_and(|d| d.moved);
                let Some(region) = pressed.take() else {
                    return;
                };
                if !moved {
                    wheel.tapped(region, &appwindow);
                }
            }
        ));
        self.area.add_controller(drag);

        // Scrolling over a property of the hub changes it in steps.
        let pointer = Rc::new(Cell::new((0.0, 0.0)));
        let motion = EventControllerMotion::new();
        motion.connect_motion(clone!(
            #[strong]
            pointer,
            #[strong(rename_to=wheel)]
            self,
            move |_, x, y| {
                pointer.set((x, y));
                wheel.set_hover(region_at(x, y));
            }
        ));
        motion.connect_leave(clone!(
            #[strong(rename_to=wheel)]
            self,
            move |_| wheel.set_hover(None)
        ));
        self.area.add_controller(motion);
        let scroll = EventControllerScroll::new(
            EventControllerScrollFlags::VERTICAL | EventControllerScrollFlags::DISCRETE,
        );
        scroll.connect_scroll(clone!(
            #[weak]
            appwindow,
            #[strong(rename_to=wheel)]
            self,
            #[strong]
            pointer,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, _, dy| {
                let (x, y) = pointer.get();
                let Some(region) = region_at(x, y) else {
                    return glib::Propagation::Proceed;
                };
                let Some(value) = wheel.property_value(region) else {
                    return glib::Propagation::Proceed;
                };
                let value = match region {
                    Region::Width => value * 1.1_f64.powf(-dy),
                    _ => value - dy * 0.05,
                };
                wheel.set_property_value(region, value, &appwindow);
                glib::Propagation::Stop
            }
        ));
        self.area.add_controller(scroll);

        self.colorwheel.connect_changed(clone!(
            #[weak]
            appwindow,
            move |color| {
                // Through the colour picker, which gives the colour to the tool in use.
                appwindow.overlays().colorpicker().set_stroke_color(color);
            }
        ));
    }

    /// Shows what is under the pointer, and a cursor that says what can be done there.
    fn set_hover(&self, region: Option<Region>) {
        // Properties the tool does not have cannot be changed, so they are not highlighted either.
        let region = region.filter(|r| match r {
            Region::Width | Region::Smoothness | Region::Opacity => {
                self.property_value(*r).is_some()
            }
            _ => true,
        });
        if self.state.borrow().hover == region {
            return;
        }
        self.state.borrow_mut().hover = region;
        self.area.set_cursor_from_name(match region {
            Some(Region::Width | Region::Smoothness | Region::Opacity) => Some("ew-resize"),
            Some(Region::Slot(_) | Region::Color) => Some("pointer"),
            None => None,
        });
        self.area.queue_draw();
    }

    /// The value of a property of the tool in use, if it has it.
    fn property_value(&self, region: Region) -> Option<f64> {
        let state = self.state.borrow();
        let slot = state.slots.get(state.active)?;
        match region {
            Region::Width => slot.width,
            Region::Smoothness => slot.smoothness,
            Region::Opacity => slot.opacity,
            Region::Slot(_) | Region::Color => None,
        }
    }

    fn set_property_value(&self, region: Region, value: f64, appwindow: &RnAppWindow) {
        let Some(canvas) = appwindow.active_tab_canvas() else {
            return;
        };
        let (_, widget_flags) = match region {
            Region::Width => canvas.engine_mut().set_active_tool_width(value),
            Region::Smoothness => canvas.engine_mut().set_active_tool_smoothness(value),
            Region::Opacity => canvas.engine_mut().set_active_tool_opacity(value),
            Region::Slot(_) | Region::Color => return,
        };
        appwindow.handle_widget_flags(widget_flags, &canvas);
    }

    fn tapped(&self, region: Region, appwindow: &RnAppWindow) {
        match region {
            Region::Slot(index) => {
                if self.state.borrow().active == index {
                    // The tool is in use already: its settings are opened instead.
                    self.configure_active_tool(appwindow);
                } else {
                    gtk4::gio::prelude::ActionGroupExt::activate_action(
                        appwindow,
                        "tool-slot",
                        Some(&(index as i32).to_variant()),
                    );
                }
                // A wheel that was called to the pointer has done its job.
                if self.floating.get() {
                    self.set_floating(None, appwindow);
                }
            }
            Region::Color => self.open_colorwheel(appwindow),
            Region::Width | Region::Smoothness | Region::Opacity => {}
        }
    }

    /// Opens the colour wheel for the colour of the tool in use.
    pub(crate) fn open_colorwheel(&self, appwindow: &RnAppWindow) {
        let has_color = {
            let state = self.state.borrow();
            state
                .slots
                .get(state.active)
                .is_some_and(|slot| slot.color.is_some())
        };
        if !has_color {
            return;
        }
        self.colorwheel
            .set_color(&appwindow.overlays().colorpicker().stroke_color());
        self.color_button.popup();
    }

    /// Opens the settings of the tool that is in use.
    fn configure_active_tool(&self, appwindow: &RnAppWindow) {
        let Some(canvas) = appwindow.active_tab_canvas() else {
            return;
        };
        let pen_style = canvas.engine_ref().current_pen_style_w_override();
        let penssidebar = appwindow.overlays().penssidebar();
        match pen_style {
            PenStyle::Brush => penssidebar.brush_page().brushconfig_menubutton().popup(),
            PenStyle::Shaper => penssidebar.shaper_page().shapeconfig_menubutton().popup(),
            _ => {}
        }
    }

    /// Shows the slots as they are.
    pub(crate) fn refresh(&self, slots: &ToolSlots) {
        let views: Vec<SlotView> = slots
            .slots
            .iter()
            .map(|slot| SlotView {
                kind: slot.kind(),
                color: slot.color(),
                width: slot.width(),
                opacity: slot.opacity(),
                smoothness: slot.smoothness(),
            })
            .collect();

        let active = views.get(slots.active);
        self.width_label.set_text(
            &active
                .and_then(|v| v.width)
                .map(|w| format!("{} px", format_size(w)))
                .unwrap_or_else(|| "–".to_string()),
        );
        let percent = |v: Option<f64>| {
            v.map(|v| format!("{:.0}%", v * 100.0))
                .unwrap_or_else(|| "–".to_string())
        };
        self.smoothness_label
            .set_text(&percent(active.and_then(|v| v.smoothness)));
        self.opacity_label
            .set_text(&percent(active.and_then(|v| v.opacity)));

        {
            let mut state = self.state.borrow_mut();
            // Nothing to redraw when nothing changed: the wheel is refreshed with the rest of the window.
            if state.slots == views && state.active == slots.active {
                return;
            }
            state.slots = views;
            state.active = slots.active;
        }
        self.area.queue_draw();
    }

    /// Sets whether the wheel is shown in its corner.
    pub(crate) fn set_docked_visible(&self, visible: bool) {
        self.docked_visible.set(visible);
        self.update_visibility();
    }

    fn update_visibility(&self) {
        self.root
            .set_visible(self.docked_visible.get() || self.floating.get());
    }

    /// Whether the wheel is shown in its corner (it may be floating at the pointer meanwhile).
    pub(crate) fn is_docked_visible(&self) -> bool {
        self.docked_visible.get()
    }

    pub(crate) fn is_floating(&self) -> bool {
        self.floating.get()
    }

    /// Shows the wheel around the position (in the coordinates of the overlay it is in), or puts it back into
    /// its corner with `None`.
    pub(crate) fn set_floating(&self, pos: Option<(f64, f64)>, appwindow: &RnAppWindow) {
        match pos {
            Some((x, y)) => {
                let size = SIZE as i32;
                let (width, height) = self
                    .root
                    .parent()
                    .map(|parent| (parent.width(), parent.height()))
                    .unwrap_or((size, size));
                // Inside the overlay as a whole.
                let place = |pos: f64, extent: i32| -> i32 {
                    let max = f64::from((extent - size).max(0));
                    (pos - MID).clamp(0.0, max).round() as i32
                };
                self.root.set_halign(Align::Start);
                self.root.set_valign(Align::Start);
                self.root.set_margin_end(0);
                self.root.set_margin_bottom(0);
                self.root.set_margin_start(place(x, width));
                self.root.set_margin_top(place(y, height));
                self.floating.set(true);
            }
            None => {
                self.floating.set(false);
                self.dock(appwindow.righthanded());
            }
        }
        self.update_visibility();
    }

    /// Puts the wheel into its corner: at the top, on the side of the sidebar's toolbar.
    pub(crate) fn dock(&self, righthanded: bool) {
        if self.floating.get() {
            return;
        }
        self.root.set_halign(if righthanded {
            Align::Start
        } else {
            Align::End
        });
        self.root.set_valign(Align::Start);
        self.root.set_margin_start(MARGIN);
        self.root.set_margin_end(MARGIN);
        self.root.set_margin_top(MARGIN);
        self.root.set_margin_bottom(MARGIN);
    }
}

/// A ring sector from `a0` to `a1` (degrees clockwise from the top), between two radii.
fn sector(cx: &cairo::Context, a0: f64, a1: f64, r0: f64, r1: f64) {
    let to_cairo = |a: f64| (a - 90.0).to_radians();
    cx.new_path();
    cx.arc(MID, MID, r1, to_cairo(a0), to_cairo(a1));
    cx.arc_negative(MID, MID, r0, to_cairo(a1), to_cairo(a0));
    cx.close_path();
}

/// The wheel is light in both themes, as it sits on the paper of the canvas.
fn draw(area: &DrawingArea, cx: &cairo::Context, state: &mut WheelState) {
    let (fr, fgc, fb) = (0.12, 0.12, 0.12);
    let bg = 0.99;
    let hub = 0.86;
    let set_fg = |alpha: f64| cx.set_source_rgba(fr, fgc, fb, alpha);
    let ring_end = FIRST_SLOT + SLOT_ANGLE * ToolSlots::COUNT as f64;

    // A soft shadow, then the ring.
    for (grow, alpha) in [(4.0, 0.04), (2.0, 0.06)] {
        sector(
            cx,
            FIRST_SLOT,
            ring_end,
            RING_INNER - grow,
            RING_OUTER + grow,
        );
        cx.set_source_rgba(0.0, 0.0, 0.0, alpha);
        let _ = cx.fill();
    }
    sector(cx, FIRST_SLOT, ring_end, RING_INNER, RING_OUTER);
    cx.set_source_rgb(bg, bg, bg);
    let _ = cx.fill_preserve();
    set_fg(0.14);
    cx.set_line_width(1.0);
    let _ = cx.stroke();

    // The lines between the slots.
    for i in 1..ToolSlots::COUNT {
        let angle = FIRST_SLOT + SLOT_ANGLE * i as f64;
        let (x0, y0) = polar(angle, RING_INNER);
        let (x1, y1) = polar(angle, RING_OUTER);
        cx.move_to(x0, y0);
        cx.line_to(x1, y1);
    }
    set_fg(0.12);
    let _ = cx.stroke();

    // The slot under the pointer, and the one pressed.
    for (region, alpha) in [(state.hover, 0.06), (state.pressed, 0.10)] {
        if let Some(Region::Slot(index)) = region
            && index != state.active
        {
            let a0 = FIRST_SLOT + SLOT_ANGLE * index as f64;
            sector(cx, a0, a0 + SLOT_ANGLE, RING_INNER, RING_OUTER);
            set_fg(alpha);
            let _ = cx.fill();
        }
    }

    // The colours of the other slots, along the inner edge.
    for (index, slot) in state.slots.iter().enumerate() {
        let Some(color) = slot.color else { continue };
        if index == state.active {
            continue;
        }
        let a0 = FIRST_SLOT + SLOT_ANGLE * index as f64 + 3.0;
        sector(
            cx,
            a0,
            a0 + SLOT_ANGLE - 6.0,
            RING_INNER + 1.0,
            RING_INNER + 4.0,
        );
        cx.set_source_rgba(color.r, color.g, color.b, color.a.max(0.5));
        let _ = cx.fill();
    }

    // The slot in use: filled with its colour, sticking out.
    if let Some(slot) = state.slots.get(state.active) {
        let a0 = FIRST_SLOT + SLOT_ANGLE * state.active as f64;
        sector(cx, a0, a0 + SLOT_ANGLE, RING_INNER, ACTIVE_OUTER);
        match slot.color {
            Some(color) => cx.set_source_rgba(color.r, color.g, color.b, color.a.max(0.6)),
            // A tool without a colour, in the colour of the selection.
            None => cx.set_source_rgb(0.21, 0.52, 0.89),
        }
        let _ = cx.fill();
    }

    // The tools, in their colours, and their sizes.
    draw_slot_contents(area, cx, state);

    // The hub.
    cx.new_path();
    cx.arc(MID, MID, HUB, 0.0, std::f64::consts::TAU);
    cx.set_source_rgb(hub, hub, hub);
    let _ = cx.fill_preserve();
    set_fg(0.10);
    let _ = cx.stroke();

    // The colour of the tool in use, over a checkerboard so that its opacity shows.
    let active_color = state.slots.get(state.active).and_then(|slot| slot.color);
    cx.new_path();
    cx.arc(MID, MID, COLOR_RADIUS, 0.0, std::f64::consts::TAU);
    match active_color {
        Some(color) => {
            cx.save().ok();
            cx.clip_preserve();
            let cell = 6.0;
            for i in 0..8 {
                for j in 0..8 {
                    let shade = if (i + j) % 2 == 0 { 0.95 } else { 0.75 };
                    cx.set_source_rgb(shade, shade, shade);
                    cx.rectangle(
                        MID - COLOR_RADIUS + f64::from(i) * cell,
                        MID - COLOR_RADIUS + f64::from(j) * cell,
                        cell,
                        cell,
                    );
                    let _ = cx.fill();
                }
            }
            cx.restore().ok();
            cx.new_path();
            cx.arc(MID, MID, COLOR_RADIUS, 0.0, std::f64::consts::TAU);
            cx.set_source_rgba(color.r, color.g, color.b, color.a);
            let _ = cx.fill_preserve();
        }
        None => {
            set_fg(0.08);
            let _ = cx.fill_preserve();
        }
    }
    set_fg(0.3);
    cx.set_line_width(1.0);
    let _ = cx.stroke();

    // The property under the pointer, or being changed.
    for (region, alpha) in [(state.hover, 0.07), (state.pressed, 0.12)] {
        let rect = match region {
            Some(Region::Width) => Some((MID - 40.0, MID - 48.0, 88.0, 22.0)),
            Some(Region::Smoothness) => Some((MID - 54.0, MID - 6.0, 40.0, 42.0)),
            Some(Region::Opacity) => Some((MID + 14.0, MID - 6.0, 40.0, 42.0)),
            _ => None,
        };
        if let Some((x, y, w, h)) = rect {
            rounded_rect(cx, x, y, w, h, 8.0);
            set_fg(alpha);
            let _ = cx.fill();
        }
        if region == Some(Region::Color) && active_color.is_some() {
            cx.new_path();
            cx.arc(MID, MID, COLOR_RADIUS + 3.0, 0.0, std::f64::consts::TAU);
            set_fg(alpha * 4.0);
            cx.set_line_width(2.0);
            let _ = cx.stroke();
        }
    }

    // Signs for the properties: two lines for the size, a wave for the smoothing, a half disc for the opacity.
    set_fg(0.85);
    cx.set_line_width(1.6);
    let (wx, wy) = (MID - 26.0, MID - 37.0);
    for dy in [-2.0, 2.0] {
        cx.move_to(wx - 6.0, wy + dy);
        cx.line_to(wx + 6.0, wy + dy);
    }
    let _ = cx.stroke();
    let (sx, sy) = (MID - 34.0, MID + 8.0);
    cx.move_to(sx - 8.0, sy);
    for k in 0..=16 {
        let t = f64::from(k) / 16.0;
        let x = sx - 8.0 + 16.0 * t;
        let y = sy - 4.0 * (t * std::f64::consts::TAU * 1.5).sin() * (1.0 - t);
        cx.line_to(x, y);
    }
    let _ = cx.stroke();
    let (ox, oy) = (MID + 34.0, MID + 8.0);
    cx.new_path();
    cx.arc(ox, oy, 7.0, 0.0, std::f64::consts::TAU);
    let _ = cx.stroke();
    cx.new_path();
    cx.arc(
        ox,
        oy,
        7.0,
        -std::f64::consts::FRAC_PI_2,
        std::f64::consts::FRAC_PI_2,
    );
    cx.close_path();
    let _ = cx.fill();
}

/// The colour a slot's tool and size are shown in.
fn slot_ink(slot: &SlotView, active: bool) -> gdk::RGBA {
    let dark = gdk::RGBA::new(0.12, 0.12, 0.12, 1.0);
    match (slot.color, active) {
        // On the filled wedge, in a colour that can be seen on it.
        (Some(color), true) if luminance(&color) > 0.6 => dark,
        (_, true) => gdk::RGBA::WHITE,
        (Some(c), false) => {
            // Very light colours would not be seen on the wheel.
            let k = if luminance(&c) > 0.85 { 0.6 } else { 1.0 };
            gdk::RGBA::new((c.r * k) as f32, (c.g * k) as f32, (c.b * k) as f32, 1.0)
        }
        (None, false) => dark,
    }
}

fn draw_slot_contents(area: &DrawingArea, cx: &cairo::Context, state: &mut WheelState) {
    const ICON_SIZE: f64 = 20.0;
    let theme = IconTheme::for_display(&area.display());
    let scale = area.scale_factor();
    cx.select_font_face("Sans", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
    cx.set_font_size(9.0);
    for index in 0..state.slots.len() {
        let slot = state.slots[index].clone();
        let ink = slot_ink(&slot, index == state.active);
        let (icon_name, _) = kind_icon_and_name(slot.kind);
        let paintable = state
            .icons
            .entry(icon_name)
            .or_insert_with(|| {
                theme.lookup_icon(
                    icon_name,
                    &[],
                    ICON_SIZE as i32,
                    scale,
                    TextDirection::None,
                    IconLookupFlags::FORCE_SYMBOLIC,
                )
            })
            .clone();
        let (x, y) = polar(slot_mid(index), 85.0);
        let snapshot = gtk4::Snapshot::new();
        paintable.snapshot_symbolic(&snapshot, ICON_SIZE, ICON_SIZE, &[ink]);
        if let Some(node) = snapshot.to_node() {
            cx.save().ok();
            cx.translate(x - ICON_SIZE * 0.5, y - ICON_SIZE * 0.5);
            node.draw(cx);
            cx.restore().ok();
        }
        if let Some(width) = slot.width {
            let text = format_size(width);
            let (tx, ty) = polar(slot_mid(index), 104.0);
            if let Ok(extents) = cx.text_extents(&text) {
                cx.move_to(
                    tx - extents.width() * 0.5 - extents.x_bearing(),
                    ty - extents.height() * 0.5 - extents.y_bearing(),
                );
                cx.set_source_rgba(
                    f64::from(ink.red()),
                    f64::from(ink.green()),
                    f64::from(ink.blue()),
                    1.0,
                );
                let _ = cx.show_text(&text);
            }
        }
    }
}

fn rounded_rect(cx: &cairo::Context, x: f64, y: f64, w: f64, h: f64, r: f64) {
    use std::f64::consts::{FRAC_PI_2, PI};
    cx.new_path();
    cx.arc(x + w - r, y + r, r, -FRAC_PI_2, 0.0);
    cx.arc(x + w - r, y + h - r, r, 0.0, FRAC_PI_2);
    cx.arc(x + r, y + h - r, r, FRAC_PI_2, PI);
    cx.arc(x + r, y + r, r, PI, PI + FRAC_PI_2);
    cx.close_path();
}

/// The icon and the name a kind of tool is shown with.
fn kind_icon_and_name(kind: ToolSlotKind) -> (&'static str, String) {
    match kind {
        ToolSlotKind::Marker => ("pen-brush-style-marker-symbolic", gettext("Marker")),
        ToolSlotKind::Pen => ("pen-brush-style-solid-symbolic", gettext("Pen")),
        ToolSlotKind::TexturedPen => ("pen-brush-style-textured-symbolic", gettext("Textured Pen")),
        ToolSlotKind::Pencil => ("pen-brush-symbolic", gettext("Pencil")),
        ToolSlotKind::Charcoal => ("pen-brush-style-stamp-symbolic", gettext("Charcoal")),
        ToolSlotKind::Airbrush => ("pen-brush-style-stamp-symbolic", gettext("Airbrush")),
        ToolSlotKind::Mask => ("pen-brush-mask-symbolic", gettext("Mask")),
        ToolSlotKind::Shaper => ("pen-shaper-symbolic", gettext("Shapes")),
        ToolSlotKind::Typewriter => ("pen-typewriter-symbolic", gettext("Text")),
        ToolSlotKind::Eraser => ("pen-eraser-symbolic", gettext("Eraser")),
        ToolSlotKind::Selector => ("pen-selector-symbolic", gettext("Selector")),
        ToolSlotKind::Tools => ("pen-tools-symbolic", gettext("Tools")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions_of_the_wheel() {
        assert_eq!(region_at(MID, MID), Some(Region::Color));
        assert_eq!(region_at(MID, MID - 40.0), Some(Region::Width));
        assert_eq!(region_at(MID - 35.0, MID + 20.0), Some(Region::Smoothness));
        assert_eq!(region_at(MID + 35.0, MID + 20.0), Some(Region::Opacity));
        // Each slot at its middle.
        for index in 0..ToolSlots::COUNT {
            let (x, y) = polar(slot_mid(index), 88.0);
            assert_eq!(region_at(x, y), Some(Region::Slot(index)));
        }
        // The second slot is at the top.
        assert_eq!(region_at(MID, MID - 90.0), Some(Region::Slot(1)));
        // The gap on the left belongs to undo and redo, the corners to nothing.
        assert_eq!(region_at(MID - 90.0, MID), None);
        assert_eq!(region_at(2.0, 2.0), None);
    }

    #[test]
    fn sizes_are_short() {
        assert_eq!(format_size(6.81), "6.8");
        assert_eq!(format_size(34.2), "34");
    }
}
