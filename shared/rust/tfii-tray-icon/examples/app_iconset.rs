//! Writes the app icon's iconset folder for macOS's `iconutil`: the
//! interrobang in a theme's colours, active, at every size in
//! [`APP_ICONSET`]. The release build runs it with the Thyme theme
//! (`packaging/macos/make-app-icon.sh`), so the app icon looks as Thyme's
//! and Punchline's do.
//!
//!     app_iconset THEME_FILE ICONSET_FOLDER
//!
//! The folder must not exist yet; it is created with the images in it.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tfii_tray_icon::{
    APP_ICONSET, ThemeColour, TrayIconColours, TrayIconSize, TrayIconState, encode_png,
    render_tray_icon,
};

fn main() -> ExitCode {
    let arguments: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [theme_file, iconset_folder] = arguments.as_slice() else {
        eprintln!("usage: app_iconset THEME_FILE ICONSET_FOLDER");
        return ExitCode::from(2);
    };
    match write_iconset(theme_file, iconset_folder) {
        Ok(()) => ExitCode::SUCCESS,
        Err(failure) => {
            eprintln!("app_iconset: {failure}");
            ExitCode::FAILURE
        }
    }
}

/// Also called by the tray icon's tests, which compare what it writes with
/// the renderer and the golden images.
pub(crate) fn write_iconset(theme_file: &Path, iconset_folder: &Path) -> Result<(), String> {
    let colours = theme_colours(theme_file)?;
    std::fs::create_dir(iconset_folder)
        .map_err(|failure| format!("creating {}: {failure}", iconset_folder.display()))?;
    for entry in APP_ICONSET {
        let size = TrayIconSize::new(entry.pixels)
            .map_err(|failure| format!("{}: {failure:?}", entry.file_name))?;
        let image = render_tray_icon(size, &colours, TrayIconState::Active);
        let image_path = iconset_folder.join(entry.file_name);
        std::fs::write(&image_path, encode_png(&image))
            .map_err(|failure| format!("writing {}: {failure}", image_path.display()))?;
    }
    Ok(())
}

/// The three colours the icon is drawn from, read from a theme file's
/// tokens as `#rrggbb`.
fn theme_colours(theme_file: &Path) -> Result<TrayIconColours, String> {
    let theme_text = std::fs::read_to_string(theme_file)
        .map_err(|failure| format!("reading {}: {failure}", theme_file.display()))?;
    let theme: serde_json::Value = serde_json::from_str(&theme_text)
        .map_err(|failure| format!("parsing {}: {failure}", theme_file.display()))?;
    let colour_of = |token_name: &str| -> Result<ThemeColour, String> {
        let written = theme["tokens"][token_name]
            .as_str()
            .ok_or_else(|| format!("{} has no colour {token_name}", theme_file.display()))?;
        written
            .strip_prefix('#')
            .filter(|digits| digits.len() == 6)
            .and_then(|digits| u32::from_str_radix(digits, 16).ok())
            .and_then(|packed| ThemeColour::from_packed_rgb(packed).ok())
            .ok_or_else(|| format!("{token_name} is {written}, not #rrggbb"))
    };
    Ok(TrayIconColours {
        panel_fill: colour_of("panel_fill")?,
        outline_colour: colour_of("outline_colour")?,
        primary_text: colour_of("primary_text")?,
    })
}
