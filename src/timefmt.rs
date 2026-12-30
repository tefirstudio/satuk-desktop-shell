#![forbid(unsafe_code)]

use crate::locale::Language;

pub const MINUTE: i64 = 60;
pub const HOUR: i64 = 3600;
pub const DAY: i64 = 86400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockStyle {
    Hours24,
    Hours12,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateParts {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub weekday: u32,
}

const ENGLISH_MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const TURKISH_MONTHS: [&str; 12] = [
    "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim",
    "Kasım", "Aralık",
];

const ENGLISH_WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

const TURKISH_WEEKDAYS: [&str; 7] = [
    "Pazartesi",
    "Salı",
    "Çarşamba",
    "Perşembe",
    "Cuma",
    "Cumartesi",
    "Pazar",
];

pub fn date_parts(epoch: i64) -> DateParts {
    let days = epoch.div_euclid(DAY);
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let mut year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    if month <= 2 {
        year += 1;
    }
    let weekday = (days + 3).rem_euclid(7) as u32;
    DateParts {
        year,
        month,
        day,
        weekday,
    }
}

pub fn epoch_of(year: i64, month: u32, day: u32, hour: u32, minute: u32) -> i64 {
    let mut y = year;
    let m = month as i64;
    if m <= 2 {
        y -= 1;
    }
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp = if m > 2 { m - 3 } else { m + 9 } as u64;
    let doy = (153 * mp + 2) / 5 + day as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe as i64 - 719468;
    days * DAY + hour as i64 * HOUR + minute as i64 * MINUTE
}

pub fn time_of_day(epoch: i64) -> (u32, u32) {
    let seconds = epoch.rem_euclid(DAY);
    let hour = (seconds / HOUR) as u32;
    let minute = ((seconds % HOUR) / MINUTE) as u32;
    (hour, minute)
}

pub fn next_minute(epoch: i64) -> i64 {
    (epoch.div_euclid(MINUTE) + 1) * MINUTE
}

pub fn month_name(epoch: i64, language: Language) -> &'static str {
    match language {
        Language::English => ENGLISH_MONTHS[(date_parts(epoch).month - 1) as usize],
        Language::Turkish => TURKISH_MONTHS[(date_parts(epoch).month - 1) as usize],
    }
}

pub fn weekday_name(epoch: i64, language: Language) -> &'static str {
    let index = date_parts(epoch).weekday as usize;
    match language {
        Language::English => ENGLISH_WEEKDAYS[index],
        Language::Turkish => TURKISH_WEEKDAYS[index],
    }
}

pub fn clock_text(epoch: i64, language: Language, style: ClockStyle) -> String {
    let (hour, minute) = time_of_day(epoch);
    match style {
        ClockStyle::Hours24 => format!("{hour:02}:{minute:02}"),
        ClockStyle::Hours12 => {
            let suffix = match (language, hour >= 12) {
                (Language::English, false) => "AM",
                (Language::English, true) => "PM",
                (Language::Turkish, false) => "ÖÖ",
                (Language::Turkish, true) => "ÖS",
            };
            let mut twelve = hour % 12;
            if twelve == 0 {
                twelve = 12;
            }
            format!("{twelve}:{minute:02} {suffix}")
        }
    }
}

pub fn date_text(epoch: i64, language: Language) -> String {
    let parts = date_parts(epoch);
    format!(
        "{}, {} {} {}",
        weekday_name(epoch, language),
        parts.day,
        month_name(epoch, language),
        parts.year
    )
}

pub fn upper(language: Language, text: &str) -> String {
    text.chars()
        .map(|c| match (language, c) {
            (Language::Turkish, 'i') => 'İ',
            (Language::Turkish, 'ı') => 'I',
            (Language::Turkish, 'İ') => 'İ',
            other => other.1.to_uppercase().next().unwrap_or(other.1),
        })
        .collect()
}

pub fn lower(language: Language, text: &str) -> String {
    text.chars()
        .map(|c| match (language, c) {
            (Language::Turkish, 'I') => 'ı',
            (Language::Turkish, 'İ') => 'i',
            (Language::Turkish, 'ı') => 'ı',
            other => other.1.to_lowercase().next().unwrap_or(other.1),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_zero_is_thursday_first_january_1970() {
        let parts = date_parts(0);
        assert_eq!(parts.year, 1970);
        assert_eq!(parts.month, 1);
        assert_eq!(parts.day, 1);
        assert_eq!(parts.weekday, 3);
        assert_eq!(weekday_name(0, Language::English), "Thursday");
        assert_eq!(weekday_name(0, Language::Turkish), "Perşembe");
    }

    #[test]
    fn round_trip_known_dates() {
        let epoch = epoch_of(2026, 12, 30, 14, 5);
        let parts = date_parts(epoch);
        assert_eq!(parts.year, 2026);
        assert_eq!(parts.month, 12);
        assert_eq!(parts.day, 30);
        let hour = time_of_day(epoch).0;
        assert_eq!(hour, 14);
    }

    #[test]
    fn turkish_long_months_carry_special_letters() {
        let august = epoch_of(2026, 8, 15, 0, 0);
        assert_eq!(month_name(august, Language::Turkish), "Ağustos");
        let february = epoch_of(2026, 2, 15, 0, 0);
        assert_eq!(month_name(february, Language::Turkish), "Şubat");
        let november = epoch_of(2026, 11, 15, 0, 0);
        assert_eq!(month_name(november, Language::Turkish), "Kasım");
        let wednesday = epoch_of(2026, 12, 30, 0, 0);
        assert_eq!(weekday_name(wednesday, Language::Turkish), "Çarşamba");
        assert_eq!(month_name(august, Language::English), "August");
        assert_eq!(month_name(february, Language::English), "February");
    }

    #[test]
    fn turkish_date_text_format() {
        let epoch = epoch_of(2026, 12, 30, 9, 30);
        assert_eq!(
            date_text(epoch, Language::Turkish),
            "Çarşamba, 30 Aralık 2026"
        );
        assert_eq!(
            date_text(epoch, Language::English),
            "Wednesday, 30 December 2026"
        );
    }

    #[test]
    fn twenty_four_hour_clock() {
        let epoch = epoch_of(2026, 12, 30, 14, 5);
        assert_eq!(
            clock_text(epoch, Language::English, ClockStyle::Hours24),
            "14:05"
        );
        assert_eq!(
            clock_text(epoch, Language::Turkish, ClockStyle::Hours24),
            "14:05"
        );
        let midnight = epoch_of(2026, 12, 30, 0, 30);
        assert_eq!(
            clock_text(midnight, Language::English, ClockStyle::Hours24),
            "00:30"
        );
    }

    #[test]
    fn twelve_hour_clock_meridiems() {
        let afternoon = epoch_of(2026, 12, 30, 13, 5);
        assert_eq!(
            clock_text(afternoon, Language::English, ClockStyle::Hours12),
            "1:05 PM"
        );
        assert_eq!(
            clock_text(afternoon, Language::Turkish, ClockStyle::Hours12),
            "1:05 ÖS"
        );
        let midnight = epoch_of(2026, 12, 30, 0, 30);
        assert_eq!(
            clock_text(midnight, Language::English, ClockStyle::Hours12),
            "12:30 AM"
        );
        assert_eq!(
            clock_text(midnight, Language::Turkish, ClockStyle::Hours12),
            "12:30 ÖÖ"
        );
        let noon = epoch_of(2026, 12, 30, 12, 0);
        assert_eq!(
            clock_text(noon, Language::Turkish, ClockStyle::Hours12),
            "12:00 ÖS"
        );
    }

    #[test]
    fn turkish_case_folding_ighushoch() {
        assert_eq!(upper(Language::Turkish, "ığüşöç+!"), "IĞÜŞÖÇ+!");
        assert_eq!(lower(Language::Turkish, "IĞÜŞÖÇ+!"), "ığüşöç+!");
        assert_eq!(upper(Language::Turkish, "İIıi"), "İIIİ");
        assert_eq!(lower(Language::Turkish, "İIıi"), "iııi");
        assert_eq!(upper(Language::English, "ığüşöç+!"), "IĞÜŞÖÇ+!");
        assert_eq!(lower(Language::English, "İIıi"), "iiıi");
    }

    #[test]
    fn next_minute_advances_to_boundary() {
        assert_eq!(next_minute(0), 60);
        assert_eq!(next_minute(59), 60);
        assert_eq!(next_minute(60), 120);
        assert_eq!(next_minute(-30), 0);
    }
}
