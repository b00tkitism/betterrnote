//! The colour panel of the tool wheel.
//!
//! Made to be used with a stylus as well as a mouse: a large field of saturation and brightness, a tall hue bar, an
//! opacity bar, swatches that set a colour with one tap (a fixed palette and the colours used last) and the colour
//! as hex. Every control can be dragged, and the colour changes while dragging.

// Imports
use gettextrs::gettext;
use gtk4::{
    Align, Box as GtkBox, DrawingArea, Entry, GestureDrag, Label, Orientation, cairo, gdk,
    glib::clone, prelude::*,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A colour as hue (0..1), saturation, value (brightness) and alpha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Hsva {
    pub(crate) h: f64,
    pub(crate) s: f64,
    pub(crate) v: f64,
    pub(crate) a: f64,
}

impl Hsva {
    pub(crate) fn from_rgba(r: f64, g: f64, b: f64, a: f64) -> Self {
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        let h = if d <= f64::EPSILON {
            0.0
        } else if max == r {
            ((g - b) / d).rem_euclid(6.0) / 6.0
        } else if max == g {
            ((b - r) / d + 2.0) / 6.0
        } else {
            ((r - g) / d + 4.0) / 6.0
        };
        let s = if max <= f64::EPSILON { 0.0 } else { d / max };
        Self { h, s, v: max, a }
    }

    pub(crate) fn to_rgb(self) -> (f64, f64, f64) {
        let c = self.v * self.s;
        let hp = self.h.rem_euclid(1.0) * 6.0;
        let x = c * (1.0 - (hp.rem_euclid(2.0) - 1.0).abs());
        let (r, g, b) = match hp as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = self.v - c;
        (r + m, g + m, b + m)
    }

    fn to_gdk(self) -> gdk::RGBA {
        let (r, g, b) = self.to_rgb();
        gdk::RGBA::new(r as f32, g as f32, b as f32, self.a as f32)
    }

    fn from_gdk(color: &gdk::RGBA) -> Self {
        Self::from_rgba(
            f64::from(color.red()),
            f64::from(color.green()),
            f64::from(color.blue()),
            f64::from(color.alpha()),
        )
    }
}

/// The colour as `#rrggbb`, or `#rrggbbaa` when it is not opaque.
pub(crate) fn to_hex(color: &gdk::RGBA) -> String {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let rgb = format!(
        "#{:02x}{:02x}{:02x}",
        byte(color.red()),
        byte(color.green()),
        byte(color.blue())
    );
    if byte(color.alpha()) == 255 {
        rgb
    } else {
        format!("{rgb}{:02x}", byte(color.alpha()))
    }
}

/// Reads `#rgb`, `#rrggbb` or `#rrggbbaa`, with or without the `#`.
pub(crate) fn parse_hex(text: &str) -> Option<gdk::RGBA> {
    let text = text.trim().trim_start_matches('#');
    let digits: Vec<u8> = text
        .chars()
        .map(|c| c.to_digit(16).map(|d| d as u8))
        .collect::<Option<_>>()?;
    let pairs = |d: &[u8]| -> Vec<f32> {
        d.chunks(2)
            .map(|p| f32::from(p[0] * 16 + p[1]) / 255.0)
            .collect()
    };
    let v: Vec<f32> = match digits.len() {
        3 => digits
            .iter()
            .map(|d| f32::from(d * 17) / 255.0)
            .chain([1.0])
            .collect(),
        6 => pairs(&digits).into_iter().chain([1.0]).collect(),
        8 => pairs(&digits),
        _ => return None,
    };
    Some(gdk::RGBA::new(v[0], v[1], v[2], v[3]))
}

/// The fixed palette: neutrals, then the hues around the circle, then some earthy and dark tones.
const PALETTE: [u32; 24] = [
    0x000000, 0x3d3d3d, 0x7a7a7a, 0xb8b8b8, 0xe6e6e6, 0xffffff, //
    0xe01b24, 0xff7800, 0xf6d32d, 0x8ff0a4, 0x33d17a, 0x26a269, //
    0x2ec27e, 0x00a5b8, 0x62a0ea, 0x1c71d8, 0x5e3ce0, 0x9141ac, //
    0xc061cb, 0xf66151, 0x986a44, 0xcdab8f, 0x1a5fb4, 0x63452c,
];

/// How many recent colours are kept.
const RECENT_MAX: usize = 8;

type Listeners = Rc<RefCell<Vec<Box<dyn Fn(gdk::RGBA)>>>>;

#[derive(Clone)]
pub(crate) struct ColorWheel {
    root: GtkBox,
    field: DrawingArea,
    hue_bar: DrawingArea,
    alpha_bar: DrawingArea,
    preview: DrawingArea,
    recent_box: GtkBox,
    hex_entry: Entry,
    color: Rc<Cell<Hsva>>,
    recent: Rc<RefCell<Vec<gdk::RGBA>>>,
    listeners: Listeners,
}

impl std::fmt::Debug for ColorWheel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ColorWheel")
            .field("color", &self.color.get())
            .finish_non_exhaustive()
    }
}

/// Sizes, generous for a stylus tip.
const FIELD_W: i32 = 232;
const FIELD_H: i32 = 170;
const BAR: i32 = 28;
const SWATCH: i32 = 30;

impl ColorWheel {
    pub(crate) fn new() -> Self {
        let root = GtkBox::builder()
            .orientation(Orientation::Vertical)
            .spacing(10)
            .margin_top(8)
            .margin_bottom(8)
            .margin_start(8)
            .margin_end(8)
            .build();

        let field = DrawingArea::builder()
            .content_width(FIELD_W)
            .content_height(FIELD_H)
            .tooltip_text(gettext("Saturation and brightness"))
            .build();
        let hue_bar = DrawingArea::builder()
            .content_width(BAR)
            .content_height(FIELD_H)
            .tooltip_text(gettext("Hue"))
            .build();
        let top = GtkBox::new(Orientation::Horizontal, 10);
        top.append(&field);
        top.append(&hue_bar);
        root.append(&top);

        let alpha_bar = DrawingArea::builder()
            .content_width(FIELD_W + 10 + BAR)
            .content_height(BAR - 6)
            .tooltip_text(gettext("Opacity"))
            .build();
        root.append(&alpha_bar);

        let swatches = gtk4::Grid::builder()
            .row_spacing(4)
            .column_spacing(4)
            .halign(Align::Center)
            .build();
        root.append(&swatches);

        root.append(
            &Label::builder()
                .label(gettext("Recent"))
                .xalign(0.0)
                .css_classes(["dim-label", "caption"])
                .build(),
        );
        let recent_box = GtkBox::builder()
            .orientation(Orientation::Horizontal)
            .spacing(4)
            .height_request(SWATCH)
            .build();
        root.append(&recent_box);

        let bottom = GtkBox::new(Orientation::Horizontal, 8);
        let preview = DrawingArea::builder()
            .content_width(48)
            .content_height(SWATCH)
            .build();
        bottom.append(&preview);
        let hex_entry = Entry::builder()
            .hexpand(true)
            .width_chars(10)
            .tooltip_text(gettext("The colour as hex, #rrggbb or #rrggbbaa"))
            .build();
        bottom.append(&hex_entry);
        root.append(&bottom);

        let wheel = Self {
            root,
            field,
            hue_bar,
            alpha_bar,
            preview,
            recent_box,
            hex_entry,
            color: Rc::new(Cell::new(Hsva {
                h: 0.0,
                s: 0.0,
                v: 0.0,
                a: 1.0,
            })),
            recent: Rc::new(RefCell::new(Vec::new())),
            listeners: Rc::new(RefCell::new(Vec::new())),
        };
        for (i, rgb) in PALETTE.iter().enumerate() {
            let color = gdk::RGBA::new(
                ((rgb >> 16) & 0xff) as f32 / 255.0,
                ((rgb >> 8) & 0xff) as f32 / 255.0,
                (rgb & 0xff) as f32 / 255.0,
                1.0,
            );
            swatches.attach(&wheel.swatch(color), (i % 8) as i32, (i / 8) as i32, 1, 1);
        }
        wheel.setup();
        wheel
    }

    pub(crate) fn widget(&self) -> &GtkBox {
        &self.root
    }

    /// Called with the new colour when the user changes it.
    pub(crate) fn connect_changed(&self, f: impl Fn(gdk::RGBA) + 'static) {
        self.listeners.borrow_mut().push(Box::new(f));
    }

    /// Shows a colour, without calling the listeners.
    pub(crate) fn set_color(&self, color: &gdk::RGBA) {
        let mut hsva = Hsva::from_gdk(color);
        // Grey has no hue of its own: keep the one there was, so that the hue bar does not jump.
        if hsva.s <= f64::EPSILON {
            hsva.h = self.color.get().h;
        }
        self.color.set(hsva);
        self.show_color();
    }

    /// Remembers the colour as used, at the front of the recent ones.
    pub(crate) fn remember_color(&self) {
        let color = self.color.get().to_gdk();
        {
            let mut recent = self.recent.borrow_mut();
            recent.retain(|c| to_hex(c) != to_hex(&color));
            recent.insert(0, color);
            recent.truncate(RECENT_MAX);
        }
        self.refresh_recent();
    }

    fn refresh_recent(&self) {
        while let Some(child) = self.recent_box.first_child() {
            self.recent_box.remove(&child);
        }
        for color in self.recent.borrow().iter() {
            self.recent_box.append(&self.swatch(*color));
        }
    }

    fn show_color(&self) {
        let color = self.color.get().to_gdk();
        if !self.hex_entry.has_focus() {
            self.hex_entry.set_text(&to_hex(&color));
        }
        self.hex_entry.remove_css_class("error");
        self.field.queue_draw();
        self.hue_bar.queue_draw();
        self.alpha_bar.queue_draw();
        self.preview.queue_draw();
    }

    /// The user changed the colour.
    fn changed(&self, hsva: Hsva) {
        if hsva == self.color.get() {
            return;
        }
        self.color.set(hsva);
        self.show_color();
        let color = hsva.to_gdk();
        for listener in self.listeners.borrow().iter() {
            listener(color);
        }
    }

    /// A round button that sets a colour with one tap.
    fn swatch(&self, color: gdk::RGBA) -> gtk4::Button {
        let area = DrawingArea::builder()
            .content_width(SWATCH - 6)
            .content_height(SWATCH - 6)
            .can_target(false)
            .build();
        area.set_draw_func(move |_, cx, w, h| {
            let r = f64::from(w.min(h)) * 0.5;
            cx.arc(r, r, r - 1.0, 0.0, std::f64::consts::TAU);
            checkerboard(cx, f64::from(w), f64::from(h), 4.0);
            set_source(cx, &color);
            let _ = cx.fill_preserve();
            cx.set_source_rgba(0.0, 0.0, 0.0, 0.25);
            cx.set_line_width(1.0);
            let _ = cx.stroke();
        });
        let button = gtk4::Button::builder()
            .child(&area)
            .tooltip_text(to_hex(&color))
            .css_classes(["flat", "circular", "colorwheel_swatch"])
            .build();
        button.connect_clicked(clone!(
            #[strong(rename_to=wheel)]
            self,
            move |_| {
                let mut hsva = Hsva::from_gdk(&color);
                if hsva.s <= f64::EPSILON {
                    hsva.h = wheel.color.get().h;
                }
                wheel.changed(hsva);
                wheel.remember_color();
            }
        ));
        button
    }

    /// Lets a drawing area be pressed and dragged to set a part of the colour from the position.
    fn draggable(&self, area: &DrawingArea, pick: impl Fn(&Self, f64, f64, f64, f64) + 'static) {
        let pick = Rc::new(pick);
        let drag = GestureDrag::new();
        drag.connect_drag_begin(clone!(
            #[strong(rename_to=wheel)]
            self,
            #[strong]
            pick,
            move |drag, x, y| {
                let Some(area) = drag.widget() else { return };
                pick(
                    &wheel,
                    x,
                    y,
                    f64::from(area.width()),
                    f64::from(area.height()),
                );
            }
        ));
        drag.connect_drag_update(clone!(
            #[strong(rename_to=wheel)]
            self,
            #[strong]
            pick,
            move |drag, ox, oy| {
                let (Some(area), Some((x, y))) = (drag.widget(), drag.start_point()) else {
                    return;
                };
                pick(
                    &wheel,
                    x + ox,
                    y + oy,
                    f64::from(area.width()),
                    f64::from(area.height()),
                );
            }
        ));
        drag.connect_drag_end(clone!(
            #[strong(rename_to=wheel)]
            self,
            move |_, _, _| wheel.remember_color()
        ));
        area.add_controller(drag);
        area.set_cursor_from_name(Some("crosshair"));
    }

    fn setup(&self) {
        let color = self.color.clone();
        self.field.set_draw_func(clone!(
            #[strong]
            color,
            move |_, cx, w, h| draw_field(cx, f64::from(w), f64::from(h), color.get())
        ));
        self.hue_bar.set_draw_func(clone!(
            #[strong]
            color,
            move |_, cx, w, h| draw_hue_bar(cx, f64::from(w), f64::from(h), color.get())
        ));
        self.alpha_bar.set_draw_func(clone!(
            #[strong]
            color,
            move |_, cx, w, h| draw_alpha_bar(cx, f64::from(w), f64::from(h), color.get())
        ));
        self.preview.set_draw_func(clone!(
            #[strong]
            color,
            move |_, cx, w, h| {
                let (w, h) = (f64::from(w), f64::from(h));
                rounded_rect(cx, 0.5, 0.5, w - 1.0, h - 1.0, 6.0);
                checkerboard(cx, w, h, 5.0);
                set_source(cx, &color.get().to_gdk());
                let _ = cx.fill_preserve();
                cx.set_source_rgba(0.0, 0.0, 0.0, 0.25);
                cx.set_line_width(1.0);
                let _ = cx.stroke();
            }
        ));

        self.draggable(&self.field, |wheel, x, y, w, h| {
            let mut hsva = wheel.color.get();
            hsva.s = (x / w).clamp(0.0, 1.0);
            hsva.v = (1.0 - y / h).clamp(0.0, 1.0);
            wheel.changed(hsva);
        });
        self.draggable(&self.hue_bar, |wheel, _, y, _, h| {
            let mut hsva = wheel.color.get();
            hsva.h = (y / h).clamp(0.0, 0.999);
            // A grey becomes a colour when a hue is picked: otherwise picking a hue would change nothing.
            if hsva.s <= f64::EPSILON {
                hsva.s = 1.0;
                hsva.v = hsva.v.max(0.5);
            }
            wheel.changed(hsva);
        });
        self.draggable(&self.alpha_bar, |wheel, x, _, w, _| {
            let mut hsva = wheel.color.get();
            // Not fully transparent: the tool would draw nothing.
            hsva.a = (x / w).clamp(0.01, 1.0);
            wheel.changed(hsva);
        });

        self.hex_entry.connect_activate(clone!(
            #[strong(rename_to=wheel)]
            self,
            move |entry| match parse_hex(&entry.text()) {
                Some(color) => {
                    let mut hsva = Hsva::from_gdk(&color);
                    if hsva.s <= f64::EPSILON {
                        hsva.h = wheel.color.get().h;
                    }
                    wheel.changed(hsva);
                    wheel.remember_color();
                    entry.set_text(&to_hex(&color));
                }
                None => entry.add_css_class("error"),
            }
        ));
    }
}

fn set_source(cx: &cairo::Context, color: &gdk::RGBA) {
    cx.set_source_rgba(
        f64::from(color.red()),
        f64::from(color.green()),
        f64::from(color.blue()),
        f64::from(color.alpha()),
    );
}

/// Fills the current path with a checkerboard, to show transparency. The path is kept.
fn checkerboard(cx: &cairo::Context, w: f64, h: f64, cell: f64) {
    let path = cx.copy_path();
    cx.save().ok();
    cx.clip();
    let cols = (w / cell).ceil() as i32;
    let rows = (h / cell).ceil() as i32;
    for i in 0..cols {
        for j in 0..rows {
            let shade = if (i + j) % 2 == 0 { 0.95 } else { 0.78 };
            cx.set_source_rgb(shade, shade, shade);
            cx.rectangle(f64::from(i) * cell, f64::from(j) * cell, cell, cell);
            let _ = cx.fill();
        }
    }
    cx.restore().ok();
    if let Ok(path) = path {
        cx.new_path();
        cx.append_path(&path);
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

/// A ring marker that can be seen on any colour.
fn marker(cx: &cairo::Context, x: f64, y: f64, radius: f64) {
    cx.new_path();
    cx.arc(x, y, radius, 0.0, std::f64::consts::TAU);
    cx.set_source_rgb(1.0, 1.0, 1.0);
    cx.set_line_width(3.0);
    let _ = cx.stroke_preserve();
    cx.set_source_rgba(0.0, 0.0, 0.0, 0.6);
    cx.set_line_width(1.0);
    let _ = cx.stroke();
}

/// Saturation from left to right, brightness from bottom to top, for the hue.
fn draw_field(cx: &cairo::Context, w: f64, h: f64, color: Hsva) {
    rounded_rect(cx, 0.0, 0.0, w, h, 8.0);
    cx.save().ok();
    cx.clip();
    let (r, g, b) = Hsva {
        s: 1.0,
        v: 1.0,
        ..color
    }
    .to_rgb();
    // White to the hue, then black from the bottom over it.
    let across = cairo::LinearGradient::new(0.0, 0.0, w, 0.0);
    across.add_color_stop_rgb(0.0, 1.0, 1.0, 1.0);
    across.add_color_stop_rgb(1.0, r, g, b);
    let _ = cx.set_source(&across);
    let _ = cx.paint();
    let down = cairo::LinearGradient::new(0.0, 0.0, 0.0, h);
    down.add_color_stop_rgba(0.0, 0.0, 0.0, 0.0, 0.0);
    down.add_color_stop_rgba(1.0, 0.0, 0.0, 0.0, 1.0);
    let _ = cx.set_source(&down);
    let _ = cx.paint();
    cx.restore().ok();
    marker(cx, color.s * w, (1.0 - color.v) * h, 7.0);
}

fn draw_hue_bar(cx: &cairo::Context, w: f64, h: f64, color: Hsva) {
    rounded_rect(cx, 0.0, 0.0, w, h, 8.0);
    let gradient = cairo::LinearGradient::new(0.0, 0.0, 0.0, h);
    for i in 0..=12 {
        let t = f64::from(i) / 12.0;
        let (r, g, b) = Hsva {
            h: t.min(0.9999),
            s: 1.0,
            v: 1.0,
            a: 1.0,
        }
        .to_rgb();
        gradient.add_color_stop_rgb(t, r, g, b);
    }
    let _ = cx.set_source(&gradient);
    let _ = cx.fill();
    marker(cx, w * 0.5, color.h * h, 7.0);
}

fn draw_alpha_bar(cx: &cairo::Context, w: f64, h: f64, color: Hsva) {
    rounded_rect(cx, 0.0, 0.0, w, h, h * 0.5);
    checkerboard(cx, w, h, 6.0);
    let (r, g, b) = color.to_rgb();
    let gradient = cairo::LinearGradient::new(0.0, 0.0, w, 0.0);
    gradient.add_color_stop_rgba(0.0, r, g, b, 0.0);
    gradient.add_color_stop_rgba(1.0, r, g, b, 1.0);
    let _ = cx.set_source(&gradient);
    let _ = cx.fill();
    marker(cx, color.a * w, h * 0.5, 7.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_round_trips_through_rgb() {
        for (r, g, b) in [
            (1.0, 0.0, 0.0),
            (0.2, 0.6, 0.3),
            (0.75, 0.31, 0.47),
            (0.0, 0.0, 1.0),
            (0.5, 0.5, 0.5),
            (1.0, 1.0, 1.0),
            (0.0, 0.0, 0.0),
        ] {
            let (r2, g2, b2) = Hsva::from_rgba(r, g, b, 1.0).to_rgb();
            assert!((r - r2).abs() < 1e-9 && (g - g2).abs() < 1e-9 && (b - b2).abs() < 1e-9);
        }
        let red = Hsva::from_rgba(1.0, 0.0, 0.0, 1.0);
        assert_eq!((red.h, red.s, red.v), (0.0, 1.0, 1.0));
        let blue = Hsva::from_rgba(0.0, 0.0, 1.0, 1.0);
        assert!((blue.h - 2.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn hex_is_written_and_read() {
        let color = gdk::RGBA::new(1.0, 0.5, 0.0, 1.0);
        assert_eq!(to_hex(&color), "#ff8000");
        assert_eq!(to_hex(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.5)), "#00000080");
        assert_eq!(
            parse_hex("#ff8000"),
            Some(gdk::RGBA::new(1.0, 128.0 / 255.0, 0.0, 1.0))
        );
        assert_eq!(parse_hex("fff"), Some(gdk::RGBA::new(1.0, 1.0, 1.0, 1.0)));
        assert_eq!(
            parse_hex("#00000080").map(|c| c.alpha()),
            Some(128.0 / 255.0)
        );
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(parse_hex("#gg0000"), None);
    }

    #[test]
    fn the_palette_has_no_repeats() {
        let mut seen = std::collections::HashSet::new();
        assert!(PALETTE.iter().all(|c| seen.insert(*c)));
    }
}
