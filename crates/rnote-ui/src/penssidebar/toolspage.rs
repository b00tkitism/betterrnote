// Imports
use crate::RnAppWindow;
use gtk4::{
    Button, CompositeTemplate, MenuButton, Popover, ToggleButton, Widget, glib, glib::clone,
    prelude::*, subclass::prelude::*,
};
use rnote_engine::pens::pensconfig::toolsconfig::ToolStyle;

mod imp {
    use super::*;

    #[derive(Default, Debug, CompositeTemplate)]
    #[template(resource = "/com/github/flxzt/rnote/ui/penssidebar/toolspage.ui")]
    pub(crate) struct RnToolsPage {
        #[template_child]
        pub(crate) toolstyle_verticalspace_toggle: TemplateChild<ToggleButton>,
        #[template_child]
        pub(crate) toolstyle_offsetcamera_toggle: TemplateChild<ToggleButton>,
        #[template_child]
        pub(crate) toolstyle_zoom_toggle: TemplateChild<ToggleButton>,
        #[template_child]
        pub(crate) toolstyle_laser_toggle: TemplateChild<ToggleButton>,
        #[template_child]
        pub(crate) toolstyle_nudge_toggle: TemplateChild<ToggleButton>,
        #[template_child]
        pub(crate) nudge_size_menubutton: TemplateChild<MenuButton>,
        #[template_child]
        pub(crate) nudge_size_scale: TemplateChild<gtk4::Scale>,
        #[template_child]
        pub(crate) toolstyle_slice_toggle: TemplateChild<ToggleButton>,
        #[template_child]
        pub(crate) toolstyle_colorpicker_toggle: TemplateChild<ToggleButton>,
        #[template_child]
        pub(crate) toolstyle_guide_toggle: TemplateChild<ToggleButton>,
        #[template_child]
        pub(crate) slice_size_menubutton: TemplateChild<MenuButton>,
        #[template_child]
        pub(crate) slice_size_scale: TemplateChild<gtk4::Scale>,
        #[template_child]
        pub(crate) verticalspace_menubutton: TemplateChild<MenuButton>,
        #[template_child]
        pub(crate) verticalspace_popover: TemplateChild<Popover>,
        #[template_child]
        pub(crate) verticalspace_popover_close_button: TemplateChild<Button>,
        #[template_child]
        pub(crate) verticalspace_limit_movement_vertical_bordersrow: TemplateChild<adw::SwitchRow>,
        #[template_child]
        pub(crate) verticalspace_limit_movement_horizontal_bordersrow:
            TemplateChild<adw::SwitchRow>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for RnToolsPage {
        const NAME: &'static str = "RnToolsPage";
        type Type = super::RnToolsPage;
        type ParentType = Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for RnToolsPage {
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

    impl WidgetImpl for RnToolsPage {}
}

glib::wrapper! {
    pub(crate) struct RnToolsPage(ObjectSubclass<imp::RnToolsPage>)
        @extends Widget,
        @implements gtk4::Accessible, gtk4::Buildable, gtk4::ConstraintTarget;
}

impl Default for RnToolsPage {
    fn default() -> Self {
        Self::new()
    }
}

impl RnToolsPage {
    pub(crate) fn new() -> Self {
        glib::Object::new()
    }

    #[allow(unused)]
    pub(crate) fn tool_style(&self) -> Option<ToolStyle> {
        let imp = self.imp();

        if imp.toolstyle_verticalspace_toggle.is_active() {
            Some(ToolStyle::VerticalSpace)
        } else if imp.toolstyle_offsetcamera_toggle.is_active() {
            Some(ToolStyle::OffsetCamera)
        } else if imp.toolstyle_zoom_toggle.is_active() {
            Some(ToolStyle::Zoom)
        } else if imp.toolstyle_laser_toggle.is_active() {
            Some(ToolStyle::Laser)
        } else if imp.toolstyle_nudge_toggle.is_active() {
            Some(ToolStyle::Nudge)
        } else if imp.toolstyle_slice_toggle.is_active() {
            Some(ToolStyle::Slice)
        } else if imp.toolstyle_colorpicker_toggle.is_active() {
            Some(ToolStyle::ColorPicker)
        } else if imp.toolstyle_guide_toggle.is_active() {
            Some(ToolStyle::Guide)
        } else {
            None
        }
    }

    #[allow(unused)]
    pub(crate) fn verticalspace_menubutton(&self) -> MenuButton {
        self.imp().verticalspace_menubutton.get()
    }

    #[allow(unused)]
    pub(crate) fn set_tool_style(&self, style: ToolStyle) {
        let imp = self.imp();

        match style {
            ToolStyle::VerticalSpace => imp.toolstyle_verticalspace_toggle.set_active(true),
            ToolStyle::OffsetCamera => imp.toolstyle_offsetcamera_toggle.set_active(true),
            ToolStyle::Zoom => imp.toolstyle_zoom_toggle.set_active(true),
            ToolStyle::Laser => imp.toolstyle_laser_toggle.set_active(true),
            ToolStyle::Nudge => imp.toolstyle_nudge_toggle.set_active(true),
            ToolStyle::Slice => imp.toolstyle_slice_toggle.set_active(true),
            ToolStyle::ColorPicker => imp.toolstyle_colorpicker_toggle.set_active(true),
            ToolStyle::Guide => imp.toolstyle_guide_toggle.set_active(true),
        }
    }

    pub(crate) fn init(&self, appwindow: &RnAppWindow) {
        let imp = self.imp();
        // for now doesn't do anything but for the close button later
        let verticalspace_popover = imp.verticalspace_popover.get();

        imp.toolstyle_verticalspace_toggle.connect_toggled(clone!(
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
                    .tools_config
                    .style = ToolStyle::VerticalSpace;

                if let Some(canvas) = appwindow.active_tab_canvas() {
                    let widget_flags = canvas.engine_mut().reinstall_pen_current_style();
                    canvas.emit_handle_widget_flags(widget_flags);
                };
            }
        ));

        imp.toolstyle_offsetcamera_toggle.connect_toggled(clone!(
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
                    .tools_config
                    .style = ToolStyle::OffsetCamera;

                if let Some(canvas) = appwindow.active_tab_canvas() {
                    let widget_flags = canvas.engine_mut().reinstall_pen_current_style();
                    canvas.emit_handle_widget_flags(widget_flags);
                };
            }
        ));

        imp.toolstyle_zoom_toggle.connect_toggled(clone!(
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
                    .tools_config
                    .style = ToolStyle::Zoom;

                if let Some(canvas) = appwindow.active_tab_canvas() {
                    let widget_flags = canvas.engine_mut().reinstall_pen_current_style();
                    canvas.emit_handle_widget_flags(widget_flags);
                };
            }
        ));

        imp.toolstyle_laser_toggle.connect_toggled(clone!(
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
                    .tools_config
                    .style = ToolStyle::Laser;

                if let Some(canvas) = appwindow.active_tab_canvas() {
                    let widget_flags = canvas.engine_mut().reinstall_pen_current_style();
                    canvas.emit_handle_widget_flags(widget_flags);
                };
            }
        ));

        imp.toolstyle_nudge_toggle.connect_toggled(clone!(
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
                    .tools_config
                    .style = ToolStyle::Nudge;

                if let Some(canvas) = appwindow.active_tab_canvas() {
                    let widget_flags = canvas.engine_mut().reinstall_pen_current_style();
                    canvas.emit_handle_widget_flags(widget_flags);
                };
            }
        ));

        imp.toolstyle_slice_toggle.connect_toggled(clone!(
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
                    .tools_config
                    .style = ToolStyle::Slice;

                if let Some(canvas) = appwindow.active_tab_canvas() {
                    let widget_flags = canvas.engine_mut().reinstall_pen_current_style();
                    canvas.emit_handle_widget_flags(widget_flags);
                };
            }
        ));

        imp.toolstyle_colorpicker_toggle.connect_toggled(clone!(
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
                    .tools_config
                    .style = ToolStyle::ColorPicker;

                if let Some(canvas) = appwindow.active_tab_canvas() {
                    let widget_flags = canvas.engine_mut().reinstall_pen_current_style();
                    canvas.emit_handle_widget_flags(widget_flags);
                };
            }
        ));

        imp.toolstyle_guide_toggle.connect_toggled(clone!(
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
                    .tools_config
                    .style = ToolStyle::Guide;

                if let Some(canvas) = appwindow.active_tab_canvas() {
                    let widget_flags = canvas.engine_mut().reinstall_pen_current_style();
                    canvas.emit_handle_widget_flags(widget_flags);
                };
            }
        ));

        imp.nudge_size_scale.connect_value_changed(clone!(
            #[weak]
            appwindow,
            move |scale| {
                appwindow
                    .engine_config()
                    .write()
                    .pens_config
                    .tools_config
                    .nudge_tool_config
                    .set_size(scale.value());
                if let Some(canvas) = appwindow.active_tab_canvas() {
                    canvas.queue_draw();
                }
            }
        ));

        imp.nudge_size_menubutton.connect_active_notify(clone!(
            #[weak(rename_to=toolspage)]
            self,
            move |menubutton| {
                if menubutton.is_active() {
                    toolspage.set_tool_style(ToolStyle::Nudge);
                }
            }
        ));

        imp.slice_size_scale.connect_value_changed(clone!(
            #[weak]
            appwindow,
            move |scale| {
                appwindow
                    .engine_config()
                    .write()
                    .pens_config
                    .tools_config
                    .slice_tool_config
                    .set_size(scale.value());
                if let Some(canvas) = appwindow.active_tab_canvas() {
                    canvas.queue_draw();
                }
            }
        ));

        imp.slice_size_menubutton.connect_active_notify(clone!(
            #[weak(rename_to=toolspage)]
            self,
            move |menubutton| {
                if menubutton.is_active() {
                    toolspage.set_tool_style(ToolStyle::Slice);
                }
            }
        ));

        imp.verticalspace_menubutton.connect_active_notify(clone!(
            #[weak(rename_to=toolspage)]
            self,
            move |menubutton| {
                if menubutton.is_active() {
                    toolspage.set_tool_style(ToolStyle::VerticalSpace);
                }
            }
        ));

        imp.verticalspace_popover_close_button
            .connect_clicked(clone!(
                #[weak]
                verticalspace_popover,
                move |_| {
                    verticalspace_popover.popdown();
                }
            ));

        imp.verticalspace_limit_movement_vertical_bordersrow
            .get()
            .connect_active_notify(clone!(
                #[weak]
                appwindow,
                move |row| {
                    if appwindow
                        .engine_config()
                        .read()
                        .pens_config
                        .tools_config
                        .verticalspace_tool_config
                        .limit_movement_vertical_borders
                        != row.is_active()
                    {
                        appwindow
                            .engine_config()
                            .write()
                            .pens_config
                            .tools_config
                            .verticalspace_tool_config
                            .limit_movement_vertical_borders = row.is_active();
                    }
                }
            ));
        imp.verticalspace_limit_movement_horizontal_bordersrow
            .get()
            .connect_active_notify(clone!(
                #[weak]
                appwindow,
                move |row| {
                    if appwindow
                        .engine_config()
                        .read()
                        .pens_config
                        .tools_config
                        .verticalspace_tool_config
                        .limit_movement_horizontal_borders
                        != row.is_active()
                    {
                        appwindow
                            .engine_config()
                            .write()
                            .pens_config
                            .tools_config
                            .verticalspace_tool_config
                            .limit_movement_horizontal_borders = row.is_active();
                    }
                }
            ));
    }

    pub(crate) fn refresh_ui(&self, appwindow: &RnAppWindow) {
        let tools_config = appwindow
            .engine_config()
            .read()
            .pens_config
            .tools_config
            .clone();

        self.set_tool_style(tools_config.style);

        let imp = self.imp();
        imp.nudge_size_scale
            .set_value(tools_config.nudge_tool_config.size());
        imp.slice_size_scale
            .set_value(tools_config.slice_tool_config.size());
        imp.verticalspace_limit_movement_vertical_bordersrow
            .set_active(
                tools_config
                    .verticalspace_tool_config
                    .limit_movement_vertical_borders,
            );
        imp.verticalspace_limit_movement_horizontal_bordersrow
            .set_active(
                tools_config
                    .verticalspace_tool_config
                    .limit_movement_horizontal_borders,
            );
    }
}
