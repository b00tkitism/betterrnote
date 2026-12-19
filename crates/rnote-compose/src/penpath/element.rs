// Imports
use crate::Transformable;
use crate::ext::DPose2Ext;
use p2d::bounding_volume::Aabb;
use p2d::glamx::DAffine2;
use p2d::glamx::prelude::DPose2;
use p2d::math::Vector2;
use serde::{Deserialize, Serialize};

/// A pen input element.
#[derive(Debug, Copy, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename = "element")]
pub struct Element {
    #[serde(rename = "pos", with = "crate::serialize::glam_vector2_dp3")]
    /// The position of the element.
    pub pos: Vector2,
    #[serde(rename = "pressure", with = "crate::serialize::f64_dp3")]
    /// The pen pressure. The valid range is [0.0, 1.0].
    pub pressure: f64,
    /// The pen tilt, packed. See [`Element::tilt`].
    #[serde(
        rename = "tilt",
        default = "packed::tilt_absent",
        skip_serializing_if = "packed::tilt_is_absent",
        with = "packed::tilt"
    )]
    pub(crate) tilt: [i16; 2],
    /// The time since the start of the stroke in milliseconds, packed. See [`Element::time`].
    #[serde(
        rename = "t",
        default = "packed::time_absent",
        skip_serializing_if = "packed::time_is_absent"
    )]
    pub(crate) time_ms: u32,
}

/// Compact storage of the optional per-sample data. An element is stored for every point of every stroke,
/// so tilt and time take 8 bytes together instead of full-size optional fields.
mod packed {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(super) const TILT_ABSENT: [i16; 2] = [i16::MIN, i16::MIN];
    pub(super) const TILT_SCALE: f64 = 10_000.0;
    pub(super) const TIME_ABSENT: u32 = u32::MAX;

    pub(super) fn tilt_absent() -> [i16; 2] {
        TILT_ABSENT
    }
    pub(super) fn tilt_is_absent(tilt: &[i16; 2]) -> bool {
        *tilt == TILT_ABSENT
    }
    pub(super) fn time_absent() -> u32 {
        TIME_ABSENT
    }
    pub(super) fn time_is_absent(time: &u32) -> bool {
        *time == TIME_ABSENT
    }
    pub(super) fn pack_tilt(tilt: [f64; 2]) -> [i16; 2] {
        if !tilt[0].is_finite() || !tilt[1].is_finite() {
            return TILT_ABSENT;
        }
        tilt.map(|v| (v.clamp(-1.0, 1.0) * TILT_SCALE).round() as i16)
    }
    pub(super) fn unpack_tilt(tilt: [i16; 2]) -> Option<[f64; 2]> {
        (tilt != TILT_ABSENT).then(|| tilt.map(|v| f64::from(v) / TILT_SCALE))
    }

    /// The tilt is written as two numbers in the range [-1.0, 1.0].
    pub(super) mod tilt {
        use super::*;

        pub fn serialize<S: Serializer>(v: &[i16; 2], s: S) -> Result<S::Ok, S::Error> {
            unpack_tilt(*v).unwrap_or([0.0; 2]).serialize(s)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[i16; 2], D::Error> {
            Ok(pack_tilt(<[f64; 2]>::deserialize(d)?))
        }
    }
}

impl Default for Element {
    fn default() -> Self {
        Self::new(Vector2::ZERO, Self::PRESSURE_DEFAULT)
    }
}

impl Transformable for Element {
    fn translate(&mut self, offset: Vector2) {
        self.pos += offset;
    }

    fn rotate(&mut self, angle: f64, center: Vector2) {
        let pose = DPose2::from_rotation_wrt_center(angle, center);
        self.pos = pose.transform_point(self.pos);
        // The tilt is a direction on the canvas, so it turns with the element.
        if let Some(tilt) = self.tilt() {
            self.set_tilt(Some(DAffine2::from_angle(angle).transform_vector2(tilt)));
        }
    }

    fn scale(&mut self, scale: Vector2) {
        self.pos *= scale;
    }
}

impl Element {
    /// The default fallback pen pressure, when it could not be retrieved from the input.
    pub const PRESSURE_DEFAULT: f64 = 0.5;

    /// A new element from a position and pressure.
    pub fn new(pos: Vector2, pressure: f64) -> Self {
        Self {
            pos,
            pressure: pressure.clamp(0.0, 1.0),
            tilt: packed::TILT_ABSENT,
            time_ms: packed::TIME_ABSENT,
        }
    }

    /// The pen tilt, if the input device reported it.
    ///
    /// Each component is in the range [-1.0, 1.0]: 0.0 is perpendicular to the surface,
    /// +-1.0 is flat towards the positive/negative canvas axis. The resolution is 1e-4.
    pub fn tilt(&self) -> Option<Vector2> {
        packed::unpack_tilt(self.tilt).map(|[x, y]| Vector2::new(x, y))
    }

    /// Sets the pen tilt. Components are clamped to [-1.0, 1.0], non-finite values clear it.
    pub fn set_tilt(&mut self, tilt: Option<Vector2>) {
        self.tilt = tilt.map_or(packed::TILT_ABSENT, |t| packed::pack_tilt([t.x, t.y]));
    }

    /// With the pen tilt set.
    pub fn with_tilt(mut self, tilt: Option<Vector2>) -> Self {
        self.set_tilt(tilt);
        self
    }

    /// The direction the pen leans towards as an angle on the canvas in radians, if it is tilted.
    pub fn azimuth(&self) -> Option<f64> {
        self.tilt()
            .filter(|t| t.length_squared() > 0.0)
            .map(|t| t.y.atan2(t.x))
    }

    /// The time since the start of the stroke, if it was recorded. The resolution is one millisecond.
    pub fn time(&self) -> Option<std::time::Duration> {
        (self.time_ms != packed::TIME_ABSENT)
            .then(|| std::time::Duration::from_millis(u64::from(self.time_ms)))
    }

    /// Sets the time since the start of the stroke. Saturates after about 49 days.
    pub fn set_time(&mut self, time: Option<std::time::Duration>) {
        self.time_ms = time.map_or(packed::TIME_ABSENT, |t| {
            u32::try_from(t.as_millis()).unwrap_or(u32::MAX - 1)
        });
    }

    /// With the tilt and time of another element.
    pub fn with_sample_data_of(mut self, other: &Self) -> Self {
        self.tilt = other.tilt;
        self.time_ms = other.time_ms;
        self
    }

    /// The speed between two elements in canvas units per second, if both have a time and they differ.
    pub fn speed_to(&self, next: &Self) -> Option<f64> {
        let dt = next.time()?.checked_sub(self.time()?)?.as_secs_f64();
        (dt > 0.0).then(|| (next.pos - self.pos).length() / dt)
    }

    /// Sets the pressure, clamped to the range [0.0 - 1.0].
    pub fn set_pressure_clamped(&mut self, pressure: f64) {
        self.pressure = pressure.clamp(0.0, 1.0);
    }

    /// Indicates if a element is out of valid bounds and should be filtered out.
    ///
    /// Returns true if element pos is not inside the bounds.
    pub fn filter_by_bounds(&self, filter_bounds: Aabb) -> bool {
        !filter_bounds.contains_local_point(self.pos)
    }

    /// Transforms the element position by the given transform.
    pub fn transform_by(&mut self, transform: DAffine2) {
        self.pos = transform.transform_point2(self.pos);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn element_stays_compact() {
        assert_eq!(std::mem::size_of::<Element>(), 32);
    }

    #[test]
    fn tilt_and_time_are_absent_by_default() {
        let e = Element::new(Vector2::new(1.0, 2.0), 0.5);
        assert_eq!(e.tilt(), None);
        assert_eq!(e.azimuth(), None);
        assert_eq!(e.time(), None);
        // Nothing extra is written for elements without sample data.
        let json = serde_json::to_string(&e).unwrap();
        assert!(!json.contains("tilt") && !json.contains("\"t\""), "{json}");
    }

    #[test]
    fn tilt_and_time_round_trip_through_serde() {
        let mut e =
            Element::new(Vector2::new(1.0, 2.0), 0.5).with_tilt(Some(Vector2::new(0.25, -0.5)));
        e.set_time(Some(Duration::from_millis(1234)));
        let loaded: Element = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(loaded, e);
        assert_eq!(loaded.tilt(), Some(Vector2::new(0.25, -0.5)));
        assert_eq!(loaded.time(), Some(Duration::from_millis(1234)));
    }

    #[test]
    fn elements_from_older_files_load() {
        let e: Element = serde_json::from_str(r#"{"pos":[3.0,4.0],"pressure":0.7}"#).unwrap();
        assert_eq!(e, Element::new(Vector2::new(3.0, 4.0), 0.7));
    }

    #[test]
    fn tilt_is_clamped_and_rejects_non_finite() {
        let e = Element::default().with_tilt(Some(Vector2::new(3.0, -3.0)));
        assert_eq!(e.tilt(), Some(Vector2::new(1.0, -1.0)));
        let e = Element::default().with_tilt(Some(Vector2::new(f64::NAN, 0.0)));
        assert_eq!(e.tilt(), None);
    }

    #[test]
    fn tilt_rotates_with_the_element() {
        let mut e = Element::default().with_tilt(Some(Vector2::new(0.5, 0.0)));
        e.rotate(std::f64::consts::FRAC_PI_2, Vector2::ZERO);
        let tilt = e.tilt().unwrap();
        assert!((tilt - Vector2::new(0.0, 0.5)).length() < 1e-3, "{tilt:?}");
        assert!((e.azimuth().unwrap() - std::f64::consts::FRAC_PI_2).abs() < 1e-3);
    }

    #[test]
    fn speed_between_elements() {
        let mut a = Element::new(Vector2::ZERO, 0.5);
        let mut b = Element::new(Vector2::new(30.0, 40.0), 0.5);
        assert_eq!(a.speed_to(&b), None);
        a.set_time(Some(Duration::from_millis(100)));
        b.set_time(Some(Duration::from_millis(600)));
        assert!((a.speed_to(&b).unwrap() - 100.0).abs() < 1e-9);
        assert_eq!(b.speed_to(&a), None);
    }
}
