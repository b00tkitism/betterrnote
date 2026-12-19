# Changelog (fork)

Changes on top of upstream Rnote `8f2c599d`.

## Unreleased

### Added
- A **Smoothed** path-modelling option for the brush, with an adjustable **Smoothness** (0–100 %). It is a Gaussian smoother that works along the stroke's length, modelled on the reference application: the effect is the same at any zoom, stroke ends are kept, and high values straighten strokes. Smoothing runs in real time: parts of the stroke that can't change anymore are committed while you draw, and the rest is previewed.
  - Code: `rnote_compose::penpath::smoothing`, `rnote_compose::builders::PenPathSmoothedBuilder`, `PenPathBuilderType::Smoothed`, `BrushConfig::smoothness`.
- Unit tests for smoothing and the smoothed builder, and an engine-level brush integration test.
- Project documents: feature parity matrix, architecture, plan, tasks, test plan, performance, platform support, license compliance.
- `scripts/win-env.sh`, for building the engine crates against MSYS2 UCRT64.

### Fixed
- `build-aux/cargo_build.py` failed on Windows (MSYS2 UCRT64 Python) because it called `env` and `cp` through `cmd.exe`. It now calls cargo directly and copies with Python.
