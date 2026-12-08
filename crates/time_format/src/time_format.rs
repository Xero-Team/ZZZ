use time::{OffsetDateTime, UtcOffset};

/// The formatting style for a timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimestampFormat {
    /// Formats the timestamp as an absolute time, e.g. "2021-12-31 3:00AM".
    Absolute,
    /// Formats the timestamp as an absolute time.
    /// If the message is from today or yesterday the date will be replaced with "Today at x" or "Yesterday at x" respectively.
    /// E.g. "Today at 12:00 PM", "Yesterday at 11:00 AM", "2021-12-31 3:00AM".
    EnhancedAbsolute,
    /// Formats the timestamp as an absolute time, using month name, day of month, year. e.g. "Feb. 24, 2024".
    MediumAbsolute,
    /// Formats the timestamp as a relative time, e.g. "just now", "1 minute ago", "2 hours ago", "2 months ago".
    Relative,
}

/// Formats a timestamp, which respects the user's date and time preferences/custom format.
pub fn format_localized_timestamp(
    timestamp: OffsetDateTime,
    reference: OffsetDateTime,
    timezone: UtcOffset,
    format: TimestampFormat,
) -> String {
    let timestamp_local = timestamp.to_offset(timezone);
    let reference_local = reference.to_offset(timezone);
    format_local_timestamp(timestamp_local, reference_local, format)
}

/// Formats a timestamp, which respects the user's date and time preferences/custom format.
pub fn format_local_timestamp(
    timestamp: OffsetDateTime,
    reference: OffsetDateTime,
    format: TimestampFormat,
) -> String {
    match format {
        TimestampFormat::Absolute => format_absolute_timestamp(timestamp, reference, false),
        TimestampFormat::EnhancedAbsolute => format_absolute_timestamp(timestamp, reference, true),
        TimestampFormat::MediumAbsolute => format_absolute_timestamp_medium(timestamp, reference),
        TimestampFormat::Relative => format_relative_time(timestamp, reference)
            .unwrap_or_else(|| format_relative_date(timestamp, reference)),
    }
}

/// Formats the date component of a timestamp
pub fn format_date(
    timestamp: OffsetDateTime,
    reference: OffsetDateTime,
    enhanced_formatting: bool,
) -> String {
    format_absolute_date(timestamp, reference, enhanced_formatting)
}

/// Formats the time component of a timestamp
pub fn format_time(timestamp: OffsetDateTime) -> String {
    format_absolute_time(timestamp)
}

/// Formats the date component of a timestamp in medium style
pub fn format_date_medium(
    timestamp: OffsetDateTime,
    reference: OffsetDateTime,
    enhanced_formatting: bool,
) -> String {
    format_absolute_date_medium(timestamp, reference, enhanced_formatting)
}

/// The relative-day label for `timestamp`, when it is the same day as
/// `reference` or the day before.
///
/// Every formatter needs this check before falling back to an absolute date, and
/// each platform formats that absolute date differently.
fn relative_day_label(
    timestamp: OffsetDateTime,
    reference: OffsetDateTime,
) -> Option<&'static str> {
    let timestamp_date = timestamp.date();
    let reference_date = reference.date();
    if timestamp_date == reference_date {
        Some("Today")
    } else if reference_date.previous_day() == Some(timestamp_date) {
        Some("Yesterday")
    } else {
        None
    }
}

fn format_absolute_date(
    timestamp: OffsetDateTime,
    reference: OffsetDateTime,
    #[allow(
        unused_variables,
        reason = "only the macOS formatter reads this parameter"
    )]
    enhanced_date_formatting: bool,
) -> String {
    #[cfg(target_os = "macos")]
    {
        if !enhanced_date_formatting {
            return macos::format_date(&timestamp);
        }

        relative_day_label(timestamp, reference)
            .map_or_else(|| macos::format_date(&timestamp), str::to_owned)
    }
    #[cfg(target_os = "windows")]
    {
        if !enhanced_date_formatting {
            return windows::format_date(&timestamp);
        }

        relative_day_label(timestamp, reference)
            .map_or_else(|| windows::format_date(&timestamp), str::to_owned)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        // todo(linux) respect user's date/time preferences
        let current_locale = CURRENT_LOCALE
            .get_or_init(|| sys_locale::get_locale().unwrap_or_else(|| String::from("en-US")));
        format_timestamp_naive_date(
            timestamp,
            reference,
            is_12_hour_time_by_locale(current_locale.as_str()),
        )
    }
}

fn format_absolute_time(timestamp: OffsetDateTime) -> String {
    #[cfg(target_os = "macos")]
    {
        macos::format_time(&timestamp)
    }
    #[cfg(target_os = "windows")]
    {
        windows::format_time(&timestamp)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        // todo(linux) respect user's date/time preferences
        let current_locale = CURRENT_LOCALE
            .get_or_init(|| sys_locale::get_locale().unwrap_or_else(|| String::from("en-US")));
        format_timestamp_naive_time(
            timestamp,
            is_12_hour_time_by_locale(current_locale.as_str()),
        )
    }
}

fn format_absolute_timestamp(
    timestamp: OffsetDateTime,
    reference: OffsetDateTime,
    #[allow(
        unused_variables,
        reason = "only the macOS formatter reads this parameter"
    )]
    enhanced_date_formatting: bool,
) -> String {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        if !enhanced_date_formatting {
            return format!(
                "{} {}",
                format_absolute_date(timestamp, reference, enhanced_date_formatting),
                format_absolute_time(timestamp)
            );
        }

        relative_day_label(timestamp, reference).map_or_else(
            || {
                format!(
                    "{} {}",
                    format_absolute_date(timestamp, reference, enhanced_date_formatting),
                    format_absolute_time(timestamp)
                )
            },
            |day| format!("{day} at {}", format_absolute_time(timestamp)),
        )
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        // todo(linux) respect user's date/time preferences
        format_timestamp_fallback(timestamp, reference)
    }
}

fn format_absolute_date_medium(
    timestamp: OffsetDateTime,
    reference: OffsetDateTime,
    enhanced_formatting: bool,
) -> String {
    #[cfg(target_os = "macos")]
    {
        if !enhanced_formatting {
            return macos::format_date_medium(&timestamp);
        }

        relative_day_label(timestamp, reference)
            .map_or_else(|| macos::format_date_medium(&timestamp), str::to_owned)
    }
    #[cfg(target_os = "windows")]
    {
        if !enhanced_formatting {
            return windows::format_date_medium(&timestamp);
        }

        relative_day_label(timestamp, reference)
            .map_or_else(|| windows::format_date_medium(&timestamp), str::to_owned)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        // todo(linux) respect user's date/time preferences
        let current_locale = CURRENT_LOCALE
            .get_or_init(|| sys_locale::get_locale().unwrap_or_else(|| String::from("en-US")));
        let is_12_hour_time = is_12_hour_time_by_locale(current_locale.as_str());
        if !enhanced_formatting {
            return format_timestamp_naive_date_medium(timestamp, is_12_hour_time);
        }

        relative_day_label(timestamp, reference).map_or_else(
            || format_timestamp_naive_date_medium(timestamp, is_12_hour_time),
            str::to_owned,
        )
    }
}

fn format_absolute_timestamp_medium(
    timestamp: OffsetDateTime,
    reference: OffsetDateTime,
) -> String {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        format_absolute_date_medium(timestamp, reference, false)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        // todo(linux) respect user's date/time preferences
        // The naive fallback has no medium style and renders the short date.
        format_timestamp_fallback(timestamp, reference)
    }
}

fn format_relative_time(timestamp: OffsetDateTime, reference: OffsetDateTime) -> Option<String> {
    let difference = reference - timestamp;
    let minutes = difference.whole_minutes();
    match minutes {
        0 => Some("Just now".to_owned()),
        1 => Some("1 minute ago".to_owned()),
        2..=59 => Some(format!("{} minutes ago", minutes)),
        _ => {
            let hours = difference.whole_hours();
            match hours {
                1 => Some("1 hour ago".to_owned()),
                2..=23 => Some(format!("{} hours ago", hours)),
                _ => None,
            }
        }
    }
}

fn format_relative_date(timestamp: OffsetDateTime, reference: OffsetDateTime) -> String {
    let timestamp_date = timestamp.date();
    let reference_date = reference.date();
    let difference = reference_date - timestamp_date;
    let days = difference.whole_days();
    // Callers can hand over a timestamp that is ahead of the reference (clock
    // skew, or a file dated in the future). Relative wording only describes the
    // past, and the month arithmetic below assumes `reference` is the later of
    // the two, so a future timestamp is reported as today.
    if days < 0 {
        return "Today".to_owned();
    }
    match days {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        2..=6 => format!("{} days ago", days),
        _ => {
            let weeks = difference.whole_weeks();
            match weeks {
                1 => "1 week ago".to_owned(),
                2..=4 => format!("{} weeks ago", weeks),
                _ => {
                    let month_diff = calculate_month_difference(timestamp, reference);
                    match month_diff {
                        0..=1 => "1 month ago".to_owned(),
                        2..=11 => format!("{} months ago", month_diff),
                        12..60 => format_compound_year_month(month_diff),
                        months => {
                            let years = (months + 6) / 12;
                            format!("{years} years ago")
                        }
                    }
                }
            }
        }
    }
}

fn format_compound_year_month(month_diff: usize) -> String {
    let years = month_diff / 12;
    let months = month_diff % 12;
    let year_unit = if years == 1 { "year" } else { "years" };
    if months == 0 {
        format!("{years} {year_unit} ago")
    } else {
        let month_unit = if months == 1 { "month" } else { "months" };
        format!("{years} {year_unit}, {months} {month_unit} ago")
    }
}

/// Calculates the difference in months between two timestamps.
/// The reference timestamp should always be greater than the timestamp.
fn calculate_month_difference(timestamp: OffsetDateTime, reference: OffsetDateTime) -> usize {
    // The callers are meant to pass `reference >= timestamp`; a timestamp ahead
    // of the reference has no elapsed months rather than a negative count.
    if reference < timestamp {
        return 0;
    }

    let timestamp_year = timestamp.year();
    let reference_year = reference.year();
    let timestamp_month: u8 = timestamp.month().into();
    let reference_month: u8 = reference.month().into();

    let month_diff = if reference_month >= timestamp_month {
        reference_month as usize - timestamp_month as usize
    } else {
        12 - timestamp_month as usize + reference_month as usize
    };

    let year_diff = reference_year.saturating_sub(timestamp_year) as usize;
    if year_diff == 0 {
        reference_month.saturating_sub(timestamp_month) as usize
    } else if month_diff == 0 {
        year_diff * 12
    } else if timestamp_month > reference_month {
        (year_diff - 1) * 12 + month_diff
    } else {
        year_diff * 12 + month_diff
    }
}

/// Formats a timestamp, which is either in 12-hour or 24-hour time format.
/// Note:
/// This function does not respect the user's date and time preferences.
/// This should only be used as a fallback mechanism when the OS time formatting fails.
fn format_timestamp_naive_time(timestamp_local: OffsetDateTime, is_12_hour_time: bool) -> String {
    let timestamp_local_hour = timestamp_local.hour();
    let timestamp_local_minute = timestamp_local.minute();

    let (hour, meridiem) = if is_12_hour_time {
        let meridiem = if timestamp_local_hour >= 12 {
            "PM"
        } else {
            "AM"
        };

        let hour_12 = match timestamp_local_hour {
            0 => 12,                              // Midnight
            13..=23 => timestamp_local_hour - 12, // PM hours
            _ => timestamp_local_hour,            // AM hours
        };

        (hour_12, Some(meridiem))
    } else {
        (timestamp_local_hour, None)
    };

    match meridiem {
        Some(meridiem) => format!("{}:{:02} {}", hour, timestamp_local_minute, meridiem),
        None => format!("{:02}:{:02}", hour, timestamp_local_minute),
    }
}

/// Renders the date as `MM/DD/YYYY` for 12-hour locales and `DD/MM/YYYY`
/// otherwise, with no relative-day handling.
fn format_timestamp_naive_date_only(
    timestamp_local: OffsetDateTime,
    is_12_hour_time: bool,
) -> String {
    let date = timestamp_local.date();
    if is_12_hour_time {
        format!(
            "{:02}/{:02}/{}",
            date.month() as u32,
            date.day(),
            date.year()
        )
    } else {
        format!(
            "{:02}/{:02}/{}",
            date.day(),
            date.month() as u32,
            date.year()
        )
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn format_timestamp_naive_date(
    timestamp_local: OffsetDateTime,
    reference_local: OffsetDateTime,
    is_12_hour_time: bool,
) -> String {
    relative_day_label(timestamp_local, reference_local).map_or_else(
        || format_timestamp_naive_date_only(timestamp_local, is_12_hour_time),
        str::to_owned,
    )
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn format_timestamp_naive_date_medium(
    timestamp_local: OffsetDateTime,
    is_12_hour_time: bool,
) -> String {
    format_timestamp_naive_date_only(timestamp_local, is_12_hour_time)
}

pub fn format_timestamp_naive(
    timestamp_local: OffsetDateTime,
    reference_local: OffsetDateTime,
    is_12_hour_time: bool,
) -> String {
    let formatted_time = format_timestamp_naive_time(timestamp_local, is_12_hour_time);

    relative_day_label(timestamp_local, reference_local).map_or_else(
        || {
            format!(
                "{} {}",
                format_timestamp_naive_date_only(timestamp_local, is_12_hour_time),
                formatted_time
            )
        },
        |day| format!("{day} at {formatted_time}"),
    )
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
static CURRENT_LOCALE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn format_timestamp_fallback(timestamp: OffsetDateTime, reference: OffsetDateTime) -> String {
    let current_locale = CURRENT_LOCALE
        .get_or_init(|| sys_locale::get_locale().unwrap_or_else(|| String::from("en-US")));

    let is_12_hour_time = is_12_hour_time_by_locale(current_locale.as_str());
    format_timestamp_naive(timestamp, reference, is_12_hour_time)
}

/// Returns `true` if the locale is recognized as a 12-hour time locale.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn is_12_hour_time_by_locale(locale: &str) -> bool {
    [
        "es-MX", "es-CO", "es-SV", "es-NI",
        "es-HN", // Mexico, Colombia, El Salvador, Nicaragua, Honduras
        "en-US", "en-CA", "en-AU", "en-NZ", // U.S, Canada, Australia, New Zealand
        "ar-SA", "ar-EG", "ar-JO", // Saudi Arabia, Egypt, Jordan
        "en-IN", "hi-IN", // India, Hindu
        "en-PK", "ur-PK", // Pakistan, Urdu
        "en-PH", "fil-PH", // Philippines, Filipino
        "bn-BD", "ccp-BD", // Bangladesh, Chakma
        "en-IE", "ga-IE", // Ireland, Irish
        "en-MY", "ms-MY", // Malaysia, Malay
    ]
    .contains(&locale)
}

#[cfg(target_os = "macos")]
mod macos {
    use core_foundation::base::TCFType;
    use core_foundation::date::CFAbsoluteTime;
    use core_foundation::string::CFString;
    use core_foundation_sys::date_formatter::CFDateFormatterCreateStringWithAbsoluteTime;
    use core_foundation_sys::date_formatter::CFDateFormatterRef;
    use core_foundation_sys::locale::CFLocaleRef;
    use core_foundation_sys::{
        base::kCFAllocatorDefault,
        date_formatter::{
            CFDateFormatterCreate, kCFDateFormatterMediumStyle, kCFDateFormatterNoStyle,
            kCFDateFormatterShortStyle,
        },
        locale::CFLocaleCopyCurrent,
    };

    pub fn format_time(timestamp: &time::OffsetDateTime) -> String {
        format_with_date_formatter(timestamp, TIME_FORMATTER.with(|f| *f))
    }

    pub fn format_date(timestamp: &time::OffsetDateTime) -> String {
        format_with_date_formatter(timestamp, DATE_FORMATTER.with(|f| *f))
    }

    pub fn format_date_medium(timestamp: &time::OffsetDateTime) -> String {
        format_with_date_formatter(timestamp, MEDIUM_DATE_FORMATTER.with(|f| *f))
    }

    fn format_with_date_formatter(
        timestamp: &time::OffsetDateTime,
        fmt: CFDateFormatterRef,
    ) -> String {
        const UNIX_TO_CF_ABSOLUTE_TIME_OFFSET: i64 = 978307200;
        // Convert timestamp to macOS absolute time
        let timestamp_macos = timestamp.unix_timestamp() - UNIX_TO_CF_ABSOLUTE_TIME_OFFSET;
        let cf_absolute_time = timestamp_macos as CFAbsoluteTime;
        let allocator = unsafe { kCFAllocatorDefault };
        let s = unsafe {
            CFDateFormatterCreateStringWithAbsoluteTime(allocator, fmt, cf_absolute_time)
        };
        unsafe { CFString::wrap_under_create_rule(s) }.to_string()
    }

    thread_local! {
        static CURRENT_LOCALE: CFLocaleRef = unsafe { CFLocaleCopyCurrent() };
        static TIME_FORMATTER: CFDateFormatterRef = {
            let allocator = unsafe { kCFAllocatorDefault };
            unsafe {
                CFDateFormatterCreate(
                    allocator,
                    CURRENT_LOCALE.with(|locale| *locale),
                    kCFDateFormatterNoStyle,
                    kCFDateFormatterShortStyle,
                )
            }
        };
        static DATE_FORMATTER: CFDateFormatterRef = {
            let allocator = unsafe { kCFAllocatorDefault };
            unsafe {
                CFDateFormatterCreate(
                    allocator,
                    CURRENT_LOCALE.with(|locale| *locale),
                    kCFDateFormatterShortStyle,
                    kCFDateFormatterNoStyle,
                )
            }
        };

        static MEDIUM_DATE_FORMATTER: CFDateFormatterRef = {
            let allocator = unsafe { kCFAllocatorDefault };
            unsafe {
                CFDateFormatterCreate(
                    allocator,
                    CURRENT_LOCALE.with(|locale| *locale),
                    kCFDateFormatterMediumStyle,
                    kCFDateFormatterNoStyle,
                )
            }
        };
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use std::sync::LazyLock;

    use windows::Globalization::DateTimeFormatting::DateTimeFormatter;

    static TIME_FORMATTER: LazyLock<Option<DateTimeFormatter>> =
        LazyLock::new(|| DateTimeFormatter::ShortTime().ok());
    static DATE_FORMATTER: LazyLock<Option<DateTimeFormatter>> =
        LazyLock::new(|| DateTimeFormatter::ShortDate().ok());
    static MEDIUM_DATE_FORMATTER: LazyLock<Option<DateTimeFormatter>> = LazyLock::new(|| {
        DateTimeFormatter::CreateDateTimeFormatter(windows::core::h!(
            "month.abbreviated day year.full"
        ))
        .ok()
    });

    pub fn format_time(timestamp: &time::OffsetDateTime) -> String {
        format_with_formatter(TIME_FORMATTER.as_ref(), timestamp, true)
    }

    pub fn format_date(timestamp: &time::OffsetDateTime) -> String {
        format_with_formatter(DATE_FORMATTER.as_ref(), timestamp, false)
    }

    pub fn format_date_medium(timestamp: &time::OffsetDateTime) -> String {
        format_with_formatter(MEDIUM_DATE_FORMATTER.as_ref(), timestamp, false)
    }

    fn format_with_formatter(
        formatter: Option<&DateTimeFormatter>,
        timestamp: &time::OffsetDateTime,
        is_time: bool,
    ) -> String {
        formatter
            .and_then(|formatter| formatter.Format(to_winrt_datetime(timestamp)).ok())
            .map(|hstring| hstring.to_string_lossy())
            .unwrap_or_else(|| {
                if is_time {
                    super::format_timestamp_naive_time(*timestamp, true)
                } else {
                    super::format_timestamp_naive_date_only(*timestamp, true)
                }
            })
    }

    fn to_winrt_datetime(timestamp: &time::OffsetDateTime) -> windows::Foundation::DateTime {
        // DateTime uses 100-nanosecond intervals since January 1, 1601 (UTC).
        const WINDOWS_EPOCH: time::OffsetDateTime = time::macros::datetime!(1601-01-01 0:00 UTC);
        let duration_since_winrt_epoch = *timestamp - WINDOWS_EPOCH;
        let universal_time = duration_since_winrt_epoch.whole_nanoseconds() / 100;

        windows::Foundation::DateTime {
            universal_time: universal_time as i64,
        }
    }
}

/// The unit tests live in a `*_tests.rs` file so `check file-size`,
/// which skips those, does not count them against this file.
#[cfg(test)]
#[path = "time_format_tests.rs"]
mod tests;
