# GTK issue draft: fullscreen window flashes black when a popup opens (Windows, DirectComposition)

Status: **not filed yet.** This is a draft for the GTK issue tracker (https://gitlab.gnome.org/GNOME/gtk/-/issues).
`main.rs` and `Cargo.toml` in this folder are the reproducer. It is plain GTK, with no Rnote code.

## Title

win32: fullscreen window shows a black frame whenever a popover opens (GSK Vulkan/GL with DirectComposition)

## Environment

- GTK 4.24.2 (MSYS2 UCRT64 packages), gtk4-rs 0.11.5
- Windows 10 Pro 22H2 (build 19045)
- Intel Iris Xe Graphics, driver 32.0.101.7082. A USB virtual display driver is also installed ("USB Mobile Monitor Virtual Display").
- `GSK_RENDERER=vulkan` with `GDK_DEBUG=dcomp`. The flicker is the same with `GSK_RENDERER=gl`.

## Steps

1. Build and run the reproducer: `GSK_RENDERER=vulkan GDK_DEBUG=dcomp cargo run`. It opens a fullscreen window; F11 toggles fullscreen.
2. Open the menu button in the header bar, or the drop-down.

## Expected

The popup opens over the window, and the window's content stays visible.

## Actual

Each time a popup opens, the whole fullscreen window is black for a moment.

## Observations

- With the same window maximized or as a normal window, popups open without flicker.
- Without `GDK_DEBUG=dcomp` there is no flicker. But then neither GPU renderer can be used ("Vulkan requires Direct Composition", "OpenGL requires Direct Composition") and GSK falls back to cairo.
- Separately, transparent parts of windows and popups (shadow area, popover arrow) are drawn black on this machine, also in gtk4-widget-factory.
