//! The pixel conversion for the scopes. It needs no libmpv.

use anyplay_player::{SwFormat, rgb_from_sw};

#[test]
fn rgb0_drops_the_unused_byte() {
    let buf = [1, 2, 3, 0, 4, 5, 6, 0];
    assert_eq!(
        rgb_from_sw(&buf, 2, 1, 8, SwFormat::Rgb0),
        Some(vec![1, 2, 3, 4, 5, 6])
    );
}

#[test]
fn bgr0_swaps_to_rgb() {
    let buf = [3, 2, 1, 0];
    assert_eq!(
        rgb_from_sw(&buf, 1, 1, 4, SwFormat::Bgr0),
        Some(vec![1, 2, 3])
    );
}

#[test]
fn row_padding_is_dropped() {
    // Two rows of one pixel, 8 bytes per row.
    let buf = [1, 2, 3, 0, 9, 9, 9, 9, 4, 5, 6, 0, 9, 9, 9, 9];
    assert_eq!(
        rgb_from_sw(&buf, 1, 2, 8, SwFormat::Rgb0),
        Some(vec![1, 2, 3, 4, 5, 6])
    );
    // The last row needs no padding after it.
    assert!(rgb_from_sw(&buf[..12], 1, 2, 8, SwFormat::Rgb0).is_some());
}

#[test]
fn a_short_buffer_or_bad_size_gives_none() {
    assert!(rgb_from_sw(&[0; 7], 2, 1, 8, SwFormat::Rgb0).is_none());
    assert!(rgb_from_sw(&[0; 8], 0, 1, 4, SwFormat::Rgb0).is_none());
    assert!(rgb_from_sw(&[0; 8], 2, 1, 4, SwFormat::Rgb0).is_none());
}
