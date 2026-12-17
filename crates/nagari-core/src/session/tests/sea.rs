use super::activities::force_action;
use super::*;
use crate::sea::{BoatStatus, SeaState};

fn calm_sea(session: &mut GameSession) {
    session.sea.current = SeaState::Calm;
}

fn ready_boat(session: &mut GameSession) {
    session.boat.status = BoatStatus::Ready;
}

fn rich(session: &mut GameSession) {
    session.player.money_krw = 10_000_000;
}

#[test]
fn repair_boat_rejects_wrong_place_hours_ownership_and_money() {
    let mut session = session(101);
    rich(&mut session);
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    assert!(matches!(
        session.repair_boat(),
        Err(SessionError::NotAtShipyard)
    ));
    assert_eq!(session.turn, 0);

    session.location = "shipyard".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 19, 0).unwrap();
    let error = session.repair_boat().unwrap_err();
    assert!(matches!(error, SessionError::ShipyardClosed { .. }));
    assert_eq!(error.to_string(), "수리소는 08:00부터 18:00까지 연다");

    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.finance.boat_owned = false;
    assert!(matches!(session.repair_boat(), Err(SessionError::NoBoat)));

    session.finance.boat_owned = true;
    session.player.money_krw = 1_000_000;
    assert!(matches!(
        session.repair_boat(),
        Err(SessionError::NotEnoughCash { .. })
    ));
    assert_eq!(session.turn, 0);
    assert_eq!(session.player.money_krw, 1_000_000);
}

#[test]
fn repair_boat_handover_and_nine_oclock_completion() {
    let mut session = session(102);
    rich(&mut session);
    session.location = "shipyard".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    let money = session.player.money_krw;

    let view = session.repair_boat().unwrap();
    assert_eq!(session.turn, 1);
    assert_eq!(session.player.money_krw, money - 3_000_000);
    assert_eq!(
        session.clock,
        GameDateTime::new(2007, 3, 1, 10, 30).unwrap()
    );
    let ready_on = match session.boat.status {
        BoatStatus::InRepair { ready_on } => ready_on,
        other => panic!("수리 중이어야 한다: {other:?}"),
    };
    assert_eq!(
        ready_on,
        GameDateTime::new(2007, 3, 4, 0, 0).unwrap().date()
    );
    assert!(
        view.latest_events
            .iter()
            .any(|entry| entry.text.contains("3월 4일 09:00에 찾으러 오자"))
    );
    assert_eq!(view.boat.label, "수리 중 (3/4 완료)");
    assert!(matches!(
        session.repair_boat(),
        Err(SessionError::BoatInRepair)
    ));

    // 찾는 날 09:00 전에는 끝나지 않는다.
    session.clock = GameDateTime::new(2007, 3, 4, 8, 59).unwrap();
    session.advance_minutes(1);
    assert_eq!(session.boat.status, BoatStatus::Ready);
    assert!(
        session
            .log
            .iter()
            .any(|entry| entry.text.contains("배 수리가 끝났다"))
    );
    assert_eq!(session.view().boat.label, "출항 가능");
    assert!(matches!(
        session.repair_boat(),
        Err(SessionError::BoatAlreadyReady)
    ));
}

#[test]
fn repair_never_completes_after_the_boat_is_sold() {
    let mut session = session(103);
    rich(&mut session);
    session.location = "shipyard".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.repair_boat().unwrap();
    session.finance.boat_owned = false;

    session.clock = GameDateTime::new(2007, 3, 5, 8, 59).unwrap();
    session.advance_minutes(1);
    assert!(matches!(session.boat.status, BoatStatus::InRepair { .. }));
    assert_eq!(session.view().boat.label, "없음");
    assert!(matches!(session.repair_boat(), Err(SessionError::NoBoat)));
}

#[test]
fn repair_view_states_match_the_command_rules() {
    let mut session = session(104);
    assert!(session.view().repair.is_none());

    session.location = "shipyard".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    let repair = session.view().repair.expect("수리소에서 보여야 한다");
    assert_eq!(repair.cost_krw, 3_000_000);
    assert_eq!(repair.repair_days, 3);
    assert_eq!(repair.handover_minutes, 30);
    assert!(repair.open);
    assert!(!repair.can_repair);
    assert_eq!(repair.blocked_reason.as_deref(), Some("돈이 모자란다"));

    rich(&mut session);
    let repair = session.view().repair.expect("수리소에서 보여야 한다");
    assert!(repair.can_repair);
    assert!(repair.blocked_reason.is_none());

    session.clock = GameDateTime::new(2007, 3, 1, 19, 0).unwrap();
    let repair = session.view().repair.expect("수리소에서 보여야 한다");
    assert!(!repair.open);
    assert!(!repair.can_repair);
    assert!(repair.closed_reason.is_some());
}

#[test]
fn outbound_legs_check_boat_sea_and_fuel() {
    let mut session = session(105);
    rich(&mut session);
    calm_sea(&mut session);
    session.location = "fishing_dock".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();

    let error = session.travel("near_sea").unwrap_err();
    assert_eq!(error.to_string(), "배가 고장 나 출항할 수 없다");

    session.boat.status = BoatStatus::InRepair {
        ready_on: session.clock.date().add_days(1),
    };
    let error = session.travel("near_sea").unwrap_err();
    assert_eq!(error.to_string(), "배를 수리하는 중이다");

    ready_boat(&mut session);
    session.finance.boat_owned = false;
    let error = session.travel("near_sea").unwrap_err();
    assert_eq!(error.to_string(), "배가 없어 출항할 수 없다");
    session.finance.boat_owned = true;

    session.sea.current = SeaState::Rough;
    let error = session.travel("near_sea").unwrap_err();
    assert_eq!(error.to_string(), "파도가 거세 출항이 통제되었다");

    calm_sea(&mut session);
    session.player.money_krw = 5_000;
    let error = session.travel("near_sea").unwrap_err();
    assert_eq!(error.to_string(), "기름값이 모자란다");

    // 앞바다는 풍랑까지 나간다. 유류비가 먼저 빠지고 25분이 걸린다.
    session.player.money_krw = 50_000;
    session.sea.current = SeaState::Choppy;
    set_weather_tenths(&mut session, WeatherKind::Clear, 150);
    session.minutes_until_weather_change = 10_000;
    session.travel("near_sea").unwrap();
    assert_eq!(session.location, "near_sea");
    assert_eq!(session.player.money_krw, 40_000);
    assert_eq!(
        session.clock,
        GameDateTime::new(2007, 3, 1, 10, 31).unwrap()
    );
    assert!(
        session
            .log
            .last()
            .unwrap()
            .text
            .contains("31분 배로 이동했다")
    );

    // 먼바다는 너울까지만 허용이다.
    let error = session.travel("open_sea").unwrap_err();
    assert_eq!(error.to_string(), "너울이 거세 먼바다로 나갈 수 없다");
    session.sea.current = SeaState::Breezy;
    session.travel("open_sea").unwrap();
    assert_eq!(session.location, "open_sea");
    assert_eq!(session.player.money_krw, 25_000);
}

#[test]
fn sea_travel_time_follows_the_sea_state() {
    let mut session = session(106);
    rich(&mut session);
    ready_boat(&mut session);
    calm_sea(&mut session);
    session.location = "fishing_dock".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.minutes_until_weather_change = 10_000;
    set_weather_tenths(&mut session, WeatherKind::Clear, 150);

    session.sea.current = SeaState::Breezy;
    let view = session.view();
    let exit = view
        .exits
        .iter()
        .find(|exit| exit.location_id == "near_sea")
        .expect("앞바다 선택지가 있어야 한다");
    assert_eq!(exit.fuel_cost_krw, Some(10_000));
    assert!(exit.locked_reason.is_none());
    assert_eq!(exit.estimated_minutes, 27);

    session.travel("near_sea").unwrap();
    assert_eq!(
        session.clock,
        GameDateTime::new(2007, 3, 1, 10, 27).unwrap()
    );

    // 돌아올 때도 날씨만큼 오래 걸린다.
    session.sea.current = SeaState::Storm;
    session.travel("fishing_dock").unwrap();
    assert_eq!(
        session.clock,
        GameDateTime::new(2007, 3, 1, 11, 12).unwrap()
    );
}

#[test]
fn inbound_legs_are_always_open_and_storms_hurt_on_return() {
    let mut session = session(107);
    rich(&mut session);
    ready_boat(&mut session);
    session.location = "open_sea".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.minutes_until_weather_change = 10_000;
    // 폭풍에 배까지 팔린 최악의 경우에도 돌아올 수 있다.
    session.sea.current = SeaState::Storm;
    session.finance.boat_owned = false;
    let money = session.player.money_krw;
    let health = session.player.vitals.health;
    let stress = session.player.vitals.stress;
    let pain = session.player.vitals.pain;

    session.travel("near_sea").unwrap();
    assert_eq!(session.location, "near_sea");
    session.travel("fishing_dock").unwrap();
    assert_eq!(session.location, "fishing_dock");
    assert_eq!(session.player.money_krw, money);
    assert_eq!(session.player.vitals.health, health - 10);
    assert_eq!(session.player.vitals.stress, stress + 12);
    assert_eq!(session.player.vitals.pain, pain + 10);
    assert!(
        session
            .log
            .iter()
            .any(|entry| entry.text.contains("폭풍우를 뚫고 겨우 돌아왔다"))
    );

    // 앞바다 선택지는 막힌 사유와 유류비를 함께 보여 준다.
    let exit = session
        .view()
        .exits
        .into_iter()
        .find(|exit| exit.location_id == "near_sea")
        .expect("앞바다 선택지가 있어야 한다");
    assert_eq!(
        exit.locked_reason.as_deref(),
        Some("배가 없어 출항할 수 없다")
    );
    assert_eq!(exit.fuel_cost_krw, Some(10_000));
}

#[test]
fn storm_blocks_sea_affected_work_and_rough_seas_tire_the_crew() {
    let mut session = session(108);
    session.location = "breakwater".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 12, 0).unwrap();
    calm_sea(&mut session);
    let calm_chance = session
        .view()
        .actions
        .iter()
        .find(|action| action.id == "shore_fishing")
        .expect("방파제 낚시가 있어야 한다")
        .success_chance;

    session.sea.current = SeaState::Breezy;
    let breezy_chance = session
        .view()
        .actions
        .iter()
        .find(|action| action.id == "shore_fishing")
        .expect("방파제 낚시가 있어야 한다")
        .success_chance;
    assert_eq!(breezy_chance, calm_chance - 5);

    session.sea.current = SeaState::Storm;
    let view = session.view();
    let fishing = view
        .actions
        .iter()
        .find(|action| action.id == "shore_fishing")
        .expect("방파제 낚시가 있어야 한다");
    assert_eq!(
        fishing.blocked_reason.as_deref(),
        Some("파도가 너무 거세 작업을 할 수 없다")
    );
    assert!(matches!(
        session.perform_action("shore_fishing"),
        Err(SessionError::SeaBlocked { .. })
    ));

    // 높은 파도에 실패하면 몸이 더 상한다.
    session.sea.current = SeaState::Rough;
    force_action(&mut session, "shore_fishing", 0);
    let stress = session.player.vitals.stress;
    let pain = session.player.vitals.pain;
    session.perform_action("shore_fishing").unwrap();
    assert!(session.player.vitals.stress >= stress + 4);
    assert!(session.player.vitals.pain >= pain + 5);
}

#[test]
fn boat_fishing_catches_several_fish_and_reports_leftovers() {
    let mut session = session(109);
    session.location = "near_sea".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 12, 0).unwrap();
    session.minutes_until_weather_change = 10_000;
    calm_sea(&mut session);
    force_action(&mut session, "near_sea_fishing", 100);
    let carried = session.player.inventory.carried_len();

    let view = session.perform_action("near_sea_fishing").unwrap();
    let caught = session.player.inventory.carried_len() - carried;
    assert!(
        (2..=3).contains(&caught),
        "두세 마리를 낚아야 한다: {caught}"
    );
    assert!(
        view.latest_events
            .iter()
            .any(|entry| entry.text.contains("마리를 낚았다"))
    );

    // 같은 시드면 같은 어획이 재현된다.
    let mut replay = super::session(109);
    replay.location = "near_sea".to_string();
    replay.clock = GameDateTime::new(2007, 3, 1, 12, 0).unwrap();
    replay.minutes_until_weather_change = 10_000;
    calm_sea(&mut replay);
    force_action(&mut replay, "near_sea_fishing", 100);
    replay.perform_action("near_sea_fishing").unwrap();
    assert_eq!(replay.view(), session.view());

    // 가방이 가득 차면 넘치는 분량을 두고 왔다고 기록한다.
    while (session.player.inventory.carried_len() as u32)
        < session.player.inventory.carry_limit(&session.items)
    {
        session.player.inventory.add_carried("radish", 0);
    }
    session.perform_action("near_sea_fishing").unwrap();
    assert!(
        session
            .latest_events
            .iter()
            .any(|entry| entry.text.contains("두고 왔다"))
    );
}

#[test]
fn forecast_broadcast_follows_its_windows_and_reads_stored_days() {
    let mut session = session(110);
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    let view = session.view();
    let forecast = view
        .actions
        .iter()
        .find(|action| action.id == "watch_weather_forecast")
        .expect("일기예보 행동이 있어야 한다");
    assert!(!forecast.open);
    assert_eq!(
        forecast.closed_reason.as_deref(),
        Some("예보 방송 시간이 아니다 (07–09, 12–13, 19–21시)")
    );
    assert!(matches!(
        session.perform_action("watch_weather_forecast"),
        Err(SessionError::ActionClosed { .. })
    ));

    session.clock = GameDateTime::new(2007, 3, 1, 12, 30).unwrap();
    let forecast_before = session.sea.forecast;
    let queue_before = session.sea.queue.clone();
    let view = session.perform_action("watch_weather_forecast").unwrap();
    assert_eq!(view.turn, 1);
    let lines: Vec<&str> = view
        .latest_events
        .iter()
        .map(|entry| entry.text.as_str())
        .collect();
    assert!(
        lines
            .iter()
            .any(|line| line.starts_with("오늘 남은 바다: "))
    );
    assert!(lines.iter().any(|line| line.starts_with("내일 바다: ")));
    assert!(lines.iter().any(|line| line.starts_with("모레 바다: ")));
    // 예보를 읽는 것은 저장된 요약을 그대로 보여 줄 뿐 다시 굴리지 않는다.
    assert_eq!(session.sea.forecast, forecast_before);
    assert_eq!(session.sea.queue, queue_before);
}

#[test]
fn harbor_board_and_ferry_notice_follow_the_sea() {
    let mut session = session(111);
    assert!(session.view().harbor_board.is_none());
    assert!(session.view().ferry.is_none());

    session.location = "fishing_dock".to_string();
    session.sea.current = SeaState::Choppy;
    let board = session
        .view()
        .harbor_board
        .expect("선착장에 게시판이 있어야 한다");
    assert_eq!(board.sea_label, "풍랑");
    assert_eq!(board.near_departure, "앞바다 출항 가능");
    assert_eq!(board.open_departure, "먼바다 출항 통제");
    assert!(board.today_forecast.starts_with("오늘 남은 바다: "));
    assert!(board.tomorrow_forecast.starts_with("내일 바다: "));

    session.location = "passenger_pier".to_string();
    let ferry = session
        .view()
        .ferry
        .expect("부두에 결항 안내가 있어야 한다");
    assert!(!ferry.cancelled);
    assert_eq!(ferry.text, "여객선 정상 운항");

    session.sea.current = SeaState::Rough;
    let ferry = session
        .view()
        .ferry
        .expect("부두에 결항 안내가 있어야 한다");
    assert!(ferry.cancelled);
    assert_eq!(ferry.text, "여객선 풍랑으로 결항");
}

#[test]
fn coastal_and_sea_spots_lose_extra_comfort_in_rough_seas() {
    let mut session = session(112);
    session.location = "breakwater".to_string();
    set_weather_tenths(&mut session, WeatherKind::Clear, 100);
    calm_sea(&mut session);
    let calm = session.comfort_target();

    session.sea.current = SeaState::Breezy;
    assert_eq!(session.comfort_target(), calm - 2);
    session.sea.current = SeaState::Storm;
    assert_eq!(session.comfort_target(), calm - 14);

    // 실내에서는 바다 날씨와 관계없이 쾌적 목표가 그대로다.
    session.location = "home".to_string();
    assert_eq!(session.comfort_target(), 50);
}

#[test]
fn emergency_at_sea_moves_to_the_clinic_and_tows_the_boat() {
    for seed in 0..48 {
        let mut session = session(seed);
        session.location = "near_sea".to_string();
        session.player.vitals.health = 0;
        session.check_emergency();
        assert_ne!(session.status, GameStatus::Alive);
        assert_eq!(session.location, session.world.emergency_destination());
        assert!(
            session
                .log
                .iter()
                .any(|entry| entry.text.contains("어선 선착장까지 끌고 와 주었다")),
            "시드 {seed}에서 예인 기록이 있어야 한다"
        );
    }
}

#[test]
fn old_save_without_sea_fields_loads_a_consistent_sea() {
    let content = content();
    let session = session(113);
    let json = session.to_save(113).to_json().unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
    value["state"].as_object_mut().unwrap().remove("sea");
    value["state"].as_object_mut().unwrap().remove("boat");
    let stripped = serde_json::to_string(&value).unwrap();

    let words = session.rng.state().words;
    let loaded = GameSession::from_save(
        content,
        crate::save::SaveFile::from_json(&stripped).unwrap(),
    )
    .unwrap();
    assert!(loaded.sea.is_consistent());
    assert_eq!(loaded.sea.queue.len(), 12);
    assert_eq!(loaded.boat.status, BoatStatus::Broken);
    // 옛날 세이브 초기화는 주 난수 흐름을 건드리지 않는다.
    assert_eq!(loaded.rng.state().words, words);
    assert_eq!(loaded.view().boat.label, "고장");

    // 같은 옛날 세이브를 다시 불러오면 같은 바다가 나온다.
    let again = GameSession::from_save(
        super::content(),
        crate::save::SaveFile::from_json(&stripped).unwrap(),
    )
    .unwrap();
    assert_eq!(again.sea, loaded.sea);
}

#[test]
fn broken_sea_and_boat_records_are_rejected() {
    let content = content();
    let session = session(114);
    let json = session.to_save(114).to_json().unwrap();

    let mut short_queue: serde_json::Value = serde_json::from_str(&json).unwrap();
    short_queue["state"]["sea"]["queue"]
        .as_array_mut()
        .unwrap()
        .pop();
    let bad = serde_json::to_string(&short_queue).unwrap();
    assert!(matches!(
        GameSession::from_save(
            content.clone(),
            crate::save::SaveFile::from_json(&bad).unwrap()
        ),
        Err(crate::save::SaveError::InvalidSeaState)
    ));

    let mut bad_boat: serde_json::Value = serde_json::from_str(&json).unwrap();
    bad_boat["state"]["boat"] = serde_json::json!({
        "status": { "kind": "in_repair", "ready_on": { "year": 2007, "month": 2, "day": 30 } }
    });
    let bad = serde_json::to_string(&bad_boat).unwrap();
    assert!(matches!(
        GameSession::from_save(content, crate::save::SaveFile::from_json(&bad).unwrap()),
        Err(crate::save::SaveError::InvalidBoatState)
    ));
}
