//! `content/` JSON 로더와 참조 무결성 검사.

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::action::{ActionDef, ModifierSource};
use crate::balance::Balance;
use crate::climate::{ClimateNormals, MonthClimate};
use crate::finance::FinanceDef;
use crate::item::{ItemDef, Items, StarterItem};
use crate::sea::SeaDef;
use crate::solar::{SolarTerm, SolarTerms};
use crate::world::{LocationDef, World, ZoneDef};

/// zones.json 파일 구조.
#[derive(Debug, Deserialize)]
struct ZonesFile {
    zones: Vec<ZoneDef>,
}

/// locations.json 파일 구조.
#[derive(Debug, Deserialize)]
struct LocationsFile {
    start_location: String,
    emergency_destination: String,
    #[serde(default)]
    locations: Vec<LocationDef>,
}

/// actions.json 파일 구조.
#[derive(Debug, Deserialize)]
struct ActionsFile {
    #[serde(default)]
    actions: Vec<ActionDef>,
}

/// items.json 파일 구조.
#[derive(Debug, Deserialize)]
struct ItemsFile {
    /// 가방 없이 들 수 있는 개수.
    carry_limit: u32,
    #[serde(default)]
    items: Vec<ItemDef>,
    #[serde(default)]
    starter: Vec<StarterItem>,
}

/// solar_terms.json 파일 구조.
#[derive(Debug, Deserialize)]
struct SolarTermsFile {
    #[serde(default)]
    terms: Vec<SolarTerm>,
}

/// climate.json 파일 구조.
#[derive(Debug, Deserialize)]
struct ClimateFile {
    #[serde(default)]
    source: String,
    record_high_c_tenths: i32,
    record_low_c_tenths: i32,
    #[serde(default)]
    months: Vec<MonthClimate>,
}

/// 검증된 게임 콘텐츠.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Content {
    pub world: World,
    pub actions: Vec<ActionDef>,
    pub items: Items,
    pub solar: SolarTerms,
    pub climate: ClimateNormals,
    pub balance: Balance,
    pub finance: FinanceDef,
    pub sea: SeaDef,
}

/// 콘텐츠 로딩 오류.
#[derive(Debug)]
pub enum ContentError {
    /// 파일을 읽지 못했다.
    Io { path: String, message: String },
    /// JSON 해석에 실패했다.
    Parse { file: String, message: String },
    /// 참조 무결성 검사에 실패했다.
    Validation(String),
}

impl fmt::Display for ContentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ContentError::Io { path, message } => {
                write!(f, "콘텐츠 파일을 읽지 못했다 ({path}): {message}")
            }
            ContentError::Parse { file, message } => {
                write!(f, "콘텐츠 JSON 해석에 실패했다 ({file}): {message}")
            }
            ContentError::Validation(message) => write!(f, "콘텐츠 검증 실패: {message}"),
        }
    }
}

impl std::error::Error for ContentError {}

impl Content {
    /// `content/` 디렉터리에서 JSON 파일들을 읽어 검증한다.
    pub fn load_dir(dir: &Path) -> Result<Self, ContentError> {
        let zones = read_file(dir, "zones.json")?;
        let locations = read_file(dir, "locations.json")?;
        let actions = read_file(dir, "actions.json")?;
        let items = read_file(dir, "items.json")?;
        let solar = read_file(dir, "solar_terms.json")?;
        let climate = read_file(dir, "climate.json")?;
        let balance_json = read_file(dir, "balance.json")?;
        let balance: Balance = parse("balance.json", &balance_json)?;
        let finance_json = read_file(dir, "finance.json")?;
        let finance: FinanceDef = parse("finance.json", &finance_json)?;
        let sea_json = read_file(dir, "sea.json")?;
        let sea: SeaDef = parse("sea.json", &sea_json)?;
        Self::from_json_with_rules(
            &zones, &locations, &actions, &items, &solar, &climate, balance, finance, sea,
        )
    }

    /// JSON 문자열에서 콘텐츠를 만든다. 난이도·금융·바다 수치는 기본값을 쓴다.
    pub fn from_json(
        zones_json: &str,
        locations_json: &str,
        actions_json: &str,
        items_json: &str,
        solar_json: &str,
        climate_json: &str,
    ) -> Result<Self, ContentError> {
        Self::from_json_with_rules(
            zones_json,
            locations_json,
            actions_json,
            items_json,
            solar_json,
            climate_json,
            Balance::default(),
            FinanceDef::default(),
            SeaDef::default(),
        )
    }

    /// JSON 문자열과 난이도·금융·바다 수치에서 콘텐츠를 만든다.
    #[allow(clippy::too_many_arguments)]
    pub fn from_json_with_rules(
        zones_json: &str,
        locations_json: &str,
        actions_json: &str,
        items_json: &str,
        solar_json: &str,
        climate_json: &str,
        balance: Balance,
        finance: FinanceDef,
        sea: SeaDef,
    ) -> Result<Self, ContentError> {
        let zones: ZonesFile = parse("zones.json", zones_json)?;
        let locations: LocationsFile = parse("locations.json", locations_json)?;
        let actions: ActionsFile = parse("actions.json", actions_json)?;
        let items: ItemsFile = parse("items.json", items_json)?;
        let solar: SolarTermsFile = parse("solar_terms.json", solar_json)?;
        let solar = SolarTerms::new(solar.terms).map_err(ContentError::Validation)?;
        let climate: ClimateFile = parse("climate.json", climate_json)?;
        let climate = ClimateNormals::new(
            climate.months,
            climate.record_high_c_tenths,
            climate.record_low_c_tenths,
            climate.source,
        )
        .map_err(ContentError::Validation)?;
        balance.validate().map_err(ContentError::Validation)?;
        finance.validate().map_err(ContentError::Validation)?;
        sea.validate().map_err(ContentError::Validation)?;

        let world = World::new(
            zones.zones,
            locations.locations,
            &locations.start_location,
            &locations.emergency_destination,
        )
        .map_err(ContentError::Validation)?;

        let items = Items::new(items.items, items.starter, items.carry_limit)
            .map_err(ContentError::Validation)?;

        let mut action_ids = BTreeSet::new();
        for action in &actions.actions {
            if action.id.trim().is_empty() {
                return Err(ContentError::Validation("행동 id가 비어 있다".to_string()));
            }
            if !action_ids.insert(action.id.clone()) {
                return Err(ContentError::Validation(format!(
                    "중복된 행동 id: {}",
                    action.id
                )));
            }
            if world.location(&action.location_id).is_none() {
                return Err(ContentError::Validation(format!(
                    "행동 '{}'이(가) 존재하지 않는 장소 '{}'을(를) 가리킨다",
                    action.id, action.location_id
                )));
            }
            if action.cost_krw < 0 {
                return Err(ContentError::Validation(format!(
                    "행동 '{}'의 선불 비용이 음수다: {}",
                    action.id, action.cost_krw
                )));
            }
            if action.base_minutes == 0 {
                return Err(ContentError::Validation(format!(
                    "행동 '{}'의 기본 소요 시간이 0분이다",
                    action.id
                )));
            }
            if !(0..=100).contains(&action.base_success_chance) {
                return Err(ContentError::Validation(format!(
                    "행동 '{}'의 기본 성공 확률이 0~100 범위를 벗어났다",
                    action.id
                )));
            }
            for modifier in &action.chance_modifiers {
                if ModifierSource::parse(&modifier.source).is_none() {
                    return Err(ContentError::Validation(format!(
                        "행동 '{}'의 성공 확률 보정 출처가 잘못되었다: {}",
                        action.id, modifier.source
                    )));
                }
            }
            for gain in [&action.success.skill_gain, &action.failure.skill_gain]
                .into_iter()
                .flatten()
            {
                if gain.id.trim().is_empty() {
                    return Err(ContentError::Validation(format!(
                        "행동 '{}'의 기술 습득 id가 비어 있다",
                        action.id
                    )));
                }
            }
            for grant in [&action.success.grant_items, &action.failure.grant_items]
                .into_iter()
                .flatten()
            {
                if items.get(&grant.id).is_none() {
                    return Err(ContentError::Validation(format!(
                        "행동 '{}'이(가) 존재하지 않는 아이템 '{}'을(를) 준다",
                        action.id, grant.id
                    )));
                }
            }
            if let Some(requirement) = &action.requires_item
                && items.get(&requirement.id).is_none()
            {
                return Err(ContentError::Validation(format!(
                    "행동 '{}'이(가) 존재하지 않는 아이템 '{}'을(를) 요구한다",
                    action.id, requirement.id
                )));
            }
            if action.requires_item.is_some() && !action.ingredients.is_empty() {
                return Err(ContentError::Validation(format!(
                    "행동 '{}'은(는) requires_item과 ingredients를 함께 가질 수 없다",
                    action.id
                )));
            }
            let mut ingredient_ids = BTreeSet::new();
            for ingredient in &action.ingredients {
                if items.get(&ingredient.id).is_none() {
                    return Err(ContentError::Validation(format!(
                        "행동 '{}'이(가) 존재하지 않는 재료 '{}'을(를) 쓴다",
                        action.id, ingredient.id
                    )));
                }
                if ingredient.count < 1 {
                    return Err(ContentError::Validation(format!(
                        "행동 '{}'의 재료 '{}' 개수가 1 미만이다: {}",
                        action.id, ingredient.id, ingredient.count
                    )));
                }
                if !ingredient_ids.insert(ingredient.id.clone()) {
                    return Err(ContentError::Validation(format!(
                        "행동 '{}'의 재료 '{}'이(가) 중복되었다",
                        action.id, ingredient.id
                    )));
                }
            }
            for consume in [&action.success.consume_items, &action.failure.consume_items]
                .into_iter()
                .flatten()
            {
                if items.get(&consume.id).is_none() {
                    return Err(ContentError::Validation(format!(
                        "행동 '{}'이(가) 존재하지 않는 아이템 '{}'을(를) 소비한다",
                        action.id, consume.id
                    )));
                }
            }
            for row in &action.catch_table {
                if items.get(&row.id).is_none() {
                    return Err(ContentError::Validation(format!(
                        "행동 '{}'의 어획표에 존재하지 않는 아이템 '{}'이(가) 있다",
                        action.id, row.id
                    )));
                }
                if row.weight < 1 {
                    return Err(ContentError::Validation(format!(
                        "행동 '{}'의 어획표 '{}' 가중치가 1 미만이다: {}",
                        action.id, row.id, row.weight
                    )));
                }
            }
            if !action.catch_table.is_empty()
                && action
                    .catch_table
                    .iter()
                    .map(|row| i64::from(row.weight))
                    .sum::<i64>()
                    <= 0
            {
                return Err(ContentError::Validation(format!(
                    "행동 '{}'의 어획표 가중치 합이 0이다",
                    action.id
                )));
            }
            match (action.opens_at_hour, action.closes_at_hour) {
                (Some(opens), Some(closes)) => {
                    if opens > 23 || closes > 23 {
                        return Err(ContentError::Validation(format!(
                            "행동 '{}'의 영업 시각이 0~23 범위를 벗어났다",
                            action.id
                        )));
                    }
                    if opens >= closes {
                        return Err(ContentError::Validation(format!(
                            "행동 '{}'의 여는 시각({opens})이 닫는 시각({closes})보다 앞서지 않는다",
                            action.id
                        )));
                    }
                }
                (None, None) => {}
                _ => {
                    return Err(ContentError::Validation(format!(
                        "행동 '{}'의 영업 시각은 여는 시각과 닫는 시각을 함께 적어야 한다",
                        action.id
                    )));
                }
            }
            if action.catch_count_min < 1 {
                return Err(ContentError::Validation(format!(
                    "행동 '{}'의 어획 횟수 하한이 1 미만이다",
                    action.id
                )));
            }
            if action.catch_count_max < action.catch_count_min {
                return Err(ContentError::Validation(format!(
                    "행동 '{}'의 어획 횟수 상한이 하한보다 작다",
                    action.id
                )));
            }
            if !action.broadcast_windows.is_empty()
                && (action.opens_at_hour.is_some() || action.closes_at_hour.is_some())
            {
                return Err(ContentError::Validation(format!(
                    "행동 '{}'은(는) 영업 시각과 방송 시간대를 함께 가질 수 없다",
                    action.id
                )));
            }
            for (opens, closes) in &action.broadcast_windows {
                if *opens > 23 || *closes > 23 {
                    return Err(ContentError::Validation(format!(
                        "행동 '{}'의 방송 시간대가 0~23 범위를 벗어났다",
                        action.id
                    )));
                }
                if opens >= closes {
                    return Err(ContentError::Validation(format!(
                        "행동 '{}'의 방송 여는 시각({opens})이 닫는 시각({closes})보다 앞서지 않는다",
                        action.id
                    )));
                }
            }
        }

        Ok(Self {
            world,
            actions: actions.actions,
            items,
            solar,
            climate,
            balance,
            finance,
            sea,
        })
    }

    /// 장소에 배치된 행동들.
    pub fn actions_at<'a>(&'a self, location_id: &'a str) -> impl Iterator<Item = &'a ActionDef> {
        self.actions
            .iter()
            .filter(move |action| action.location_id == location_id)
    }

    /// id로 행동을 찾는다.
    pub fn action(&self, action_id: &str) -> Option<&ActionDef> {
        self.actions.iter().find(|action| action.id == action_id)
    }
}

fn read_file(dir: &Path, name: &str) -> Result<String, ContentError> {
    let path = dir.join(name);
    fs::read_to_string(&path).map_err(|error| ContentError::Io {
        path: path.display().to_string(),
        message: error.to_string(),
    })
}

fn parse<T: for<'de> Deserialize<'de>>(file: &'static str, json: &str) -> Result<T, ContentError> {
    serde_json::from_str(json).map_err(|error| ContentError::Parse {
        file: file.to_string(),
        message: error.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::ItemSlot;

    fn solar() -> String {
        crate::solar::test_json()
    }

    fn climate() -> String {
        crate::climate::test_json()
    }

    const ZONES: &str = r#"{
        "zones": [
            { "id": "village", "name": "마을", "description": "주거 구역", "map": { "x": 30, "y": 60 } }
        ]
    }"#;

    const LOCATIONS: &str = r#"{
        "start_location": "home",
        "emergency_destination": "home",
        "locations": [
            {
                "id": "home",
                "zone_id": "village",
                "name": "집",
                "description": "작은 집",
                "map": { "x": 0, "y": 0 },
                "sheltered": true,
                "connections": [
                    { "to": "hall", "base_minutes": 4, "outdoor": true }
                ]
            },
            {
                "id": "hall",
                "zone_id": "village",
                "name": "회관",
                "description": "마을 회관",
                "map": { "x": 0, "y": 2 },
                "sheltered": false,
                "connections": [
                    { "to": "home", "base_minutes": 4, "outdoor": true }
                ]
            }
        ]
    }"#;

    const ACTIONS: &str = r#"{
        "actions": [
            {
                "id": "rest",
                "name": "휴식",
                "location_id": "home",
                "description": "쉰다",
                "base_minutes": 30,
                "base_success_chance": 100,
                "chance_modifiers": [
                    { "source": "skill:fishing", "per_point": 1 }
                ],
                "success": { "message": "쉬었다", "stress": -5 },
                "failure": { "message": "쉬지 못했다" }
            }
        ]
    }"#;

    const ITEMS: &str = r#"{
        "carry_limit": 6,
        "items": [
            { "id": "shirt", "name": "셔츠", "description": "긴소매", "slot": "top", "warmth": 4 },
            { "id": "bag", "name": "가방", "description": "천 가방", "slot": "bag", "capacity": 4 },
            {
                "id": "underwear",
                "name": "속옷",
                "description": "면",
                "slot": "underwear",
                "warmth": 1,
                "max_durability": 10
            },
            { "id": "rope", "name": "밧줄", "description": "밧줄" }
        ],
        "starter": [
            { "id": "shirt", "equipped": true },
            { "id": "underwear", "equipped": true },
            { "id": "bag", "equipped": true },
            { "id": "rope" }
        ]
    }"#;

    #[test]
    fn loads_valid_fixture() {
        let content =
            Content::from_json(ZONES, LOCATIONS, ACTIONS, ITEMS, &solar(), &climate()).unwrap();
        assert_eq!(content.world.start_location(), "home");
        assert_eq!(content.actions_at("home").count(), 1);
        assert_eq!(content.actions_at("hall").count(), 0);
        assert!(content.action("rest").is_some());
        assert_eq!(content.items.carry_limit(), 6);
        assert_eq!(content.items.starter().len(), 4);
        assert_eq!(
            content.items.get("bag").and_then(|def| def.slot),
            Some(ItemSlot::Bag)
        );
        assert!(content.items.get("ghost").is_none());
        assert_eq!(content.action("rest").unwrap().cooldown_days, 0);
        assert_eq!(content.balance, Balance::default());
    }

    #[test]
    fn rejects_unknown_zone_reference() {
        let broken = LOCATIONS.replace(
            "\"zone_id\": \"village\",\n                \"name\": \"회관\"",
            "\"zone_id\": \"ghost\",\n                \"name\": \"회관\"",
        );
        let error =
            Content::from_json(ZONES, &broken, ACTIONS, ITEMS, &solar(), &climate()).unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_unknown_connection_target() {
        let broken = LOCATIONS.replace(
            "{ \"to\": \"hall\", \"base_minutes\": 4, \"outdoor\": true }",
            "{ \"to\": \"nowhere\", \"base_minutes\": 4, \"outdoor\": true }",
        );
        assert!(Content::from_json(ZONES, &broken, ACTIONS, ITEMS, &solar(), &climate()).is_err());
    }

    #[test]
    fn rejects_location_without_sheltered_flag() {
        let broken = LOCATIONS.replacen("        \"sheltered\": true,\n", "", 1);
        let error =
            Content::from_json(ZONES, &broken, ACTIONS, ITEMS, &solar(), &climate()).unwrap_err();
        assert!(matches!(error, ContentError::Parse { .. }));
    }

    #[test]
    fn missing_sleep_spot_defaults_to_false() {
        // 시험 장소 JSON에는 sleep_spot이 없다.
        assert!(!LOCATIONS.contains("sleep_spot"));
        let content =
            Content::from_json(ZONES, LOCATIONS, ACTIONS, ITEMS, &solar(), &climate()).unwrap();
        assert!(
            content
                .world
                .locations()
                .all(|location| !location.sleep_spot)
        );
        let with_spot = LOCATIONS.replacen(
            "\"sheltered\": true,",
            "\"sheltered\": true,\n                \"sleep_spot\": true,",
            1,
        );
        let content =
            Content::from_json(ZONES, &with_spot, ACTIONS, ITEMS, &solar(), &climate()).unwrap();
        assert!(content.world.location("home").unwrap().sleep_spot);
        assert!(!content.world.location("hall").unwrap().sleep_spot);
    }

    #[test]
    fn rejects_broken_solar_terms_through_the_loader() {
        for broken in [
            "{ broken",
            "{}",
            "{\"terms\": []}",
            "{\"terms\": [{\"name\": \"\", \"month\": 1, \"day\": 1, \"sunrise_minute\": 0, \"sunset_minute\": 1}]}",
        ] {
            let error = Content::from_json(ZONES, LOCATIONS, ACTIONS, ITEMS, broken, &climate())
                .unwrap_err();
            assert!(
                matches!(
                    error,
                    ContentError::Parse { .. } | ContentError::Validation(_)
                ),
                "깨진 절기 표는 거부되어야 한다: {broken}"
            );
        }
    }

    #[test]
    fn rejects_broken_climate_through_the_loader() {
        for broken in [
            "{ broken".to_string(),
            "{\"record_high_c_tenths\": 400, \"record_low_c_tenths\": -200, \"months\": []}"
                .to_string(),
            crate::climate::test_json().replacen("\"month\": 1", "\"month\": 2", 1),
            crate::climate::test_json().replacen(
                "\"snow_days_tenths\": 0",
                "\"snow_days_tenths\": 101",
                1,
            ),
        ] {
            let error = Content::from_json(ZONES, LOCATIONS, ACTIONS, ITEMS, &solar(), &broken)
                .unwrap_err();
            assert!(
                matches!(
                    error,
                    ContentError::Parse { .. } | ContentError::Validation(_)
                ),
                "깨진 기후 표는 거부되어야 한다: {broken}"
            );
        }
    }

    #[test]
    fn rejects_unknown_action_location() {
        let broken = ACTIONS.replace("\"location_id\": \"home\"", "\"location_id\": \"ghost\"");
        let error =
            Content::from_json(ZONES, LOCATIONS, &broken, ITEMS, &solar(), &climate()).unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_invalid_modifier_source() {
        let broken = ACTIONS.replace("\"skill:fishing\"", "\"magic:fire\"");
        let error =
            Content::from_json(ZONES, LOCATIONS, &broken, ITEMS, &solar(), &climate()).unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_negative_action_cost() {
        let broken = ACTIONS.replace(
            "\"base_minutes\": 30,",
            "\"cost_krw\": -100,\n                \"base_minutes\": 30,",
        );
        let error =
            Content::from_json(ZONES, LOCATIONS, &broken, ITEMS, &solar(), &climate()).unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_duplicate_action_ids() {
        let body = ACTIONS
            .split_once('[')
            .and_then(|(_, rest)| rest.rsplit_once(']'))
            .map(|(body, _)| body.trim())
            .unwrap();
        let doubled = format!(r#"{{ "actions": [ {body}, {body} ] }}"#);
        let error = Content::from_json(ZONES, LOCATIONS, &doubled, ITEMS, &solar(), &climate())
            .unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_grant_of_unknown_item() {
        let broken = ACTIONS.replace(
            "\"success\": { \"message\": \"쉬었다\", \"stress\": -5 }",
            "\"success\": { \"message\": \"쉬었다\", \"grant_items\": [ { \"id\": \"ghost\", \"count\": 1 } ] }",
        );
        let error =
            Content::from_json(ZONES, LOCATIONS, &broken, ITEMS, &solar(), &climate()).unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_duplicate_item_ids() {
        let doubled = ITEMS.replace(
            "{ \"id\": \"rope\", \"name\": \"밧줄\", \"description\": \"밧줄\" }",
            "{ \"id\": \"rope\", \"name\": \"밧줄\", \"description\": \"밧줄\" }, { \"id\": \"rope\", \"name\": \"밧줄\", \"description\": \"밧줄\" }",
        );
        let error = Content::from_json(ZONES, LOCATIONS, ACTIONS, &doubled, &solar(), &climate())
            .unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_unknown_item_slot() {
        let broken = ITEMS.replace("\"slot\": \"top\"", "\"slot\": \"gloves\"");
        let error = Content::from_json(ZONES, LOCATIONS, ACTIONS, &broken, &solar(), &climate())
            .unwrap_err();
        assert!(matches!(error, ContentError::Parse { .. }));
    }

    #[test]
    fn rejects_bag_without_capacity() {
        let broken = ITEMS.replace("\"capacity\": 4", "\"capacity\": 0");
        let error = Content::from_json(ZONES, LOCATIONS, ACTIONS, &broken, &solar(), &climate())
            .unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_underwear_without_durability() {
        let broken = ITEMS.replace("\"max_durability\": 10", "\"max_durability\": 0");
        let error = Content::from_json(ZONES, LOCATIONS, ACTIONS, &broken, &solar(), &climate())
            .unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_starter_with_unknown_id() {
        let broken = ITEMS.replace("{ \"id\": \"rope\" }", "{ \"id\": \"ghost\" }");
        let error = Content::from_json(ZONES, LOCATIONS, ACTIONS, &broken, &solar(), &climate())
            .unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_starter_wearing_two_items_in_one_slot() {
        let broken = ITEMS.replace(
            "{ \"id\": \"rope\" }",
            "{ \"id\": \"shirt\", \"equipped\": true }",
        );
        let error = Content::from_json(ZONES, LOCATIONS, ACTIONS, &broken, &solar(), &climate())
            .unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_starter_wearing_an_item_without_slot() {
        let broken = ITEMS.replace(
            "{ \"id\": \"rope\" }",
            "{ \"id\": \"rope\", \"equipped\": true }",
        );
        let error = Content::from_json(ZONES, LOCATIONS, ACTIONS, &broken, &solar(), &climate())
            .unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_malformed_json() {
        let error =
            Content::from_json("{", LOCATIONS, ACTIONS, ITEMS, &solar(), &climate()).unwrap_err();
        assert!(matches!(error, ContentError::Parse { .. }));
    }

    #[test]
    fn loads_committed_content_files() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let content = Content::load_dir(&dir).expect("content/ 파일을 읽어야 한다");

        let zone_names: BTreeSet<&str> = content
            .world
            .zones()
            .map(|zone| zone.name.as_str())
            .collect();
        for expected in ["마을", "마을 중앙", "항구"] {
            assert!(zone_names.contains(expected), "구역 누락: {expected}");
        }

        assert!(!content.actions.is_empty());
        assert!(
            content
                .world
                .location(content.world.start_location())
                .is_some()
        );
        assert!(
            content
                .world
                .location(content.world.emergency_destination())
                .is_some()
        );
        for location in content.world.locations() {
            for connection in &location.connections {
                assert!(content.world.location(&connection.to).is_some());
            }
        }

        // 시작 복장이 일곱 의복 슬롯을 채운다.
        let mut worn = BTreeSet::new();
        for row in content.items.starter() {
            let def = content
                .items
                .get(&row.id)
                .unwrap_or_else(|| panic!("시작 소지품 id 누락: {}", row.id));
            if row.equipped {
                let slot = def
                    .slot
                    .expect("착용하는 시작 소지품에는 슬롯이 있어야 한다");
                assert!(worn.insert(slot), "같은 슬롯을 두 번 착용했다: {slot:?}");
            }
        }
        for slot in [
            ItemSlot::Coat,
            ItemSlot::Top,
            ItemSlot::Bottom,
            ItemSlot::Underwear,
            ItemSlot::Socks,
            ItemSlot::Shoes,
            ItemSlot::Bag,
        ] {
            assert!(worn.contains(&slot), "시작 복장 누락: {slot:?}");
        }

        // 마을회관 보급품이 데이터에 있다.
        assert!(content.items.get("cotton_underwear").is_some());

        // Phase 3: 어획표와 매매·요리 행동이 데이터에 있다.
        for fish in ["halfbeak", "rockfish", "black_rockfish", "black_sea_bream"] {
            assert!(content.items.get(fish).is_some(), "생선 누락: {fish}");
        }
        let shore_fishing = content
            .action("shore_fishing")
            .expect("방파제 낚시 행동이 있어야 한다");
        assert_eq!(shore_fishing.catch_table.len(), 4);
        assert_eq!(shore_fishing.success.money_krw, 0);

        for (id, price) in [
            ("sell_halfbeak", 1_500),
            ("sell_rockfish", 3_500),
            ("sell_black_rockfish", 8_000),
            ("sell_black_sea_bream", 20_000),
        ] {
            let action = content
                .action(id)
                .unwrap_or_else(|| panic!("판매 행동 누락: {id}"));
            assert_eq!(action.success.money_krw, price);
            assert_eq!(action.opens_at_hour, Some(8));
            assert_eq!(action.closes_at_hour, Some(18));
            assert!(action.requires_item.is_some());
        }
        // Phase 6: 기존 한 마리 요리는 없어지고 2~3재료 레시피가 대신한다.
        for id in [
            "cook_halfbeak",
            "cook_rockfish",
            "cook_black_rockfish",
            "cook_black_sea_bream",
        ] {
            assert!(content.action(id).is_none(), "옛날 요리 잔재: {id}");
        }
        for (id, price) in [
            ("buy_instant_rice", 1_200),
            ("buy_ramyeon", 700),
            ("buy_eggs", 500),
            ("buy_tofu", 1_200),
            ("buy_radish", 1_000),
            ("buy_bean_sprouts", 800),
            ("buy_kimchi", 2_000),
        ] {
            let action = content
                .action(id)
                .unwrap_or_else(|| panic!("장보기 행동 누락: {id}"));
            assert_eq!(action.success.grant_items.len(), 1);
            assert_eq!(action.cost_krw, price);
            assert_eq!(action.opens_at_hour, Some(8));
            assert_eq!(action.closes_at_hour, Some(18));
        }
        for (id, hunger) in [
            ("cook_ramyeon", -20),
            ("cook_egg_rice", -18),
            ("cook_bean_sprout_gukbap", -26),
            ("cook_kimchi_stew", -34),
            ("cook_halfbeak_grill", -22),
            ("cook_halfbeak_stew", -30),
            ("cook_rockfish_grill", -28),
            ("cook_rockfish_stew", -36),
            ("cook_black_rockfish_grill", -35),
            ("cook_black_rockfish_stew", -42),
            ("cook_black_sea_bream_grill", -35),
            ("cook_black_sea_bream_stew", -42),
        ] {
            let action = content
                .action(id)
                .unwrap_or_else(|| panic!("요리 행동 누락: {id}"));
            assert_eq!(action.success.hunger, hunger);
            assert_eq!(action.opens_at_hour, None);
            assert_eq!(action.closes_at_hour, None);
            assert!(!action.ingredients.is_empty(), "재료 누락: {id}");
        }
        let home = content.world.location("home").expect("집이 있어야 한다");
        let storage = home.storage.as_ref().expect("집 보관함이 있어야 한다");
        assert_eq!(storage.name, "집 보관함");
        assert_eq!(storage.capacity, 20);
        // 기후 평년값이 content/climate.json에서 읽히고 출처가 남는다.
        assert_eq!(content.climate.month(1).unwrap().mean_c_tenths, 17);
        assert_eq!(content.climate.month(12).unwrap().snow_days_tenths, 131);
        assert_eq!(content.climate.record_low_c_tenths(), -136);
        assert_eq!(content.climate.record_high_c_tenths(), 354);
        assert!(content.climate.source().contains("기상청"));
        // Phase 7: 집만 잘 곳이며 절기 24개가 실제로 읽힌다.
        assert!(home.sleep_spot);
        assert_eq!(content.solar.terms().len(), 24);
        assert!(
            content
                .world
                .locations()
                .filter(|location| location.id != "home")
                .all(|location| !location.sleep_spot)
        );
        assert_eq!(
            content.action("mart_noodles").unwrap().opens_at_hour,
            Some(8)
        );

        // 품삯 일의 영업시간·쿨다운·이웃집 품삯.
        for (id, opens, closes, cooldown) in [
            ("help_neighbor_chores", 8, 18, 3),
            ("haul_warehouse_supplies", 8, 18, 2),
            ("assist_repairs", 8, 18, 2),
            ("sort_nets", 6, 18, 1),
            ("unload_catch", 5, 12, 1),
        ] {
            let action = content
                .action(id)
                .unwrap_or_else(|| panic!("품삯 일 누락: {id}"));
            assert_eq!(action.opens_at_hour, Some(opens), "{id} 여는 시각");
            assert_eq!(action.closes_at_hour, Some(closes), "{id} 닫는 시각");
            assert_eq!(action.cooldown_days, cooldown, "{id} 쿨다운");
        }
        assert_eq!(
            content
                .action("help_neighbor_chores")
                .unwrap()
                .success
                .money_krw,
            5_000
        );
        // 낚시와 집안일에는 횟수 제한이 없다.
        for id in ["shore_fishing", "do_laundry", "tidy_home"] {
            assert_eq!(
                content.action(id).unwrap().cooldown_days,
                0,
                "{id}는 제한이 없어야 한다"
            );
        }

        // 난이도 수치가 파일에서 읽히고 기본값과 같다.
        assert_eq!(content.balance, Balance::default());
    }

    #[test]
    fn catch_table_keeps_black_sea_bream_under_ten_percent_at_the_skill_cap() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        let content = Content::load_dir(&dir).expect("content/ 파일을 읽어야 한다");
        let shore_fishing = content.action("shore_fishing").unwrap();
        let mut player = crate::player::Player::starter();
        player
            .skills
            .insert("fishing".to_string(), content.balance.growth.skill_cap);
        let weights = shore_fishing.catch_weights(&player);
        let total: u32 = weights.iter().sum();
        assert!(total > 0);
        let bream_index = shore_fishing
            .catch_table
            .iter()
            .position(|row| row.id == "black_sea_bream")
            .expect("감성돔 행이 있어야 한다");
        assert!(
            weights[bream_index] * 100 <= total * 10,
            "기술 상한에서 감성돔 비중이 10%를 넘는다: {}/{} ",
            weights[bream_index],
            total
        );
    }

    #[test]
    fn invalid_balance_file_is_rejected_by_the_loader() {
        let bad = Balance {
            condition: crate::balance::ConditionBalance {
                temperature_tick_minutes: 0,
                ..Balance::default().condition
            },
            ..Balance::default()
        };
        assert!(matches!(
            Content::from_json_with_rules(
                ZONES,
                LOCATIONS,
                ACTIONS,
                ITEMS,
                &solar(),
                &climate(),
                bad,
                FinanceDef::default(),
                SeaDef::default(),
            ),
            Err(ContentError::Validation(_))
        ));
    }

    fn with_catch_table(table: &str) -> String {
        ACTIONS.replace(
            "\"chance_modifiers\": [",
            &format!("\"catch_table\": {table},\n                \"chance_modifiers\": ["),
        )
    }

    #[test]
    fn accepts_a_valid_catch_table() {
        let json =
            with_catch_table("[ { \"id\": \"rope\", \"weight\": 62, \"skill_bonus\": -4 } ]");
        let content =
            Content::from_json(ZONES, LOCATIONS, &json, ITEMS, &solar(), &climate()).unwrap();
        assert_eq!(content.action("rest").unwrap().catch_table.len(), 1);
    }

    #[test]
    fn rejects_catch_item_that_is_not_an_item() {
        let json = with_catch_table("[ { \"id\": \"ghost\", \"weight\": 10 } ]");
        let error =
            Content::from_json(ZONES, LOCATIONS, &json, ITEMS, &solar(), &climate()).unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_catch_weight_below_one() {
        let json = with_catch_table("[ { \"id\": \"rope\", \"weight\": 0 } ]");
        let error =
            Content::from_json(ZONES, LOCATIONS, &json, ITEMS, &solar(), &climate()).unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    fn with_hours(opens: &str, closes: &str) -> String {
        ACTIONS.replace(
            "\"base_success_chance\": 100,",
            &format!(
                "\"base_success_chance\": 100,\n                \"opens_at_hour\": {opens},\n                \"closes_at_hour\": {closes},"
            ),
        )
    }

    #[test]
    fn accepts_a_complete_opening_window() {
        let content = Content::from_json(
            ZONES,
            LOCATIONS,
            &with_hours("8", "18"),
            ITEMS,
            &solar(),
            &climate(),
        )
        .unwrap();
        let def = content.action("rest").unwrap();
        assert_eq!(def.opens_at_hour, Some(8));
        assert_eq!(def.closes_at_hour, Some(18));
    }

    #[test]
    fn rejects_half_set_inverted_and_out_of_range_hours() {
        let half = ACTIONS.replace(
            "\"base_success_chance\": 100,",
            "\"base_success_chance\": 100,\n                \"opens_at_hour\": 8,",
        );
        assert!(matches!(
            Content::from_json(ZONES, LOCATIONS, &half, ITEMS, &solar(), &climate()).unwrap_err(),
            ContentError::Validation(_)
        ));
        for (opens, closes) in [("18", "8"), ("8", "8"), ("8", "24")] {
            let broken = with_hours(opens, closes);
            assert!(
                matches!(
                    Content::from_json(ZONES, LOCATIONS, &broken, ITEMS, &solar(), &climate())
                        .unwrap_err(),
                    ContentError::Validation(_)
                ),
                "{opens}~{closes} 시각은 거부되어야 한다"
            );
        }
    }

    fn with_action_fragment(fragment: &str) -> String {
        ACTIONS.replace(
            "\"chance_modifiers\": [",
            &format!("{fragment}\n                \"chance_modifiers\": ["),
        )
    }

    #[test]
    fn sea_action_fields_default_and_validate() {
        let content =
            Content::from_json(ZONES, LOCATIONS, ACTIONS, ITEMS, &solar(), &climate()).unwrap();
        let def = content.action("rest").unwrap();
        assert_eq!(def.catch_count_min, 1);
        assert_eq!(def.catch_count_max, 1);
        assert!(!def.sea_affected);
        assert!(def.broadcast_windows.is_empty());

        let valid = with_action_fragment(
            "\"catch_count_min\": 2,\n                \"catch_count_max\": 3,\n                \"sea_affected\": true,\n                \"broadcast_windows\": [[7, 9], [19, 21]],",
        );
        let content =
            Content::from_json(ZONES, LOCATIONS, &valid, ITEMS, &solar(), &climate()).unwrap();
        let def = content.action("rest").unwrap();
        assert_eq!(def.catch_count_min, 2);
        assert_eq!(def.catch_count_max, 3);
        assert!(def.sea_affected);
        assert_eq!(def.broadcast_windows, vec![(7, 9), (19, 21)]);
        assert!(def.is_open_at(8));
        assert!(!def.is_open_at(10));
        assert_eq!(
            def.closed_reason(10).as_deref(),
            Some("예보 방송 시간이 아니다 (07–09, 19–21시)")
        );

        for fragment in [
            "\"catch_count_min\": 0,",
            "\"catch_count_min\": 3,\n                \"catch_count_max\": 2,",
            "\"broadcast_windows\": [[9, 7]],",
            "\"broadcast_windows\": [[8, 24]],",
            "\"broadcast_windows\": [[8, 9]],\n                \"opens_at_hour\": 8,\n                \"closes_at_hour\": 18,",
        ] {
            let broken = with_action_fragment(fragment);
            assert!(
                matches!(
                    Content::from_json(ZONES, LOCATIONS, &broken, ITEMS, &solar(), &climate())
                        .unwrap_err(),
                    ContentError::Validation(_)
                ),
                "잘못된 바다 행동 값은 거부되어야 한다: {fragment}"
            );
        }
    }

    #[test]
    fn rejects_unknown_required_and_consumed_items() {
        let required = ACTIONS.replace(
            "\"chance_modifiers\": [",
            "\"requires_item\": { \"id\": \"ghost\", \"count\": 1 },\n                \"chance_modifiers\": [",
        );
        assert!(matches!(
            Content::from_json(ZONES, LOCATIONS, &required, ITEMS, &solar(), &climate())
                .unwrap_err(),
            ContentError::Validation(_)
        ));

        let consumed = ACTIONS.replace(
            "\"success\": { \"message\": \"쉬었다\", \"stress\": -5 }",
            "\"success\": { \"message\": \"쉬었다\", \"consume_items\": [ { \"id\": \"ghost\", \"count\": 1 } ] }",
        );
        assert!(matches!(
            Content::from_json(ZONES, LOCATIONS, &consumed, ITEMS, &solar(), &climate())
                .unwrap_err(),
            ContentError::Validation(_)
        ));
    }

    fn with_ingredients(table: &str) -> String {
        ACTIONS.replace(
            "\"chance_modifiers\": [",
            &format!("\"ingredients\": {table},\n                \"chance_modifiers\": ["),
        )
    }

    #[test]
    fn accepts_valid_ingredients_with_key_defaulting_to_false() {
        let json = with_ingredients(
            "[ { \"id\": \"rope\", \"count\": 1 }, { \"id\": \"shirt\", \"count\": 2, \"key\": true } ]",
        );
        let content =
            Content::from_json(ZONES, LOCATIONS, &json, ITEMS, &solar(), &climate()).unwrap();
        let def = content.action("rest").unwrap();
        assert_eq!(def.ingredients.len(), 2);
        assert!(!def.ingredients[0].key);
        assert!(def.ingredients[1].key);
    }

    #[test]
    fn rejects_bad_ingredients() {
        // 없는 재료 id
        let unknown = with_ingredients("[ { \"id\": \"ghost\", \"count\": 1 } ]");
        assert!(matches!(
            Content::from_json(ZONES, LOCATIONS, &unknown, ITEMS, &solar(), &climate())
                .unwrap_err(),
            ContentError::Validation(_)
        ));
        // 개수 0
        let zero = with_ingredients("[ { \"id\": \"rope\", \"count\": 0 } ]");
        assert!(matches!(
            Content::from_json(ZONES, LOCATIONS, &zero, ITEMS, &solar(), &climate()).unwrap_err(),
            ContentError::Validation(_)
        ));
        // 같은 재료 중복
        let duplicate = with_ingredients(
            "[ { \"id\": \"rope\", \"count\": 1 }, { \"id\": \"rope\", \"count\": 1 } ]",
        );
        assert!(matches!(
            Content::from_json(ZONES, LOCATIONS, &duplicate, ITEMS, &solar(), &climate())
                .unwrap_err(),
            ContentError::Validation(_)
        ));
        // requires_item과 함께 쓰기
        let both = with_ingredients("[ { \"id\": \"rope\", \"count\": 1 } ]").replace(
            "\"chance_modifiers\": [",
            "\"requires_item\": { \"id\": \"rope\", \"count\": 1 },\n                \"chance_modifiers\": [",
        );
        assert!(matches!(
            Content::from_json(ZONES, LOCATIONS, &both, ITEMS, &solar(), &climate()).unwrap_err(),
            ContentError::Validation(_)
        ));
    }

    #[test]
    fn rejects_bad_storage_definitions() {
        // 보관함 두 군데
        let two = LOCATIONS
            .replace(
                "\"sheltered\": true,",
                "\"sheltered\": true,\n                \"storage\": { \"name\": \"보관함\", \"capacity\": 20 },",
            )
            .replace(
                "\"sheltered\": false,",
                "\"sheltered\": false,\n                \"storage\": { \"name\": \"보관함\", \"capacity\": 20 },",
            );
        assert!(matches!(
            Content::from_json(ZONES, &two, ACTIONS, ITEMS, &solar(), &climate()).unwrap_err(),
            ContentError::Validation(_)
        ));
        // 수용량 0
        let zero = LOCATIONS.replace(
            "\"sheltered\": true,",
            "\"sheltered\": true,\n                \"storage\": { \"name\": \"보관함\", \"capacity\": 0 },",
        );
        assert!(matches!(
            Content::from_json(ZONES, &zero, ACTIONS, ITEMS, &solar(), &climate()).unwrap_err(),
            ContentError::Validation(_)
        ));
        // 빈 이름
        let empty = LOCATIONS.replace(
            "\"sheltered\": true,",
            "\"sheltered\": true,\n                \"storage\": { \"name\": \"  \", \"capacity\": 20 },",
        );
        assert!(matches!(
            Content::from_json(ZONES, &empty, ACTIONS, ITEMS, &solar(), &climate()).unwrap_err(),
            ContentError::Validation(_)
        ));
        // 하나는 된다
        let one = LOCATIONS.replace(
            "\"sheltered\": true,",
            "\"sheltered\": true,\n                \"storage\": { \"name\": \"집 보관함\", \"capacity\": 20 },",
        );
        let content =
            Content::from_json(ZONES, &one, ACTIONS, ITEMS, &solar(), &climate()).unwrap();
        assert_eq!(
            content.world.storage_location().unwrap().id,
            "home".to_string()
        );
    }
}
