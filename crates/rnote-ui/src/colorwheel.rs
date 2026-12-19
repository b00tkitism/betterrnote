//! A colour wheel: a hue ring around a square of saturation and lightness, sliders for red, green and blue, the
//! opacity and the colour as hex.

// Imports
use gettextrs::gettext;
use gtk4::{
    Align, Box as GtkBox, DrawingArea, Entry, GestureDrag, Label, Orientation, Scale, Stack,
    StackSwitcher, cairo, gdk, glib::clone, prelude::*,
};
use std::cell::{Cell, RefCell};
use std::f64::consts::TAU;
use std::rc::Rc;

/// A colour as hue (0..1), saturation, lightness and alpha.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Hsla {
    pub(crate) h: f64,
    pub(crate) s: f64,
    pub(crate) l: f64,
    pub(crate) a: f64,
}

impl Hsla {
    pub(crate) fn from_rgba(r: f64, g: f64, b: f64, a: f64) -> Self {
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) * 0.5;
        let d = max - min;
        if d <= f64::EPSILON {
            return Self {
                h: 0.0,
                s: 0.0,
                l,
                a,
            };
        }
        let s = d / (1.0 - (2.0 * l - 1.0).abs());
        let h = if max == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        } / 6.0;
        Self {
            h,
            s: s.clamp(0.0, 1.0),
            l,
            a,
        }
    }

    pub(crate) fn to_rgb(self) -> (f64, f64, f64) {
        let c = (1.0 - (2.0 * self.l - 1.0).abs()) * self.s;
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
        let m = self.l - c * 0.5;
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
    let v = match digits.len() {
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

type Listeners = Rc<RefCell<Vec<Box<dyn Fn(gdk::RGBA)>>>>;

/// What a drag on the wheel changes.
#[derive(Debug, Clone, Copy, PartialEq)]
enum DragTarget {
    Hue,
    SaturationLightness,
}

#[derive(Clone)]
pub(crate) struct ColorWheel {
    root: GtkBox,
    area: DrawingArea,
    rgb_scales: [Scale; 3],
    opacity_scale: Scale,
    hex_entry: Entry,
    color: Rc<Cell<Hsla>>,
    /// Set while the controls are changed to show the colour, so that this is not taken for a change.
    updating: Rc<Cell<bool>>,
    listeners: Listeners,
}

impl std::fmt::Debug for ColorWheel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ColorWheel")
            .field("color", &self.color.get())
            .finish_non_exhaustive()
    }
}

impl ColorWheel {
    const SIZE: i32 = 232;
    const RING_OUTER: f64 = 114.0;
    const RING_INNER: f64 = 92.0;
    /// Half the side of the square.
    const SQUARE: f64 = 60.0;

    pub(crate) fn new() -> Self {
        let root = GtkBox::builder()
            .orientation(Orientation::Vertical)
            .spacing(8)
            .margin_top(6)
            .margin_bottom(6)
            .margin_start(6)
            .margin_end(6)
            .build();
        let area = DrawingArea::builder()
            .content_width(Self::SIZE)
            .content_height(Self::SIZE)
            .halign(Align::Center)
            .build();

        let stack = Stack::new();
        stack.add_titled(&area, Some("wheel"), &gettext("HSL"));
        let sliders = GtkBox::new(Orientation::Vertical, 4);
        let rgb_scales = ["R", "G", "B"].map(|name| {
            let row = GtkBox::new(Orientation::Horizontal, 6);
            row.append(&Label::builder().label(name).width_chars(2).build());
            let scale = Scale::with_range(Orientation::Horizontal, 0.0, 255.0, 1.0);
            scale.set_hexpand(true);
            scale.set_draw_value(true);
            scale.set_digits(0);
            row.append(&scale);
            sliders.append(&row);
            scale
        });
        sliders.set_valign(Align::Center);
        stack.add_titled(&sliders, Some("rgb"), &gettext("RGB"));
        let switcher = StackSwitcher::builder()
            .stack(&stack)
            .halign(Align::Center)
            .build();
        root.append(&switcher);
        root.append(&stack);

        let opacity_row = GtkBox::new(Orientation::Horizontal, 6);
        opacity_row.append(&Label::new(Some(&gettext("Opacity"))));
        let opacity_scale = Scale::with_range(Orientation::Horizontal, 1.0, 100.0, 1.0);
        opacity_scale.set_hexpand(true);
        opacity_scale.set_digits(0);
        opacity_scale.set_draw_value(true);
        opacity_row.append(&opacity_scale);
        root.append(&opacity_row);

        let hex_entry = Entry::builder()
            .max_width_chars(10)
            .width_chars(10)
            .halign(Align::Center)
            .tooltip_text(gettext("The colour as hex, #rrggbb or #rrggbbaa"))
            .build();
        root.append(&hex_entry);

        let wheel = Self {
            root,
            area,
            rgb_scales,
            opacity_scale,
            hex_entry,
            color: Rc::new(Cell::new(Hsla {
                h: 0.0,
                s: 0.0,
                l: 0.0,
                a: 1.0,
            })),
            updating: Rc::new(Cell::new(false)),
            listeners: Rc::new(RefCell::new(Vec::new())),
        };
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
        let mut hsla = Hsla::from_gdk(color);
        // Grey has no hue of its own: keep the one there was, so that the ring does not jump.
        if hsla.s <= f64::EPSILON {
            hsla.h = self.color.get().h;
        }
        self.color.set(hsla);
        self.show_color();
    }

    fn show_color(&self) {
        let color = self.color.get().to_gdk();
        self.updating.set(true);
        for (scale, v) in self
            .rgb_scales
            .iter()
            .zip([color.red(), color.green(), color.blue()])
        {
            scale.set_value((f64::from(v) * 255.0).round());
        }
        self.opacity_scale
            .set_value((f64::from(color.alpha()) * 100.0).round());
        if !self.hex_entry.has_focus() {
            self.hex_entry.set_text(&to_hex(&color));
        }
        self.updating.set(false);
        self.area.queue_draw();
    }

    /// The user changed the colour.
    fn changed(&self, hsla: Hsla) {
        self.color.set(hsla);
        self.show_color();
        let color = hsla.to_gdk();
        for listener in self.listeners.borrow().iter() {
            listener(color);
        }
    }

    fn setup(&self) {
        let color = self.color.clone();
        self.area.set_draw_func(move |_, cx, width, height| {
            draw_wheel(cx, width, height, color.get());
        });

        let drag = GestureDrag::new();
        let target = Rc::new(Cell::new(None::<DragTarget>));
        let pick = clone!(
            #[strong(rename_to=wheel)]
            self,
            #[strong]
            target,
            move |x: f64, y: f64| {
                let mid = f64::from(Self::SIZE) * 0.5;
                let (dx, dy) = (x - mid, y - mid);
                let mut hsla = wheel.color.get();
                match target.get() {
                    Some(DragTarget::Hue) => {
                        // The hue starts at the top and goes clockwise.
                        hsla.h = (dx.atan2(-dy) / TAU).rem_euclid(1.0);
                    }
                    Some(DragTarget::SaturationLightness) => {
                        hsla.s = ((dx + Self::SQUARE) / (2.0 * Self::SQUARE)).clamp(0.0, 1.0);
                        hsla.l = (1.0 - (dy + Self::SQUARE) / (2.0 * Self::SQUARE)).clamp(0.0, 1.0);
                    }
                    None => return,
                }
                wheel.changed(hsla);
            }
        );
        let pick = Rc::new(pick);
        drag.connect_drag_begin(clone!(
            #[strong]
            target,
            #[strong]
            pick,
            move |_, x, y| {
                let mid = f64::from(Self::SIZE) * 0.5;
                let (dx, dy) = (x - mid, y - mid);
                let r = dx.hypot(dy);
                target.set(
                    if (Self::RING_INNER - 4.0..=Self::RING_OUTER + 4.0).contains(&r) {
                        Some(DragTarget::Hue)
                    } else if dx.abs() <= Self::SQUARE + 4.0 && dy.abs() <= Self::SQUARE + 4.0 {
                        Some(DragTarget::SaturationLightness)
                    } else {
                        None
                    },
                );
                pick(x, y);
            }
        ));
        drag.connect_drag_update(clone!(
            #[strong]
            pick,
            move |drag, ox, oy| {
                if let Some((x, y)) = drag.start_point() {
                    pick(x + ox, y + oy);
                }
            }
        ));
        drag.connect_drag_end(clone!(
            #[strong]
            target,
            move |_, _, _| target.set(None)
        ));
        self.area.add_controller(drag);

        for scale in &self.rgb_scales {
            scale.connect_value_changed(clone!(
                #[strong(rename_to=wheel)]
                self,
                move |_| {
                    if wheel.updating.get() {
                        return;
                    }
                    let [r, g, b] = wheel.rgb_scales.each_ref().map(|s| s.value() / 255.0);
                    let mut hsla = Hsla::from_rgba(r, g, b, wheel.color.get().a);
                    if hsla.s <= f64::EPSILON {
                        hsla.h = wheel.color.get().h;
                    }
                    wheel.changed(hsla);
                }
            ));
        }
        self.opacity_scale.connect_value_changed(clone!(
            #[strong(rename_to=wheel)]
            self,
            move |scale| {
                if wheel.updating.get() {
                    return;
                }
                let mut hsla = wheel.color.get();
                hsla.a = scale.value() / 100.0;
                wheel.changed(hsla);
            }
        ));
        self.hex_entry.connect_activate(clone!(
            #[strong(rename_to=wheel)]
            self,
            move |entry| match parse_hex(&entry.text()) {
                Some(color) => {
                    entry.remove_css_class("error");
                    let mut hsla = Hsla::from_gdk(&color);
                    if hsla.s <= f64::EPSILON {
                        hsla.h = wheel.color.get().h;
                    }
                    wheel.changed(hsla);
                    entry.set_text(&to_hex(&color));
                }
                None => entry.add_css_class("error"),
            }
        ));
    }
}

fn draw_wheel(cx: &cairo::Context, width: i32, height: i32, color: Hsla) {
    let mid_x = f64::from(width) * 0.5;
    let mid_y = f64::from(height) * 0.5;

    // The hue ring, in small steps.
    let steps = 180;
    for i in 0..steps {
        let h0 = f64::from(i) / f64::from(steps);
        let h1 = f64::from(i + 1) / f64::from(steps);
        let (r, g, b) = Hsla {
            h: (h0 + h1) * 0.5,
            s: 1.0,
            l: 0.5,
            a: 1.0,
        }
        .to_rgb();
        cx.set_source_rgb(r, g, b);
        // Hue 0 at the top, clockwise; a little overlap so that there are no seams.
        let a0 = h0 * TAU - TAU / 4.0 - 0.004;
        let a1 = h1 * TAU - TAU / 4.0 + 0.004;
        cx.new_path();
        cx.arc(mid_x, mid_y, ColorWheel::RING_OUTER, a0, a1);
        cx.arc_negative(mid_x, mid_y, ColorWheel::RING_INNER, a1, a0);
        cx.close_path();
        let _ = cx.fill();
    }

    // The square: saturation from left to right, lightness from bottom to top, for the hue.
    let side = (2.0 * ColorWheel::SQUARE) as i32;
    if let Ok(mut surface) = cairo::ImageSurface::create(cairo::Format::Rgb24, side, side) {
        let stride = surface.stride() as usize;
        if let Ok(mut data) = surface.data() {
            for y in 0..side as usize {
                for x in 0..side as usize {
                    let (r, g, b) = Hsla {
                        h: color.h,
                        s: x as f64 / f64::from(side - 1),
                        l: 1.0 - y as f64 / f64::from(side - 1),
                        a: 1.0,
                    }
                    .to_rgb();
                    let i = y * stride + x * 4;
                    data[i] = (b * 255.0).round() as u8;
                    data[i + 1] = (g * 255.0).round() as u8;
                    data[i + 2] = (r * 255.0).round() as u8;
                    data[i + 3] = 255;
                }
            }
        }
        let x0 = mid_x - ColorWheel::SQUARE;
        let y0 = mid_y - ColorWheel::SQUARE;
        let _ = cx.set_source_surface(&surface, x0, y0);
        let _ = cx.paint();
    }

    // Markers: on the ring for the hue, in the square for saturation and lightness.
    let marker = |x: f64, y: f64| {
        cx.new_path();
        cx.arc(x, y, 6.0, 0.0, TAU);
        cx.set_source_rgb(1.0, 1.0, 1.0);
        cx.set_line_width(3.0);
        let _ = cx.stroke_preserve();
        cx.set_source_rgb(0.0, 0.0, 0.0);
        cx.set_line_width(1.0);
        let _ = cx.stroke();
    };
    let ring_mid = (ColorWheel::RING_OUTER + ColorWheel::RING_INNER) * 0.5;
    let angle = color.h * TAU;
    marker(
        mid_x + ring_mid * angle.sin(),
        mid_y - ring_mid * angle.cos(),
    );
    marker(
        mid_x - ColorWheel::SQUARE + color.s * 2.0 * ColorWheel::SQUARE,
        mid_y + ColorWheel::SQUARE - color.l * 2.0 * ColorWheel::SQUARE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsl_round_trips_through_rgb() {
        for (r, g, b) in [
            (1.0, 0.0, 0.0),
            (0.2, 0.6, 0.3),
            (0.75, 0.31, 0.47),
            (0.0, 0.0, 1.0),
            (0.5, 0.5, 0.5),
            (1.0, 1.0, 1.0),
        ] {
            let (r2, g2, b2) = Hsla::from_rgba(r, g, b, 1.0).to_rgb();
            assert!((r - r2).abs() < 1e-9 && (g - g2).abs() < 1e-9 && (b - b2).abs() < 1e-9);
        }
        let red = Hsla::from_rgba(1.0, 0.0, 0.0, 1.0);
        assert_eq!((red.h, red.s, red.l), (0.0, 1.0, 0.5));
        let blue = Hsla::from_rgba(0.0, 0.0, 1.0, 1.0);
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
}
