//! What the example `app_iconset` writes, the images `make-app-icon.sh`
//! packs into the app icon: the Thyme theme's icon, active, at each
//! iconset size, matching the renderer exactly and the golden images.

use std::path::PathBuf;

use tfii_tray_icon::{APP_ICONSET, TrayIconSize, TrayIconState, render_tray_icon};

use crate::app_iconset_example::write_iconset;
use crate::support::{GOLDEN_TOLERANCE_PER_CHANNEL, decode_png, straight_rgba, thyme_colours};

fn crate_directory() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn decoded(path: &PathBuf) -> (u32, Vec<u8>) {
    let contents = std::fs::read(path)
        .unwrap_or_else(|read_error| panic!("reading {}: {read_error}", path.display()));
    decode_png(&contents).unwrap_or_else(|failure| panic!("{}: {failure}", path.display()))
}

#[test]
fn the_written_iconset_is_thymes_active_icon_and_matches_the_golden_images() {
    let iconset_folder =
        std::env::temp_dir().join(format!("tfii-app-iconset-test-{}", std::process::id()));
    if iconset_folder.exists() {
        std::fs::remove_dir_all(&iconset_folder).expect("removing an earlier run's folder");
    }
    let theme_file = crate_directory().join("../../theme/thyme.json");
    let written = write_iconset(&theme_file, &iconset_folder);
    let images: Vec<(String, (u32, Vec<u8>))> = APP_ICONSET
        .iter()
        .map(|entry| {
            let path = iconset_folder.join(entry.file_name);
            (entry.file_name.to_owned(), decoded(&path))
        })
        .collect();
    std::fs::remove_dir_all(&iconset_folder).expect("removing the written iconset");
    written.expect("writing the iconset");

    for (entry, (file_name, (size_pixels, pixels))) in APP_ICONSET.iter().zip(&images) {
        assert_eq!(*size_pixels, entry.pixels, "{file_name}");
        let size = TrayIconSize::new(entry.pixels).expect("an iconset size is in range");
        let expected = render_tray_icon(size, &thyme_colours(), TrayIconState::Active);
        assert!(
            *pixels == straight_rgba(&expected),
            "{file_name} is not Thyme's active icon"
        );
    }
    // The golden images were reviewed by eye; the iconset's 16 and 32 pixel
    // images must match them as the renderer's do.
    for (golden_pixels, file_name) in [(16, "icon_16x16.png"), (32, "icon_32x32.png")] {
        let golden_path = crate_directory()
            .join("testdata/golden")
            .join(format!("thyme_active_{golden_pixels}.png"));
        let (golden_size, golden) = decoded(&golden_path);
        let (_, (written_size, written_pixels)) = images
            .iter()
            .find(|(name, _)| name == file_name)
            .expect("the iconset holds it");
        assert_eq!(*written_size, golden_size, "{file_name}");
        let differing = written_pixels
            .iter()
            .zip(&golden)
            .filter(|(written_value, golden_value)| {
                written_value.abs_diff(**golden_value) > GOLDEN_TOLERANCE_PER_CHANNEL
            })
            .count();
        assert_eq!(
            differing, 0,
            "{file_name} differs from thyme_active_{golden_pixels}"
        );
    }
}
