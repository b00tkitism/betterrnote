// Imports
use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SnapCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl SnapCorner {
    /// Determine the corner for the position to snap to depending on to which corner of the bounds it is closest to.
    pub fn determine_from_bounds(bounds: Aabb, pos: Vector2) -> Self {
        let dist_left = (pos[0] - bounds.mins[0]).abs();
        let dist_right = (pos[0] - bounds.maxs[0]).abs();
        let dist_top = (pos[1] - bounds.mins[1]).abs();
        let dist_bottom = (pos[1] - bounds.maxs[1]).abs();

        let snap_left = dist_left < dist_right;
        let snap_top = dist_top < dist_bottom;

        match (snap_left, snap_top) {
            (true, true) => Self::TopLeft,
            (true, false) => Self::BottomLeft,
            (false, true) => Self::TopRight,
            (false, false) => Self::BottomRight,
        }
    }
}

/// How near a position must be to a key point to snap to it, in surface coordinates.
pub const KEY_POINT_SNAP_DIST: f64 = 12.0;

/// Snaps a position, depending on what is enabled in the config: to a key point of a stroke that is near
/// (the ends of brush strokes, the ends, corners and centres of shapes, the corners of everything else),
/// else to the grid of the document.
///
/// Strokes in `ignore` are not snapped to (for example the one that is being drawn).
pub(crate) fn snap_position(
    pos: Vector2,
    document: &crate::Document,
    store: &crate::StrokeStore,
    camera: &crate::Camera,
    config: &crate::engine::EngineConfig,
    ignore: &[crate::store::StrokeKey],
) -> Vector2 {
    if !config.snap_positions {
        return pos;
    }
    if config.snap_key_points
        && let Some(key_point) =
            store.key_point_near(pos, KEY_POINT_SNAP_DIST / camera.total_zoom(), ignore)
    {
        return key_point;
    }
    document.snap_position(pos, config)
}
