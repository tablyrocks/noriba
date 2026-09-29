use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SECS_PER_DAY: u64 = 86_400;

pub fn format_iso8601(t: SystemTime) -> String {
    let dur = t.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    let total_secs = dur.as_secs();
    let ms = dur.subsec_millis();
    let days = total_secs / SECS_PER_DAY;
    let secs_of_day = total_secs % SECS_PER_DAY;
    let (y, mo, d) = civil_from_days(days as i64);
    let h = secs_of_day / 3600;
    let mi = (secs_of_day % 3600) / 60;
    let s = secs_of_day % 60;
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{ms:03}Z")
}

/// Byte length of the `YYYY-MM-DDTHH:MM:SS.mmmZ` timestamps written by
/// [`format_iso8601`] and [`format_iso8601_fixed`].
pub const ISO8601_LEN: usize = 24;

/// Allocation-free twin of [`format_iso8601`] for async-signal-safe
/// callers (the unix crash signal handler): `total_secs` / `millis` since
/// the Unix epoch -> the same 24 ASCII bytes `format_iso8601` produces.
/// Years are clamped to `0..=9999` to keep the width fixed.
pub fn format_iso8601_fixed(total_secs: u64, millis: u32) -> [u8; ISO8601_LEN] {
    let days = total_secs / SECS_PER_DAY;
    let secs_of_day = total_secs % SECS_PER_DAY;
    let (y, mo, d) = civil_from_days(days as i64);
    let mut out = *b"0000-00-00T00:00:00.000Z";
    put_digits(&mut out[0..4], y.clamp(0, 9999) as u64);
    put_digits(&mut out[5..7], mo as u64);
    put_digits(&mut out[8..10], d as u64);
    put_digits(&mut out[11..13], secs_of_day / 3600);
    put_digits(&mut out[14..16], (secs_of_day % 3600) / 60);
    put_digits(&mut out[17..19], secs_of_day % 60);
    put_digits(&mut out[20..23], (millis % 1000) as u64);
    out
}

/// Allocation-free twin of [`timestamp_iso_to_filename`]: `:` and `.`
/// become `-` (`2026-09-24T14:32:11.048Z` -> `2026-09-24T14-32-11-048Z`).
pub fn filename_body_fixed(iso: &[u8; ISO8601_LEN]) -> [u8; ISO8601_LEN] {
    let mut out = *iso;
    for b in out.iter_mut() {
        if *b == b':' || *b == b'.' {
            *b = b'-';
        }
    }
    out
}

/// Writes `v`'s lowest `dst.len()` decimal digits into `dst`, zero-padded.
fn put_digits(dst: &mut [u8], mut v: u64) {
    for slot in dst.iter_mut().rev() {
        *slot = b'0' + (v % 10) as u8;
        v /= 10;
    }
}

pub fn parse_iso8601(s: &str) -> Option<SystemTime> {
    let body = s.strip_suffix('Z')?;
    let (date, time) = body.split_once('T')?;

    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: u32 = date_parts.next()?.parse().ok()?;
    let day: u32 = date_parts.next()?.parse().ok()?;
    if date_parts.next().is_some() {
        return None;
    }

    let (time_body, ms) = match time.split_once('.') {
        Some((t, ms_str)) if ms_str.len() == 3 => (t, ms_str.parse::<u32>().ok()?),
        Some(_) => return None,
        None => (time, 0),
    };
    let mut time_parts = time_body.split(':');
    let hour: u32 = time_parts.next()?.parse().ok()?;
    let minute: u32 = time_parts.next()?.parse().ok()?;
    let second: u32 = time_parts.next()?.parse().ok()?;
    if time_parts.next().is_some() {
        return None;
    }

    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }

    let days = days_from_civil(year, month, day);
    let total_secs = days
        .checked_mul(SECS_PER_DAY as i64)?
        .checked_add(hour as i64 * 3600 + minute as i64 * 60 + second as i64)?;
    if total_secs < 0 {
        return None;
    }
    Some(UNIX_EPOCH + Duration::from_millis(total_secs as u64 * 1000 + ms as u64))
}

pub fn timestamp_iso_to_filename(iso: &str) -> String {
    iso.replace([':', '.'], "-")
}

pub fn filename_to_timestamp_iso(filename_body: &str) -> Option<String> {
    let (date, time) = filename_body.split_once('T')?;
    let time_body = time.strip_suffix('Z')?;
    let mut parts = time_body.split('-');
    let hour = parts.next()?;
    let minute = parts.next()?;
    let second = parts.next()?;
    let ms = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    Some(format!("{date}T{hour}:{minute}:{second}.{ms}Z"))
}

fn is_leap_year(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(y) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// Howard Hinnant's `civil_from_days` (public domain): days since the Unix
/// epoch -> proleptic Gregorian (year, month, day).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32)
}

/// Inverse of [`civil_from_days`]: proleptic Gregorian (year, month, day) ->
/// days since the Unix epoch.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let mp: u64 = (if m > 2 { m - 3 } else { m + 9 }) as u64;
    let doy = (153 * mp + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}
