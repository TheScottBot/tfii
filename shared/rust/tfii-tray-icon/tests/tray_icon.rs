//! The tray icon's behaviour (specification section 13, Tray icon), in one
//! test binary so every module shares one support module (datum 0.7).

#[path = "tray_icon/app_icon.rs"]
mod app_icon;
// The example that writes the app icon's iconset, so its output is tested.
#[path = "../examples/app_iconset.rs"]
#[expect(dead_code, reason = "the example's own main is not called here")]
mod app_iconset_example;
#[path = "tray_icon/app_iconset_output.rs"]
mod app_iconset_output;
#[path = "tray_icon/golden_images.rs"]
mod golden_images;
#[path = "tray_icon/muted_contrast.rs"]
mod muted_contrast;
#[path = "tray_icon/pixel_snapping.rs"]
mod pixel_snapping;
#[path = "tray_icon/properties.rs"]
mod properties;
#[path = "tray_icon/size_bounds.rs"]
mod size_bounds;
#[path = "tray_icon/support.rs"]
mod support;
