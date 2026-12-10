//! Times and dates in the device's own time zone, like Valenced's clock.

use crate::sunbird::plugin::host::local_offset;

pub const DAY: u64 = 86_400_000;
const DISCORD_EPOCH: u64 = 1_420_070_400_000;

/// When a message was sent, from its snowflake.
pub const fn sent_at(id: u64) -> u64 {
   (id >> 22) + DISCORD_EPOCH
}

/// `at` (ms since the epoch) moved into local time.
fn local(at: u64) -> u64 {
   let offset = i64::from(local_offset(at).unwrap_or(0)) * 1000;
   u64::try_from(i64::try_from(at).unwrap_or(i64::MAX).saturating_add(offset)).unwrap_or(0)
}

/// `HH:MM`, with seconds and a 12-hour clock when asked.
pub fn clock(at: u64, seconds: bool, twelve: bool) -> String {
   let secs = local(at) / 1000;
   let hour = (secs / 3600) % 24;
   let minute = (secs / 60) % 60;
   let second = secs % 60;
   let tail = if seconds {
      format!(":{second:02}")
   } else {
      String::new()
   };
   if twelve {
      let (shown, half) = match hour {
         0 => (12, "AM"),
         1..=11 => (hour, "AM"),
         12 => (12, "PM"),
         _ => (hour - 12, "PM"),
      };
      format!("{shown}:{minute:02}{tail} {half}")
   } else {
      format!("{hour:02}:{minute:02}{tail}")
   }
}

/// `YYYY-MM-DD` in local time.
pub fn date(at: u64) -> String {
   let days = i64::try_from(local(at) / DAY).unwrap_or(0);
   let (year, month, day) = civil(days);
   format!("{year:04}-{month:02}-{day:02}")
}

/// The local midnight that starts the day `at` is in.
pub fn midnight(at: u64) -> u64 {
   let offset = local(at).wrapping_sub(at);
   (local(at) / DAY * DAY).wrapping_sub(offset)
}

/// Local midnight of a `YYYY-MM-DD` date.
pub fn parse_date(text: &str) -> Option<u64> {
   let mut parts = text.trim().split('-');
   let year = parts.next()?.parse::<i64>().ok()?;
   let month = parts.next()?.parse::<u32>().ok()?;
   let day = parts.next()?.parse::<u32>().ok()?;
   if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
      return None;
   }
   let days = days_from_civil(year, month, day);
   let utc = u64::try_from(days).ok()?.checked_mul(DAY)?;
   let offset = i64::from(local_offset(utc).unwrap_or(0)) * 1000;
   u64::try_from(i64::try_from(utc).ok()?.checked_sub(offset)?).ok()
}

/// Year, month and day of a count of days since 1970-01-01 (Howard Hinnant's
/// algorithm).
fn civil(days: i64) -> (i64, u32, u32) {
   let z = days + 719_468;
   let era = z.div_euclid(146_097);
   let doe = z.rem_euclid(146_097);
   let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
   let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
   let mp = (5 * doy + 2) / 153;
   let day = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
   let month = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
   let year = yoe + era * 400 + i64::from(month <= 2);
   (year, month, day)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
   let year = if month <= 2 { year - 1 } else { year };
   let era = year.div_euclid(400);
   let yoe = year.rem_euclid(400);
   let month = i64::from(month);
   let mp = if month > 2 { month - 3 } else { month + 9 };
   let doy = (153 * mp + 2) / 5 + i64::from(day) - 1;
   let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
   era * 146_097 + doe - 719_468
}
