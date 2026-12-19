//! Perspective grids: lines fanning out from one, two or three vanishing points, that strokes can be snapped to.
//!
//! Modelled on the reference application's `Perspective1PointGrid`, `Perspective2PointGrid` and
//! `Perspective3PointGrid` and their `GridPerspectiveProperties`:
//! - every vanishing point has `density` lines through it, one every half turn / `density`,
//!   starting half a step from the horizon;
//! - the horizon goes through the first vanishing point, along the line to the second one,
//!   or with its own angle for a one point grid;
//! - strokes are snapped to the line through their start that runs towards a vanishing point,
//!   or for one and two point grids also to the horizontal / vertical of the horizon;
//! - the presets place the vanishing points around the middle of the view.

use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use rnote_compose::Color;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// The number of vanishing points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PerspectiveKind {
    /// One vanishing point on the horizon.
    #[serde(rename = "one_point")]
    OnePoint,
    /// Two vanishing points on the horizon.
    #[serde(rename = "two_point")]
    TwoPoint,
    /// Two vanishing points on the horizon and one above or below it.
    #[serde(rename = "three_point")]
    ThreePoint,
}

impl PerspectiveKind {
    /// Every kind.
    pub const ALL: [Self; 3] = [Self::OnePoint, Self::TwoPoint, Self::ThreePoint];

    /// The number of vanishing points of the kind.
    pub fn vanishing_points(self) -> usize {
        match self {
            Self::OnePoint => 1,
            Self::TwoPoint => 2,
            Self::ThreePoint => 3,
        }
    }

    /// The presets of the kind, in the order they are offered.
    pub fn presets(self) -> &'static [PerspectivePreset] {
        use PerspectivePreset::*;
        match self {
            Self::OnePoint => &[OnePointCentered],
            Self::TwoPoint => &[
                TwoPointCentered,
                TwoPointHalfNarrow,
                TwoPointQuarterNarrow,
                TwoPointSideNarrow,
                TwoPointHalfWide,
                TwoPointQuarterWide,
                TwoPointSideWide,
                TwoPointHalfWideBelow,
                TwoPointSideUltrawide,
            ],
            Self::ThreePoint => &[
                ThreePointCentered,
                ThreePointThreeQuarterNarrow,
                ThreePointHalfNarrow,
                ThreePointThreeQuarterWide,
                ThreePointQuarterWide,
                ThreePointSideWideBelow,
                ThreePointQuarterWideBelow,
                ThreePointThreeQuarterUltrawideBelow,
                ThreePointThreeQuarterUltrawide,
            ],
        }
    }
}

/// The placements of the vanishing points the reference application offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PerspectivePreset {
    OnePointCentered,
    TwoPointCentered,
    TwoPointHalfNarrow,
    TwoPointQuarterNarrow,
    TwoPointSideNarrow,
    TwoPointHalfWide,
    TwoPointQuarterWide,
    TwoPointSideWide,
    TwoPointHalfWideBelow,
    TwoPointSideUltrawide,
    ThreePointCentered,
    ThreePointThreeQuarterNarrow,
    ThreePointHalfNarrow,
    ThreePointThreeQuarterWide,
    ThreePointQuarterWide,
    ThreePointSideWideBelow,
    ThreePointQuarterWideBelow,
    ThreePointThreeQuarterUltrawideBelow,
    ThreePointThreeQuarterUltrawide,
}

impl PerspectivePreset {
    /// The kind of grid of the preset.
    pub fn kind(self) -> PerspectiveKind {
        use PerspectivePreset::*;
        match self {
            OnePointCentered => PerspectiveKind::OnePoint,
            TwoPointCentered
            | TwoPointHalfNarrow
            | TwoPointQuarterNarrow
            | TwoPointSideNarrow
            | TwoPointHalfWide
            | TwoPointQuarterWide
            | TwoPointSideWide
            | TwoPointHalfWideBelow
            | TwoPointSideUltrawide => PerspectiveKind::TwoPoint,
            _ => PerspectiveKind::ThreePoint,
        }
    }

    /// The name it is listed with.
    pub fn name(self) -> &'static str {
        use PerspectivePreset::*;
        match self {
            OnePointCentered | TwoPointCentered | ThreePointCentered => "Centered",
            TwoPointHalfNarrow | ThreePointHalfNarrow => "1/2 Narrow",
            TwoPointQuarterNarrow => "1/4 Narrow",
            TwoPointSideNarrow => "Side Narrow",
            TwoPointHalfWide => "1/2 Wide",
            TwoPointQuarterWide | ThreePointQuarterWide => "1/4 Wide",
            TwoPointSideWide => "Side Wide",
            TwoPointHalfWideBelow => "1/2 Wide Below",
            TwoPointSideUltrawide => "Side Ultrawide",
            ThreePointThreeQuarterNarrow => "3/4 Narrow",
            ThreePointThreeQuarterWide => "3/4 Wide",
            ThreePointSideWideBelow => "Side Wide Below",
            ThreePointQuarterWideBelow => "1/4 Wide Below",
            ThreePointThreeQuarterUltrawideBelow => "3/4 Ultrawide Below",
            ThreePointThreeQuarterUltrawide => "3/4 Ultrawide",
        }
    }

    /// The vanishing points around the middle of the view, at a zoom of 1, with y going up.
    ///
    /// The values are the reference application's (`GridPerspectiveProperties` presets).
    fn vanishing_points(self) -> &'static [[f64; 2]] {
        use PerspectivePreset::*;
        match self {
            OnePointCentered => &[[0.0, 0.0]],
            TwoPointCentered => &[[-350.0, 0.0], [350.0, 0.0]],
            TwoPointHalfNarrow => &[[-1040.0, 1095.0], [2960.0, 1095.0]],
            TwoPointQuarterNarrow => &[[-2290.0, 495.0], [1660.0, 495.0]],
            TwoPointSideNarrow => &[[-2290.0, -355.0], [1660.0, -355.0]],
            TwoPointHalfWide => &[[-1440.0, 675.0], [660.0, 675.0]],
            TwoPointQuarterWide => &[[-440.0, 195.0], [1460.0, 195.0]],
            TwoPointSideWide => &[[-1790.0, -105.0], [310.0, -105.0]],
            TwoPointHalfWideBelow => &[[-1440.0, -630.0], [660.0, -630.0]],
            TwoPointSideUltrawide => &[[-600.0, 0.0], [290.0, 0.0]],
            ThreePointCentered => &[[-400.0, -300.0], [400.0, -300.0], [0.0, 300.0]],
            ThreePointThreeQuarterNarrow => {
                &[[-2000.0, 1650.0], [1750.0, 1650.0], [-250.0, -7750.0]]
            }
            ThreePointHalfNarrow => &[[-1670.0, 1230.0], [2050.0, 1230.0], [150.0, -8150.0]],
            ThreePointThreeQuarterWide => &[[-810.0, 750.0], [1050.0, 750.0], [130.0, -4750.0]],
            ThreePointQuarterWide => &[[-1100.0, 250.0], [750.0, 250.0], [-150.0, -6050.0]],
            ThreePointSideWideBelow => &[[-650.0, -310.0], [1150.0, -310.0], [120.0, -4250.0]],
            ThreePointQuarterWideBelow => &[[-1300.0, -250.0], [800.0, -250.0], [-250.0, -4200.0]],
            ThreePointThreeQuarterUltrawideBelow => {
                &[[-850.0, -750.0], [850.0, -750.0], [0.0, 850.0]]
            }
            ThreePointThreeQuarterUltrawide => &[[-950.0, 950.0], [950.0, 950.0], [0.0, -350.0]],
        }
    }
}

/// A perspective grid, in document coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename = "perspective_grid")]
pub struct PerspectiveGrid {
    /// One, two or three vanishing points. The horizon goes through the first two.
    #[serde(rename = "vanishing_points")]
    pub vanishing_points: Vec<Vector2>,
    /// The angle of the horizon of a one point grid, in radians. Grids with more points take it from
    /// their first two vanishing points.
    #[serde(rename = "horizon_angle")]
    pub horizon_angle: f64,
    /// The number of lines through each vanishing point.
    #[serde(rename = "density")]
    pub density: u32,
    /// The width of the lines on the screen, so it does not change with the zoom.
    #[serde(rename = "line_width")]
    pub line_width: f64,
    /// The colour of the lines; `None` takes the colour of the background pattern.
    #[serde(rename = "color")]
    pub color: Option<Color>,
    /// The opacity of the lines.
    #[serde(rename = "opacity")]
    pub opacity: f64,
    /// Whether brush strokes are snapped to the lines.
    #[serde(rename = "snap")]
    pub snap: bool,
    /// Whether the lines are only drawn on the artboard.
    #[serde(rename = "confine_to_artboard")]
    pub confine_to_artboard: bool,
}

impl Default for PerspectiveGrid {
    fn default() -> Self {
        Self {
            vanishing_points: vec![Vector2::ZERO],
            horizon_angle: 0.0,
            density: Self::DENSITY_DEFAULT,
            line_width: 1.0,
            color: None,
            opacity: 1.0,
            snap: true,
            confine_to_artboard: false,
        }
    }
}

impl PerspectiveGrid {
    /// The number of lines through a vanishing point of a new grid, as in the reference application.
    pub const DENSITY_DEFAULT: u32 = 30;
    pub const DENSITY_MIN: u32 = 4;
    pub const DENSITY_MAX: u32 = 180;
    pub const LINE_WIDTH_MIN: f64 = 0.25;
    pub const LINE_WIDTH_MAX: f64 = 8.0;
    /// The radius of the vanishing point markers on the screen.
    pub const VANISHING_POINT_RADIUS: f64 = 5.0;

    /// A grid with the preset's vanishing points around the centre, sized for the zoom.
    pub fn from_preset(preset: PerspectivePreset, center: Vector2, zoom: f64) -> Self {
        let mut grid = Self::default();
        grid.apply_preset(preset, center, zoom);
        grid
    }

    /// Places the vanishing points as in the preset, keeping the other settings.
    pub fn apply_preset(&mut self, preset: PerspectivePreset, center: Vector2, zoom: f64) {
        let zoom = if zoom.is_finite() && zoom > 0.0 {
            zoom
        } else {
            1.0
        };
        // The presets have y going up, the document has it going down.
        self.vanishing_points = preset
            .vanishing_points()
            .iter()
            .map(|[x, y]| center + Vector2::new(*x, -*y) / zoom)
            .collect();
        self.horizon_angle = 0.0;
    }

    /// The kind of grid, from the number of vanishing points.
    pub fn kind(&self) -> PerspectiveKind {
        match self.vanishing_points.len() {
            0 | 1 => PerspectiveKind::OnePoint,
            2 => PerspectiveKind::TwoPoint,
            _ => PerspectiveKind::ThreePoint,
        }
    }

    /// The direction of the horizon, as an angle in radians.
    pub fn horizon_angle(&self) -> f64 {
        match self.vanishing_points.as_slice() {
            [a, b, ..] if (*b - *a).length_squared() > 0.0 => (b.y - a.y).atan2(b.x - a.x),
            _ => self.horizon_angle,
        }
    }

    /// The point the horizon goes through.
    pub fn horizon_point(&self) -> Vector2 {
        self.vanishing_points
            .first()
            .copied()
            .unwrap_or(Vector2::ZERO)
    }

    /// The angles of the lines through every vanishing point: `density` of them, one every half turn / `density`,
    /// starting half a step from the horizon.
    fn line_angles(&self) -> impl Iterator<Item = f64> + '_ {
        let density = self.density.clamp(1, Self::DENSITY_MAX);
        let step = PI / density as f64;
        let start = self.horizon_angle() + step * 0.5;
        (0..density).map(move |i| start + step * i as f64)
    }

    /// The parts of the grid lines inside the bounds, as start and end points.
    ///
    /// These are the lines through the vanishing points and the horizon (the last one).
    pub fn lines_in(&self, bounds: Aabb) -> Vec<(Vector2, Vector2)> {
        let mut lines = Vec::new();
        for &point in &self.vanishing_points {
            for angle in self.line_angles() {
                let dir = Vector2::new(angle.cos(), angle.sin());
                if let Some(segment) = clip_line(point, dir, bounds) {
                    lines.push(segment);
                }
            }
        }
        let angle = self.horizon_angle();
        if let Some(segment) = clip_line(
            self.horizon_point(),
            Vector2::new(angle.cos(), angle.sin()),
            bounds,
        ) {
            lines.push(segment);
        }
        lines
    }

    /// The directions a stroke starting at the position can be snapped to, as unit vectors.
    ///
    /// Towards each vanishing point; a one point grid also has the horizontal and the vertical, a two point grid the
    /// vertical of its horizon.
    pub fn snap_directions(&self, pos: Vector2) -> Vec<Vector2> {
        let mut dirs: Vec<Vector2> = self
            .vanishing_points
            .iter()
            .map(|point| *point - pos)
            .filter(|dir| dir.length_squared() > f64::EPSILON)
            .map(|dir| dir.normalize())
            .collect();
        let horizon = self.horizon_angle();
        let along = Vector2::new(horizon.cos(), horizon.sin());
        let across = Vector2::new(-along.y, along.x);
        match self.kind() {
            PerspectiveKind::OnePoint => dirs.extend([along, across]),
            PerspectiveKind::TwoPoint => dirs.push(across),
            PerspectiveKind::ThreePoint => {}
        }
        dirs
    }

    /// The snap direction that is nearest to the direction of the movement.
    pub fn nearest_snap_direction(&self, start: Vector2, movement: Vector2) -> Option<Vector2> {
        if movement.length_squared() <= f64::EPSILON || !movement.is_finite() {
            return None;
        }
        let movement = movement.normalize();
        self.snap_directions(start)
            .into_iter()
            // A line goes both ways.
            .max_by(|a, b| a.dot(movement).abs().total_cmp(&b.dot(movement).abs()))
    }

    /// Moves the vanishing point with the index.
    pub fn move_vanishing_point(&mut self, index: usize, pos: Vector2) {
        if !pos.is_finite() {
            return;
        }
        if let Some(point) = self.vanishing_points.get_mut(index) {
            *point = pos;
        }
    }

    /// Moves the whole grid.
    pub fn translate(&mut self, offset: Vector2) {
        if !offset.is_finite() {
            return;
        }
        for point in &mut self.vanishing_points {
            *point += offset;
        }
    }

    /// Changes the number of vanishing points, keeping the ones there are.
    ///
    /// New points are put on the horizon, or for the third one away from it, as far as `spread`.
    pub fn set_kind(&mut self, kind: PerspectiveKind, spread: f64) {
        let target = kind.vanishing_points();
        let spread = if spread.is_finite() && spread > 0.0 {
            spread
        } else {
            350.0
        };
        if self.vanishing_points.is_empty() {
            self.vanishing_points.push(Vector2::ZERO);
        }
        while self.vanishing_points.len() < target {
            let angle = self.horizon_angle();
            let along = Vector2::new(angle.cos(), angle.sin());
            let first = self.vanishing_points[0];
            let next = match self.vanishing_points.len() {
                1 => first + along * spread * 2.0,
                _ => {
                    let second = self.vanishing_points[1];
                    // Below the middle of the horizon, on the screen.
                    (first + second) * 0.5 + Vector2::new(-along.y, along.x) * spread * 2.0
                }
            };
            self.vanishing_points.push(next);
        }
        self.vanishing_points.truncate(target);
    }
}

/// The part of the line through the point with the direction that is inside the bounds.
fn clip_line(point: Vector2, dir: Vector2, bounds: Aabb) -> Option<(Vector2, Vector2)> {
    if !point.is_finite() || !dir.is_finite() || dir.length_squared() <= 0.0 {
        return None;
    }
    let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
    for axis in 0..2 {
        let (p, d) = (point[axis], dir[axis]);
        let (lo, hi) = (bounds.mins[axis], bounds.maxs[axis]);
        if d.abs() < 1e-12 {
            if p < lo || p > hi {
                return None;
            }
        } else {
            let (a, b) = ((lo - p) / d, (hi - p) / d);
            t0 = t0.max(a.min(b));
            t1 = t1.min(a.max(b));
        }
    }
    (t0 < t1).then(|| (point + dir * t0, point + dir * t1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vector2, b: Vector2) -> bool {
        (a - b).length() < 1e-6
    }

    #[test]
    fn presets_place_the_vanishing_points_around_the_centre() {
        let center = Vector2::new(1000.0, 500.0);
        let grid = PerspectiveGrid::from_preset(PerspectivePreset::TwoPointCentered, center, 1.0);
        assert_eq!(grid.kind(), PerspectiveKind::TwoPoint);
        assert!(close(grid.vanishing_points[0], Vector2::new(650.0, 500.0)));
        assert!(close(grid.vanishing_points[1], Vector2::new(1350.0, 500.0)));

        // y goes down in the document, the third point of the centred preset is above the horizon.
        let grid = PerspectiveGrid::from_preset(PerspectivePreset::ThreePointCentered, center, 2.0);
        assert_eq!(grid.kind(), PerspectiveKind::ThreePoint);
        assert!(close(grid.vanishing_points[0], Vector2::new(800.0, 650.0)));
        assert!(close(grid.vanishing_points[2], Vector2::new(1000.0, 350.0)));

        // Every preset has the number of points of its kind.
        for kind in PerspectiveKind::ALL {
            for &preset in kind.presets() {
                assert_eq!(preset.kind(), kind);
                let grid = PerspectiveGrid::from_preset(preset, center, 1.0);
                assert_eq!(grid.vanishing_points.len(), kind.vanishing_points());
                assert_eq!(grid.kind(), kind);
            }
        }
    }

    #[test]
    fn every_vanishing_point_has_density_lines_and_there_is_a_horizon() {
        let mut grid =
            PerspectiveGrid::from_preset(PerspectivePreset::TwoPointCentered, Vector2::ZERO, 1.0);
        grid.density = 12;
        let view = Aabb::new(Vector2::new(-500.0, -500.0), Vector2::new(500.0, 500.0));
        let lines = grid.lines_in(view);
        assert_eq!(lines.len(), 2 * 12 + 1);
        for (a, b) in &lines {
            for p in [a, b] {
                assert!(p.x >= -500.0 - 1e-6 && p.x <= 500.0 + 1e-6);
                assert!(p.y >= -500.0 - 1e-6 && p.y <= 500.0 + 1e-6);
            }
        }
        // The horizon goes through both points.
        let (a, b) = lines.last().unwrap();
        assert!((a.y).abs() < 1e-6 && (b.y).abs() < 1e-6);
        // The lines start half a step from the horizon, so none lies on it.
        for (a, b) in &lines[..lines.len() - 1] {
            assert!((b.y - a.y).abs() > 1e-3);
        }
        // Outside the view there is nothing.
        let far = Aabb::new(Vector2::new(1e5, 1e5), Vector2::new(1e5 + 10.0, 1e5 + 10.0));
        assert!(grid.lines_in(far).len() < lines.len());
    }

    #[test]
    fn strokes_snap_towards_the_nearest_vanishing_point_or_the_vertical() {
        let grid =
            PerspectiveGrid::from_preset(PerspectivePreset::TwoPointCentered, Vector2::ZERO, 1.0);
        let start = Vector2::new(0.0, 200.0);
        // Moving roughly towards the left point.
        let dir = grid
            .nearest_snap_direction(start, Vector2::new(-1.0, -0.5))
            .unwrap();
        assert!(close(dir, (Vector2::new(-350.0, 0.0) - start).normalize()));
        // Moving down: the vertical.
        let dir = grid
            .nearest_snap_direction(start, Vector2::new(0.05, 1.0))
            .unwrap();
        assert!(dir.x.abs() < 1e-9 && (dir.y.abs() - 1.0).abs() < 1e-9);
        // No movement: nothing yet.
        assert!(grid.nearest_snap_direction(start, Vector2::ZERO).is_none());

        // One point grids also snap to the horizontal.
        let grid =
            PerspectiveGrid::from_preset(PerspectivePreset::OnePointCentered, Vector2::ZERO, 1.0);
        let dir = grid
            .nearest_snap_direction(Vector2::new(100.0, 300.0), Vector2::new(1.0, 0.1))
            .unwrap();
        assert!(close(dir, Vector2::new(1.0, 0.0)));
    }

    #[test]
    fn the_horizon_follows_the_vanishing_points() {
        let mut grid =
            PerspectiveGrid::from_preset(PerspectivePreset::TwoPointCentered, Vector2::ZERO, 1.0);
        grid.move_vanishing_point(1, Vector2::new(-350.0, 700.0));
        assert!((grid.horizon_angle() - PI / 2.0).abs() < 1e-9);
        // Broken positions and indices do nothing.
        let before = grid.clone();
        grid.move_vanishing_point(5, Vector2::ZERO);
        grid.move_vanishing_point(0, Vector2::new(f64::NAN, 0.0));
        grid.translate(Vector2::new(0.0, f64::INFINITY));
        assert_eq!(grid, before);
        grid.translate(Vector2::new(10.0, 10.0));
        assert!(close(grid.vanishing_points[0], Vector2::new(-340.0, 10.0)));
    }

    #[test]
    fn the_kind_can_be_changed_keeping_the_points() {
        let mut grid = PerspectiveGrid::from_preset(
            PerspectivePreset::OnePointCentered,
            Vector2::new(5.0, 5.0),
            1.0,
        );
        grid.set_kind(PerspectiveKind::ThreePoint, 100.0);
        assert_eq!(grid.kind(), PerspectiveKind::ThreePoint);
        assert!(close(grid.vanishing_points[0], Vector2::new(5.0, 5.0)));
        assert!(close(grid.vanishing_points[1], Vector2::new(205.0, 5.0)));
        assert!(close(grid.vanishing_points[2], Vector2::new(105.0, 205.0)));
        grid.set_kind(PerspectiveKind::OnePoint, 100.0);
        assert_eq!(grid.vanishing_points, vec![Vector2::new(5.0, 5.0)]);
    }
}
