# Performance

There are no benchmark results yet. Nothing in this file is a measured claim until a results table appears below.

## Targets (from the specification)

- 60 FPS interaction (16.67 ms per frame); 120 FPS on capable hardware (8.33 ms per frame).
- Under 20 ms end-to-end stroke latency where the hardware allows it.
- A defined benchmark with 100,000 or more strokes.

## Analysis of the smoothing cost (not a benchmark)

- Per input event the incremental smoother evaluates each newly stable element, and the preview re-evaluates the unstable tail.
- Each evaluation costs 2·ceil(3σ/d)+1 samples, and each sample is a binary search over the arc lengths.
- At smoothness 0.5 and zoom 1: σ = 30 px, d = 5 px, so 37 samples per element.
- At smoothness 0.99: σ = 2970 px, d = 5 px, so 3,565 samples per element. The tail can then hold many elements, so this case needs to be measured (T-009).

## Benchmark plan (T-009)

`criterion` benches in `rnote-compose` and `rnote-engine` (the dependency still needs to be approved):

- stroke generation per builder type;
- the smoothing tail cost at s ∈ {0.25, 0.5, 0.9, 0.99};
- stroke rendering;
- `.rnote` load and save of a generated 100k-stroke document;
- spatial queries.

The hardware and conditions will be recorded with every result.

## Test machine

Windows 10 Pro 10.0.19045. CPU and GPU details will be recorded with the first benchmark run.
