//! Which rows the list shows. Rows are as tall as their own lines, so how
//! many fit depends on which they are. The native panel follows the same
//! rule at rest (`PanelGeometry.restingRowCount` in products/tfii-panel).

/// How far rows may pass the room for them and still fit, in design units:
/// a sum of heights such as 65.3 can end a hair past the same product.
const FIT_TOLERANCE: f64 = 0.001;

/// The first row shown and how many are, every one whole: as far as the
/// list was scrolled before, moved only as far as keeps the selection whole
/// and the list full to its last row. With no room for the selected row, as
/// when notices take it all, the list stays where it was scrolled. Heights
/// and room are in one unit.
pub(crate) fn whole_rows_shown(
    row_heights: &[f64],
    room: f64,
    scroll_anchor_row: usize,
    selected_row: Option<usize>,
) -> (usize, usize) {
    let mut first = scroll_anchor_row.min(first_row_ending_at(row_heights, room));
    if let Some(selected) = selected_row.filter(|selected| *selected < row_heights.len()) {
        let lowest_first = first_row_ending_at(&row_heights[..=selected], room);
        first = if lowest_first > selected {
            scroll_anchor_row.min(row_heights.len())
        } else {
            first.clamp(lowest_first, selected)
        };
    }
    (first, count_fitting(row_heights[first..].iter(), room))
}

/// How many heights, taken in turn, fit in the room.
fn count_fitting<'heights>(heights: impl Iterator<Item = &'heights f64>, room: f64) -> usize {
    let mut taken = 0.0;
    heights
        .take_while(|height| {
            taken += **height;
            taken <= room + FIT_TOLERANCE
        })
        .count()
}

/// The first row shown when as many rows as fit are shown up to the last.
fn first_row_ending_at(row_heights: &[f64], room: f64) -> usize {
    row_heights.len() - count_fitting(row_heights.iter().rev(), room)
}

#[cfg(test)]
mod tests {
    use super::whole_rows_shown;

    /// Thyme's rows: 60.5, or 79.5 with neighbours, in room for five of 79.5.
    const TWO: f64 = 60.5;
    const THREE: f64 = 79.5;
    const ROOM: f64 = 5.0 * THREE;

    #[test]
    fn at_rest_the_rows_that_fit_whole_show_from_the_top() {
        let shown = |rows: &[f64]| whole_rows_shown(rows, ROOM, 0, Some(0));
        assert_eq!(shown(&[]), (0, 0));
        assert_eq!(shown(&[TWO; 3]), (0, 3));
        assert_eq!(shown(&[THREE; 9]), (0, 5));
        assert_eq!(shown(&[TWO; 9]), (0, 6));
        assert_eq!(shown(&[TWO, TWO, THREE, THREE, THREE, TWO]), (0, 5));
        assert_eq!(shown(&[TWO, TWO, TWO, TWO, THREE, THREE]), (0, 5));
        assert_eq!(shown(&[TWO, TWO, TWO, TWO, TWO, THREE]), (0, 6));
    }

    /// Five of 65.3 added up pass five times 65.3 by a rounding error.
    #[test]
    fn a_sum_a_hair_past_the_room_still_fits() {
        for height in [65.3, 65.76, 46.3, 12.1, 233.7] {
            for count in 1..=20_u32 {
                let rows = [height; 30];
                let room = f64::from(count) * height;
                let (_, shown) = whole_rows_shown(&rows, room, 0, None);
                assert_eq!(shown, usize::try_from(count).unwrap_or(0), "{height}");
            }
        }
    }

    #[test]
    fn no_room_shows_no_row_and_keeps_the_scroll_position() {
        for anchor in 0..=3 {
            for selected in [None, Some(0), Some(2)] {
                let shown = whole_rows_shown(&[TWO; 3], 0.0, anchor, selected);
                assert_eq!(shown, (anchor, 0));
            }
        }
    }

    /// Every order of two and three line rows in lists of up to nine, from
    /// every scroll position to every selection.
    #[test]
    fn the_selected_row_is_whole_and_the_list_moves_no_further_than_it_must() {
        for room in [THREE, 2.0 * THREE, ROOM] {
            for row_count in 1..=9_usize {
                for pattern in 0..1_u32 << row_count {
                    let rows: Vec<f64> = (0..row_count)
                        .map(|row| if pattern >> row & 1 == 1 { THREE } else { TWO })
                        .collect();
                    for anchor in 0..=row_count {
                        let (resting, _) = whole_rows_shown(&rows, room, anchor, None);
                        for selected in 0..row_count {
                            let (first, count) =
                                whole_rows_shown(&rows, room, anchor, Some(selected));
                            check_shown(&rows, room, (first, count), selected);
                            if first > resting {
                                let one_less: f64 = rows[first - 1..=selected].iter().sum();
                                assert!(one_less > room, "scrolled down further than needed");
                            } else if first < resting {
                                assert_eq!(first, selected, "scrolled up further than needed");
                            }
                        }
                    }
                }
            }
        }
    }

    fn check_shown(rows: &[f64], room: f64, (first, count): (usize, usize), selected: usize) {
        let end = first + count;
        assert!((first..end).contains(&selected), "the selection is hidden");
        let height: f64 = rows[first..end].iter().sum();
        assert!(height <= room, "a row is cut off");
        assert!(
            end == rows.len() || height + rows[end] > room,
            "room for another row below"
        );
        assert!(
            first == 0 || end < rows.len() || height + rows[first - 1] > room,
            "room for another row above the last ones"
        );
    }
}
