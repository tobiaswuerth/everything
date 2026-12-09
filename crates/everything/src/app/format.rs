use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::domain::index::Meta;

const BYTES_PER_KB: u64 = 1024;
const TIME_FORMAT: &str = "%Y-%m-%d %H:%M";

#[derive(Clone, Debug)]
pub(crate) struct Formatter {
    zone: TimeZone,
}

impl Formatter {
    pub(crate) fn modified(&self, meta: Meta) -> String {
        Timestamp::from_second(meta.modified()).ok().map_or_else(String::new, |time| {
            time.to_zoned_datetime(self.zone.clone()).strftime(TIME_FORMAT).to_string()
        })
    }

    pub(crate) fn system() -> Self {
        Self { zone: TimeZone::system() }
    }

    #[cfg(test)]
    pub(crate) const fn utc() -> Self {
        Self { zone: TimeZone::UTC }
    }
}

fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut text = String::with_capacity(digits.len().saturating_mul(2));
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && digits.len().saturating_sub(position).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

pub(crate) fn size(meta: Meta) -> String {
    if meta.is_dir() {
        String::new()
    } else {
        format!("{} KB", grouped(meta.size().div_ceil(BYTES_PER_KB)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Formatter, size};
    use crate::domain::index::Meta;

    #[test]
    fn folders_show_no_size() {
        assert_eq!(size(Meta::dir(0)), "");
    }

    #[test]
    fn sizes_round_up_to_whole_kilobytes_with_grouping() {
        assert_eq!(size(Meta::file(0, 0)), "0 KB");
        assert_eq!(size(Meta::file(1, 0)), "1 KB");
        assert_eq!(size(Meta::file(1024, 0)), "1 KB");
        assert_eq!(size(Meta::file(1025, 0)), "2 KB");
        assert_eq!(size(Meta::file(999 * 1024, 0)), "999 KB");
        assert_eq!(size(Meta::file(1000 * 1024, 0)), "1,000 KB");
        assert_eq!(size(Meta::file(1_234_567 * 1024, 0)), "1,234,567 KB");
        assert_eq!(size(Meta::file(u64::MAX, 0)), "18,014,398,509,481,984 KB");
    }

    #[test]
    fn modification_time_is_shown_in_the_given_zone() {
        let formatter = Formatter::utc();
        assert_eq!(formatter.modified(Meta::file(0, 0)), "1970-01-01 00:00");
        assert_eq!(formatter.modified(Meta::file(0, 1_700_000_000)), "2023-11-14 22:13");
        assert_eq!(formatter.modified(Meta::file(0, -86_400)), "1969-12-31 00:00");
    }

    #[test]
    fn out_of_range_times_show_nothing() {
        assert_eq!(Formatter::utc().modified(Meta::file(0, i64::MAX)), "");
    }

    #[test]
    fn the_system_zone_formats_like_utc_up_to_its_offset() {
        let text = Formatter::system().modified(Meta::file(0, 1_700_000_000));
        assert!(text.starts_with("2023-11-1"), "{text}");
    }
}
