# Performance

Measured results are in the table under *Benchmark results*. Everything else in this file is a target or an analysis, not a measurement.

## Targets (from the specification)

- 60 FPS interaction (16.67 ms per frame); 120 FPS on capable hardware (8.33 ms per frame).
- Under 20 ms end-to-end stroke latency where the hardware allows it.
- A defined benchmark with 100,000 or more strokes.

## Analysis of the smoothing cost (not a benchmark)

- Per input event the incremental smoother evaluates each newly stable element, and the preview re-evaluates the unstable tail.
- Each evaluation costs 2·ceil(3σ/d)+1 samples, and each sample is a binary search over the arc lengths.
- At smoothness 0.5 and zoom 1: σ = 30 px, d = 5 px, so 37 samples per element.
- At smoothness 0.99: σ = 2970 px, d = 5 px, so 3,565 samples per element. The tail can then hold many elements, so this case needs to be measured (T-009).

## Benchmark harness (T-009)

`crates/rnote-engine/src/tests/bench.rs`: plain `std::time` benchmarks, ignored by default, no extra dependency. Run with:

```
source scripts/win-env.sh
cargo test --release -p rnote-engine bench -- --ignored --nocapture --test-threads=1
```

Each benchmark runs 5 times; the table gives the median. Strokes are generated deterministically (a wavy path with varying pressure, 100 points, about 35 px long).

## Benchmark results

Run on 2026-12-18, commit after `4630b236`, release profile, engine only (no GTK, no GPU, single thread unless the engine itself spawns tasks).
Machine: Intel Core i7-12700H, 16 GB RAM, Windows 10 Pro 10.0.19045, toolchain stable-x86_64-pc-windows-gnu (rustc 1.100.1). One run, on a machine with other programs open.

| Benchmark | Median | Per unit |
|---|---|---|
| Pen input, 1,000 strokes × 100 points, Simple builder | 548 ms | 5.5 µs per point |
| Pen input, 1,000 strokes × 100 points, Smoothed builder | 433 ms | 4.3 µs per point |
| Gaussian smoothing, 10,000 points, smoothness 0.25 | 2.9 ms | 0.29 µs per point |
| Gaussian smoothing, 10,000 points, smoothness 0.75 | 9.6 ms | 0.96 µs per point |
| Stroke image generation, 1,000 strokes, zoom 0.25 | 83 ms | 83 µs per stroke |
| Stroke image generation, 1,000 strokes, zoom 1 | 149 ms | 149 µs per stroke |
| Stroke image generation, 1,000 strokes, zoom 4 | 347 ms | 347 µs per stroke |
| Viewport query (spatial index), 1,000 strokes in the store | 13 ms per 1,000 queries | 13 µs per query |
| Save `.rnote`, 1,000 strokes (1,805 KiB file) | 275 ms | 275 µs per stroke |
| Load `.rnote`, 1,000 strokes | 263 ms | 263 µs per stroke |

What these do and do not show:

- Pen input costs a few microseconds per point, far below the 16.67 ms frame budget. This includes the engine's own background render tasks being queued. It is **not** an end-to-end latency figure: GTK event delivery, compositing and display are not measured.
- The Smoothed builder is not slower than the Simple one in this run.
- Stroke image generation is the dominant cost and grows with zoom (more pixels). Regenerating 1,000 visible strokes after a zoom change takes 0.15–0.35 s of CPU time on one thread; the app spreads this over rayon threads, which is not measured here.
- **Not measured:** frame rate, pan/zoom smoothness, the 100,000-stroke document from the specification, high smoothness values (0.9, 0.99), GPU time.

## Still to measure

- A 100,000-stroke document (load, save, viewport query, pan).
- The smoothing tail cost at s ∈ {0.9, 0.99}.
- Frame times in the running app.
