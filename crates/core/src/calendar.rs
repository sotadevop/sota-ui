//! Days and months for the calendar panel.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Day {
    pub year: i32,
    /// 1 to 12.
    pub month: u32,
    /// 1 to 31.
    pub day: u32,
}

pub fn is_leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

pub fn days_in(year: i32, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// 0 is Monday, 6 is Sunday. (Sakamoto's method.)
pub fn weekday(d: Day) -> u32 {
    const SHIFT: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if d.month < 3 { d.year - 1 } else { d.year };
    let sunday_first = (y + y / 4 - y / 100 + y / 400 + SHIFT[d.month as usize - 1] + d.day as i32).rem_euclid(7);
    (sunday_first as u32 + 6) % 7
}

/// The month `by` months later (or earlier).
pub fn shift(year: i32, month: u32, by: i32) -> (i32, u32) {
    let all = year * 12 + month as i32 - 1 + by;
    (all.div_euclid(12), all.rem_euclid(12) as u32 + 1)
}

/// Six weeks that contain the whole month. `first` is the weekday the week starts with.
pub fn page(year: i32, month: u32, first: u32) -> [Day; 42] {
    let before = (weekday(Day { year, month, day: 1 }) + 7 - first % 7) % 7;
    let (last_year, last_month) = shift(year, month, -1);
    let (next_year, next_month) = shift(year, month, 1);
    let here = days_in(year, month);
    std::array::from_fn(|i| {
        let i = i as u32;
        if i < before {
            Day { year: last_year, month: last_month, day: days_in(last_year, last_month) - before + 1 + i }
        } else if i < before + here {
            Day { year, month, day: i - before + 1 }
        } else {
            Day { year: next_year, month: next_month, day: i - before - here + 1 }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn day(year: i32, month: u32, day: u32) -> Day {
        Day { year, month, day }
    }

    #[test]
    fn weekdays() {
        assert_eq!(weekday(day(2026, 12, 27)), 6); // a Sunday
        assert_eq!(weekday(day(2024, 2, 29)), 3);
        assert_eq!(weekday(day(2000, 1, 1)), 5);
    }

    #[test]
    fn months() {
        assert_eq!(shift(2026, 12, 1), (2027, 1));
        assert_eq!(shift(2026, 1, -1), (2025, 12));
        assert_eq!(shift(2026, 1, -13), (2024, 12));
        assert_eq!((days_in(2024, 2), days_in(2100, 2), days_in(2000, 2)), (29, 28, 29));
    }

    #[test]
    fn pages_are_without_gaps() {
        for first in [0, 6] {
            for m in 0..36 {
                let (y, m) = shift(2025, 1, m);
                let p = page(y, m, first);
                assert_eq!(weekday(p[0]), first);
                assert!(p.contains(&day(y, m, 1)) && p.contains(&day(y, m, days_in(y, m))));
                assert!(p.windows(2).all(|d| d[0] < d[1] && (weekday(d[0]) + 1) % 7 == weekday(d[1])));
            }
        }
    }
}
