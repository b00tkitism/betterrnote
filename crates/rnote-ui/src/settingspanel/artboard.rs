//! The artboard settings: a frame on the canvas the drawing is made for, and that it is exported in.

// Imports
use crate::RnAppWindow;
use adw::prelude::*;
use gettextrs::gettext;
use gtk4::{
    Align, Box as GtkBox, Button, ListBox, MenuButton, Orientation, Popover, ToggleButton, glib,
    glib::clone,
};
use rnote_engine::document::artboard::{
    ARTBOARD_PRESETS, ARTBOARD_QUICK_PRESETS, Artboard, ArtboardPresetKind,
};
use std::cell::Cell;
use std::rc::Rc;

/// The artboard group of the settings panel.
#[derive(Debug, Clone)]
pub(crate) struct ArtboardGroup {
    group: adw::PreferencesGroup,
    /// "Infinite" first, then the quick presets.
    toggles: Vec<ToggleButton>,
    more_button: MenuButton,
    width_row: adw::SpinRow,
    height_row: adw::SpinRow,
    actions_row: adw::ActionRow,
    /// Set while the controls are changed to show the artboard, so that this is not taken for a change.
    updating: Rc<Cell<bool>>,
}

fn size_row(title: &str) -> adw::SpinRow {
    let adjustment = gtk4::Adjustment::new(
        1024.0,
        Artboard::SIZE_MIN,
        Artboard::SIZE_MAX,
        1.0,
        100.0,
        0.0,
    );
    adw::SpinRow::builder()
        .title(title)
        .subtitle(gettext("Pixels at 96 per inch"))
        .adjustment(&adjustment)
        .digits(0)
        .numeric(true)
        .build()
}

impl ArtboardGroup {
    pub(crate) fn new() -> Self {
        let group = adw::PreferencesGroup::builder()
            .title(gettext("Artboard"))
            .description(gettext(
                "A frame for the drawing on the infinite canvas. Exports and printing use it.",
            ))
            .build();

        let presets_row = adw::ActionRow::builder().title(gettext("Size")).build();
        let presets_box = GtkBox::builder()
            .orientation(Orientation::Horizontal)
            .css_classes(["linked"])
            .valign(Align::Center)
            .build();
        let mut toggles = vec![
            ToggleButton::builder()
                .label(gettext("Infinite"))
                .tooltip_text(gettext("No artboard: the canvas is infinite"))
                .build(),
        ];
        for preset in &ARTBOARD_PRESETS[..ARTBOARD_QUICK_PRESETS] {
            toggles.push(ToggleButton::builder().label(preset.name).build());
        }
        for toggle in &toggles {
            if toggle != &toggles[0] {
                toggle.set_group(Some(&toggles[0]));
            }
            presets_box.append(toggle);
        }
        let more_button = MenuButton::builder()
            .label("…")
            .tooltip_text(gettext("More sizes"))
            .build();
        presets_box.append(&more_button);
        presets_row.add_suffix(&presets_box);
        group.add(&presets_row);

        let width_row = size_row(&gettext("Width"));
        let height_row = size_row(&gettext("Height"));
        group.add(&width_row);
        group.add(&height_row);

        let actions_row = adw::ActionRow::builder().title(gettext("Arrange")).build();
        group.add(&actions_row);

        Self {
            group,
            toggles,
            more_button,
            width_row,
            height_row,
            actions_row,
            updating: Rc::new(Cell::new(false)),
        }
    }

    pub(crate) fn widget(&self) -> &adw::PreferencesGroup {
        &self.group
    }

    /// Runs a change of the artboard on the engine of the active tab.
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
                    Self::change(&appwindow, |engine| {
                        if index == 0 {
                            engine.remove_artboard()
                        } else {
                            engine.set_artboard_to_preset(index - 1)
                        }
                    });
                }
            ));
        }

        // The other presets, by kind.
        let list = ListBox::builder()
            .selection_mode(gtk4::SelectionMode::None)
            .css_classes(["navigation-sidebar"])
            .build();
        let popover = Popover::builder().child(&list).build();
        for kind in [
            ArtboardPresetKind::Paper,
            ArtboardPresetKind::Screen,
            ArtboardPresetKind::Social,
        ] {
            let heading = gtk4::Label::builder()
                .label(match kind {
                    ArtboardPresetKind::Paper => gettext("Paper"),
                    ArtboardPresetKind::Screen => gettext("Screens"),
                    ArtboardPresetKind::Social => gettext("Social"),
                })
                .xalign(0.0)
                .css_classes(["heading"])
                .margin_top(6)
                .build();
            let heading_row = gtk4::ListBoxRow::builder()
                .child(&heading)
                .activatable(false)
                .selectable(false)
                .build();
            list.append(&heading_row);
            for (index, preset) in ARTBOARD_PRESETS.iter().enumerate() {
                if preset.kind != kind {
                    continue;
                }
                let label = gtk4::Label::builder()
                    .label(format!(
                        "{}  <span alpha=\"60%\">{} × {}</span>",
                        preset.name,
                        preset.width.round(),
                        preset.height.round()
                    ))
                    .use_markup(true)
                    .xalign(0.0)
                    .build();
                let row = gtk4::ListBoxRow::builder().child(&label).build();
                row.connect_activate(clone!(
                    #[weak]
                    appwindow,
                    #[weak]
                    popover,
                    move |_| {
                        popover.popdown();
                        Self::change(&appwindow, |engine| engine.set_artboard_to_preset(index));
                    }
                ));
                list.append(&row);
            }
        }
        list.connect_row_activated(|_, row| {
            row.emit_activate();
        });
        self.more_button.set_popover(Some(&popover));

        for (row, is_width) in [(&self.width_row, true), (&self.height_row, false)] {
            row.connect_value_notify(clone!(
                #[weak]
                appwindow,
                #[strong(rename_to=group)]
                self,
                move |row| {
                    if group.updating.get() {
                        return;
                    }
                    let Some(canvas) = appwindow.active_tab_canvas() else {
                        return;
                    };
                    let current = canvas.engine_ref().artboard();
                    let (mut width, mut height) = current
                        .map(|a| (a.width, a.height))
                        .unwrap_or((group.width_row.value(), group.height_row.value()));
                    if is_width {
                        width = row.value();
                    } else {
                        height = row.value();
                    }
                    Self::change(&appwindow, |engine| engine.set_artboard_size(width, height));
                }
            ));
        }

        let flip = Button::builder()
            .icon_name("object-flip-horizontal-symbolic")
            .tooltip_text(gettext("Portrait or landscape"))
            .valign(Align::Center)
            .css_classes(["flat"])
            .build();
        flip.connect_clicked(clone!(
            #[weak]
            appwindow,
            move |_| Self::change(&appwindow, |engine| engine.flip_artboard())
        ));
        let to_view = Button::builder()
            .label(gettext("Fit to View"))
            .tooltip_text(gettext("Make the artboard what is in view"))
            .valign(Align::Center)
            .build();
        to_view.connect_clicked(clone!(
            #[weak]
            appwindow,
            move |_| Self::change(&appwindow, |engine| engine.set_artboard_to_screen())
        ));
        let zoom = Button::builder()
            .label(gettext("Show"))
            .tooltip_text(gettext("Zoom to the artboard"))
            .action_name("win.zoom-fit-artboard")
            .valign(Align::Center)
            .build();
        self.actions_row.add_suffix(&flip);
        self.actions_row.add_suffix(&to_view);
        self.actions_row.add_suffix(&zoom);
    }

    /// Shows the artboard of the active tab.
    pub(crate) fn refresh(&self, appwindow: &RnAppWindow) {
        let artboard = appwindow
            .active_tab_canvas()
            .and_then(|canvas| canvas.engine_ref().artboard());
        self.updating.set(true);
        let active = match artboard {
            None => Some(0),
            Some(artboard) => artboard.matching_preset().and_then(|preset| {
                ARTBOARD_PRESETS[..ARTBOARD_QUICK_PRESETS]
                    .iter()
                    .position(|quick| quick == preset)
                    .map(|i| i + 1)
            }),
        };
        for (index, toggle) in self.toggles.iter().enumerate() {
            toggle.set_active(Some(index) == active);
        }
        if let Some(artboard) = artboard {
            self.width_row.set_value(artboard.width.round());
            self.height_row.set_value(artboard.height.round());
        }
        self.width_row.set_sensitive(artboard.is_some());
        self.height_row.set_sensitive(artboard.is_some());
        self.actions_row.set_sensitive(artboard.is_some());
        self.updating.set(false);
    }
}
