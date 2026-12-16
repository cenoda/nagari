use super::*;

pub(super) fn force_action(session: &mut GameSession, id: &str, chance: i32) -> ActionDef {
    let mut def = session
        .actions
        .iter()
        .find(|definition| definition.id == id)
        .cloned()
        .unwrap_or_else(|| panic!("행동 누락: {id}"));
    def.base_success_chance = chance;
    def.chance_modifiers.clear();
    def.base_minutes = 1;
    session.actions = vec![def.clone()];
    def
}

fn forced_fishing_session(seed: u64, chance: i32) -> GameSession {
    let mut session = session(seed);
    session.location = "breakwater".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 12, 0).unwrap();
    session.minutes_until_weather_change = 10_000;
    force_action(&mut session, "shore_fishing", chance);
    session
}

fn fish_ids() -> [&'static str; 4] {
    ["halfbeak", "rockfish", "black_rockfish", "black_sea_bream"]
}

#[test]
fn shore_fishing_success_grants_one_fish_and_no_money() {
    let mut session = forced_fishing_session(19, 100);
    let money = session.player.money_krw;
    let muscle = session.player.muscle;
    let stress = session.player.vitals.stress;
    let fishing = session.player.skill("fishing");
    let carried = session.player.inventory.carried_len();
    // 근육량과 어업 기술이 한 번에 오를 만큼 경험치를 채워 둔다.
    let muscle_need = crate::player::xp_required(
        muscle,
        session.balance.growth.muscle_base_xp,
        session.balance.growth.muscle_levels_per_step,
    );
    let fishing_need = crate::player::xp_required(
        fishing,
        session.balance.growth.skill_base_xp,
        session.balance.growth.skill_levels_per_step,
    );
    session.player.muscle_xp = muscle_need - 1;
    session
        .player
        .skill_xp
        .insert("fishing".to_string(), fishing_need - 1);

    let view = session.perform_action("shore_fishing").unwrap();

    assert_eq!(session.player.money_krw, money);
    assert_eq!(session.player.muscle, muscle + 1);
    assert_eq!(session.player.vitals.stress, stress - 4);
    assert_eq!(session.player.skill("fishing"), fishing + 1);
    assert_eq!(session.player.inventory.carried_len(), carried + 1);
    let caught = view.carried.last().expect("생선을 하나 챙겨야 한다");
    assert!(fish_ids().contains(&caught.item_id.as_str()));
    assert!(
        session
            .log
            .iter()
            .any(|entry| entry.text.contains("한 마리를 낚았다"))
    );
    assert!(
        !view
            .latest_changes
            .iter()
            .any(|change| change.label == "소지금")
    );
}

#[test]
fn shore_fishing_failure_grants_nothing() {
    let mut session = forced_fishing_session(19, 0);
    let money = session.player.money_krw;
    let carried = session.player.inventory.carried_len();
    let fishing = session.player.skill("fishing");

    let view = session.perform_action("shore_fishing").unwrap();

    assert_eq!(session.player.money_krw, money);
    assert_eq!(session.player.inventory.carried_len(), carried);
    assert_eq!(session.player.skill("fishing"), fishing);
    assert!(
        !view
            .carried
            .iter()
            .any(|item| fish_ids().contains(&item.item_id.as_str()))
    );
}

#[test]
fn the_caught_fish_replays_with_the_seed() {
    let run = |seed: u64| {
        let mut session = forced_fishing_session(seed, 100);
        sessions_caught(&mut session)
    };
    assert_eq!(run(2024), run(2024));
    assert!(run(2024).is_some());
}

fn sessions_caught(session: &mut GameSession) -> Option<String> {
    let view = session.perform_action("shore_fishing").ok()?;
    view.carried
        .iter()
        .find(|item| fish_ids().contains(&item.item_id.as_str()))
        .map(|item| item.item_id.clone())
}

#[test]
fn selling_consumes_the_lowest_uid_and_pays_the_price() {
    let mut session = session(31);
    session.location = "auction_house".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.minutes_until_weather_change = 10_000;
    let first = session.player.inventory.add_carried("halfbeak", 0);
    let second = session.player.inventory.add_carried("halfbeak", 0);
    let money = session.player.money_krw;

    let view = session.perform_action("sell_halfbeak").unwrap();
    assert_eq!(session.player.money_krw, money + 1_500);
    assert!(session.player.inventory.carried_instance(first).is_none());
    assert!(session.player.inventory.carried_instance(second).is_some());
    assert!(
        view.latest_changes
            .iter()
            .any(|change| change.label == "소지금" && change.value == "+1,500원")
    );
    // 하나 남았으니 판매 선택지는 아직 보인다.
    assert!(
        view.actions
            .iter()
            .any(|action| action.id == "sell_halfbeak")
    );

    let view = session.perform_action("sell_halfbeak").unwrap();
    assert_eq!(session.player.money_krw, money + 3_000);
    assert!(
        !view
            .actions
            .iter()
            .any(|action| action.id == "sell_halfbeak")
    );
}

#[test]
fn selling_without_fish_is_hidden_and_rejected_without_spending_time() {
    let mut session = session(32);
    session.location = "auction_house".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();

    let view = session.view();
    assert!(
        !view
            .actions
            .iter()
            .any(|action| action.id == "sell_halfbeak")
    );
    assert!(
        view.actions
            .iter()
            .any(|action| action.id == "unload_catch"),
        "빈 위판장 화면을 품삯 일이 채워 준다"
    );

    let clock = session.clock;
    let turn = session.turn;
    let money = session.player.money_krw;
    let error = session.perform_action("sell_halfbeak").unwrap_err();
    assert!(matches!(error, SessionError::MissingRequiredItem { .. }));
    assert_eq!(session.clock, clock);
    assert_eq!(session.turn, turn);
    assert_eq!(session.player.money_krw, money);
}

#[test]
fn cooking_consumes_ingredients_and_applies_the_table_hunger() {
    let mut session = session(33);
    session.location = "home".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.minutes_until_weather_change = 10_000;
    session.player.vitals.hunger = 90;
    let fish = session.player.inventory.add_carried("rockfish", 0);
    let rice = session.player.inventory.add_carried("instant_rice", 0);
    force_action(&mut session, "cook_rockfish_grill", 100);
    // 다음 요리 기술 1까지 1 경험치만 남겨 둔다.
    let need = crate::player::xp_required(
        session.player.skill("cooking"),
        session.balance.growth.skill_base_xp,
        session.balance.growth.skill_levels_per_step,
    );
    session
        .player
        .skill_xp
        .insert("cooking".to_string(), need - 1);
    let hunger = session.player.vitals.hunger;
    let cooking = session.player.skill("cooking");

    let view = session.perform_action("cook_rockfish_grill").unwrap();
    assert_eq!(session.player.vitals.hunger, hunger - 28);
    assert_eq!(session.player.skill("cooking"), cooking + 1);
    assert!(session.player.inventory.carried_instance(fish).is_none());
    assert!(session.player.inventory.carried_instance(rice).is_none());
    assert!(
        !view
            .actions
            .iter()
            .any(|action| action.id == "cook_rockfish_grill")
    );
}

#[test]
fn a_failed_cook_still_consumes_the_ingredients() {
    let mut session = session(34);
    session.location = "home".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.minutes_until_weather_change = 10_000;
    let fish = session.player.inventory.add_carried("rockfish", 0);
    let rice = session.player.inventory.add_carried("instant_rice", 0);
    force_action(&mut session, "cook_rockfish_grill", 0);
    let hunger = session.player.vitals.hunger;
    let cooking = session.player.skill("cooking");

    session.perform_action("cook_rockfish_grill").unwrap();
    assert!(session.player.inventory.carried_instance(fish).is_none());
    assert!(session.player.inventory.carried_instance(rice).is_none());
    assert_eq!(session.player.vitals.hunger, hunger - 14);
    assert_eq!(session.player.skill("cooking"), cooking);
}

#[test]
fn cooking_is_only_available_at_home() {
    let mut session = session(35);
    session.location = "auction_house".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.player.inventory.add_carried("ramyeon", 0);
    session.player.inventory.add_carried("eggs", 0);
    force_action(&mut session, "cook_ramyeon", 100);

    let error = session.perform_action("cook_ramyeon").unwrap_err();
    assert!(matches!(error, SessionError::ActionUnavailable { .. }));
    assert_eq!(session.turn, 0);
}

#[test]
fn counters_are_open_from_eight_until_eighteen() {
    let mut session = session(36);
    session.player.inventory.add_carried("halfbeak", 0);
    for (hour, open) in [
        (7u32, false),
        (8, true),
        (17, true),
        (18, false),
        (23, false),
    ] {
        session.clock = GameDateTime::new(2007, 3, 1, hour, 0).unwrap();

        session.location = "nonghyup_mart".to_string();
        let noodles = session
            .view()
            .actions
            .into_iter()
            .find(|action| action.id == "mart_noodles")
            .expect("국수 선택지는 늘 보인다");
        assert_eq!(noodles.open, open, "{hour}시 국수");
        assert_eq!(noodles.closed_reason.is_some(), !open);

        session.location = "auction_house".to_string();
        let sell = session
            .view()
            .actions
            .into_iter()
            .find(|action| action.id == "sell_halfbeak")
            .expect("생선을 들고 있으면 판매 선택지가 보인다");
        assert_eq!(sell.open, open, "{hour}시 판매");
        assert_eq!(
            sell.closed_reason.as_deref(),
            if open { None } else { Some("08:00에 연다") }
        );
    }
}

#[test]
fn a_closed_action_changes_nothing() {
    let mut session = session(37);
    session.location = "nonghyup_mart".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 18, 0).unwrap();
    let clock = session.clock;
    let turn = session.turn;
    let money = session.player.money_krw;

    let error = session.perform_action("mart_noodles").unwrap_err();
    assert!(matches!(error, SessionError::ActionClosed { .. }));
    assert_eq!(session.clock, clock);
    assert_eq!(session.turn, turn);
    assert_eq!(session.player.money_krw, money);
}

#[test]
fn a_meal_started_before_closing_finishes() {
    let mut session = session(38);
    session.location = "nonghyup_mart".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 17, 50).unwrap();
    session.minutes_until_weather_change = 10_000;
    let money = session.player.money_krw;
    let hunger = session.player.vitals.hunger;

    let view = session.perform_action("mart_noodles").unwrap();
    assert_eq!(view.time_text, "18:10");
    assert_eq!(session.player.money_krw, money - 6_000);
    assert!(session.player.vitals.hunger < hunger);
}

#[test]
fn travelling_into_a_counter_ignores_hours() {
    let mut session = session(39);
    session.location = "village_hall".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 7, 0).unwrap();
    session.minutes_until_weather_change = 10_000;
    session.travel("nonghyup_mart").unwrap();
    assert_eq!(session.location, "nonghyup_mart");

    session.location = "village_hall".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 19, 0).unwrap();
    session.travel("nonghyup_mart").unwrap();
    assert_eq!(session.location, "nonghyup_mart");
}

#[test]
fn wage_work_keeps_its_working_hours() {
    let mut session = session(40);
    session.location = "auction_house".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 19, 0).unwrap();
    session.minutes_until_weather_change = 10_000;
    force_action(&mut session, "unload_catch", 0);

    let error = session.perform_action("unload_catch").unwrap_err();
    assert!(matches!(error, SessionError::ActionClosed { .. }));

    // 하역은 05:00~12:00 안에만 할 수 있다.
    session.clock = GameDateTime::new(2007, 3, 2, 11, 0).unwrap();
    session.perform_action("unload_catch").unwrap();
    assert_eq!(session.turn, 1);
}

// ── Phase 6: 요리·장보기·집 보관함 ────────────────────────────────

#[test]
fn starter_knows_a_little_cooking() {
    let session = session(61);
    assert_eq!(session.player.skill("cooking"), 1);
    assert_eq!(skill_label("cooking"), "요리");
    // 옛날 세이브처럼 기술이 없으면 0으로 읽는다.
    let mut bare = Player::starter();
    bare.skills.remove("cooking");
    assert_eq!(bare.skill("cooking"), 0);
}

#[test]
fn buying_grants_the_item_inside_hours_and_closes_outside() {
    let mut session = session(62);
    session.location = "nonghyup_mart".to_string();
    session.minutes_until_weather_change = 10_000;

    session.clock = GameDateTime::new(2007, 3, 1, 8, 0).unwrap();
    let money = session.player.money_krw;
    let view = session.perform_action("buy_ramyeon").unwrap();
    assert_eq!(session.player.money_krw, money - 700);
    assert!(view.carried.iter().any(|item| item.item_id == "ramyeon"));

    for hour in [7u32, 18u32] {
        session.clock = GameDateTime::new(2007, 3, 1, hour, 0).unwrap();
        let clock = session.clock;
        let turn = session.turn;
        let money = session.player.money_krw;
        let carried = session.player.inventory.carried_len();
        let error = session.perform_action("buy_ramyeon").unwrap_err();
        assert!(
            matches!(error, SessionError::ActionClosed { .. }),
            "{hour}시"
        );
        assert_eq!(session.clock, clock);
        assert_eq!(session.turn, turn);
        assert_eq!(session.player.money_krw, money);
        assert_eq!(session.player.inventory.carried_len(), carried);
    }
}

#[test]
fn buying_with_a_full_bag_is_blocked_without_spending() {
    let mut session = session(63);
    session.location = "nonghyup_mart".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.minutes_until_weather_change = 10_000;
    let limit = session.player.inventory.carry_limit(&session.items);
    while u32::try_from(session.player.inventory.carried_len()).unwrap_or(u32::MAX) < limit {
        session.player.inventory.add_carried("ramyeon", 0);
    }

    let view = session.view();
    let buy = view
        .actions
        .iter()
        .find(|action| action.id == "buy_ramyeon")
        .expect("장보기 선택지가 보인다");
    assert_eq!(buy.blocked_reason.as_deref(), Some(BLOCKED_BAG_FULL));

    let clock = session.clock;
    let turn = session.turn;
    let money = session.player.money_krw;
    let error = session.perform_action("buy_ramyeon").unwrap_err();
    assert!(matches!(error, SessionError::NoRoomInBag { .. }));
    assert_eq!(session.clock, clock);
    assert_eq!(session.turn, turn);
    assert_eq!(session.player.money_krw, money);
}

#[test]
fn unpaid_grants_still_leave_leftovers_with_a_full_bag() {
    // 유료 차단 규칙이 낚시 같은 무료 행동의 두고 오기 규칙을 바꾸지 않는다.
    let mut session = forced_fishing_session(64, 100);
    let limit = session.player.inventory.carry_limit(&session.items);
    while u32::try_from(session.player.inventory.carried_len()).unwrap_or(u32::MAX) < limit {
        session.player.inventory.add_carried("ramyeon", 0);
    }
    let carried = session.player.inventory.carried_len();
    session.perform_action("shore_fishing").unwrap();
    assert_eq!(session.player.inventory.carried_len(), carried);
    assert!(
        session
            .log
            .iter()
            .any(|entry| entry.text.contains("두고 왔다"))
    );
}

#[test]
fn recipes_match_the_spec_table_on_success_and_failure() {
    // (id, 성공 허기, 실패 허기, 성공 스트레스, 성공 체온, 기술 +1 여부)
    let table = [
        ("cook_ramyeon", -20, -10, -2, 1, false),
        ("cook_egg_rice", -18, -9, -2, 0, false),
        ("cook_bean_sprout_gukbap", -26, -13, -3, 2, true),
        ("cook_kimchi_stew", -34, -17, -5, 2, true),
        ("cook_halfbeak_grill", -22, -11, -3, 1, true),
        ("cook_halfbeak_stew", -30, -15, -4, 2, true),
        ("cook_rockfish_grill", -28, -14, -3, 1, true),
        ("cook_rockfish_stew", -36, -18, -4, 2, true),
        ("cook_black_rockfish_grill", -35, -17, -4, 1, true),
        ("cook_black_rockfish_stew", -42, -21, -5, 2, true),
        ("cook_black_sea_bream_grill", -35, -17, -8, 1, true),
        ("cook_black_sea_bream_stew", -42, -21, -10, 2, true),
    ];
    for (id, hunger_s, hunger_f, stress_s, temp_s, gains_skill) in table {
        // 성공
        let mut ok = session(65);
        ok.location = "home".to_string();
        ok.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
        ok.minutes_until_weather_change = 10_000;
        ok.player.vitals.hunger = 90;
        ok.player.vitals.stress = 50;
        ok.player.vitals.temperature = 40;
        let def = ok
            .actions
            .iter()
            .find(|action| action.id == id)
            .cloned()
            .unwrap_or_else(|| panic!("레시피 누락: {id}"));
        for row in &def.ingredients {
            for _ in 0..row.count {
                ok.player.inventory.add_carried(&row.id, 0);
            }
        }
        force_action(&mut ok, id, 100);
        if gains_skill {
            let need = crate::player::xp_required(
                ok.player.skill("cooking"),
                ok.balance.growth.skill_base_xp,
                ok.balance.growth.skill_levels_per_step,
            );
            ok.player.skill_xp.insert("cooking".to_string(), need - 1);
        }
        let hunger = ok.player.vitals.hunger;
        let stress = ok.player.vitals.stress;
        let temp = ok.player.vitals.temperature;
        let cooking = ok.player.skill("cooking");
        ok.perform_action(id).unwrap();
        assert_eq!(ok.player.vitals.hunger, hunger + hunger_s, "{id} 성공 허기");
        assert_eq!(
            ok.player.vitals.stress,
            stress + stress_s,
            "{id} 성공 스트레스"
        );
        assert_eq!(
            ok.player.vitals.temperature,
            temp + temp_s,
            "{id} 성공 체온"
        );
        assert_eq!(
            ok.player.skill("cooking"),
            cooking + i32::from(gains_skill),
            "{id} 기술"
        );
        for row in &def.ingredients {
            assert_eq!(ok.carried_count(&row.id), 0, "{id} 재료 소모");
        }

        // 실패: 재료는 쓰고 허기는 절반, 스트레스는 +2, 체온·기술 없음
        let mut ng = session(66);
        ng.location = "home".to_string();
        ng.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
        ng.minutes_until_weather_change = 10_000;
        ng.player.vitals.hunger = 90;
        ng.player.vitals.stress = 50;
        ng.player.vitals.temperature = 40;
        for row in &def.ingredients {
            for _ in 0..row.count {
                ng.player.inventory.add_carried(&row.id, 0);
            }
        }
        force_action(&mut ng, id, 0);
        let hunger = ng.player.vitals.hunger;
        let stress = ng.player.vitals.stress;
        let temp = ng.player.vitals.temperature;
        let cooking = ng.player.skill("cooking");
        ng.perform_action(id).unwrap();
        assert_eq!(ng.player.vitals.hunger, hunger + hunger_f, "{id} 실패 허기");
        assert_eq!(ng.player.vitals.stress, stress + 2, "{id} 실패 스트레스");
        assert_eq!(ng.player.vitals.temperature, temp, "{id} 실패 체온");
        assert_eq!(ng.player.skill("cooking"), cooking, "{id} 실패 기술");
        for row in &def.ingredients {
            assert_eq!(ng.carried_count(&row.id), 0, "{id} 실패 소모");
        }
    }
}

#[test]
fn ingredients_split_across_bag_and_storage_consume_lowest_uid_first() {
    let mut first = session(67);
    first.location = "home".to_string();
    first.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    first.minutes_until_weather_change = 10_000;
    // 가방에 계란 하나(uid 낮음), 보관함에 계란 하나(uid 높음)를 둔다.
    let bag_egg = first.player.inventory.add_carried("eggs", 0);
    let stored_egg = first.player.inventory.add_carried("eggs", 0);
    first.store_item(stored_egg).unwrap();
    let rice = first.player.inventory.add_carried("instant_rice", 0);
    assert!(bag_egg < stored_egg);
    force_action(&mut first, "cook_egg_rice", 100);

    first.perform_action("cook_egg_rice").unwrap();
    // 낮은 uid(가방)부터 쓴다.
    assert!(first.player.inventory.carried_instance(bag_egg).is_none());
    assert!(
        first.storage_items.iter().any(|row| row.uid == stored_egg),
        "높은 uid는 남는다"
    );
    assert!(first.player.inventory.carried_instance(rice).is_none());

    // 반대로 보관함 uid가 더 낮으면 보관함에서 먼저 쓴다.
    let mut second = session(68);
    second.location = "home".to_string();
    second.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    second.minutes_until_weather_change = 10_000;
    let low = second.player.inventory.add_carried("eggs", 0);
    second.store_item(low).unwrap();
    let high = second.player.inventory.add_carried("eggs", 0);
    second.player.inventory.add_carried("instant_rice", 0);
    force_action(&mut second, "cook_egg_rice", 100);
    second.perform_action("cook_egg_rice").unwrap();
    assert!(
        !second.storage_items.iter().any(|row| row.uid == low),
        "낮은 uid(보관함)부터 쓴다"
    );
    assert!(second.player.inventory.carried_instance(high).is_some());
}

#[test]
fn storage_ingredients_do_not_count_away_from_home() {
    let mut session = session(69);
    session.location = "home".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.minutes_until_weather_change = 10_000;
    let egg = session.player.inventory.add_carried("eggs", 0);
    session.store_item(egg).unwrap();
    // 집에서는 보관함 계란이 보인다.
    assert_eq!(session.ingredient_available("eggs"), 1);
    // 집을 떠나면 안 보인다.
    session.location = "neighbor_house".to_string();
    assert_eq!(session.ingredient_available("eggs"), 0);
}

#[test]
fn ingredients_away_from_home_never_touch_storage() {
    let mut session = session(71);
    session.location = "home".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.minutes_until_weather_change = 10_000;
    // 보관함 계란이 가방 계란보다 uid가 낮다.
    let stored = session.player.inventory.add_carried("eggs", 0);
    session.store_item(stored).unwrap();
    let carried = session.player.inventory.add_carried("eggs", 0);
    session.player.inventory.add_carried("instant_rice", 0);
    // 같은 레시피를 집 밖에서 하는 행동으로 바꾼다.
    let mut def = force_action(&mut session, "cook_egg_rice", 100);
    def.location_id = "neighbor_house".to_string();
    session.actions = vec![def];
    session.location = "neighbor_house".to_string();

    session.perform_action("cook_egg_rice").unwrap();
    assert!(
        session.storage_items.iter().any(|row| row.uid == stored),
        "집 밖에서는 보관함 재료를 쓰지 않는다"
    );
    assert!(session.player.inventory.carried_instance(carried).is_none());
}

#[test]
fn fish_variants_hide_without_the_fish_and_show_with_it() {
    let mut session = session(70);
    session.location = "home".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    // 생선 없이 밥만 있으면 생선 요리는 안 보인다.
    session.player.inventory.add_carried("instant_rice", 0);
    let view = session.view();
    assert!(
        !view
            .actions
            .iter()
            .any(|action| action.id.contains("halfbeak")),
        "핵심 재료 없이는 목록에서 빠진다"
    );
    // 생선이 가방에 들어오면 보인다.
    session.player.inventory.add_carried("halfbeak", 0);
    let view = session.view();
    assert!(
        view.actions
            .iter()
            .any(|action| action.id == "cook_halfbeak_grill")
    );
    assert!(
        view.actions
            .iter()
            .any(|action| action.id == "cook_halfbeak_stew")
    );
    // 다른 생선 요리는 안 보인다.
    assert!(
        !view
            .actions
            .iter()
            .any(|action| action.id == "cook_rockfish_grill")
    );
    // 생선을 보관함에 넣어도 보인다.
    let fish = session
        .player
        .inventory
        .carried()
        .iter()
        .find(|row| row.item_id == "halfbeak")
        .unwrap()
        .uid;
    session.store_item(fish).unwrap();
    let view = session.view();
    assert!(
        view.actions
            .iter()
            .any(|action| action.id == "cook_halfbeak_grill")
    );
}

#[test]
fn non_key_shortage_locks_with_a_blocked_reason_and_rejects() {
    let mut session = session(71);
    session.location = "home".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    // 라면 끓이기는 핵심 재료가 없어 늘 보인다.
    let view = session.view();
    let ramyeon = view
        .actions
        .iter()
        .find(|action| action.id == "cook_ramyeon")
        .expect("비빔 없는 라면도 목록에 있다");
    assert_eq!(
        ramyeon.ingredients_text.as_deref(),
        Some("재료: 라면 1, 계란 1")
    );
    let blocked = ramyeon.blocked_reason.as_deref().expect("잠금 사유");
    assert!(blocked.starts_with("재료가 모자란다:"), "{blocked}");
    assert!(blocked.contains("라면"), "{blocked}");

    let clock = session.clock;
    let turn = session.turn;
    let error = session.perform_action("cook_ramyeon").unwrap_err();
    assert!(matches!(error, SessionError::MissingIngredients { .. }));
    assert_eq!(session.clock, clock);
    assert_eq!(session.turn, turn);

    // 재료가 다 모이면 잠금이 풀린다.
    session.player.inventory.add_carried("ramyeon", 0);
    session.player.inventory.add_carried("eggs", 0);
    let view = session.view();
    let ramyeon = view
        .actions
        .iter()
        .find(|action| action.id == "cook_ramyeon")
        .unwrap();
    assert_eq!(ramyeon.blocked_reason, None);
}

#[test]
fn grill_without_rice_is_listed_but_locked() {
    let mut session = session(72);
    session.location = "home".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.player.inventory.add_carried("rockfish", 0);
    let view = session.view();
    let grill = view
        .actions
        .iter()
        .find(|action| action.id == "cook_rockfish_grill")
        .expect("생선이 있으면 구이는 보인다");
    assert_eq!(
        grill.ingredients_text.as_deref(),
        Some("재료: 볼락 1, 즉석밥 1")
    );
    assert!(
        grill
            .blocked_reason
            .as_deref()
            .is_some_and(|reason| reason.contains("즉석밥")),
        "밥이 모자라 잠긴다: {:?}",
        grill.blocked_reason
    );
}

#[test]
fn store_and_take_move_items_and_take_one_minute() {
    let mut session = session(73);
    session.location = "home".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.minutes_until_weather_change = 10_000;
    let uid = session
        .player
        .inventory
        .carried()
        .iter()
        .find(|row| row.item_id == "wool_cap")
        .unwrap()
        .uid;

    let clock = session.clock;
    let view = session.store_item(uid).unwrap();
    assert_eq!(session.turn, 1);
    assert_eq!(view.time_text, "10:01");
    assert!(session.player.inventory.carried_instance(uid).is_none());
    assert_eq!(session.storage_items.len(), 1);
    let storage = view.storage.expect("집에서는 보관함이 보인다");
    assert_eq!(storage.name, "집 보관함");
    assert_eq!(storage.capacity, 20);
    assert_eq!(storage.count, 1);
    assert_eq!(storage.cash_krw, 0);
    assert!(
        session
            .log
            .iter()
            .any(|entry| entry.text.contains("집 보관함에 넣었다"))
    );

    let view = session.take_item(uid).unwrap();
    assert_eq!(session.turn, 2);
    assert_eq!(view.time_text, "10:02");
    assert!(session.player.inventory.carried_instance(uid).is_some());
    assert!(session.storage_items.is_empty());
    assert!(clock < session.clock);
}

#[test]
fn storage_commands_reject_invalid_requests_without_time() {
    let mut session = session(74);
    session.location = "home".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.minutes_until_weather_change = 10_000;

    // 착용한 물건은 넣을 수 없다.
    let worn = session
        .player
        .inventory
        .equipped_uid(crate::item::ItemSlot::Top)
        .unwrap();
    let clock = session.clock;
    assert!(matches!(
        session.store_item(worn),
        Err(SessionError::CannotStoreWorn)
    ));
    assert_eq!(session.clock, clock);
    assert_eq!(session.turn, 0);

    // 보관함 가득 참
    for _ in 0..20 {
        let uid = session.player.inventory.add_carried("ramyeon", 0);
        session.player.inventory.remove_carried(uid);
        session.storage_items.push(crate::item::ItemInstance {
            uid,
            item_id: "ramyeon".to_string(),
            durability: 0,
        });
    }
    let extra = session.player.inventory.add_carried("ramyeon", 0);
    assert!(matches!(
        session.store_item(extra),
        Err(SessionError::StorageFull { .. })
    ));
    assert_eq!(session.turn, 0);
    session.storage_items.clear();

    // 가방 가득 참
    let limit = session.player.inventory.carry_limit(&session.items);
    while u32::try_from(session.player.inventory.carried_len()).unwrap_or(u32::MAX) < limit {
        session.player.inventory.add_carried("ramyeon", 0);
    }
    let stored = {
        let uid = session.player.inventory.add_carried("tofu", 0);
        session.player.inventory.remove_carried(uid);
        session.storage_items.push(crate::item::ItemInstance {
            uid,
            item_id: "tofu".to_string(),
            durability: 0,
        });
        uid
    };
    // 가방이 가득 찼으니 꺼내기가 거부된다.
    assert!(matches!(
        session.take_item(stored),
        Err(SessionError::CarryFull { .. })
    ));
    assert_eq!(session.turn, 0);
    let view = session.view();
    assert!(
        view.storage
            .as_ref()
            .is_some_and(|storage| storage.items.iter().all(|row| !row.can_take))
    );
    // 가방이 가득 차도 보관함에 자리가 있으면 넣기는 된다.
    assert!(view.carried.iter().all(|row| row.can_store));

    // 집이 아니면 거부된다.
    session.location = "neighbor_house".to_string();
    assert!(matches!(
        session.store_item(extra),
        Err(SessionError::NotAtStorage)
    ));
    assert!(matches!(
        session.take_item(stored),
        Err(SessionError::NotAtStorage)
    ));
    assert!(matches!(
        session.stash_cash(1000),
        Err(SessionError::NotAtStorage)
    ));
    assert!(matches!(
        session.withdraw_cash(1000),
        Err(SessionError::NotAtStorage)
    ));
    assert!(session.view().storage.is_none(), "집 밖에서는 안 보인다");
}

#[test]
fn stash_and_withdraw_move_cash_and_take_one_minute() {
    let mut session = session(75);
    session.location = "home".to_string();
    session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    session.minutes_until_weather_change = 10_000;

    let view = session.stash_cash(10_000).unwrap();
    assert_eq!(session.player.money_krw, 20_000);
    assert_eq!(session.stored_cash_krw, 10_000);
    assert_eq!(view.time_text, "10:01");
    assert!(
        view.latest_changes
            .iter()
            .any(|change| change.label == "소지금" && change.value == "-10,000원")
    );
    assert!(
        session
            .log
            .iter()
            .any(|entry| entry.text.contains("10,000원을 넣었다"))
    );

    let view = session.withdraw_cash(5_000).unwrap();
    assert_eq!(session.player.money_krw, 25_000);
    assert_eq!(session.stored_cash_krw, 5_000);
    assert_eq!(view.time_text, "10:02");
    assert!(
        view.latest_changes
            .iter()
            .any(|change| change.label == "소지금" && change.value == "+5,000원")
    );

    // 0원과 잔액 초과는 거부된다.
    for amount in [0, -100, 100_000] {
        let clock = session.clock;
        let turn = session.turn;
        assert!(session.stash_cash(amount).is_err(), "{amount}원 넣기");
        assert_eq!(session.clock, clock);
        assert_eq!(session.turn, turn);
    }
    for amount in [0, -50, 100_000] {
        let clock = session.clock;
        assert!(session.withdraw_cash(amount).is_err(), "{amount}원 찾기");
        assert_eq!(session.clock, clock);
    }
    assert_eq!(session.player.money_krw, 25_000);
    assert_eq!(session.stored_cash_krw, 5_000);
}

#[test]
fn storage_commands_are_refused_when_hospitalized_or_dead() {
    let mut session = session(76);
    session.location = "home".to_string();
    let carried = session.player.inventory.carried()[0].uid;
    session.status = GameStatus::Hospitalized;
    assert!(matches!(
        session.store_item(carried),
        Err(SessionError::Hospitalized)
    ));
    assert!(matches!(
        session.take_item(1),
        Err(SessionError::Hospitalized)
    ));
    assert!(matches!(
        session.stash_cash(100),
        Err(SessionError::Hospitalized)
    ));
    assert!(matches!(
        session.withdraw_cash(100),
        Err(SessionError::Hospitalized)
    ));
    session.status = GameStatus::Deceased;
    assert!(matches!(
        session.store_item(carried),
        Err(SessionError::Deceased)
    ));
    assert!(matches!(
        session.withdraw_cash(100),
        Err(SessionError::Deceased)
    ));
    assert_eq!(session.turn, 0);
}

#[test]
fn same_seed_replays_cooking_and_storage_commands() {
    let script = |session: &mut GameSession| {
        session.location = "nonghyup_mart".to_string();
        session.clock = GameDateTime::new(2007, 3, 1, 9, 0).unwrap();
        session.perform_action("buy_ramyeon").unwrap();
        session.perform_action("buy_eggs").unwrap();
        session.location = "home".to_string();
        let egg = session
            .player
            .inventory
            .carried()
            .iter()
            .find(|row| row.item_id == "eggs")
            .unwrap()
            .uid;
        session.store_item(egg).unwrap();
        session.stash_cash(5_000).unwrap();
        session.perform_action("cook_ramyeon").unwrap();
        session.withdraw_cash(2_000).unwrap();
    };
    let mut a = session(77);
    let mut b = session(77);
    script(&mut a);
    script(&mut b);
    assert_eq!(json(&a.view()), json(&b.view()));
    assert_eq!(a.stored_cash_krw, b.stored_cash_krw);
    assert_eq!(a.storage_items, b.storage_items);
}

#[test]
fn shore_fishing_logs_single_catch_line_without_duplicate_grant() {
    let mut session = forced_fishing_session(19, 100);
    let view = session.perform_action("shore_fishing").unwrap();
    assert!(
        view.latest_events
            .iter()
            .any(|entry| entry.text.ends_with("한 마리를 낚았다."))
    );
    assert!(
        !view
            .latest_events
            .iter()
            .any(|entry| entry.text.contains("개를 챙겼다"))
    );

    let mut full = forced_fishing_session(19, 100);
    let limit = full.player.inventory.carry_limit(&full.items) as usize;
    while full.player.inventory.carried_len() < limit {
        full.player.inventory.add_carried("instant_rice", 0);
    }
    let view = full.perform_action("shore_fishing").unwrap();
    assert!(view.latest_events.iter().any(|entry| {
        entry
            .text
            .ends_with("한 마리를 낚았지만 가방이 가득 차 두고 왔다.")
    }));
    assert!(
        !view
            .latest_events
            .iter()
            .any(|entry| entry.text.contains("개는 두고 왔다"))
    );
}

#[test]
fn consecutive_same_meals_reduce_satiety_and_add_stress() {
    let mut session = session(77);
    for action in &mut session.actions {
        if action.id == "cook_ramyeon" || action.id == "cook_egg_rice" {
            action.base_success_chance = 100;
            action.chance_modifiers.clear();
            action.base_minutes = 1;
        }
    }

    // 라면 4번 + 계란밥 1번 재료 준비.
    for _ in 0..4 {
        session.player.inventory.add_carried("ramyeon", 0);
        session.player.inventory.add_carried("eggs", 0);
    }
    session.player.inventory.add_carried("instant_rice", 0);
    session.player.inventory.add_carried("eggs", 0);

    // 1회차: 정상 회복(-20), 기본 스트레스 -2(추가 없음).
    session.player.vitals.hunger = 50;
    session.player.vitals.stress = 10;
    let view = session.perform_action("cook_ramyeon").unwrap();
    assert_eq!(session.player.vitals.hunger, 30);
    assert_eq!(session.player.vitals.stress, 8);
    assert_eq!(session.player.same_meal_streak, 1);
    assert!(
        !view
            .latest_events
            .iter()
            .any(|entry| entry.text.contains("물린다") || entry.text.contains("물려서"))
    );

    // 2회차: 75%(-15), 기본 -2 + 추가 +3 = +1.
    session.player.vitals.hunger = 50;
    session.player.vitals.stress = 10;
    let view = session.perform_action("cook_ramyeon").unwrap();
    assert_eq!(session.player.vitals.hunger, 35);
    assert_eq!(session.player.vitals.stress, 11);
    assert_eq!(session.player.same_meal_streak, 2);
    assert!(
        view.latest_events
            .iter()
            .any(|entry| entry.text.contains("조금 물린다"))
    );

    // 3회차: 50%(-10), 기본 -2 + 추가 +6 = +4.
    session.player.vitals.hunger = 50;
    session.player.vitals.stress = 10;
    let view = session.perform_action("cook_ramyeon").unwrap();
    assert_eq!(session.player.vitals.hunger, 40);
    assert_eq!(session.player.vitals.stress, 14);
    assert_eq!(session.player.same_meal_streak, 3);
    assert!(
        view.latest_events
            .iter()
            .any(|entry| entry.text.contains("속이 더부룩하다"))
    );

    // 4회차: 최소 25%(-5), 기본 -2 + 추가 +9(상한) = +7.
    session.player.vitals.hunger = 50;
    session.player.vitals.stress = 10;
    session.perform_action("cook_ramyeon").unwrap();
    assert_eq!(session.player.vitals.hunger, 45);
    assert_eq!(session.player.vitals.stress, 17);
    assert_eq!(session.player.same_meal_streak, 4);

    // 다른 음식(계란밥)을 먹으면 연속 기록이 초기화되고 정상 회복(-18), 기본 스트레스 -2.
    session.player.vitals.hunger = 50;
    session.player.vitals.stress = 10;
    let view = session.perform_action("cook_egg_rice").unwrap();
    assert_eq!(session.player.vitals.hunger, 32);
    assert_eq!(session.player.vitals.stress, 8);
    assert_eq!(
        session.player.last_meal_id.as_deref(),
        Some("cook_egg_rice")
    );
    assert_eq!(session.player.same_meal_streak, 1);
    assert!(
        !view
            .latest_events
            .iter()
            .any(|entry| entry.text.contains("물린다") || entry.text.contains("물려서"))
    );
}
