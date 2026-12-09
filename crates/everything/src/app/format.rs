use core::fmt;

use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::domain::index::Meta;

const PRECISIONS: [u128; 3] = [100, 10, 1];
const SHOWN_DIGITS_LIMIT: u128 = 1000;
const THOUSANDS: char = '\'';
const TIME_FORMAT: &str = "%Y-%m-%d %H:%M";
const UNITS: [&str; 6] = ["KB", "MB", "GB", "TB", "PB", "EB"];
const UNIT_STEP: u128 = 1024;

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

pub(crate) fn count<T>(value: T) -> String
where
    T: fmt::Display,
{
    let digits = value.to_string();
    let mut text = String::with_capacity(digits.len().saturating_mul(2));
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && digits.len().saturating_sub(position).is_multiple_of(3) {
            text.push(THOUSANDS);
        }
        text.push(digit);
    }
    text
}

fn rounded(bytes: u64, divisor: u128, factor: u128) -> u128 {
    u128::from(bytes)
        .saturating_mul(factor)
        .saturating_add(divisor.div_euclid(2))
        .div_euclid(divisor)
}

fn render(shown: u128, factor: u128, unit: &str) -> String {
    let whole = shown.div_euclid(factor);
    let fraction = shown.rem_euclid(factor);
    match factor {
        1 => format!("{whole} {unit}"),
        10 => format!("{whole}.{fraction} {unit}"),
        _ => format!("{whole}.{fraction:02} {unit}"),
    }
}

pub(crate) fn size(meta: Meta) -> String {
    let bytes = meta.size();
    if meta.is_dir() {
        return String::new();
    }
    if u128::from(bytes) < SHOWN_DIGITS_LIMIT {
        return format!("{bytes} B");
    }
    UNITS
        .iter()
        .scan(1_u128, |divisor, &unit| {
            *divisor = divisor.saturating_mul(UNIT_STEP);
            Some((*divisor, unit))
        })
        .flat_map(|(divisor, unit)| {
            PRECISIONS.map(|factor| (rounded(bytes, divisor, factor), factor, unit))
        })
        .find(|&(shown, _, _)| shown < SHOWN_DIGITS_LIMIT)
        .map_or_else(String::new, |(shown, factor, unit)| render(shown, factor, unit))
}
#[cfg(test)]
mod tests {
    use super::{Formatter, count, size};
    use crate::domain::index::Meta;

    #[test]
    fn folders_show_no_size() {
        assert_eq!(size(Meta::dir(0)), "");
    }

    fn sized(bytes: u64) -> String {
        size(Meta::file(bytes, 0))
    }

    #[test]
    fn small_sizes_are_shown_in_bytes() {
        assert_eq!(sized(0), "0 B");
        assert_eq!(sized(1), "1 B");
        assert_eq!(sized(999), "999 B");
    }

    #[test]
    fn larger_sizes_use_the_unit_that_keeps_three_significant_digits() {
        assert_eq!(sized(1000), "0.98 KB");
        assert_eq!(sized(1024), "1.00 KB");
        assert_eq!(sized(1536), "1.50 KB");
        assert_eq!(sized(10_234), "9.99 KB");
        assert_eq!(sized(10_235), "10.0 KB");
        assert_eq!(sized(1_023_590), "0.98 MB");
        assert_eq!(sized(16_043_213), "15.3 MB");
        assert_eq!(sized(153 * 1024 * 1024 * 1024), "153 GB");
        assert_eq!(sized(5 * 1024 * 1024 * 1024 * 1024), "5.00 TB");
        assert_eq!(sized(u64::MAX), "16.0 EB");
    }

    #[test]
    fn counts_group_thousands_with_apostrophes() {
        assert_eq!(count(0_u64), "0");
        assert_eq!(count(999_u64), "999");
        assert_eq!(count(1000_usize), "1'000");
        assert_eq!(count(7_170_316_u64), "7'170'316");
        assert_eq!(count(u64::MAX), "18'446'744'073'709'551'615");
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
