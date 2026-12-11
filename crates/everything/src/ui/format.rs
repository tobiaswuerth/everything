use core::fmt;

use jiff::Timestamp;
use jiff::tz::TimeZone;

use crate::domain::index::Meta;
use crate::domain::order::extension;

#[cfg(test)]
mod tests;

const PRECISIONS: [u128; 3] = [100, 10, 1];
const SHOWN_DIGITS_LIMIT: u128 = 1000;
const THOUSANDS: char = '\'';
const TIME_FORMAT: &str = "%Y-%m-%d %H:%M";
const YEAR_FORMAT: &str = "%Y";
const UNITS: [&str; 6] = ["KB", "MB", "GB", "TB", "PB", "EB"];
const UNIT_STEP: u128 = 1024;

#[derive(Clone, Debug)]
pub(crate) struct Formatter {
    zone: TimeZone,
}

impl Formatter {
    // When an entry was made, where that is known.
    pub(crate) fn created(&self, meta: Meta) -> String {
        Some(meta.created())
            .filter(|&seconds| seconds != 0)
            .map_or_else(String::new, |seconds| self.shown(seconds, TIME_FORMAT))
    }

    pub(crate) fn modified(&self, meta: Meta) -> String {
        self.shown(meta.modified(), TIME_FORMAT)
    }

    fn shown(&self, seconds: i64, format: &str) -> String {
        Timestamp::from_second(seconds).ok().map_or_else(String::new, |time| {
            time.to_zoned_datetime(self.zone.clone()).strftime(format).to_string()
        })
    }

    pub(crate) fn system() -> Self {
        Self { zone: TimeZone::system() }
    }

    #[cfg(test)]
    pub(crate) const fn utc() -> Self {
        Self { zone: TimeZone::UTC }
    }

    pub(crate) fn year(&self, seconds: i64) -> String {
        self.shown(seconds, YEAR_FORMAT)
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

// The unit the Size column shows for an entry, or Folders for a folder, which shows none.
pub(crate) fn unit(meta: Meta) -> String {
    if meta.is_dir() {
        return "Folders".to_owned();
    }
    size(meta).rsplit(' ').next().map_or_else(String::new, ToOwned::to_owned)
}

// What kind an entry is: a folder, a file of the type its extension names, or a plain file.
pub(crate) fn kind(name: &str, is_dir: bool) -> String {
    match extension(name) {
        _ if is_dir => "Folder".to_owned(),
        Some(found) => found.to_uppercase(),
        None => "File".to_owned(),
    }
}
