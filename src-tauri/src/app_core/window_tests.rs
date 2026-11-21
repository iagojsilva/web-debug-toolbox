use super::*;

fn area(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn leaves_ten_percent_on_each_side_and_centers() {
    let r = default_geometry(area(0, 0, 1920, 1080), 1.0);
    assert_eq!(r, area(192, 108, 1536, 864));
}

#[test]
fn respects_the_work_area_offset() {
    // e.g. a second monitor to the right, with a 32 px top panel
    let r = default_geometry(area(2560, 32, 2560, 1408), 1.0);
    assert_eq!(r, area(2560 + 256, 32 + 141, 2048, 1126));
}

#[test]
fn minimum_size_wins_over_the_margin() {
    // 80% of 1280×720 is 1024×576, below the 600 px minimum height.
    let r = default_geometry(area(0, 0, 1280, 720), 1.0);
    assert_eq!((r.width, r.height), (1024, 600));
    assert_eq!((r.x, r.y), (128, 60));
}

#[test]
fn minimum_is_scaled_to_physical_pixels() {
    let r = default_geometry(area(0, 0, 2400, 1400), 2.0);
    // min 1920×1200 physical beats 80% (1920×1120)
    assert_eq!((r.width, r.height), (1920, 1200));
    assert_eq!((r.x, r.y), (240, 100));
}

#[test]
fn never_exceeds_a_small_work_area() {
    let r = default_geometry(area(10, 20, 800, 500), 1.0);
    assert_eq!(r, area(10, 20, 800, 500));
}

#[test]
fn bad_scale_factor_falls_back_to_one() {
    assert_eq!(
        default_geometry(area(0, 0, 1920, 1080), f64::NAN),
        default_geometry(area(0, 0, 1920, 1080), 1.0)
    );
    assert_eq!(
        default_geometry(area(0, 0, 1920, 1080), 0.0),
        default_geometry(area(0, 0, 1920, 1080), 1.0)
    );
}
