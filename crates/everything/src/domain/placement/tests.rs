use super::Placement;

fn kept(placement: Placement) -> (Option<[f32; 2]>, [f32; 2], bool) {
    (placement.corner(), placement.size(), placement.maximized())
}

#[test]
fn a_window_shown_normally_keeps_its_corner_and_size_in_whole_points() {
    let mut placement = Placement::default();
    placement.follow([120.4, -80.6], [1000.2, 700.7], false);
    assert_eq!(kept(placement), (Some([120.0, -81.0]), [1000.0, 701.0], false));
}

#[test]
fn a_maximized_window_keeps_the_corner_and_size_it_had_shown_normally() {
    let mut placement = Placement::default();
    placement.follow([120.0, 80.0], [1000.0, 700.0], false);
    placement.follow([0.0, 0.0], [1920.0, 1040.0], true);
    assert_eq!(kept(placement), (Some([120.0, 80.0]), [1000.0, 700.0], true));
    placement.follow([120.0, 80.0], [1000.0, 700.0], false);
    assert!(!placement.maximized());
}

#[test]
fn a_maximized_window_never_shown_normally_opens_at_the_default_size() {
    let mut placement = Placement::default();
    placement.follow([0.0, 0.0], [1920.0, 1040.0], true);
    assert_eq!(kept(placement), (None, [960.0, 600.0], true));
}

#[test]
fn sizes_and_corners_no_desktop_has_fall_back() {
    let mut placement = Placement::default();
    placement.follow([f32::NAN, 0.0], [f32::INFINITY, 10.0], false);
    assert_eq!(kept(placement), (None, [960.0, 200.0], false));
    placement.follow([40_000.0, 0.0], [50_000.0, f32::NAN], false);
    assert_eq!(kept(placement), (None, [32_000.0, 600.0], false));
}
