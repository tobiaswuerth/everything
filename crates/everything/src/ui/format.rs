use core::fmt;

use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::domain::index::Meta;
use crate::domain::order::{dated, extension};
use crate::domain::steps::step;

#[cfg(test)]
mod tests;

const PRECISIONS: [u128; 3] = [100, 10, 1];
const SHOWN_DIGITS_LIMIT: u128 = 1000;
const THOUSANDS: char = '\'';
const TIME_FORMAT: &str = "%Y-%m-%d %H:%M";
// A date to the year, the month and the day, for the scroll map's levels of detail.
const DATE_FORMATS: [&str; 3] = ["%Y", "%Y-%m", "%Y-%m-%d"];
const NO_DATE: &str = "No date";
const UNITS: [&str; 6] = ["KB", "MB", "GB", "TB", "PB", "EB"];
const UNIT_STEP: u128 = 1024;

#[derive(Clone, Debug)]
pub(crate) struct Formatter {
    zone: TimeZone,
}

impl Formatter {
    // When an entry was made, where that is known.
    pub(crate) fn created(&self, meta: Meta) -> String {
        self.time(meta.created())
    }

    // A time to the year, month or day, coarse to fine, as the scroll map marks it: No date where
    // none is known.
    pub(crate) fn date(&self, seconds: i64, level: u8) -> String {
        if !dated(seconds) {
            return NO_DATE.to_owned();
        }
        let finest = DATE_FORMATS.len().saturating_sub(1);
        let format = DATE_FORMATS.get(usize::from(level).min(finest)).copied().unwrap_or_default();
        self.shown(seconds, format)
    }

    pub(crate) fn modified(&self, meta: Meta) -> String {
        self.time(meta.modified())
    }

    fn shown(&self, seconds: i64, format: &str) -> String {
        Timestamp::from_second(seconds).ok().map_or_else(String::new, |time| {
            time.to_zoned_datetime(self.zone.clone()).strftime(format).to_string()
        })
    }

    pub(crate) fn system() -> Self {
        Self { zone: TimeZone::system() }
    }

    // A time to the minute for a column, empty where there is no date.
    fn time(&self, seconds: i64) -> String {
        if dated(seconds) { self.shown(seconds, TIME_FORMAT) } else { String::new() }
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
    if meta.is_dir() {
        return String::new();
    }
    bytes(meta.size())
}

pub(crate) fn bytes(bytes: u64) -> String {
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

// A full path as it is copied: in double quotes when it holds a space, so that a shell or a
// file dialog it is pasted into takes it as one path.
pub(crate) fn quoted(path: String) -> String {
    if path.contains(' ') { format!("\"{path}\"") } else { path }
}

// The round size at or below an entry's, as the scroll map marks it: Folders for a folder, which
// has none, and only powers of ten when coarse.
pub(crate) fn round_size(meta: Meta, coarse: bool) -> String {
    if meta.is_dir() {
        return "Folders".to_owned();
    }
    step(meta.size(), coarse).map_or_else(
        || "0 B".to_owned(),
        |found| {
            let unit = usize::from(found.unit()).checked_sub(1).and_then(|place| UNITS.get(place));
            format!("{} {}", found.count(), unit.unwrap_or(&"B"))
        },
    )
}

// What kind an entry is: a folder, a file of the type its extension names, or a plain file.
pub(crate) fn kind(name: &str, is_dir: bool) -> String {
    match extension(name) {
        _ if is_dir => "Folder".to_owned(),
        Some(found) => found.to_uppercase(),
        None => "File".to_owned(),
    }
}
