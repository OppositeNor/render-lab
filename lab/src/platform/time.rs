//! The local clock: a moment in the local time zone, where the platform tells it.

/// A moment on the local clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
    /// 1 to 31.
    pub day: u32,
    /// The day of the year, from 0.
    pub year_day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

/// `unix_seconds` (seconds since 1970-01-01 UTC) on the local clock; `None` where the local time zone is unknown
/// (Windows, for now).
pub fn local(unix_seconds: i64) -> Option<LocalTime> {
    imp::local(unix_seconds)
}

/// The seconds since 1970-01-01 UTC now.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

#[cfg(unix)]
mod imp {
    use super::LocalTime;

    pub fn local(unix_seconds: i64) -> Option<LocalTime> {
        let at = unix_seconds as libc::time_t;
        // SAFETY: a zeroed `tm` is valid, and `localtime_r` writes only to the `tm` it is given.
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        if unsafe { libc::localtime_r(&at, &mut tm) }.is_null() {
            return None;
        }
        Some(LocalTime {
            year: tm.tm_year + 1900,
            month: (tm.tm_mon + 1) as u32,
            day: tm.tm_mday as u32,
            year_day: tm.tm_yday as u32,
            hour: tm.tm_hour as u32,
            minute: tm.tm_min as u32,
            second: tm.tm_sec as u32,
        })
    }
}

#[cfg(not(unix))]
mod imp {
    use super::LocalTime;

    pub fn local(_unix_seconds: i64) -> Option<LocalTime> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_time_is_a_valid_date() {
        if let Some(t) = local(unix_now()) {
            assert!(t.year >= 2024);
            assert!((1..=12).contains(&t.month) && (1..=31).contains(&t.day));
            assert!(t.year_day < 366 && t.hour < 24 && t.minute < 60 && t.second < 61);
        }
    }
}
