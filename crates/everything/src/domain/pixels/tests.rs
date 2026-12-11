use super::{points, whole};

#[test]
fn lengths_become_whole_points_rounded_down_and_kept_in_range() {
    let found: Vec<u32> =
        [0.0, 0.99, 1.0, 359.6, f32::from(u16::MAX), 1e9, -4.0, f32::NAN, f32::INFINITY]
            .into_iter()
            .map(whole)
            .collect();
    let most = u32::from(u16::MAX);
    assert_eq!(found, [0, 0, 1, 359, most, most, 0, 0, most]);
    assert_eq!([points(0), points(360), points(70_000)], [0.0, 360.0, f32::from(u16::MAX)]);
}
