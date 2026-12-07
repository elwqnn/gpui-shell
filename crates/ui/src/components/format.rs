//! Number formats shared by every surface, so a value reads the same everywhere.

/// A whole percent with no space: `4%`.
pub fn format_percent<T: Into<f64>>(value: T) -> String {
    format!("{:.0}%", value.into())
}

/// A transfer rate: KB/s under 1000, then MB/s with one decimal under 10.
pub fn format_rate<T: Into<f64>>(kb_per_sec: T) -> String {
    let kb = kb_per_sec.into();
    if kb < 1000. {
        return format!("{kb:.0} KB/s");
    }
    let mb = kb / 1000.;
    // One decimal would round 9.96 up to "10.0".
    if mb < 9.95 {
        format!("{mb:.1} MB/s")
    } else {
        format!("{mb:.0} MB/s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percents_have_no_space() {
        assert_eq!(format_percent(4), "4%");
        assert_eq!(format_percent(51.6_f32), "52%");
        assert_eq!(format_percent(100u8), "100%");
    }

    #[test]
    fn rates_switch_to_mb_at_1000_kb() {
        assert_eq!(format_rate(0), "0 KB/s");
        assert_eq!(format_rate(999), "999 KB/s");
        assert_eq!(format_rate(1000), "1.0 MB/s");
        assert_eq!(format_rate(1581), "1.6 MB/s");
        assert_eq!(format_rate(9960), "10 MB/s");
        assert_eq!(format_rate(12_400), "12 MB/s");
    }
}
