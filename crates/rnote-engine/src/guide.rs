//! Shape guides: a line, rectangle or ellipse on the canvas that brush strokes are drawn along.
//!
//! The reference application has line, arc, angle, ellipse and rectangle guides
//! (`ShapeGuideKind`, `*ShapeGuideDrawTool`): while one is shown, strokes trace it.

use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use serde::{Deserialize, Serialize};

/// The kinds of guides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GuideKind {
    /// A straight line.
    #[serde(rename = "line")]
    Line,
    /// A rectangle.
    #[serde(rename = "rectangle")]
    Rectangle,
    /// An ellipse.
    #[serde(rename = "ellipse")]
    Ellipse,
}

/// A shape guide, in document coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Guide {
    /// A line between two points.
    #[serde(rename = "line")]
    Line {
        #[serde(rename = "start")]
        start: Vector2,
        #[serde(rename = "end")]
        end: Vector2,
    },
    /// A rectangle with its sides along the axes, given by two opposite corners.
    #[serde(rename = "rectangle")]
    Rectangle {
        #[serde(rename = "a")]
        a: Vector2,
        #[serde(rename = "b")]
        b: Vector2,
    },
    /// An ellipse with its radii along the axes.
    #[serde(rename = "ellipse")]
    Ellipse {
        #[serde(rename = "center")]
        center: Vector2,
        #[serde(rename = "radii")]
        radii: Vector2,
    },
}

impl Guide {
    /// The smallest radius of an ellipse guide.
    const MIN_RADIUS: f64 = 1.0;

    /// A guide of the kind in the middle of the bounds (the view), taking up a part of them.
    pub fn new_in(kind: GuideKind, bounds: Aabb) -> Self {
        let center = bounds.center();
        let half = (bounds.maxs - bounds.mins) * 0.25;
        match kind {
            GuideKind::Line => Self::Line {
                start: center - Vector2::new(half.x, 0.0),
                end: center + Vector2::new(half.x, 0.0),
            },
            GuideKind::Rectangle => Self::Rectangle {
                a: center - half,
                b: center + half,
            },
            GuideKind::Ellipse => Self::Ellipse {
                center,
                radii: half.max(Vector2::splat(Self::MIN_RADIUS)),
            },
        }
    }

    /// The kind of the guide.
    pub fn kind(&self) -> GuideKind {
        match self {
            Self::Line { .. } => GuideKind::Line,
            Self::Rectangle { .. } => GuideKind::Rectangle,
            Self::Ellipse { .. } => GuideKind::Ellipse,
        }
    }

    /// The point on the guide that is nearest to the position.
    pub fn project(&self, pos: Vector2) -> Vector2 {
        if !pos.is_finite() {
            return pos;
        }
        match *self {
            Self::Line { start, end } => {
                let dir = end - start;
                let len_sq = dir.length_squared();
                if len_sq <= 0.0 {
                    return start;
                }
                start + dir * ((pos - start).dot(dir) / len_sq).clamp(0.0, 1.0)
            }
            Self::Rectangle { a, b } => {
                let (mins, maxs) = (a.min(b), a.max(b));
                let inside = pos.clamp(mins, maxs);
                if inside != pos {
                    // Outside: the nearest point of the box is on its edge.
                    return inside;
                }
                // Inside: to the nearest side.
                let candidates = [
                    (pos.x - mins.x, Vector2::new(mins.x, pos.y)),
                    (maxs.x - pos.x, Vector2::new(maxs.x, pos.y)),
                    (pos.y - mins.y, Vector2::new(pos.x, mins.y)),
                    (maxs.y - pos.y, Vector2::new(pos.x, maxs.y)),
                ];
                candidates
                    .into_iter()
                    .min_by(|x, y| x.0.total_cmp(&y.0))
                    .map_or(pos, |(_, point)| point)
            }
            Self::Ellipse { center, radii } => {
                let on_ellipse =
                    |t: f64| center + Vector2::new(radii.x * t.cos(), radii.y * t.sin());
                let local = pos - center;
                // Start from the direction of the position, then search for the nearest angle around it.
                let start = (local.y * radii.x).atan2(local.x * radii.y);
                let (mut lo, mut hi) = (
                    start - std::f64::consts::FRAC_PI_2,
                    start + std::f64::consts::FRAC_PI_2,
                );
                for _ in 0..60 {
                    let (m0, m1) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
                    if (on_ellipse(m0) - pos).length_squared()
                        <= (on_ellipse(m1) - pos).length_squared()
                    {
                        hi = m1;
                    } else {
                        lo = m0;
                    }
                }
                on_ellipse((lo + hi) * 0.5)
            }
        }
    }

    /// The handles the guide is changed with.
    pub fn handles(&self) -> Vec<Vector2> {
        match *self {
            Self::Line { start, end } => vec![start, end],
            Self::Rectangle { a, b } => vec![a, Vector2::new(b.x, a.y), b, Vector2::new(a.x, b.y)],
            Self::Ellipse { center, radii } => vec![
                center + Vector2::new(radii.x, 0.0),
                center + Vector2::new(0.0, radii.y),
            ],
        }
    }

    /// Moves the handle with the index (see [Self::handles]) to the position.
    pub fn move_handle(&mut self, index: usize, pos: Vector2) {
        if !pos.is_finite() {
            return;
        }
        match self {
            Self::Line { start, end } => match index {
                0 => *start = pos,
                1 => *end = pos,
                _ => {}
            },
            Self::Rectangle { a, b } => match index {
                0 => *a = pos,
                1 => (b.x, a.y) = (pos.x, pos.y),
                2 => *b = pos,
                3 => (a.x, b.y) = (pos.x, pos.y),
                _ => {}
            },
            Self::Ellipse { center, radii } => match index {
                0 => radii.x = (pos.x - center.x).abs().max(Self::MIN_RADIUS),
                1 => radii.y = (pos.y - center.y).abs().max(Self::MIN_RADIUS),
                _ => {}
            },
        }
    }

    /// Moves the whole guide.
    pub fn translate(&mut self, offset: Vector2) {
        if !offset.is_finite() {
            return;
        }
        match self {
            Self::Line { start, end } => {
                *start += offset;
                *end += offset;
            }
            Self::Rectangle { a, b } => {
                *a += offset;
                *b += offset;
            }
            Self::Ellipse { center, .. } => *center += offset,
        }
    }

    /// The bounds of the guide.
    pub fn bounds(&self) -> Aabb {
        match *self {
            Self::Line { start, end } => Aabb::new(start.min(end), start.max(end)),
            Self::Rectangle { a, b } => Aabb::new(a.min(b), a.max(b)),
            Self::Ellipse { center, radii } => Aabb::new(center - radii, center + radii),
        }
    }

    /// The outline as a path, for drawing.
    pub fn to_kurbo(&self) -> kurbo::BezPath {
        use kurbo::Shape;
        match *self {
            Self::Line { start, end } => {
                kurbo::Line::new((start.x, start.y), (end.x, end.y)).to_path(0.1)
            }
            Self::Rectangle { a, b } => kurbo::Rect::new(a.x, a.y, b.x, b.y).to_path(0.1),
            Self::Ellipse { center, radii } => {
                kurbo::Ellipse::new((center.x, center.y), (radii.x, radii.y), 0.0).to_path(0.1)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vector2, b: Vector2) -> bool {
        (a - b).length() < 1e-6
    }

    #[test]
    fn positions_are_projected_onto_a_line_guide() {
        let guide = Guide::Line {
            start: Vector2::new(0.0, 0.0),
            end: Vector2::new(100.0, 0.0),
        };
        assert!(close(
            guide.project(Vector2::new(30.0, 17.0)),
            Vector2::new(30.0, 0.0)
        ));
        // Beyond the ends: the end.
        assert!(close(
            guide.project(Vector2::new(-20.0, 5.0)),
            Vector2::new(0.0, 0.0)
        ));
        assert!(close(
            guide.project(Vector2::new(180.0, -5.0)),
            Vector2::new(100.0, 0.0)
        ));
        // A line without length.
        let point = Guide::Line {
            start: Vector2::new(5.0, 5.0),
            end: Vector2::new(5.0, 5.0),
        };
        assert!(close(
            point.project(Vector2::new(30.0, 17.0)),
            Vector2::new(5.0, 5.0)
        ));
    }

    #[test]
    fn positions_are_projected_onto_the_sides_of_a_rectangle_guide() {
        // The corners are given the "wrong" way around.
        let guide = Guide::Rectangle {
            a: Vector2::new(100.0, 60.0),
            b: Vector2::new(0.0, 0.0),
        };
        // Inside: to the nearest side.
        assert!(close(
            guide.project(Vector2::new(10.0, 30.0)),
            Vector2::new(0.0, 30.0)
        ));
        assert!(close(
            guide.project(Vector2::new(50.0, 55.0)),
            Vector2::new(50.0, 60.0)
        ));
        // Outside: onto the side, or the corner.
        assert!(close(
            guide.project(Vector2::new(50.0, -20.0)),
            Vector2::new(50.0, 0.0)
        ));
        assert!(close(
            guide.project(Vector2::new(130.0, 90.0)),
            Vector2::new(100.0, 60.0)
        ));
    }

    #[test]
    fn positions_are_projected_onto_an_ellipse_guide() {
        let guide = Guide::Ellipse {
            center: Vector2::new(100.0, 100.0),
            radii: Vector2::new(80.0, 30.0),
        };
        // On the axes the nearest points are known.
        assert!(close(
            guide.project(Vector2::new(300.0, 100.0)),
            Vector2::new(180.0, 100.0)
        ));
        assert!(close(
            guide.project(Vector2::new(100.0, 90.0)),
            Vector2::new(100.0, 70.0)
        ));
        // Everywhere else: the result is on the ellipse, and no sampled point of the ellipse is nearer.
        for pos in [
            Vector2::new(150.0, 160.0),
            Vector2::new(20.0, 40.0),
            Vector2::new(120.0, 105.0),
            Vector2::new(-300.0, 500.0),
        ] {
            let projected = guide.project(pos);
            let local = (projected - Vector2::new(100.0, 100.0)) / Vector2::new(80.0, 30.0);
            assert!((local.length() - 1.0).abs() < 1e-9);
            let nearest_sampled = (0..3600)
                .map(|i| {
                    let t = std::f64::consts::TAU * i as f64 / 3600.0;
                    (Vector2::new(100.0 + 80.0 * t.cos(), 100.0 + 30.0 * t.sin()) - pos).length()
                })
                .fold(f64::INFINITY, f64::min);
            assert!(
                (projected - pos).length() <= nearest_sampled + 1e-6,
                "{pos:?}"
            );
        }
        // A circle: straight towards the centre.
        let circle = Guide::Ellipse {
            center: Vector2::ZERO,
            radii: Vector2::splat(50.0),
        };
        assert!(close(
            circle.project(Vector2::new(30.0, 40.0) * 3.0),
            Vector2::new(30.0, 40.0)
        ));
    }

    #[test]
    fn handles_change_the_guide() {
        let mut line = Guide::Line {
            start: Vector2::ZERO,
            end: Vector2::new(10.0, 0.0),
        };
        line.move_handle(1, Vector2::new(20.0, 20.0));
        assert_eq!(
            line.handles(),
            vec![Vector2::ZERO, Vector2::new(20.0, 20.0)]
        );

        let mut rect = Guide::Rectangle {
            a: Vector2::ZERO,
            b: Vector2::new(10.0, 10.0),
        };
        // The corner at the top right: the opposite corner (bottom left) stays.
        rect.move_handle(1, Vector2::new(30.0, -5.0));
        let bounds = rect.bounds();
        assert_eq!(
            (bounds.mins, bounds.maxs),
            (Vector2::new(0.0, -5.0), Vector2::new(30.0, 10.0))
        );
        // Every handle is where it was moved to.
        for index in 0..4 {
            let target = Vector2::new(7.0 * index as f64, 50.0 + index as f64);
            rect.move_handle(index, target);
            assert_eq!(rect.handles()[index], target);
        }

        let mut ellipse = Guide::Ellipse {
            center: Vector2::new(100.0, 100.0),
            radii: Vector2::new(10.0, 10.0),
        };
        ellipse.move_handle(0, Vector2::new(40.0, 500.0));
        ellipse.move_handle(1, Vector2::new(-3.0, 100.0));
        // The radii can be dragged across the centre, but do not become zero.
        assert_eq!(
            ellipse,
            Guide::Ellipse {
                center: Vector2::new(100.0, 100.0),
                radii: Vector2::new(60.0, 1.0)
            }
        );
        // Out of range handles and broken positions do nothing.
        let before = ellipse;
        ellipse.move_handle(9, Vector2::ZERO);
        ellipse.move_handle(0, Vector2::new(f64::NAN, 0.0));
        ellipse.translate(Vector2::new(f64::INFINITY, 0.0));
        assert_eq!(ellipse, before);
        ellipse.translate(Vector2::new(5.0, -5.0));
        assert_eq!(ellipse.bounds().center(), Vector2::new(105.0, 95.0));
    }

    #[test]
    fn a_new_guide_is_in_the_middle_of_the_view() {
        let view = Aabb::new(Vector2::new(1000.0, 2000.0), Vector2::new(1800.0, 2400.0));
        for kind in [GuideKind::Line, GuideKind::Rectangle, GuideKind::Ellipse] {
            let guide = Guide::new_in(kind, view);
            assert_eq!(guide.kind(), kind);
            let bounds = guide.bounds();
            assert!((bounds.center() - view.center()).length() < 1e-9);
            assert!(bounds.mins.x >= view.mins.x && bounds.maxs.x <= view.maxs.x);
        }
    }
}
