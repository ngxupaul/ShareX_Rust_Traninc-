//! Match TRANINC's centered, DPI-scaled editor placement in physical pixels.

pub(super) fn placement(
    frame: [i32; 4],
    work: [i32; 4],
    source_dpi: u32,
    target_dpi: u32,
) -> Option<[i32; 4]> {
    if source_dpi == 0 || target_dpi == 0 {
        return None;
    }
    let axis = |i: usize| {
        let size = frame[i + 2].checked_sub(frame[i])?;
        let span = work[i + 2].checked_sub(work[i])?;
        if size < 1 || span < 1 {
            return None;
        }
        let scaled = i64::from(size) * i64::from(target_dpi) / i64::from(source_dpi);
        let extent = scaled.clamp(1, i64::from(span)) as i32;
        Some((work[i] + (span - extent) / 2, extent))
    };
    let (x, width) = axis(0)?;
    let (y, height) = axis(1)?;
    Some([x, y, width, height])
}

#[cfg(test)]
mod tests {
    use super::placement;
    #[test]
    fn left_hand_monitor_and_top_taskbar() {
        assert_eq!(
            placement([12, 20, 1012, 620], [-1920, 40, 0, 1080], 96, 144),
            Some([-1710, 110, 1500, 900])
        );
    }
    #[test]
    fn scale_down_with_negative_y_and_fractional_width() {
        assert_eq!(
            placement([0, 0, 1502, 900], [0, -1080, 1920, -40], 144, 96),
            Some([459, -860, 1001, 600])
        );
    }
    #[test]
    fn restored_editor_fits_smaller_work_area() {
        assert_eq!(
            placement([-1890, 10, -90, 910], [200, 60, 1480, 780], 120, 192),
            Some([200, 60, 1280, 720])
        );
    }
    #[test]
    fn ignore_invalid_window_metrics() {
        let frame = [0, 0, 1024, 768];
        assert!(placement(frame, frame, 0, 144).is_none());
        assert!(placement(frame, frame, 144, 0).is_none());
        assert!(placement(frame, [0, 0, 0, 500], 96, 96).is_none());
        assert!(placement([5, 10, 4, 12], frame, 96, 96).is_none());
    }
}
