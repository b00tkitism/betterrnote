// Imports
use crate::document::Layout;
use crate::engine::snapshot::Snapshotable;
use crate::engine::{EngineTask, EngineTaskSender};
use crate::tasks::{OneOffTaskError, OneOffTaskHandle};
use crate::{Document, WidgetFlags};
use p2d::bounding_volume::Aabb;
use p2d::glamx::DAffine2;
use p2d::math::Vector2;
use rnote_compose::ext::AabbExt;
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tracing::error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NudgeDirection {
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
    NorthWest,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename = "camera")]
pub struct Camera {
    /// The offset in surface coordinates.
    #[serde(rename = "offset")]
    offset: Vector2,
    /// The dimensions in surface coordinates.
    #[serde(rename = "size")]
    size: Vector2,
    /// The camera zoom, origin at (0.0, 0.0).
    #[serde(rename = "zoom")]
    zoom: f64,
    /// The temporary zoom. Is used to overlay the "permanent" zoom.
    #[serde(skip)]
    temporary_zoom: f64,
    /// The view rotation in radians, applied around the center of the viewport in surface coordinates.
    ///
    /// Normalized to the range (-PI, PI].
    #[serde(rename = "rotation", default)]
    rotation: f64,

    /// The scale factor of the surface, usually 1.0 or 2.0 for high-dpi screens.
    ///
    /// This value could become a non-integer value in the future, so it is stored as float.
    #[serde(skip)]
    scale_factor: f64,

    #[serde(skip)]
    zoom_task_handle: Option<crate::tasks::OneOffTaskHandle>,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            offset: Vector2::new(-Self::OVERSHOOT_HORIZONTAL, -Self::OVERSHOOT_VERTICAL),
            size: Vector2::new(800.0, 600.0),
            zoom: 1.0,
            temporary_zoom: 1.0,
            rotation: 0.0,
            scale_factor: 1.0,
            zoom_task_handle: None,
        }
    }
}

impl Snapshotable for Camera {
    fn extract_snapshot_data(&self) -> Self {
        Self {
            offset: self.offset,
            size: self.size,
            zoom: self.zoom,
            rotation: self.rotation,
            ..Default::default()
        }
    }
}

impl Camera {
    pub const ZOOM_MIN: f64 = 0.02;
    pub const ZOOM_MAX: f64 = 64.0;
    pub const ZOOM_DEFAULT: f64 = 1.0;
    // The zoom timeout time.
    pub const ZOOM_TIMEOUT: Duration = Duration::from_millis(400);
    // when performing a drag - zoom 0.5% zoom for every pixel in y dir
    pub const DRAG_ZOOM_MAGN_ZOOM_FACTOR: f64 = 0.005;
    pub const OVERSHOOT_HORIZONTAL: f64 = 96.0;
    pub const OVERSHOOT_VERTICAL: f64 = 96.0;
    /// Rotations closer than this to a multiple of 90 degrees are snapped onto it, when rotation snapping is enabled.
    pub const ROTATION_SNAP_THRESHOLD: f64 = 5.0 * std::f64::consts::PI / 180.0;

    pub fn with_zoom(mut self, zoom: f64) -> Self {
        self.zoom = zoom.clamp(Self::ZOOM_MIN, Self::ZOOM_MAX);
        self
    }

    pub fn with_offset(mut self, offset: Vector2) -> Self {
        self.offset = offset;
        self
    }
    pub fn with_size(mut self, size: Vector2) -> Self {
        self.size = size;
        self
    }

    pub fn with_rotation(mut self, rotation: f64) -> Self {
        self.rotation = Self::normalize_angle(rotation);
        self
    }

    /// Normalizes an angle to the range (-PI, PI]. Non-finite angles become 0.0.
    fn normalize_angle(angle: f64) -> f64 {
        use std::f64::consts::{PI, TAU};
        if !angle.is_finite() {
            return 0.0;
        }
        if angle > -PI && angle <= PI {
            return angle;
        }
        let a = angle.rem_euclid(TAU);
        if a > PI { a - TAU } else { a }
    }

    /// The view rotation in radians, in range (-PI, PI].
    pub fn rotation(&self) -> f64 {
        self.rotation
    }

    /// Set the view rotation (radians). It is applied around the viewport center.
    pub fn set_rotation(&mut self, rotation: f64) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        let rotation = Self::normalize_angle(rotation);
        if rotation != self.rotation {
            self.rotation = rotation;
            widget_flags.view_modified = true;
            widget_flags.redraw = true;
        }
        widget_flags
    }

    /// The rotation snapped onto the closest multiple of 90 degrees, if it is within the snap threshold.
    pub fn snapped_rotation(rotation: f64) -> f64 {
        use std::f64::consts::FRAC_PI_2;
        let nearest = (rotation / FRAC_PI_2).round() * FRAC_PI_2;
        if (rotation - nearest).abs() <= Self::ROTATION_SNAP_THRESHOLD {
            Self::normalize_angle(nearest)
        } else {
            rotation
        }
    }

    /// Converts a translation in (rotated) surface coordinates, e.g. a drag delta on screen,
    /// into the equivalent change of the camera offset.
    pub fn surface_delta_to_offset_delta(&self, delta: Vector2) -> Vector2 {
        DAffine2::from_angle(-self.rotation).transform_vector2(delta)
    }

    /// The offset that keeps the document position `doc_pos` at the surface position `surface_pos`
    /// with the given zoom and the current rotation.
    pub fn offset_for_doc_pos_at_surface_pos(
        &self,
        doc_pos: Vector2,
        surface_pos: Vector2,
        zoom: f64,
    ) -> Vector2 {
        // surface = R_c * (doc * zoom - offset), with R_c the rotation around the viewport center c.
        // => doc * zoom - offset = R^-1 * (surface - c) + c
        let center = self.size * 0.5;
        let unrotated =
            DAffine2::from_angle(-self.rotation).transform_vector2(surface_pos - center) + center;
        doc_pos * zoom - unrotated
    }

    /// The current viewport offset in surface coordinate space.
    pub fn offset(&self) -> Vector2 {
        self.offset
    }

    pub fn set_offset(&mut self, offset: Vector2, doc: &Document) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();

        let (mins, maxs) = self.surface_mins_maxs(doc);
        let offset_maxs = Vector2::new(
            (maxs.x - self.size.x).max(mins.x),
            (maxs.y - self.size.y).max(mins.y),
        );

        self.offset = Vector2::new(
            offset.x.clamp(mins.x, offset_maxs.x),
            offset.y.clamp(mins.y, offset_maxs.y),
        );

        widget_flags.view_modified = true;
        widget_flags
    }

    /// The minimum and maximum surface bounds (document including overshoot) in surface coordinate space.
    pub fn surface_mins_maxs(&self, doc: &Document) -> (Vector2, Vector2) {
        let total_zoom = self.total_zoom();

        let (h_lower, h_upper) = match doc.config.layout {
            Layout::FixedSize | Layout::ContinuousVertical => (
                doc.x * total_zoom - Self::OVERSHOOT_HORIZONTAL,
                (doc.x + doc.width) * total_zoom + Self::OVERSHOOT_HORIZONTAL,
            ),
            Layout::SemiInfinite => (
                doc.x * total_zoom - Self::OVERSHOOT_HORIZONTAL,
                (doc.x + doc.width) * total_zoom,
            ),
            Layout::Infinite => (doc.x * total_zoom, (doc.x + doc.width) * total_zoom),
        };
        let (v_lower, v_upper) = match doc.config.layout {
            Layout::FixedSize | Layout::ContinuousVertical => (
                doc.y * total_zoom - Self::OVERSHOOT_VERTICAL,
                (doc.y + doc.height) * total_zoom + Self::OVERSHOOT_VERTICAL,
            ),
            Layout::SemiInfinite => (
                doc.y * total_zoom - Self::OVERSHOOT_VERTICAL,
                (doc.y + doc.height) * total_zoom,
            ),
            Layout::Infinite => (doc.y * total_zoom, (doc.y + doc.height) * total_zoom),
        };

        (
            Vector2::new(h_lower, v_lower),
            Vector2::new(h_upper, v_upper),
        )
    }

    /// The current viewport size in surface coordinate space.
    pub fn size(&self) -> Vector2 {
        self.size
    }

    pub fn set_size(&mut self, size: Vector2) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        self.size = size;

        widget_flags.view_modified = true;
        widget_flags.resize = true;
        widget_flags
    }

    /// The permanent zoom.
    pub fn zoom(&self) -> f64 {
        self.zoom
    }

    /// Set the permanent zoom.
    pub fn zoom_to(&mut self, zoom: f64) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        self.zoom = zoom.clamp(Self::ZOOM_MIN, Self::ZOOM_MAX);
        widget_flags.zoomed = true;
        widget_flags
    }

    /// The temporary zoom, to be overlaid on the surface when zooming with a timeout.
    pub fn temporary_zoom(&self) -> f64 {
        self.temporary_zoom
    }

    /// Set the temporary zoom.
    pub fn zoom_temporarily_to(&mut self, temporary_zoom: f64) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        self.temporary_zoom =
            temporary_zoom.clamp(Camera::ZOOM_MIN / self.zoom, Camera::ZOOM_MAX / self.zoom);
        widget_flags.zoomed_temporarily = true;
        widget_flags
    }

    /// First zoom temporarily and then permanently after a timeout.
    ///
    /// Repeated calls to this function reset the timeout.
    pub(crate) fn zoom_w_timeout(&mut self, zoom: f64, tasks_tx: EngineTaskSender) -> WidgetFlags {
        let old_zoom = self.zoom();
        let mut reinstall_zoom_task = false;

        // zoom temporarily immediately
        let new_temporary_zoom = zoom / old_zoom;
        let widget_flags = self.zoom_temporarily_to(new_temporary_zoom);

        let zoom_task = move || {
            tasks_tx.send(EngineTask::Zoom(zoom));
        };
        if let Some(handle) = self.zoom_task_handle.as_mut() {
            match handle.replace_task(zoom_task.clone()) {
                Ok(()) => {}
                Err(OneOffTaskError::TimeoutReached) => {
                    reinstall_zoom_task = true;
                }
                Err(e) => {
                    error!("Could not replace task for one off zoom task, Err: {e:?}");
                    reinstall_zoom_task = true;
                }
            }
        } else {
            reinstall_zoom_task = true;
        }

        if reinstall_zoom_task {
            self.zoom_task_handle = Some(OneOffTaskHandle::new(zoom_task, Self::ZOOM_TIMEOUT));
        }

        widget_flags
    }

    /// The total zoom of the camera, including the temporary zoom.
    pub fn total_zoom(&self) -> f64 {
        self.zoom * self.temporary_zoom
    }

    /// The scaling factor for generating bitmap images with the current permanent zoom.
    ///
    /// Takes the scale factor in account
    pub fn image_scale(&self) -> f64 {
        self.zoom * self.scale_factor
    }

    /// The scale factor that gets set according to the toolkit hi-dpi settings.
    ///
    /// For Gtk it currently is 1.0 for scaling < 150%, 2.0 for >= 150% and < 250%, ..
    pub fn scale_factor(&self) -> f64 {
        self.scale_factor
    }

    pub fn set_scale_factor(&mut self, scale_factor: f64) -> WidgetFlags {
        self.scale_factor = scale_factor;
        let mut widget_flags = WidgetFlags::default();
        widget_flags.redraw = true;
        widget_flags
    }

    /// The viewport in document coordinate space.
    ///
    /// When the view is rotated, this is the bounding box of the rotated visible area.
    pub fn viewport(&self) -> Aabb {
        let total_zoom = self.total_zoom();

        if self.rotation == 0.0 {
            return Aabb::new_positive(
                self.offset / total_zoom,
                (self.offset + self.size) / total_zoom,
            );
        }
        self.transform_inv_bounds(Aabb::new(Vector2::ZERO, self.size))
    }

    /// The current viewport center in document coordinate space.
    pub fn viewport_center(&self) -> Vector2 {
        (self.offset + self.size * 0.5) / self.total_zoom()
    }

    /// Set the viewport center.
    ///
    /// `center` must be in document coordinate space.
    pub fn set_viewport_center(&mut self, center: Vector2) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        self.offset = center * self.total_zoom() - self.size * 0.5;
        widget_flags.view_modified = true;
        widget_flags
    }

    /// Transform Aabb from document coords to surface coords.
    ///
    /// When the view is rotated, the bounding box of the transformed bounds is returned.
    pub fn transform_bounds(&self, bounds: Aabb) -> Aabb {
        if self.rotation == 0.0 {
            return bounds.scale(self.total_zoom()).translate(-self.offset);
        }
        transform_aabb(&self.transform(), bounds)
    }

    /// Transform Aabb from surface coords to document coords.
    ///
    /// When the view is rotated, the bounding box of the transformed bounds is returned.
    pub fn transform_inv_bounds(&self, bounds: Aabb) -> Aabb {
        if self.rotation == 0.0 {
            return bounds.translate(self.offset).scale(1.0 / self.total_zoom());
        }
        transform_aabb(&self.transform().inverse(), bounds)
    }

    /// The rotation around the viewport center in surface coordinates.
    fn surface_rotation(&self) -> DAffine2 {
        let center = self.size * 0.5;
        DAffine2::from_translation(center)
            * DAffine2::from_angle(self.rotation)
            * DAffine2::from_translation(-center)
    }

    /// The transform from document coords to surface coords.
    ///
    /// To get the inverse, call `.inverse()`.
    pub fn transform(&self) -> DAffine2 {
        // LHS is applied onto RHS, so the order is scaling by zoom -> Translation by offset
        // -> rotation around the viewport center.
        self.surface_rotation()
            * DAffine2::from_translation(-self.offset)
            * DAffine2::from_scale(Vector2::splat(self.total_zoom()))
    }

    /// The gsk transform for the GTK snapshot function.
    ///
    /// GTKs transformations are applied on its coordinate system,
    /// so we need to reverse the transformation order (translate, then scale).
    /// To get the inverse, call .invert().
    #[cfg(feature = "ui")]
    pub fn transform_for_gtk_snapshot(&self) -> gtk4::gsk::Transform {
        let total_zoom = self.total_zoom();
        let center = self.size * 0.5;

        gtk4::gsk::Transform::new()
            .translate(&gtk4::graphene::Point::new(
                center[0] as f32,
                center[1] as f32,
            ))
            .rotate(self.rotation.to_degrees() as f32)
            .translate(&gtk4::graphene::Point::new(
                -center[0] as f32,
                -center[1] as f32,
            ))
            .translate(&gtk4::graphene::Point::new(
                -self.offset[0] as f32,
                -self.offset[1] as f32,
            ))
            .scale(total_zoom as f32, total_zoom as f32)
    }

    /// Detects if a nudge is needed, meaning: the position is close to an edge of the current viewport.
    pub fn detect_nudge_needed(&self, pos: Vector2) -> Option<NudgeDirection> {
        const NUDGE_VIEWPORT_DIST: f64 = 10.0;
        let viewport = self.viewport();
        let nudge_north = pos[1] <= viewport.mins[1] + NUDGE_VIEWPORT_DIST;
        let nudge_east = pos[0] >= viewport.maxs[0] - NUDGE_VIEWPORT_DIST;
        let nudge_south = pos[1] >= viewport.maxs[1] - NUDGE_VIEWPORT_DIST;
        let nudge_west = pos[0] <= viewport.mins[0] + NUDGE_VIEWPORT_DIST;

        match (nudge_north, nudge_east, nudge_south, nudge_west) {
            (true, false, _, false) => Some(NudgeDirection::North),
            (true, true, _, _) => Some(NudgeDirection::NorthEast),
            (false, true, false, _) => Some(NudgeDirection::East),
            (_, true, true, _) => Some(NudgeDirection::SouthEast),
            (_, false, true, false) => Some(NudgeDirection::South),
            (_, _, true, true) => Some(NudgeDirection::SouthWest),
            (false, _, false, true) => Some(NudgeDirection::West),
            (true, _, _, true) => Some(NudgeDirection::NorthWest),
            (false, false, false, false) => None,
        }
    }

    pub fn nudge_by(
        &mut self,
        amount: f64,
        direction: NudgeDirection,
        doc: &Document,
    ) -> WidgetFlags {
        let nudge_offset = match direction {
            NudgeDirection::North => Vector2::new(0., -amount),
            NudgeDirection::NorthEast => Vector2::new(amount, -amount),
            NudgeDirection::East => Vector2::new(amount, 0.),
            NudgeDirection::SouthEast => Vector2::new(amount, amount),
            NudgeDirection::South => Vector2::new(0., amount),
            NudgeDirection::SouthWest => Vector2::new(-amount, amount),
            NudgeDirection::West => Vector2::new(-amount, 0.),
            NudgeDirection::NorthWest => Vector2::new(-amount, -amount),
        };
        self.set_offset(self.offset() + nudge_offset, doc)
    }

    pub fn nudge(&mut self, direction: NudgeDirection, doc: &Document) -> WidgetFlags {
        const NUDGE_AMOUNT: f64 = 20.0;
        self.nudge_by(NUDGE_AMOUNT, direction, doc)
    }

    pub fn nudge_w_pos(&mut self, pos: Vector2, doc: &Document) -> WidgetFlags {
        let mut widget_flags = WidgetFlags::default();
        if let Some(nudge_direction) = self.detect_nudge_needed(pos) {
            widget_flags |= self.nudge(nudge_direction, doc);
        }
        widget_flags
    }
}

/// The bounding box of the transformed corners of `bounds`.
fn transform_aabb(transform: &DAffine2, bounds: Aabb) -> Aabb {
    let corners = [
        bounds.mins,
        Vector2::new(bounds.maxs.x, bounds.mins.y),
        bounds.maxs,
        Vector2::new(bounds.mins.x, bounds.maxs.y),
    ]
    .map(|c| transform.transform_point2(c));
    let mins = corners
        .iter()
        .fold(Vector2::splat(f64::MAX), |a, c| a.min(*c));
    let maxs = corners
        .iter()
        .fold(Vector2::splat(f64::MIN), |a, c| a.max(*c));
    Aabb::new(mins, maxs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use approx::assert_relative_eq;

    #[test]
    fn transform_vec() {
        let offset = Vector2::new(4.0, 2.0);
        let zoom = 1.5;
        let camera = Camera::default().with_zoom(zoom).with_offset(offset);

        // Point in document coordinates
        let p0 = Vector2::new(10.0, 2.0);

        // first zoom, then scale
        assert_relative_eq!(
            camera.transform().transform_point2(p0),
            (p0 * zoom) - offset
        );
    }

    #[test]
    fn viewport() {
        let zoom = 2.0;
        let offset = Vector2::splat(10.0);
        let size = Vector2::new(20.0, 30.0);

        let camera = Camera::default()
            .with_zoom(zoom)
            .with_offset(offset)
            .with_size(size);

        let mins = offset / zoom;
        let maxs = (offset + size) / zoom;
        let viewport = camera.viewport();

        assert_relative_eq!(viewport.mins, mins);
        assert_relative_eq!(viewport.maxs, maxs);
    }

    fn rotated_camera(rotation: f64) -> Camera {
        Camera::default()
            .with_zoom(2.0)
            .with_offset(Vector2::new(10.0, 20.0))
            .with_size(Vector2::new(200.0, 100.0))
            .with_rotation(rotation)
    }

    #[test]
    fn rotation_is_normalized() {
        use std::f64::consts::PI;
        assert_relative_eq!(Camera::normalize_angle(3.0 * PI), PI);
        assert_relative_eq!(Camera::normalize_angle(-PI), PI);
        assert_relative_eq!(Camera::normalize_angle(-0.5), -0.5);
        assert_eq!(Camera::normalize_angle(f64::NAN), 0.0);
    }

    #[test]
    fn rotation_keeps_viewport_center_fixed() {
        let unrotated = rotated_camera(0.0);
        let rotated = rotated_camera(0.7);
        let center_doc = unrotated.viewport_center();
        assert_relative_eq!(rotated.viewport_center(), center_doc);
        assert_relative_eq!(
            rotated.transform().transform_point2(center_doc),
            Vector2::new(100.0, 50.0),
            epsilon = 1e-9
        );
    }

    #[test]
    fn rotated_transform_round_trip() {
        let camera = rotated_camera(1.234);
        let p = Vector2::new(37.0, -12.5);
        let back = camera
            .transform()
            .inverse()
            .transform_point2(camera.transform().transform_point2(p));
        assert_relative_eq!(back, p, epsilon = 1e-9);
        // Distances in document space are only scaled by the zoom, regardless of rotation.
        let q = Vector2::new(40.0, -8.5);
        let surface_dist = (camera.transform().transform_point2(p)
            - camera.transform().transform_point2(q))
        .length();
        assert_relative_eq!(surface_dist, (p - q).length() * 2.0, epsilon = 1e-9);
    }

    #[test]
    fn rotated_viewport_contains_visible_corners() {
        let camera = rotated_camera(0.5);
        let viewport = camera.viewport();
        let inv = camera.transform().inverse();
        for corner in [
            Vector2::ZERO,
            Vector2::new(200.0, 0.0),
            Vector2::new(200.0, 100.0),
            Vector2::new(0.0, 100.0),
        ] {
            let doc = inv.transform_point2(corner);
            assert!(viewport.mins.x <= doc.x + 1e-9 && doc.x <= viewport.maxs.x + 1e-9);
            assert!(viewport.mins.y <= doc.y + 1e-9 && doc.y <= viewport.maxs.y + 1e-9);
        }
        // The rotated visible area is larger than the unrotated one.
        let unrotated = rotated_camera(0.0).viewport();
        assert!(viewport.extents().x > unrotated.extents().x);
    }

    #[test]
    fn surface_delta_pans_in_screen_direction() {
        let camera = rotated_camera(0.9);
        let doc = Vector2::new(50.0, 30.0);
        let before = camera.transform().transform_point2(doc);
        let delta = Vector2::new(7.0, -3.0);
        // Panning the view by `delta` on screen moves content by `-delta`.
        let panned = camera
            .clone()
            .with_offset(camera.offset() + camera.surface_delta_to_offset_delta(delta));
        let after = panned.transform().transform_point2(doc);
        assert_relative_eq!(after, before - delta, epsilon = 1e-9);
    }

    #[test]
    fn offset_for_doc_pos_at_surface_pos_pins_point() {
        let camera = rotated_camera(-0.4);
        let doc = Vector2::new(80.0, 60.0);
        let surface = Vector2::new(120.0, 40.0);
        let offset = camera.offset_for_doc_pos_at_surface_pos(doc, surface, 3.0);
        let new = camera.clone().with_zoom(3.0).with_offset(offset);
        assert_relative_eq!(
            new.transform().transform_point2(doc),
            surface,
            epsilon = 1e-9
        );
    }

    #[test]
    fn rotation_snapping() {
        use std::f64::consts::FRAC_PI_2;
        let deg = std::f64::consts::PI / 180.0;
        assert_relative_eq!(Camera::snapped_rotation(3.0 * deg), 0.0);
        assert_relative_eq!(Camera::snapped_rotation(FRAC_PI_2 - 4.0 * deg), FRAC_PI_2);
        assert_relative_eq!(Camera::snapped_rotation(10.0 * deg), 10.0 * deg);
    }

    #[test]
    fn rotation_is_persisted_in_snapshot() {
        let camera = rotated_camera(0.3);
        assert_relative_eq!(camera.extract_snapshot_data().rotation(), 0.3);
        let json = serde_json::to_string(&camera).unwrap();
        let loaded: Camera = serde_json::from_str(&json).unwrap();
        assert_relative_eq!(loaded.rotation(), 0.3);
        // Older documents without a rotation load unrotated.
        let legacy: Camera =
            serde_json::from_str(r#"{"offset":[0.0,0.0],"size":[10.0,10.0],"zoom":1.0}"#).unwrap();
        assert_eq!(legacy.rotation(), 0.0);
    }
}
