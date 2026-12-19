// Imports
use crate::appwindow::RnAppWindow;
use crate::canvas::RnCanvas;
use gettextrs::gettext;
use gtk4::{
    Align, Box, Button, EditableLabel, Label, ListBox, ListBoxRow, MenuButton, Orientation,
    Popover, Scale, ScrolledWindow, SelectionMode, ToggleButton, Widget, glib, glib::clone,
    prelude::*, subclass::prelude::*,
};
use rnote_engine::WidgetFlags;
use rnote_engine::store::{Layer, LayerId, Layers};
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

mod imp {
    use super::*;

    #[derive(Debug)]
    pub(crate) struct RnLayersMenu {
        pub(crate) menubutton: MenuButton,
        pub(crate) popover: Popover,
        pub(crate) listbox: ListBox,
        pub(crate) add_button: Button,
        /// The layers that the rows currently show.
        pub(crate) shown: RefCell<Option<Layers>>,
        /// Set while the rows are rebuilt, so that their signal handlers do nothing.
        pub(crate) rebuilding: Cell<bool>,
        /// The layer and time of the latest opacity change, to turn a slider drag into a single undo step.
        pub(crate) opacity_edit: Cell<Option<(LayerId, Instant)>>,
    }

    impl Default for RnLayersMenu {
        fn default() -> Self {
            Self {
                menubutton: MenuButton::new(),
                popover: Popover::new(),
                listbox: ListBox::new(),
                add_button: Button::new(),
                shown: RefCell::new(None),
                rebuilding: Cell::new(false),
                opacity_edit: Cell::new(None),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for RnLayersMenu {
        const NAME: &'static str = "RnLayersMenu";
        type Type = super::RnLayersMenu;
        type ParentType = Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_layout_manager_type::<gtk4::BinLayout>();
        }
    }

    impl ObjectImpl for RnLayersMenu {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();

            self.menubutton.set_icon_name("layers-symbolic");
            self.menubutton.set_tooltip_text(Some(&gettext("Layers")));
            self.menubutton.set_parent(&*obj);

            let title = Label::builder()
                .label(gettext("Layers"))
                .halign(Align::Start)
                .hexpand(true)
                .css_classes(["heading"])
                .build();
            self.add_button.set_icon_name("plus-symbolic");
            self.add_button
                .set_tooltip_text(Some(&gettext("Add Layer")));
            self.add_button.add_css_class("flat");
            let header = Box::new(Orientation::Horizontal, 6);
            header.append(&title);
            header.append(&self.add_button);

            self.listbox.set_selection_mode(SelectionMode::Single);
            self.listbox.add_css_class("boxed-list");
            let scroller = ScrolledWindow::builder()
                .hscrollbar_policy(gtk4::PolicyType::Never)
                .propagate_natural_height(true)
                .max_content_height(420)
                .min_content_width(300)
                .child(&self.listbox)
                .build();

            let content = Box::new(Orientation::Vertical, 9);
            content.set_margin_top(6);
            content.set_margin_bottom(6);
            content.set_margin_start(6);
            content.set_margin_end(6);
            content.append(&header);
            content.append(&scroller);
            self.popover.set_child(Some(&content));
            self.menubutton.set_popover(Some(&self.popover));
        }

        fn dispose(&self) {
            self.menubutton.unparent();
        }
    }

    impl WidgetImpl for RnLayersMenu {}
}

glib::wrapper! {
    pub(crate) struct RnLayersMenu(ObjectSubclass<imp::RnLayersMenu>)
        @extends Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl Default for RnLayersMenu {
    fn default() -> Self {
        Self::new()
    }
}

impl RnLayersMenu {
    /// Opacity changes of the same layer within this time are one undo step.
    const OPACITY_EDIT_COALESCE: Duration = Duration::from_millis(600);

    pub(crate) fn new() -> Self {
        glib::Object::new()
    }

    pub(crate) fn init(&self, appwindow: &RnAppWindow) {
        let imp = self.imp();

        imp.popover.connect_show(clone!(
            #[weak(rename_to=layersmenu)]
            self,
            #[weak]
            appwindow,
            move |_| {
                layersmenu.imp().shown.replace(None);
                layersmenu.refresh(&appwindow);
            }
        ));

        imp.add_button.connect_clicked(clone!(
            #[weak(rename_to=layersmenu)]
            self,
            #[weak]
            appwindow,
            move |_| {
                layersmenu.apply(&appwindow, |engine| engine.layer_add());
            }
        ));

        imp.listbox.connect_row_selected(clone!(
            #[weak(rename_to=layersmenu)]
            self,
            #[weak]
            appwindow,
            move |_, row| {
                if layersmenu.imp().rebuilding.get() {
                    return;
                }
                let Some(id) = row.and_then(|r| r.widget_name().parse::<LayerId>().ok()) else {
                    return;
                };
                layersmenu.apply(&appwindow, move |engine| engine.layer_set_active(id));
            }
        ));
    }

    /// Runs a layer operation on the engine of the active tab, then updates the canvas and the rows.
    fn apply(
        &self,
        appwindow: &RnAppWindow,
        op: impl FnOnce(&mut rnote_engine::Engine) -> WidgetFlags,
    ) {
        let Some(canvas) = appwindow.active_tab_canvas() else {
            return;
        };
        let widget_flags = op(&mut canvas.engine_mut());
        appwindow.handle_widget_flags(widget_flags, &canvas);
        self.refresh_for_canvas(&canvas);
    }

    /// Updates the rows when the popover is open and the layers have changed.
    pub(crate) fn refresh(&self, appwindow: &RnAppWindow) {
        if let Some(canvas) = appwindow.active_tab_canvas() {
            self.refresh_for_canvas(&canvas);
        }
    }

    fn refresh_for_canvas(&self, canvas: &RnCanvas) {
        let imp = self.imp();
        if !imp.popover.is_visible() {
            return;
        }
        let layers = canvas.engine_ref().layers().clone();
        if imp.shown.borrow().as_ref() == Some(&layers) {
            return;
        }
        let Some(appwindow) = self.root().and_then(|r| r.downcast::<RnAppWindow>().ok()) else {
            return;
        };

        imp.rebuilding.set(true);
        imp.opacity_edit.set(None);
        imp.listbox.remove_all();
        let n_layers = layers.len();
        // The topmost layer is the first row.
        for (pos, layer) in layers.iter().enumerate().rev() {
            let row = self.build_row(&appwindow, layer, pos, n_layers);
            imp.listbox.append(&row);
            if layer.id() == layers.active() {
                imp.listbox.select_row(Some(&row));
            }
        }
        imp.shown.replace(Some(layers));
        imp.rebuilding.set(false);
    }

    fn icon_button(icon_name: &str, tooltip: &str) -> Button {
        Button::builder()
            .icon_name(icon_name)
            .tooltip_text(tooltip)
            .valign(Align::Center)
            .css_classes(["flat"])
            .build()
    }

    fn build_row(
        &self,
        appwindow: &RnAppWindow,
        layer: &Layer,
        pos: usize,
        n_layers: usize,
    ) -> ListBoxRow {
        let id = layer.id();

        let visible_toggle = ToggleButton::builder()
            .icon_name(if layer.visible {
                "layer-visible-symbolic"
            } else {
                "layer-hidden-symbolic"
            })
            .active(layer.visible)
            .tooltip_text(gettext("Show/Hide Layer"))
            .valign(Align::Center)
            .css_classes(["flat"])
            .build();
        visible_toggle.connect_toggled(clone!(
            #[weak(rename_to=layersmenu)]
            self,
            #[weak]
            appwindow,
            move |toggle| {
                let visible = toggle.is_active();
                layersmenu.apply(&appwindow, move |engine| {
                    engine.layer_set_visible(id, visible)
                });
            }
        ));

        let lock_toggle = ToggleButton::builder()
            .icon_name(if layer.locked {
                "lock-close-symbolic"
            } else {
                "lock-open-symbolic"
            })
            .active(layer.locked)
            .tooltip_text(gettext("Lock/Unlock Layer"))
            .valign(Align::Center)
            .css_classes(["flat"])
            .build();
        lock_toggle.connect_toggled(clone!(
            #[weak(rename_to=layersmenu)]
            self,
            #[weak]
            appwindow,
            move |toggle| {
                let locked = toggle.is_active();
                layersmenu.apply(&appwindow, move |engine| {
                    engine.layer_set_locked(id, locked)
                });
            }
        ));

        let name_label = EditableLabel::builder()
            .text(&layer.name)
            .hexpand(true)
            .valign(Align::Center)
            .tooltip_text(gettext("Double-click to rename"))
            .build();
        name_label.connect_editing_notify(clone!(
            #[weak(rename_to=layersmenu)]
            self,
            #[weak]
            appwindow,
            move |label| {
                if label.is_editing() || layersmenu.imp().rebuilding.get() {
                    return;
                }
                let name = label.text().to_string();
                layersmenu.apply(&appwindow, move |engine| engine.layer_rename(id, &name));
                // An empty name is refused: show the name that is kept.
                if let Some(canvas) = appwindow.active_tab_canvas()
                    && let Some(layer) = canvas.engine_ref().layers().get(id)
                    && label.text() != layer.name
                {
                    label.set_text(&layer.name);
                }
            }
        ));

        let top = Box::new(Orientation::Horizontal, 3);
        top.append(&visible_toggle);
        top.append(&lock_toggle);
        top.append(&name_label);

        let opacity_scale = Scale::with_range(Orientation::Horizontal, 0.0, 100.0, 1.0);
        opacity_scale.set_value((layer.opacity() * 100.0).round());
        opacity_scale.set_hexpand(true);
        opacity_scale.set_tooltip_text(Some(&gettext("Layer Opacity")));
        let opacity_label = Label::builder()
            .label(format!("{:.0}%", layer.opacity() * 100.0))
            .width_chars(5)
            .xalign(1.0)
            .css_classes(["dim-label", "numeric"])
            .build();
        opacity_scale.connect_value_changed(clone!(
            #[weak(rename_to=layersmenu)]
            self,
            #[weak]
            appwindow,
            #[weak]
            opacity_label,
            move |scale| {
                let percent = scale.value().round();
                opacity_label.set_label(&format!("{percent:.0}%"));
                let Some(canvas) = appwindow.active_tab_canvas() else {
                    return;
                };
                let imp = layersmenu.imp();
                let now = Instant::now();
                let coalesce = imp.opacity_edit.get().is_some_and(|(edited, at)| {
                    edited == id && now.duration_since(at) < Self::OPACITY_EDIT_COALESCE
                });
                let widget_flags =
                    canvas
                        .engine_mut()
                        .layer_set_opacity(id, percent / 100.0, coalesce);
                // The rows already show the new value, they are not rebuilt while the slider is dragged.
                let layers = canvas.engine_ref().layers().clone();
                imp.shown.replace(Some(layers));
                imp.opacity_edit.set(Some((id, now)));
                appwindow.handle_widget_flags(widget_flags, &canvas);
            }
        ));

        let op_button =
            |icon_name: &str,
             tooltip: String,
             sensitive: bool,
             op: fn(&mut rnote_engine::Engine, LayerId, usize) -> WidgetFlags| {
                let button = Self::icon_button(icon_name, &tooltip);
                button.set_sensitive(sensitive);
                button.connect_clicked(clone!(
                    #[weak(rename_to=layersmenu)]
                    self,
                    #[weak]
                    appwindow,
                    move |_| {
                        layersmenu.apply(&appwindow, move |engine| op(engine, id, pos));
                    }
                ));
                button
            };
        let is_top = pos + 1 == n_layers;
        let is_bottom = pos == 0;

        let bottom = Box::new(Orientation::Horizontal, 3);
        bottom.append(&opacity_scale);
        bottom.append(&opacity_label);

        let actions = Box::new(Orientation::Horizontal, 0);
        actions.set_halign(Align::End);
        actions.append(&op_button(
            "dir-up-symbolic",
            gettext("Move Layer Up"),
            !is_top,
            |engine, id, pos| engine.layer_move(id, pos + 1),
        ));
        actions.append(&op_button(
            "dir-down-symbolic",
            gettext("Move Layer Down"),
            !is_bottom,
            |engine, id, pos| engine.layer_move(id, pos.saturating_sub(1)),
        ));
        actions.append(&op_button(
            "selection-duplicate-symbolic",
            gettext("Duplicate Layer"),
            true,
            |engine, id, _| engine.layer_duplicate(id),
        ));
        actions.append(&op_button(
            "layer-merge-down-symbolic",
            gettext("Merge With Layer Below"),
            !is_bottom,
            |engine, id, _| engine.layer_merge_down(id),
        ));
        actions.append(&op_button(
            "layer-select-contents-symbolic",
            gettext("Select Layer Contents"),
            layer.accepts_strokes(),
            |engine, id, _| engine.layer_select_contents(id),
        ));
        actions.append(&op_button(
            "layer-move-selection-symbolic",
            gettext("Move Selection to This Layer"),
            true,
            |engine, id, _| engine.layer_move_selection_to(id),
        ));
        actions.append(&op_button(
            "trash-symbolic",
            gettext("Delete Layer"),
            n_layers > 1,
            |engine, id, _| engine.layer_remove(id),
        ));

        let content = Box::new(Orientation::Vertical, 0);
        content.set_margin_top(3);
        content.set_margin_bottom(3);
        content.set_margin_start(6);
        content.set_margin_end(6);
        content.append(&top);
        content.append(&bottom);
        content.append(&actions);

        let row = ListBoxRow::builder().child(&content).build();
        // The row carries the id of its layer.
        row.set_widget_name(&id.to_string());
        row
    }
}
