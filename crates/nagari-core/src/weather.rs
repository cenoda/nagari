//! 날씨와 기온.
//!
//! 날씨는 코어 난수기로만 결정되며, 일정 시간(분)마다 한 번씩 갱신된다.

use serde::{Deserialize, Serialize};

use crate::rng::CoreRng;
use crate::time::Season;

/// 날씨가 바뀌는 주기(분).
pub const WEATHER_INTERVAL_MINUTES: u32 = 240;

/// 날씨 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeatherKind {
    Clear,
    Cloudy,
    Rain,
    Windy,
}

impl WeatherKind {
    /// 화면 표시용 한국어 이름.
    pub const fn label(self) -> &'static str {
        match self {
            WeatherKind::Clear => "맑음",
            WeatherKind::Cloudy => "흐림",
            WeatherKind::Rain => "비",
            WeatherKind::Windy => "바람",
        }
    }
}

/// 계절별 날씨 가중치.
fn season_weights(season: Season) -> [u32; 4] {
    // 순서는 WEATHER_KINDS와 같다: 맑음, 흐림, 비, 바람.
    match season {
        Season::Spring => [40, 25, 25, 10],
        Season::Summer => [35, 20, 30, 15],
        Season::Autumn => [45, 25, 15, 15],
        Season::Winter => [30, 30, 20, 20],
    }
}

/// 가중치 표와 같은 순서의 날씨 목록.
const WEATHER_KINDS: [WeatherKind; 4] = [
    WeatherKind::Clear,
    WeatherKind::Cloudy,
    WeatherKind::Rain,
    WeatherKind::Windy,
];

/// 현재 날씨와 기준 기온.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Weather {
    pub kind: WeatherKind,
    /// 날씨가 갱신될 때 정해진 기준 기온(°C).
    pub base_temperature_c: i16,
}

impl Weather {
    /// 계절·시각 조건으로 날씨를 새로 만든다. 결정적이다.
    pub fn generate(rng: &mut CoreRng, season: Season, _hour: u32) -> Self {
        let kind = WEATHER_KINDS[rng.pick_weighted(&season_weights(season))];
        let seasonal_base = match season {
            Season::Spring => 11,
            Season::Summer => 23,
            Season::Autumn => 15,
            Season::Winter => 3,
        };
        let weather_offset = match kind {
            WeatherKind::Clear => 2,
            WeatherKind::Cloudy => 0,
            WeatherKind::Rain => -3,
            WeatherKind::Windy => -5,
        };
        let jitter = rng.roll_range(-2, 2) as i16;
        Self {
            kind,
            base_temperature_c: seasonal_base + weather_offset + jitter,
        }
    }

    /// 시각에 따른 일교차를 반영한 표시 기온(°C).
    pub fn ambient_temperature_c(&self, hour: u32) -> i16 {
        let diurnal = match hour {
            0..=5 => -3,
            6..=8 => -1,
            9..=15 => 2,
            16..=19 => 0,
            _ => -2,
        };
        self.base_temperature_c + diurnal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weather_generation_is_deterministic() {
        let mut a = CoreRng::from_seed(2024);
        let mut b = CoreRng::from_seed(2024);
        for step in 0..16 {
            let season = Season::from_month(((step % 12) + 1) as u32);
            assert_eq!(
                Weather::generate(&mut a, season, 7),
                Weather::generate(&mut b, season, 7)
            );
        }
    }

    #[test]
    fn labels_are_korean() {
        assert_eq!(WeatherKind::Clear.label(), "맑음");
        assert_eq!(WeatherKind::Cloudy.label(), "흐림");
        assert_eq!(WeatherKind::Rain.label(), "비");
        assert_eq!(WeatherKind::Windy.label(), "바람");
    }

    #[test]
    fn diurnal_offset_applies_to_ambient_temperature() {
        let weather = Weather {
            kind: WeatherKind::Clear,
            base_temperature_c: 12,
        };
        assert_eq!(weather.ambient_temperature_c(3), 9);
        assert_eq!(weather.ambient_temperature_c(7), 11);
        assert_eq!(weather.ambient_temperature_c(12), 14);
        assert_eq!(weather.ambient_temperature_c(21), 10);
    }
}
