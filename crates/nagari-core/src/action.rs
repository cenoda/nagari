//! 행동 정의, 동적 소요 시간, 성공 확률 계산.

use serde::Deserialize;

use crate::player::{Player, VitalKind, Vitals};
use crate::weather::WeatherKind;

/// 야외 이동·행동에 비가 올 때의 시간 보정(%).
pub const RAIN_OUTDOOR_PENALTY_PERCENT: i32 = 50;
/// 야외 이동·행동에 눈이 올 때의 시간 보정(%). 기본값은 비와 같다.
pub const SNOW_OUTDOOR_PENALTY_PERCENT: i32 = 50;
/// 야외 이동·행동에 바람이 불 때의 시간 보정(%).
pub const WIND_OUTDOOR_PENALTY_PERCENT: i32 = 20;
/// 통증이 심할 때의 시간 보정(%).
pub const PAIN_PENALTY_PERCENT: i32 = 20;
/// 배고픔이 심할 때의 시간 보정(%).
pub const HUNGER_PENALTY_PERCENT: i32 = 20;
/// 체력이 낮을 때의 시간 보정(%).
pub const LOW_HEALTH_PENALTY_PERCENT: i32 = 25;

/// 기본 확률이 1~99인 행동의 최종 성공률 상한(%).
/// 기본 확률이 0이거나 100인 확정 행동은 이 상한을 받지 않는다.
pub const SUCCESS_CAP_PERCENT: i32 = 95;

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
    /// 성공 판정 뒤에 한 번 더 굴리는 어획표. 비어 있으면 아무것도 더 주지 않는다.
    #[serde(default)]
    pub catch_table: Vec<CatchRow>,
    /// 어획표를 굴리는 횟수의 하한. 생략하면 1이다.
    #[serde(default = "default_catch_count")]
    pub catch_count_min: u32,
    /// 어획표를 굴리는 횟수의 상한. 생략하면 1이다.
    #[serde(default = "default_catch_count")]
    pub catch_count_max: u32,
    /// 참이면 바다 날씨에 성공 확률이 깎이고 폭풍에는 막힌다.
    #[serde(default)]
    pub sea_affected: bool,
    /// 일기예보처럼 정해진 시간대에만 여는 행동의 `[여는 시, 닫는 시)` 목록.
    #[serde(default)]
    pub broadcast_windows: Vec<(u32, u32)>,
    /// 이 행동을 하려면 들고 있어야 하는 물건. 착용한 물건은 세지 않는다.
    #[serde(default)]
    pub requires_item: Option<ItemCount>,
    /// 요리에 쓰는 재료 목록. 가방과 보관함을 함께 센다.
    #[serde(default)]
    pub ingredients: Vec<Ingredient>,
    /// 여는 시각(0~23시). `closes_at_hour`와 함께 있어야 한다.
    #[serde(default)]
    pub opens_at_hour: Option<u32>,
    /// 닫는 시각(0~23시). 이 시각부터는 닫혀 있다.
    #[serde(default)]
    pub closes_at_hour: Option<u32>,
    /// 마친 뒤 이 일수만큼 다시 할 수 없다. 0이면 제한이 없다.
    #[serde(default)]
    pub cooldown_days: u32,
    pub success: ActionOutcome,
    pub failure: ActionOutcome,
}

/// 어획 횟수의 기본값. 기존 행동은 한 마리씩 낚는다.
const fn default_catch_count() -> u32 {
    1
}

impl ActionDef {
    /// 주어진 시각(0~23)에 이 행동을 할 수 있는지. 시각 제한이 없으면 늘 열려 있다.
    pub fn is_open_at(&self, hour: u32) -> bool {
        if !self.broadcast_windows.is_empty() {
            return self
                .broadcast_windows
                .iter()
                .any(|(opens, closes)| *opens <= hour && hour < *closes);
        }
        match (self.opens_at_hour, self.closes_at_hour) {
            (Some(opens), Some(closes)) => opens <= hour && hour < closes,
            _ => true,
        }
    }

    /// 닫혀 있을 때 보여 줄 코어 문구. 열려 있으면 `None`.
    pub fn closed_reason(&self, hour: u32) -> Option<String> {
        if self.is_open_at(hour) {
            return None;
        }
        if !self.broadcast_windows.is_empty() {
            let windows = self
                .broadcast_windows
                .iter()
                .map(|(opens, closes)| format!("{opens:02}–{closes:02}"))
                .collect::<Vec<_>>()
                .join(", ");
            return Some(format!("예보 방송 시간이 아니다 ({windows}시)"));
        }
        self.opens_at_hour
            .map(|opens| format!("{opens:02}:00에 연다"))
    }

    /// 어획표의 유효 가중치. 어업 기술이 높을수록 비싼 물고기의 무게가 는다.
    pub fn catch_weights(&self, player: &Player) -> Vec<u32> {
        let fishing = i64::from(player.skill("fishing"));
        self.catch_table
            .iter()
            .map(|row| {
                let raw = i64::from(row.weight) + fishing * i64::from(row.skill_bonus);
                u32::try_from(raw.max(0)).unwrap_or(u32::MAX)
            })
            .collect()
    }
}

/// 어획표 한 줄.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct CatchRow {
    pub id: String,
    pub weight: i32,
    /// 어업 기술 1포인트당 가중치 변화. 음수면 기술이 높을수록 덜 잡힌다.
    #[serde(default)]
    pub skill_bonus: i32,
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
    pub grant_items: Vec<ItemCount>,
    /// 결과로 소비하는 아이템. uid가 낮은 것부터 빠진다.
    #[serde(default)]
    pub consume_items: Vec<ItemCount>,
    /// 참이면 착용 중인 속옷 내구도를 최대치로 되돌린다.
    #[serde(default)]
    pub restore_worn_underwear: bool,
}

/// 아이템 id와 개수 한 줄.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ItemCount {
    pub id: String,
    #[serde(default)]
    pub count: u32,
}

/// 요리 재료 한 줄. `key`가 참인 재료가 모자라면 선택지에서 빠진다.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Ingredient {
    pub id: String,
    #[serde(default)]
    pub count: u32,
    /// 참이면 이 재료가 없을 때 행동을 목록에서 뺀다.
    #[serde(default)]
    pub key: bool,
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
            WeatherKind::Snow => percent += SNOW_OUTDOOR_PENALTY_PERCENT,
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
/// 기본 확률이 1~99인 행동은 95%를 넘지 않는다.
pub fn success_chance(def: &ActionDef, player: &Player) -> i32 {
    finalize_chance(def.base_success_chance, raw_chance(def, player))
}

/// 생체리듬·피로 같은 몸 상태 보정을 더한 성공 확률(%).
///
/// 기본 확률이 0과 100 사이일 때만 `extra`를 더하고, 확정 행동(0·100)은
/// 기존 규칙 그대로 둔다. 목록 미리보기와 실제 판정이 함께 쓴다.
pub fn success_chance_adjusted(def: &ActionDef, player: &Player, extra: i32) -> i32 {
    if def.base_success_chance <= 0 || def.base_success_chance >= 100 {
        return success_chance(def, player);
    }
    finalize_chance(def.base_success_chance, raw_chance(def, player) + extra)
}

/// 기본 확률에 따라 최종 성공 확률을 자른다.
fn finalize_chance(base_success_chance: i32, raw: i32) -> i32 {
    if (1..=99).contains(&base_success_chance) {
        raw.clamp(0, SUCCESS_CAP_PERCENT)
    } else {
        raw.clamp(0, 100)
    }
}

/// 기본 확률에 데이터 보정을 더한 값. 자르지 않는다.
fn raw_chance(def: &ActionDef, player: &Player) -> i32 {
    def.chance_modifiers
        .iter()
        .fold(
            def.base_success_chance,
            |chance, modifier| match ModifierSource::parse(&modifier.source) {
                Some(source) => chance + source.bonus(player, modifier.per_point),
                None => chance,
            },
        )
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
            consume_items: Vec::new(),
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
            catch_table: Vec::new(),
            catch_count_min: 1,
            catch_count_max: 1,
            sea_affected: false,
            broadcast_windows: Vec::new(),
            requires_item: None,
            ingredients: Vec::new(),
            opens_at_hour: None,
            closes_at_hour: None,
            cooldown_days: 0,
            success: outcome("성공"),
            failure: outcome("실패"),
        }
    }

    #[test]
    fn rain_and_snow_increase_outdoor_duration_only() {
        let vitals = Vitals::starter();
        assert_eq!(modified_minutes(10, true, WeatherKind::Rain, &vitals), 15);
        assert_eq!(modified_minutes(10, false, WeatherKind::Rain, &vitals), 10);
        assert_eq!(modified_minutes(10, true, WeatherKind::Snow, &vitals), 15);
        assert_eq!(modified_minutes(10, false, WeatherKind::Snow, &vitals), 10);
        assert_eq!(SNOW_OUTDOOR_PENALTY_PERCENT, RAIN_OUTDOOR_PENALTY_PERCENT);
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
        assert_eq!(success_chance(&high, &player), 95);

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
        // 50 + 2*5 + 10 + 0 + 40 + (15-50)*-1 = 145 → 상한 95.
        assert_eq!(success_chance(&def, &player), 95);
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

    fn catch_table_action() -> ActionDef {
        let mut def = action(100, Vec::new());
        def.catch_table = vec![
            CatchRow {
                id: "halfbeak".to_string(),
                weight: 62,
                skill_bonus: -4,
            },
            CatchRow {
                id: "rockfish".to_string(),
                weight: 24,
                skill_bonus: 1,
            },
            CatchRow {
                id: "black_rockfish".to_string(),
                weight: 10,
                skill_bonus: 2,
            },
            CatchRow {
                id: "black_sea_bream".to_string(),
                weight: 4,
                skill_bonus: 1,
            },
        ];
        def
    }

    #[test]
    fn catch_weights_follow_the_fishing_skill() {
        let def = catch_table_action();
        let mut player = Player::starter();
        player.skills.insert("fishing".to_string(), 0);
        assert_eq!(def.catch_weights(&player), vec![62, 24, 10, 4]);
        player.skills.insert("fishing".to_string(), 2);
        assert_eq!(def.catch_weights(&player), vec![54, 26, 14, 6]);
        player.skills.insert("fishing".to_string(), 10);
        assert_eq!(def.catch_weights(&player), vec![22, 34, 30, 14]);
        // 어업 16 이상이면 학공치 무게가 0으로 잘린다.
        player.skills.insert("fishing".to_string(), 16);
        assert_eq!(def.catch_weights(&player)[0], 0);
    }

    #[test]
    fn condition_bonus_applies_only_between_zero_and_hundred() {
        let player = Player::starter();
        let open = action(50, Vec::new());
        assert_eq!(success_chance_adjusted(&open, &player, -5), 45);
        assert_eq!(success_chance_adjusted(&open, &player, 30), 80);
        assert_eq!(success_chance_adjusted(&open, &player, 60), 95);

        let certain = action(100, Vec::new());
        assert_eq!(success_chance_adjusted(&certain, &player, -25), 100);
        let hopeless = action(0, Vec::new());
        assert_eq!(success_chance_adjusted(&hopeless, &player, 25), 0);
    }

    #[test]
    fn opening_hours_are_half_open() {
        let mut def = action(100, Vec::new());
        assert!(def.is_open_at(3));
        assert_eq!(def.closed_reason(3), None);

        def.opens_at_hour = Some(8);
        def.closes_at_hour = Some(18);
        assert!(!def.is_open_at(7));
        assert!(def.is_open_at(8));
        assert!(def.is_open_at(17));
        assert!(!def.is_open_at(18));
        assert!(!def.is_open_at(23));
        assert_eq!(def.closed_reason(7).as_deref(), Some("08:00에 연다"));
        assert_eq!(def.closed_reason(17), None);
    }
}
