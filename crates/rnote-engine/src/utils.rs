// Imports
use crate::fileformats::xoppformat;
use anyhow::Context;
use geo::line_string;
use hayro::hayro_syntax;
use p2d::bounding_volume::Aabb;
#[cfg(feature = "ui")]
use p2d::glamx::DAffine2;
use p2d::math::Vector2;
use rnote_compose::Color;
use std::{io::Write, ops::Range};

pub const fn crate_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn color_from_xopp(xopp_color: xoppformat::XoppColor) -> Color {
    Color {
        r: f64::from(xopp_color.red) / 255.0,
        g: f64::from(xopp_color.green) / 255.0,
        b: f64::from(xopp_color.blue) / 255.0,
        a: f64::from(xopp_color.alpha) / 255.0,
    }
}

pub fn xoppcolor_from_color(color: Color) -> xoppformat::XoppColor {
    xoppformat::XoppColor {
        red: (color.r * 255.0).floor() as u8,
        green: (color.g * 255.0).floor() as u8,
        blue: (color.b * 255.0).floor() as u8,
        alpha: (color.a * 255.0).floor() as u8,
    }
}

pub fn chrono_dt_from_hayro(
    raw: hayro_syntax::object::DateTime,
) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    let date = chrono::NaiveDate::from_ymd_opt(raw.year as i32, raw.month as u32, raw.day as u32)?;
    let time =
        chrono::NaiveTime::from_hms_opt(raw.hour as u32, raw.minute as u32, raw.second as u32)?;
    let offset = if raw.utc_offset_hour < 0 {
        chrono::FixedOffset::west_opt(
            -raw.utc_offset_hour as i32 * 60 * 60 + raw.utc_offset_minute as i32 * 60,
        )?
    } else {
        chrono::FixedOffset::east_opt(
            raw.utc_offset_hour as i32 * 60 * 60 + raw.utc_offset_minute as i32 * 60,
        )?
    };
    Some(chrono::DateTime::from_naive_utc_and_offset(
        chrono::NaiveDateTime::new(date, time),
        offset,
    ))
}

pub fn now_formatted_string() -> String {
    chrono::Local::now().format("%Y-%m-%d_%H:%M:%S").to_string()
}

pub fn doc_pages_files_names(file_stem_name: String, i: usize) -> String {
    file_stem_name + &format!(" - Page {i:02}")
}

pub fn convert_value_dpi(value: f64, current_dpi: f64, target_dpi: f64) -> f64 {
    (value / current_dpi) * target_dpi
}

pub fn convert_coord_dpi(coord: Vector2, current_dpi: f64, target_dpi: f64) -> Vector2 {
    (coord / current_dpi) * target_dpi
}

#[cfg(feature = "ui")]
pub fn affine_to_gsk(affine: &DAffine2) -> gtk4::gsk::Transform {
    let array = affine.to_cols_array_2d();
    gtk4::gsk::Transform::new().matrix(&gtk4::graphene::Matrix::from_2d(
        array[0][0],
        array[0][1],
        array[1][0],
        array[1][1],
        array[2][0],
        array[2][1],
    ))
}

/// Convert an [Aabb] to [`geo::Polygon<f64>`]
pub fn p2d_aabb_to_geo_polygon(aabb: Aabb) -> geo::Polygon<f64> {
    let line_string = line_string![
        (x: aabb.mins[0], y: aabb.mins[1]),
        (x: aabb.maxs[0], y: aabb.mins[1]),
        (x: aabb.maxs[0], y: aabb.maxs[1]),
        (x: aabb.mins[0], y: aabb.maxs[1]),
        (x: aabb.mins[0], y: aabb.mins[1]),
    ];
    geo::Polygon::new(line_string, vec![])
}

pub fn positive_range<I>(first: I, second: I) -> Range<I>
where
    I: PartialOrd,
{
    if first < second {
        first..second
    } else {
        second..first
    }
}

/// (De)Serialize a [glib::Bytes] with base64 encoding
pub mod glib_bytes_base64 {
    use serde::{Deserializer, Serializer};

    /// Serialize a [`Vec<u8>`] as base64 encoded
    pub fn serialize<S: Serializer>(v: &glib::Bytes, s: S) -> Result<S::Ok, S::Error> {
        rnote_compose::serialize::sliceu8_base64::serialize(v, s)
    }

    /// Deserialize base64 encoded [glib::Bytes]
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<glib::Bytes, D::Error> {
        rnote_compose::serialize::sliceu8_base64::deserialize(d).map(glib::Bytes::from_owned)
    }
}

/// Attempts to atomically save data to a file.
/// Not asynchronous, wrap with `blocking::unblock()` or equivalent to avoid blocking.
pub fn atomic_save_to_file<Q, B>(filepath: Q, bytes: B) -> anyhow::Result<()>
where
    Q: AsRef<std::path::Path>,
    B: AsRef<[u8]>,
{
    let filepath = filepath.as_ref();
    let bytes = bytes.as_ref();

    let parent_directory = filepath
        .parent()
        .ok_or_else(|| anyhow::anyhow!("The filepath does not have a parent directory"))?;

    // We first create the named temporary file, specifically in the parent
    // directory of the target filepath, as `.persist()` will not work
    // if the temporary file is in a different filesystem than the target.
    let mut temp_file = tempfile::NamedTempFile::new_in(parent_directory).context(format!(
        "Failed to create a temporary file at '{}'",
        parent_directory.display()
    ))?;

    // We then write all of our bytes to the temporary file before syncing its contents.
    temp_file.write_all(bytes).context(format!(
        "Failed to write to temporary file '{}'",
        parent_directory.display()
    ))?;
    temp_file.as_file().sync_all().context(format!(
        "Failed to sync the contents and metadata of temporary file '{temp_file:?}'",
    ))?;

    // Finally, we persist the temporary file to the target filepath, if a file
    // preexists at this location, it will be atomically replaced by our new file.
    let _ = temp_file.persist(filepath).context(format!(
        "Failed to persist temporary file to '{}'",
        filepath.display()
    ))?;

    #[cfg(unix)]
    {
        // On UNIX systems, we also sync the parent directory after the persist operation.
        // Not required for Windows systems, not possible either (you can't open directories as files in the first place).
        // Note that this might not even be enough, file management on UNIX seems to be a bit of a nightmare.
        std::fs::File::open(parent_directory)
            .context(format!(
                "Failed to open parent directory '{}'",
                parent_directory.display()
            ))?
            .sync_all()
            .context(format!(
                "Failed to sync the contents and metadata of parent directory '{}'",
                parent_directory.display()
            ))?;
    }

    Ok(())
}

/// Writes a file so that it is never left half written: the bytes go to a temporary file next to it,
/// which then replaces the file in one step. When anything fails (or the program is killed in between),
/// the file that was there before is untouched.
pub fn write_file_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    let file_name = path.file_name().ok_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, "path has no file name")
    })?;
    let mut tmp_name = std::ffi::OsString::from(".");
    tmp_name.push(file_name);
    tmp_name.push(format!(".{}.tmp", std::process::id()));
    let tmp_path = path.with_file_name(tmp_name);

    let write = || -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(bytes)?;
        // The content must be on disk before it takes the place of the old file.
        file.sync_all()?;
        drop(file);
        std::fs::rename(&tmp_path, path)
    };
    let result = write();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    result
}

#[cfg(test)]
mod atomic_write_tests {
    use super::write_file_atomic;

    fn test_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("rnote-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn writes_new_files_and_replaces_existing_ones() {
        let dir = test_dir("atomic-write");
        let path = dir.join("doc.rnote");
        write_file_atomic(&path, b"first").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        write_file_atomic(&path, b"second, longer").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second, longer");
        // Shorter content does not leave a rest of the old one.
        write_file_atomic(&path, b"3").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"3");
        // No temporary file is left behind.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_write_leaves_the_old_file_untouched() {
        let dir = test_dir("atomic-write-fail");
        let path = dir.join("doc.rnote");
        write_file_atomic(&path, b"precious").unwrap();
        // A directory is in the way of the temporary file, so writing fails.
        let tmp = dir.join(format!(".doc.rnote.{}.tmp", std::process::id()));
        std::fs::create_dir(&tmp).unwrap();
        assert!(write_file_atomic(&path, b"new").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"precious");
        // Writing into a directory that does not exist fails without creating anything.
        assert!(write_file_atomic(&dir.join("missing").join("doc.rnote"), b"x").is_err());
        assert!(write_file_atomic(std::path::Path::new(""), b"x").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
