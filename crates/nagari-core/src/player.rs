//! 플레이어 상태: 소지금, 주요 스탯, 부가 스탯, 특성.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::action::{HUNGER_PENALTY_THRESHOLD, LOW_HEALTH_THRESHOLD, PAIN_PENALTY_THRESHOLD};
use crate::item::Inventory;

/// 스탯 하한.
pub const VITAL_MIN: i32 = 0;
/// 스탯 상한.
pub const VITAL_MAX: i32 = 100;

/// 주요 스탯.
///
/// `temperature`는 체온·의복 적절성을 함께 반영한 쾌적도 지수다.
/// 0에 가까울수록 춥고, 50이 쾌적, 100에 가까울수록 덥다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vitals {
    pub health: i32,
    pub hunger: i32,
    pub temperature: i32,
    pub stress: i32,
    pub pain: i32,
    /// 피로. 옛날 세이브에는 없어 0으로 둔다.
    #[serde(default)]
    pub fatigue: i32,
}

/// 주요 스탯 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VitalKind {
    Health,
    Hunger,
    Temperature,
    Stress,
    Pain,
    Fatigue,
}

/// 화면 표시 순서.
pub const VITAL_KINDS: [VitalKind; 6] = [
    VitalKind::Health,
    VitalKind::Hunger,
    VitalKind::Temperature,
    VitalKind::Stress,
    VitalKind::Pain,
    VitalKind::Fatigue,
];

/// 스탯 상태의 심각도.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VitalLevel {
    /// 신경 쓸 필요 없음.
    Fine,
    /// 곧 불이익이 생길 수 있음.
    Caution,
    /// 이미 불이익이 생기고 있음.
    Danger,
}

impl VitalKind {
    /// 화면 표시 이름.
    pub const fn label(self) -> &'static str {
        match self {
            VitalKind::Health => "체력",
            VitalKind::Hunger => "허기",
            VitalKind::Temperature => "체온",
            VitalKind::Stress => "스트레스",
            VitalKind::Pain => "고통",
            VitalKind::Fatigue => "피로",
        }
    }

    /// 값에 따른 상태 문구와 심각도.
    ///
    /// `Danger` 경계는 소요 시간 보정·굶주림 등 실제 불이익이 시작되는 값과 맞춘다.
    pub const fn condition(self, value: i32) -> (&'static str, VitalLevel) {
        use VitalLevel::{Caution, Danger, Fine};
        let v = value;
        match self {
            VitalKind::Health => {
                if v <= LOW_HEALTH_THRESHOLD {
                    ("탈진", Danger)
                } else if v <= 50 {
                    ("지침", Caution)
                } else if v < 80 {
                    ("조금 지침", Fine)
                } else {
                    ("좋음", Fine)
                }
            }
            VitalKind::Hunger => {
                if v >= HUNGER_PENALTY_THRESHOLD {
                    ("굶주림", Danger)
                } else if v >= 50 {
                    ("배고픔", Caution)
                } else if v >= 25 {
                    ("보통", Fine)
                } else {
                    ("배부름", Fine)
                }
            }
            VitalKind::Temperature => {
                if v < 20 {
                    ("몹시 추움", Danger)
                } else if v < 40 {
                    ("추움", Caution)
                } else if v <= 60 {
                    ("정상", Fine)
                } else if v <= 80 {
                    ("더움", Caution)
                } else {
                    ("몹시 더움", Danger)
                }
            }
            VitalKind::Stress => {
                if v >= 80 {
                    ("한계", Danger)
                } else if v >= 60 {
                    ("높음", Caution)
                } else if v >= 30 {
                    ("보통", Fine)
                } else {
                    ("낮음", Fine)
                }
            }
            VitalKind::Pain => {
                if v >= PAIN_PENALTY_THRESHOLD {
                    ("극심", Danger)
                } else if v >= 30 {
                    ("꽤 아픔", Caution)
                } else if v > 0 {
                    ("약간", Fine)
                } else {
                    ("없음", Fine)
                }
            }
            VitalKind::Fatigue => {
                if v >= 90 {
                    ("비몽사몽", Danger)
                } else if v >= 70 {
                    ("녹초", Danger)
                } else if v >= 40 {
                    ("피곤함", Caution)
                } else {
                    ("개운함", Fine)
                }
            }
        }
    }

    /// 데이터의 스탯 키를 해석한다. 예: `health`
    pub fn parse(key: &str) -> Option<Self> {
        match key {
            "health" => Some(VitalKind::Health),
            "hunger" => Some(VitalKind::Hunger),
            "temperature" => Some(VitalKind::Temperature),
            "stress" => Some(VitalKind::Stress),
            "pain" => Some(VitalKind::Pain),
            "fatigue" => Some(VitalKind::Fatigue),
            _ => None,
        }
    }
}

impl Vitals {
    /// 2007년 3월 1일 아침의 시작 상태.
    pub const fn starter() -> Self {
        Self {
            health: 100,
            hunger: 20,
            temperature: 50,
            stress: 15,
            pain: 0,
            fatigue: 0,
        }
    }

    /// 값 하나를 읽는다.
    pub const fn get(&self, kind: VitalKind) -> i32 {
        match kind {
            VitalKind::Health => self.health,
            VitalKind::Hunger => self.hunger,
            VitalKind::Temperature => self.temperature,
            VitalKind::Stress => self.stress,
            VitalKind::Pain => self.pain,
            VitalKind::Fatigue => self.fatigue,
        }
    }

    /// 모든 값을 0~100 범위로 자른다.
    pub fn clamp(&mut self) {
        self.health = self.health.clamp(VITAL_MIN, VITAL_MAX);
        self.hunger = self.hunger.clamp(VITAL_MIN, VITAL_MAX);
        self.temperature = self.temperature.clamp(VITAL_MIN, VITAL_MAX);
        self.stress = self.stress.clamp(VITAL_MIN, VITAL_MAX);
        self.pain = self.pain.clamp(VITAL_MIN, VITAL_MAX);
        self.fatigue = self.fatigue.clamp(VITAL_MIN, VITAL_MAX);
    }
}

/// 플레이어 전체 상태.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    /// 소지금(원). 스탯이 아니며 0원이 되어도 죽지 않는다.
    pub money_krw: i64,
    pub vitals: Vitals,
    /// 근육량.
    pub muscle: i32,
    /// 기술 수치. 예: `fishing`, `farming`, `repair`, `nursing`
    pub skills: BTreeMap<String, i32>,
    /// 특성 목록.
    pub traits: Vec<String>,
    /// 들고 있는 물건과 착용한 물건.
    pub inventory: Inventory,
}

impl Player {
    /// 시작 플레이어. 울릉도 섬마을에서 나고 자란 주인공.
    pub fn starter() -> Self {
        let mut skills = BTreeMap::new();
        skills.insert("fishing".to_string(), 2);
        skills.insert("farming".to_string(), 1);
        skills.insert("repair".to_string(), 1);
        skills.insert("nursing".to_string(), 0);
        skills.insert("cooking".to_string(), 1);
        Self {
            money_krw: 30_000,
            vitals: Vitals::starter(),
            muscle: 30,
            skills,
            traits: vec!["islander".to_string(), "sea_legs".to_string()],
            inventory: Inventory::default(),
        }
    }

    /// 기술 수치. 없는 기술은 0.
    pub fn skill(&self, id: &str) -> i32 {
        self.skills.get(id).copied().unwrap_or(0)
    }

    /// 특성 보유 여부.
    pub fn has_trait(&self, id: &str) -> bool {
        self.traits.iter().any(|trait_id| trait_id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_has_full_health_and_some_money() {
        let player = Player::starter();
        assert_eq!(player.vitals.health, 100);
        assert_eq!(player.money_krw, 30_000);
        assert_eq!(player.skill("fishing"), 2);
        assert_eq!(player.skill("unknown"), 0);
        assert!(player.has_trait("islander"));
        assert!(!player.has_trait("night_owl"));
    }

    #[test]
    fn vitals_clamp_to_valid_range() {
        let mut vitals = Vitals {
            health: -20,
            hunger: 140,
            temperature: 50,
            stress: -1,
            pain: 250,
            fatigue: 140,
        };
        vitals.clamp();
        assert_eq!(
            vitals,
            Vitals {
                health: 0,
                hunger: 100,
                temperature: 50,
                stress: 0,
                pain: 100,
                fatigue: 100,
            }
        );
    }

    #[test]
    fn vital_kind_parses_known_keys_only() {
        assert_eq!(VitalKind::parse("health"), Some(VitalKind::Health));
        assert_eq!(VitalKind::parse("pain"), Some(VitalKind::Pain));
        assert_eq!(VitalKind::parse("money"), None);
        assert_eq!(Vitals::starter().get(VitalKind::Hunger), 20);
    }

    #[test]
    fn danger_conditions_match_penalty_thresholds() {
        use crate::action::{
            HUNGER_PENALTY_THRESHOLD, LOW_HEALTH_THRESHOLD, PAIN_PENALTY_THRESHOLD,
        };
        let level = |kind: VitalKind, value: i32| kind.condition(value).1;
        assert_eq!(
            level(VitalKind::Health, LOW_HEALTH_THRESHOLD),
            VitalLevel::Danger
        );
        assert_eq!(
            level(VitalKind::Health, LOW_HEALTH_THRESHOLD + 1),
            VitalLevel::Caution
        );
        assert_eq!(
            level(VitalKind::Hunger, HUNGER_PENALTY_THRESHOLD),
            VitalLevel::Danger
        );
        assert_eq!(
            level(VitalKind::Hunger, HUNGER_PENALTY_THRESHOLD - 1),
            VitalLevel::Caution
        );
        assert_eq!(
            level(VitalKind::Pain, PAIN_PENALTY_THRESHOLD),
            VitalLevel::Danger
        );
        assert_eq!(
            level(VitalKind::Pain, PAIN_PENALTY_THRESHOLD - 1),
            VitalLevel::Caution
        );
    }

    #[test]
    fn fatigue_condition_matches_check_penalty_bands() {
        use VitalLevel::{Caution, Danger, Fine};
        let level = |value: i32| VitalKind::Fatigue.condition(value).1;
        assert_eq!(VitalKind::Fatigue.label(), "피로");
        assert_eq!(level(0), Fine);
        assert_eq!(level(39), Fine);
        assert_eq!(level(40), Caution);
        assert_eq!(level(69), Caution);
        assert_eq!(level(70), Danger);
        assert_eq!(level(89), Danger);
        assert_eq!(level(90), Danger);
        assert_eq!(level(100), Danger);
        assert_eq!(VitalKind::parse("fatigue"), Some(VitalKind::Fatigue));
        assert_eq!(Vitals::starter().fatigue, 0);
    }

    #[test]
    fn temperature_condition_is_symmetric_around_comfort() {
        assert_eq!(VitalKind::Temperature.condition(50).1, VitalLevel::Fine);
        assert_eq!(VitalKind::Temperature.condition(30).1, VitalLevel::Caution);
        assert_eq!(VitalKind::Temperature.condition(70).1, VitalLevel::Caution);
        assert_eq!(VitalKind::Temperature.condition(10).1, VitalLevel::Danger);
        assert_eq!(VitalKind::Temperature.condition(90).1, VitalLevel::Danger);
    }
}
