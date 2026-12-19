//! Micro-benchmarks for the engine (T-009 / PERF-001).
//!
//! They are ignored by default. Run them in release mode:
//! `cargo test --release -p rnote-engine bench -- --ignored --nocapture --test-threads=1`
//!
//! Every benchmark runs a few times and prints the median and the minimum wall-clock time.
//! The numbers are only comparable on the same machine.

use crate::Engine;
use crate::engine::EngineSnapshot;
use crate::pens::PenStyle;
use crate::strokes::Content;
use crate::strokes::content::GeneratedContentImages;
use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use rnote_compose::PenEvent;
use rnote_compose::builders::PenPathBuilderType;
use rnote_compose::penpath::Element;
use rnote_compose::penpath::smoothing::GaussianSmoothing;
use std::collections::HashSet;
use std::time::{Duration, Instant};

const RUNS: usize = 5;

fn measure(name: &str, unit_count: usize, unit: &str, mut f: impl FnMut()) {
    let mut times: Vec<Duration> = (0..RUNS)
        .map(|_| {
            let start = Instant::now();
            f();
            start.elapsed()
        })
        .collect();
    times.sort();
    let median = times[RUNS / 2];
    let min = times[0];
    let per_unit = median.as_secs_f64() * 1e6 / unit_count.max(1) as f64;
    println!(
        "BENCH {name:<44} median {:>10.3} ms  min {:>10.3} ms  ({per_unit:.2} µs/{unit}, n={unit_count})",
        median.as_secs_f64() * 1e3,
        min.as_secs_f64() * 1e3,
    );
}

/// A deterministic, wavy pen path with varying pressure.
fn stroke_points(i: usize, n_points: usize) -> Vec<Element> {
    let x0 = (i % 50) as f64 * 40.0;
    let y0 = (i / 50) as f64 * 40.0;
    (0..n_points)
        .map(|j| {
            let t = j as f64 / n_points as f64;
            Element::new(
                Vector2::new(x0 + t * 35.0, y0 + 10.0 * (t * 12.0 + i as f64).sin()),
                0.3 + 0.5 * (t * 7.0).sin().abs(),
            )
        })
        .collect()
}

fn engine_with_builder(builder: PenPathBuilderType) -> Engine {
    let mut engine = Engine::default();
    engine.config.write().pens_config.brush_config.builder_type = builder;
    let _ = engine.change_pen_style(PenStyle::Brush);
    engine
}

fn draw_strokes(engine: &mut Engine, n_strokes: usize, n_points: usize) {
    let now = Instant::now();
    for i in 0..n_strokes {
        let points = stroke_points(i, n_points);
        for element in &points {
            let _ = engine.handle_pen_event(
                PenEvent::Down {
                    element: *element,
                    modifier_keys: HashSet::new(),
                },
                None,
                now,
            );
        }
        let _ = engine.handle_pen_event(
            PenEvent::Up {
                element: *points.last().unwrap(),
                modifier_keys: HashSet::new(),
            },
            None,
            now,
        );
    }
}

const N_STROKES: usize = 1000;
const N_POINTS: usize = 100;

#[test]
#[ignore = "benchmark"]
fn bench_stroke_input() {
    for builder in [PenPathBuilderType::Simple, PenPathBuilderType::Smoothed] {
        measure(
            &format!("input: {N_STROKES} strokes x {N_POINTS} pts ({builder:?})"),
            N_STROKES * N_POINTS,
            "pt",
            || {
                let mut engine = engine_with_builder(builder);
                draw_strokes(&mut engine, N_STROKES, N_POINTS);
                assert_eq!(engine.store.stroke_keys_unordered().len(), N_STROKES);
            },
        );
    }
}

#[test]
#[ignore = "benchmark"]
fn bench_gaussian_smoothing() {
    let points = stroke_points(0, 10_000);
    for smoothness in [0.25, 0.75] {
        let smoothing = GaussianSmoothing::new(smoothness, 1.0);
        measure(
            &format!("smoothing: 10k pts, s={smoothness}"),
            points.len(),
            "pt",
            || {
                std::hint::black_box(smoothing.smooth(&points));
            },
        );
    }
}

#[test]
#[ignore = "benchmark"]
fn bench_rendering_and_queries() {
    let mut engine = engine_with_builder(PenPathBuilderType::Simple);
    draw_strokes(&mut engine, N_STROKES, N_POINTS);
    let keys = engine.store.stroke_keys_unordered();
    let all = Aabb::new(Vector2::splat(-1e5), Vector2::splat(1e5));
    // The store's own regeneration skips strokes that are still marked as being rendered by a background task,
    // so the image generation is measured directly.
    for zoom in [0.25, 1.0, 4.0] {
        measure(
            &format!("render images: {N_STROKES} strokes, zoom {zoom}"),
            keys.len(),
            "stroke",
            || {
                let mut n_images = 0;
                for &key in &keys {
                    let stroke = engine.store.get_stroke_ref(key).unwrap();
                    match stroke.gen_images(all, zoom).unwrap() {
                        GeneratedContentImages::Full(images)
                        | GeneratedContentImages::Partial { images, .. } => {
                            n_images += images.len()
                        }
                    }
                }
                assert!(n_images >= keys.len());
            },
        );
    }
    let viewport = Aabb::new(Vector2::new(200.0, 200.0), Vector2::new(1000.0, 800.0));
    measure("query: keys in a viewport, x1000", 1000, "query", || {
        for _ in 0..1000 {
            std::hint::black_box(
                engine
                    .store
                    .stroke_keys_as_rendered_intersecting_bounds(viewport),
            );
        }
    });
}

#[test]
#[ignore = "benchmark"]
fn bench_save_load() {
    let mut engine = engine_with_builder(PenPathBuilderType::Smoothed);
    draw_strokes(&mut engine, N_STROKES, N_POINTS);
    let mut bytes = vec![];
    measure(
        &format!("save .rnote: {N_STROKES} strokes"),
        N_STROKES,
        "stroke",
        || {
            bytes = futures::executor::block_on(engine.save_as_rnote_bytes("bench.rnote".into()))
                .unwrap()
                .unwrap();
        },
    );
    println!("BENCH .rnote size: {} KiB", bytes.len() / 1024);
    measure(
        &format!("load .rnote: {N_STROKES} strokes"),
        N_STROKES,
        "stroke",
        || {
            let snapshot =
                futures::executor::block_on(EngineSnapshot::load_from_rnote_bytes(bytes.clone()))
                    .unwrap();
            let mut loaded = Engine::default();
            let _ = loaded.load_snapshot(snapshot);
            assert_eq!(loaded.store.stroke_keys_unordered().len(), N_STROKES);
        },
    );
}
