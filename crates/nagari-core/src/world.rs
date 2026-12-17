//! 2계층 공간 모델: 구역(Zone) > 장소(Location)와 이동 연결.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// 구역. 섬의 행정·지리 단위다.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ZoneDef {
    pub id: String,
    pub name: String,
    pub description: String,
    /// 전체 지도 위 라벨 앵커. 지도 너비·높이를 각각 0~100으로 본 좌표다.
    pub map: MapPosition,
}

/// 전체 지도 좌표의 최댓값.
pub const FULL_MAP_EXTENT: i32 = 100;

/// 장소. 하나의 구역에 속한다.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LocationDef {
    pub id: String,
    pub zone_id: String,
    pub name: String,
    pub description: String,
    /// 미니맵 좌표. 북쪽이 위(`y`가 작을수록 북쪽)인 섬 전체 기준 격자다.
    pub map: MapPosition,
    /// 실내인지. 체온이 쾌적 목표로 돌아가는 기준이다.
    pub sheltered: bool,
    /// 잘 곳으로 지정된 장소인지. 없으면 false다.
    #[serde(default)]
    pub sleep_spot: bool,
    /// 수협 창구가 있는 장소인지. 전체에서 많아야 하나다.
    #[serde(default)]
    pub bank_branch: bool,
    /// 바닷바람이 닿는 해안 장소인지. 바다 날씨에 체온이 더 식는다.
    #[serde(default)]
    pub coastal: bool,
    /// 배로 나가는 바다 장소인지. 바다 날씨에 체온이 더 식는다.
    #[serde(default)]
    pub sea: bool,
    /// 항구 날씨 게시판이 있는 장소인지. 시간 없이 예보를 읽는다.
    #[serde(default)]
    pub weather_board: bool,
    /// 여객선 부두인지. 결항 안내를 보여 준다.
    #[serde(default)]
    pub ferry_pier: bool,
    /// 배 수리를 맡기는 장소인지.
    #[serde(default)]
    pub boat_repair: bool,
    /// 집 보관함. 보관함이 있는 장소는 전체에서 하나뿐이다.
    #[serde(default)]
    pub storage: Option<StorageDef>,
    #[serde(default)]
    pub connections: Vec<ConnectionDef>,
}

/// 집 보관함 정의.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StorageDef {
    pub name: String,
    pub capacity: u32,
}

/// 지도 위 위치. 장소 사이의 방향을 일관되게 보여 주는 데만 쓴다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MapPosition {
    pub x: i32,
    pub y: i32,
}

/// 장소 간 이동 연결. 양방향으로 정의되어야 한다.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ConnectionDef {
    pub to: String,
    /// 기본 소요 시간(분).
    pub base_minutes: u32,
    /// 야외 이동 여부. 날씨 보정이 적용되는 기준이다.
    pub outdoor: bool,
    /// 배로 오가는 해상 이동 여부. 출항 조건과 유류비를 따로 본다.
    #[serde(default)]
    pub sea_travel: bool,
}

/// 검증된 세계 지도.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct World {
    zones: BTreeMap<String, ZoneDef>,
    locations: BTreeMap<String, LocationDef>,
    start_location: String,
    emergency_destination: String,
}

impl World {
    /// 콘텐츠 데이터로 세계를 만든다. 참조 무결성을 검사한다.
    pub fn new(
        zones: Vec<ZoneDef>,
        locations: Vec<LocationDef>,
        start_location: &str,
        emergency_destination: &str,
    ) -> Result<Self, String> {
        if zones.is_empty() {
            return Err("구역 데이터가 비어 있다".to_string());
        }
        if locations.is_empty() {
            return Err("장소 데이터가 비어 있다".to_string());
        }

        let mut zone_map = BTreeMap::new();
        for zone in zones {
            if zone.id.trim().is_empty() {
                return Err("구역 id가 비어 있다".to_string());
            }
            let in_range = |value: i32| (0..=FULL_MAP_EXTENT).contains(&value);
            if !in_range(zone.map.x) || !in_range(zone.map.y) {
                return Err(format!(
                    "구역 '{}'의 지도 좌표가 0~{FULL_MAP_EXTENT} 범위를 벗어났다",
                    zone.id
                ));
            }
            let id = zone.id.clone();
            if zone_map.insert(id.clone(), zone).is_some() {
                return Err(format!("중복된 구역 id: {id}"));
            }
        }

        let mut location_map = BTreeMap::new();
        for location in locations {
            if location.id.trim().is_empty() {
                return Err("장소 id가 비어 있다".to_string());
            }
            if !zone_map.contains_key(&location.zone_id) {
                return Err(format!(
                    "장소 '{}'가 존재하지 않는 구역 '{}'을(를) 가리킨다",
                    location.id, location.zone_id
                ));
            }
            let id = location.id.clone();
            if location_map.insert(id.clone(), location).is_some() {
                return Err(format!("중복된 장소 id: {id}"));
            }
        }

        if !location_map.contains_key(start_location) {
            return Err(format!("시작 장소가 존재하지 않는다: {start_location}"));
        }
        if !location_map.contains_key(emergency_destination) {
            return Err(format!(
                "이송 장소가 존재하지 않는다: {emergency_destination}"
            ));
        }

        let mut storage_count = 0;
        for location in location_map.values() {
            let Some(storage) = &location.storage else {
                continue;
            };
            storage_count += 1;
            if storage.name.trim().is_empty() {
                return Err(format!("장소 '{}'의 보관함 이름이 비어 있다", location.id));
            }
            if storage.capacity < 1 {
                return Err(format!(
                    "장소 '{}'의 보관함 수용량이 1 미만이다: {}",
                    location.id, storage.capacity
                ));
            }
        }
        if storage_count > 1 {
            return Err("보관함이 있는 장소가 두 군데 이상이다".to_string());
        }
        if location_map.values().filter(|def| def.bank_branch).count() > 1 {
            return Err("수협 창구가 있는 장소가 두 군데 이상이다".to_string());
        }

        for (location_id, location) in &location_map {
            let mut targets = BTreeSet::new();
            for connection in &location.connections {
                if connection.to == *location_id {
                    return Err(format!("장소 '{location_id}'가 자기 자신과 연결되어 있다"));
                }
                if connection.base_minutes == 0 {
                    return Err(format!(
                        "장소 '{location_id}'에서 '{}'로 가는 이동 시간이 0분이다",
                        connection.to
                    ));
                }
                if !targets.insert(connection.to.clone()) {
                    return Err(format!(
                        "장소 '{location_id}'의 연결 대상 '{}'이(가) 중복되었다",
                        connection.to
                    ));
                }
                let target = location_map.get(&connection.to).ok_or_else(|| {
                    format!(
                        "장소 '{location_id}'가 존재하지 않는 장소 '{}'와(과) 연결되어 있다",
                        connection.to
                    )
                })?;
                let reverse = target
                    .connections
                    .iter()
                    .find(|candidate| candidate.to == *location_id)
                    .ok_or_else(|| {
                        format!(
                            "장소 '{location_id}'와 '{}'의 연결이 양방향이 아니다",
                            connection.to
                        )
                    })?;
                if reverse.base_minutes != connection.base_minutes
                    || reverse.outdoor != connection.outdoor
                    || reverse.sea_travel != connection.sea_travel
                {
                    return Err(format!(
                        "장소 '{location_id}'와 '{}'의 왕복 연결 정보가 서로 다르다",
                        connection.to
                    ));
                }
            }
        }

        Ok(Self {
            zones: zone_map,
            locations: location_map,
            start_location: start_location.to_string(),
            emergency_destination: emergency_destination.to_string(),
        })
    }

    /// 구역 조회.
    pub fn zone(&self, id: &str) -> Option<&ZoneDef> {
        self.zones.get(id)
    }

    /// 장소 조회.
    pub fn location(&self, id: &str) -> Option<&LocationDef> {
        self.locations.get(id)
    }

    /// 구역에 장소가 하나라도 있는지. 장소가 없는 구역은 아직 갈 수 없다.
    pub fn zone_is_playable(&self, zone_id: &str) -> bool {
        self.locations
            .values()
            .any(|location| location.zone_id == zone_id)
    }

    /// 장소가 속한 구역.
    pub fn zone_of(&self, location_id: &str) -> Option<&ZoneDef> {
        let location = self.location(location_id)?;
        self.zone(&location.zone_id)
    }

    /// 두 장소 사이의 직접 연결.
    pub fn connection(&self, from: &str, to: &str) -> Option<&ConnectionDef> {
        self.location(from)?
            .connections
            .iter()
            .find(|connection| connection.to == to)
    }

    /// 한 장소에서 바로 갈 수 있는 곳들.
    pub fn exits(&self, from: &str) -> Vec<(&LocationDef, &ConnectionDef)> {
        let Some(location) = self.location(from) else {
            return Vec::new();
        };
        location
            .connections
            .iter()
            .filter_map(|connection| {
                self.location(&connection.to)
                    .map(|target| (target, connection))
            })
            .collect()
    }

    /// 장소가 실내인지.
    pub fn is_sheltered(&self, location_id: &str) -> bool {
        self.location(location_id)
            .is_some_and(|location| location.sheltered)
    }

    /// 시작 장소 id.
    pub fn start_location(&self) -> &str {
        &self.start_location
    }

    /// 체력 0 상태에서 이송되는 장소 id.
    pub fn emergency_destination(&self) -> &str {
        &self.emergency_destination
    }

    /// 전체 구역 목록.
    pub fn zones(&self) -> impl Iterator<Item = &ZoneDef> {
        self.zones.values()
    }

    /// 전체 장소 목록.
    pub fn locations(&self) -> impl Iterator<Item = &LocationDef> {
        self.locations.values()
    }

    /// 보관함이 있는 장소. 전체에서 하나뿐이다.
    pub fn storage_location(&self) -> Option<&LocationDef> {
        self.locations.values().find(|def| def.storage.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn zone(id: &str) -> ZoneDef {
        ZoneDef {
            id: id.to_string(),
            name: id.to_string(),
            description: String::new(),
            map: MapPosition { x: 50, y: 50 },
        }
    }

    fn location(id: &str, zone_id: &str, connections: Vec<ConnectionDef>) -> LocationDef {
        LocationDef {
            id: id.to_string(),
            zone_id: zone_id.to_string(),
            name: id.to_string(),
            description: String::new(),
            map: MapPosition { x: 0, y: 0 },
            sheltered: false,
            sleep_spot: false,
            bank_branch: false,
            coastal: false,
            sea: false,
            weather_board: false,
            ferry_pier: false,
            boat_repair: false,
            storage: None,
            connections,
        }
    }

    fn edge(to: &str) -> ConnectionDef {
        ConnectionDef {
            to: to.to_string(),
            base_minutes: 5,
            outdoor: true,
            sea_travel: false,
        }
    }

    #[test]
    fn rejects_unknown_zone_reference() {
        let error = World::new(
            vec![zone("village")],
            vec![
                location("home", "village", vec![edge("hall")]),
                location("hall", "missing", vec![edge("home")]),
            ],
            "home",
            "home",
        );
        assert!(error.is_err());
        assert!(error.unwrap_err().contains("존재하지 않는 구역"));
    }

    #[test]
    fn rejects_zone_map_position_out_of_range() {
        let mut outside = zone("village");
        outside.map = MapPosition { x: 101, y: 50 };
        let error = World::new(
            vec![outside],
            vec![location("home", "village", vec![])],
            "home",
            "home",
        );
        assert!(error.unwrap_err().contains("지도 좌표"));
    }

    #[test]
    fn zone_without_locations_is_not_playable() {
        let world = World::new(
            vec![zone("village"), zone("sea")],
            vec![location("home", "village", vec![])],
            "home",
            "home",
        )
        .unwrap();
        assert!(world.zone_is_playable("village"));
        assert!(!world.zone_is_playable("sea"));
    }

    #[test]
    fn rejects_missing_start_and_emergency_locations() {
        let zones = vec![zone("village")];
        assert!(
            World::new(
                zones.clone(),
                vec![location("home", "village", vec![])],
                "home",
                "home"
            )
            .is_ok()
        );
        assert!(
            World::new(
                zones.clone(),
                vec![location("home", "village", vec![])],
                "missing",
                "home"
            )
            .is_err()
        );
        assert!(
            World::new(
                zones,
                vec![location("home", "village", vec![])],
                "home",
                "missing"
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_two_bank_branches() {
        let mut home = location("home", "village", vec![]);
        let mut hall = location("hall", "village", vec![]);
        home.bank_branch = true;
        assert!(
            World::new(
                vec![zone("village")],
                vec![home.clone(), hall.clone()],
                "home",
                "home"
            )
            .is_ok()
        );
        hall.bank_branch = true;
        let error = World::new(vec![zone("village")], vec![home, hall], "home", "home");
        assert!(error.unwrap_err().contains("수협 창구"));
    }

    #[test]
    fn rejects_asymmetric_connections() {
        let result = World::new(
            vec![zone("village")],
            vec![
                location("home", "village", vec![edge("hall")]),
                location("hall", "village", vec![]),
            ],
            "home",
            "home",
        );
        assert!(result.is_err());
    }

    #[test]
    fn rejects_sea_travel_mismatch_on_a_round_trip() {
        let mut land = edge("hall");
        land.sea_travel = false;
        let mut sea = edge("home");
        sea.sea_travel = true;
        let result = World::new(
            vec![zone("village")],
            vec![
                location("home", "village", vec![land]),
                location("hall", "village", vec![sea]),
            ],
            "home",
            "home",
        );
        assert!(result.is_err());
    }

    #[test]
    fn rejects_self_connection() {
        let result = World::new(
            vec![zone("village")],
            vec![location("home", "village", vec![edge("home")])],
            "home",
            "home",
        );
        assert!(result.is_err());
    }

    #[test]
    fn rejects_duplicate_ids() {
        let result = World::new(
            vec![zone("village"), zone("village")],
            vec![location("home", "village", vec![])],
            "home",
            "home",
        );
        assert!(result.is_err());
    }

    #[test]
    fn resolves_zone_and_exits() {
        let world = World::new(
            vec![zone("village")],
            vec![
                location("home", "village", vec![edge("hall")]),
                location("hall", "village", vec![edge("home")]),
            ],
            "home",
            "home",
        )
        .unwrap();
        assert_eq!(world.zone_of("home").unwrap().id, "village");
        assert_eq!(world.exits("home").len(), 1);
        assert!(world.connection("home", "hall").is_some());
        assert!(world.connection("hall", "home").is_some());
    }
}
