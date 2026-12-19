//! Slicing: cutting the part of a path away that lies inside a capsule (a line segment with a radius).
//!
//! Modelled on the reference application's slice tool (see `docs/reference/concepts-engine.md`):
//! the tool sweeps a capsule from its previous to its current position, and every stroke it crosses
//! is replaced by the pieces that remain outside of it. The cuts are exact, segments are split where
//! they enter and leave the capsule.

use super::{Element, PenPath, Segment};
use p2d::math::Vector2;

/// Parts of a segment shorter than this (as a fraction of the segment) are dropped.
const MIN_PART: f64 = 1e-9;

fn distance_to_segment(p: Vector2, a: Vector2, b: Vector2) -> f64 {
    let ab = b - a;
    let len_sq = ab.length_squared();
    let t = if len_sq > 0.0 {
        ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a + ab * t - p).length()
}

/// The area that is cut away.
struct Region<'a> {
    /// The signed distance to the edge of the area: negative inside. Must be convex.
    signed_dist: &'a dyn Fn(Vector2) -> f64,
    /// A box that contains the area.
    lo: Vector2,
    hi: Vector2,
    /// The distance between the positions at which curves are tested.
    step: f64,
}

/// The position on a segment that starts at `start`, at the parameter `t`.
fn position(start: Vector2, segment: &Segment, t: f64) -> Vector2 {
    match segment {
        Segment::LineTo { end } => start.lerp(end.pos, t),
        Segment::QuadBezTo { cp, end } => start.lerp(*cp, t).lerp(cp.lerp(end.pos, t), t),
        Segment::CubBezTo { cp1, cp2, end } => cubic_blossom(start, *cp1, *cp2, end.pos, t, t, t),
    }
}

/// The blossom of a cubic Bézier curve: de Casteljau's algorithm with a different parameter on every level.
fn cubic_blossom(
    p0: Vector2,
    p1: Vector2,
    p2: Vector2,
    p3: Vector2,
    u: f64,
    v: f64,
    w: f64,
) -> Vector2 {
    let (q0, q1, q2) = (p0.lerp(p1, u), p1.lerp(p2, u), p2.lerp(p3, u));
    q0.lerp(q1, v).lerp(q1.lerp(q2, v), w)
}

/// The element on a segment at the parameter `t`.
fn element(start: &Element, segment: &Segment, t: f64) -> Element {
    let end = segment.end();
    if t <= 0.0 {
        return *start;
    }
    if t >= 1.0 {
        return end;
    }
    let pressure = start.pressure + (end.pressure - start.pressure) * t;
    Element::new(position(start.pos, segment, t), pressure).with_sample_data_of(if t < 0.5 {
        start
    } else {
        &end
    })
}

/// The part of a segment between the parameters `t0` and `t1`, as its start element and the segment.
fn part(start: &Element, segment: &Segment, t0: f64, t1: f64) -> (Element, Segment) {
    let from = element(start, segment, t0);
    let end = element(start, segment, t1);
    let segment = match segment {
        Segment::LineTo { .. } => Segment::LineTo { end },
        Segment::QuadBezTo { cp, end: old_end } => Segment::QuadBezTo {
            cp: start.pos.lerp(*cp, t0).lerp(cp.lerp(old_end.pos, t0), t1),
            end,
        },
        Segment::CubBezTo {
            cp1,
            cp2,
            end: old_end,
        } => Segment::CubBezTo {
            cp1: cubic_blossom(start.pos, *cp1, *cp2, old_end.pos, t0, t0, t1),
            cp2: cubic_blossom(start.pos, *cp1, *cp2, old_end.pos, t0, t1, t1),
            end,
        },
    };
    (from, segment)
}

/// The parameter between `outside` and `inside` where the segment crosses the edge of the capsule.
fn crossing(
    start: Vector2,
    segment: &Segment,
    region: &Region,
    mut outside: f64,
    mut inside: f64,
) -> f64 {
    for _ in 0..48 {
        let mid = (outside + inside) * 0.5;
        if (region.signed_dist)(position(start, segment, mid)) < 0.0 {
            inside = mid;
        } else {
            outside = mid;
        }
    }
    (outside + inside) * 0.5
}

/// The parameter ranges of a segment that are inside the capsule, in ascending order.
fn inside_ranges(start: Vector2, segment: &Segment, region: &Region) -> Vec<(f64, f64)> {
    let dist = |t: f64| (region.signed_dist)(position(start, segment, t));
    let control_points: &[Vector2] = match segment {
        Segment::LineTo { end } => &[start, end.pos],
        Segment::QuadBezTo { cp, end } => &[start, *cp, end.pos],
        Segment::CubBezTo { cp1, cp2, end } => &[start, *cp1, *cp2, end.pos],
    };
    // The curve is inside the hull of its control points: when all of them are on one far side, it is not touched.
    let (lo, hi) = (region.lo, region.hi);
    if control_points.iter().all(|p| p.x < lo.x)
        || control_points.iter().all(|p| p.x > hi.x)
        || control_points.iter().all(|p| p.y < lo.y)
        || control_points.iter().all(|p| p.y > hi.y)
    {
        return vec![];
    }

    // Samples at which the segment is tested. Between two of them it enters or leaves the capsule at most once.
    let samples: Vec<f64> = if let Segment::LineTo { .. } = segment {
        // The distance of a capsule to a point moving along a line is convex, so there is a single
        // range inside, around the nearest position.
        let (mut t0, mut t1) = (0.0, 1.0);
        for _ in 0..60 {
            let (m0, m1) = (t0 + (t1 - t0) / 3.0, t1 - (t1 - t0) / 3.0);
            if dist(m0) <= dist(m1) {
                t1 = m1;
            } else {
                t0 = m0;
            }
        }
        vec![0.0, (t0 + t1) * 0.5, 1.0]
    } else {
        let hull_len: f64 = control_points
            .windows(2)
            .map(|p| (p[1] - p[0]).length())
            .sum();
        let n = (hull_len / region.step.max(1e-6)).ceil().clamp(4.0, 4096.0) as usize;
        (0..=n).map(|i| i as f64 / n as f64).collect()
    };

    let mut ranges: Vec<(f64, f64)> = vec![];
    let mut range_start: Option<f64> = None;
    let mut prev: Option<(f64, bool)> = None;
    for &t in &samples {
        let inside = dist(t) < 0.0;
        match (prev, inside) {
            (None, true) => range_start = Some(t),
            (Some((prev_t, false)), true) => {
                range_start = Some(crossing(start, segment, region, prev_t, t));
            }
            (Some((prev_t, true)), false) => {
                let end = crossing(start, segment, region, t, prev_t);
                if let Some(start) = range_start.take() {
                    ranges.push((start, end));
                }
            }
            _ => {}
        }
        prev = Some((t, inside));
    }
    if let Some(start) = range_start {
        ranges.push((start, 1.0));
    }
    ranges
}

/// Cuts away the part of the path that is nearer than `radius` to the line segment from `a` to `b`.
///
/// Returns `None` when the path is not touched, else the pieces that remain, in the order of the path.
/// There are no pieces left when the whole path is inside.
pub fn slice_path(path: &PenPath, a: Vector2, b: Vector2, radius: f64) -> Option<Vec<PenPath>> {
    if !(radius.is_finite() && radius > 0.0 && a.is_finite() && b.is_finite()) {
        return None;
    }
    slice_path_region(
        path,
        &Region {
            signed_dist: &|p| distance_to_segment(p, a, b) - radius,
            lo: a.min(b) - Vector2::splat(radius),
            hi: a.max(b) + Vector2::splat(radius),
            step: radius * 0.5,
        },
    )
}

/// Cuts away the part of the path that is nearer than `margin` to the box from `mins` to `maxs`
/// (a rectangle with rounded corners when the margin is not zero).
///
/// Returns the same as [slice_path].
pub fn slice_path_with_box(
    path: &PenPath,
    mins: Vector2,
    maxs: Vector2,
    margin: f64,
) -> Option<Vec<PenPath>> {
    if !(mins.is_finite() && maxs.is_finite() && margin.is_finite() && margin >= 0.0)
        || mins.x > maxs.x
        || mins.y > maxs.y
    {
        return None;
    }
    let size = maxs - mins;
    let step = (size.x.min(size.y) * 0.5 + margin) * 0.5;
    if step <= 0.0 {
        return None;
    }
    let (center, half) = ((mins + maxs) * 0.5, size * 0.5);
    slice_path_region(
        path,
        &Region {
            signed_dist: &|p| {
                // The signed distance to a box.
                let d = (p - center).abs() - half;
                d.max(Vector2::ZERO).length() + d.x.max(d.y).min(0.0) - margin
            },
            lo: mins - Vector2::splat(margin),
            hi: maxs + Vector2::splat(margin),
            step,
        },
    )
}

fn slice_path_region(path: &PenPath, region: &Region) -> Option<Vec<PenPath>> {
    let mut touched = false;
    let mut pieces: Vec<PenPath> = vec![];
    let mut current: Option<PenPath> = None;
    let mut start = path.start;

    for segment in &path.segments {
        let inside = inside_ranges(start.pos, segment, region);
        if inside.is_empty() {
            current
                .get_or_insert_with(|| PenPath::new(start))
                .segments
                .push(*segment);
        } else {
            touched = true;
            // The ranges outside of the capsule are what is left between the ranges inside.
            let mut outside = vec![];
            let mut t = 0.0;
            for &(from, to) in &inside {
                outside.push((t, from));
                t = to;
            }
            outside.push((t, 1.0));

            for (t0, t1) in outside {
                if t1 - t0 > MIN_PART {
                    let (from, part) = part(&start, segment, t0, t1);
                    if t0 > 0.0 {
                        pieces.extend(current.take());
                    }
                    current
                        .get_or_insert_with(|| PenPath::new(from))
                        .segments
                        .push(part);
                }
                if t1 < 1.0 {
                    pieces.extend(current.take());
                }
            }
        }
        start = segment.end();
    }
    pieces.extend(current);
    pieces.retain(|p| !p.segments.is_empty());

    // A path without segments is a single point.
    if path.segments.is_empty() && (region.signed_dist)(path.start.pos) < 0.0 {
        touched = true;
    }
    touched.then_some(pieces)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line_path(points: &[(f64, f64)]) -> PenPath {
        let mut elements = points
            .iter()
            .enumerate()
            .map(|(i, &(x, y))| Element::new(Vector2::new(x, y), 0.1 * (i + 1) as f64));
        let mut path = PenPath::new(elements.next().unwrap());
        path.segments
            .extend(elements.map(|end| Segment::LineTo { end }));
        path
    }

    fn anchors(path: &PenPath) -> Vec<Vector2> {
        path.anchors()
    }

    fn assert_pos(p: Vector2, x: f64, y: f64) {
        assert!(
            (p - Vector2::new(x, y)).length() < 1e-6,
            "{p:?} != ({x}, {y})"
        );
    }

    #[test]
    fn a_cut_across_a_line_leaves_two_pieces_ending_at_the_capsule() {
        let path = line_path(&[(0.0, 0.0), (100.0, 0.0)]);
        // A vertical cut at x = 40 with a radius of 5.
        let pieces = slice_path(
            &path,
            Vector2::new(40.0, -20.0),
            Vector2::new(40.0, 20.0),
            5.0,
        )
        .unwrap();
        assert_eq!(pieces.len(), 2);
        assert_pos(anchors(&pieces[0])[0], 0.0, 0.0);
        assert_pos(anchors(&pieces[0])[1], 35.0, 0.0);
        assert_pos(anchors(&pieces[1])[0], 45.0, 0.0);
        assert_pos(anchors(&pieces[1])[1], 100.0, 0.0);
        // The pressure is interpolated at the cuts.
        assert!((pieces[0].segments[0].end().pressure - (0.1 + 0.1 * 0.35)).abs() < 1e-6);
        assert!((pieces[1].start.pressure - (0.1 + 0.1 * 0.45)).abs() < 1e-6);
    }

    #[test]
    fn untouched_paths_are_reported_as_such() {
        let path = line_path(&[(0.0, 0.0), (100.0, 0.0)]);
        assert!(
            slice_path(
                &path,
                Vector2::new(40.0, 10.0),
                Vector2::new(40.0, 20.0),
                5.0
            )
            .is_none()
        );
        assert!(
            slice_path(
                &path,
                Vector2::new(200.0, 0.0),
                Vector2::new(300.0, 0.0),
                5.0
            )
            .is_none()
        );
        // Invalid input does nothing.
        assert!(slice_path(&path, Vector2::new(40.0, 0.0), Vector2::new(40.0, 0.0), 0.0).is_none());
        assert!(slice_path(&path, Vector2::new(f64::NAN, 0.0), Vector2::ZERO, 5.0).is_none());
    }

    #[test]
    fn cutting_an_end_or_everything() {
        let path = line_path(&[(0.0, 0.0), (50.0, 0.0), (100.0, 0.0)]);
        // The start is cut off.
        let pieces =
            slice_path(&path, Vector2::new(0.0, 0.0), Vector2::new(0.0, 0.0), 10.0).unwrap();
        assert_eq!(pieces.len(), 1);
        assert_pos(anchors(&pieces[0])[0], 10.0, 0.0);
        assert_eq!(pieces[0].segments.len(), 2);
        // The end is cut off.
        let pieces = slice_path(
            &path,
            Vector2::new(100.0, 0.0),
            Vector2::new(120.0, 0.0),
            10.0,
        )
        .unwrap();
        assert_eq!(pieces.len(), 1);
        assert_pos(*anchors(&pieces[0]).last().unwrap(), 90.0, 0.0);
        // The capsule covers the whole path: nothing is left.
        let pieces = slice_path(
            &path,
            Vector2::new(-10.0, 0.0),
            Vector2::new(110.0, 0.0),
            10.0,
        )
        .unwrap();
        assert!(pieces.is_empty());
    }

    #[test]
    fn whole_segments_inside_are_removed_and_anchors_outside_are_kept() {
        let path = line_path(&[
            (0.0, 0.0),
            (30.0, 0.0),
            (40.0, 0.0),
            (50.0, 0.0),
            (100.0, 0.0),
        ]);
        // A wide cut from x = 28 to 52 removes the two short segments in the middle.
        let pieces = slice_path(
            &path,
            Vector2::new(40.0, -20.0),
            Vector2::new(40.0, 20.0),
            12.0,
        )
        .unwrap();
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0].segments.len(), 1);
        assert_pos(*anchors(&pieces[0]).last().unwrap(), 28.0, 0.0);
        assert_pos(anchors(&pieces[1])[0], 52.0, 0.0);
        assert_pos(*anchors(&pieces[1]).last().unwrap(), 100.0, 0.0);
    }

    #[test]
    fn a_path_crossing_twice_is_cut_into_three() {
        // A "V" crossing the horizontal cut line at y = 50 twice.
        let path = line_path(&[(0.0, 0.0), (50.0, 100.0), (100.0, 0.0)]);
        let pieces = slice_path(
            &path,
            Vector2::new(-50.0, 50.0),
            Vector2::new(150.0, 50.0),
            2.0,
        )
        .unwrap();
        assert_eq!(pieces.len(), 3);
        // The middle piece holds the tip of the "V".
        assert_eq!(pieces[1].segments.len(), 2);
        assert_pos(anchors(&pieces[1])[1], 50.0, 100.0);
        // Every remaining point is outside of the capsule (on its edge at the cuts).
        for piece in &pieces {
            for p in anchors(piece) {
                assert!((p.y - 50.0).abs() >= 2.0 - 1e-6);
            }
        }
    }

    #[test]
    fn curves_are_cut_exactly_and_keep_their_shape() {
        let start = Element::new(Vector2::new(0.0, 0.0), 0.5);
        let segment = Segment::CubBezTo {
            cp1: Vector2::new(30.0, 60.0),
            cp2: Vector2::new(70.0, 60.0),
            end: Element::new(Vector2::new(100.0, 0.0), 0.5),
        };
        let path = PenPath::new_w_segments(start, [segment]);
        let (a, b, radius) = (Vector2::new(50.0, 0.0), Vector2::new(50.0, 100.0), 4.0);
        let pieces = slice_path(&path, a, b, radius).unwrap();
        assert_eq!(pieces.len(), 2);
        // The cut ends are on the edge of the capsule.
        let left_end = pieces[0].segments[0].end().pos;
        let right_start = pieces[1].start.pos;
        assert!((left_end.x - 46.0).abs() < 1e-6 && (right_start.x - 54.0).abs() < 1e-6);
        // The pieces lie on the original curve.
        for piece in &pieces {
            for i in 0..=10 {
                let p = position(piece.start.pos, &piece.segments[0], i as f64 / 10.0);
                let nearest = (0..=2000)
                    .map(|k| (position(start.pos, &segment, k as f64 / 2000.0) - p).length())
                    .fold(f64::INFINITY, f64::min);
                assert!(nearest < 0.05, "{nearest}");
            }
        }

        let quad = Segment::QuadBezTo {
            cp: Vector2::new(50.0, 80.0),
            end: Element::new(Vector2::new(100.0, 0.0), 0.5),
        };
        let path = PenPath::new_w_segments(start, [quad]);
        let pieces = slice_path(&path, a, b, radius).unwrap();
        assert_eq!(pieces.len(), 2);
        let p = position(pieces[0].start.pos, &pieces[0].segments[0], 0.5);
        let nearest = (0..=2000)
            .map(|k| (position(start.pos, &quad, k as f64 / 2000.0) - p).length())
            .fold(f64::INFINITY, f64::min);
        assert!(nearest < 0.05, "{nearest}");
    }

    #[test]
    fn a_box_cuts_at_its_edges_and_its_margin() {
        let path = line_path(&[(0.0, 0.0), (100.0, 0.0)]);
        let (mins, maxs) = (Vector2::new(40.0, -5.0), Vector2::new(60.0, 5.0));
        let pieces = slice_path_with_box(&path, mins, maxs, 0.0).unwrap();
        assert_eq!(pieces.len(), 2);
        assert_pos(anchors(&pieces[0])[1], 40.0, 0.0);
        assert_pos(anchors(&pieces[1])[0], 60.0, 0.0);
        let pieces = slice_path_with_box(&path, mins, maxs, 3.0).unwrap();
        assert_pos(anchors(&pieces[0])[1], 37.0, 0.0);
        assert_pos(anchors(&pieces[1])[0], 63.0, 0.0);
        // The corners of the margin are round: a line passing the corner diagonally at a distance of 4 is not cut.
        let d = 4.0 / std::f64::consts::SQRT_2;
        let diagonal = line_path(&[
            (60.0 + d - 50.0, 5.0 + d + 50.0),
            (60.0 + d + 50.0, 5.0 + d - 50.0),
        ]);
        assert!(slice_path_with_box(&diagonal, mins, maxs, 3.0).is_none());
        assert!(slice_path_with_box(&diagonal, mins, maxs, 5.0).is_some());
        // Not touched, and invalid boxes.
        assert!(
            slice_path_with_box(&path, Vector2::new(40.0, 6.0), Vector2::new(60.0, 9.0), 0.0)
                .is_none()
        );
        assert!(slice_path_with_box(&path, maxs, mins, 0.0).is_none());
    }

    #[test]
    fn a_thin_cut_through_a_long_segment_is_not_missed() {
        let path = line_path(&[(0.0, 0.0), (100_000.0, 0.0)]);
        let pieces = slice_path(
            &path,
            Vector2::new(77_777.0, -1.0),
            Vector2::new(77_777.0, 1.0),
            0.5,
        )
        .unwrap();
        assert_eq!(pieces.len(), 2);
        assert_pos(*anchors(&pieces[0]).last().unwrap(), 77_776.5, 0.0);
    }
}
