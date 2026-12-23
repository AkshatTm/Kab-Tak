use chrono::{
    DateTime, FixedOffset, Local, NaiveDate, NaiveDateTime, NaiveTime, Offset, TimeDelta, Timelike,
    Utc,
};
use serde::Serializer;

pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
    fn tz(&self) -> FixedOffset;
}

pub struct SystemClock {
    tz: FixedOffset,
}

impl SystemClock {
    pub fn new() -> Self {
        Self {
            tz: Local::now().offset().fix(),
        }
    }
}

impl Default for SystemClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        truncate(Utc::now())
    }

    fn tz(&self) -> FixedOffset {
        self.tz
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    Aware(DateTime<Utc>),
    Naive(NaiveDateTime),
}

pub fn truncate(instant: DateTime<Utc>) -> DateTime<Utc> {
    let whole = instant.nanosecond() / 1000 * 1000;
    instant.with_nanosecond(whole).unwrap_or(instant)
}

pub fn to_db(instant: DateTime<Utc>) -> String {
    instant.format("%Y-%m-%d %H:%M:%S%.6f").to_string()
}

pub fn from_db(text: &str) -> Option<DateTime<Utc>> {
    let naive = NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f").ok()?;
    Some(naive.and_utc())
}

fn isoformat(instant: DateTime<Utc>, zone: &str) -> String {
    let fraction = if instant.nanosecond() / 1000 == 0 {
        String::new()
    } else {
        instant.format("%.6f").to_string()
    };
    format!("{}{fraction}{zone}", instant.format("%Y-%m-%dT%H:%M:%S"))
}

pub fn to_iso(instant: DateTime<Utc>) -> String {
    isoformat(instant, "+00:00")
}

pub fn from_iso(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text).ok().map(|d| d.to_utc())
}

pub fn to_api(instant: DateTime<Utc>) -> String {
    isoformat(instant, "Z")
}

pub fn api<S: Serializer>(instant: &DateTime<Utc>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&to_api(*instant))
}

pub fn api_opt<S: Serializer>(
    instant: &Option<DateTime<Utc>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    match instant {
        Some(instant) => api(instant, serializer),
        None => serializer.serialize_none(),
    }
}

const EXTRA: &str = "unexpected extra characters at the end of the input";

fn digits(bytes: &[u8]) -> Option<u32> {
    bytes.iter().try_fold(0, |total, b| {
        b.is_ascii_digit().then(|| total * 10 + u32::from(b - b'0'))
    })
}

fn parse_date(bytes: &[u8]) -> Result<NaiveDate, &'static str> {
    if bytes.len() < 10 {
        return Err("input is too short");
    }
    let year = digits(&bytes[0..4]).ok_or("invalid character in year")?;
    if bytes[4] != b'-' {
        return Err("invalid date separator, expected `-`");
    }
    let month = digits(&bytes[5..7]).ok_or("invalid character in month")?;
    if bytes[7] != b'-' {
        return Err("invalid date separator, expected `-`");
    }
    let day = digits(&bytes[8..10]).ok_or("invalid character in day")?;
    if !(1..=12).contains(&month) {
        return Err("month value is outside expected range of 1-12");
    }
    NaiveDate::from_ymd_opt(year as i32, month, day).ok_or("day value is outside expected range")
}

fn two(bytes: &[u8], at: usize) -> Option<u32> {
    digits(bytes.get(at..at + 2)?)
}

fn parse_time(rest: &[u8]) -> Option<(NaiveTime, Option<i32>)> {
    if !matches!(rest.first(), Some(b'T' | b't' | b' ' | b'_')) || rest.get(3) != Some(&b':') {
        return None;
    }
    let (hour, minute) = (two(rest, 1)?, two(rest, 4)?);
    let (mut second, mut micros, mut at) = (0, 0, 6);
    if rest.get(at) == Some(&b':') {
        second = two(rest, at + 1)?;
        at += 3;
        if matches!(rest.get(at), Some(b'.' | b',')) {
            let fraction: Vec<u8> = rest[at + 1..]
                .iter()
                .copied()
                .take_while(u8::is_ascii_digit)
                .collect();
            if fraction.is_empty() {
                return None;
            }
            at += 1 + fraction.len();
            let mut six = fraction;
            six.resize(6, b'0');
            micros = digits(&six)?;
        }
    }
    let time = NaiveTime::from_hms_micro_opt(hour, minute, second, micros)?;
    let offset = match &rest[at..] {
        [] => None,
        [b'Z' | b'z'] => Some(0),
        [sign @ (b'+' | b'-'), zone @ ..] => {
            let (hours, minutes) = match zone {
                [a, b, b':', c, d] | [a, b, c, d] => (digits(&[*a, *b])?, digits(&[*c, *d])?),
                _ => return None,
            };
            if hours > 23 || minutes > 59 {
                return None;
            }
            let seconds = (hours * 3600 + minutes * 60) as i32;
            Some(if *sign == b'-' { -seconds } else { seconds })
        }
        _ => return None,
    };
    Some((time, offset))
}

fn is_number(text: &str) -> bool {
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    !unsigned.is_empty()
        && unsigned.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && text.parse::<f64>().is_ok()
}

pub fn parse_at(text: &str) -> Result<At, &'static str> {
    if is_number(text) {
        return timestamp_at(text.parse().map_err(|_| EXTRA)?);
    }
    let bytes = text.as_bytes();
    let date = parse_date(bytes)?;
    if bytes.len() == 10 {
        return Ok(At::Naive(date.and_time(NaiveTime::MIN)));
    }
    let (time, offset) = parse_time(&bytes[10..]).ok_or(EXTRA)?;
    let local = date.and_time(time);
    Ok(match offset {
        None => At::Naive(local),
        Some(seconds) => At::Aware((local - TimeDelta::seconds(seconds.into())).and_utc()),
    })
}

pub fn timestamp_at(seconds: f64) -> Result<At, &'static str> {
    let seconds = if seconds.abs() > 2e10 {
        seconds / 1000.0
    } else {
        seconds
    };
    DateTime::from_timestamp_micros((seconds * 1e6).round() as i64)
        .filter(|_| seconds.is_finite())
        .map(At::Aware)
        .ok_or("dates after 9999 are not supported")
}

pub fn minutes_between(from: DateTime<Utc>, to: DateTime<Utc>) -> f64 {
    let micros = (to - from).num_microseconds().unwrap_or(i64::MAX);
    micros as f64 / 1e6 / 60.0
}

pub fn study_day(instant: DateTime<Utc>, tz: FixedOffset, day_starts_at: NaiveTime) -> NaiveDate {
    let shift = TimeDelta::minutes(i64::from(
        day_starts_at.hour() * 60 + day_starts_at.minute(),
    ));
    (instant.with_timezone(&tz).naive_local() - shift).date()
}

pub fn parse_cutoff(value: &str) -> Option<NaiveTime> {
    let (hour, minute) = value.split_once(':')?;
    NaiveTime::from_hms_opt(hour.parse().ok()?, minute.parse().ok()?, 0)
}
