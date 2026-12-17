//! 바다 날씨·예보·배 상태.
//!
//! 바다 상태는 날씨와 같은 4시간 칸에 맞춰 바뀌며, 앞으로 12칸(48시간)을
//! 미리 굴려 둔다. 예보는 자정에 저장해 두고 읽을 때 다시 굴리지 않는다.
//! 배 소유 여부는 `FinanceState.boat_owned`이 유일한 원본이며, 이 모듈은
//! 고장·수리 중·수리 완료 상태만 가진다.

mod def;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

use crate::climate::ClimateNormals;
use crate::rng::CoreRng;
use crate::time::{Date, GameDateTime};
use crate::weather::{WEATHER_INTERVAL_MINUTES, Weather, WeatherKind};

pub use def::{DayTable, SeaDef, SeaHazard, SeaMishap, SeaMonth};

/// 미리 굴려 두는 바다 상태 칸 수. 12칸 × 4시간 = 48시간이다.
pub const SEA_QUEUE_LEN: usize = 12;
/// 하루의 4시간 칸 수.
const SLOTS_PER_DAY: u32 = 24 * 60 / WEATHER_INTERVAL_MINUTES;
/// 현재 상태를 유지할 확률(%).
const STAY_CHANCE: u32 = 40;
/// 목표 쪽으로 최대 1단계 움직일 확률(%). 나머지는 최대 2단계 움직인다.
const STEP_ONE_CHANCE: u32 = 35;

/// 바다 상태. 심한 순서대로 세며 저장·표시에는 `snake_case`를 쓴다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeaState {
    Calm,
    Breezy,
    Choppy,
    Rough,
    Storm,
}

impl SeaState {
    /// 심한 정도. 잔잔함 0부터 폭풍 4까지다.
    pub const fn level(self) -> u32 {
        match self {
            SeaState::Calm => 0,
            SeaState::Breezy => 1,
            SeaState::Choppy => 2,
            SeaState::Rough => 3,
            SeaState::Storm => 4,
        }
    }

    /// 단계에서 바다 상태로. 4를 넘기면 폭풍으로 자른다.
    pub const fn from_level(level: u32) -> Self {
        match level {
            0 => SeaState::Calm,
            1 => SeaState::Breezy,
            2 => SeaState::Choppy,
            3 => SeaState::Rough,
            _ => SeaState::Storm,
        }
    }

    /// 화면 표시용 한국어 이름.
    pub const fn label(self) -> &'static str {
        match self {
            SeaState::Calm => "잔잔함",
            SeaState::Breezy => "너울",
            SeaState::Choppy => "풍랑",
            SeaState::Rough => "높은 파도",
            SeaState::Storm => "폭풍",
        }
    }

    /// 앞바다로 나갈 수 있는지. 높은 파도부터 통제다.
    pub const fn near_sea_open(self) -> bool {
        self.level() <= SeaState::Choppy.level()
    }

    /// 먼바다로 나갈 수 있는지. 너울까지만 허용이다.
    pub const fn open_sea_open(self) -> bool {
        self.level() <= SeaState::Breezy.level()
    }

    /// 여객선이 결항하는지. 높은 파도부터 결항이다.
    pub const fn ferry_cancelled(self) -> bool {
        self.level() >= SeaState::Rough.level()
    }
}

/// 하루치 예보 요약. 최고 바다 상태와 강수 예상 여부다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForecastSummary {
    pub peak: SeaState,
    pub precip_expected: bool,
}

/// 예보 요약 세 개. 오늘·내일·모레 순서다.
pub type ForecastDays = [ForecastSummary; 3];

/// 바다 날씨 전체 상태. 현재 상태, 앞으로 12칸, 자정에 정한 예보 요약이다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeaWeatherState {
    pub current: SeaState,
    /// 앞으로 올 12칸의 바다 상태. 맨 앞이 다음 칸이다.
    pub queue: Vec<SeaState>,
    /// 오늘·내일·모레 예보 요약.
    pub forecast: ForecastDays,
}

/// 배 수리 상태. 소유 여부는 `FinanceState.boat_owned`을 본다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BoatStatus {
    Broken,
    InRepair { ready_on: Date },
    Ready,
}

/// 배 상태. 기본값은 고장이다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoatState {
    pub status: BoatStatus,
}

impl Default for BoatState {
    fn default() -> Self {
        Self {
            status: BoatStatus::Broken,
        }
    }
}

/// 목표 쪽으로 최대 `max_step` 단계 움직인 결과.
fn step_toward(current: u32, target: u32, max_step: u32) -> u32 {
    let diff = target as i32 - current as i32;
    let step = diff.abs().min(max_step as i32) * diff.signum();
    (current as i32 + step).clamp(0, 4) as u32
}

/// 월별 가중치에서 목표 바다 상태를 뽑는다.
/// 바람·비·눈이 오면 목표가 최소 한 단계 거칠어진다.
fn draw_target(rng: &mut CoreRng, def: &SeaDef, month: u32, weather_kind: WeatherKind) -> u32 {
    let weights = def.weights_for_month(month);
    let mut target = rng.pick_weighted(weights) as u32;
    if matches!(
        weather_kind,
        WeatherKind::Windy | WeatherKind::Rain | WeatherKind::Snow
    ) {
        target = (target + 1).min(SeaState::Storm.level());
    }
    target
}

/// 다음 칸의 바다 상태. 40% 유지, 35% 최대 1단계, 25% 최대 2단계씩 목표 쪽으로 움직인다.
fn next_state(
    rng: &mut CoreRng,
    def: &SeaDef,
    month: u32,
    weather_kind: WeatherKind,
    current: SeaState,
) -> SeaState {
    let target = draw_target(rng, def, month, weather_kind);
    let roll = rng.roll_below(100);
    let level = if roll < STAY_CHANCE {
        current.level()
    } else if roll < STAY_CHANCE + STEP_ONE_CHANCE {
        step_toward(current.level(), target, 1)
    } else {
        step_toward(current.level(), target, 2)
    };
    SeaState::from_level(level)
}

/// 정확도(%)를 굴려 빗나갔으면 최대 오차 안에서 단계를 옮긴다.
fn apply_forecast_error(
    rng: &mut CoreRng,
    peak: SeaState,
    accuracy: u32,
    error_max: u32,
) -> SeaState {
    if rng.roll_below(100) < accuracy.min(100) || error_max == 0 {
        return peak;
    }
    // `-max..=-1`과 `1..=max`에서 균등하게 하나를 고른다.
    let pick = rng.roll_below(error_max * 2);
    let offset = if pick < error_max {
        -((pick + 1) as i32)
    } else {
        (pick - error_max + 1) as i32
    };
    SeaState::from_level((peak.level() as i32 + offset).clamp(0, 4) as u32)
}

/// 자정 기준 날짜의 정오 시각. 월별 강수 확률을 읽는 데만 쓴다.
fn noon_of(date: Date) -> GameDateTime {
    GameDateTime {
        year: date.year,
        month: date.month,
        day: date.day,
        hour: 12,
        minute: 0,
    }
}

impl SeaWeatherState {
    /// 새 게임의 바다 날씨를 만든다. 현재 상태와 12칸, 첫 예보까지 채운다. 결정적이다.
    pub fn initial(
        rng: &mut CoreRng,
        def: &SeaDef,
        climate: &ClimateNormals,
        clock: &GameDateTime,
        weather: &Weather,
    ) -> Self {
        let current = SeaState::from_level(draw_target(rng, def, clock.month, weather.kind));
        let mut queue = Vec::with_capacity(SEA_QUEUE_LEN);
        let mut last = current;
        for _ in 0..SEA_QUEUE_LEN {
            last = next_state(rng, def, clock.month, weather.kind, last);
            queue.push(last);
        }
        let mut state = Self {
            current,
            queue,
            forecast: [ForecastSummary {
                peak: SeaState::Calm,
                precip_expected: false,
            }; 3],
        };
        state.refresh_forecast(rng, def, climate, clock, weather);
        state
    }

    /// 예전 세이브에는 바다 기록이 없으므로 주 난수 흐름을 건드리지 않고 초기화한다.
    /// 같은 시드·같은 날짜면 같은 바다 날씨가 나온다.
    pub fn from_legacy(
        seed: u64,
        def: &SeaDef,
        climate: &ClimateNormals,
        clock: &GameDateTime,
        weather: &Weather,
    ) -> Self {
        let mixed = seed
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add(clock.days_since_epoch() as u64);
        let mut rng = CoreRng::from_seed(mixed);
        Self::initial(&mut rng, def, climate, clock, weather)
    }

    /// 4시간 칸이 바뀔 때 맨 앞 칸을 꺼내 현재 상태로 삼고 뒤에 한 칸을 채운다.
    /// 상태가 바뀌었는지 돌려준다.
    pub fn advance_slot(
        &mut self,
        rng: &mut CoreRng,
        def: &SeaDef,
        clock: &GameDateTime,
        weather_kind: WeatherKind,
    ) -> bool {
        if self.queue.is_empty() {
            return false;
        }
        let next = self.queue.remove(0);
        let changed = next != self.current;
        self.current = next;
        let last = self.queue.last().copied().unwrap_or(self.current);
        self.queue
            .push(next_state(rng, def, clock.month, weather_kind, last));
        changed
    }

    /// 오늘·내일·모레 예보 요약을 다시 정한다. 자정에 한 번 부른다.
    ///
    /// 오늘은 현재 칸부터 오늘 남은 칸의 최고 상태, 내일은 그다음 여섯 칸의
    /// 최고 상태, 모레는 남은 칸과 새로 뽑은 한 칸의 최고 상태를 쓴 뒤
    /// 날짜별 정확도로 빗나감을 굴린다. 강수 예상은 오늘이 이미 정한 강수일을
    /// 쓰고, 내일·모레는 월별 강수 확률로 찍는다.
    pub fn refresh_forecast(
        &mut self,
        rng: &mut CoreRng,
        def: &SeaDef,
        climate: &ClimateNormals,
        clock: &GameDateTime,
        weather: &Weather,
    ) {
        let slot = (clock.minute_of_day() / WEATHER_INTERVAL_MINUTES).min(SLOTS_PER_DAY - 1);
        let today_left = (SLOTS_PER_DAY - 1 - slot) as usize;
        let today_peak = [self.current]
            .into_iter()
            .chain(self.queue.iter().take(today_left).copied())
            .max_by_key(|candidate| candidate.level())
            .unwrap_or(self.current);
        let tomorrow_peak = self
            .queue
            .iter()
            .skip(today_left)
            .take(SLOTS_PER_DAY as usize)
            .copied()
            .max_by_key(|candidate| candidate.level())
            .unwrap_or(today_peak);
        let fresh = SeaState::from_level(draw_target(rng, def, clock.month, weather.kind));
        let day_after_peak = [fresh]
            .into_iter()
            .chain(
                self.queue
                    .iter()
                    .skip(today_left + SLOTS_PER_DAY as usize)
                    .copied(),
            )
            .max_by_key(|candidate| candidate.level())
            .unwrap_or(fresh);

        let today = clock.date();
        let today_precip = weather.wet_day
            && (slot..SLOTS_PER_DAY).any(|bit| weather.precip_mask & (1 << bit) != 0);
        let tomorrow_precip =
            rng.roll_below(1000) < climate.daily_precip_permille(&noon_of(today.add_days(1)));
        let day_after_precip =
            rng.roll_below(1000) < climate.daily_precip_permille(&noon_of(today.add_days(2)));

        let accuracy = def.forecast_accuracy;
        let error_max = def.forecast_error_max;
        self.forecast = [
            ForecastSummary {
                peak: apply_forecast_error(rng, today_peak, accuracy.today, error_max.today),
                precip_expected: today_precip,
            },
            ForecastSummary {
                peak: apply_forecast_error(
                    rng,
                    tomorrow_peak,
                    accuracy.tomorrow,
                    error_max.tomorrow,
                ),
                precip_expected: tomorrow_precip,
            },
            ForecastSummary {
                peak: apply_forecast_error(
                    rng,
                    day_after_peak,
                    accuracy.day_after,
                    error_max.day_after,
                ),
                precip_expected: day_after_precip,
            },
        ];
    }

    /// 저장된 상태가 앞뒤가 맞는지 검사한다.
    pub fn is_consistent(&self) -> bool {
        self.queue.len() == SEA_QUEUE_LEN
    }
}
