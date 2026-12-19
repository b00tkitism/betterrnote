// Fullscreen flicker test: plain GTK, no Rnote code. Starts fullscreen, F11 toggles.
use gtk4::prelude::*;
use gtk4::{gio, glib};

fn main() -> glib::ExitCode {
    let app = gtk4::Application::builder().application_id("org.example.FullscreenTest").build();
    app.connect_activate(|app| {
        let window = gtk4::ApplicationWindow::builder().application(app).title("Fullscreen test").default_width(900).default_height(600).build();
        let header = gtk4::HeaderBar::new();
        let menu = gio::Menu::new();
        for i in 1..=5 { menu.append(Some(&format!("Menu item {i}")), None); }
        header.pack_end(&gtk4::MenuButton::builder().icon_name("open-menu-symbolic").menu_model(&menu).build());
        window.set_titlebar(Some(&header));

        let body = gtk4::Box::new(gtk4::Orientation::Horizontal, 12);
        let list = gtk4::ListBox::new();
        for i in 1..=12 { list.append(&gtk4::Label::builder().label(format!("Folder {i}")).margin_top(8).margin_bottom(8).margin_start(12).xalign(0.0).build()); }
        let side = gtk4::ScrolledWindow::builder().child(&list).width_request(260).build();
        body.append(&side);
        let col = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
        col.set_hexpand(true);
        for i in 1..=6 { col.append(&gtk4::Button::with_label(&format!("Button {i}"))); }
        col.append(&gtk4::DropDown::from_strings(&["Automatic", "Vulkan", "OpenGL"]));
        col.append(&gtk4::Switch::builder().halign(gtk4::Align::Start).build());
        col.append(&gtk4::Scale::with_range(gtk4::Orientation::Horizontal, 0.0, 100.0, 1.0));
        body.append(&col);
        window.set_child(Some(&body));

        let keys = gtk4::EventControllerKey::new();
        let w = window.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::F11 { if w.is_fullscreen() { w.unfullscreen() } else { w.fullscreen() } }
            glib::Propagation::Proceed
        });
        window.add_controller(keys);
        window.fullscreen();
        window.present();
    });
    app.run()
}
