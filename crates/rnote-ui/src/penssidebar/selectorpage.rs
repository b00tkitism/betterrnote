// Imports
use crate::RnAppWindow;
use gettextrs::gettext;
use gtk4::{
    CompositeTemplate, Popover, Scale, ToggleButton, Widget, glib, glib::clone, prelude::*,
    subclass::prelude::*,
};
use rnote_engine::pens::pensconfig::selectorconfig::SelectorStyle;
use std::cell::Cell;
use std::time::{Duration, Instant};

mod imp {
    use super::*;

    #[derive(Default, Debug, CompositeTemplate)]
    #[template(resource = "/com/github/flxzt/rnote/ui/penssidebar/selectorpage.ui")]
    pub(crate) struct RnSelectorPage {
        #[template_child]
        pub(crate) selectorstyle_polygon_toggle: TemplateChild<ToggleButton>,
        #[template_child]
        pub(crate) selectorstyle_rect_toggle: TemplateChild<ToggleButton>,
        #[template_child]
        pub(crate) selectorstyle_single_toggle: TemplateChild<ToggleButton>,
        #[template_child]
        pub(crate) selectorstyle_intersectingpath_toggle: TemplateChild<ToggleButton>,
        #[template_child]
        pub(crate) resize_lock_aspectratio_togglebutton: TemplateChild<ToggleButton>,
        #[template_child]
        pub(crate) selection_smoothness_popover: TemplateChild<Popover>,
        #[template_child]
        pub(crate) selection_smoothness_scale: TemplateChild<Scale>,
        #[template_child]
        pub(crate) selection_measurements_label: TemplateChild<gtk4::Label>,
        #[template_child]
        pub(crate) selection_width_scale: TemplateChild<Scale>,
        #[template_child]
        pub(crate) selection_opacity_scale: TemplateChild<Scale>,
        /// Set while the scale value is updated programmatically, so the change is not applied to the selection.
        pub(crate) smoothness_updating: Cell<bool>,
        /// The time of the last applied smoothness change, used to coalesce slider drags into one history entry.
        pub(crate) smoothness_last_change: Cell<Option<Instant>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for RnSelectorPage {
        const NAME: &'static str = "RnSelectorPage";
        type Type = super::RnSelectorPage;
        type ParentType = Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for RnSelectorPage {
        fn constructed(&self) {
            self.parent_constructed();
        }

        fn dispose(&self) {
            self.dispose_template();
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for RnSelectorPage {}
}

glib::wrapper! {
    pub(crate) struct RnSelectorPage(ObjectSubclass<imp::RnSelectorPage>)
        @extends Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl Default for RnSelectorPage {
    fn default() -> Self {
        Self::new()
    }
}

impl RnSelectorPage {
    pub(crate) fn new() -> Self {
        glib::Object::new()
    }

    #[allow(unused)]
    pub(crate) fn selector_style(&self) -> Option<SelectorStyle> {
        if self.imp().selectorstyle_polygon_toggle.is_active() {
            Some(SelectorStyle::Polygon)
        } else if self.imp().selectorstyle_rect_toggle.is_active() {
            Some(SelectorStyle::Rectangle)
        } else if self.imp().selectorstyle_single_toggle.is_active() {
            Some(SelectorStyle::Single)
        } else if self.imp().selectorstyle_intersectingpath_toggle.is_active() {
            Some(SelectorStyle::IntersectingPath)
        } else {
            None
        }
    }

    #[allow(unused)]
    pub(crate) fn set_selector_style(&self, style: SelectorStyle) {
        match style {
            SelectorStyle::Polygon => self.imp().selectorstyle_polygon_toggle.set_active(true),
            SelectorStyle::Rectangle => self.imp().selectorstyle_rect_toggle.set_active(true),
            SelectorStyle::Single => self.imp().selectorstyle_single_toggle.set_active(true),
            SelectorStyle::IntersectingPath => self
                .imp()
                .selectorstyle_intersectingpath_toggle
                .set_active(true),
        }
    }

    pub(crate) fn init(&self, appwindow: &RnAppWindow) {
        let imp = self.imp();

        imp.selectorstyle_polygon_toggle.connect_toggled(clone!(
            #[weak]
            appwindow,
            move |toggle| {
                if !toggle.is_active() {
                    return;
                }
                appwindow
                    .engine_config()
                    .write()
                    .pens_config
                    .selector_config
                    .style = SelectorStyle::Polygon;
            }
        ));

        imp.selectorstyle_rect_toggle.connect_toggled(clone!(
            #[weak]
            appwindow,
            move |toggle| {
                if !toggle.is_active() {
                    return;
                }
                appwindow
                    .engine_config()
                    .write()
                    .pens_config
                    .selector_config
                    .style = SelectorStyle::Rectangle;
            }
        ));

        imp.selectorstyle_single_toggle.connect_toggled(clone!(
            #[weak]
            appwindow,
            move |toggle| {
                if !toggle.is_active() {
                    return;
                }
                appwindow
                    .engine_config()
                    .write()
                    .pens_config
                    .selector_config
                    .style = SelectorStyle::Single;
            }
        ));

        imp.selectorstyle_intersectingpath_toggle
            .connect_toggled(clone!(
                #[weak]
                appwindow,
                move |toggle| {
                    if !toggle.is_active() {
                        return;
                    }
                    appwindow
                        .engine_config()
                        .write()
                        .pens_config
                        .selector_config
                        .style = SelectorStyle::IntersectingPath;
                }
            ));

        // Re-smoothing of the selection
        imp.selection_smoothness_popover.connect_show(clone!(
            #[weak(rename_to=selectorpage)]
            self,
            #[weak]
            appwindow,
            move |_| {
                let imp = selectorpage.imp();
                let smoothness = appwindow
                    .active_tab_canvas()
                    .and_then(|canvas| canvas.engine_ref().selection_smoothness());
                imp.smoothness_updating.set(true);
                let (width, opacity) = appwindow
                    .active_tab_canvas()
                    .map(|canvas| {
                        let engine = canvas.engine_ref();
                        (engine.selection_stroke_width(), engine.selection_opacity())
                    })
                    .unwrap_or((None, None));
                let measurements = appwindow
                    .active_tab_canvas()
                    .and_then(|canvas| canvas.engine_ref().selection_measurements());
                let text = match measurements {
                    Some(m) => {
                        let mut text = format!("{:.1} × {:.1} mm", m.width, m.height);
                        if let Some(length) = m.length {
                            text.push_str(&format!("\n{} {length:.1} mm", gettext("Length:")));
                        }
                        if let Some(area) = m.area {
                            text.push_str(&format!("\n{} {area:.1} mm²", gettext("Area:")));
                        }
                        text
                    }
                    None => gettext("Nothing is selected"),
                };
                imp.selection_measurements_label.set_label(&text);
                imp.selection_width_scale.set_sensitive(width.is_some());
                imp.selection_width_scale.set_value(width.unwrap_or(1.0));
                imp.selection_opacity_scale.set_sensitive(opacity.is_some());
                imp.selection_opacity_scale
                    .set_value(opacity.unwrap_or(1.0) * 100.0);
                imp.selection_smoothness_scale
                    .set_sensitive(smoothness.is_some());
                imp.selection_smoothness_scale
                    .set_value(smoothness.unwrap_or(0.0) * 100.0);
                imp.smoothness_updating.set(false);
                // A new popover session always starts a new history entry.
                imp.smoothness_last_change.set(None);
            }
        ));
        imp.selection_smoothness_scale.connect_value_changed(clone!(
            #[weak(rename_to=selectorpage)]
            self,
            #[weak]
            appwindow,
            move |scale| {
                /// Changes closer together than this are merged into a single history entry.
                const COALESCE_INTERVAL: Duration = Duration::from_millis(1000);
                let imp = selectorpage.imp();
                if imp.smoothness_updating.get() {
                    return;
                }
                let Some(canvas) = appwindow.active_tab_canvas() else {
                    return;
                };
                let now = Instant::now();
                let coalesce = imp
                    .smoothness_last_change
                    .get()
                    .is_some_and(|last| now.duration_since(last) < COALESCE_INTERVAL);
                let widget_flags = canvas
                    .engine_mut()
                    .change_selection_smoothness(scale.value() / 100.0, coalesce);
                imp.smoothness_last_change.set(Some(now));
                appwindow.handle_widget_flags(widget_flags, &canvas);
            }
        ));
        imp.selection_width_scale.connect_value_changed(clone!(
            #[weak(rename_to=selectorpage)]
            self,
            #[weak]
            appwindow,
            move |scale| {
                /// Changes closer together than this are merged into a single history entry.
                const COALESCE_INTERVAL: Duration = Duration::from_millis(1000);
                let imp = selectorpage.imp();
                if imp.smoothness_updating.get() {
                    return;
                }
                let Some(canvas) = appwindow.active_tab_canvas() else {
                    return;
                };
                let now = Instant::now();
                let coalesce = imp
                    .smoothness_last_change
                    .get()
                    .is_some_and(|last| now.duration_since(last) < COALESCE_INTERVAL);
                let widget_flags = canvas
                    .engine_mut()
                    .change_selection_stroke_width(scale.value(), coalesce);
                imp.smoothness_last_change.set(Some(now));
                appwindow.handle_widget_flags(widget_flags, &canvas);
            }
        ));
        imp.selection_opacity_scale.connect_value_changed(clone!(
            #[weak(rename_to=selectorpage)]
            self,
            #[weak]
            appwindow,
            move |scale| {
                /// Changes closer together than this are merged into a single history entry.
                const COALESCE_INTERVAL: Duration = Duration::from_millis(1000);
                let imp = selectorpage.imp();
                if imp.smoothness_updating.get() {
                    return;
                }
                let Some(canvas) = appwindow.active_tab_canvas() else {
                    return;
                };
                let now = Instant::now();
                let coalesce = imp
                    .smoothness_last_change
                    .get()
                    .is_some_and(|last| now.duration_since(last) < COALESCE_INTERVAL);
                let widget_flags = canvas
                    .engine_mut()
                    .change_selection_opacity(scale.value() / 100.0, coalesce);
                imp.smoothness_last_change.set(Some(now));
                appwindow.handle_widget_flags(widget_flags, &canvas);
            }
        ));

        imp.resize_lock_aspectratio_togglebutton
            .connect_toggled(clone!(
                #[weak]
                appwindow,
                move |toggle| {
                    appwindow
                        .engine_config()
                        .write()
                        .pens_config
                        .selector_config
                        .resize_lock_aspectratio = toggle.is_active();
                }
            ));
    }

    pub(crate) fn refresh_ui(&self, appwindow: &RnAppWindow) {
        let imp = self.imp();

        let selector_config = appwindow
            .engine_config()
            .read()
            .pens_config
            .selector_config
            .clone();

        self.set_selector_style(selector_config.style);

        imp.resize_lock_aspectratio_togglebutton
            .set_active(selector_config.resize_lock_aspectratio);
    }
}
