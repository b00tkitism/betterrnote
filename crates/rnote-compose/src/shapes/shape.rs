// Imports
use super::{
    Arrow, CubicBezier, Ellipse, Line, Polygon, Polyline, QuadraticBezier, Rectangle, Shapeable,
};
use crate::Transformable;
use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use serde::{Deserialize, Serialize};

/// Shape, storing shape variants.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename = "shape")]
pub enum Shape {
    /// A line shape.
    #[serde(rename = "line")]
    Line(Line),
    /// An arrow shape.
    #[serde(rename = "arrow")]
    Arrow(Arrow),
    /// A rectangle shape.
    #[serde(rename = "rect")]
    Rectangle(Rectangle),
    /// An ellipse shape.
    #[serde(rename = "ellipse")]
    Ellipse(Ellipse),
    /// A quadratic bezier curve shape.
    #[serde(rename = "quadbez")]
    QuadraticBezier(QuadraticBezier),
    /// A cubic bezier curve shape.
    #[serde(rename = "cubbez")]
    CubicBezier(CubicBezier),
    /// A polyline shape.
    #[serde(rename = "polyline")]
    Polyline(Polyline),
    /// A polygon shape.
    #[serde(rename = "polygon")]
    Polygon(Polygon),
}

impl Default for Shape {
    fn default() -> Self {
        Self::Line(Line::default())
    }
}

impl Transformable for Shape {
    fn translate(&mut self, offset: Vector2) {
        match self {
            Self::Arrow(arrow) => {
                arrow.translate(offset);
            }
            Self::Line(line) => {
                line.translate(offset);
            }
            Self::Rectangle(rectangle) => {
                rectangle.translate(offset);
            }
            Self::Ellipse(ellipse) => {
                ellipse.translate(offset);
            }
            Self::QuadraticBezier(quadbez) => {
                quadbez.translate(offset);
            }
            Self::CubicBezier(cubbez) => {
                cubbez.translate(offset);
            }
            Self::Polyline(polyline) => {
                polyline.translate(offset);
            }
            Self::Polygon(polygon) => {
                polygon.translate(offset);
            }
        }
    }

    fn rotate(&mut self, angle: f64, center: Vector2) {
        match self {
            Self::Line(line) => {
                line.rotate(angle, center);
            }
            Self::Arrow(arrow) => {
                arrow.rotate(angle, center);
            }
            Self::Rectangle(rectangle) => {
                rectangle.rotate(angle, center);
            }
            Self::Ellipse(ellipse) => {
                ellipse.rotate(angle, center);
            }
            Self::QuadraticBezier(quadbez) => {
                quadbez.rotate(angle, center);
            }
            Self::CubicBezier(cubbez) => {
                cubbez.rotate(angle, center);
            }
            Self::Polyline(polyline) => {
                polyline.rotate(angle, center);
            }
            Self::Polygon(polygon) => {
                polygon.rotate(angle, center);
            }
        }
    }

    fn scale(&mut self, scale: Vector2) {
        match self {
            Self::Line(line) => {
                line.scale(scale);
            }
            Self::Arrow(arrow) => {
                arrow.scale(scale);
            }
            Self::Rectangle(rectangle) => {
                rectangle.scale(scale);
            }
            Self::Ellipse(ellipse) => {
                ellipse.scale(scale);
            }
            Self::QuadraticBezier(quadbez) => {
                quadbez.scale(scale);
            }
            Self::CubicBezier(cubbez) => {
                cubbez.scale(scale);
            }
            Self::Polyline(polyline) => {
                polyline.scale(scale);
            }
            Self::Polygon(polygon) => {
                polygon.scale(scale);
            }
        }
    }
}

impl Shapeable for Shape {
    fn bounds(&self) -> Aabb {
        match self {
            Self::Arrow(arrow) => arrow.bounds(),
            Self::Line(line) => line.bounds(),
            Self::Rectangle(rectangle) => rectangle.bounds(),
            Self::Ellipse(ellipse) => ellipse.bounds(),
            Self::QuadraticBezier(quadbez) => quadbez.bounds(),
            Self::CubicBezier(cubbez) => cubbez.bounds(),
            Self::Polyline(polyline) => polyline.bounds(),
            Self::Polygon(polygon) => polygon.bounds(),
        }
    }

    fn hitboxes(&self) -> Vec<Aabb> {
        match self {
            Self::Arrow(arrow) => arrow.hitboxes(),
            Self::Line(line) => line.hitboxes(),
            Self::Rectangle(rectangle) => rectangle.hitboxes(),
            Self::Ellipse(ellipse) => ellipse.hitboxes(),
            Self::QuadraticBezier(quadbez) => quadbez.hitboxes(),
            Self::CubicBezier(cubbez) => cubbez.hitboxes(),
            Self::Polyline(polyline) => polyline.hitboxes(),
            Self::Polygon(polygon) => polygon.hitboxes(),
        }
    }

    fn outline_path(&self) -> kurbo::BezPath {
        match self {
            Self::Arrow(arrow) => arrow.outline_path(),
            Self::Line(line) => line.outline_path(),
            Self::Rectangle(rectangle) => rectangle.outline_path(),
            Self::Ellipse(ellipse) => ellipse.outline_path(),
            Self::QuadraticBezier(quadbez) => quadbez.outline_path(),
            Self::CubicBezier(cubbez) => cubbez.outline_path(),
            Self::Polyline(polyline) => polyline.outline_path(),
            Self::Polygon(polygon) => polygon.outline_path(),
        }
    }
}

impl Shape {
    /// The points of the shape that other things can snap to: its ends, corners and its centre.
    pub fn key_points(&self) -> Vec<Vector2> {
        match self {
            Self::Line(line) => vec![line.start, line.end, (line.start + line.end) * 0.5],
            Self::Arrow(arrow) => vec![arrow.start, arrow.tip],
            Self::Rectangle(rectangle) => {
                let lines = rectangle.outline_lines();
                let center = lines.iter().map(|l| l.start).sum::<Vector2>() * 0.25;
                lines
                    .iter()
                    .flat_map(|l| [l.start, (l.start + l.end) * 0.5])
                    .chain(std::iter::once(center))
                    .collect()
            }
            Self::Ellipse(ellipse) => [
                Vector2::ZERO,
                Vector2::new(ellipse.radii.x, 0.0),
                Vector2::new(-ellipse.radii.x, 0.0),
                Vector2::new(0.0, ellipse.radii.y),
                Vector2::new(0.0, -ellipse.radii.y),
            ]
            .into_iter()
            .map(|p| ellipse.affine.transform_point2(p))
            .collect(),
            Self::QuadraticBezier(quadbez) => vec![quadbez.start, quadbez.end],
            Self::CubicBezier(cubbez) => vec![cubbez.start, cubbez.end],
            Self::Polyline(polyline) => std::iter::once(polyline.start)
                .chain(polyline.path.iter().copied())
                .collect(),
            Self::Polygon(polygon) => std::iter::once(polygon.start)
                .chain(polygon.path.iter().copied())
                .collect(),
        }
    }
}

impl Shape {
    /// The outline of the shape as a polyline, and whether it is closed.
    pub fn outline_points(&self) -> (Vec<Vector2>, bool) {
        match self {
            Self::Line(line) => (vec![line.start, line.end], false),
            Self::Arrow(arrow) => (vec![arrow.start, arrow.tip], false),
            Self::Rectangle(rectangle) => (
                rectangle.outline_lines().iter().map(|l| l.start).collect(),
                true,
            ),
            Self::Ellipse(ellipse) => (
                ellipse
                    .approx_with_lines()
                    .iter()
                    .map(|l| l.start)
                    .collect(),
                true,
            ),
            Self::QuadraticBezier(quadbez) => {
                let lines = quadbez.approx_with_lines(16);
                (
                    lines
                        .iter()
                        .map(|l| l.start)
                        .chain(lines.last().map(|l| l.end))
                        .collect(),
                    false,
                )
            }
            Self::CubicBezier(cubbez) => {
                let lines = cubbez.approx_with_lines(16);
                (
                    lines
                        .iter()
                        .map(|l| l.start)
                        .chain(lines.last().map(|l| l.end))
                        .collect(),
                    false,
                )
            }
            Self::Polyline(polyline) => (
                std::iter::once(polyline.start)
                    .chain(polyline.path.iter().copied())
                    .collect(),
                false,
            ),
            Self::Polygon(polygon) => (
                std::iter::once(polygon.start)
                    .chain(polygon.path.iter().copied())
                    .collect(),
                true,
            ),
        }
    }
}
