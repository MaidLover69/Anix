//! The tray's "tomorrow" label across a year end.

use anix_lib::system::tray::is_next_day;

#[test]
fn the_day_after_december_31_is_january_1_of_the_next_year() {
    // 2026 (126) is not a leap year: Dec 31 is day 364.
    assert!(is_next_day((126, 364), (127, 0)));
    // 2028 (128) is a leap year: Dec 31 is day 365.
    assert!(is_next_day((128, 365), (129, 0)));
}

#[test]
fn an_ordinary_next_day_still_counts_and_other_days_do_not() {
    assert!(is_next_day((126, 10), (126, 11)));
    assert!(!is_next_day((126, 10), (126, 12)));
    assert!(!is_next_day((126, 364), (126, 0)));
    assert!(!is_next_day((128, 364), (129, 0)), "Dec 30 of a leap year");
}
