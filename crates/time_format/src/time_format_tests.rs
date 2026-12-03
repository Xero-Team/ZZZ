use super::*;

#[test]
fn test_format_date() {
    let reference = create_offset_datetime(1990, 4, 12, 10, 30, 0);

    // Test with same date (today)
    let timestamp_today = create_offset_datetime(1990, 4, 12, 9, 30, 0);
    assert_eq!(format_date(timestamp_today, reference, true), "Today");

    // Test with previous day (yesterday)
    let timestamp_yesterday = create_offset_datetime(1990, 4, 11, 9, 30, 0);
    assert_eq!(
        format_date(timestamp_yesterday, reference, true),
        "Yesterday"
    );

    // Test with other date
    let timestamp_other = create_offset_datetime(1990, 4, 10, 9, 30, 0);
    let result = format_date(timestamp_other, reference, true);
    assert!(!result.is_empty());
    assert_ne!(result, "Today");
    assert_ne!(result, "Yesterday");
}

#[test]
fn test_format_time() {
    let timestamp = create_offset_datetime(1990, 4, 12, 9, 30, 0);

    // We can't assert the exact output as it depends on the platform and locale
    // But we can at least confirm it doesn't panic and returns a non-empty string
    let result = format_time(timestamp);
    assert!(!result.is_empty());
}

#[test]
fn test_format_date_medium() {
    let reference = create_offset_datetime(1990, 4, 12, 10, 30, 0);
    let timestamp = create_offset_datetime(1990, 4, 12, 9, 30, 0);

    // Test with enhanced formatting (today)
    let result_enhanced = format_date_medium(timestamp, reference, true);
    assert_eq!(result_enhanced, "Today");

    // Test with standard formatting
    let result_standard = format_date_medium(timestamp, reference, false);
    assert!(!result_standard.is_empty());

    // Test yesterday with enhanced formatting
    let timestamp_yesterday = create_offset_datetime(1990, 4, 11, 9, 30, 0);
    let result_yesterday = format_date_medium(timestamp_yesterday, reference, true);
    assert_eq!(result_yesterday, "Yesterday");

    // Test other date with enhanced formatting
    let timestamp_other = create_offset_datetime(1990, 4, 10, 9, 30, 0);
    let result_other = format_date_medium(timestamp_other, reference, true);
    assert!(!result_other.is_empty());
    assert_ne!(result_other, "Today");
    assert_ne!(result_other, "Yesterday");
}

#[test]
fn test_format_absolute_time() {
    let timestamp = create_offset_datetime(1990, 4, 12, 9, 30, 0);

    // We can't assert the exact output as it depends on the platform and locale
    // But we can at least confirm it doesn't panic and returns a non-empty string
    let result = format_absolute_time(timestamp);
    assert!(!result.is_empty());
}

#[test]
fn test_format_absolute_date() {
    let reference = create_offset_datetime(1990, 4, 12, 10, 30, 0);

    // Test with same date (today)
    let timestamp_today = create_offset_datetime(1990, 4, 12, 9, 30, 0);
    assert_eq!(
        format_absolute_date(timestamp_today, reference, true),
        "Today"
    );

    // Test with previous day (yesterday)
    let timestamp_yesterday = create_offset_datetime(1990, 4, 11, 9, 30, 0);
    assert_eq!(
        format_absolute_date(timestamp_yesterday, reference, true),
        "Yesterday"
    );

    // Test with other date
    let timestamp_other = create_offset_datetime(1990, 4, 10, 9, 30, 0);
    let result = format_absolute_date(timestamp_other, reference, true);
    assert!(!result.is_empty());
    assert_ne!(result, "Today");
    assert_ne!(result, "Yesterday");
}

#[test]
fn test_format_absolute_date_medium() {
    let reference = create_offset_datetime(1990, 4, 12, 10, 30, 0);
    let timestamp = create_offset_datetime(1990, 4, 12, 9, 30, 0);

    // Test with enhanced formatting (today)
    let result_enhanced = format_absolute_date_medium(timestamp, reference, true);
    assert_eq!(result_enhanced, "Today");

    // Test with standard formatting
    let result_standard = format_absolute_date_medium(timestamp, reference, false);
    assert!(!result_standard.is_empty());

    // Test yesterday with enhanced formatting
    let timestamp_yesterday = create_offset_datetime(1990, 4, 11, 9, 30, 0);
    let result_yesterday = format_absolute_date_medium(timestamp_yesterday, reference, true);
    assert_eq!(result_yesterday, "Yesterday");
}

#[test]
fn test_format_timestamp_naive_time() {
    let timestamp = create_offset_datetime(1990, 4, 12, 9, 30, 0);
    assert_eq!(format_timestamp_naive_time(timestamp, true), "9:30 AM");
    assert_eq!(format_timestamp_naive_time(timestamp, false), "09:30");

    let timestamp_pm = create_offset_datetime(1990, 4, 12, 15, 45, 0);
    assert_eq!(format_timestamp_naive_time(timestamp_pm, true), "3:45 PM");
    assert_eq!(format_timestamp_naive_time(timestamp_pm, false), "15:45");
}

#[test]
fn test_format_24_hour_time() {
    let reference = create_offset_datetime(1990, 4, 12, 16, 45, 0);
    let timestamp = create_offset_datetime(1990, 4, 12, 15, 30, 0);

    assert_eq!(
        format_timestamp_naive(timestamp, reference, false),
        "Today at 15:30"
    );
}

#[test]
fn test_format_today() {
    let reference = create_offset_datetime(1990, 4, 12, 16, 45, 0);
    let timestamp = create_offset_datetime(1990, 4, 12, 15, 30, 0);

    assert_eq!(
        format_timestamp_naive(timestamp, reference, true),
        "Today at 3:30 PM"
    );
}

#[test]
fn test_format_yesterday() {
    let reference = create_offset_datetime(1990, 4, 12, 10, 30, 0);
    let timestamp = create_offset_datetime(1990, 4, 11, 9, 0, 0);

    assert_eq!(
        format_timestamp_naive(timestamp, reference, true),
        "Yesterday at 9:00 AM"
    );
}

#[test]
fn test_format_yesterday_less_than_24_hours_ago() {
    let reference = create_offset_datetime(1990, 4, 12, 19, 59, 0);
    let timestamp = create_offset_datetime(1990, 4, 11, 20, 0, 0);

    assert_eq!(
        format_timestamp_naive(timestamp, reference, true),
        "Yesterday at 8:00 PM"
    );
}

#[test]
fn test_format_yesterday_more_than_24_hours_ago() {
    let reference = create_offset_datetime(1990, 4, 12, 19, 59, 0);
    let timestamp = create_offset_datetime(1990, 4, 11, 18, 0, 0);

    assert_eq!(
        format_timestamp_naive(timestamp, reference, true),
        "Yesterday at 6:00 PM"
    );
}

#[test]
fn test_format_yesterday_over_midnight() {
    let reference = create_offset_datetime(1990, 4, 12, 0, 5, 0);
    let timestamp = create_offset_datetime(1990, 4, 11, 23, 55, 0);

    assert_eq!(
        format_timestamp_naive(timestamp, reference, true),
        "Yesterday at 11:55 PM"
    );
}

#[test]
fn test_format_yesterday_over_month() {
    let reference = create_offset_datetime(1990, 4, 2, 9, 0, 0);
    let timestamp = create_offset_datetime(1990, 4, 1, 20, 0, 0);

    assert_eq!(
        format_timestamp_naive(timestamp, reference, true),
        "Yesterday at 8:00 PM"
    );
}

#[test]
fn test_format_before_yesterday() {
    let reference = create_offset_datetime(1990, 4, 12, 10, 30, 0);
    let timestamp = create_offset_datetime(1990, 4, 10, 20, 20, 0);

    assert_eq!(
        format_timestamp_naive(timestamp, reference, true),
        "04/10/1990 8:20 PM"
    );
}

#[test]
fn test_relative_format_minutes() {
    let reference = create_offset_datetime(1990, 4, 12, 23, 0, 0);
    let mut current_timestamp = reference;

    let mut next_minute = || {
        current_timestamp = if current_timestamp.minute() == 0 {
            current_timestamp
                .replace_hour(current_timestamp.hour() - 1)
                .unwrap()
                .replace_minute(59)
                .unwrap()
        } else {
            current_timestamp
                .replace_minute(current_timestamp.minute() - 1)
                .unwrap()
        };
        current_timestamp
    };

    assert_eq!(
        format_relative_time(reference, reference),
        Some("Just now".to_owned())
    );

    assert_eq!(
        format_relative_time(next_minute(), reference),
        Some("1 minute ago".to_owned())
    );

    for i in 2..=59 {
        assert_eq!(
            format_relative_time(next_minute(), reference),
            Some(format!("{} minutes ago", i))
        );
    }

    assert_eq!(
        format_relative_time(next_minute(), reference),
        Some("1 hour ago".to_owned())
    );
}

#[test]
fn test_relative_format_hours() {
    let reference = create_offset_datetime(1990, 4, 12, 23, 0, 0);
    let mut current_timestamp = reference;

    let mut next_hour = || {
        current_timestamp = if current_timestamp.hour() == 0 {
            let date = current_timestamp.date().previous_day().unwrap();
            current_timestamp.replace_date(date)
        } else {
            current_timestamp
                .replace_hour(current_timestamp.hour() - 1)
                .unwrap()
        };
        current_timestamp
    };

    assert_eq!(
        format_relative_time(next_hour(), reference),
        Some("1 hour ago".to_owned())
    );

    for i in 2..=23 {
        assert_eq!(
            format_relative_time(next_hour(), reference),
            Some(format!("{} hours ago", i))
        );
    }

    assert_eq!(format_relative_time(next_hour(), reference), None);
}

#[test]
fn test_relative_format_days() {
    let reference = create_offset_datetime(1990, 4, 12, 23, 0, 0);
    let mut current_timestamp = reference;

    let mut next_day = || {
        let date = current_timestamp.date().previous_day().unwrap();
        current_timestamp = current_timestamp.replace_date(date);
        current_timestamp
    };

    assert_eq!(
        format_relative_date(reference, reference),
        "Today".to_owned()
    );

    assert_eq!(
        format_relative_date(next_day(), reference),
        "Yesterday".to_owned()
    );

    for i in 2..=6 {
        assert_eq!(
            format_relative_date(next_day(), reference),
            format!("{} days ago", i)
        );
    }

    assert_eq!(format_relative_date(next_day(), reference), "1 week ago");
}

#[test]
fn test_relative_format_weeks() {
    let reference = create_offset_datetime(1990, 4, 12, 23, 0, 0);
    let mut current_timestamp = reference;

    let mut next_week = || {
        for _ in 0..7 {
            let date = current_timestamp.date().previous_day().unwrap();
            current_timestamp = current_timestamp.replace_date(date);
        }
        current_timestamp
    };

    assert_eq!(
        format_relative_date(next_week(), reference),
        "1 week ago".to_owned()
    );

    for i in 2..=4 {
        assert_eq!(
            format_relative_date(next_week(), reference),
            format!("{} weeks ago", i)
        );
    }

    assert_eq!(format_relative_date(next_week(), reference), "1 month ago");
}

#[test]
fn test_relative_format_months() {
    let reference = create_offset_datetime(1990, 4, 12, 23, 0, 0);
    let mut current_timestamp = reference;

    let mut next_month = || {
        if current_timestamp.month() == time::Month::January {
            current_timestamp = current_timestamp
                .replace_month(time::Month::December)
                .unwrap()
                .replace_year(current_timestamp.year() - 1)
                .unwrap();
        } else {
            current_timestamp = current_timestamp
                .replace_month(current_timestamp.month().previous())
                .unwrap();
        }
        current_timestamp
    };

    assert_eq!(
        format_relative_date(next_month(), reference),
        "4 weeks ago".to_owned()
    );

    for i in 2..=11 {
        assert_eq!(
            format_relative_date(next_month(), reference),
            format!("{} months ago", i)
        );
    }

    assert_eq!(format_relative_date(next_month(), reference), "1 year ago");
}

#[test]
fn test_relative_format_years() {
    let reference = create_offset_datetime(1990, 4, 12, 23, 0, 0);

    // 12 months (exactly 1 year, no remainder)
    assert_eq!(
        format_relative_date(create_offset_datetime(1989, 4, 12, 23, 0, 0), reference),
        "1 year ago"
    );

    // 13 months
    assert_eq!(
        format_relative_date(create_offset_datetime(1989, 3, 12, 23, 0, 0), reference),
        "1 year, 1 month ago"
    );

    // 22 months
    assert_eq!(
        format_relative_date(create_offset_datetime(1988, 6, 12, 23, 0, 0), reference),
        "1 year, 10 months ago"
    );

    // 23 months
    assert_eq!(
        format_relative_date(create_offset_datetime(1988, 5, 12, 23, 0, 0), reference),
        "1 year, 11 months ago"
    );

    // 24 months (exactly 2 years, no remainder)
    assert_eq!(
        format_relative_date(create_offset_datetime(1988, 4, 12, 23, 0, 0), reference),
        "2 years ago"
    );

    // 25 months
    assert_eq!(
        format_relative_date(create_offset_datetime(1988, 3, 12, 23, 0, 0), reference),
        "2 years, 1 month ago"
    );

    // 35 months
    assert_eq!(
        format_relative_date(create_offset_datetime(1987, 5, 12, 23, 0, 0), reference),
        "2 years, 11 months ago"
    );

    // 36 months (exactly 3 years, no remainder)
    assert_eq!(
        format_relative_date(create_offset_datetime(1987, 4, 12, 23, 0, 0), reference),
        "3 years ago"
    );

    // 37 months
    assert_eq!(
        format_relative_date(create_offset_datetime(1987, 3, 12, 23, 0, 0), reference),
        "3 years, 1 month ago"
    );

    // 59 months
    assert_eq!(
        format_relative_date(create_offset_datetime(1985, 5, 12, 23, 0, 0), reference),
        "4 years, 11 months ago"
    );

    // 60 months
    assert_eq!(
        format_relative_date(create_offset_datetime(1985, 4, 12, 23, 0, 0), reference),
        "5 years ago"
    );

    // 65 months
    assert_eq!(
        format_relative_date(create_offset_datetime(1984, 11, 12, 23, 0, 0), reference),
        "5 years ago"
    );

    // 66 months
    assert_eq!(
        format_relative_date(create_offset_datetime(1984, 10, 12, 23, 0, 0), reference),
        "6 years ago"
    );

    // 120 months
    assert_eq!(
        format_relative_date(create_offset_datetime(1980, 4, 12, 23, 0, 0), reference),
        "10 years ago"
    );
}

#[test]
fn test_calculate_month_difference() {
    let reference = create_offset_datetime(1990, 4, 12, 23, 0, 0);

    assert_eq!(calculate_month_difference(reference, reference), 0);

    assert_eq!(
        calculate_month_difference(create_offset_datetime(1990, 1, 12, 23, 0, 0), reference),
        3
    );

    assert_eq!(
        calculate_month_difference(create_offset_datetime(1989, 11, 12, 23, 0, 0), reference),
        5
    );

    assert_eq!(
        calculate_month_difference(create_offset_datetime(1989, 4, 12, 23, 0, 0), reference),
        12
    );

    assert_eq!(
        calculate_month_difference(create_offset_datetime(1989, 3, 12, 23, 0, 0), reference),
        13
    );

    assert_eq!(
        calculate_month_difference(create_offset_datetime(1987, 5, 12, 23, 0, 0), reference),
        35
    );

    assert_eq!(
        calculate_month_difference(create_offset_datetime(1987, 4, 12, 23, 0, 0), reference),
        36
    );

    assert_eq!(
        calculate_month_difference(create_offset_datetime(1987, 3, 12, 23, 0, 0), reference),
        37
    );
}

#[test]
fn test_format_compound_year_month() {
    assert_eq!(format_compound_year_month(12), "1 year ago");
    assert_eq!(format_compound_year_month(13), "1 year, 1 month ago");
    assert_eq!(format_compound_year_month(26), "2 years, 2 months ago");
}

#[test]
fn test_format_timestamp_naive_time_handles_midnight_and_noon() {
    let midnight = create_offset_datetime(1990, 4, 12, 0, 5, 0);
    let noon = create_offset_datetime(1990, 4, 12, 12, 0, 0);

    assert_eq!(format_timestamp_naive_time(midnight, true), "12:05 AM");
    assert_eq!(format_timestamp_naive_time(midnight, false), "00:05");
    assert_eq!(format_timestamp_naive_time(noon, true), "12:00 PM");
    assert_eq!(format_timestamp_naive_time(noon, false), "12:00");
}

#[test]
fn test_format_local_timestamp_relative_dispatch() {
    let reference = create_offset_datetime(1990, 4, 12, 23, 0, 0);
    let timestamp = create_offset_datetime(1990, 4, 12, 22, 58, 0);

    assert_eq!(
        format_local_timestamp(timestamp, reference, TimestampFormat::Relative),
        "2 minutes ago"
    );
}

#[test]
fn relative_formats_tolerate_a_timestamp_ahead_of_the_reference() {
    let reference = create_offset_datetime(1990, 4, 12, 23, 0, 0);
    // Same year, later month: the month arithmetic used to subtract the
    // larger month from the smaller one and underflow.
    let timestamp = create_offset_datetime(1990, 5, 12, 23, 0, 0);

    assert_eq!(format_relative_date(timestamp, reference), "Today");
    assert_eq!(
        format_local_timestamp(timestamp, reference, TimestampFormat::Relative),
        "Today"
    );

    // A later year takes the `year_diff` branch instead.
    let timestamp = create_offset_datetime(1991, 1, 12, 23, 0, 0);
    assert_eq!(format_relative_date(timestamp, reference), "Today");
    assert_eq!(calculate_month_difference(timestamp, reference), 0);
}

#[test]
fn format_timestamp_naive_renders_a_date_without_a_relative_day_label() {
    let reference = create_offset_datetime(1990, 4, 20, 10, 0, 0);
    let timestamp = create_offset_datetime(1990, 4, 10, 20, 20, 0);

    assert_eq!(
        format_timestamp_naive(timestamp, reference, true),
        "04/10/1990 8:20 PM"
    );
}

fn test_timezone() -> UtcOffset {
    UtcOffset::from_hms(0, 0, 0).expect("Valid timezone offset")
}

fn create_offset_datetime(
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
) -> OffsetDateTime {
    let date =
        time::Date::from_calendar_date(year, time::Month::try_from(month).unwrap(), day).unwrap();
    let time = time::Time::from_hms(hour, minute, second).unwrap();
    let date = date.with_time(time).assume_utc(); // Assume UTC for simplicity
    date.to_offset(test_timezone())
}
