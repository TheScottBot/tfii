//! Every input is checked against its bound before it is used, and refused
//! rather than cut short (datum 0.10), naming what broke the bound and never
//! a value from it. A refused frame writes nothing.

use tfii_drawn_panel::{
    DrawnPanelError, FontSource, MAXIMUM_DETAIL_BYTES, MAXIMUM_FALLBACK_FONTS,
    MAXIMUM_MARKED_TEXT_BYTES, MAXIMUM_NOTICE_BYTES, MAXIMUM_NOTICES, MAXIMUM_PLACEHOLDER_BYTES,
    MAXIMUM_QUERY_BYTES, MAXIMUM_RESULT_COUNT_BYTES, MAXIMUM_ROWS, MAXIMUM_TITLE_BYTES,
    PanelColour, PanelFonts, PanelFrame, PanelRenderer, PanelRow, RowIcon, TextField,
};

use crate::altered_fonts::{with_units_per_em, without_table};
use crate::support::{icon_side, jetbrains_mono, thyme_theme, vendored_fonts};

/// A frame of plain values, for each test to change one of.
fn plain_frame<'text>(
    rows: &'text [PanelRow<'text>],
    notices: &'text [&'text str],
) -> PanelFrame<'text> {
    PanelFrame {
        query: "query",
        marked_text: "",
        query_after_marked: "",
        placeholder: "Search windows and tabs",
        result_count: "1 result",
        rows,
        selected_row: None,
        scroll_anchor_row: 0,
        notices,
        scale: 1.0,
    }
}

fn plain_row(title: &str) -> PanelRow<'_> {
    PanelRow {
        title,
        detail: "Window, Preview",
        neighbours: "",
        unavailable: false,
        icon: None,
    }
}

/// Draws into a buffer of the frame's size filled with a sentinel, and
/// checks that a refusal left every byte as it was.
fn refusal_of(frame: &PanelFrame, fonts: &PanelFonts) -> DrawnPanelError {
    let theme = thyme_theme();
    let size = PanelRenderer::frame_size(&theme, &vendored_fonts(), 1.0)
        .expect("Thyme at 100% has a size");
    let mut destination = vec![0xab; size.buffer_length()];
    let refusal = PanelRenderer::new()
        .render_into(&theme, fonts, frame, &mut destination)
        .expect_err("the frame should be refused");
    assert!(
        destination.iter().all(|byte| *byte == 0xab),
        "a refused frame wrote to the destination"
    );
    refusal
}

fn text_of(bytes: usize) -> String {
    "a".repeat(bytes)
}

#[test]
fn each_text_one_byte_past_its_bound_is_refused_naming_it_and_at_its_bound_draws() {
    let at_query = text_of(MAXIMUM_QUERY_BYTES);
    let past_query = text_of(MAXIMUM_QUERY_BYTES + 1);
    let at_marked = text_of(MAXIMUM_MARKED_TEXT_BYTES);
    let past_marked = text_of(MAXIMUM_MARKED_TEXT_BYTES + 1);
    let at_placeholder = text_of(MAXIMUM_PLACEHOLDER_BYTES);
    let past_placeholder = text_of(MAXIMUM_PLACEHOLDER_BYTES + 1);
    let at_count = text_of(MAXIMUM_RESULT_COUNT_BYTES);
    let past_count = text_of(MAXIMUM_RESULT_COUNT_BYTES + 1);
    let fonts = vendored_fonts();
    let theme = thyme_theme();

    let cases: [(PanelFrame, PanelFrame, TextField, usize); 4] = [
        (
            PanelFrame {
                query: &at_query,
                ..plain_frame(&[], &[])
            },
            PanelFrame {
                query: &past_query,
                ..plain_frame(&[], &[])
            },
            TextField::Query,
            MAXIMUM_QUERY_BYTES,
        ),
        (
            PanelFrame {
                marked_text: &at_marked,
                ..plain_frame(&[], &[])
            },
            PanelFrame {
                marked_text: &past_marked,
                ..plain_frame(&[], &[])
            },
            TextField::MarkedText,
            MAXIMUM_MARKED_TEXT_BYTES,
        ),
        (
            PanelFrame {
                query: "",
                placeholder: &at_placeholder,
                ..plain_frame(&[], &[])
            },
            PanelFrame {
                placeholder: &past_placeholder,
                ..plain_frame(&[], &[])
            },
            TextField::Placeholder,
            MAXIMUM_PLACEHOLDER_BYTES,
        ),
        (
            PanelFrame {
                result_count: &at_count,
                ..plain_frame(&[], &[])
            },
            PanelFrame {
                result_count: &past_count,
                ..plain_frame(&[], &[])
            },
            TextField::ResultCount,
            MAXIMUM_RESULT_COUNT_BYTES,
        ),
    ];
    for (at_bound, past_bound, field, maximum_bytes) in cases {
        PanelRenderer::new()
            .render(&theme, &fonts, &at_bound)
            .unwrap_or_else(|refusal| panic!("{field} at its bound was refused: {refusal}"));
        assert_eq!(
            refusal_of(&past_bound, &fonts),
            DrawnPanelError::TextTooLong {
                field,
                maximum_bytes
            }
        );
    }
}

/// The typed text after the marked text is part of the query, so the two
/// share the query's bound: at it the frame draws, one byte past it is
/// refused naming the text after the marked text.
#[test]
fn the_query_and_the_text_after_the_marked_text_share_the_query_bound() {
    let fonts = vendored_fonts();
    let query = "query";
    let left_for_after = MAXIMUM_QUERY_BYTES - query.len();
    let at_bound = text_of(left_for_after);
    let past_bound = text_of(left_for_after + 1);
    let marked = |after| PanelFrame {
        query,
        marked_text: "word",
        query_after_marked: after,
        ..plain_frame(&[], &[])
    };
    PanelRenderer::new()
        .render(&thyme_theme(), &fonts, &marked(&at_bound))
        .expect("the query and the text after the marked text at the bound draw");
    assert_eq!(
        refusal_of(&marked(&past_bound), &fonts),
        DrawnPanelError::TextTooLong {
            field: TextField::QueryAfterMarked,
            maximum_bytes: left_for_after,
        }
    );
}

#[test]
fn a_title_detail_neighbours_or_notice_past_its_bound_is_refused_naming_its_row_or_index() {
    let fonts = vendored_fonts();
    let past_title = text_of(MAXIMUM_TITLE_BYTES + 1);
    let past_detail = text_of(MAXIMUM_DETAIL_BYTES + 1);
    let past_notice = text_of(MAXIMUM_NOTICE_BYTES + 1);
    let rows = [plain_row("fine"), plain_row(&past_title)];
    assert_eq!(
        refusal_of(&plain_frame(&rows, &[]), &fonts),
        DrawnPanelError::TextTooLong {
            field: TextField::Title { row: 1 },
            maximum_bytes: MAXIMUM_TITLE_BYTES
        }
    );
    let rows = [PanelRow {
        detail: &past_detail,
        ..plain_row("fine")
    }];
    assert_eq!(
        refusal_of(&plain_frame(&rows, &[]), &fonts),
        DrawnPanelError::TextTooLong {
            field: TextField::Detail { row: 0 },
            maximum_bytes: MAXIMUM_DETAIL_BYTES
        }
    );
    let rows = [
        plain_row("fine"),
        PanelRow {
            neighbours: &past_detail,
            ..plain_row("fine")
        },
    ];
    assert_eq!(
        refusal_of(&plain_frame(&rows, &[]), &fonts),
        DrawnPanelError::TextTooLong {
            field: TextField::Neighbours { row: 1 },
            maximum_bytes: MAXIMUM_DETAIL_BYTES
        }
    );
    let at_bound = text_of(MAXIMUM_DETAIL_BYTES);
    let rows = [PanelRow {
        neighbours: &at_bound,
        ..plain_row("fine")
    }];
    PanelRenderer::new()
        .render(&thyme_theme(), &fonts, &plain_frame(&rows, &[]))
        .expect("a neighbours' line at its bound draws");
    let notices = ["fine", "fine", past_notice.as_str()];
    assert_eq!(
        refusal_of(&plain_frame(&[], &notices), &fonts),
        DrawnPanelError::TextTooLong {
            field: TextField::Notice { index: 2 },
            maximum_bytes: MAXIMUM_NOTICE_BYTES
        }
    );
}

#[test]
fn more_rows_notices_or_fallback_fonts_than_the_bounds_are_refused() {
    let fonts = vendored_fonts();
    let rows = vec![plain_row("row"); MAXIMUM_ROWS + 1];
    assert_eq!(
        refusal_of(&plain_frame(&rows, &[]), &fonts),
        DrawnPanelError::TooManyRows {
            maximum: MAXIMUM_ROWS
        }
    );
    let notices = vec!["notice"; MAXIMUM_NOTICES + 1];
    assert_eq!(
        refusal_of(&plain_frame(&[], &notices), &fonts),
        DrawnPanelError::TooManyNotices {
            maximum: MAXIMUM_NOTICES
        }
    );
    let fallbacks = vec![vendored_fonts().primary; MAXIMUM_FALLBACK_FONTS + 1];
    let too_many_fonts = PanelFonts {
        primary: vendored_fonts().primary,
        fallbacks: &fallbacks,
    };
    assert_eq!(
        refusal_of(&plain_frame(&[], &[]), &too_many_fonts),
        DrawnPanelError::TooManyFallbackFonts {
            maximum: MAXIMUM_FALLBACK_FONTS
        }
    );
}

#[test]
fn a_selection_that_is_not_one_of_the_rows_is_refused() {
    let rows = [plain_row("one"), plain_row("two")];
    let frame = PanelFrame {
        selected_row: Some(2),
        ..plain_frame(&rows, &[])
    };
    assert_eq!(
        refusal_of(&frame, &vendored_fonts()),
        DrawnPanelError::SelectedRowOutOfRange
    );
}

#[test]
fn an_icon_not_exactly_the_icon_size_at_the_scale_is_refused_naming_the_size() {
    let theme = thyme_theme();
    let side_pixels = icon_side(&theme, 1.0);
    let side = usize::try_from(side_pixels).expect("icons are small");
    let right_pixels = vec![0; side * side * 4];
    let short_pixels = vec![0; side * side * 4 - 1];
    let larger_pixels = vec![0; (side + 1) * (side + 1) * 4];
    let wrong_icons = [
        RowIcon {
            side_pixels,
            premultiplied_bgra: &short_pixels,
        },
        RowIcon {
            side_pixels: side_pixels + 1,
            premultiplied_bgra: &larger_pixels,
        },
    ];
    for wrong_icon in wrong_icons {
        let rows = [
            PanelRow {
                icon: Some(RowIcon {
                    side_pixels,
                    premultiplied_bgra: &right_pixels,
                }),
                ..plain_row("right")
            },
            PanelRow {
                icon: Some(wrong_icon),
                ..plain_row("wrong")
            },
        ];
        assert_eq!(
            refusal_of(&plain_frame(&rows, &[]), &vendored_fonts()),
            DrawnPanelError::IconSizeMismatch {
                row: 1,
                expected_side_pixels: side_pixels
            }
        );
    }
}

#[test]
fn a_scale_outside_100_to_300_percent_or_not_a_number_is_refused() {
    for scale in [0.0, 0.999, 3.001, f64::NAN, f64::INFINITY, -1.0] {
        let frame = PanelFrame {
            scale,
            ..plain_frame(&[], &[])
        };
        assert_eq!(
            refusal_of(&frame, &vendored_fonts()),
            DrawnPanelError::ScaleOutOfRange,
            "scale {scale}"
        );
        assert_eq!(
            PanelRenderer::frame_size(&thyme_theme(), &vendored_fonts(), scale),
            Err(DrawnPanelError::ScaleOutOfRange)
        );
    }
}

#[test]
fn a_theme_font_that_is_not_a_font_is_refused() {
    let not_a_font = b"not a font".to_vec();
    let fonts = PanelFonts {
        primary: FontSource::new(not_a_font, 0),
        fallbacks: &[],
    };
    assert_eq!(
        refusal_of(&plain_frame(&[], &[]), &fonts),
        DrawnPanelError::PrimaryFontUnreadable
    );
    let past_the_collection = PanelFonts {
        primary: FontSource {
            face_index: 1,
            ..vendored_fonts().primary
        },
        fallbacks: &[],
    };
    assert_eq!(
        PanelRenderer::frame_size(&thyme_theme(), &past_the_collection, 1.0),
        Err(DrawnPanelError::PrimaryFontUnreadable)
    );
}

/// The reader itself stands values of its own in for what is not there.
#[test]
fn a_theme_font_without_a_table_every_font_has_or_a_sound_em_is_refused() {
    let font = jetbrains_mono();
    let refused = |font: Vec<u8>| {
        let fonts = PanelFonts {
            primary: FontSource::new(font, 0),
            fallbacks: &[],
        };
        PanelRenderer::frame_size(&thyme_theme(), &fonts, 1.0)
            == Err(DrawnPanelError::PrimaryFontUnreadable)
    };
    for table in [*b"head", *b"hhea", *b"maxp"] {
        assert!(refused(without_table(font, table)));
    }
    for (units_per_em, is_refused) in [(0, true), (15, true), (16, false), (16_385, true)] {
        assert_eq!(refused(with_units_per_em(font, units_per_em)), is_refused);
    }
}

#[test]
fn a_destination_of_any_other_length_is_refused_and_left_untouched() {
    let theme = thyme_theme();
    let fonts = vendored_fonts();
    let size = PanelRenderer::frame_size(&theme, &fonts, 1.0).expect("Thyme has a size");
    for length in [0, size.buffer_length() - 1, size.buffer_length() + 1] {
        let mut destination = vec![0xab; length];
        let refusal = PanelRenderer::new()
            .render_into(&theme, &fonts, &plain_frame(&[], &[]), &mut destination)
            .expect_err("a wrong length is refused");
        assert_eq!(
            refusal,
            DrawnPanelError::DestinationLengthMismatch {
                expected_bytes: size.buffer_length(),
                actual_bytes: length
            }
        );
        assert!(destination.iter().all(|byte| *byte == 0xab));
    }
}

#[test]
fn a_packed_colour_with_bits_above_24_is_refused_naming_its_token() {
    assert_eq!(
        PanelColour::from_packed_rgb(0x0100_0000, "panel_fill"),
        Err(DrawnPanelError::ColourOutOfRange {
            token: "panel_fill"
        })
    );
    assert_eq!(
        PanelColour::from_packed_rgb(0x00f8_94f8, "primary_text"),
        Ok(PanelColour::new(0xf8, 0x94, 0xf8))
    );
}
