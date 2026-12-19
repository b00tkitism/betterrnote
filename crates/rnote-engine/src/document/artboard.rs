//! The artboard: a frame on the infinite canvas that a drawing is made for, and that it is exported in.

// Imports
use p2d::bounding_volume::Aabb;
use p2d::math::Vector2;
use serde::{Deserialize, Serialize};

/// A frame on the canvas, in document coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, rename = "artboard")]
pub struct Artboard {
    #[serde(rename = "x", with = "rnote_compose::serialize::f64_dp3")]
    pub x: f64,
    #[serde(rename = "y", with = "rnote_compose::serialize::f64_dp3")]
    pub y: f64,
    #[serde(rename = "width", with = "rnote_compose::serialize::f64_dp3")]
    pub width: f64,
    #[serde(rename = "height", with = "rnote_compose::serialize::f64_dp3")]
    pub height: f64,
}

impl Default for Artboard {
    fn default() -> Self {
        Self::centered(Vector2::new(0.0, 0.0), 1024.0, 768.0)
    }
}

impl Artboard {
    /// The smallest side of an artboard.
    pub const SIZE_MIN: f64 = 1.0;
    /// The largest side of an artboard.
    pub const SIZE_MAX: f64 = 100_000.0;

    /// An artboard of the size around a centre. The size is kept within the limits.
    pub fn centered(center: Vector2, width: f64, height: f64) -> Self {
        let width = Self::clamp_side(width);
        let height = Self::clamp_side(height);
        Self {
            x: center.x - width * 0.5,
            y: center.y - height * 0.5,
            width,
            height,
        }
    }

    fn clamp_side(side: f64) -> f64 {
        if side.is_finite() {
            side.clamp(Self::SIZE_MIN, Self::SIZE_MAX)
        } else {
            Self::SIZE_MIN
        }
    }

    pub fn center(&self) -> Vector2 {
        Vector2::new(self.x + self.width * 0.5, self.y + self.height * 0.5)
    }

    pub fn bounds(&self) -> Aabb {
        Aabb::new(
            Vector2::new(self.x, self.y),
            Vector2::new(self.x + self.width, self.y + self.height),
        )
    }

    /// The same artboard with another size, around the same centre.
    pub fn resized(&self, width: f64, height: f64) -> Self {
        Self::centered(self.center(), width, height)
    }

    /// Portrait becomes landscape and the other way round, around the same centre.
    pub fn flipped(&self) -> Self {
        self.resized(self.height, self.width)
    }

    /// Whether the artboard is wider than high.
    pub fn is_landscape(&self) -> bool {
        self.width > self.height
    }

    /// The preset with the size, in either orientation.
    pub fn matching_preset(&self) -> Option<&'static ArtboardPreset> {
        ARTBOARD_PRESETS.iter().find(|preset| {
            let close = |a: f64, b: f64| (a - b).abs() < 0.5;
            (close(preset.width, self.width) && close(preset.height, self.height))
                || (close(preset.width, self.height) && close(preset.height, self.width))
        })
    }

    /// The parts of the bounds that lie outside the artboard, as up to four rectangles.
    pub fn outside_parts(&self, bounds: Aabb) -> Vec<Aabb> {
        let inner = self.bounds();
        let mut parts = Vec::with_capacity(4);
        let mut push = |mins: Vector2, maxs: Vector2| {
            if maxs.x > mins.x && maxs.y > mins.y {
                parts.push(Aabb::new(mins, maxs));
            }
        };
        let (bmin, bmax) = (bounds.mins, bounds.maxs);
        let (imin, imax) = (inner.mins, inner.maxs);
        // Above and below over the whole width, left and right between them.
        push(bmin, Vector2::new(bmax.x, imin.y.min(bmax.y)));
        push(Vector2::new(bmin.x, imax.y.max(bmin.y)), bmax);
        let top = imin.y.max(bmin.y);
        let bottom = imax.y.min(bmax.y);
        push(
            Vector2::new(bmin.x, top),
            Vector2::new(imin.x.min(bmax.x), bottom),
        );
        push(
            Vector2::new(imax.x.max(bmin.x), top),
            Vector2::new(bmax.x, bottom),
        );
        parts
    }

    /// Whether the artboard has a sensible size and position.
    pub fn is_valid(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && (Self::SIZE_MIN..=Self::SIZE_MAX).contains(&self.width)
            && (Self::SIZE_MIN..=Self::SIZE_MAX).contains(&self.height)
    }
}

/// What an artboard preset is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArtboardPresetKind {
    /// Paper sizes, at 96 pixels per inch.
    Paper,
    /// Screen sizes, in pixels.
    Screen,
    /// Sizes of posts and banners, in pixels.
    Social,
}

/// A size an artboard can be set to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArtboardPreset {
    pub name: &'static str,
    pub kind: ArtboardPresetKind,
    /// The size in document units (pixels at 96 per inch).
    pub width: f64,
    pub height: f64,
}

const fn mm(mm: f64) -> f64 {
    mm / 25.4 * 96.0
}

const fn inch(inch: f64) -> f64 {
    inch * 96.0
}

const fn preset(
    name: &'static str,
    kind: ArtboardPresetKind,
    width: f64,
    height: f64,
) -> ArtboardPreset {
    ArtboardPreset {
        name,
        kind,
        width,
        height,
    }
}

/// The presets, the quick ones first.
pub const ARTBOARD_PRESETS: &[ArtboardPreset] = &[
    preset("1024×768", ArtboardPresetKind::Screen, 1024.0, 768.0),
    preset("A4", ArtboardPresetKind::Paper, mm(210.0), mm(297.0)),
    preset("1080p", ArtboardPresetKind::Screen, 1920.0, 1080.0),
    preset("A3", ArtboardPresetKind::Paper, mm(297.0), mm(420.0)),
    preset("A5", ArtboardPresetKind::Paper, mm(148.0), mm(210.0)),
    preset("A6", ArtboardPresetKind::Paper, mm(105.0), mm(148.0)),
    preset("B5", ArtboardPresetKind::Paper, mm(176.0), mm(250.0)),
    preset("Letter", ArtboardPresetKind::Paper, inch(8.5), inch(11.0)),
    preset("Legal", ArtboardPresetKind::Paper, inch(8.5), inch(14.0)),
    preset("Tabloid", ArtboardPresetKind::Paper, inch(11.0), inch(17.0)),
    preset("720p", ArtboardPresetKind::Screen, 1280.0, 720.0),
    preset("1440p", ArtboardPresetKind::Screen, 2560.0, 1440.0),
    preset("4K", ArtboardPresetKind::Screen, 3840.0, 2160.0),
    preset("Tablet 4:3", ArtboardPresetKind::Screen, 2048.0, 1536.0),
    preset("Phone 9:19.5", ArtboardPresetKind::Screen, 1170.0, 2532.0),
    preset("Square", ArtboardPresetKind::Social, 1080.0, 1080.0),
    preset("Portrait 4:5", ArtboardPresetKind::Social, 1080.0, 1350.0),
    preset("Story 9:16", ArtboardPresetKind::Social, 1080.0, 1920.0),
    preset("Banner 3:1", ArtboardPresetKind::Social, 1500.0, 500.0),
];

/// The number of presets shown as buttons, the others are in a list.
pub const ARTBOARD_QUICK_PRESETS: usize = 3;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_artboard_keeps_its_centre_when_resized_or_flipped() {
        let artboard = Artboard::centered(Vector2::new(100.0, 50.0), 400.0, 300.0);
        assert_eq!(artboard.bounds().mins, Vector2::new(-100.0, -100.0));
        let resized = artboard.resized(1000.0, 10.0);
        assert_eq!(resized.center(), artboard.center());
        assert_eq!((resized.width, resized.height), (1000.0, 10.0));
        let flipped = artboard.flipped();
        assert_eq!(flipped.center(), artboard.center());
        assert_eq!((flipped.width, flipped.height), (300.0, 400.0));
        assert!(artboard.is_landscape() && !flipped.is_landscape());
        // Limits.
        let tiny = artboard.resized(0.0, f64::NAN);
        assert_eq!(
            (tiny.width, tiny.height),
            (Artboard::SIZE_MIN, Artboard::SIZE_MIN)
        );
        assert!(tiny.is_valid());
        assert!(
            !Artboard {
                width: -3.0,
                ..artboard
            }
            .is_valid()
        );
    }

    #[test]
    fn presets_are_found_in_both_orientations() {
        let a4 = ARTBOARD_PRESETS.iter().find(|p| p.name == "A4").unwrap();
        // 210 × 297 mm at 96 per inch.
        assert!((a4.width - 793.7).abs() < 0.1 && (a4.height - 1122.5).abs() < 0.1);
        let artboard = Artboard::centered(Vector2::new(0.0, 0.0), a4.width, a4.height);
        assert_eq!(artboard.matching_preset().map(|p| p.name), Some("A4"));
        assert_eq!(
            artboard.flipped().matching_preset().map(|p| p.name),
            Some("A4")
        );
        assert_eq!(artboard.resized(333.0, 444.0).matching_preset(), None);
        // The quick ones are those of the reference: 1024×768, A4, 1080p.
        let quick: Vec<&str> = ARTBOARD_PRESETS[..ARTBOARD_QUICK_PRESETS]
            .iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(quick, ["1024×768", "A4", "1080p"]);
    }

    #[test]
    fn the_outside_parts_cover_the_rest_of_the_bounds() {
        let artboard = Artboard::centered(Vector2::new(0.0, 0.0), 100.0, 100.0);
        let bounds = Aabb::new(Vector2::new(-200.0, -150.0), Vector2::new(300.0, 250.0));
        let parts = artboard.outside_parts(bounds);
        assert_eq!(parts.len(), 4);
        let area: f64 = parts.iter().map(|p| p.volume()).sum();
        assert!((area - (bounds.volume() - artboard.bounds().volume())).abs() < 1e-6);
        // No overlap with the artboard.
        for part in &parts {
            let overlap = part.intersection(&artboard.bounds());
            assert!(overlap.is_none_or(|o| o.volume() < 1e-9));
        }
        // Bounds inside the artboard have no outside.
        let inside = Aabb::new(Vector2::new(-10.0, -10.0), Vector2::new(10.0, 10.0));
        assert!(artboard.outside_parts(inside).is_empty());
        // Bounds beside it are all outside.
        let beside = Aabb::new(Vector2::new(500.0, 0.0), Vector2::new(600.0, 50.0));
        let parts = artboard.outside_parts(beside);
        let area: f64 = parts.iter().map(|p| p.volume()).sum();
        assert!((area - beside.volume()).abs() < 1e-6);
    }
}
