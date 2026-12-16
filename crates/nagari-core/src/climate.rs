//! 울릉도 월별 기후 평년값과 날짜별 보간.
//!
//! `content/climate.json`의 월별 값을 매월 15일을 기준점으로 두고
//! 실제 달력 날짜로 단조 3차(PCHIP) 보간한다. 모든 값은 정수(0.1°C, 0.1일)로 다룬다.

use serde::Deserialize;

use crate::time::{GameDateTime, days_in_month};

/// 한 달의 기후 평년값. 온도는 0.1°C, 일수는 0.1일 단위다.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MonthClimate {
    pub month: u32,
    pub mean_c_tenths: i32,
    pub high_c_tenths: i32,
    pub low_c_tenths: i32,
    pub precip_days_tenths: u32,
    pub snow_days_tenths: u32,
}

/// 검증된 12개월 기후 평년값.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClimateNormals {
    months: [MonthClimate; 12],
    record_high_c_tenths: i32,
    record_low_c_tenths: i32,
    source: String,
}

impl ClimateNormals {
    /// 12개월 표를 검증하고 만든다.
    pub fn new(
        months: Vec<MonthClimate>,
        record_high_c_tenths: i32,
        record_low_c_tenths: i32,
        source: String,
    ) -> Result<Self, String> {
        if months.len() != 12 {
            return Err(format!(
                "기후 평년값은 12개월이어야 한다: {}개",
                months.len()
            ));
        }
        if record_low_c_tenths >= record_high_c_tenths {
            return Err(format!(
                "역대 최저({record_low_c_tenths})가 역대 최고({record_high_c_tenths})보다 낮지 않다"
            ));
        }
        let mut checked: Vec<MonthClimate> = Vec::with_capacity(12);
        for (index, month) in months.into_iter().enumerate() {
            let expected = (index + 1) as u32;
            if month.month != expected {
                return Err(format!(
                    "기후 평년값의 월 순서가 올바르지 않다: {}번째가 {}월이다",
                    expected, month.month
                ));
            }
            if !(month.low_c_tenths <= month.mean_c_tenths
                && month.mean_c_tenths <= month.high_c_tenths)
            {
                return Err(format!(
                    "{}월 기후값의 최저·평균·최고 순서가 올바르지 않다: {} / {} / {}",
                    month.month, month.low_c_tenths, month.mean_c_tenths, month.high_c_tenths
                ));
            }
            if month.low_c_tenths <= record_low_c_tenths
                || month.high_c_tenths >= record_high_c_tenths
            {
                return Err(format!(
                    "{}월 평년 최저·최고가 역대 최저·최고 범위를 벗어났다",
                    month.month
                ));
            }
            let max_precip_tenths = days_in_month(2007, month.month) * 10;
            if month.precip_days_tenths > max_precip_tenths {
                return Err(format!(
                    "{}월 강수일수가 한 달 일수보다 많다: {}",
                    month.month, month.precip_days_tenths
                ));
            }
            if month.snow_days_tenths > month.precip_days_tenths {
                return Err(format!(
                    "{}월 눈 온 날이 강수일수보다 많다: {} > {}",
                    month.month, month.snow_days_tenths, month.precip_days_tenths
                ));
            }
            checked.push(month);
        }
        let months: [MonthClimate; 12] = checked
            .try_into()
            .map_err(|_| "기후 평년값 12개월을 정렬하지 못했다".to_string())?;
        Ok(Self {
            months,
            record_high_c_tenths,
            record_low_c_tenths,
            source,
        })
    }

    /// 출처 설명.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// 특정 월(1~12)의 평년값.
    pub fn month(&self, month: u32) -> Option<&MonthClimate> {
        self.months.get(month.checked_sub(1)? as usize)
    }

    /// 역대 최고 기온(0.1°C).
    pub fn record_high_c_tenths(&self) -> i32 {
        self.record_high_c_tenths
    }

    /// 역대 최저 기온(0.1°C).
    pub fn record_low_c_tenths(&self) -> i32 {
        self.record_low_c_tenths
    }

    /// 해당 날짜의 평년 평균 기온(0.1°C).
    pub fn normal_mean_c_tenths(&self, date: &GameDateTime) -> i32 {
        self.interpolate(date, |month| month.mean_c_tenths)
    }

    /// 해당 날짜의 평년 평균 최고 기온(0.1°C).
    pub fn normal_high_c_tenths(&self, date: &GameDateTime) -> i32 {
        self.interpolate(date, |month| month.high_c_tenths)
    }

    /// 해당 날짜의 평년 평균 최저 기온(0.1°C).
    pub fn normal_low_c_tenths(&self, date: &GameDateTime) -> i32 {
        self.interpolate(date, |month| month.low_c_tenths)
    }

    /// 해당 날짜의 평년 일교차(평균 최고 − 평균 최저, 0.1°C).
    pub fn diurnal_range_c_tenths(&self, date: &GameDateTime) -> i32 {
        self.normal_high_c_tenths(date) - self.normal_low_c_tenths(date)
    }

    /// 해당 날짜의 강수일 확률(1000분율).
    pub fn daily_precip_permille(&self, date: &GameDateTime) -> u32 {
        let value = self.interpolate(date, |month| {
            let days = days_in_month(2007, month.month) as i64;
            div_round_i64(i64::from(month.precip_days_tenths) * 100, days) as i32
        });
        u32::try_from(value.clamp(0, 1000)).unwrap_or(1000)
    }

    /// 매월 15일 앵커 사이를 실제 날짜 수로 보간한다.
    ///
    /// 단조 3차 에르미트(PCHIP) 보간으로 앵커를 지나며, 월 중순 기준값을
    /// 유지하면서도 월·연 경계와 계절 곡선을 부드럽게 잇는다.
    fn interpolate(&self, date: &GameDateTime, value: impl Fn(&MonthClimate) -> i32) -> i32 {
        let (p1_year, p1_month, p2_year, p2_month) = if date.day >= 15 {
            let (next_year, next_month) = next_month(date.year, date.month);
            (date.year, date.month, next_year, next_month)
        } else {
            let (prev_year, prev_month) = previous_month(date.year, date.month);
            (prev_year, prev_month, date.year, date.month)
        };
        let (p0_year, p0_month) = previous_month(p1_year, p1_month);
        let (p3_year, p3_month) = next_month(p2_year, p2_month);
        let p0 = anchor_date(p0_year, p0_month).days_since_epoch();
        let p1 = anchor_date(p1_year, p1_month).days_since_epoch();
        let p2 = anchor_date(p2_year, p2_month).days_since_epoch();
        let p3 = anchor_date(p3_year, p3_month).days_since_epoch();
        let target = date.days_since_epoch();
        let a0 = value(&self.months[(p0_month - 1) as usize]);
        let a1 = value(&self.months[(p1_month - 1) as usize]);
        let a2 = value(&self.months[(p2_month - 1) as usize]);
        let a3 = value(&self.months[(p3_month - 1) as usize]);
        pchip([a0, a1, a2, a3], [p0, p1, p2, p3], target)
    }
}

fn anchor_date(year: i32, month: u32) -> GameDateTime {
    GameDateTime {
        year,
        month,
        day: 15,
        hour: 0,
        minute: 0,
    }
}

fn next_month(year: i32, month: u32) -> (i32, u32) {
    if month == 12 {
        (year + 1, 1)
    } else {
        (year, month + 1)
    }
}

fn previous_month(year: i32, month: u32) -> (i32, u32) {
    if month == 1 {
        (year - 1, 12)
    } else {
        (year, month - 1)
    }
}

/// 고정 소수점 스케일.
const PCHIP_SCALE: i64 = 1_000_000;

/// 단조 3차 에르미트 보간. 날짜 순서와 값은 모두 정수로 계산한다.
fn pchip(a: [i32; 4], p: [i64; 4], target: i64) -> i32 {
    let [a0, a1, a2, a3] = a;
    let [p0, p1, p2, p3] = p;
    let h0 = (p1 - p0).max(1);
    let h = (p2 - p1).max(1);
    let h2 = (p3 - p2).max(1);
    let elapsed = (target - p1).clamp(0, h);
    let d0 = div_round_i64(i64::from(a1 - a0) * PCHIP_SCALE, h0);
    let d1 = div_round_i64(i64::from(a2 - a1) * PCHIP_SCALE, h);
    let d2 = div_round_i64(i64::from(a3 - a2) * PCHIP_SCALE, h2);
    let harmonic = |d_prev: i64, d_next: i64| -> i64 {
        if d_prev * d_next <= 0 {
            0
        } else {
            div_round_i64(2 * d_prev * d_next, d_prev + d_next)
        }
    };
    let m1 = harmonic(d0, d1);
    let m2 = harmonic(d1, d2);
    let t = div_round_i64(elapsed * PCHIP_SCALE, h);
    let t2 = div_round_i64(t * t, PCHIP_SCALE);
    let t3 = div_round_i64(t2 * t, PCHIP_SCALE);
    let h00 = 2 * t3 - 3 * t2 + PCHIP_SCALE;
    let h10 = t3 - 2 * t2 + t;
    let h01 = -2 * t3 + 3 * t2;
    let h11 = t3 - t2;
    let scaled = h00 * i64::from(a1)
        + h01 * i64::from(a2)
        + div_round_i64(h10 * (m1 * h), PCHIP_SCALE)
        + div_round_i64(h11 * (m2 * h), PCHIP_SCALE);
    div_round_i64(scaled, PCHIP_SCALE) as i32
}

pub(crate) fn div_round_i64(numerator: i64, denominator: i64) -> i64 {
    if numerator >= 0 {
        (numerator + denominator / 2) / denominator
    } else {
        -((-numerator + denominator / 2) / denominator)
    }
}

/// 테스트용 최소 기후 JSON. 12개월 모두 유효한 값이다.
#[cfg(test)]
pub fn test_json() -> String {
    let months: Vec<String> = (1..=12)
        .map(|month| {
            format!(
                "{{\"month\": {month}, \"mean_c_tenths\": {}, \"high_c_tenths\": {}, \
                 \"low_c_tenths\": {}, \"precip_days_tenths\": 100, \"snow_days_tenths\": 0}}",
                month * 10,
                month * 10 + 30,
                month * 10 - 20
            )
        })
        .collect();
    format!(
        "{{\"source\": \"test\", \"record_high_c_tenths\": 400, \
         \"record_low_c_tenths\": -200, \"months\": [{}]}}",
        months.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn real_climate() -> ClimateNormals {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/climate.json");
        let json = std::fs::read_to_string(&path).expect("content/climate.json을 읽어야 한다");
        #[derive(Deserialize)]
        struct ClimateFile {
            #[serde(default)]
            source: String,
            record_high_c_tenths: i32,
            record_low_c_tenths: i32,
            #[serde(default)]
            months: Vec<MonthClimate>,
        }
        let file: ClimateFile = serde_json::from_str(&json).expect("기후 JSON이 해석되어야 한다");
        ClimateNormals::new(
            file.months,
            file.record_high_c_tenths,
            file.record_low_c_tenths,
            file.source,
        )
        .expect("실제 기후 표가 검증을 통과해야 한다")
    }

    #[test]
    fn mid_month_anchors_match_the_loaded_table() {
        let climate = real_climate();
        let jan15 = GameDateTime::new(2007, 1, 15, 12, 0).unwrap();
        assert_eq!(climate.normal_mean_c_tenths(&jan15), 17);
        assert_eq!(climate.normal_high_c_tenths(&jan15), 44);
        assert_eq!(climate.normal_low_c_tenths(&jan15), -5);
        let jul15 = GameDateTime::new(2007, 7, 15, 12, 0).unwrap();
        assert_eq!(climate.normal_mean_c_tenths(&jul15), 227);
    }

    #[test]
    fn interpolation_is_continuous_across_month_and_year_boundaries() {
        let climate = real_climate();
        for (before, after) in [
            ((2007, 2, 28), (2007, 3, 1)),
            ((2007, 3, 31), (2007, 4, 1)),
            ((2007, 4, 30), (2007, 5, 1)),
            ((2007, 5, 31), (2007, 6, 1)),
            ((2007, 6, 30), (2007, 7, 1)),
            ((2007, 7, 31), (2007, 8, 1)),
            ((2007, 8, 31), (2007, 9, 1)),
            ((2007, 9, 30), (2007, 10, 1)),
            ((2007, 10, 31), (2007, 11, 1)),
            ((2007, 11, 30), (2007, 12, 1)),
        ] {
            let a = climate.normal_mean_c_tenths(
                &GameDateTime::new(before.0, before.1, before.2, 0, 0).unwrap(),
            );
            let b = climate
                .normal_mean_c_tenths(&GameDateTime::new(after.0, after.1, after.2, 0, 0).unwrap());
            assert!(
                (b - a).abs() <= 5,
                "{}월 {}일 경계에서 기온이 {} → {}로 튀었다",
                before.1,
                before.2,
                a,
                b
            );
        }
        let dec31 = GameDateTime::new(2007, 12, 31, 0, 0).unwrap();
        let jan1 = GameDateTime::new(2008, 1, 1, 0, 0).unwrap();
        let diff =
            (climate.normal_mean_c_tenths(&jan1) - climate.normal_mean_c_tenths(&dec31)).abs();
        assert!(diff <= 2, "연 경계에서 기온이 {diff}만큼 튀었다");

        // 2월 29일도 15일 앵커 사이에서 자연스럽게 보간된다.
        let feb28 = GameDateTime::new(2008, 2, 28, 0, 0).unwrap();
        let feb29 = GameDateTime::new(2008, 2, 29, 0, 0).unwrap();
        let mar1 = GameDateTime::new(2008, 3, 1, 0, 0).unwrap();
        let a = climate.normal_mean_c_tenths(&feb28);
        let b = climate.normal_mean_c_tenths(&feb29);
        let c = climate.normal_mean_c_tenths(&mar1);
        assert!((b - a).abs() <= 2 && (c - b).abs() <= 2);
    }

    #[test]
    fn rejects_bad_climate_tables() {
        let mut months: Vec<MonthClimate> = (1..=12)
            .map(|month| MonthClimate {
                month,
                mean_c_tenths: month as i32 * 10,
                high_c_tenths: month as i32 * 10 + 30,
                low_c_tenths: month as i32 * 10 - 20,
                precip_days_tenths: 100,
                snow_days_tenths: 0,
            })
            .collect();
        assert!(ClimateNormals::new(months.clone(), 400, -200, "t".to_string()).is_ok());

        let mut short = months.clone();
        short.pop();
        assert!(ClimateNormals::new(short, 400, -200, "t".to_string()).is_err());

        let mut wrong_order = months.clone();
        wrong_order.swap(0, 1);
        assert!(ClimateNormals::new(wrong_order, 400, -200, "t".to_string()).is_err());

        let mut inverted = months.clone();
        inverted[0].mean_c_tenths = 100;
        assert!(ClimateNormals::new(inverted, 600, -200, "t".to_string()).is_err());

        let mut bad_days = months.clone();
        bad_days[0].precip_days_tenths = 400;
        assert!(ClimateNormals::new(bad_days, 400, -200, "t".to_string()).is_err());

        let mut snow_over_precip = months.clone();
        snow_over_precip[0].snow_days_tenths = 101;
        assert!(ClimateNormals::new(snow_over_precip, 400, -200, "t".to_string()).is_err());

        months[0].low_c_tenths = -300;
        assert!(ClimateNormals::new(months, 400, -200, "t".to_string()).is_err());

        assert!(
            ClimateNormals::new(
                (1..=12)
                    .map(|month| MonthClimate {
                        month,
                        mean_c_tenths: month as i32 * 10,
                        high_c_tenths: month as i32 * 10 + 30,
                        low_c_tenths: month as i32 * 10 - 20,
                        precip_days_tenths: 100,
                        snow_days_tenths: 0,
                    })
                    .collect(),
                100,
                -200,
                "t".to_string()
            )
            .is_err()
        );
    }
}
