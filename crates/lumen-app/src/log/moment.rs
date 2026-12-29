//! The time as the clock on this computer's wall says it.

/// (Largest first, so that a later one is greater.)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub tenth: u8,
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

impl Moment {
    /// "30 December 2026"
    pub fn date(&self) -> String {
        format!("{} {} {}", self.day, MONTHS.get(self.month.saturating_sub(1) as usize).unwrap_or(&"?"), self.year)
    }

    /// "23:41:07.3"
    pub fn time(&self) -> String {
        format!("{:02}:{:02}:{:02}.{}", self.hour, self.minute, self.second, self.tenth)
    }

    #[cfg(unix)]
    pub fn now() -> Moment {
        use std::ffi::{c_char, c_int, c_long};
        // `struct tm`, the same in glibc and macOS's libc.
        #[repr(C)]
        struct Tm {
            sec: c_int,
            min: c_int,
            hour: c_int,
            mday: c_int,
            mon: c_int,
            year: c_int,
            _wday: c_int,
            _yday: c_int,
            _isdst: c_int,
            _gmtoff: c_long,
            _zone: *const c_char,
        }
        extern "C" {
            fn localtime_r(time: *const i64, to: *mut Tm) -> *mut Tm;
        }
        let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let seconds = since.as_secs() as i64;
        let mut tm = std::mem::MaybeUninit::<Tm>::zeroed();
        // SAFETY: both pointers are to live locals of the types it takes, and it fills `tm` or returns null.
        let tm = unsafe {
            if localtime_r(&seconds, tm.as_mut_ptr()).is_null() {
                return Moment::default();
            }
            tm.assume_init()
        };
        Moment { year: (tm.year + 1900) as u16, month: tm.mon as u8 + 1, day: tm.mday as u8, hour: tm.hour as u8, minute: tm.min as u8, second: tm.sec as u8, tenth: (since.subsec_millis() / 100) as u8 }
    }

    #[cfg(windows)]
    pub fn now() -> Moment {
        // SYSTEMTIME
        #[repr(C)]
        #[derive(Default)]
        struct Time {
            year: u16,
            month: u16,
            _week_day: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            ms: u16,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GetLocalTime(to: *mut Time);
        }
        let mut t = Time::default();
        // SAFETY: a pointer to a live local of the type it fills.
        unsafe { GetLocalTime(&mut t) };
        Moment { year: t.year, month: t.month as u8, day: t.day as u8, hour: t.hour as u8, minute: t.minute as u8, second: t.second as u8, tenth: (t.ms / 100) as u8 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everywhere on earth it is some whole quarter hours from UTC. (A field
    /// that is read from the wrong place would hardly be.)
    #[test]
    fn the_clock_on_the_wall_is_whole_quarter_hours_from_utc() {
        // Days since 1970 of a date, by counting.
        let days = |y: i64, m: i64, d: i64| {
            let leap = |y: i64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
            let long = |y: i64, m: i64| match m { 2 => 28 + leap(y) as i64, 4 | 6 | 9 | 11 => 30, _ => 31 };
            (1970..y).map(|y| 365 + leap(y) as i64).sum::<i64>() + (1..m).map(|k| long(y, k)).sum::<i64>() + d - 1
        };
        let m = Moment::now();
        let utc = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        let wall = days(m.year as i64, m.month as i64, m.day as i64) * 86_400 + m.hour as i64 * 3600 + m.minute as i64 * 60 + m.second as i64;
        let off = wall - utc;
        assert!(off.abs() <= 14 * 3600 + 5, "{m:?} is {off} s from UTC");
        let over = off.rem_euclid(900);
        assert!(over <= 5 || over >= 895, "{m:?} is {off} s from UTC");
    }

    #[test]
    fn a_later_moment_is_greater_and_reads_as_people_write_it() {
        let a = Moment { year: 2026, month: 12, day: 31, hour: 23, minute: 59, second: 59, tenth: 9 };
        let b = Moment { year: 2027, month: 1, day: 1, hour: 0, minute: 0, second: 7, tenth: 3 };
        assert!(a < b);
        assert_eq!((a.date(), b.date(), b.time()), ("31 December 2026".to_string(), "1 January 2027".to_string(), "00:00:07.3".to_string()));
    }
}
