//! Independent probes of the tray icon's allocation (test-T19): drawing into
//! a caller's buffer, through the C ABI or the Rust API, allocates nothing,
//! on success or refusal, and drawing alone allocates exactly the icon's
//! buffer once, so memory is bounded by the largest icon whatever is asked
//! for (datum 0.10). Here rather than in `tfii-tray-icon` because counting
//! needs a global allocator, which needs `unsafe`, and only this crate is on
//! the unsafe allowlist.
//!
//! This test binary counts the allocations made on the current thread, so
//! the harness's other threads do not disturb the count.
#![allow(unsafe_code)]

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use tfii_drawn_panel_ffi::{
    TFII_TRAY_ICON_STATE_ACTIVE, tfii_tray_icon_buffer_length, tfii_tray_icon_render,
    tfii_tray_icon_render_template_mask,
};
use tfii_tray_icon::{
    MAXIMUM_TRAY_ICON_PIXELS, MINIMUM_TRAY_ICON_PIXELS, ThemeColour, TrayIconColours, TrayIconSize,
    TrayIconState, render_template_mask, render_template_mask_into, render_tray_icon,
    render_tray_icon_into,
};

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
    static LARGEST_ALLOCATION: Cell<usize> = const { Cell::new(0) };
}

struct CountingAllocator;

// SAFETY: every call is passed straight to the system allocator with the
// same arguments; counting touches only a thread local `Cell` with a
// constant initialiser, which never allocates.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        // SAFETY: the caller's contract for `alloc` is passed on unchanged.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(layout.size());
        // SAFETY: as for `alloc`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: as for `alloc`.
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        record(new_size);
        // SAFETY: as for `alloc`.
        unsafe { System.realloc(pointer, layout, new_size) }
    }
}

fn record(size_bytes: usize) {
    let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
    let _ = LARGEST_ALLOCATION.try_with(|largest| largest.set(largest.get().max(size_bytes)));
}

/// Both bounds, every size up to 40 and every seventh beyond: allocation
/// does not depend on the size beyond its length, so a sample of sizes
/// keeps the debug build quick.
fn probed_sizes() -> impl Iterator<Item = u32> {
    (MINIMUM_TRAY_ICON_PIXELS..=40)
        .chain((41..MAXIMUM_TRAY_ICON_PIXELS).step_by(7))
        .chain([MAXIMUM_TRAY_ICON_PIXELS - 1, MAXIMUM_TRAY_ICON_PIXELS])
}

#[global_allocator]
static COUNTING_ALLOCATOR: CountingAllocator = CountingAllocator;

/// Counts allocations made by `action` on this thread, and the largest.
fn allocations_during(action: impl FnOnce()) -> (usize, usize) {
    ALLOCATIONS.with(|count| count.set(0));
    LARGEST_ALLOCATION.with(|largest| largest.set(0));
    action();
    (
        ALLOCATIONS.with(Cell::get),
        LARGEST_ALLOCATION.with(Cell::get),
    )
}

/// Any three distinct colours; allocation does not depend on them.
const GREYS: TrayIconColours = TrayIconColours {
    panel_fill: ThemeColour::new(0x20, 0x20, 0x20),
    outline_colour: ThemeColour::new(0x80, 0x80, 0x80),
    primary_text: ThemeColour::new(0xe0, 0xe0, 0xe0),
};

#[test]
fn drawing_into_a_buffer_allocates_nothing_on_success_or_refusal() {
    let largest = TrayIconSize::new(MAXIMUM_TRAY_ICON_PIXELS).expect("in range");
    let mut destination = vec![0_u8; largest.buffer_length()];
    for size_pixels in probed_sizes() {
        let size = TrayIconSize::new(size_pixels).expect("in range");
        let exact = size.buffer_length();
        for state in [TrayIconState::Active, TrayIconState::Muted] {
            let (count, _) = allocations_during(|| {
                render_tray_icon_into(size, &GREYS, state, &mut destination[..exact])
                    .expect("exact length");
                render_template_mask_into(size, state, &mut destination[..exact])
                    .expect("exact length");
                // A refusal must not allocate either, for example to build
                // an error message.
                let _ = render_tray_icon_into(size, &GREYS, state, &mut destination[..exact - 1]);
                let _ = render_template_mask_into(size, state, &mut destination[..exact - 1]);
            });
            assert_eq!(count, 0, "{size_pixels} {state:?}: {count} allocations");
        }
    }
    let (count, _) = allocations_during(|| {
        for refused_pixels in [0, 7, 257, u32::MAX] {
            let _ = TrayIconSize::new(refused_pixels);
        }
        let _ = ThemeColour::from_packed_rgb(u32::MAX);
    });
    assert_eq!(count, 0, "a refused size or colour allocates");
}

#[test]
fn drawing_alone_allocates_the_icon_once_and_no_more() {
    for size_pixels in probed_sizes() {
        let size = TrayIconSize::new(size_pixels).expect("in range");
        for state in [TrayIconState::Active, TrayIconState::Muted] {
            let (count, largest) = allocations_during(|| {
                drop(render_tray_icon(size, &GREYS, state));
            });
            assert_eq!(
                (count, largest),
                (1, size.buffer_length()),
                "{size_pixels} {state:?}"
            );
            let (count, largest) = allocations_during(|| {
                drop(render_template_mask(size, state));
            });
            assert_eq!(
                (count, largest),
                (1, size.buffer_length()),
                "{size_pixels} {state:?} mask"
            );
        }
    }
}

#[test]
fn the_c_abi_allocates_nothing_on_success_or_on_any_refusal() {
    let mut destination = vec![0_u8; tfii_tray_icon_buffer_length(MAXIMUM_TRAY_ICON_PIXELS)];
    for size_pixels in [0, 7, 8, 16, 255, 256, 257, u32::MAX] {
        for state in [TFII_TRAY_ICON_STATE_ACTIVE, 1, 2] {
            for length in [0, 1, 1024, destination.len()] {
                let (count, _) = allocations_during(|| {
                    let length = length.min(destination.len());
                    // SAFETY: the pointer and length lie within `destination`.
                    unsafe {
                        tfii_tray_icon_render(
                            size_pixels,
                            0x0012_131c,
                            0x00f5_9ef3,
                            0x00f8_94f8,
                            state,
                            destination.as_mut_ptr(),
                            length,
                        );
                        tfii_tray_icon_render_template_mask(
                            size_pixels,
                            state,
                            destination.as_mut_ptr(),
                            length,
                        );
                    }
                    let _ = tfii_tray_icon_buffer_length(size_pixels);
                });
                assert_eq!(count, 0, "{size_pixels} {state} {length}");
            }
        }
    }
    for size_pixels in probed_sizes() {
        let length = tfii_tray_icon_buffer_length(size_pixels);
        let (count, _) = allocations_during(|| {
            // SAFETY: the pointer and length lie within `destination`.
            let status = unsafe {
                tfii_tray_icon_render(
                    size_pixels,
                    0x0012_131c,
                    0x00f5_9ef3,
                    0x00f8_94f8,
                    TFII_TRAY_ICON_STATE_ACTIVE,
                    destination.as_mut_ptr(),
                    length,
                )
            };
            assert_eq!(status, 0);
        });
        assert_eq!(count, 0, "{size_pixels}");
    }
}
