//! 바다 날씨·배 수리 수치(`sea.json`)와 검증.
//!
//! 월별 바다 상태 가중치는 `[잔잔함, 너울, 풍랑, 높은 파도, 폭풍]` 순서다.

use serde::Deserialize;

use super::SeaState;

/// 한 달의 바다 상태 목표 가중치. `[잔잔함, 너울, 풍랑, 높은 파도, 폭풍]` 순서다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct SeaMonth {
    pub month: u32,
    pub weights: [u32; 5],
}

/// 거친 바다에서 돌아올 때의 몸 상태 변화. `health`는 0 이하다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct SeaHazard {
    pub stress: i32,
    pub pain: i32,
    pub health: i32,
}

/// 거친 바다에서 낚시에 실패했을 때의 추가 몸 상태 변화.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct SeaMishap {
    pub stress: i32,
    pub pain: i32,
}

/// 오늘·내일·모레 표. 정확도(%)와 빗나갔을 때의 최대 오차(단계)에 쓴다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct DayTable {
    pub today: u32,
    pub tomorrow: u32,
    pub day_after: u32,
}

/// 바다 상태별 수치 한 줄. 파일에만 쓰고 `SeaDef`는 배열로 둔다.
/// 폭풍 칸은 생략할 수 있다(바다 낚시는 폭풍에 막히므로 감소값이 필요 없다).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
struct LevelRow {
    calm: i32,
    breezy: i32,
    choppy: i32,
    rough: i32,
    #[serde(default)]
    storm: i32,
}

impl LevelRow {
    const fn as_array(self) -> [i32; 5] {
        [self.calm, self.breezy, self.choppy, self.rough, self.storm]
    }
}

/// `sea.json` 원문 구조. 검증 뒤 `SeaDef`로 옮긴다.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct SeaDefFile {
    months: Vec<SeaMonth>,
    wind_chill: LevelRow,
    fishing_penalty: LevelRow,
    travel_penalty_percent: LevelRow,
    rough_return: SeaHazard,
    storm_return: SeaHazard,
    choppy_fail: SeaMishap,
    rough_fail: SeaMishap,
    forecast_accuracy: DayTable,
    forecast_error_max: DayTable,
    repair_cost_krw: i64,
    repair_days: u32,
    repair_handover_minutes: u32,
    shipyard_opens_hour: u32,
    shipyard_closes_hour: u32,
    fuel_cost_near_krw: i64,
    fuel_cost_open_krw: i64,
}

/// 바다 날씨·배 수리·유류비 정의.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeaDef {
    /// 1~12월 순서의 월별 가중치.
    pub months: Vec<SeaMonth>,
    /// 해안·바다 노출 장소의 체온 목표 추가 추위. 상태 단계 순서다.
    pub wind_chill: [i32; 5],
    /// 바다 영향 낚시의 성공 확률 감소. 상태 단계 순서다.
    pub fishing_penalty: [i32; 5],
    /// 해상 이동의 소요 시간 증가(%). 상태 단계 순서다.
    pub travel_penalty_percent: [i32; 5],
    /// 높은 파도에 바다에서 돌아올 때의 몸 상태 변화.
    pub rough_return: SeaHazard,
    /// 폭풍에 바다에서 돌아올 때의 몸 상태 변화.
    pub storm_return: SeaHazard,
    /// 풍랑에 바다 낚시를 실패했을 때의 추가 몸 상태 변화.
    pub choppy_fail: SeaMishap,
    /// 높은 파도에 바다 낚시를 실패했을 때의 추가 몸 상태 변화.
    pub rough_fail: SeaMishap,
    /// 예보 정확도(%). 오늘·내일·모레 순서다.
    pub forecast_accuracy: DayTable,
    /// 예보가 빗나갔을 때의 최대 오차(단계). 오늘·내일·모레 순서다.
    pub forecast_error_max: DayTable,
    /// 배 수리 일시불 비용(원).
    pub repair_cost_krw: i64,
    /// 배를 맡긴 날부터 찾을 수 있을 때까지의 일수.
    pub repair_days: u32,
    /// 배를 맡기는 데 걸리는 시간(분).
    pub repair_handover_minutes: u32,
    /// 수리소가 여는 시각(시).
    pub shipyard_opens_hour: u32,
    /// 수리소가 닫는 시각(시). 이 시각부터는 닫혀 있다.
    pub shipyard_closes_hour: u32,
    /// 앞바다 출항 유류비(원).
    pub fuel_cost_near_krw: i64,
    /// 먼바다 출항 유류비(원).
    pub fuel_cost_open_krw: i64,
}

impl<'de> Deserialize<'de> for SeaDef {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let file = SeaDefFile::deserialize(deserializer)?;
        Ok(Self {
            months: file.months,
            wind_chill: file.wind_chill.as_array(),
            fishing_penalty: file.fishing_penalty.as_array(),
            travel_penalty_percent: file.travel_penalty_percent.as_array(),
            rough_return: file.rough_return,
            storm_return: file.storm_return,
            choppy_fail: file.choppy_fail,
            rough_fail: file.rough_fail,
            forecast_accuracy: file.forecast_accuracy,
            forecast_error_max: file.forecast_error_max,
            repair_cost_krw: file.repair_cost_krw,
            repair_days: file.repair_days,
            repair_handover_minutes: file.repair_handover_minutes,
            shipyard_opens_hour: file.shipyard_opens_hour,
            shipyard_closes_hour: file.shipyard_closes_hour,
            fuel_cost_near_krw: file.fuel_cost_near_krw,
            fuel_cost_open_krw: file.fuel_cost_open_krw,
        })
    }
}

impl Default for SeaDef {
    fn default() -> Self {
        let months = [
            [5, 15, 30, 35, 15],
            [5, 18, 32, 32, 13],
            [15, 30, 30, 20, 5],
            [25, 35, 25, 12, 3],
            [35, 35, 20, 8, 2],
            [50, 35, 12, 2, 1],
            [55, 32, 10, 2, 1],
            [50, 33, 12, 3, 2],
            [35, 35, 20, 8, 2],
            [25, 35, 25, 12, 3],
            [10, 25, 30, 25, 10],
            [5, 18, 30, 33, 14],
        ]
        .into_iter()
        .enumerate()
        .map(|(index, weights)| SeaMonth {
            month: index as u32 + 1,
            weights,
        })
        .collect();
        Self {
            months,
            wind_chill: [0, 2, 5, 9, 14],
            fishing_penalty: [0, 5, 15, 30, 0],
            travel_penalty_percent: [0, 10, 25, 50, 80],
            rough_return: SeaHazard {
                stress: 3,
                pain: 2,
                health: 0,
            },
            storm_return: SeaHazard {
                stress: 6,
                pain: 5,
                health: -5,
            },
            choppy_fail: SeaMishap { stress: 2, pain: 2 },
            rough_fail: SeaMishap { stress: 4, pain: 5 },
            forecast_accuracy: DayTable {
                today: 90,
                tomorrow: 80,
                day_after: 65,
            },
            forecast_error_max: DayTable {
                today: 1,
                tomorrow: 1,
                day_after: 2,
            },
            repair_cost_krw: 3_000_000,
            repair_days: 3,
            repair_handover_minutes: 30,
            shipyard_opens_hour: 8,
            shipyard_closes_hour: 18,
            fuel_cost_near_krw: 10_000,
            fuel_cost_open_krw: 15_000,
        }
    }
}

impl SeaDef {
    /// 수치와 표가 쓸 수 있는 값인지 검사한다.
    pub fn validate(&self) -> Result<(), String> {
        if self.months.len() != 12 {
            return Err(format!(
                "바다 월별 가중치가 12개월이 아니다: {}",
                self.months.len()
            ));
        }
        for (index, month) in self.months.iter().enumerate() {
            if month.month != index as u32 + 1 {
                return Err(format!(
                    "바다 월별 가중치 {}번째 달이 {}월이 아니다",
                    index + 1,
                    month.month
                ));
            }
            if month.weights.iter().sum::<u32>() < 1 {
                return Err(format!("바다 {}월 가중치 합이 0이다", month.month));
            }
        }
        for (name, row) in [
            ("wind_chill", self.wind_chill),
            ("fishing_penalty", self.fishing_penalty),
            ("travel_penalty_percent", self.travel_penalty_percent),
        ] {
            if row[0] != 0 {
                return Err(format!(
                    "바다 {name}의 잔잔함 값은 0이어야 한다: {}",
                    row[0]
                ));
            }
            if row.iter().any(|value| *value < 0) {
                return Err(format!("바다 {name}에 음수가 있다"));
            }
        }
        for (name, hazard) in [
            ("rough_return", self.rough_return),
            ("storm_return", self.storm_return),
        ] {
            if hazard.stress < 0 || hazard.pain < 0 {
                return Err(format!("바다 {name}의 스트레스·고통이 음수다"));
            }
            if hazard.health > 0 {
                return Err(format!("바다 {name}의 체력이 양수다"));
            }
        }
        for (name, mishap) in [
            ("choppy_fail", self.choppy_fail),
            ("rough_fail", self.rough_fail),
        ] {
            if mishap.stress < 0 || mishap.pain < 0 {
                return Err(format!("바다 {name}의 스트레스·고통이 음수다"));
            }
        }
        for (name, value) in [
            ("forecast_accuracy.today", self.forecast_accuracy.today),
            (
                "forecast_accuracy.tomorrow",
                self.forecast_accuracy.tomorrow,
            ),
            (
                "forecast_accuracy.day_after",
                self.forecast_accuracy.day_after,
            ),
        ] {
            if value > 100 {
                return Err(format!("바다 {name}이(가) 100을 넘는다: {value}"));
            }
        }
        for (name, value) in [
            ("forecast_error_max.today", self.forecast_error_max.today),
            (
                "forecast_error_max.tomorrow",
                self.forecast_error_max.tomorrow,
            ),
            (
                "forecast_error_max.day_after",
                self.forecast_error_max.day_after,
            ),
        ] {
            if value > 4 {
                return Err(format!("바다 {name}이(가) 4를 넘는다: {value}"));
            }
        }
        for (name, value) in [
            ("repair_cost_krw", self.repair_cost_krw),
            ("fuel_cost_near_krw", self.fuel_cost_near_krw),
            ("fuel_cost_open_krw", self.fuel_cost_open_krw),
            ("repair_days", i64::from(self.repair_days)),
            (
                "repair_handover_minutes",
                i64::from(self.repair_handover_minutes),
            ),
        ] {
            if value < 1 {
                return Err(format!("바다 수치 {name}이(가) 1 미만이다: {value}"));
            }
        }
        if self.shipyard_opens_hour > 23 || self.shipyard_closes_hour > 23 {
            return Err("수리소 여닫는 시각이 0~23 범위를 벗어났다".to_string());
        }
        if self.shipyard_opens_hour >= self.shipyard_closes_hour {
            return Err("수리소 여는 시각이 닫는 시각보다 앞서지 않는다".to_string());
        }
        Ok(())
    }

    /// 해당 월(1~12)의 목표 가중치. 범위를 벗어나면 가까운 달을 쓴다.
    pub fn weights_for_month(&self, month: u32) -> &[u32; 5] {
        let index = month.clamp(1, 12) as usize - 1;
        &self.months[index].weights
    }

    /// 바다 상태에 따른 해안·바다 노출 장소의 추가 추위.
    pub fn wind_chill(&self, state: SeaState) -> i32 {
        self.wind_chill[state.level() as usize]
    }

    /// 바다 상태에 따른 바다 영향 낚시의 성공 확률 감소. 폭풍은 출항이 아니라 막힘으로 다룬다.
    pub fn fishing_penalty(&self, state: SeaState) -> i32 {
        self.fishing_penalty[state.level() as usize]
    }

    /// 바다 상태에 따른 해상 이동의 소요 시간 증가(%).
    pub fn travel_penalty_percent(&self, state: SeaState) -> i32 {
        self.travel_penalty_percent[state.level() as usize]
    }
}
