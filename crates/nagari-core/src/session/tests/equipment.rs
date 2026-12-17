use super::*;

pub(super) fn mini_session(seed: u64) -> GameSession {
    let content = Content::from_json(
        MINI_ZONES,
        MINI_LOCATIONS,
        MINI_ACTIONS,
        MINI_ITEMS,
        &crate::solar::test_json(),
        &crate::climate::test_json(),
    )
    .expect("시험용 콘텐츠가 읽혀야 한다");
    GameSession::new(content, seed)
}

#[test]
fn starter_clothes_fill_the_slots_in_order() {
    let session = session(77);
    let view = session.view();
    assert_eq!(view.equipped.len(), ITEM_SLOTS.len());
    let slots: Vec<ItemSlot> = view.equipped.iter().map(|slot| slot.slot).collect();
    assert_eq!(slots, ITEM_SLOTS.to_vec());
    assert_eq!(view.equipped[0].name, "모자 없음");
    assert_eq!(view.equipped[1].name, "봄 외투");
    assert_eq!(view.equipped[4].name, "면 속옷");
    assert_eq!(view.equipped[4].max_durability, Some(100));
    assert_eq!(view.equipped[4].durability, Some(100));
    // 슬롯이 비어 있는 손도구는 코어가 문구를 준다.
    assert_eq!(view.equipped[7].name, "손도구 없음");
    assert!(!view.equipped[7].can_unequip);
    // 가방은 착용 중이므로 소지 개수에 들어가지 않는다.
    assert_eq!(view.carry_count, 1);
    assert_eq!(view.carry_limit, 10);
    assert_eq!(view.carried.len(), 1);
    assert_eq!(view.carried[0].name, "털모자");
}

#[test]
fn instance_uids_come_from_a_deterministic_counter() {
    let first = mini_session(41);
    let second = mini_session(41);
    let view = json(&first.view());
    assert!(view.len() > 1);
    assert_eq!(view, json(&second.view()));

    let uids: Vec<u64> = first
        .player
        .inventory
        .carried()
        .iter()
        .map(|instance| instance.uid)
        .collect();
    assert_eq!(uids, vec![4]);
    assert_eq!(first.player.inventory.equipped_uid(ItemSlot::Hat), Some(1));
}

#[test]
fn equip_swaps_the_slot_and_costs_one_minute() {
    let mut session = mini_session(9);
    let start = session.clock;
    let uid = session
        .player
        .inventory
        .carried()
        .first()
        .expect("착용하지 않은 모자가 있어야 한다")
        .uid;

    let view = session.equip(uid).unwrap();
    assert_eq!(view.turn, 1);
    assert_eq!(view.equipped[0].name, "모자 둘");
    assert_eq!(view.equipped[0].uid, Some(uid));
    assert_eq!(view.equipped[0].warmth, 7);
    assert_eq!(view.carried.len(), 1);
    assert_eq!(view.carried[0].name, "모자 하나");
    assert!(view.log.iter().any(|entry| entry.text.contains("벗고")));
    assert_eq!(session.clock, {
        let mut expected = start;
        expected.advance_minutes(EQUIP_MINUTES);
        expected
    });
}

#[test]
fn equip_rejects_unknown_uid_and_items_without_a_slot() {
    let mut mini = mini_session(10);
    assert!(matches!(mini.equip(99), Err(SessionError::UnknownItem(99))));

    let uid = mini.player.inventory.add_carried("rope", 0);
    assert!(matches!(
        mini.equip(uid),
        Err(SessionError::ItemHasNoSlot(_))
    ));
    assert_eq!(mini.turn, 0);
}

#[test]
fn unequip_moves_the_item_into_the_bag() {
    let mut session = session(14);
    let view = session.unequip("coat").unwrap();
    assert_eq!(view.equipped[1].name, "외투 없음");
    assert_eq!(view.carry_count, 2);
    assert!(
        view.carried
            .iter()
            .any(|item| item.name == "봄 외투" && item.slot == Some(ItemSlot::Coat))
    );
    assert_eq!(view.turn, 1);
}

#[test]
fn unequip_refuses_underwear_empty_slots_and_a_full_bag() {
    let mut session = session(15);
    assert!(matches!(
        session.unequip("underwear"),
        Err(SessionError::UnderwearCannotBeRemoved)
    ));
    assert!(matches!(
        session.unequip("tool"),
        Err(SessionError::EmptySlot(_))
    ));
    assert!(matches!(
        session.unequip("gloves"),
        Err(SessionError::UnknownSlot(_))
    ));
    assert_eq!(session.turn, 0);

    let limit = session.player.inventory.carry_limit(&session.items);
    for _ in 0..limit {
        session.player.inventory.add_carried("knit_shirt", 0);
    }
    assert!(matches!(
        session.unequip("coat"),
        Err(SessionError::CarryFull { .. })
    ));
    assert_eq!(session.turn, 0);
}

#[test]
fn carry_limit_counts_only_carried_items_and_grows_with_the_bag() {
    let mut session = session(16);
    assert_eq!(session.player.inventory.carried_len(), 1);
    assert_eq!(session.player.inventory.carry_limit(&session.items), 10);

    session.unequip("bag").unwrap();
    assert_eq!(session.player.inventory.carried_len(), 2);
    assert_eq!(session.player.inventory.carry_limit(&session.items), 6);

    let view = session.view();
    assert_eq!(view.carry_count, 2);
    assert_eq!(view.carry_limit, 6);
    assert_eq!(view.equipped[8].name, "가방 없음");
}

#[test]
fn unequipping_the_bag_cannot_push_carried_items_over_the_limit() {
    let mut session = session(17);
    // 가방 없이 들 수 있는 6개를 이미 채운 상태
    for _ in 0..5 {
        session.player.inventory.add_carried("knit_shirt", 0);
    }
    assert_eq!(session.player.inventory.carried_len(), 6);
    let bag = &session.view().equipped[8];
    assert!(!bag.can_unequip);
    assert!(matches!(
        session.unequip("bag"),
        Err(SessionError::CarryFull { limit: 6 })
    ));
    assert_eq!(session.turn, 0);
}

#[test]
fn exposed_comfort_target_follows_the_formula() {
    let mut session = session(17);
    assert_eq!(session.comfort_target(), 50);

    // 체온 공식이 관심사이므로 해풍 추위는 끈다.
    session.sea.current = crate::sea::SeaState::Calm;
    set_weather_tenths(&mut session, WeatherKind::Clear, 100);
    session.location = "breakwater".to_string();
    let warmth = session.player.inventory.warmth_sum(&session.items);
    let ambient = i32::from(session.ambient_temperature_c());
    let comfort = session.balance.condition.comfort;
    assert_eq!(
        session.comfort_target(),
        (comfort.sheltered_target
            + (ambient - comfort.exposed_base_ambient_c) * comfort.exposed_per_degree
            + warmth)
            .clamp(0, 100)
    );
    assert!(session.comfort_target() < 50);

    // 0도에서도 목표치는 0..=100 안에 머문다.
    set_weather_tenths(&mut session, WeatherKind::Clear, -200);
    assert_eq!(session.comfort_target(), 0);

    // 비가 오는데 외투가 없으면 8만큼 더 춥게 느낀다.
    set_weather_tenths(&mut session, WeatherKind::Rain, 100);
    let with_coat = session.comfort_target();
    let coat_warmth = session
        .items
        .get("spring_coat")
        .map_or(0, |definition| definition.warmth);
    session.player.inventory.take_equipped(ItemSlot::Coat);
    let comfort = session.balance.condition.comfort;
    assert_eq!(
        session.comfort_target(),
        (with_coat - coat_warmth - comfort.rain_without_coat_penalty).clamp(0, 100)
    );

    // 처마 밑에서는 날씨와 상관없이 50이다.
    session.location = "home".to_string();
    assert_eq!(session.comfort_target(), 50);
}

#[test]
fn snow_has_the_same_comfort_penalty_as_rain() {
    let mut rain = session(200);
    let mut snow = session(200);
    for (who, kind) in [
        (&mut rain, WeatherKind::Rain),
        (&mut snow, WeatherKind::Snow),
    ] {
        set_weather_tenths(who, kind, 100);
        who.location = "breakwater".to_string();
    }
    assert_eq!(rain.comfort_target(), snow.comfort_target());
    let with_coat = rain.comfort_target();
    let coat_warmth = rain
        .items
        .get("spring_coat")
        .map_or(0, |definition| definition.warmth);
    rain.player.inventory.take_equipped(ItemSlot::Coat);
    snow.player.inventory.take_equipped(ItemSlot::Coat);
    let comfort = rain.balance.condition.comfort;
    assert_eq!(rain.comfort_target(), snow.comfort_target());
    assert_eq!(
        snow.comfort_target(),
        (with_coat - coat_warmth - comfort.rain_without_coat_penalty).clamp(0, 100)
    );
}

#[test]
fn weather_log_only_when_kind_actually_changes() {
    let mut session = session(201);
    session.clock = GameDateTime::new(2007, 3, 1, 12, 0).unwrap();
    set_weather_tenths(&mut session, WeatherKind::Rain, 100);
    session.weather.wet_day = true;
    session.weather.precip_mask = 1 << 3;
    session.minutes_until_weather_change = 1;
    let log_len = session.log.len();

    session.advance_minutes(1);
    assert_eq!(session.weather.kind, WeatherKind::Rain);
    assert!(
        !session.log[log_len..]
            .iter()
            .any(|entry| entry.text.starts_with("날씨가 바뀌었다")),
        "같은 날씨면 날씨 로그가 없어야 한다"
    );
    assert!(
        !session
            .latest_changes
            .iter()
            .any(|change| change.label == "날씨")
    );

    session.weather.kind = WeatherKind::Clear;
    session.minutes_until_weather_change = 1;
    session.advance_minutes(1);
    assert_eq!(session.weather.kind, WeatherKind::Rain);
    assert!(
        session.log[log_len..]
            .iter()
            .any(|entry| entry.text.starts_with("날씨가 바뀌었다")),
        "날씨가 바뀌면 날씨 로그가 남아야 한다"
    );
}

#[test]
fn march_daytime_breakwater_is_colder_than_home_even_with_the_cap() {
    let mut session = session(21);
    session.clock.hour = 12;
    // 3월 맑은 낮의 기온 10°C.
    set_weather_tenths(&mut session, WeatherKind::Clear, 100);
    let cap = session
        .player
        .inventory
        .carried()
        .iter()
        .find(|instance| instance.item_id == "wool_cap")
        .map(|instance| instance.uid)
        .expect("털모자를 들고 시작한다");
    session.equip(cap).unwrap();
    session.location = "breakwater".to_string();
    assert!(session.comfort_target() < 50);
    session.location = "home".to_string();
    assert_eq!(session.comfort_target(), 50);
}

#[test]
fn walking_an_outdoor_route_counts_as_exposed() {
    let mut session = session(22);
    set_weather_tenths(&mut session, WeatherKind::Windy, 50);
    session.minutes_until_weather_change = 10_000;
    assert_eq!(session.location, "home");
    assert_eq!(session.comfort_target(), 50);

    session.walking_outdoors = true;
    let exposed = session.comfort_target();
    assert!(exposed < 50);
    session.walking_outdoors = false;

    // 집(실내)에서 출발해도 걷는 60분 동안 바깥 기준으로 식는다.
    session.player.vitals.temperature = 50;
    let route = session
        .world
        .connection("home", "village_hall")
        .expect("집과 마을회관은 이어져 있다")
        .clone();
    assert!(route.outdoor);
    session.walking_outdoors = true;
    session.advance_minutes(session.balance.condition.temperature_tick_minutes);
    session.walking_outdoors = false;
    assert_eq!(session.player.vitals.temperature, 49);

    // 같은 60분을 집에서 보내면 그대로다.
    session.player.vitals.temperature = 50;
    session.advance_minutes(session.balance.condition.temperature_tick_minutes);
    assert_eq!(session.player.vitals.temperature, 50);
}

#[test]
fn temperature_drifts_toward_the_comfort_target() {
    let mut session = session(18);
    set_weather_tenths(&mut session, WeatherKind::Clear, 120);
    // 시험이 날씨 변화에 흔들리지 않도록 바뀌는 시각을 미룬다.
    session.minutes_until_weather_change = 10_000;
    session.location = "breakwater".to_string();

    let target = session.comfort_target();
    session.player.vitals.temperature = 30;
    session.advance_minutes(session.balance.condition.temperature_tick_minutes);
    assert_eq!(session.player.vitals.temperature, 31);

    session.player.vitals.temperature = 90;
    session.advance_minutes(session.balance.condition.temperature_tick_minutes);
    assert_eq!(session.player.vitals.temperature, 89);
    assert!(target > 30 && target < 90);
}

#[test]
fn worn_underwear_loses_durability_and_is_removed_at_zero() {
    let mut session = session(19);
    session
        .player
        .inventory
        .equipped_mut(ItemSlot::Underwear)
        .expect("속옷을 입고 시작해야 한다")
        .durability = 1;

    session.advance_minutes(UNDERWEAR_WEAR_MINUTES - 1);
    assert!(
        session
            .player
            .inventory
            .equipped(ItemSlot::Underwear)
            .is_some()
    );

    session.advance_minutes(1);
    assert!(
        session
            .player
            .inventory
            .equipped(ItemSlot::Underwear)
            .is_none()
    );
    assert!(
        session
            .log
            .iter()
            .any(|entry| entry.text.contains("해어져"))
    );
    // 다 닳은 속옷은 어디에도 남지 않는다.
    assert!(!session.player.inventory.owns("cotton_underwear"));
}

#[test]
fn village_hall_wears_supplied_underwear_only_when_none_is_owned() {
    let mut session = session(20);
    session
        .player
        .inventory
        .equipped_mut(ItemSlot::Underwear)
        .unwrap()
        .durability = 1;
    session.advance_minutes(UNDERWEAR_WEAR_MINUTES);
    assert!(!session.player.inventory.owns("cotton_underwear"));

    // 보급 전에는 아무도 주지 않는다. 도착하면 가방이 아니라 바로 입는다.
    let carried_before = session.player.inventory.carried_len();
    session.travel("village_hall").unwrap();
    let worn = session
        .player
        .inventory
        .equipped(ItemSlot::Underwear)
        .expect("마을회관에서 받아 바로 입어야 한다");
    assert_eq!(worn.item_id, HALL_SUPPLY_ITEM);
    assert_eq!(worn.durability, 100);
    assert_eq!(session.player.inventory.carried_len(), carried_before);
    assert!(session.player.inventory.owns("cotton_underwear"));
    assert!(session.log.iter().any(|entry| {
        entry
            .text
            .contains("마을회관에서 기본 속옷을 받아 갈아입었다")
    }));

    // 이미 입고 있으면 다시 주지 않는다.
    let before = session.player.inventory.carried_len();
    let worn_uid = session.player.inventory.equipped_uid(ItemSlot::Underwear);
    session.travel("home").unwrap();
    session.travel("village_hall").unwrap();
    assert_eq!(session.player.inventory.carried_len(), before);
    assert_eq!(
        session.player.inventory.equipped_uid(ItemSlot::Underwear),
        worn_uid
    );
}

#[test]
fn village_hall_wears_supplied_underwear_even_when_bag_is_full() {
    let mut session = session(24);
    session.player.inventory.take_equipped(ItemSlot::Underwear);
    let limit = session.player.inventory.carry_limit(&session.items) as usize;
    while session.player.inventory.carried_len() < limit {
        session.player.inventory.add_carried("knit_shirt", 0);
    }
    session.location = HALL_SUPPLY_LOCATION.to_string();

    let clock_before = session.clock;
    let turn_before = session.turn;
    let rng_before = session.rng.state();
    session.supply_hall_underwear();

    let worn = session
        .player
        .inventory
        .equipped(ItemSlot::Underwear)
        .expect("가방이 가득 차도 바로 입어야 한다");
    assert_eq!(worn.item_id, HALL_SUPPLY_ITEM);
    assert_eq!(worn.durability, 100);
    assert_eq!(session.player.inventory.carried_len(), limit);
    assert_eq!(session.clock, clock_before);
    assert_eq!(session.turn, turn_before);
    assert_eq!(session.rng.state(), rng_before);
    assert!(session.log.iter().any(|entry| {
        entry
            .text
            .contains("마을회관에서 기본 속옷을 받아 갈아입었다")
    }));
}

#[test]
fn village_hall_wears_carried_underwear_by_lowest_uid_without_supplying() {
    let mut session = session(25);
    let mut worn = session
        .player
        .inventory
        .take_equipped(ItemSlot::Underwear)
        .unwrap();
    let low_uid = worn.uid;
    worn.durability = 37;
    session.player.inventory.add_carried_instance(worn);
    let high_uid = session.player.inventory.add_carried("cotton_underwear", 80);
    assert!(low_uid < high_uid);
    session.underwear_uid = None;
    session.location = HALL_SUPPLY_LOCATION.to_string();

    session.supply_hall_underwear();

    let equipped = session
        .player
        .inventory
        .equipped(ItemSlot::Underwear)
        .expect("가방에 있던 속옷을 입어야 한다");
    assert_eq!(equipped.uid, low_uid);
    assert_eq!(equipped.durability, 37);
    let carried_uids: Vec<u64> = session
        .player
        .inventory
        .carried()
        .iter()
        .filter(|instance| instance.item_id == "cotton_underwear")
        .map(|instance| instance.uid)
        .collect();
    assert_eq!(carried_uids, vec![high_uid]);
    assert!(
        session
            .log
            .iter()
            .any(|entry| entry.text.contains("가방에 있던 속옷으로 갈아입었다"))
    );
}

#[test]
fn village_hall_does_not_supply_or_swap_while_underwear_is_worn() {
    let mut session = session(26);
    let worn_uid = session
        .player
        .inventory
        .equipped_uid(ItemSlot::Underwear)
        .unwrap();
    let spare_uid = session.player.inventory.add_carried("cotton_underwear", 55);
    session.location = HALL_SUPPLY_LOCATION.to_string();

    session.supply_hall_underwear();

    assert_eq!(
        session.player.inventory.equipped_uid(ItemSlot::Underwear),
        Some(worn_uid)
    );
    assert_eq!(session.player.inventory.carried_len(), 2);
    assert!(
        session
            .player
            .inventory
            .carried()
            .iter()
            .any(|instance| instance.uid == spare_uid)
    );
    assert!(
        !session
            .log
            .iter()
            .any(|entry| entry.text.contains("마을회관에서 기본 속옷"))
    );
}

#[test]
fn worn_out_underwear_is_replaced_by_spare_from_bag_immediately() {
    let mut session = session(27);
    let low_uid = session.player.inventory.add_carried("cotton_underwear", 20);
    let high_uid = session.player.inventory.add_carried("cotton_underwear", 60);
    assert!(low_uid < high_uid);
    session
        .player
        .inventory
        .equipped_mut(ItemSlot::Underwear)
        .unwrap()
        .durability = 1;

    let turn_before = session.turn;
    let rng_before = session.rng.state();
    for _ in 0..UNDERWEAR_WEAR_MINUTES {
        session.tick_underwear();
    }
    assert_eq!(session.turn, turn_before);
    assert_eq!(session.rng.state(), rng_before);

    let equipped = session
        .player
        .inventory
        .equipped(ItemSlot::Underwear)
        .expect("여벌이 있으면 그 자리에서 갈아입어야 한다");
    assert_eq!(equipped.uid, low_uid);
    assert_eq!(equipped.durability, 20);
    assert!(
        session
            .player
            .inventory
            .carried()
            .iter()
            .any(|instance| instance.uid == high_uid)
    );
    assert!(
        session
            .log
            .iter()
            .any(|entry| entry.text.contains("여벌 속옷으로 갈아입었다"))
    );

    // 새로 입은 속옷은 주기를 처음부터 센다.
    session.advance_minutes(UNDERWEAR_WEAR_MINUTES - 1);
    assert_eq!(
        session
            .player
            .inventory
            .equipped(ItemSlot::Underwear)
            .unwrap()
            .durability,
        20
    );
    session.advance_minutes(1);
    assert_eq!(
        session
            .player
            .inventory
            .equipped(ItemSlot::Underwear)
            .unwrap()
            .durability,
        19
    );
}

#[test]
fn equipping_spare_as_worn_underwear_wears_out_does_not_duplicate_it() {
    let content = content();
    let mut session = GameSession::new(content.clone(), 30);
    let spare_uid = session.player.inventory.add_carried("cotton_underwear", 80);
    session
        .player
        .inventory
        .equipped_mut(ItemSlot::Underwear)
        .unwrap()
        .durability = 1;
    session.underwear_tick = 1;

    session.equip(spare_uid).unwrap();

    assert_eq!(
        session.player.inventory.equipped_uid(ItemSlot::Underwear),
        Some(spare_uid)
    );
    assert!(
        session
            .player
            .inventory
            .carried_instance(spare_uid)
            .is_none()
    );
    // 물건 번호가 겹치면 세이브를 불러올 수 없다.
    let json = session.to_save(1).to_json().unwrap();
    let parsed = crate::save::SaveFile::from_json(&json).unwrap();
    assert!(GameSession::from_save(content, parsed).is_ok());
}

#[test]
fn old_save_with_empty_underwear_slot_wears_carried_underwear_at_hall() {
    let content = content();
    let mut session = GameSession::new(content.clone(), 28);
    let mut worn = session
        .player
        .inventory
        .take_equipped(ItemSlot::Underwear)
        .unwrap();
    let low_uid = worn.uid;
    worn.durability = 37;
    session.player.inventory.add_carried_instance(worn);
    let high_uid = session.player.inventory.add_carried("cotton_underwear", 80);
    session.underwear_uid = None;
    session.underwear_tick = UNDERWEAR_WEAR_MINUTES;

    let json = session.to_save(1234).to_json().unwrap();
    let parsed = crate::save::SaveFile::from_json(&json).unwrap();
    assert_eq!(parsed.version, crate::save::SAVE_VERSION);
    assert_eq!(parsed.version, 1);
    let mut loaded = GameSession::from_save(content, parsed).unwrap();
    let carried_before = loaded.player.inventory.carried_len();

    loaded.travel("village_hall").unwrap();

    let equipped = loaded
        .player
        .inventory
        .equipped(ItemSlot::Underwear)
        .expect("예전 세이브의 가방 속옷을 입어야 한다");
    assert_eq!(equipped.uid, low_uid);
    assert_eq!(equipped.durability, 37);
    assert_eq!(loaded.player.inventory.carried_len(), carried_before - 1);
    assert!(
        loaded
            .player
            .inventory
            .carried()
            .iter()
            .any(|instance| instance.uid == high_uid)
    );
    assert!(
        loaded
            .log
            .iter()
            .any(|entry| entry.text.contains("가방에 있던 속옷으로 갈아입었다"))
    );
}

#[test]
fn auto_worn_underwear_round_trips_and_continues_wear_cycle() {
    let content = content();
    let mut session = GameSession::new(content.clone(), 29);
    session.player.inventory.take_equipped(ItemSlot::Underwear);
    session.location = HALL_SUPPLY_LOCATION.to_string();
    session.supply_hall_underwear();
    assert!(
        session
            .player
            .inventory
            .equipped(ItemSlot::Underwear)
            .is_some()
    );

    session.advance_minutes(UNDERWEAR_WEAR_MINUTES - 5);
    let json = session.to_save(4321).to_json().unwrap();
    let parsed = crate::save::SaveFile::from_json(&json).unwrap();
    assert_eq!(parsed.version, 1);
    let mut loaded = GameSession::from_save(content, parsed).unwrap();
    assert_eq!(loaded.view(), session.view());

    session.advance_minutes(5);
    loaded.advance_minutes(5);
    assert_eq!(loaded.view(), session.view());
    assert_eq!(
        session
            .player
            .inventory
            .equipped(ItemSlot::Underwear)
            .unwrap()
            .durability,
        99
    );
    assert_eq!(
        loaded
            .player
            .inventory
            .equipped(ItemSlot::Underwear)
            .unwrap()
            .durability,
        99
    );
}

#[test]
fn do_laundry_success_restores_worn_underwear() {
    let mut session = session(21);
    session
        .player
        .inventory
        .equipped_mut(ItemSlot::Underwear)
        .unwrap()
        .durability = 12;
    session.location = "alley_laundry".to_string();
    let mut definition = session
        .actions
        .iter()
        .find(|definition| definition.id == "do_laundry")
        .cloned()
        .expect("빨래 행동이 있어야 한다");
    assert!(definition.success.restore_worn_underwear);
    definition.base_success_chance = 100;
    definition.chance_modifiers = Vec::new();
    session.actions = vec![definition];

    session.perform_action("do_laundry").unwrap();
    let durability = session
        .player
        .inventory
        .equipped(ItemSlot::Underwear)
        .unwrap()
        .durability;
    assert_eq!(durability, 100);
    assert!(
        session
            .log
            .iter()
            .any(|entry| entry.text.contains("말렸다"))
    );
}

#[test]
fn laundry_does_nothing_when_no_underwear_is_worn() {
    let mut session = session(22);
    session.player.inventory.take_equipped(ItemSlot::Underwear);
    session.location = "alley_laundry".to_string();
    let mut definition = session
        .actions
        .iter()
        .find(|definition| definition.id == "do_laundry")
        .cloned()
        .unwrap();
    definition.base_success_chance = 100;
    definition.chance_modifiers = Vec::new();
    session.actions = vec![definition];

    let view = session.perform_action("do_laundry").unwrap();
    assert!(view.equipped[4].uid.is_none());
    assert!(
        !session
            .log
            .iter()
            .any(|entry| entry.text.contains("말렸다"))
    );
}

#[test]
fn granted_items_respect_the_carry_limit_and_report_leftovers() {
    let mut session = mini_session(23);
    assert_eq!(session.player.inventory.carried_len(), 1);
    // 한도 2(기본)+3(가방) 중 1개를 이미 들고 있다.
    let mut definition = session
        .actions
        .iter()
        .find(|definition| definition.id == "find_caps")
        .cloned()
        .unwrap();
    definition.success.grant_items[0].count = 6;
    session.actions = vec![definition];

    let view = session.perform_action("find_caps").unwrap();
    assert_eq!(view.carry_count, 5);
    assert_eq!(
        view.carried
            .iter()
            .filter(|item| item.item_id == "cap_b")
            .map(|item| item.count)
            .sum::<u32>(),
        5
    );
    // 같은 물건은 한 줄로 묶여 보인다.
    assert_eq!(
        view.carried
            .iter()
            .filter(|item| item.item_id == "cap_b")
            .count(),
        1
    );
    assert!(
        session
            .log
            .iter()
            .any(|entry| entry.text.contains("두고 왔다"))
    );
}

// ── Phase 3: 생선·판매·요리·영업시간 ──────────────────────────────
