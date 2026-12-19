# Platform Support

| Platform | Status | Evidence |
|---|---|---|
| Windows 10/11 (x86_64, MSYS2 UCRT64, GTK4) | Builds and launches | Windows 10 Pro 19045: `meson compile` and `meson install` succeed; the app runs for 15 s without errors |
| Linux (GTK4, Flatpak) | Supported upstream | Not rebuilt in this effort; no Linux host available (WSL is not installed) |
| macOS | Supported upstream | Not rebuilt; no macOS host |
| Android, iPadOS, iOS, ChromeOS | BLOCKED | No mobile frontend. The engine depends on cairo, glib, gio and librsvg (GTK only behind the `ui` feature). A mobile target needs an engine extraction study (render backend independent of cairo, or cairo cross-compiled), a new frontend (e.g. Flutter + Rust FFI), the SDKs and physical devices. None are available on this machine. |

## Building on Windows (as done here)

1. Install MSYS2 at `C:\msys64`, then in UCRT64 install `mingw-w64-ucrt-x86_64-{gtk4,libadwaita,poppler,librsvg,meson,pkgconf,gcc,clang,gettext-tools,appstream,desktop-file-utils,angleproject}`.
2. Rust: `rustup toolchain install stable-x86_64-pc-windows-gnu`. The workspace needs rustc ≥ 1.92 (the gtk-rs 0.22 crates require it).
3. As documented upstream, rename `/ucrt64/lib/libpthread.dll.a` to `.bak`.
4. Without Windows Developer Mode, git can't create the symlinks `crates/rnote-ui/po/zh_{CN,HK,SG,TW}.po`. Copy their targets (`zh_Hans.po`, `zh_Hant.po`) over them and mark them `git update-index --skip-worktree`.
5. From a UCRT64 shell:
   ```bash
   meson setup --prefix=C:/msys64/ucrt64 -Dprofile=devel _mesonbuild
   meson compile -C _mesonbuild
   meson install -C _mesonbuild
   ```
   The app looks up its data relative to its own executable (`<exe>/../share`), so run the installed binary `C:\msys64\ucrt64\bin\rnote.exe`.
6. For engine-only work outside meson: `source scripts/win-env.sh && cargo test -p rnote-compose -p rnote-engine`.

The fix to `build-aux/cargo_build.py` was needed on Windows. The script used to call the shell utilities `env` and `cp`, which aren't available when Python runs `subprocess(shell=True)` with `cmd.exe`; it now calls cargo directly and copies with `shutil`.
