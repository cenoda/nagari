mod activities;
mod banking;
mod equipment;
mod physiology;
mod sea;
mod sea_balance;

use super::text::{
    direction_particle, object_particle, skill_label, subject_particle, topic_particle,
};
use super::*;
use crate::action::{self, ActionOutcome, ChanceModifier, SkillGain};
use crate::content::Content;
use crate::item::{ITEM_SLOTS, ItemSlot};
use crate::time::GameDateTime;
use crate::weather::WeatherKind;

pub(super) fn content() -> Content {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
    Content::load_dir(&dir).expect("content/ 파일을 읽어야 한다")
}

pub(super) fn session(seed: u64) -> GameSession {
    GameSession::new(content(), seed)
}

pub(super) fn json(view: &GameView) -> String {
    serde_json::to_string(view).expect("직렬화 가능해야 한다")
}

/// 시험에서 원하는 기온(0.1°C)이 나오도록 날씨 상태를 맞춘다.
pub(super) fn set_weather_tenths(
    session: &mut GameSession,
    kind: WeatherKind,
    temperature_tenths: i32,
) {
    let mut weather = Weather {
        kind,
        anomaly_tenths: 0,
        anomaly_target_tenths: 0,
        offset_tenths: kind.temperature_offset_tenths(),
        wet_day: kind.is_precip(),
        precip_mask: 0,
        legacy_base_temperature_c: None,
    };
    let base = weather.temperature_tenths(&session.climate, &session.clock);
    let anomaly = temperature_tenths - base;
    weather.anomaly_tenths = anomaly;
    weather.anomaly_target_tenths = anomaly;
    session.weather = weather;
}

/// 집에서 하는 기본 확률짜리 판정 행동. 보정 없이 기본 확률만 바꾼다.
pub(super) fn home_check_action(session: &GameSession, base: i32) -> ActionDef {
    let mut def = session
        .actions
        .iter()
        .find(|definition| definition.id == "rest_at_home")
        .cloned()
        .expect("휴식 행동이 있어야 한다");
    def.base_success_chance = base;
    def.chance_modifiers = Vec::new();
    def
}

#[test]
fn starts_on_2007_03_01_at_seven() {
    let session = session(1);
    let view = session.view();
    assert_eq!(view.date_text, "2007년 3월 1일 (목)");
    assert_eq!(view.time_text, "07:00");
    assert_eq!(view.turn, 0);
    assert_eq!(view.status, GameStatus::Alive);
    assert_eq!(view.season_label, "봄");
    assert!(!view.exits.is_empty());
    assert!(!view.log.is_empty());
    assert_eq!(view.latest_events, view.log);
    assert!(view.latest_changes.is_empty());
}

#[test]
fn latest_events_and_changes_reflect_only_last_turn() {
    let mut session = session(31);
    let after_travel = session.travel("neighbor_house").unwrap();
    assert_eq!(after_travel.latest_events.len(), 1);
    assert!(after_travel.log.len() > after_travel.latest_events.len());
    assert!(
        after_travel
            .latest_changes
            .iter()
            .any(|change| change.label == "시간")
    );
    assert!(
        after_travel
            .latest_changes
            .iter()
            .any(|change| change.label == "장소" && change.value == "주인공 집 → 이웃집")
    );

    // 실패한 명령은 직전 변화와 직전 이벤트를 덮어쓰지 않는다.
    let prev_events = after_travel.latest_events.clone();
    let prev_changes = after_travel.latest_changes.clone();
    assert!(session.travel("no_such_place").is_err());
    let after_err = session.view();
    assert_eq!(after_err.latest_events, prev_events);
    assert_eq!(after_err.latest_changes, prev_changes);

    // 유료 식사 시 허기 감소(긍정)와 소지금 감소(부정)가 정확히 기록된다.
    session.location = "nonghyup_mart".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    let after_meal = session.perform_action("mart_noodles").unwrap();
    assert!(after_meal.latest_changes.iter().any(|change| {
        change.label == "소지금"
            && change.value == "-6,000원"
            && change.tone == ChangeTone::Negative
    }));
    assert!(
        after_meal
            .latest_changes
            .iter()
            .any(|change| { change.label == "허기" && change.tone == ChangeTone::Positive })
    );
}

#[test]
fn same_seed_and_commands_produce_identical_state() {
    let mut a = session(2024);
    let mut b = session(2024);

    let mut views_a = Vec::new();
    let mut views_b = Vec::new();
    views_a.push(json(&a.view()));
    views_b.push(json(&b.view()));

    let moves = [
        "neighbor_house",
        "village_hall",
        "fishing_dock",
        "breakwater",
        "home",
    ];
    for target in moves {
        if let Ok(view) = a.travel(target) {
            views_a.push(json(&view));
        }
        if let Ok(view) = b.travel(target) {
            views_b.push(json(&view));
        }
    }
    for action in ["shore_fishing", "sort_nets", "rest_at_home"] {
        if let Ok(view) = a.perform_action(action) {
            views_a.push(json(&view));
        }
        if let Ok(view) = b.perform_action(action) {
            views_b.push(json(&view));
        }
    }
    // 착용·해제도 uid까지 같은 순서로 재현된다.
    for slot in ["hat", "coat", "underwear", "bag"] {
        if let Ok(view) = a.unequip(slot) {
            views_a.push(json(&view));
        }
        if let Ok(view) = b.unequip(slot) {
            views_b.push(json(&view));
        }
    }
    for uid in 1..=9 {
        if let Ok(view) = a.equip(uid) {
            views_a.push(json(&view));
        }
        if let Ok(view) = b.equip(uid) {
            views_b.push(json(&view));
        }
    }

    assert_eq!(views_a, views_b);
    assert!(views_a.len() > 1);
}

#[test]
fn travel_uses_rain_penalty_for_outdoor_routes() {
    let mut session = session(7);
    set_weather_tenths(&mut session, WeatherKind::Rain, 100);
    let start = session.clock;
    let edge = session
        .world
        .connection(&session.location, "neighbor_house")
        .expect("집에서 이웃집으로 가는 길이 있어야 한다")
        .clone();
    let expected = action::modified_minutes(
        edge.base_minutes,
        edge.outdoor,
        WeatherKind::Rain,
        &session.player.vitals,
    );
    session.travel("neighbor_house").unwrap();
    assert_eq!(session.clock, {
        let mut clock = start;
        clock.advance_minutes(expected);
        clock
    });
    assert!(expected > edge.base_minutes);
}

#[test]
fn travel_rejects_unknown_or_unconnected_targets() {
    let mut session = session(3);
    assert!(matches!(
        session.travel("no_such_place"),
        Err(SessionError::UnknownLocation(_))
    ));
    assert!(matches!(
        session.travel("breakwater"),
        Err(SessionError::NoRoute { .. })
    ));
    assert_eq!(session.turn, 0);
}

#[test]
fn probability_branching_applies_matching_outcome() {
    let mut session = session(11);
    let definition = session
        .actions
        .iter()
        .find(|definition| definition.id == "rest_at_home")
        .cloned()
        .expect("휴식 행동이 있어야 한다");

    let mut success_only = definition.clone();
    success_only.base_success_chance = 100;
    success_only.chance_modifiers = Vec::new();
    success_only.success = ActionOutcome {
        message: "성공 분기".to_string(),
        stress: -100,
        pain: -100,
        ..success_only.success.clone()
    };
    success_only.failure = ActionOutcome {
        message: "실패 분기".to_string(),
        stress: 100,
        pain: 100,
        ..success_only.failure.clone()
    };
    session.actions = vec![success_only];
    session.perform_action("rest_at_home").unwrap();
    assert_eq!(session.player.vitals.stress, 0);
    assert_eq!(session.player.vitals.pain, 0);
    assert!(
        session
            .log
            .iter()
            .any(|entry| entry.text.contains("성공 분기"))
    );

    let mut failure_only = definition;
    failure_only.base_success_chance = 0;
    failure_only.chance_modifiers = Vec::new();
    failure_only.success = ActionOutcome {
        message: "성공 분기".to_string(),
        stress: -100,
        ..failure_only.success.clone()
    };
    failure_only.failure = ActionOutcome {
        message: "실패 분기".to_string(),
        stress: 100,
        ..failure_only.failure.clone()
    };
    session.actions = vec![failure_only];
    let before = session.player.vitals.stress;
    session.perform_action("rest_at_home").unwrap();
    assert!(session.player.vitals.stress > before);
    assert!(
        session
            .log
            .iter()
            .any(|entry| entry.text.contains("실패 분기"))
    );
}

#[test]
fn chance_modifiers_are_applied_from_skills() {
    let mut session = session(5);
    session.location = "fishing_dock".to_string();
    let mut definition = session
        .actions
        .iter()
        .find(|definition| definition.id == "sort_nets")
        .cloned()
        .expect("그물 손질 행동이 있어야 한다");
    definition.base_success_chance = 10;
    definition.chance_modifiers = vec![ChanceModifier {
        source: "skill:fishing".to_string(),
        per_point: 10,
    }];
    session.actions = vec![definition];

    let view = session.view();
    let action_view = view
        .actions
        .iter()
        .find(|action| action.id == "sort_nets")
        .expect("현재 장소의 행동이 보여야 한다");
    assert_eq!(
        action_view.success_chance,
        10 + session.player.skill("fishing") * 10
    );
}

#[test]
fn paid_action_requires_sufficient_money() {
    let mut session = session(29);
    session.location = "nonghyup_mart".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.player.money_krw = 2_000;

    let view = session.view();
    let noodles = view
        .actions
        .iter()
        .find(|action| action.id == "mart_noodles")
        .expect("국수 행동이 있어야 한다");
    assert_eq!(noodles.cost_krw, 6_000);
    assert!(!noodles.can_afford);

    let clock_before = session.clock;
    let error = session.perform_action("mart_noodles").unwrap_err();
    assert!(matches!(
        error,
        SessionError::InsufficientFunds {
            required: 6_000,
            available: 2_000,
            ..
        }
    ));
    assert_eq!(session.turn, 0);
    assert_eq!(session.clock, clock_before);
    assert_eq!(session.player.money_krw, 2_000);

    session.player.money_krw = 6_000;
    session.perform_action("mart_noodles").unwrap();
    assert_eq!(session.player.money_krw, 0);
    assert_eq!(session.turn, 1);
}

#[test]
fn passive_drift_increases_hunger_over_time() {
    let mut session = session(13);
    let before = session.player.vitals.hunger;
    session.perform_action("rest_at_home").unwrap();
    assert!(session.clock > GameDateTime::start());
    assert!(session.player.vitals.hunger > before);
}

#[test]
fn zero_health_enters_emergency_without_panicking() {
    let mut seen_hospital = false;
    let mut seen_death = false;

    for seed in 0..48 {
        let mut session = session(seed);
        session.player.vitals.health = 0;
        let view = session.travel("neighbor_house");
        let Ok(view) = view else {
            panic!("이송 판정이 오류 없이 끝나야 한다");
        };

        match session.status {
            GameStatus::Hospitalized => {
                seen_hospital = true;
                assert!(session.player.vitals.health > 0);
                assert_eq!(view.location.id, session.world.emergency_destination());
                assert!(view.actions.is_empty());
                assert!(view.exits.is_empty());
                assert_eq!(view.status, GameStatus::Hospitalized);

                // 퇴원 전에는 이동·행동이 거부된다.
                assert!(matches!(
                    session.travel("village_hall"),
                    Err(SessionError::Hospitalized)
                ));
                assert!(matches!(
                    session.perform_action("get_treatment"),
                    Err(SessionError::Hospitalized)
                ));

                // 퇴원 후 정상 플레이로 돌아온다.
                let discharged = session.discharge();
                assert_eq!(discharged.status, GameStatus::Alive);
                let moved = session.travel("village_hall").unwrap();
                assert_eq!(moved.status, GameStatus::Alive);
            }
            GameStatus::Deceased => {
                seen_death = true;
                assert_eq!(session.player.vitals.health, 0);
                assert!(view.actions.is_empty());
                assert_eq!(view.status, GameStatus::Deceased);
                assert!(matches!(
                    session.perform_action("rest_at_home"),
                    Err(SessionError::Deceased)
                ));
            }
            GameStatus::Alive => panic!("체력 0에서는 반드시 이송 또는 사망이어야 한다"),
        }
    }

    assert!(seen_hospital, "보건소 이송 결과가 관측되어야 한다");
    assert!(seen_death, "사망 결과가 관측되어야 한다");
}

#[test]
fn hospitalized_blocks_turns_until_explicit_discharge() {
    let mut session = session(2);
    session.status = GameStatus::Hospitalized;
    session.player.vitals.health = HOSPITAL_RECOVERY_HEALTH;
    assert!(matches!(
        session.travel("no_such_place"),
        Err(SessionError::Hospitalized)
    ));
    assert_eq!(session.status, GameStatus::Hospitalized);

    session.discharge();
    assert_eq!(session.status, GameStatus::Alive);
    assert!(session.travel("neighbor_house").is_ok());
}

#[test]
fn discharge_command_does_not_consume_a_turn() {
    let mut session = session(2);
    session.status = GameStatus::Hospitalized;
    session.player.vitals.health = HOSPITAL_RECOVERY_HEALTH;
    let turn = session.turn;
    let clock = session.clock;

    let view = session.discharge();

    assert_eq!(session.status, GameStatus::Alive);
    assert_eq!(session.turn, turn);
    assert_eq!(session.clock, clock);
    assert!(!view.exits.is_empty(), "퇴원 후에는 이동지가 보여야 한다");
}

#[test]
fn discharge_on_alive_session_is_a_noop() {
    let mut session = session(2);
    let turn = session.turn;
    let log_len = session.log.len();
    let view = session.discharge();
    assert_eq!(session.turn, turn);
    assert_eq!(session.log.len(), log_len);
    assert_eq!(view.status, GameStatus::Alive);
}

#[test]
fn actions_are_limited_to_current_location() {
    let mut session = session(17);
    let error = session.perform_action("sort_nets").unwrap_err();
    assert!(matches!(error, SessionError::ActionUnavailable { .. }));
    assert!(matches!(
        session.perform_action("no_such_action"),
        Err(SessionError::UnknownAction(_))
    ));
}

#[test]
fn action_grants_money_and_skill() {
    let mut session = session(19);
    session.location = "fishing_dock".to_string();
    let mut definition = session
        .actions
        .iter()
        .find(|definition| definition.id == "sort_nets")
        .cloned()
        .unwrap();
    definition.base_success_chance = 100;
    definition.success.money_krw = 5_000;
    definition.success.skill_gain = Some(SkillGain {
        id: "fishing".to_string(),
        amount: 1,
    });
    session.actions = vec![definition];

    let money_before = session.player.money_krw;
    let skill_before = session.player.skill("fishing");
    // 다음 기술 1까지 1 경험치만 남겨 둔다.
    let need = crate::player::xp_required(
        skill_before,
        session.balance.growth.skill_base_xp,
        session.balance.growth.skill_levels_per_step,
    );
    session
        .player
        .skill_xp
        .insert("fishing".to_string(), need - 1);
    let view = session.perform_action("sort_nets").unwrap();
    assert_eq!(session.player.money_krw, money_before + 5_000);
    assert_eq!(session.player.skill("fishing"), skill_before + 1);
    assert_eq!(session.turn, 1);
    assert!(view.latest_changes.iter().any(|change| {
        change.label == "어업" && change.value == "+1" && change.tone == ChangeTone::Positive
    }));
}

#[test]
fn turn_counter_is_independent_from_minutes() {
    let mut session = session(23);
    session.travel("neighbor_house").unwrap();
    let view = session.view();
    assert_eq!(view.turn, 1);
    assert_ne!(view.time_text, "07:00");
}

#[test]
fn full_map_lists_every_zone_and_marks_current_and_playable() {
    let mut session = session(23);
    let view = session.view();
    assert_eq!(view.zones.len(), 11);
    let find = |view: &GameView, id: &str| {
        view.zones
            .iter()
            .find(|zone| zone.id == id)
            .cloned()
            .expect("구역이 있어야 한다")
    };
    assert!(find(&view, "village").current);
    assert_eq!(view.zones.iter().filter(|zone| zone.current).count(), 1);
    assert_eq!(view.zones.iter().filter(|zone| zone.playable).count(), 4);
    assert!(find(&view, "sea").playable);

    session.travel("village_hall").unwrap();
    let view = session.view();
    assert!(find(&view, "village_center").current);
    assert!(!find(&view, "village").current);
}

// ── Phase 2: 소지품과 의복 ──────────────────────────────────────────

const MINI_ZONES: &str = r#"{
    "zones": [ { "id": "z", "name": "구역", "description": "시험용", "map": { "x": 50, "y": 50 } } ]
}"#;

const MINI_LOCATIONS: &str = r#"{
    "start_location": "home",
    "emergency_destination": "home",
    "locations": [
        {
            "id": "home",
            "zone_id": "z",
            "name": "집",
            "description": "집",
            "map": { "x": 0, "y": 0 },
            "sheltered": true,
            "connections": [ { "to": "out", "base_minutes": 5, "outdoor": true } ]
        },
        {
            "id": "out",
            "zone_id": "z",
            "name": "바깥",
            "description": "바깥",
            "map": { "x": 1, "y": 0 },
            "sheltered": false,
            "connections": [ { "to": "home", "base_minutes": 5, "outdoor": true } ]
        }
    ]
}"#;

const MINI_ITEMS: &str = r#"{
    "carry_limit": 2,
    "items": [
        { "id": "cap_a", "name": "모자 하나", "description": "", "slot": "hat", "warmth": 2 },
        { "id": "cap_b", "name": "모자 둘", "description": "", "slot": "hat", "warmth": 7 },
        {
            "id": "briefs",
            "name": "속옷",
            "description": "",
            "slot": "underwear",
            "warmth": 1,
            "max_durability": 5
        },
        { "id": "pack", "name": "가방", "description": "", "slot": "bag", "capacity": 3 },
        { "id": "rope", "name": "밧줄", "description": "" }
    ],
    "starter": [
        { "id": "cap_a", "equipped": true },
        { "id": "briefs", "equipped": true },
        { "id": "pack", "equipped": true },
        { "id": "cap_b" }
    ]
}"#;

const MINI_ACTIONS: &str = r#"{
    "actions": [
        {
            "id": "find_caps",
            "name": "모자 줍기",
            "location_id": "home",
            "description": "떨어진 모자를 줍는다",
            "base_minutes": 1,
            "base_success_chance": 100,
            "success": {
                "message": "모자를 주웠다",
                "grant_items": [ { "id": "cap_b", "count": 3 } ]
            },
            "failure": { "message": "모자를 줍지 못했다" }
        }
    ]
}"#;
