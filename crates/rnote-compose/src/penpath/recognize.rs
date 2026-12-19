//! Shape recognition: finding the line, triangle, rectangle or ellipse a hand-drawn stroke was meant to be.
//!
//! The reference application replaces recognized strokes with ideal ones (see
//! `docs/reference/concepts-engine.md`). Taken from it: corners of a four-sided shape within 1/9 of a turn
//! (40°) of a right angle make it a rectangle, whose corners are then set to 90°; an ellipse with radii
//! within 0.7 to 1.3 of each other becomes a circle with the mean radius. How a stroke is classified in
//! the first place is own work.

use p2d::math::Vector2;

/// A shape that was recognized in a stroke.
#[derive(Debug, Clone, PartialEq)]
pub enum RecognizedShape {
    /// A straight line.
    Line([Vector2; 2]),
    /// A triangle, with the corners in the order they were drawn.
    Triangle([Vector2; 3]),
    /// A rectangle, with the corners in the order they were drawn.
    Rectangle([Vector2; 4]),
    /// An ellipse (a circle when both radii are equal). `rotation` is the angle of the first radius in radians.
    Ellipse {
        /// The centre.
        center: Vector2,
        /// Both radii.
        radii: Vector2,
        /// The angle of the first radius, in radians.
        rotation: f64,
    },
}

/// Strokes smaller than this (the diagonal of their bounds) are not recognized.
const MIN_SIZE: f64 = 16.0;
/// A stroke is closed when the gap between its ends is smaller than this fraction of the diagonal of its bounds.
const CLOSED_GAP: f64 = 0.25;
/// A stroke is a line when it stays nearer to the line between its ends than this fraction of their distance.
const LINE_DEVIATION: f64 = 0.05;
/// The tolerance for finding corners, as a fraction of the diagonal of the bounds.
const CORNER_TOLERANCE: f64 = 0.07;
/// Corners with an inner angle wider than this are not corners.
const STRAIGHT_ANGLE: f64 = 150.0 * std::f64::consts::PI / 180.0;
/// How far the stroke may be from the outline of a polygon on average, as a fraction of the diagonal.
const POLYGON_ERROR: f64 = 0.025;
/// How far the stroke may be from an ellipse on average, as a fraction of its radii.
const ELLIPSE_ERROR: f64 = 0.1;
/// Corners of a four-sided shape within this of a right angle make it a rectangle (reference: 1/9 turn).
const RECTANGLE_ANGLE_TOLERANCE: f64 = std::f64::consts::TAU / 9.0;
/// The range of the ratio of the radii in which an ellipse becomes a circle (reference).
const CIRCLE_RATIO: std::ops::RangeInclusive<f64> = 0.7..=1.3;
/// The range of the ratio of the sides in which a rectangle becomes a square.
const SQUARE_RATIO: std::ops::RangeInclusive<f64> = 0.85..=1.0 / 0.85;
/// The number of line segments an ellipse is drawn with.
const ELLIPSE_SEGMENTS: usize = 72;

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

/// Ramer–Douglas–Peucker: the indices of the points that are kept between `first` and `last`, without the ends.
fn simplify(points: &[Vector2], first: usize, last: usize, tolerance: f64, kept: &mut Vec<usize>) {
    if last <= first + 1 {
        return;
    }
    let (mut farthest, mut max_dist) = (first, 0.0);
    for i in first + 1..last {
        let dist = distance_to_segment(points[i], points[first], points[last]);
        if dist > max_dist {
            (farthest, max_dist) = (i, dist);
        }
    }
    if max_dist > tolerance {
        simplify(points, first, farthest, tolerance, kept);
        kept.push(farthest);
        simplify(points, farthest, last, tolerance, kept);
    }
}

/// The corners of a closed stroke.
fn corners(points: &[Vector2], tolerance: f64) -> Vec<Vector2> {
    // The stroke is split at the point that is farthest from its start, both halves are simplified.
    let far = (0..points.len())
        .max_by(|&a, &b| {
            (points[a] - points[0])
                .length_squared()
                .total_cmp(&(points[b] - points[0]).length_squared())
        })
        .unwrap_or(0);
    let mut kept = vec![0];
    simplify(points, 0, far, tolerance, &mut kept);
    kept.push(far);
    simplify(points, far, points.len() - 1, tolerance, &mut kept);
    let mut corners: Vec<Vector2> = kept.into_iter().map(|i| points[i]).collect();

    // The start of the stroke is usually in the middle of a side, and so can other points be:
    // what is (nearly) straight is not a corner.
    loop {
        let n = corners.len();
        if n <= 3 {
            break;
        }
        let widest = (0..n)
            .map(|i| {
                let (prev, next) = (corners[(i + n - 1) % n], corners[(i + 1) % n]);
                (i, (prev - corners[i]).angle_to(next - corners[i]).abs())
            })
            .max_by(|a, b| a.1.total_cmp(&b.1));
        match widest {
            Some((i, angle)) if angle > STRAIGHT_ANGLE => {
                corners.remove(i);
            }
            _ => break,
        }
    }
    corners
}

/// The mean distance of the points to the outline of the closed polygon.
fn polygon_error(points: &[Vector2], polygon: &[Vector2]) -> f64 {
    let n = polygon.len();
    points
        .iter()
        .map(|&p| {
            (0..n)
                .map(|i| distance_to_segment(p, polygon[i], polygon[(i + 1) % n]))
                .fold(f64::INFINITY, f64::min)
        })
        .sum::<f64>()
        / points.len() as f64
}

/// Fits an ellipse to the points. Returns the centre, the radii, the rotation and the mean error relative to the radii.
fn fit_ellipse(points: &[Vector2]) -> Option<(Vector2, Vector2, f64, f64)> {
    // The main direction of the points, from their covariance (weighted by the length of the path at each point,
    // so that slowly drawn parts with many points do not count more).
    let n = points.len();
    let weight = |i: usize| {
        let prev = points[(i + n - 1) % n];
        let next = points[(i + 1) % n];
        ((points[i] - prev).length() + (next - points[i]).length()) * 0.5
    };
    let total: f64 = (0..n).map(weight).sum();
    if total.is_nan() || total <= 0.0 {
        return None;
    }
    let mean = (0..n).map(|i| points[i] * weight(i)).sum::<Vector2>() / total;
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    for (i, &point) in points.iter().enumerate() {
        let d = point - mean;
        let w = weight(i);
        xx += w * d.x * d.x;
        xy += w * d.x * d.y;
        yy += w * d.y * d.y;
    }
    let rotation = 0.5 * (2.0 * xy).atan2(xx - yy);
    let axis = Vector2::new(rotation.cos(), rotation.sin());
    let normal = Vector2::new(-axis.y, axis.x);

    // The centre and the radii from the extent along both directions.
    let (mut lo, mut hi) = (
        Vector2::splat(f64::INFINITY),
        Vector2::splat(f64::NEG_INFINITY),
    );
    for &p in points {
        let local = Vector2::new((p - mean).dot(axis), (p - mean).dot(normal));
        lo = lo.min(local);
        hi = hi.max(local);
    }
    let radii = (hi - lo) * 0.5;
    if radii.is_nan() || radii.x <= 0.0 || radii.y <= 0.0 {
        return None;
    }
    let local_center = (lo + hi) * 0.5;
    let center = mean + axis * local_center.x + normal * local_center.y;

    let error = (0..n)
        .map(|i| {
            let d = points[i] - center;
            let local = Vector2::new(d.dot(axis), d.dot(normal)) / radii;
            (local.length() - 1.0).abs() * weight(i)
        })
        .sum::<f64>()
        / total;
    Some((center, radii, rotation, error))
}

/// A rectangle from four corners: the sides get the direction of the two longer ones, the centre stays.
fn snap_rectangle(corners: [Vector2; 4]) -> [Vector2; 4] {
    let center = (corners[0] + corners[1] + corners[2] + corners[3]) * 0.25;
    // Opposite sides point in opposite directions, their difference is the mean direction.
    let side_a = (corners[1] - corners[0]) - (corners[3] - corners[2]);
    let side_b = (corners[2] - corners[1]) - (corners[0] - corners[3]);
    let dir_a = if side_a.length_squared() >= side_b.length_squared() {
        side_a.normalize_or_zero()
    } else {
        // The direction of the other pair, turned back by a quarter.
        let d = side_b.normalize_or_zero();
        Vector2::new(d.y, -d.x)
    };
    let dir_b = Vector2::new(-dir_a.y, dir_a.x);
    // Keep the direction the corners go around in.
    let dir_b = if dir_b.dot(side_b) < 0.0 {
        -dir_b
    } else {
        dir_b
    };
    let mut half_a = side_a.dot(dir_a).abs() * 0.25;
    let mut half_b = side_b.dot(dir_b).abs() * 0.25;
    if SQUARE_RATIO.contains(&(half_a / half_b)) {
        half_a = (half_a + half_b) * 0.5;
        half_b = half_a;
    }
    // In the order of the drawn corners: corner 0 is where both sides start.
    let sign_a = if (corners[1] - corners[0]).dot(dir_a) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let (a, b) = (dir_a * half_a * sign_a, dir_b * half_b);
    [
        center - a - b,
        center + a - b,
        center + a + b,
        center - a + b,
    ]
}

/// Recognizes the shape that the points of a stroke form, if any.
pub fn recognize(points: &[Vector2]) -> Option<RecognizedShape> {
    if points.len() < 3 || points.iter().any(|p| !p.is_finite()) {
        return None;
    }
    let (mut lo, mut hi) = (points[0], points[0]);
    for &p in points {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let diagonal = (hi - lo).length();
    if diagonal < MIN_SIZE {
        return None;
    }
    let (start, end) = (points[0], points[points.len() - 1]);

    if (end - start).length() > CLOSED_GAP * diagonal {
        // An open stroke can be a line.
        let chord = (end - start).length();
        let deviation = points
            .iter()
            .map(|&p| distance_to_segment(p, start, end))
            .fold(0.0, f64::max);
        return (deviation <= LINE_DEVIATION * chord)
            .then_some(RecognizedShape::Line([start, end]));
    }

    let corners = corners(points, CORNER_TOLERANCE * diagonal);
    let polygon = if (corners.len() == 3 || corners.len() == 4)
        && polygon_error(points, &corners) <= POLYGON_ERROR * diagonal
    {
        Some(corners)
    } else {
        None
    };
    if let Some(corners) = polygon {
        if let [a, b, c] = corners[..] {
            return Some(RecognizedShape::Triangle([a, b, c]));
        }
        let [a, b, c, d] = corners[..] else {
            return None;
        };
        let quad = [a, b, c, d];
        let right_angled = (0..4).all(|i| {
            let (prev, corner, next) = (quad[(i + 3) % 4], quad[i], quad[(i + 1) % 4]);
            let angle = (prev - corner).angle_to(next - corner).abs();
            (angle - std::f64::consts::FRAC_PI_2).abs() <= RECTANGLE_ANGLE_TOLERANCE
        });
        // Four-sided shapes that are not rectangles are left as they were drawn.
        return right_angled.then(|| RecognizedShape::Rectangle(snap_rectangle(quad)));
    }

    let (center, mut radii, mut rotation, error) = fit_ellipse(points)?;
    if error > ELLIPSE_ERROR {
        return None;
    }
    if CIRCLE_RATIO.contains(&(radii.x / radii.y)) {
        radii = Vector2::splat((radii.x + radii.y) * 0.5);
        rotation = 0.0;
    }
    Some(RecognizedShape::Ellipse {
        center,
        radii,
        rotation,
    })
}

impl RecognizedShape {
    /// The points of the outline. Closed shapes end where they start.
    pub fn outline(&self) -> Vec<Vector2> {
        match self {
            Self::Line(ends) => ends.to_vec(),
            Self::Triangle(corners) => corners.iter().chain(&corners[..1]).copied().collect(),
            Self::Rectangle(corners) => corners.iter().chain(&corners[..1]).copied().collect(),
            Self::Ellipse {
                center,
                radii,
                rotation,
            } => {
                let (sin, cos) = rotation.sin_cos();
                (0..=ELLIPSE_SEGMENTS)
                    .map(|i| {
                        let t = std::f64::consts::TAU * (i % ELLIPSE_SEGMENTS) as f64
                            / ELLIPSE_SEGMENTS as f64;
                        let (x, y) = (radii.x * t.cos(), radii.y * t.sin());
                        *center + Vector2::new(x * cos - y * sin, x * sin + y * cos)
                    })
                    .collect()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small deterministic wobble, like a hand would add.
    fn wobble(i: usize, amount: f64) -> Vector2 {
        let t = i as f64;
        Vector2::new((t * 1.7).sin(), (t * 2.3).cos()) * amount
    }

    /// Points along the closed polygon, starting in the middle of its first side.
    fn drawn_polygon(corners: &[Vector2], wobble_amount: f64) -> Vec<Vector2> {
        let n = corners.len();
        let mut points = vec![];
        let start = (corners[0] + corners[1]) * 0.5;
        let mut path = vec![start];
        path.extend((1..=n).map(|i| corners[i % n]));
        path.push(start);
        for pair in path.windows(2) {
            let steps = ((pair[1] - pair[0]).length() / 4.0).ceil() as usize;
            for s in 0..steps {
                points.push(pair[0].lerp(pair[1], s as f64 / steps as f64));
            }
        }
        points.push(start);
        points
            .into_iter()
            .enumerate()
            .map(|(i, p)| p + wobble(i, wobble_amount))
            .collect()
    }

    fn drawn_ellipse(
        center: Vector2,
        radii: Vector2,
        rotation: f64,
        wobble_amount: f64,
    ) -> Vec<Vector2> {
        (0..=90)
            .map(|i| {
                let t = std::f64::consts::TAU * i as f64 / 90.0 + 0.4;
                let p = Vector2::new(radii.x * t.cos(), radii.y * t.sin());
                center + Vector2::from_angle(rotation).rotate(p) + wobble(i, wobble_amount)
            })
            .collect()
    }

    #[test]
    fn a_nearly_straight_stroke_is_a_line() {
        let points: Vec<Vector2> = (0..=50)
            .map(|i| Vector2::new(10.0 + 6.0 * i as f64, 20.0 + 2.0 * i as f64) + wobble(i, 2.0))
            .collect();
        let Some(RecognizedShape::Line([a, b])) = recognize(&points) else {
            panic!("not a line");
        };
        assert_eq!((a, b), (points[0], points[50]));
        // A curved stroke is not.
        let arc: Vec<Vector2> = (0..=50)
            .map(|i| {
                let t = i as f64 / 50.0;
                Vector2::new(300.0 * t, 80.0 * (t * std::f64::consts::PI).sin())
            })
            .collect();
        assert_eq!(recognize(&arc), None);
    }

    #[test]
    fn a_wobbly_rectangle_becomes_a_rectangle_with_right_angles() {
        // Drawn slightly skewed.
        let corners = [
            Vector2::new(100.0, 100.0),
            Vector2::new(402.0, 108.0),
            Vector2::new(396.0, 262.0),
            Vector2::new(96.0, 250.0),
        ];
        let Some(RecognizedShape::Rectangle(rect)) = recognize(&drawn_polygon(&corners, 1.5))
        else {
            panic!("not a rectangle");
        };
        for i in 0..4 {
            let (prev, corner, next) = (rect[(i + 3) % 4], rect[i], rect[(i + 1) % 4]);
            assert!(
                (prev - corner).dot(next - corner).abs() < 1e-6,
                "not a right angle"
            );
            // Every corner is near one that was drawn (the first one found is the one after the start).
            assert!(
                corners.iter().any(|c| (corner - *c).length() < 15.0),
                "{corner:?}"
            );
        }
        // The sides keep their different lengths.
        let (a, b) = ((rect[1] - rect[0]).length(), (rect[2] - rect[1]).length());
        let (w, h) = (a.max(b), a.min(b));
        assert!(
            (w - 300.0).abs() < 10.0 && (h - 152.0).abs() < 10.0,
            "{w} {h}"
        );
    }

    #[test]
    fn a_nearly_square_rectangle_becomes_a_square() {
        let corners = [
            Vector2::new(0.0, 0.0),
            Vector2::new(200.0, 0.0),
            Vector2::new(200.0, 215.0),
            Vector2::new(0.0, 215.0),
        ];
        let Some(RecognizedShape::Rectangle(rect)) = recognize(&drawn_polygon(&corners, 1.0))
        else {
            panic!("not a rectangle");
        };
        let (w, h) = ((rect[1] - rect[0]).length(), (rect[2] - rect[1]).length());
        assert!((w - h).abs() < 1e-9 && (w - 207.5).abs() < 4.0, "{w} {h}");
    }

    #[test]
    fn a_triangle_is_recognized_and_a_skewed_four_sided_shape_is_left_alone() {
        let corners = [
            Vector2::new(100.0, 300.0),
            Vector2::new(400.0, 320.0),
            Vector2::new(220.0, 80.0),
        ];
        let Some(RecognizedShape::Triangle(triangle)) = recognize(&drawn_polygon(&corners, 1.5))
        else {
            panic!("not a triangle");
        };
        for corner in corners {
            assert!(triangle.iter().any(|c| (*c - corner).length() < 12.0));
        }
        // A kite, far from right angles.
        let kite = [
            Vector2::new(200.0, 0.0),
            Vector2::new(260.0, 300.0),
            Vector2::new(200.0, 340.0),
            Vector2::new(140.0, 300.0),
        ];
        assert_eq!(recognize(&drawn_polygon(&kite, 1.0)), None);
    }

    #[test]
    fn round_strokes_become_circles_or_ellipses() {
        // Nearly round: a circle with the mean radius.
        let points = drawn_ellipse(
            Vector2::new(300.0, 200.0),
            Vector2::new(100.0, 112.0),
            0.3,
            2.0,
        );
        let Some(RecognizedShape::Ellipse { center, radii, .. }) = recognize(&points) else {
            panic!("not an ellipse");
        };
        assert!((center - Vector2::new(300.0, 200.0)).length() < 4.0);
        assert!(
            radii.x == radii.y && (radii.x - 106.0).abs() < 4.0,
            "{radii:?}"
        );

        // Clearly longer than wide: an ellipse that keeps its direction.
        let points = drawn_ellipse(
            Vector2::new(300.0, 200.0),
            Vector2::new(180.0, 70.0),
            0.5,
            2.0,
        );
        let Some(RecognizedShape::Ellipse {
            radii, rotation, ..
        }) = recognize(&points)
        else {
            panic!("not an ellipse");
        };
        assert!(
            (radii.x - 180.0).abs() < 6.0 && (radii.y - 70.0).abs() < 6.0,
            "{radii:?}"
        );
        assert!((rotation - 0.5).abs() < 0.05, "{rotation}");
    }

    #[test]
    fn scribbles_and_tiny_or_broken_strokes_are_not_recognized() {
        // A closed figure of eight.
        let eight: Vec<Vector2> = (0..=100)
            .map(|i| {
                let t = std::f64::consts::TAU * i as f64 / 100.0;
                Vector2::new(200.0 + 100.0 * (2.0 * t).sin(), 200.0 + 150.0 * t.sin())
            })
            .collect();
        assert_eq!(recognize(&eight), None);
        // A five-pointed star outline.
        let star: Vec<Vector2> = (0..10)
            .map(|i| {
                let r = if i % 2 == 0 { 150.0 } else { 60.0 };
                Vector2::from_angle(std::f64::consts::TAU * i as f64 / 10.0) * r
            })
            .collect();
        assert_eq!(recognize(&drawn_polygon(&star, 0.5)), None);
        // Too small, too few points, or not numbers.
        let dot = drawn_ellipse(Vector2::ZERO, Vector2::splat(3.0), 0.0, 0.0);
        assert_eq!(recognize(&dot), None);
        assert_eq!(recognize(&[Vector2::ZERO, Vector2::new(100.0, 0.0)]), None);
        assert_eq!(recognize(&[]), None);
        let mut broken = drawn_ellipse(Vector2::ZERO, Vector2::splat(100.0), 0.0, 0.0);
        broken[7] = Vector2::new(f64::NAN, 0.0);
        assert_eq!(recognize(&broken), None);
        // All points on one spot, with a far away start and end that are close together.
        let degenerate = vec![Vector2::ZERO; 20];
        assert_eq!(recognize(&degenerate), None);
    }

    #[test]
    fn outlines_are_closed_and_on_the_shape() {
        let rect = RecognizedShape::Rectangle([
            Vector2::new(0.0, 0.0),
            Vector2::new(10.0, 0.0),
            Vector2::new(10.0, 5.0),
            Vector2::new(0.0, 5.0),
        ]);
        let outline = rect.outline();
        assert_eq!(outline.len(), 5);
        assert_eq!(outline[0], outline[4]);

        let ellipse = RecognizedShape::Ellipse {
            center: Vector2::new(50.0, 50.0),
            radii: Vector2::new(40.0, 20.0),
            rotation: 0.0,
        };
        let outline = ellipse.outline();
        assert_eq!(outline.first(), outline.last());
        for p in outline {
            let d = (p - Vector2::new(50.0, 50.0)) / Vector2::new(40.0, 20.0);
            assert!((d.length() - 1.0).abs() < 1e-9);
        }
        assert_eq!(
            RecognizedShape::Line([Vector2::ZERO, Vector2::X])
                .outline()
                .len(),
            2
        );
    }
}
