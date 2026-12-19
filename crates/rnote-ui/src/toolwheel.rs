//! The tool wheel: a round overlay with the tool slots around the colour of the current tool.

// Imports
use crate::RnAppWindow;
use gettextrs::gettext;
use gtk4::{Align, DrawingArea, Fixed, ToggleButton, gdk, glib, glib::clone, prelude::*};
use rnote_engine::ext::GdkRGBAExt;
use rnote_engine::pens::PenStyle;
use rnote_engine::pens::pensconfig::{ToolSlotKind, ToolSlots};
use std::cell::Cell;
use std::rc::Rc;

/// The tool wheel.
#[derive(Debug, Clone)]
pub(crate) struct ToolWheel {
    root: Fixed,
    slot_buttons: Vec<ToggleButton>,
    center: DrawingArea,
    /// The colour of the current tool, if it draws.
    color: Rc<Cell<Option<gdk::RGBA>>>,
    /// The slot that is active.
    active: Rc<Cell<usize>>,
    /// Set while the buttons are changed to show the state, so that this is not taken for a click.
    updating: Rc<Cell<bool>>,
    /// Whether the wheel is shown where the pointer was instead of in its corner.
    floating: Rc<Cell<bool>>,
    /// Whether the wheel is shown in its corner.
    docked_visible: Rc<Cell<bool>>,
}

impl ToolWheel {
    /// The diameter of the wheel.
    const DIAMETER: i32 = 228;
    /// The size of a slot button.
    const BUTTON_SIZE: i32 = 46;
    /// The distance of the centres of the slot buttons from the centre of the wheel.
    const SLOT_RADIUS: f64 = 84.0;
    /// The size of the area in the centre.
    const CENTER_SIZE: i32 = 68;
    /// The distance to the edges of the canvas when the wheel is in its corner.
    const MARGIN: i32 = 18;

    pub(crate) fn new() -> Self {
        let root = Fixed::builder()
            .width_request(Self::DIAMETER)
            .height_request(Self::DIAMETER)
            .halign(Align::Start)
            .valign(Align::End)
            .margin_start(Self::MARGIN)
            .margin_end(Self::MARGIN)
            .margin_top(Self::MARGIN)
            .margin_bottom(Self::MARGIN)
            .css_classes(["toolwheel"])
            .build();

        let middle = f64::from(Self::DIAMETER) * 0.5;
        let slot_buttons: Vec<ToggleButton> = (0..ToolSlots::COUNT)
            .map(|index| {
                let button = ToggleButton::builder()
                    .width_request(Self::BUTTON_SIZE)
                    .height_request(Self::BUTTON_SIZE)
                    .css_classes(["circular", "flat", "toolwheel_slot"])
                    .build();
                // The first slot is at the top, the others follow clockwise.
                let angle = std::f64::consts::TAU * index as f64 / ToolSlots::COUNT as f64;
                let half = f64::from(Self::BUTTON_SIZE) * 0.5;
                root.put(
                    &button,
                    middle + Self::SLOT_RADIUS * angle.sin() - half,
                    middle - Self::SLOT_RADIUS * angle.cos() - half,
                );
                button
            })
            .collect();
        for button in slot_buttons.iter().skip(1) {
            button.set_group(slot_buttons.first());
        }

        let color = Rc::new(Cell::new(None::<gdk::RGBA>));
        let center = DrawingArea::builder()
            .content_width(Self::CENTER_SIZE)
            .content_height(Self::CENTER_SIZE)
            .can_target(false)
            .build();
        center.set_draw_func(clone!(
            #[strong]
            color,
            move |area, cx, width, height| {
                let (cx_mid, cy_mid) = (f64::from(width) * 0.5, f64::from(height) * 0.5);
                let radius = f64::from(width.min(height)) * 0.5 - 3.0;
                cx.arc(cx_mid, cy_mid, radius, 0.0, std::f64::consts::TAU);
                if let Some(color) = color.get() {
                    cx.set_source_rgba(
                        f64::from(color.red()),
                        f64::from(color.green()),
                        f64::from(color.blue()),
                        f64::from(color.alpha()),
                    );
                    let _ = cx.fill_preserve();
                }
                // The outline, so that a colour like the background can still be seen.
                let outline = area.color();
                cx.set_source_rgba(
                    f64::from(outline.red()),
                    f64::from(outline.green()),
                    f64::from(outline.blue()),
                    0.35,
                );
                cx.set_line_width(1.5);
                let _ = cx.stroke();
            }
        ));
        let center_offset = middle - f64::from(Self::CENTER_SIZE) * 0.5;
        root.put(&center, center_offset, center_offset);

        Self {
            root,
            slot_buttons,
            center,
            color,
            active: Rc::new(Cell::new(0)),
            updating: Rc::new(Cell::new(false)),
            floating: Rc::new(Cell::new(false)),
            docked_visible: Rc::new(Cell::new(true)),
        }
    }

    pub(crate) fn widget(&self) -> &Fixed {
        &self.root
    }

    pub(crate) fn init(&self, appwindow: &RnAppWindow) {
        for (index, button) in self.slot_buttons.iter().enumerate() {
            button.connect_clicked(clone!(
                #[weak]
                appwindow,
                #[strong(rename_to=wheel)]
                self,
                move |_| {
                    if wheel.updating.get() {
                        return;
                    }
                    if wheel.active.get() == index {
                        // The tool is in use already: its settings are opened instead.
                        wheel.configure_active_tool(&appwindow);
                    } else {
                        gio_activate(&appwindow, "tool-slot", index as i32);
                    }
                    // A wheel that was called to the pointer has done its job.
                    if wheel.floating.get() {
                        wheel.set_floating(None, &appwindow);
                    }
                }
            ));
        }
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
        self.updating.set(true);
        for (index, (button, slot)) in self.slot_buttons.iter().zip(&slots.slots).enumerate() {
            let (icon, name) = kind_icon_and_name(slot.kind());
            button.set_icon_name(icon);
            button.set_tooltip_text(Some(&format!(
                "{} {}: {}",
                gettext("Tool"),
                index + 1,
                name
            )));
            button.set_active(index == slots.active);
        }
        self.updating.set(false);
        self.active.set(slots.active);
        self.set_color(
            slots
                .slots
                .get(slots.active)
                .and_then(|slot| slot.color())
                .map(gdk::RGBA::from_compose_color),
        );
    }

    /// Shows the colour of the current tool in the centre.
    pub(crate) fn set_color(&self, color: Option<gdk::RGBA>) {
        self.color.set(color);
        self.center.queue_draw();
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

    pub(crate) fn is_floating(&self) -> bool {
        self.floating.get()
    }

    /// Shows the wheel around the position (in the coordinates of the overlay it is in), or puts it back into
    /// its corner with `None`.
    pub(crate) fn set_floating(&self, pos: Option<(f64, f64)>, appwindow: &RnAppWindow) {
        match pos {
            Some((x, y)) => {
                let (width, height) = self
                    .root
                    .parent()
                    .map(|parent| (parent.width(), parent.height()))
                    .unwrap_or((Self::DIAMETER, Self::DIAMETER));
                let half = f64::from(Self::DIAMETER) * 0.5;
                // Inside the overlay as a whole.
                let place = |pos: f64, size: i32| -> i32 {
                    let max = f64::from((size - Self::DIAMETER).max(0));
                    (pos - half).clamp(0.0, max).round() as i32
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

    /// Puts the wheel into its corner: on the side away from the sidebar.
    pub(crate) fn dock(&self, righthanded: bool) {
        if self.floating.get() {
            return;
        }
        self.root.set_halign(if righthanded {
            Align::Start
        } else {
            Align::End
        });
        self.root.set_valign(Align::End);
        self.root.set_margin_start(Self::MARGIN);
        self.root.set_margin_end(Self::MARGIN);
        self.root.set_margin_top(Self::MARGIN);
        self.root.set_margin_bottom(Self::MARGIN);
    }
}

/// Activates an action of the window that takes a number.
fn gio_activate(appwindow: &RnAppWindow, action: &str, target: i32) {
    gtk4::gio::prelude::ActionGroupExt::activate_action(
        appwindow,
        action,
        Some(&target.to_variant()),
    );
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
