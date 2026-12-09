//! 행동 정의, 동적 소요 시간, 성공 확률 계산.

use serde::Deserialize;

use crate::player::{Player, VitalKind, Vitals};
use crate::weather::WeatherKind;

/// 야외 이동·행동에 비가 올 때의 시간 보정(%).
pub const RAIN_OUTDOOR_PENALTY_PERCENT: i32 = 50;
/// 야외 이동·행동에 바람이 불 때의 시간 보정(%).
pub const WIND_OUTDOOR_PENALTY_PERCENT: i32 = 20;
/// 통증이 심할 때의 시간 보정(%).
pub const PAIN_PENALTY_PERCENT: i32 = 20;
/// 배고픔이 심할 때의 시간 보정(%).
pub const HUNGER_PENALTY_PERCENT: i32 = 20;
/// 체력이 낮을 때의 시간 보정(%).
pub const LOW_HEALTH_PENALTY_PERCENT: i32 = 25;

/// 통증 보정이 시작되는 기준값.
pub const PAIN_PENALTY_THRESHOLD: i32 = 60;
/// 배고픔 보정이 시작되는 기준값.
pub const HUNGER_PENALTY_THRESHOLD: i32 = 80;
/// 체력 보정이 시작되는 기준값.
pub const LOW_HEALTH_THRESHOLD: i32 = 30;

/// 콘텐츠의 행동 정의.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ActionDef {
    pub id: String,
    pub name: String,
    pub location_id: String,
    pub description: String,
    /// 야외 행동 여부. 날씨 보정이 적용되는 기준이다.
    #[serde(default)]
    pub outdoor: bool,
    /// 행동 실행에 필요한 선불 비용(원). 소지금이 부족하면 실행할 수 없다.
    #[serde(default)]
    pub cost_krw: i64,
    /// 기본 소요 시간(분).
    pub base_minutes: u32,
    /// 기본 성공 확률(%).
    pub base_success_chance: i32,
    /// 스탯·기술·특성에 따른 성공 확률 보정.
    #[serde(default)]
    pub chance_modifiers: Vec<ChanceModifier>,
    pub success: ActionOutcome,
    pub failure: ActionOutcome,
}

/// 성공 확률 보정 한 줄.
///
/// `source`는 아래 형식을 쓴다.
/// - `skill:<id>`: 기술 수치 × `per_point`
/// - `muscle`: 근육량 × `per_point`
/// - `trait:<id>`: 특성이 있으면 `per_point`만큼, 없으면 0
/// - `stat:<id>`: (스탯 값 - 50) × `per_point`
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ChanceModifier {
    pub source: String,
    pub per_point: i32,
}

/// 행동 성공/실패 시 적용되는 결과.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ActionOutcome {
    pub message: String,
    #[serde(default)]
    pub health: i32,
    #[serde(default)]
    pub hunger: i32,
    #[serde(default)]
    pub temperature: i32,
    #[serde(default)]
    pub stress: i32,
    #[serde(default)]
    pub pain: i32,
    #[serde(default)]
    pub money_krw: i64,
    #[serde(default)]
    pub muscle: i32,
    #[serde(default)]
    pub skill_gain: Option<SkillGain>,
    /// 결과로 얻는 아이템. 개수만큼 인스턴스가 생긴다.
    #[serde(default)]
    pub grant_items: Vec<ItemGrant>,
    /// 참이면 착용 중인 속옷 내구도를 최대치로 되돌린다.
    #[serde(default)]
    pub restore_worn_underwear: bool,
}

/// 결과로 얻는 아이템 한 줄.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ItemGrant {
    pub id: String,
    #[serde(default)]
    pub count: u32,
}

/// 기술 습득.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SkillGain {
    pub id: String,
    pub amount: i32,
}

/// 보정 출처를 해석한 결과.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModifierSource {
    Skill(String),
    Muscle,
    Trait(String),
    Stat(VitalKind),
}

impl ModifierSource {
    /// 데이터 문자열을 해석한다. 형식이 잘못되면 `None`.
    pub fn parse(source: &str) -> Option<Self> {
        if source == "muscle" {
            return Some(ModifierSource::Muscle);
        }
        let (prefix, rest) = source.split_once(':')?;
        if rest.is_empty() {
            return None;
        }
        match prefix {
            "skill" => Some(ModifierSource::Skill(rest.to_string())),
            "trait" => Some(ModifierSource::Trait(rest.to_string())),
            "stat" => VitalKind::parse(rest).map(ModifierSource::Stat),
            _ => None,
        }
    }

    /// 플레이어 상태에서 보정치를 계산한다.
    pub fn bonus(&self, player: &Player, per_point: i32) -> i32 {
        match self {
            ModifierSource::Skill(id) => player.skill(id) * per_point,
            ModifierSource::Muscle => player.muscle * per_point,
            ModifierSource::Trait(id) => {
                if player.has_trait(id) {
                    per_point
                } else {
                    0
                }
            }
            ModifierSource::Stat(kind) => (player.vitals.get(*kind) - 50) * per_point,
        }
    }
}

/// 조건에 따른 소요 시간 보정(%).
pub fn duration_penalty_percent(outdoor: bool, weather: WeatherKind, vitals: &Vitals) -> i32 {
    let mut percent = 0;
    if outdoor {
        match weather {
            WeatherKind::Rain => percent += RAIN_OUTDOOR_PENALTY_PERCENT,
            WeatherKind::Windy => percent += WIND_OUTDOOR_PENALTY_PERCENT,
            WeatherKind::Clear | WeatherKind::Cloudy => {}
        }
    }
    if vitals.pain >= PAIN_PENALTY_THRESHOLD {
        percent += PAIN_PENALTY_PERCENT;
    }
    if vitals.hunger >= HUNGER_PENALTY_THRESHOLD {
        percent += HUNGER_PENALTY_PERCENT;
    }
    if vitals.health <= LOW_HEALTH_THRESHOLD {
        percent += LOW_HEALTH_PENALTY_PERCENT;
    }
    percent
}

/// 기본 소요 시간에 보정을 적용한다. 최소 1분을 보장한다.
pub fn modified_minutes(
    base_minutes: u32,
    outdoor: bool,
    weather: WeatherKind,
    vitals: &Vitals,
) -> u32 {
    let percent = duration_penalty_percent(outdoor, weather, vitals);
    let factor = (100 + percent).max(1) as u32;
    let scaled = u64::from(base_minutes) * u64::from(factor) / 100;
    u32::try_from(scaled).unwrap_or(u32::MAX).max(1)
}

/// 성공 확률(%)을 계산하고 0~100으로 자른다.
pub fn success_chance(def: &ActionDef, player: &Player) -> i32 {
    let raw = def
        .chance_modifiers
        .iter()
        .fold(
            def.base_success_chance,
            |chance, modifier| match ModifierSource::parse(&modifier.source) {
                Some(source) => chance + source.bonus(player, modifier.per_point),
                None => chance,
            },
        );
    raw.clamp(0, 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(message: &str) -> ActionOutcome {
        ActionOutcome {
            message: message.to_string(),
            health: 0,
            hunger: 0,
            temperature: 0,
            stress: 0,
            pain: 0,
            money_krw: 0,
            muscle: 0,
            skill_gain: None,
            grant_items: Vec::new(),
            restore_worn_underwear: false,
        }
    }

    fn action(base_chance: i32, modifiers: Vec<ChanceModifier>) -> ActionDef {
        ActionDef {
            id: "test_action".to_string(),
            name: "테스트".to_string(),
            location_id: "home".to_string(),
            description: String::new(),
            outdoor: true,
            cost_krw: 0,
            base_minutes: 10,
            base_success_chance: base_chance,
            chance_modifiers: modifiers,
            success: outcome("성공"),
            failure: outcome("실패"),
        }
    }

    #[test]
    fn rain_increases_outdoor_duration_only() {
        let vitals = Vitals::starter();
        assert_eq!(modified_minutes(10, true, WeatherKind::Rain, &vitals), 15);
        assert_eq!(modified_minutes(10, false, WeatherKind::Rain, &vitals), 10);
        assert_eq!(modified_minutes(10, true, WeatherKind::Windy, &vitals), 12);
        assert_eq!(modified_minutes(10, true, WeatherKind::Clear, &vitals), 10);
    }

    #[test]
    fn duration_is_never_below_one_minute() {
        let vitals = Vitals::starter();
        assert_eq!(modified_minutes(1, true, WeatherKind::Rain, &vitals), 1);
        assert_eq!(modified_minutes(0, false, WeatherKind::Clear, &vitals), 1);
        let exhausted = Vitals {
            health: 10,
            hunger: 95,
            pain: 90,
            ..Vitals::starter()
        };
        assert_eq!(modified_minutes(1, true, WeatherKind::Rain, &exhausted), 2);
        assert!(modified_minutes(2, true, WeatherKind::Rain, &exhausted) >= 1);
    }

    #[test]
    fn player_condition_slows_actions_down() {
        let healthy = Vitals::starter();
        let hurting = Vitals {
            health: 20,
            hunger: 90,
            pain: 70,
            ..Vitals::starter()
        };
        assert_eq!(
            duration_penalty_percent(false, WeatherKind::Clear, &healthy),
            0
        );
        assert_eq!(
            duration_penalty_percent(false, WeatherKind::Clear, &hurting),
            PAIN_PENALTY_PERCENT + HUNGER_PENALTY_PERCENT + LOW_HEALTH_PENALTY_PERCENT
        );
    }

    #[test]
    fn success_chance_is_clamped() {
        let player = Player::starter();
        let high = action(
            95,
            vec![ChanceModifier {
                source: "skill:fishing".to_string(),
                per_point: 10,
            }],
        );
        assert_eq!(success_chance(&high, &player), 100);

        let low = action(
            5,
            vec![ChanceModifier {
                source: "stat:health".to_string(),
                per_point: -1,
            }],
        );
        assert_eq!(success_chance(&low, &player), 0);
    }

    #[test]
    fn modifiers_use_skills_traits_and_muscle() {
        let mut player = Player::starter();
        player.muscle = 40;
        let def = action(
            50,
            vec![
                ChanceModifier {
                    source: "skill:fishing".to_string(),
                    per_point: 5,
                },
                ChanceModifier {
                    source: "trait:islander".to_string(),
                    per_point: 10,
                },
                ChanceModifier {
                    source: "trait:night_owl".to_string(),
                    per_point: 10,
                },
                ChanceModifier {
                    source: "muscle".to_string(),
                    per_point: 1,
                },
                ChanceModifier {
                    source: "stat:stress".to_string(),
                    per_point: -1,
                },
            ],
        );
        // 50 + 2*5 + 10 + 0 + 40 + (15-50)*-1 = 145
        assert_eq!(success_chance(&def, &player), 100);
        assert_eq!(
            ModifierSource::parse("skill:fishing"),
            Some(ModifierSource::Skill("fishing".to_string()))
        );
        assert_eq!(
            ModifierSource::parse("muscle"),
            Some(ModifierSource::Muscle)
        );
        assert_eq!(
            ModifierSource::parse("stat:pain"),
            Some(ModifierSource::Stat(VitalKind::Pain))
        );
        assert_eq!(ModifierSource::parse("stat:money"), None);
        assert_eq!(ModifierSource::parse("magic:fire"), None);
        assert_eq!(ModifierSource::parse("skill:"), None);
    }
}
