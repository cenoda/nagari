//! 플레이어 상태: 소지금, 주요 스탯, 부가 스탯, 특성.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::action::{HUNGER_PENALTY_THRESHOLD, LOW_HEALTH_THRESHOLD};
use crate::balance::GrowthBalance;
use crate::item::Inventory;

/// 스트레스 성공 확률 불이익이 시작되는 값(주의).
pub const STRESS_CAUTION_THRESHOLD: i32 = 60;
/// 스트레스 불이익이 커지고 잠드는 시간이 늘어나는 값(위험).
pub const STRESS_DANGER_THRESHOLD: i32 = 80;
/// 고통 성공 확률 불이익이 시작되는 값(주의).
pub const PAIN_CAUTION_THRESHOLD: i32 = 30;
/// 고통 불이익이 커지는 값(위험).
pub const PAIN_DANGER_THRESHOLD: i32 = 60;
/// 체온 불이익·체력 감소가 시작되는 추위 경계(미만).
pub const TEMPERATURE_DANGER_LOW: i32 = 20;
/// 체온 불이익이 시작되는 추위 경계(미만).
pub const TEMPERATURE_CAUTION_LOW: i32 = 40;
/// 체온 불이익이 시작되는 더위 경계(초과).
pub const TEMPERATURE_CAUTION_HIGH: i32 = 60;
/// 체온 불이익·체력 감소가 시작되는 더위 경계(초과).
pub const TEMPERATURE_DANGER_HIGH: i32 = 80;

/// 스탯 하한.
pub const VITAL_MIN: i32 = 0;
/// 스탯 상한.
pub const VITAL_MAX: i32 = 100;

/// 주인공 성별. 외형 표시에 쓰이며 옛 세이브에는 없어 `Male`로 둔다.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayerGender {
    #[default]
    Male,
    Female,
}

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
                if v < TEMPERATURE_DANGER_LOW {
                    ("몹시 추움", Danger)
                } else if v < TEMPERATURE_CAUTION_LOW {
                    ("추움", Caution)
                } else if v <= TEMPERATURE_CAUTION_HIGH {
                    ("정상", Fine)
                } else if v <= TEMPERATURE_DANGER_HIGH {
                    ("더움", Caution)
                } else {
                    ("몹시 더움", Danger)
                }
            }
            VitalKind::Stress => {
                if v >= STRESS_DANGER_THRESHOLD {
                    ("한계", Danger)
                } else if v >= STRESS_CAUTION_THRESHOLD {
                    ("높음", Caution)
                } else if v >= 30 {
                    ("보통", Fine)
                } else {
                    ("낮음", Fine)
                }
            }
            VitalKind::Pain => {
                if v >= PAIN_DANGER_THRESHOLD {
                    ("극심", Danger)
                } else if v >= PAIN_CAUTION_THRESHOLD {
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
    /// 주인공 성별. 옛 세이브에는 없어 기본값(`Male`)으로 둔다.
    #[serde(default)]
    pub gender: PlayerGender,
    /// 소지금(원). 스탯이 아니며 0원이 되어도 죽지 않는다.
    pub money_krw: i64,
    pub vitals: Vitals,
    /// 근육량.
    pub muscle: i32,
    /// 다음 근육량 1을 향해 쌓인 경험치. 옛 세이브에는 없어 0으로 둔다.
    #[serde(default)]
    pub muscle_xp: i32,
    /// 기술 수치. 예: `fishing`, `farming`, `repair`, `nursing`
    pub skills: BTreeMap<String, i32>,
    /// 기술별로 다음 1을 향해 쌓인 경험치. 옛 세이브에는 없어 비어 있다.
    #[serde(default)]
    pub skill_xp: BTreeMap<String, i32>,
    /// 특성 목록.
    pub traits: Vec<String>,
    /// 들고 있는 물건과 착용한 물건.
    pub inventory: Inventory,
    /// 마지막으로 먹은 식사 행동 id. 옛 세이브에는 없어 비어 있다.
    #[serde(default)]
    pub last_meal_id: Option<String>,
    /// 같은 식사를 연달아 먹은 횟수. 옛 세이브에는 없어 0으로 둔다.
    #[serde(default)]
    pub same_meal_streak: u32,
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
            gender: PlayerGender::default(),
            money_krw: 30_000,
            vitals: Vitals::starter(),
            muscle: 30,
            muscle_xp: 0,
            skills,
            skill_xp: BTreeMap::new(),
            traits: vec!["islander".to_string(), "sea_legs".to_string()],
            inventory: Inventory::default(),
            last_meal_id: None,
            same_meal_streak: 0,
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

    /// 경험치를 근육량에 반영한다. 100을 넘기지 않는다.
    pub fn gain_muscle_xp(&mut self, xp: i32, growth: &GrowthBalance) {
        if xp <= 0 || self.muscle >= VITAL_MAX {
            return;
        }
        self.muscle_xp += xp;
        while self.muscle < VITAL_MAX {
            let need = xp_required(
                self.muscle,
                growth.muscle_base_xp,
                growth.muscle_levels_per_step,
            );
            if self.muscle_xp < need {
                break;
            }
            self.muscle_xp -= need;
            self.muscle += 1;
        }
        if self.muscle >= VITAL_MAX {
            self.muscle_xp = 0;
        }
    }

    /// 경험치를 기술에 반영한다. 상한에 닿으면 더 오르지 않는다.
    /// 예전 세이브에서 이미 상한을 넘긴 값은 그대로 둔다.
    pub fn gain_skill_xp(&mut self, id: &str, xp: i32, growth: &GrowthBalance) {
        if xp <= 0 {
            return;
        }
        let cap = growth.skill_cap;
        let mut level = self.skill(id);
        if level >= cap {
            return;
        }
        let entry = self.skill_xp.entry(id.to_string()).or_insert(0);
        *entry += xp;
        while level < cap {
            let need = xp_required(level, growth.skill_base_xp, growth.skill_levels_per_step);
            let accumulated = self.skill_xp.get(id).copied().unwrap_or(0);
            if accumulated < need {
                break;
            }
            self.skill_xp.insert(id.to_string(), accumulated - need);
            level += 1;
            self.skills.insert(id.to_string(), level);
        }
        if level >= cap {
            self.skill_xp.insert(id.to_string(), 0);
        }
    }

    /// 식사를 기록하고 같은 음식을 연달아 먹은 횟수(1 이상)를 돌려준다.
    pub fn record_meal(&mut self, meal_id: &str) -> u32 {
        if self.last_meal_id.as_deref() == Some(meal_id) {
            self.same_meal_streak = self.same_meal_streak.saturating_add(1).max(2);
        } else {
            self.last_meal_id = Some(meal_id.to_string());
            self.same_meal_streak = 1;
        }
        self.same_meal_streak
    }
}

/// 현재 단계에서 다음 1을 올리는 데 필요한 경험치.
/// 높을수록 `base_xp + level / levels_per_step`만큼 더 든다.
pub fn xp_required(level: i32, base_xp: i32, levels_per_step: i32) -> i32 {
    base_xp + level / levels_per_step.max(1)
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
        assert_eq!(PAIN_PENALTY_THRESHOLD, PAIN_DANGER_THRESHOLD);
        assert_eq!(
            level(VitalKind::Pain, PAIN_CAUTION_THRESHOLD),
            VitalLevel::Caution
        );
        assert_eq!(
            level(VitalKind::Pain, PAIN_CAUTION_THRESHOLD - 1),
            VitalLevel::Fine
        );
        assert_eq!(
            level(VitalKind::Stress, STRESS_DANGER_THRESHOLD),
            VitalLevel::Danger
        );
        assert_eq!(
            level(VitalKind::Stress, STRESS_DANGER_THRESHOLD - 1),
            VitalLevel::Caution
        );
        assert_eq!(
            level(VitalKind::Stress, STRESS_CAUTION_THRESHOLD),
            VitalLevel::Caution
        );
        assert_eq!(
            level(VitalKind::Stress, STRESS_CAUTION_THRESHOLD - 1),
            VitalLevel::Fine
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
        let level = |value: i32| VitalKind::Temperature.condition(value).1;
        assert_eq!(level(50), VitalLevel::Fine);
        assert_eq!(level(TEMPERATURE_CAUTION_LOW), VitalLevel::Fine);
        assert_eq!(level(TEMPERATURE_CAUTION_LOW - 1), VitalLevel::Caution);
        assert_eq!(level(TEMPERATURE_CAUTION_HIGH), VitalLevel::Fine);
        assert_eq!(level(TEMPERATURE_CAUTION_HIGH + 1), VitalLevel::Caution);
        assert_eq!(level(TEMPERATURE_DANGER_LOW), VitalLevel::Caution);
        assert_eq!(level(TEMPERATURE_DANGER_LOW - 1), VitalLevel::Danger);
        assert_eq!(level(TEMPERATURE_DANGER_HIGH), VitalLevel::Caution);
        assert_eq!(level(TEMPERATURE_DANGER_HIGH + 1), VitalLevel::Danger);
    }

    #[test]
    fn growth_needs_more_xp_at_higher_levels_and_stops_at_the_cap() {
        let growth = GrowthBalance {
            skill_cap: 20,
            muscle_base_xp: 2,
            muscle_levels_per_step: 10,
            skill_base_xp: 2,
            skill_levels_per_step: 10,
        };
        assert_eq!(xp_required(0, 2, 10), 2);
        assert_eq!(xp_required(10, 2, 10), 3);
        assert_eq!(xp_required(20, 2, 10), 4);

        let mut player = Player::starter();
        player.muscle = 0;
        player.muscle_xp = 0;
        player.gain_muscle_xp(1, &growth);
        assert_eq!(player.muscle, 0, "경험치가 모자라면 오르지 않는다");
        player.gain_muscle_xp(1, &growth);
        assert_eq!(player.muscle, 1);
        assert_eq!(player.muscle_xp, 0);

        player.skills.insert("fishing".to_string(), 19);
        player.skill_xp.clear();
        player.gain_skill_xp("fishing", 100, &growth);
        assert_eq!(player.skill("fishing"), 20);
        assert_eq!(player.skill_xp.get("fishing"), Some(&0));

        // 예전 세이브에서 상한을 넘긴 값은 깎지 않고, 더 오르지도 않는다.
        player.skills.insert("fishing".to_string(), 25);
        player.gain_skill_xp("fishing", 100, &growth);
        assert_eq!(player.skill("fishing"), 25);
        assert_eq!(player.skill_xp.get("fishing"), Some(&0));
    }
}
