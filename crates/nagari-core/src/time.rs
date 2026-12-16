//! 양력 달력과 분 단위 시계.
//!
//! 외부 날짜 크레이트를 쓰지 않고 그레고리력 규칙(윤년 포함)을 직접 계산한다.

use std::fmt;

use serde::{Deserialize, Serialize};

/// 게임 시작 연도.
pub const START_YEAR: i32 = 2007;
/// 게임 시작 월.
pub const START_MONTH: u32 = 3;
/// 게임 시작 일.
pub const START_DAY: u32 = 1;
/// 게임 시작 시각(시).
pub const START_HOUR: u32 = 7;
/// 게임 시작 시각(분).
pub const START_MINUTE: u32 = 0;

/// 윤년 여부를 반환한다(그레고리력).
pub const fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// 해당 연·월의 일 수를 반환한다. 잘못된 월은 0을 돌려준다.
pub const fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap_year(year) {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// 계절.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

impl Season {
    /// 월(1~12)로부터 계절을 구한다.
    pub const fn from_month(month: u32) -> Self {
        match month {
            3..=5 => Season::Spring,
            6..=8 => Season::Summer,
            9..=11 => Season::Autumn,
            _ => Season::Winter,
        }
    }

    /// 화면 표시용 한국어 이름.
    pub const fn label(self) -> &'static str {
        match self {
            Season::Spring => "봄",
            Season::Summer => "여름",
            Season::Autumn => "가을",
            Season::Winter => "겨울",
        }
    }
}

/// 요일.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    /// 화면 표시용 한국어 이름.
    pub const fn label(self) -> &'static str {
        match self {
            Weekday::Monday => "월",
            Weekday::Tuesday => "화",
            Weekday::Wednesday => "수",
            Weekday::Thursday => "목",
            Weekday::Friday => "금",
            Weekday::Saturday => "토",
            Weekday::Sunday => "일",
        }
    }
}

/// 시각이 없는 날짜.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Date {
    /// 달력에 있는 날짜인지.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.day >= 1 && self.day <= days_in_month(self.year, self.month)
    }

    /// 며칠 뒤 날짜.
    #[must_use]
    pub fn add_days(self, days: u32) -> Self {
        let mut date = self;
        date.day += days;
        while date.day > days_in_month(date.year, date.month) {
            date.day -= days_in_month(date.year, date.month);
            date.month += 1;
            if date.month > 12 {
                date.month = 1;
                date.year += 1;
            }
        }
        date
    }

    /// 몇 달 뒤 같은 날. 그 달에 없는 날이면 말일로 당긴다.
    #[must_use]
    pub fn add_months(self, months: u32) -> Self {
        let index = self.month - 1 + months;
        let year = self.year + (index / 12) as i32;
        let month = index % 12 + 1;
        Self {
            year,
            month,
            day: self.day.min(days_in_month(year, month)),
        }
    }

    /// 연도를 뺀 화면 표시용 문자열. 예: `4월 5일`
    #[must_use]
    pub fn short_label(&self) -> String {
        format!("{}월 {}일", self.month, self.day)
    }

    /// 1970-01-01을 0으로 두고 센 일수.
    pub(crate) fn days_since_epoch(&self) -> i64 {
        // Howard Hinnant의 civil_from_days 역산.
        let year = if self.month <= 2 {
            self.year as i64 - 1
        } else {
            self.year as i64
        };
        let era = if year >= 0 { year } else { year - 399 } / 400;
        let year_of_era = year - era * 400;
        let month_prime = ((self.month as i64) + 9) % 12;
        let day_of_year = (153 * month_prime + 2) / 5 + self.day as i64 - 1;
        let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
        era * 146_097 + day_of_era - 719_468
    }

    /// 요일. 1970-01-01(목요일)을 기준으로 계산한다.
    pub fn weekday(&self) -> Weekday {
        const WEEKDAYS: [Weekday; 7] = [
            Weekday::Monday,
            Weekday::Tuesday,
            Weekday::Wednesday,
            Weekday::Thursday,
            Weekday::Friday,
            Weekday::Saturday,
            Weekday::Sunday,
        ];
        let index = (self.days_since_epoch() + 3).rem_euclid(7);
        WEEKDAYS[index as usize]
    }
}

/// 게임 내 날짜·시각. 최소 단위는 1분이다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GameDateTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

/// 날짜·시각 생성 오류.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeError {
    Month,
    Day,
    Hour,
    Minute,
}

impl fmt::Display for TimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TimeError::Month => write!(f, "월은 1~12 범위여야 한다"),
            TimeError::Day => write!(f, "일이 해당 월의 범위를 벗어났다"),
            TimeError::Hour => write!(f, "시는 0~23 범위여야 한다"),
            TimeError::Minute => write!(f, "분은 0~59 범위여야 한다"),
        }
    }
}

impl std::error::Error for TimeError {}

impl GameDateTime {
    /// 기본 시작 시각(2007-03-01 07:00).
    pub const fn start() -> Self {
        Self {
            year: START_YEAR,
            month: START_MONTH,
            day: START_DAY,
            hour: START_HOUR,
            minute: START_MINUTE,
        }
    }

    /// 값을 검증하고 생성한다.
    pub fn new(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> Result<Self, TimeError> {
        if !(1..=12).contains(&month) {
            return Err(TimeError::Month);
        }
        if day == 0 || day > days_in_month(year, month) {
            return Err(TimeError::Day);
        }
        if hour > 23 {
            return Err(TimeError::Hour);
        }
        if minute > 59 {
            return Err(TimeError::Minute);
        }
        Ok(Self {
            year,
            month,
            day,
            hour,
            minute,
        })
    }

    /// 분을 더한다. 달·연 경계를 넘으면 자동으로 넘어간다.
    pub fn advance_minutes(&mut self, minutes: u32) {
        self.minute += minutes;
        while self.minute >= 60 {
            self.minute -= 60;
            self.hour += 1;
        }
        while self.hour >= 24 {
            self.hour -= 24;
            self.day += 1;
        }
        while self.day > days_in_month(self.year, self.month) {
            self.day -= days_in_month(self.year, self.month);
            self.month += 1;
            if self.month > 12 {
                self.month = 1;
                self.year += 1;
            }
        }
    }

    /// 계절.
    pub const fn season(&self) -> Season {
        Season::from_month(self.month)
    }

    /// 자정 기준 경과 분(0~1439).
    pub const fn minute_of_day(&self) -> u32 {
        self.hour * 60 + self.minute
    }

    /// 시각을 뺀 날짜.
    pub const fn date(&self) -> Date {
        Date {
            year: self.year,
            month: self.month,
            day: self.day,
        }
    }

    /// 1970-01-01을 0으로 두고 센 일수.
    pub(crate) fn days_since_epoch(&self) -> i64 {
        self.date().days_since_epoch()
    }

    /// 요일.
    pub fn weekday(&self) -> Weekday {
        self.date().weekday()
    }

    /// 화면 표시용 날짜 문자열. 예: `2007년 3월 1일 (목)`
    pub fn date_label(&self) -> String {
        format!(
            "{}년 {}월 {}일 ({})",
            self.year,
            self.month,
            self.day,
            self.weekday().label()
        )
    }

    /// 화면 표시용 시각 문자열. 예: `07:00`
    pub fn time_label(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    /// 하루 전 날짜의 연·월·일. 시각은 보지 않는다.
    pub(crate) fn previous_date(&self) -> (i32, u32, u32) {
        if self.day > 1 {
            return (self.year, self.month, self.day - 1);
        }
        if self.month > 1 {
            let month = self.month - 1;
            return (self.year, month, days_in_month(self.year, month));
        }
        (self.year - 1, 12, 31)
    }
}

/// 자정 기준 분(0~1439)을 `HH:MM` 문자열로 바꾼다.
pub(crate) fn minute_label(minute_of_day: u32) -> String {
    format!("{:02}:{:02}", minute_of_day / 60, minute_of_day % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leap_year_rules() {
        assert!(is_leap_year(2008));
        assert!(!is_leap_year(2007));
        assert!(is_leap_year(2000));
        assert!(!is_leap_year(1900));
        assert_eq!(days_in_month(2007, 2), 28);
        assert_eq!(days_in_month(2008, 2), 29);
        assert_eq!(days_in_month(2007, 4), 30);
        assert_eq!(days_in_month(2007, 12), 31);
    }

    #[test]
    fn minute_rollover_crosses_month_and_year() {
        let mut dt = GameDateTime::new(2007, 3, 31, 23, 59).unwrap();
        dt.advance_minutes(1);
        assert_eq!(dt, GameDateTime::new(2007, 4, 1, 0, 0).unwrap());

        let mut dt = GameDateTime::new(2007, 12, 31, 23, 59).unwrap();
        dt.advance_minutes(1);
        assert_eq!(dt, GameDateTime::new(2008, 1, 1, 0, 0).unwrap());
    }

    #[test]
    fn february_29_2008_exists_and_rolls_over() {
        let mut dt = GameDateTime::new(2008, 2, 28, 23, 59).unwrap();
        dt.advance_minutes(1);
        assert_eq!(dt, GameDateTime::new(2008, 2, 29, 0, 0).unwrap());
        dt.advance_minutes(24 * 60);
        assert_eq!(dt, GameDateTime::new(2008, 3, 1, 0, 0).unwrap());
    }

    #[test]
    fn long_advance_accumulates_multiple_days() {
        let mut dt = GameDateTime::start();
        dt.advance_minutes(60 * 24 * 400);
        assert_eq!(dt, GameDateTime::new(2008, 4, 4, 7, 0).unwrap());
    }

    #[test]
    fn weekday_matches_known_dates() {
        assert_eq!(
            GameDateTime::new(2007, 3, 1, 7, 0).unwrap().weekday(),
            Weekday::Thursday
        );
        assert_eq!(
            GameDateTime::new(2000, 1, 1, 0, 0).unwrap().weekday(),
            Weekday::Saturday
        );
        assert_eq!(
            GameDateTime::new(2008, 2, 29, 12, 0).unwrap().weekday(),
            Weekday::Friday
        );
    }

    #[test]
    fn dates_add_days_and_months_across_boundaries() {
        let date = |year, month, day| Date { year, month, day };
        assert_eq!(date(2007, 12, 31).add_days(1), date(2008, 1, 1));
        assert_eq!(date(2008, 2, 28).add_days(1), date(2008, 2, 29));
        assert_eq!(date(2007, 3, 1).add_days(400), date(2008, 4, 4));
        assert_eq!(date(2007, 11, 30).add_months(3), date(2008, 2, 29));
        assert_eq!(date(2007, 12, 5).add_months(1), date(2008, 1, 5));
        assert!(date(2007, 12, 31) < date(2008, 1, 1));
        assert!(!date(2007, 2, 29).is_valid());
        assert!(!date(2007, 13, 1).is_valid());
        assert_eq!(date(2007, 5, 5).weekday(), Weekday::Saturday);
        assert_eq!(date(2007, 4, 5).short_label(), "4월 5일");
    }

    #[test]
    fn seasons_follow_month() {
        assert_eq!(Season::from_month(3), Season::Spring);
        assert_eq!(Season::from_month(6), Season::Summer);
        assert_eq!(Season::from_month(9), Season::Autumn);
        assert_eq!(Season::from_month(12), Season::Winter);
        assert_eq!(Season::from_month(1), Season::Winter);
        assert_eq!(GameDateTime::start().season().label(), "봄");
    }

    #[test]
    fn invalid_values_are_rejected() {
        assert_eq!(GameDateTime::new(2007, 13, 1, 0, 0), Err(TimeError::Month));
        assert_eq!(GameDateTime::new(2007, 2, 29, 0, 0), Err(TimeError::Day));
        assert_eq!(GameDateTime::new(2007, 3, 1, 24, 0), Err(TimeError::Hour));
        assert_eq!(GameDateTime::new(2007, 3, 1, 0, 60), Err(TimeError::Minute));
    }

    #[test]
    fn display_labels_are_korean() {
        let dt = GameDateTime::start();
        assert_eq!(dt.date_label(), "2007년 3월 1일 (목)");
        assert_eq!(dt.time_label(), "07:00");
        assert_eq!(dt.minute_of_day(), 7 * 60);
    }
}
