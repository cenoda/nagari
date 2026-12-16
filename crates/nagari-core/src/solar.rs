//! 절기 기반 일출·일몰 시각과 낮·밤 판정.
//!
//! `content/solar_terms.json`의 24개 앵커 사이를 실제 달력 날짜로 보간한다.
//! 낮·밤, 생체리듬, 수면, 밤 도둑 판정의 기준 시각을 여기서 정한다.

use serde::Deserialize;

use crate::time::{GameDateTime, days_in_month, is_leap_year};

/// 하루의 분 수.
const MINUTES_PER_DAY: u32 = 1440;

/// 절기 앵커 한 줄.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SolarTerm {
    pub name: String,
    pub month: u32,
    pub day: u32,
    pub sunrise_minute: u32,
    pub sunset_minute: u32,
}

/// 검증된 24절기 표. 달력 순서대로 정렬되어 있다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SolarTerms {
    terms: Vec<SolarTerm>,
}

impl SolarTerms {
    /// 24개 앵커를 검증하고 만든다.
    ///
    /// 이름은 비어 있지 않고 서로 달라야 하며, 날짜는 평년 기준 유효하고
    /// 주어진 순서대로 엄격히 증가해야 한다. 시각은
    /// `0 <= 일출 < 일몰 < 1440`을 만족해야 한다.
    pub fn new(terms: Vec<SolarTerm>) -> Result<Self, String> {
        if terms.len() != 24 {
            return Err(format!("절기는 24개여야 한다: {}개", terms.len()));
        }
        // 평년(2007년) 기준으로 날짜 유효성을 본다. 2월 29일은 앵커가 될 수 없다.
        const COMMON_YEAR: i32 = 2007;
        debug_assert!(!is_leap_year(COMMON_YEAR));
        let mut names = std::collections::BTreeSet::new();
        let mut previous: Option<(u32, u32)> = None;
        for term in &terms {
            if term.name.trim().is_empty() {
                return Err("절기 이름이 비어 있다".to_string());
            }
            if !names.insert(term.name.clone()) {
                return Err(format!("중복된 절기 이름: {}", term.name));
            }
            if !(1..=12).contains(&term.month)
                || term.day == 0
                || term.day > days_in_month(COMMON_YEAR, term.month)
            {
                return Err(format!(
                    "절기 '{}'의 날짜가 올바르지 않다: {}월 {}일",
                    term.name, term.month, term.day
                ));
            }
            if term.sunrise_minute >= term.sunset_minute || term.sunset_minute >= MINUTES_PER_DAY {
                return Err(format!(
                    "절기 '{}'의 일출·일몰 시각이 올바르지 않다: {}~{}",
                    term.name, term.sunrise_minute, term.sunset_minute
                ));
            }
            let date = (term.month, term.day);
            if let Some(prev) = previous
                && date <= prev
            {
                return Err(format!(
                    "절기 날짜가 달력 순서대로 늘어나지 않는다: {}",
                    term.name
                ));
            }
            previous = Some(date);
        }
        Ok(Self { terms })
    }

    /// 앵커 목록.
    pub fn terms(&self) -> &[SolarTerm] {
        &self.terms
    }

    /// 해당 날짜의 일출·일몰 시각(자정 기준 분).
    ///
    /// 이웃한 두 앵커 A·B 사이를 실제 달력 날짜 수로 보간한다.
    /// `((D-d)*A + d*B)/D`를 버림하며, 윤일과 연 경계를 모두 센다.
    /// 앵커 날짜 당일에는 그 앵커 값을 그대로 돌려준다.
    pub fn sun_times(&self, date: &GameDateTime) -> (u32, u32) {
        let target = date.days_since_epoch();
        // 목표 날짜를 사이에 두는 앵커를 찾기 위해 앞뒤 해까지 펼친다.
        let mut anchors: Vec<(i64, &SolarTerm)> = Vec::with_capacity(72);
        for year in [date.year - 1, date.year, date.year + 1] {
            for term in &self.terms {
                let day = GameDateTime {
                    year,
                    month: term.month,
                    day: term.day,
                    hour: 0,
                    minute: 0,
                };
                anchors.push((day.days_since_epoch(), term));
            }
        }
        anchors.sort_by_key(|(ordinal, _)| *ordinal);
        let mut before = &anchors[0];
        let mut after = &anchors[anchors.len() - 1];
        for candidate in &anchors {
            if candidate.0 <= target {
                before = candidate;
            }
            if candidate.0 > target {
                after = candidate;
                break;
            }
        }
        let span = (after.0 - before.0).max(1) as u32;
        let elapsed = (target - before.0).max(0) as u32;
        let blend = |a: u32, b: u32| ((span - elapsed) * a + elapsed * b) / span;
        (
            blend(before.1.sunrise_minute, after.1.sunrise_minute),
            blend(before.1.sunset_minute, after.1.sunset_minute),
        )
    }

    /// 낮인지. 낮은 [일출, 일몰) 구간이다.
    pub fn is_day(&self, clock: &GameDateTime) -> bool {
        let (sunrise, sunset) = self.sun_times(clock);
        let minute = clock.minute_of_day();
        sunrise <= minute && minute < sunset
    }

    /// 밤인지. 밤은 일몰부터 다음 일출까지다.
    pub fn is_night(&self, clock: &GameDateTime) -> bool {
        !self.is_day(clock)
    }

    /// 일출 시점에 끝난 바로 앞 밤의 전체 길이(분).
    ///
    /// 어제 일몰부터 오늘 일출까지를 센다. 도난 판정의 분모에 쓴다.
    pub fn preceding_night_length(&self, at_sunrise: &GameDateTime) -> u32 {
        let (sunrise, _) = self.sun_times(at_sunrise);
        let (year, month, day) = at_sunrise.previous_date();
        let yesterday = GameDateTime {
            year,
            month,
            day,
            hour: 0,
            minute: 0,
        };
        let (_, sunset) = self.sun_times(&yesterday);
        MINUTES_PER_DAY - sunset + sunrise
    }

    /// 밤이 시작된 뒤 해당 시각까지 흐른 분. 낮이면 `None`이다.
    ///
    /// 세이브의 밤 부재 시간이 말이 되는지 검사하는 데 쓴다.
    pub fn elapsed_night_minutes(&self, clock: &GameDateTime) -> Option<u32> {
        if self.is_day(clock) {
            return None;
        }
        let minute = clock.minute_of_day();
        let (_, sunset_today) = self.sun_times(clock);
        if minute >= sunset_today {
            return Some(minute - sunset_today);
        }
        let (year, month, day) = clock.previous_date();
        let yesterday = GameDateTime {
            year,
            month,
            day,
            hour: 0,
            minute: 0,
        };
        let (_, sunset) = self.sun_times(&yesterday);
        Some(MINUTES_PER_DAY - sunset + minute)
    }
}

/// 테스트용 절기 JSON. 매월 1일·15일 앵커 24개로 유효한 표를 만든다.
#[cfg(test)]
pub fn test_json() -> String {
    use std::fmt::Write;
    let mut rows = String::new();
    for month in 1..=12u32 {
        for (day, name) in [(1, "초순"), (15, "중순")] {
            let _ = write!(
                rows,
                "{{\"name\": \"{month}월 {name}\", \"month\": {month}, \
                 \"day\": {day}, \"sunrise_minute\": 360, \"sunset_minute\": 1080}},",
            );
        }
    }
    rows.pop();
    format!("{{\"terms\": [{rows}]}}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real_terms() -> SolarTerms {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/solar_terms.json");
        let json = std::fs::read_to_string(&path).expect("content/solar_terms.json을 읽어야 한다");
        let file: SolarTermsFile =
            serde_json::from_str(&json).expect("절기 JSON이 해석되어야 한다");
        SolarTerms::new(file.terms).expect("실제 절기 표가 검증을 통과해야 한다")
    }

    #[derive(Deserialize)]
    struct SolarTermsFile {
        terms: Vec<SolarTerm>,
    }

    #[test]
    fn anchors_match_the_table_exactly() {
        let solar = real_terms();
        // (월, 일, 일출, 일몰)
        for (month, day, rise_h, rise_m, set_h, set_m) in [
            (1, 6, 7, 35, 17, 15),
            (2, 19, 7, 0, 18, 0),
            (3, 21, 6, 20, 18, 30),
            (6, 21, 5, 0, 19, 40),
            (12, 22, 7, 30, 17, 5),
        ] {
            let date = GameDateTime::new(2007, month, day, 12, 0).unwrap();
            assert_eq!(
                solar.sun_times(&date),
                (rise_h * 60 + rise_m, set_h * 60 + set_m),
                "{month}월 {day}일 앵커가 표와 같아야 한다"
            );
        }
    }

    #[test]
    fn interpolation_blends_both_clocks_with_floor() {
        let solar = real_terms();
        // 1월 6일(455~1035)과 1월 20일(450~1050) 사이 1월 13일은 정확히 중간이다.
        let mid = GameDateTime::new(2007, 1, 13, 12, 0).unwrap();
        assert_eq!(solar.sun_times(&mid), (452, 1042));
        // 줄어드는 일출 시각(1월 6일 455 → 1월 20일 450)도 같은 식으로 섞인다.
        let early = GameDateTime::new(2007, 1, 7, 12, 0).unwrap();
        // ((14-1)*455 + 1*450)/14 = 454.xxx → 454
        assert_eq!(solar.sun_times(&early).0, 454);
    }

    #[test]
    fn february_29_and_year_boundary_interpolate() {
        let solar = real_terms();
        // 2008년 2월 29일은 2월 19일과 3월 6일 앵커 사이 10일째(전체 16일)다.
        let leap = GameDateTime::new(2008, 2, 29, 12, 0).unwrap();
        let (rise, set) = solar.sun_times(&leap);
        // 일출: ((16-10)*420 + 10*400)/16 = 407.5 → 407
        // 일몰: ((16-10)*1080 + 10*1095)/16 = 1089.xxx → 1089
        assert_eq!((rise, set), (407, 1089));
        // 12월 22일과 다음 해 1월 6일 사이 12월 30일은 8일째(전체 15일)다.
        let winter = GameDateTime::new(2007, 12, 30, 12, 0).unwrap();
        let (rise, set) = solar.sun_times(&winter);
        // 일출: ((15-8)*450 + 8*455)/15 = 452.xxx → 452
        // 일몰: ((15-8)*1025 + 8*1035)/15 = 1030.xxx → 1030
        assert_eq!((rise, set), (452, 1030));
        // 1월 1일은 작년 12월 22일과 올해 1월 6일 사이 10일째(전체 15일)다.
        let new_year = GameDateTime::new(2008, 1, 1, 12, 0).unwrap();
        let (rise, set) = solar.sun_times(&new_year);
        // 일출: ((15-10)*450 + 10*455)/15 = 453.xxx → 453
        assert_eq!((rise, set), (453, 1031));
    }

    #[test]
    fn daylight_boundaries_are_half_open() {
        let solar = real_terms();
        // 3월 1일은 2월 19일과 3월 6일 사이 10일째(전체 15일)다.
        // 일출 ((15-10)*420+10*400)/15=406, 일몰 ((15-10)*1080+10*1095)/15=1090.
        let date = |hour: u32, minute: u32| GameDateTime::new(2007, 3, 1, hour, minute).unwrap();
        assert_eq!(solar.sun_times(&date(12, 0)), (406, 1090));
        assert!(solar.is_night(&date(6, 45)));
        assert!(solar.is_day(&date(6, 46)));
        assert!(solar.is_day(&date(18, 9)));
        assert!(solar.is_night(&date(18, 10)));
    }

    #[test]
    fn night_length_and_elapsed_minutes_agree() {
        let solar = real_terms();
        let sunrise = GameDateTime::new(2007, 3, 1, 6, 46).unwrap();
        // 2월 28일 일몰 1089, 3월 1일 일출 406 → 밤 길이 1440-1089+406 = 757.
        assert_eq!(solar.preceding_night_length(&sunrise), 757);
        // 밤 시작 직후와 해 뜨기 직전의 경과 시간.
        let dusk = GameDateTime::new(2007, 3, 1, 18, 10).unwrap();
        assert_eq!(solar.elapsed_night_minutes(&dusk), Some(0));
        // 3월 2일 일출은 405(06:45)이므로 06:44는 아직 밤이다.
        let before_dawn = GameDateTime::new(2007, 3, 2, 6, 44).unwrap();
        // 3월 1일 일몰 1090 → 1440-1090+404 = 754.
        assert_eq!(solar.elapsed_night_minutes(&before_dawn), Some(754));
        assert_eq!(
            solar.preceding_night_length(&GameDateTime::new(2007, 3, 2, 6, 45).unwrap()),
            755
        );
        let noon = GameDateTime::new(2007, 3, 1, 12, 0).unwrap();
        assert_eq!(solar.elapsed_night_minutes(&noon), None);
    }

    #[test]
    fn rejects_bad_term_count_names_dates_and_times() {
        let valid: SolarTermsFile =
            serde_json::from_str(&test_json()).expect("테스트 표가 해석되어야 한다");
        assert!(SolarTerms::new(valid.terms.clone()).is_ok());

        let mut short = valid.terms.clone();
        short.pop();
        assert!(SolarTerms::new(short).is_err());

        let mut blank = valid.terms.clone();
        blank[0].name = "   ".to_string();
        assert!(SolarTerms::new(blank).is_err());

        let mut duplicate = valid.terms.clone();
        duplicate[1].name = duplicate[0].name.clone();
        assert!(SolarTerms::new(duplicate).is_err());

        let mut leap = valid.terms.clone();
        leap[0].month = 2;
        leap[0].day = 29;
        assert!(SolarTerms::new(leap).is_err());

        let mut unordered = valid.terms.clone();
        unordered.swap(0, 1);
        assert!(SolarTerms::new(unordered).is_err());

        let mut dup_date = valid.terms.clone();
        dup_date[1].month = 1;
        dup_date[1].day = 1;
        assert!(SolarTerms::new(dup_date).is_err());

        let mut inverted = valid.terms.clone();
        inverted[0].sunrise_minute = 1080;
        inverted[0].sunset_minute = 360;
        assert!(SolarTerms::new(inverted).is_err());

        let mut late = valid.terms.clone();
        late[0].sunset_minute = 1440;
        assert!(SolarTerms::new(late).is_err());
    }
}
