//! The perspective grid settings: lines from one, two or three vanishing points that strokes can be snapped to.

// Imports
use crate::RnAppWindow;
use adw::prelude::*;
use gettextrs::gettext;
use gtk4::{Align, Box as GtkBox, Button, Orientation, ToggleButton, gdk, glib, glib::clone};
use rnote_engine::ext::GdkRGBAExt;
use rnote_engine::perspective::{PerspectiveGrid, PerspectiveKind};
use std::cell::Cell;
use std::rc::Rc;

/// The perspective grid group of the settings panel.
#[derive(Debug, Clone)]
pub(crate) struct PerspectiveGroup {
    group: adw::PreferencesGroup,
    /// "Off" first, then one, two and three points.
    toggles: Vec<ToggleButton>,
    preset_row: adw::ComboRow,
    /// The kind the presets in the preset row are of.
    preset_kind: Rc<Cell<Option<PerspectiveKind>>>,
    density_row: adw::SpinRow,
    line_width_row: adw::SpinRow,
    opacity_row: adw::SpinRow,
    color_row: adw::ActionRow,
    color_auto: gtk4::CheckButton,
    color_button: gtk4::ColorDialogButton,
    snap_row: adw::SwitchRow,
    confine_row: adw::SwitchRow,
    edit_row: adw::ActionRow,
    /// Set while the controls are changed to show the grid, so that this is not taken for a change.
    updating: Rc<Cell<bool>>,
}

impl PerspectiveGroup {
    pub(crate) fn new() -> Self {
        let group = adw::PreferencesGroup::builder()
            .title(gettext("Perspective Grid"))
            .description(gettext(
                "Lines towards vanishing points. Strokes are drawn along them while snapping is on.",
            ))
            .build();

        let kind_row = adw::ActionRow::builder()
            .title(gettext("Vanishing Points"))
            .build();
        let kind_box = GtkBox::builder()
            .orientation(Orientation::Horizontal)
            .css_classes(["linked"])
            .valign(Align::Center)
            .build();
        let toggles: Vec<ToggleButton> = [
            (gettext("Off"), gettext("No perspective grid")),
            (gettext("1"), gettext("One point perspective")),
            (gettext("2"), gettext("Two point perspective")),
            (gettext("3"), gettext("Three point perspective")),
        ]
        .into_iter()
        .map(|(label, tooltip)| {
            ToggleButton::builder()
                .label(label)
                .tooltip_text(tooltip)
                .width_request(40)
                .build()
        })
        .collect();
        for toggle in &toggles {
            if toggle != &toggles[0] {
                toggle.set_group(Some(&toggles[0]));
            }
            kind_box.append(toggle);
        }
        kind_row.add_suffix(&kind_box);
        group.add(&kind_row);

        let preset_row = adw::ComboRow::builder()
            .title(gettext("Preset"))
            .subtitle(gettext("Where the vanishing points are placed"))
            .model(&gtk4::StringList::new(&[]))
            .build();
        group.add(&preset_row);

        let density_row = adw::SpinRow::builder()
            .title(gettext("Density"))
            .subtitle(gettext("Lines through each vanishing point"))
            .adjustment(&gtk4::Adjustment::new(
                PerspectiveGrid::DENSITY_DEFAULT as f64,
                PerspectiveGrid::DENSITY_MIN as f64,
                PerspectiveGrid::DENSITY_MAX as f64,
                1.0,
                10.0,
                0.0,
            ))
            .digits(0)
            .numeric(true)
            .build();
        group.add(&density_row);

        let line_width_row = adw::SpinRow::builder()
            .title(gettext("Line Weight"))
            .adjustment(&gtk4::Adjustment::new(
                1.0,
                PerspectiveGrid::LINE_WIDTH_MIN,
                PerspectiveGrid::LINE_WIDTH_MAX,
                0.25,
                1.0,
                0.0,
            ))
            .digits(2)
            .numeric(true)
            .build();
        group.add(&line_width_row);

        let opacity_row = adw::SpinRow::builder()
            .title(gettext("Opacity"))
            .subtitle(gettext("Percent"))
            .adjustment(&gtk4::Adjustment::new(100.0, 5.0, 100.0, 5.0, 10.0, 0.0))
            .digits(0)
            .numeric(true)
            .build();
        group.add(&opacity_row);

        let color_row = adw::ActionRow::builder().title(gettext("Color")).build();
        let color_auto = gtk4::CheckButton::builder()
            .label(gettext("Automatic"))
            .tooltip_text(gettext("The color of the background pattern"))
            .valign(Align::Center)
            .build();
        let color_button = gtk4::ColorDialogButton::builder()
            .dialog(&gtk4::ColorDialog::builder().with_alpha(false).build())
            .valign(Align::Center)
            .build();
        color_row.add_suffix(&color_auto);
        color_row.add_suffix(&color_button);
        group.add(&color_row);

        let snap_row = adw::SwitchRow::builder()
            .title(gettext("Snap Strokes"))
            .subtitle(gettext(
                "Strokes follow the line towards the nearest vanishing point",
            ))
            .build();
        group.add(&snap_row);

        let confine_row = adw::SwitchRow::builder()
            .title(gettext("Confine to Artboard"))
            .build();
        group.add(&confine_row);

        let edit_row = adw::ActionRow::builder()
            .title(gettext("Move Vanishing Points"))
            .subtitle(gettext(
                "Drag a vanishing point with the guide tool, or anywhere else to move the grid",
            ))
            .build();
        group.add(&edit_row);

        Self {
            group,
            toggles,
            preset_row,
            preset_kind: Rc::new(Cell::new(None)),
            density_row,
            line_width_row,
            opacity_row,
            color_row,
            color_auto,
            color_button,
            snap_row,
            confine_row,
            edit_row,
            updating: Rc::new(Cell::new(false)),
        }
    }

    pub(crate) fn widget(&self) -> &adw::PreferencesGroup {
        &self.group
    }

    /// Runs a change of the grid on the engine of the active tab.
    fn change(
        appwindow: &RnAppWindow,
        f: impl FnOnce(&mut rnote_engine::Engine) -> rnote_engine::WidgetFlags,
    ) {
        let Some(canvas) = appwindow.active_tab_canvas() else {
            return;
        };
        let widget_flags = f(&mut canvas.engine_mut());
        appwindow.handle_widget_flags(widget_flags, &canvas);
    }

    /// Changes a setting of the grid that is shown, unless the controls are being updated.
    fn connect_setting(
        &self,
        appwindow: &RnAppWindow,
        f: impl Fn(&Self, &mut PerspectiveGrid) + 'static,
    ) -> impl Fn() + 'static {
        let group = self.clone();
        let appwindow = appwindow.downgrade();
        move || {
            if group.updating.get() {
                return;
            }
            let Some(appwindow) = appwindow.upgrade() else {
                return;
            };
            Self::change(&appwindow, |engine| {
                engine.update_perspective_grid(|grid| f(&group, grid))
            });
        }
    }

    pub(crate) fn init(&self, appwindow: &RnAppWindow) {
        for (index, toggle) in self.toggles.iter().enumerate() {
            toggle.connect_toggled(clone!(
                #[weak]
                appwindow,
                #[strong(rename_to=group)]
                self,
                move |toggle| {
                    if group.updating.get() || !toggle.is_active() {
                        return;
                    }
                    Self::change(&appwindow, |engine| match index {
                        0 => engine.set_perspective_preset(None),
                        _ => engine.set_perspective_kind(PerspectiveKind::ALL[index - 1]),
                    });
                    group.refresh(&appwindow);
                }
            ));
        }

        self.preset_row.connect_selected_notify(clone!(
            #[weak]
            appwindow,
            #[strong(rename_to=group)]
            self,
            move |row| {
                if group.updating.get() {
                    return;
                }
                let Some(kind) = group.preset_kind.get() else {
                    return;
                };
                let Some(&preset) = kind.presets().get(row.selected() as usize) else {
                    return;
                };
                Self::change(&appwindow, |engine| {
                    engine.set_perspective_preset(Some(preset))
                });
            }
        ));

        let on_density = self.connect_setting(appwindow, |group, grid| {
            grid.density = group.density_row.value().round() as u32;
        });
        self.density_row.connect_value_notify(move |_| on_density());
        let on_line_width = self.connect_setting(appwindow, |group, grid| {
            grid.line_width = group.line_width_row.value();
        });
        self.line_width_row
            .connect_value_notify(move |_| on_line_width());
        let on_opacity = self.connect_setting(appwindow, |group, grid| {
            grid.opacity = group.opacity_row.value() / 100.0;
        });
        self.opacity_row.connect_value_notify(move |_| on_opacity());
        let on_color = self.connect_setting(appwindow, |group, grid| {
            grid.color = (!group.color_auto.is_active())
                .then(|| group.color_button.rgba().into_compose_color());
            group.color_button.set_sensitive(grid.color.is_some());
        });
        let on_color = Rc::new(on_color);
        self.color_auto.connect_toggled(clone!(
            #[strong]
            on_color,
            move |_| on_color()
        ));
        self.color_button.connect_rgba_notify(move |_| on_color());
        let on_snap = self.connect_setting(appwindow, |group, grid| {
            grid.snap = group.snap_row.is_active();
        });
        self.snap_row.connect_active_notify(move |_| on_snap());
        let on_confine = self.connect_setting(appwindow, |group, grid| {
            grid.confine_to_artboard = group.confine_row.is_active();
        });
        self.confine_row
            .connect_active_notify(move |_| on_confine());

        let edit = Button::builder()
            .label(gettext("Edit Points"))
            .tooltip_text(gettext(
                "Choose the guide tool to drag the vanishing points",
            ))
            .valign(Align::Center)
            .build();
        edit.connect_clicked(clone!(
            #[weak]
            appwindow,
            move |_| {
                appwindow
                    .overlays()
                    .penssidebar()
                    .tools_page()
                    .set_tool_style(rnote_engine::pens::pensconfig::toolsconfig::ToolStyle::Guide);
                gtk4::gio::prelude::ActionGroupExt::activate_action(
                    &appwindow,
                    "pen-style",
                    Some(&"tools".to_variant()),
                );
            }
        ));
        self.edit_row.add_suffix(&edit);
    }

    /// Shows the grid of the active tab.
    pub(crate) fn refresh(&self, appwindow: &RnAppWindow) {
        let canvas = appwindow.active_tab_canvas();
        let engine = canvas.as_ref().map(|canvas| canvas.engine_ref());
        let grid = engine
            .as_ref()
            .and_then(|engine| engine.perspective_grid().cloned());
        let pattern_color = engine
            .as_ref()
            .map(|engine| engine.document.config.background.pattern_color);
        drop(engine);

        self.updating.set(true);
        let kind = grid.as_ref().map(|grid| grid.kind());
        let active = kind.map_or(0, |kind| {
            PerspectiveKind::ALL
                .iter()
                .position(|k| *k == kind)
                .map_or(0, |i| i + 1)
        });
        for (index, toggle) in self.toggles.iter().enumerate() {
            toggle.set_active(index == active);
        }

        if kind != self.preset_kind.get() {
            let names: Vec<String> = kind
                .map(|kind| {
                    kind.presets()
                        .iter()
                        .map(|preset| gettext(preset.name()))
                        .collect()
                })
                .unwrap_or_default();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            self.preset_row
                .set_model(Some(&gtk4::StringList::new(&names)));
            self.preset_kind.set(kind);
        }

        let shown = grid.is_some();
        for widget in [
            self.preset_row.upcast_ref::<gtk4::Widget>(),
            self.density_row.upcast_ref(),
            self.line_width_row.upcast_ref(),
            self.opacity_row.upcast_ref(),
            self.color_row.upcast_ref(),
            self.snap_row.upcast_ref(),
            self.confine_row.upcast_ref(),
            self.edit_row.upcast_ref(),
        ] {
            widget.set_sensitive(shown);
        }
        if let Some(grid) = grid {
            self.density_row.set_value(grid.density as f64);
            self.line_width_row.set_value(grid.line_width);
            self.opacity_row.set_value((grid.opacity * 100.0).round());
            self.color_auto.set_active(grid.color.is_none());
            self.color_button.set_sensitive(grid.color.is_some());
            if let Some(color) = grid.color.or(pattern_color) {
                self.color_button
                    .set_rgba(&gdk::RGBA::from_compose_color(color));
            }
            self.snap_row.set_active(grid.snap);
            self.confine_row.set_active(grid.confine_to_artboard);
        }
        self.updating.set(false);
    }
}
