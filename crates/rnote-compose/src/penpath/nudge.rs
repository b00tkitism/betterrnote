//! Nudging: pulling a path at one point, with the effect falling off along the length of the path.
//!
//! Modelled on the pull variant of the reference application's nudge tool (see `docs/reference/concepts-engine.md`):
//! every point is moved by `weight · drag`, where the weight is a Gaussian of the distance along the path
//! from the grabbed position, and the ends of the path stay where they are.

use p2d::math::Vector2;

/// Points with a weight below this are not moved.
pub const MIN_WEIGHT: f64 = 1e-4;

/// The reach of the falloff (the standard deviation of the Gaussian) for a tool of the given size.
///
/// The radius is half the size, and the falloff reaches `radius / 0.3` along the path.
pub fn sigma_for_size(size: f64) -> f64 {
    size * 0.5 / 0.3
}

/// The weight at a distance `d` along the path from the grabbed position.
///
/// - `to_end`: the distance from the grabbed position to the end of the path on this side.
///   The weight is brought to zero there, so the end of the path stays in place.
///   Pass infinity when the end is out of reach.
/// - `from_end`: the grabbed position is the other end of the path. The falloff is then steeper.
fn falloff(sigma: f64, d: f64, to_end: f64, from_end: bool) -> f64 {
    let two_sigma_sq = 2.0 * sigma * sigma;
    let (shift, norm) = if from_end {
        (sigma, 1.0 / (-(sigma * sigma) / two_sigma_sq).exp())
    } else {
        (0.0, 1.0)
    };
    let gauss = |x: f64| (-((shift + x) * (shift + x)) / two_sigma_sq).exp() * norm;
    let pin = if to_end.is_finite() && to_end > 0.0 {
        (d / to_end).powi(3) * gauss(to_end)
    } else {
        0.0
    };
    (gauss(d) - pin).max(0.0)
}

/// The weights of the two points next to a position that was grabbed between them, as `(nearer, farther)`.
///
/// `t` is the position between the points as a fraction measured from the nearer one (so at most 0.5),
/// `len` the distance between the points. The weights are such that the grabbed position itself moves
/// exactly with the drag: `(1 - t) · nearer + t · farther = 1`.
fn neighbour_weights(sigma: f64, t: f64, len: f64) -> (f64, f64) {
    let ramp = if t <= 0.3 { 0.0 } else { (t - 0.3) * 5.0 };
    let farther = ramp.max(falloff(sigma, (1.0 - t) * len, f64::INFINITY, false));
    let nearer = (1.0 - farther * t) / (1.0 - t);
    (nearer, farther)
}

/// The position on the polyline through `points` that is nearest to `pos`.
///
/// Returns the position as a fractional index into the points, and its distance to `pos`.
pub fn nearest_on_polyline(points: &[Vector2], pos: Vector2) -> Option<(f64, f64)> {
    let first = *points.first()?;
    let mut best = (0.0, (first - pos).length());
    for (i, pair) in points.windows(2).enumerate() {
        let seg = pair[1] - pair[0];
        let len_sq = seg.length_squared();
        let t = if len_sq > 0.0 {
            ((pos - pair[0]).dot(seg) / len_sq).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dist = (pair[0] + seg * t - pos).length();
        if dist < best.1 {
            best = (i as f64 + t, dist);
        }
    }
    (best.0.is_finite() && best.1.is_finite()).then_some(best)
}

/// The weight of every point of the polyline through `points`, when it is grabbed at the fractional index `grab`.
///
/// `sigma` is the reach of the falloff along the path, in the units of the points.
pub fn pull_weights(points: &[Vector2], grab: f64, sigma: f64) -> Vec<f64> {
    let n = points.len();
    if n == 0 {
        return vec![];
    }
    if n == 1 || !(sigma.is_finite() && sigma > 0.0) || !grab.is_finite() {
        // Without a falloff only the grabbed point moves.
        let mut weights = vec![0.0; n];
        let nearest = if grab.is_finite() {
            (grab.round().max(0.0) as usize).min(n - 1)
        } else {
            0
        };
        weights[nearest] = 1.0;
        return weights;
    }
    let grab = grab.clamp(0.0, (n - 1) as f64);
    let before = grab.floor() as usize;
    let after = grab.ceil() as usize;
    let fraction = grab - before as f64;

    // The length of the path up to every point.
    let mut lengths = Vec::with_capacity(n);
    let mut length = 0.0;
    lengths.push(0.0);
    for pair in points.windows(2) {
        length += (pair[1] - pair[0]).length();
        lengths.push(length);
    }
    let grab_length = lengths[before] + (lengths[after] - lengths[before]) * fraction;

    // An end of the path is held in place when the falloff reaches it.
    let reach = |to_end: f64| {
        if falloff(sigma, to_end, f64::INFINITY, false) >= MIN_WEIGHT {
            to_end
        } else {
            f64::INFINITY
        }
    };
    let to_start = reach(grab_length);
    let to_end = reach(length - grab_length);
    // Grabbed at one end of the path: that end moves freely, the falloff towards the other end is steeper.
    let grabbed_start = after == 0;
    let grabbed_end = before == n - 1;

    let mut weights: Vec<f64> = (0..n)
        .map(|i| {
            let d = (lengths[i] - grab_length).abs();
            let weight = if lengths[i] < grab_length || (i < before) {
                falloff(sigma, d, to_start, grabbed_end)
            } else if i == before && i == after {
                1.0
            } else {
                falloff(sigma, d, to_end, grabbed_start)
            };
            if weight >= MIN_WEIGHT { weight } else { 0.0 }
        })
        .collect();

    if before != after {
        // Grabbed between two points.
        let len = lengths[after] - lengths[before];
        if fraction <= 0.5 {
            let (nearer, farther) = neighbour_weights(sigma, fraction, len);
            weights[before] = nearer;
            weights[after] = farther;
        } else {
            let (nearer, farther) = neighbour_weights(sigma, 1.0 - fraction, len);
            weights[after] = nearer;
            weights[before] = farther;
        }
    } else {
        weights[before] = 1.0;
    }
    weights
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(n: usize, spacing: f64) -> Vec<Vector2> {
        (0..n)
            .map(|i| Vector2::new(i as f64 * spacing, 0.0))
            .collect()
    }

    #[test]
    fn sigma_follows_the_reference() {
        // radius = size / 2, sigma = radius / 0.3
        assert!((sigma_for_size(30.0) - 50.0).abs() < 1e-12);
    }

    #[test]
    fn grabbed_point_moves_fully_and_weights_fall_off() {
        let points = line(201, 5.0);
        let weights = pull_weights(&points, 100.0, 50.0);
        assert_eq!(weights[100], 1.0);
        // Monotonic on both sides, and symmetric on a straight evenly spaced line.
        for i in 0..100 {
            assert!(weights[100 + i + 1] <= weights[100 + i]);
            assert!((weights[100 + i] - weights[100 - i]).abs() < 1e-12);
        }
        // One sigma away: the Gaussian, less the small correction that pins the ends.
        let one_sigma = weights[110];
        assert!((one_sigma - (-0.5f64).exp()).abs() < 1e-3, "{one_sigma}");
    }

    #[test]
    fn ends_of_the_path_stay_in_place() {
        // The path is short compared to the falloff, so both ends are within reach.
        let points = line(41, 5.0);
        let weights = pull_weights(&points, 20.0, 100.0);
        assert!(weights[0].abs() < 1e-12);
        assert!(weights[40].abs() < 1e-12);
        assert_eq!(weights[20], 1.0);
        assert!(weights[10] > 0.3);
    }

    #[test]
    fn far_points_are_not_moved() {
        let points = line(1001, 5.0);
        let weights = pull_weights(&points, 500.0, 20.0);
        assert_eq!(weights[0], 0.0);
        assert_eq!(weights[1000], 0.0);
        // exp(-d² / 2σ²) < 1e-4 beyond about 4.3 σ
        assert_eq!(weights[500 + 20], 0.0);
        assert!(weights[500 + 16] > 0.0);
    }

    #[test]
    fn grabbing_between_points_moves_the_grabbed_position_exactly() {
        let points = line(101, 10.0);
        for fraction in [0.05, 0.2, 0.3, 0.4, 0.5, 0.6, 0.85, 0.99] {
            let weights = pull_weights(&points, 50.0 + fraction, 60.0);
            let moved = (1.0 - fraction) * weights[50] + fraction * weights[51];
            assert!((moved - 1.0).abs() < 1e-12, "fraction {fraction}: {moved}");
            assert!(weights.iter().all(|w| w.is_finite() && *w >= 0.0));
        }
        // In the middle both neighbours move fully.
        let weights = pull_weights(&points, 50.5, 60.0);
        assert!((weights[50] - 1.0).abs() < 1e-12 && (weights[51] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn grabbing_an_end_moves_it_and_holds_the_other() {
        let points = line(41, 5.0);
        let weights = pull_weights(&points, 0.0, 100.0);
        assert_eq!(weights[0], 1.0);
        assert!(weights[40].abs() < 1e-12);
        for i in 0..40 {
            assert!(weights[i + 1] <= weights[i]);
        }
        // Steeper than when grabbed in the middle of a path.
        let middle = pull_weights(&line(201, 5.0), 100.0, 100.0);
        assert!(weights[10] < middle[110]);

        let weights = pull_weights(&points, 40.0, 100.0);
        assert_eq!(weights[40], 1.0);
        assert!(weights[0].abs() < 1e-12);
    }

    #[test]
    fn degenerate_inputs() {
        assert!(pull_weights(&[], 0.0, 10.0).is_empty());
        assert_eq!(pull_weights(&[Vector2::ZERO], 3.0, 10.0), vec![1.0]);
        // No falloff: only the nearest point moves.
        assert_eq!(pull_weights(&line(3, 5.0), 1.2, 0.0), vec![0.0, 1.0, 0.0]);
        assert_eq!(
            pull_weights(&line(3, 5.0), f64::NAN, 10.0),
            vec![1.0, 0.0, 0.0]
        );
        // All points in one place.
        let same = vec![Vector2::new(2.0, 2.0); 4];
        let weights = pull_weights(&same, 1.5, 10.0);
        assert!(weights.iter().all(|w| w.is_finite()));
        // Out of range grab positions are clamped.
        let weights = pull_weights(&line(5, 5.0), 99.0, 10.0);
        assert_eq!(weights[4], 1.0);
    }

    #[test]
    fn nearest_position_on_a_polyline() {
        let points = vec![
            Vector2::new(0.0, 0.0),
            Vector2::new(10.0, 0.0),
            Vector2::new(10.0, 10.0),
        ];
        let (index, dist) = nearest_on_polyline(&points, Vector2::new(4.0, 3.0)).unwrap();
        assert!((index - 0.4).abs() < 1e-12 && (dist - 3.0).abs() < 1e-12);
        let (index, dist) = nearest_on_polyline(&points, Vector2::new(13.0, 5.0)).unwrap();
        assert!((index - 1.5).abs() < 1e-12 && (dist - 3.0).abs() < 1e-12);
        // Beyond the ends.
        let (index, _) = nearest_on_polyline(&points, Vector2::new(-5.0, -5.0)).unwrap();
        assert_eq!(index, 0.0);
        let (index, _) = nearest_on_polyline(&points, Vector2::new(10.0, 50.0)).unwrap();
        assert_eq!(index, 2.0);
        assert!(nearest_on_polyline(&[], Vector2::ZERO).is_none());
        let (index, dist) = nearest_on_polyline(&[Vector2::ZERO], Vector2::new(3.0, 4.0)).unwrap();
        assert_eq!((index, dist), (0.0, 5.0));
    }
}
