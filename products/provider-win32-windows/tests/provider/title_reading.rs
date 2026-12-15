//! The title re-read (section 9; datum 0.10): a title that grows between
//! its length and its text is read again, never published cut short, and
//! one past the read bound is read only to the bound, so the rule refuses
//! it.

use std::cell::RefCell;

use tfii_protocol::generated::Title;
use tfii_provider_win32_windows::title_reading::{
    TITLE_READ_ATTEMPTS, TITLE_READ_UNITS, read_title,
};

/// A caption as Windows keeps it: each length read sees the current title,
/// and the title then becomes the next of `versions`, if any, before its
/// text is read, as a page loading retitles its window.
struct Caption {
    versions: Vec<String>,
    current: usize,
    length_reads: usize,
    buffer_sizes: Vec<usize>,
}

impl Caption {
    fn changing(versions: &[&str]) -> RefCell<Self> {
        RefCell::new(Self {
            versions: versions
                .iter()
                .map(|version| (*version).to_owned())
                .collect(),
            current: 0,
            length_reads: 0,
            buffer_sizes: Vec::new(),
        })
    }
}

fn read(caption: &RefCell<Caption>) -> Option<String> {
    read_title(
        || {
            let mut state = caption.borrow_mut();
            state.length_reads += 1;
            let length = state.versions[state.current].encode_utf16().count();
            if state.current + 1 < state.versions.len() {
                state.current += 1;
            }
            length
        },
        |units| {
            let mut state = caption.borrow_mut();
            state.buffer_sizes.push(units.len());
            let text: Vec<u16> = state.versions[state.current].encode_utf16().collect();
            // As `GetWindowTextW`: at most the buffer less its null.
            let copied = text.len().min(units.len() - 1);
            units[..copied].copy_from_slice(&text[..copied]);
            units[copied] = 0;
            copied
        },
    )
}

#[test]
fn a_steady_title_is_read_once() {
    let caption = Caption::changing(&["Garden plan"]);
    assert_eq!(read(&caption).as_deref(), Some("Garden plan"));
    assert_eq!(caption.borrow().length_reads, 1);
}

#[test]
fn a_title_that_grew_while_it_was_read_is_read_again_whole() {
    let caption = Caption::changing(&["Garden", "Garden plan", "Garden plan"]);
    assert_eq!(read(&caption).as_deref(), Some("Garden plan"));
    assert_eq!(caption.borrow().length_reads, 2);
}

#[test]
fn a_title_that_grew_by_exactly_one_unit_is_never_taken_cut_short() {
    let caption = Caption::changing(&["Garden pla", "Garden plan", "Garden plan"]);
    assert_eq!(read(&caption).as_deref(), Some("Garden plan"));
}

#[test]
fn a_title_that_keeps_growing_is_not_read_this_time() {
    let caption = Caption::changing(&["G", "Ga", "Gar", "Gard", "Garde", "Garden"]);
    assert_eq!(read(&caption), None);
    assert_eq!(caption.borrow().length_reads, TITLE_READ_ATTEMPTS);
}

#[test]
fn a_title_that_shrank_while_it_was_read_is_taken_as_it_now_is() {
    let caption = Caption::changing(&["Garden plan", "Garden"]);
    assert_eq!(read(&caption).as_deref(), Some("Garden"));
}

#[test]
fn no_title_is_none() {
    let caption = Caption::changing(&[""]);
    assert_eq!(read(&caption), None);
}

#[test]
fn a_title_past_the_read_bound_is_read_to_the_bound_alone_and_refused_by_the_schema() {
    let long = "x".repeat(TITLE_READ_UNITS + 900);
    let caption = Caption::changing(&[&long]);
    let title = read(&caption).expect("read to the bound");
    assert_eq!(title.encode_utf16().count(), TITLE_READ_UNITS);
    assert_eq!(caption.borrow().buffer_sizes, [TITLE_READ_UNITS + 1]);
    assert!(Title::try_from(title).is_err(), "past the schema's bound");
}
