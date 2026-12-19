# Tasks

The highest-priority unblocked task comes first.

| ID | Task | Feature | Status |
|---|---|---|---|
| T-000 | Pin the reference Concepts version (version resource or about-dialog string in IDA) | — | NOT_STARTED |
| T-001 | Gaussian smoothing algorithm and incremental smoother | SMO-001/002/004 | TESTED |
| T-002 | `PenPathSmoothedBuilder`, `PenPathBuilderType::Smoothed`, `BrushConfig::smoothness`, UI row | SMO-001 | TESTED (engine integration test; launch check passes; drawing not yet checked by hand) |
| T-003 | Raw input samples on `BrushStroke` plus format migration | STR-002 | NOT_STARTED |
| T-004 | Re-smooth selection from raw input | SMO-003 | NOT_STARTED |
| T-005 | Camera rotation (engine) | CAN-006 | NOT_STARTED |
| T-006 | Two-finger rotate gesture and reset rotation | CAN-007/008 | NOT_STARTED |
| T-007 | Trace where the GaussianParameter `scale` is set in the reference (confirm it is the zoom) | SMO-001 | NOT_STARTED |
| T-008 | History and file round-trip tests | TST-001 | NOT_STARTED |
| T-009 | Benchmark harness (stroke generation, rendering, load/save) | PERF-001 | NOT_STARTED |
| T-010 | Smoothness increase/decrease shortcuts | SMO-005 | NOT_STARTED |
