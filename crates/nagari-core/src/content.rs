//! `content/` JSON 로더와 참조 무결성 검사.

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::action::{ActionDef, ModifierSource};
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

/// 검증된 게임 콘텐츠.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Content {
    pub world: World,
    pub actions: Vec<ActionDef>,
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
    /// `content/` 디렉터리에서 세 JSON 파일을 읽어 검증한다.
    pub fn load_dir(dir: &Path) -> Result<Self, ContentError> {
        let zones = read_file(dir, "zones.json")?;
        let locations = read_file(dir, "locations.json")?;
        let actions = read_file(dir, "actions.json")?;
        Self::from_json(&zones, &locations, &actions)
    }

    /// JSON 문자열에서 콘텐츠를 만든다.
    pub fn from_json(
        zones_json: &str,
        locations_json: &str,
        actions_json: &str,
    ) -> Result<Self, ContentError> {
        let zones: ZonesFile = parse("zones.json", zones_json)?;
        let locations: LocationsFile = parse("locations.json", locations_json)?;
        let actions: ActionsFile = parse("actions.json", actions_json)?;

        let world = World::new(
            zones.zones,
            locations.locations,
            &locations.start_location,
            &locations.emergency_destination,
        )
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
        }

        Ok(Self {
            world,
            actions: actions.actions,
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

    const ZONES: &str = r#"{
        "zones": [
            { "id": "village", "name": "마을", "description": "주거 구역" }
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

    #[test]
    fn loads_valid_fixture() {
        let content = Content::from_json(ZONES, LOCATIONS, ACTIONS).unwrap();
        assert_eq!(content.world.start_location(), "home");
        assert_eq!(content.actions_at("home").count(), 1);
        assert_eq!(content.actions_at("hall").count(), 0);
        assert!(content.action("rest").is_some());
    }

    #[test]
    fn rejects_unknown_zone_reference() {
        let broken = LOCATIONS.replace(
            "\"zone_id\": \"village\",\n                \"name\": \"회관\"",
            "\"zone_id\": \"ghost\",\n                \"name\": \"회관\"",
        );
        let error = Content::from_json(ZONES, &broken, ACTIONS).unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_unknown_connection_target() {
        let broken = LOCATIONS.replace(
            "{ \"to\": \"hall\", \"base_minutes\": 4, \"outdoor\": true }",
            "{ \"to\": \"nowhere\", \"base_minutes\": 4, \"outdoor\": true }",
        );
        assert!(Content::from_json(ZONES, &broken, ACTIONS).is_err());
    }

    #[test]
    fn rejects_unknown_action_location() {
        let broken = ACTIONS.replace("\"location_id\": \"home\"", "\"location_id\": \"ghost\"");
        let error = Content::from_json(ZONES, LOCATIONS, &broken).unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_invalid_modifier_source() {
        let broken = ACTIONS.replace("\"skill:fishing\"", "\"magic:fire\"");
        let error = Content::from_json(ZONES, LOCATIONS, &broken).unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_negative_action_cost() {
        let broken = ACTIONS.replace(
            "\"base_minutes\": 30,",
            "\"cost_krw\": -100,\n                \"base_minutes\": 30,",
        );
        let error = Content::from_json(ZONES, LOCATIONS, &broken).unwrap_err();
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
        let error = Content::from_json(ZONES, LOCATIONS, &doubled).unwrap_err();
        assert!(matches!(error, ContentError::Validation(_)));
    }

    #[test]
    fn rejects_malformed_json() {
        let error = Content::from_json("{", LOCATIONS, ACTIONS).unwrap_err();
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
    }
}
