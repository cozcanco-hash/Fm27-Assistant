//! A Gregorian calendar date, not a timestamp, epoch count or managed
//! SI.Core.DateTime. Native DATE carries a separately preserved seven-bit time.
use crate::{Error, Result};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CalendarDate(NaiveDate);
impl CalendarDate {
    pub fn parse(value: &str) -> Result<Self> {
        if value.len() != 10
            || !value.bytes().enumerate().all(|(i, b)| {
                if i == 4 || i == 7 {
                    b == b'-'
                } else {
                    b.is_ascii_digit()
                }
            })
        {
            return Err(invalid());
        }
        let date = NaiveDate::parse_from_str(value, "%Y-%m-%d").map_err(|_| invalid())?;
        if !(1901..=9999).contains(&date.year()) {
            return Err(invalid());
        }
        Ok(Self(date))
    }
    pub fn from_native(value: u32) -> Result<Self> {
        let year = (value >> 16) as i32;
        if !(1901..=9999).contains(&year) {
            return Err(invalid());
        }
        let date = NaiveDate::from_yo_opt(year, value & 0x1ff).ok_or_else(invalid)?;
        Ok(Self(date))
    }
    pub fn with_native_time(self, source: u32) -> Result<u32> {
        Self::from_native(source)?;
        Ok(((self.0.year() as u32) << 16) | (source & 0xfe00) | self.0.ordinal())
    }
}
fn invalid() -> Error {
    Error::Invalid("Tarih 1901–9999 arasında geçerli YYYY-MM-DD biçiminde olmalı.".into())
}
impl std::fmt::Display for CalendarDate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.format("%Y-%m-%d"))
    }
}
impl Serialize for CalendarDate {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}
impl<'de> Deserialize<'de> for CalendarDate {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        Self::parse(&String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packed_date_round_trip_preserves_time_and_calendar_boundaries() {
        let old = (2024 << 16) | (93 << 9) | 60;
        let leap = CalendarDate::parse("2024-02-29").unwrap();
        assert_eq!(CalendarDate::from_native(old).unwrap(), leap);
        let next = CalendarDate::parse("2025-03-01")
            .unwrap()
            .with_native_time(old)
            .unwrap();
        assert_eq!((next >> 9) & 127, 93);
        assert_eq!(next & 511, 60);
        assert_eq!(
            CalendarDate::from_native(next).unwrap().to_string(),
            "2025-03-01"
        );
        for text in [
            "2025-02-29",
            "1900-01-01",
            "2024-2-09",
            "2024-01-01T00:00:00Z",
            "0000-01-01",
            "2024-01-01 ",
        ] {
            assert!(CalendarDate::parse(text).is_err(), "{text}");
        }
        assert!(CalendarDate::from_native(2025 << 16).is_err());
        assert!(CalendarDate::from_native((2025 << 16) | 366).is_err());
        assert!(CalendarDate::from_native((2024 << 16) | 366).is_ok());
        assert!(serde_json::from_str::<CalendarDate>("20240101").is_err());
    }
}
