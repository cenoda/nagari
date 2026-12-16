//! 날씨와 기온.
//!
//! 월별 평년값(content/climate.json)을 날짜별로 보간한 기온에
//! 일교차 곡선, 며칠씩 이어지는 기온 편차, 날씨 보정을 더한다.
//! 날씨는 이전 날씨와 월별 강수일수를 고려해 4시간 단위로 이어지며,
//! 강수 시점의 기온으로 비와 눈을 가른다.
//! 난수는 코어 난수기로만 쓰며 저장·계산은 모두 정수(0.1°C 단위)다.

use serde::{Deserialize, Serialize};

use crate::climate::{ClimateNormals, div_round_i64};
use crate::rng::CoreRng;
use crate::time::GameDateTime;

/// 날씨가 바뀌는 주기(분).
pub const WEATHER_INTERVAL_MINUTES: u32 = 240;

/// 비와 눈이 오는 동안 기온 보정이 천천히 움직이는 주기(분).
pub const TEMPERATURE_SMOOTH_MINUTES: u32 = 15;

/// 강수 시 기온이 이 값(0.1°C) 이하면 눈으로 본다.
pub const SNOW_TEMPERATURE_THRESHOLD_TENTHS: i32 = 45;

/// 하루 기온 편차의 하루 단위 자기회귀 계수(1000분율).
pub const ANOMALY_PERSISTENCE_PERMILLE: i32 = 850;
/// 하루 편차 혁신항의 한쪽 균등분포 반폭(0.1°C). 두 번 더해 삼각분포로 만든다.
const ANOMALY_INNOVATION_RANGE_TENTHS: i32 = 16;
/// 시작 편차를 뽑는 반폭(0.1°C).
const ANOMALY_INITIAL_RANGE_TENTHS: i32 = 30;
/// 기온 편차의 절대 상한(0.1°C).
const ANOMALY_LIMIT_TENTHS: i32 = 90;

/// 하루 강수 상태의 지속성(1000분율).
pub const WET_DAY_PERSISTENCE_PERMILLE: i32 = 350;

/// 날씨 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeatherKind {
    Clear,
    Cloudy,
    Rain,
    Snow,
    Windy,
}

impl WeatherKind {
    /// 화면 표시용 한국어 이름.
    pub const fn label(self) -> &'static str {
        match self {
            WeatherKind::Clear => "맑음",
            WeatherKind::Cloudy => "흐림",
            WeatherKind::Rain => "비",
            WeatherKind::Snow => "눈",
            WeatherKind::Windy => "바람",
        }
    }

    /// 강수(비 또는 눈)인지.
    pub const fn is_precip(self) -> bool {
        matches!(self, WeatherKind::Rain | WeatherKind::Snow)
    }

    /// 날씨 종류에 따른 기온 보정(0.1°C). 목표값이며 실제 값은 천천히 움직인다.
    pub const fn temperature_offset_tenths(self) -> i32 {
        match self {
            WeatherKind::Clear => 3,
            WeatherKind::Cloudy => -1,
            WeatherKind::Rain => -6,
            WeatherKind::Snow => -4,
            WeatherKind::Windy => -2,
        }
    }
}

/// 매시 30분 간격 일교차 곡선. 0~1000 범위를 0 중심(-500~+500)으로 옮긴 값이다.
/// 새벽 5시에 가장 낮고 오후 2시 30분에 가장 높다.
const DIURNAL_SHAPE_PERMILLE: [i16; 48] = [
    -263, -302, -337, -367, -392, -412, -428, -439, -445, -448, -449, -447, -438, -419, -389, -348,
    -296, -233, -162, -84, -1, 85, 172, 255, 334, 405, 465, 511, 541, 551, 546, 533, 512, 484, 450,
    409, 365, 316, 264, 210, 154, 97, 41, -15, -70, -123, -173, -219,
];

/// 일교차 곡선의 정수 보간값(0.1°C). 일평균이 0에 가깝다.
fn diurnal_offset_tenths(minute_of_day: u32, range_c_tenths: i32) -> i32 {
    let minute = minute_of_day % 1440;
    let index = (minute / 30) as usize;
    let remainder = (minute % 30) as i32;
    let a = i32::from(DIURNAL_SHAPE_PERMILLE[index]);
    let b = i32::from(DIURNAL_SHAPE_PERMILLE[(index + 1) % 48]);
    let shape = a + div_round_i64(i64::from(b - a) * i64::from(remainder), 30) as i32;
    div_round_i64(i64::from(range_c_tenths) * i64::from(shape), 1000) as i32
}

/// 현재 시각에서 다음 4시간 날씨 갱신까지 남은 분.
pub fn minutes_until_next_weather_slot(clock: &GameDateTime) -> u32 {
    let elapsed = clock.minute_of_day() % WEATHER_INTERVAL_MINUTES;
    if elapsed == 0 {
        WEATHER_INTERVAL_MINUTES
    } else {
        WEATHER_INTERVAL_MINUTES - elapsed
    }
}

/// 삼각분포에 가까운 대칭 잡음(두 균등분포의 합).
fn triangular_noise(rng: &mut CoreRng, range: i32) -> i32 {
    rng.roll_range(-range, range) + rng.roll_range(-range, range)
}

fn generate_precip_mask(rng: &mut CoreRng) -> u8 {
    let roll = rng.roll_below(100);
    let length = match roll {
        0..=14 => 1,
        15..=34 => 2,
        35..=54 => 3,
        55..=69 => 4,
        70..=84 => 5,
        _ => 6,
    };
    let start = rng.roll_below(7 - length);
    let bits = (1u16 << length) - 1;
    (bits << start) as u8
}

/// 현재 날씨와 기온 계산 상태. 저장되는 상태는 모두 정수다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Weather {
    pub kind: WeatherKind,
    /// 화면에 반영되는 현재 기온 편차(0.1°C).
    #[serde(default)]
    pub anomaly_tenths: i32,
    /// 천천히 따라가는 목표 기온 편차(0.1°C).
    #[serde(default)]
    pub anomaly_target_tenths: i32,
    /// 날씨 종류에 따른 기온 보정의 현재 값(0.1°C).
    #[serde(default)]
    pub offset_tenths: i32,
    /// 오늘이 강수일인지.
    #[serde(default)]
    pub wet_day: bool,
    /// 오늘 4시간 칸(0~5)별 강수 여부 비트마스크.
    #[serde(default)]
    pub precip_mask: u8,
    /// 예전 세이브의 기준 기온(°C). 읽을 때만 쓰고 새 세이브에는 쓰지 않는다.
    #[serde(default, rename = "base_temperature_c", skip_serializing)]
    pub legacy_base_temperature_c: Option<i16>,
}

impl Weather {
    /// 새 게임의 첫 날씨를 만든다. 결정적이다.
    pub fn initial(climate: &ClimateNormals, clock: &GameDateTime, rng: &mut CoreRng) -> Self {
        let initial_anomaly = triangular_noise(rng, ANOMALY_INITIAL_RANGE_TENTHS)
            .clamp(-ANOMALY_LIMIT_TENTHS, ANOMALY_LIMIT_TENTHS);
        let mut weather = Self {
            kind: WeatherKind::Clear,
            anomaly_tenths: initial_anomaly,
            anomaly_target_tenths: initial_anomaly,
            offset_tenths: 0,
            wet_day: false,
            precip_mask: 0,
            legacy_base_temperature_c: None,
        };
        let precip_probability = climate.daily_precip_permille(clock);
        weather.wet_day = rng.roll_below(1000) < precip_probability;
        weather.precip_mask = if weather.wet_day {
            generate_precip_mask(rng)
        } else {
            0
        };
        let slot = current_slot(clock);
        if weather.wet_day && weather.precip_mask & (1 << slot) != 0 {
            let provisional = weather.temperature_tenths(climate, clock);
            weather.kind = if provisional <= SNOW_TEMPERATURE_THRESHOLD_TENTHS {
                WeatherKind::Snow
            } else {
                WeatherKind::Rain
            };
        } else {
            let weights = [60, 30, 10];
            let index = rng.pick_weighted(&weights);
            weather.kind = [WeatherKind::Clear, WeatherKind::Cloudy, WeatherKind::Windy][index];
        }
        weather.offset_tenths = weather.kind.temperature_offset_tenths();
        weather
    }

    /// 자정에 새 하루의 강수 상태·편차 목표를 정한다.
    pub fn start_new_day(
        &mut self,
        rng: &mut CoreRng,
        climate: &ClimateNormals,
        clock: &GameDateTime,
    ) {
        let old_target = i64::from(self.anomaly_target_tenths);
        let scaled =
            div_round_i64(old_target * i64::from(ANOMALY_PERSISTENCE_PERMILLE), 1000) as i32;
        let innovation = triangular_noise(rng, ANOMALY_INNOVATION_RANGE_TENTHS);
        self.anomaly_target_tenths =
            (scaled + innovation).clamp(-ANOMALY_LIMIT_TENTHS, ANOMALY_LIMIT_TENTHS);

        let p = climate.daily_precip_permille(clock) as i32;
        let persistence = WET_DAY_PERSISTENCE_PERMILLE;
        let probability = if self.wet_day {
            p + (persistence * (1000 - p)) / 1000
        } else {
            (p * (1000 - persistence)) / 1000
        };
        let wet = rng.roll_below(1000) < probability.clamp(0, 1000) as u32;
        self.wet_day = wet;
        self.precip_mask = if wet { generate_precip_mask(rng) } else { 0 };
    }

    /// 4시간마다 현재 칸의 날씨를 정한다. 이전 날씨를 고려해 이어진다.
    pub fn update_weather_slot(
        &mut self,
        rng: &mut CoreRng,
        climate: &ClimateNormals,
        clock: &GameDateTime,
    ) {
        let slot = current_slot(clock);
        let precipitating = self.wet_day && self.precip_mask & (1 << slot) != 0;
        if precipitating {
            let temperature = self.temperature_tenths(climate, clock);
            self.kind = if temperature <= SNOW_TEMPERATURE_THRESHOLD_TENTHS {
                WeatherKind::Snow
            } else {
                WeatherKind::Rain
            };
            return;
        }
        let weights: [u32; 3] = if self.wet_day {
            [25, 60, 15]
        } else {
            match self.kind {
                WeatherKind::Clear => [70, 22, 8],
                WeatherKind::Cloudy => [35, 50, 15],
                WeatherKind::Windy => [40, 30, 30],
                WeatherKind::Rain | WeatherKind::Snow => [30, 55, 15],
            }
        };
        let index = rng.pick_weighted(&weights);
        self.kind = [WeatherKind::Clear, WeatherKind::Cloudy, WeatherKind::Windy][index];
    }

    /// 날씨 보정과 기온 편차를 15분마다 0.1°C씩 목표 쪽으로 움직인다.
    pub fn smooth_temperatures(&mut self, clock: &GameDateTime) {
        if !clock.minute.is_multiple_of(TEMPERATURE_SMOOTH_MINUTES) {
            return;
        }
        let offset_target = self.kind.temperature_offset_tenths();
        if self.offset_tenths < offset_target {
            self.offset_tenths += 1;
        } else if self.offset_tenths > offset_target {
            self.offset_tenths -= 1;
        }
        if self.anomaly_tenths < self.anomaly_target_tenths {
            self.anomaly_tenths += 1;
        } else if self.anomaly_tenths > self.anomaly_target_tenths {
            self.anomaly_tenths -= 1;
        }
    }

    /// 현재 기온(0.1°C). 평년값 + 일교차 + 편차 + 날씨 보정, 역대 범위로 자른다.
    pub fn temperature_tenths(&self, climate: &ClimateNormals, clock: &GameDateTime) -> i32 {
        let normal = climate.normal_mean_c_tenths(clock);
        let range = climate.diurnal_range_c_tenths(clock).max(0);
        let diurnal = diurnal_offset_tenths(clock.minute_of_day(), range);
        let raw = normal + diurnal + self.anomaly_tenths + self.offset_tenths;
        raw.clamp(
            climate.record_low_c_tenths(),
            climate.record_high_c_tenths(),
        )
    }

    /// 화면·체온 계산에 쓰는 정수 °C 기온(가장 가까운 정수).
    pub fn ambient_temperature_c(&self, climate: &ClimateNormals, clock: &GameDateTime) -> i16 {
        let tenths = self.temperature_tenths(climate, clock);
        if tenths >= 0 {
            ((tenths + 5) / 10) as i16
        } else {
            -(((-tenths) + 5) / 10) as i16
        }
    }

    /// 예전 세이브의 기준 기온을 새 모델의 편차로 옮겨 불러온 직후 기온이 튀지 않게 한다.
    pub fn migrate_legacy(&mut self, climate: &ClimateNormals, clock: &GameDateTime) {
        let Some(base_temperature_c) = self.legacy_base_temperature_c.take() else {
            return;
        };
        self.wet_day = self.kind.is_precip();
        self.precip_mask = if self.wet_day {
            1 << current_slot(clock)
        } else {
            0
        };
        self.offset_tenths = self.kind.temperature_offset_tenths();
        let old_diurnal_c = match clock.hour {
            0..=5 => -3,
            6..=8 => -1,
            9..=15 => 2,
            16..=19 => 0,
            _ => -2,
        };
        let old_displayed_tenths = i32::from(base_temperature_c) * 10 + old_diurnal_c * 10;
        let normal = climate.normal_mean_c_tenths(clock);
        let range = climate.diurnal_range_c_tenths(clock).max(0);
        let diurnal = diurnal_offset_tenths(clock.minute_of_day(), range);
        let anomaly = old_displayed_tenths - (normal + diurnal + self.offset_tenths);
        self.anomaly_tenths = anomaly;
        self.anomaly_target_tenths = anomaly;
    }
}

fn current_slot(clock: &GameDateTime) -> u8 {
    (clock.minute_of_day() / WEATHER_INTERVAL_MINUTES).min(5) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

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
            months: Vec<crate::climate::MonthClimate>,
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
    fn weather_generation_is_deterministic() {
        let climate = real_climate();
        let clock = GameDateTime::start();
        let mut a = CoreRng::from_seed(2024);
        let mut b = CoreRng::from_seed(2024);
        let wa = Weather::initial(&climate, &clock, &mut a);
        let wb = Weather::initial(&climate, &clock, &mut b);
        assert_eq!(wa, wb);
        assert_eq!(a.state(), b.state());
    }

    #[test]
    fn labels_are_korean_and_include_snow() {
        assert_eq!(WeatherKind::Clear.label(), "맑음");
        assert_eq!(WeatherKind::Cloudy.label(), "흐림");
        assert_eq!(WeatherKind::Rain.label(), "비");
        assert_eq!(WeatherKind::Snow.label(), "눈");
        assert_eq!(WeatherKind::Windy.label(), "바람");
    }

    #[test]
    fn diurnal_curve_peaks_in_the_afternoon_and_troughs_before_dawn() {
        let range = 600; // 시험용 큰 일교차
        let mut min = (u32::MAX, i32::MAX);
        let mut max = (u32::MAX, i32::MIN);
        for minute in 0..1440 {
            let value = diurnal_offset_tenths(minute, range);
            if value < min.1 {
                min = (minute, value);
            }
            if value > max.1 {
                max = (minute, value);
            }
        }
        assert!((4..=5).contains(&(min.0 / 60)), "최저 시각: {}", min.0);
        assert!(
            (14 * 60..=14 * 60 + 45).contains(&max.0),
            "최고 시각: {}",
            max.0
        );
        assert_eq!(diurnal_offset_tenths(14 * 60 + 30, range), max.1);
        assert!(diurnal_offset_tenths(5 * 60, range) < diurnal_offset_tenths(4 * 60, range));
        assert!(diurnal_offset_tenths(5 * 60, range) < diurnal_offset_tenths(6 * 60, range));
        assert_eq!(DIURNAL_SHAPE_PERMILLE.iter().max(), Some(&551));
        assert_eq!(
            DIURNAL_SHAPE_PERMILLE.iter().position(|v| *v == -449),
            Some(10)
        );
        // 하루 평균은 0에 가깝다.
        let sum: i64 = (0..1440)
            .map(|minute| i64::from(diurnal_offset_tenths(minute, range)))
            .sum();
        assert!(sum.abs() <= 1440, "일평균 보정이 0에서 멀다: {sum}");
    }

    #[test]
    fn minutes_to_next_slot_aligns_to_four_hour_boundaries() {
        assert_eq!(
            minutes_until_next_weather_slot(&GameDateTime::new(2007, 3, 1, 7, 0).unwrap()),
            60
        );
        assert_eq!(
            minutes_until_next_weather_slot(&GameDateTime::new(2007, 3, 1, 8, 0).unwrap()),
            240
        );
        assert_eq!(
            minutes_until_next_weather_slot(&GameDateTime::new(2007, 3, 1, 23, 59).unwrap()),
            1
        );
    }

    #[derive(Default)]
    struct SimReport {
        day_count: [u32; 12],
        mean_sum: [i64; 12],
        high_sum: [i64; 12],
        low_sum: [i64; 12],
        precip_days: [u32; 12],
        snow_days: [u32; 12],
        boundary_change_sum: i64,
        boundary_count: u32,
        ordinary_change_sum: i64,
        ordinary_count: u32,
        absolute_min: i32,
        absolute_max: i32,
    }

    fn simulate_climate(seed: u64, years: i32, climate: &ClimateNormals) -> SimReport {
        let mut rng = CoreRng::from_seed(seed);
        let start = GameDateTime::new(2007, 1, 1, 0, 0).unwrap();
        let mut weather = Weather::initial(climate, &start, &mut rng);
        let mut clock = start;
        let end_year = start.year + years;
        let mut report = SimReport {
            absolute_min: i32::MAX,
            absolute_max: i32::MIN,
            ..SimReport::default()
        };
        let mut previous_mean: Option<i32> = None;
        let mut first_day = true;
        while clock.year < end_year {
            let day = clock;
            if !first_day {
                weather.start_new_day(&mut rng, climate, &day);
            }
            let mut day_min = i32::MAX;
            let mut day_max = i32::MIN;
            let mut day_sum = 0i64;
            let mut precip_day = false;
            let mut snow_day = false;
            for q in 0..96 {
                let minute = q * 15;
                let mut time = day;
                time.hour = minute / 60;
                time.minute = minute % 60;
                if minute == 0 && first_day {
                    // 첫날은 initial이 이미 0시 상태를 정했다.
                } else if minute % WEATHER_INTERVAL_MINUTES == 0 {
                    if minute == 0 {
                        // start_new_day는 위에서 불렀다.
                    }
                    weather.smooth_temperatures(&time);
                    weather.update_weather_slot(&mut rng, climate, &time);
                } else {
                    weather.smooth_temperatures(&time);
                }
                let temperature = weather.temperature_tenths(climate, &time);
                day_min = day_min.min(temperature);
                day_max = day_max.max(temperature);
                day_sum += i64::from(temperature);
                if q % 16 == 0 {
                    if weather.kind.is_precip() {
                        precip_day = true;
                    }
                    if weather.kind == WeatherKind::Snow {
                        snow_day = true;
                    }
                }
                report.absolute_min = report.absolute_min.min(temperature);
                report.absolute_max = report.absolute_max.max(temperature);
            }
            let month = (day.month - 1) as usize;
            let daily_mean = (day_sum / 96) as i32;
            report.day_count[month] += 1;
            report.mean_sum[month] += i64::from(daily_mean);
            report.high_sum[month] += i64::from(day_max);
            report.low_sum[month] += i64::from(day_min);
            if precip_day {
                report.precip_days[month] += 1;
            }
            if snow_day {
                report.snow_days[month] += 1;
            }
            if let Some(prev) = previous_mean {
                let change = i64::from((daily_mean - prev).abs());
                if day.day == 1 {
                    report.boundary_change_sum += change;
                    report.boundary_count += 1;
                } else {
                    report.ordinary_change_sum += change;
                    report.ordinary_count += 1;
                }
            }
            previous_mean = Some(daily_mean);
            first_day = false;
            clock = day;
            clock.advance_minutes(1440);
        }
        report
    }

    #[test]
    fn climate_simulation_matches_ulleungdo_normals() {
        let climate = real_climate();
        let seeds = 3u64;
        let years = 20;
        let mut total = SimReport {
            absolute_min: i32::MAX,
            absolute_max: i32::MIN,
            ..SimReport::default()
        };
        for seed in 1..=seeds {
            let report = simulate_climate(seed, years, &climate);
            for month in 0..12 {
                total.day_count[month] += report.day_count[month];
                total.mean_sum[month] += report.mean_sum[month];
                total.high_sum[month] += report.high_sum[month];
                total.low_sum[month] += report.low_sum[month];
                total.precip_days[month] += report.precip_days[month];
                total.snow_days[month] += report.snow_days[month];
            }
            total.boundary_change_sum += report.boundary_change_sum;
            total.boundary_count += report.boundary_count;
            total.ordinary_change_sum += report.ordinary_change_sum;
            total.ordinary_count += report.ordinary_count;
            total.absolute_min = total.absolute_min.min(report.absolute_min);
            total.absolute_max = total.absolute_max.max(report.absolute_max);
        }

        assert!(total.absolute_min >= climate.record_low_c_tenths());
        assert!(total.absolute_max <= climate.record_high_c_tenths());

        for month in 0..12 {
            let count = total.day_count[month] as i64;
            let norm = climate
                .month(month as u32 + 1)
                .expect("12개월이 있어야 한다");
            let mean_error = (total.mean_sum[month] - i64::from(norm.mean_c_tenths) * count).abs()
                as f64
                / count as f64;
            let high_error = (total.high_sum[month] - i64::from(norm.high_c_tenths) * count).abs()
                as f64
                / count as f64;
            let low_error = (total.low_sum[month] - i64::from(norm.low_c_tenths) * count).abs()
                as f64
                / count as f64;
            assert!(
                mean_error <= 10.0,
                "{}월 평균 기온 오차가 1.0°C를 넘는다: {mean_error:.1} (0.1°C)",
                month + 1
            );
            assert!(
                high_error <= 15.0,
                "{}월 평균 최고 오차가 1.5°C를 넘는다: {high_error:.1}",
                month + 1
            );
            assert!(
                low_error <= 15.0,
                "{}월 평균 최저 오차가 1.5°C를 넘는다: {low_error:.1}",
                month + 1
            );
            let precip_average = total.precip_days[month] as f64 / (seeds * years as u64) as f64;
            let snow_average = total.snow_days[month] as f64 / (seeds * years as u64) as f64;
            assert!(
                (precip_average - norm.precip_days_tenths as f64 / 10.0).abs() <= 3.0,
                "{}월 강수일수 오차가 3일을 넘는다: {precip_average:.1} vs {:.1}",
                month + 1,
                norm.precip_days_tenths as f64 / 10.0
            );
            assert!(
                (snow_average - norm.snow_days_tenths as f64 / 10.0).abs() <= 3.0,
                "{}월 눈 온 날 오차가 3일을 넘는다: {snow_average:.1} vs {:.1}",
                month + 1,
                norm.snow_days_tenths as f64 / 10.0
            );
        }

        let boundary_average =
            total.boundary_change_sum as f64 / total.boundary_count.max(1) as f64;
        let ordinary_average =
            total.ordinary_change_sum as f64 / total.ordinary_count.max(1) as f64;
        assert!(
            boundary_average <= ordinary_average,
            "월 경계 기온 변화({boundary_average:.2})가 평소 날짜 변화({ordinary_average:.2})보다 크다"
        );
    }

    #[test]
    fn legacy_weather_keeps_the_same_displayed_temperature_on_load() {
        let climate = real_climate();
        let clock = GameDateTime::new(2007, 7, 10, 12, 0).unwrap();
        let mut weather = Weather {
            kind: WeatherKind::Rain,
            anomaly_tenths: 0,
            anomaly_target_tenths: 0,
            offset_tenths: 0,
            wet_day: false,
            precip_mask: 0,
            legacy_base_temperature_c: Some(24),
        };
        // 옛 표시 기온: 24 + 2(낮 보정) = 26°C.
        weather.migrate_legacy(&climate, &clock);
        assert_eq!(weather.ambient_temperature_c(&climate, &clock), 26);
        assert!(weather.legacy_base_temperature_c.is_none());
        assert!(weather.wet_day);
    }
}
