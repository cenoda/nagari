//! 바다 낚시 경제 밸런스 테스트. 돈벌이 봇과 출항 기댓값을 둔다.

use super::*;
use crate::player::Player;

/// 어업 기술 `skill`에서 한 번 출항해 `casts`회 낚시할 때의 순수익 기댓값(원).
/// 잔잔한 바다·몸 상태 정상 가정이다.
fn trip_expected_value(
    content: &Content,
    action_id: &str,
    skill: i32,
    casts: u32,
    fuel_krw: i64,
) -> f64 {
    let price = |fish_id: &str| {
        content
            .actions
            .iter()
            .find(|action| {
                action.id == format!("sell_{fish_id}") && action.location_id == "auction_house"
            })
            .unwrap_or_else(|| panic!("{fish_id} 판매 행동이 있어야 한다"))
            .success
            .money_krw as f64
    };
    let def = content.action(action_id).unwrap();
    let mut player = Player::starter();
    player.skills.insert("fishing".to_string(), skill);
    let weights = def.catch_weights(&player);
    let total: f64 = weights.iter().map(|weight| *weight as f64).sum();
    let per_fish: f64 = def
        .catch_table
        .iter()
        .zip(weights)
        .map(|(row, weight)| weight as f64 * price(&row.id))
        .sum::<f64>()
        / total;
    let count = f64::from(def.catch_count_min + def.catch_count_max) / 2.0;
    let chance = f64::from((def.base_success_chance + skill * 5 + 5).min(95)) / 100.0;
    per_fish * count * chance * f64::from(casts) - fuel_krw as f64
}

/// 해상 이동을 빼고 최단 경로로 장소를 옮긴다. 입원하면 퇴원하고 다시 간다.
fn goto(session: &mut GameSession, target: &str) {
    use std::collections::{BTreeMap, VecDeque};
    while session.location != target {
        if session.status == GameStatus::Deceased {
            panic!("돈벌이 봇이 숨졌다");
        }
        if session.status == GameStatus::Hospitalized {
            session.discharge();
            continue;
        }
        let mut prev: BTreeMap<String, String> = BTreeMap::new();
        let mut queue = VecDeque::new();
        queue.push_back(session.location.clone());
        prev.insert(session.location.clone(), String::new());
        while let Some(cur) = queue.pop_front() {
            if cur == target {
                break;
            }
            for (next, edge) in session.world.exits(&cur) {
                if edge.sea_travel || prev.contains_key(next.id.as_str()) {
                    continue;
                }
                prev.insert(next.id.clone(), cur.clone());
                queue.push_back(next.id.clone());
            }
        }
        let mut hop = target.to_string();
        while prev.get(&hop).map(String::as_str) != Some(session.location.as_str()) {
            hop = prev
                .get(&hop)
                .cloned()
                .unwrap_or_else(|| panic!("{target}로 가는 길이 없다"));
        }
        match session.travel(&hop) {
            Ok(_) => {}
            Err(SessionError::Hospitalized) => {
                session.discharge();
            }
            Err(other) => panic!("돈벌이 봇 이동 실패({hop}): {other}"),
        }
    }
}

/// 되면 하고 안 되면 넘긴다.
fn try_action(session: &mut GameSession, location: &str, id: &str) {
    goto(session, location);
    if session.status != GameStatus::Alive {
        return;
    }
    let _ = session.perform_action(id);
}

#[test]
fn wage_work_saves_three_million_krw_while_paying_loan() {
    for seed in [7, 42, 2024] {
        let mut session = session(seed);
        let start_day = session.clock.days_since_epoch();
        let mut meals = 0;
        let days = loop {
            if session.status == GameStatus::Deceased {
                panic!(
                    "시드 {seed} 봇이 숨졌다: {}일차 {} {:02}:{:02} 지갑{}원 통장{}원 빚{}원 가방{}/{} 배고픔{} 체력{} 스트레스{} 고통{} 체온{} 피로{}",
                    session.clock.days_since_epoch() - start_day,
                    session.clock.date().short_label(),
                    session.clock.hour,
                    session.clock.minute,
                    session.player.money_krw,
                    session.finance.account_krw,
                    session.finance.payoff_krw(),
                    session.player.inventory.carried().len(),
                    session.player.inventory.carry_limit(&session.items),
                    session.player.vitals.hunger,
                    session.player.vitals.health,
                    session.player.vitals.stress,
                    session.player.vitals.pain,
                    session.player.vitals.temperature,
                    session.player.vitals.fatigue,
                );
            }
            if session.status == GameStatus::Hospitalized {
                session.discharge();
                continue;
            }
            assert!(
                session.finance.boat_owned,
                "시드 {seed}에서 3백만 원을 모으기 전에 배가 팔렸다 ({}일차)",
                session.clock.days_since_epoch() - start_day
            );
            let elapsed = session.clock.days_since_epoch() - start_day;
            if session.player.money_krw >= 3_000_000 {
                break elapsed;
            }
            assert!(
                elapsed <= 365,
                "시드 {seed}에서 1년 안에 대출을 갚으며 3백만 원을 못 모았다: 지갑 {}원, 통장 {}원",
                session.player.money_krw,
                session.finance.account_krw
            );
            // 매달 자동 상환에 모자라지 않도록 영업시간에 통장을 25만 원 이상 채워 둔다.
            // 생활비 여유분(3만 원)은 지갑에 남겨 둔다.
            let target_account = session.finance_def.installment_krw;
            let needed = target_account.saturating_sub(session.finance.account_krw);
            let banking_open = session.finance_def.is_banking_day(session.clock.date())
                && (session.finance_def.window_opens_minute
                    ..session.finance_def.window_closes_minute)
                    .contains(&session.clock.minute_of_day());
            if needed > 0 && banking_open && session.player.money_krw >= needed + 30_000 {
                goto(&mut session, "auction_house");
                let _ = session.bank_deposit(needed);
                continue;
            }
            if session.player.vitals.health < 40 && session.player.money_krw >= 3_000 {
                try_action(&mut session, "health_center", "get_treatment");
                continue;
            }
            if session.player.vitals.stress >= 75 {
                try_action(&mut session, "home", "rest_at_home");
                continue;
            }
            // 돈이 없으면 굶주려도 일하러 간다.
            if session.player.vitals.hunger >= 55 && session.player.money_krw >= 1_500 {
                if (8..18).contains(&session.clock.hour) {
                    for fish in ["halfbeak", "rockfish", "black_rockfish", "black_sea_bream"] {
                        while session.carried_count(fish) > 0
                            && (8..18).contains(&session.clock.hour)
                        {
                            goto(&mut session, "auction_house");
                            if session.perform_action(&format!("sell_{fish}")).is_err() {
                                break;
                            }
                        }
                    }
                }
                meals += 1;
                goto(&mut session, "nonghyup_mart");
                if !(8..18).contains(&session.clock.hour) {
                    goto(&mut session, "home");
                    let hour = session.clock.hour;
                    if !(4..20).contains(&hour) {
                        let hours = if hour >= 20 { 8 } else { 6 - hour };
                        let _ = session.perform_sleep(hours * 60);
                    } else {
                        let _ = session.perform_action("rest_at_home");
                    }
                    continue;
                }
                // 같은 음식만 먹으면 물리므로 국수와 라면을 번갈아 먹는다.
                if meals % 2 == 0 && session.player.money_krw >= 6_000 {
                    let _ = session.perform_action("mart_noodles");
                } else {
                    if session.carried_count("ramyeon") == 0 {
                        let _ = session.perform_action("buy_ramyeon");
                    }
                    if session.carried_count("eggs") == 0 {
                        let _ = session.perform_action("buy_eggs");
                    }
                    goto(&mut session, "home");
                    if session.perform_action("cook_ramyeon").is_err()
                        && session.player.money_krw >= 6_000
                        && (8..18).contains(&session.clock.hour)
                    {
                        goto(&mut session, "nonghyup_mart");
                        let _ = session.perform_action("mart_noodles");
                    }
                }
                continue;
            }
            let hour = session.clock.hour;
            if !(4..21).contains(&hour) {
                goto(&mut session, "home");
                let hours = if hour >= 21 { 8 } else { 6 - hour };
                let _ = session.perform_sleep(hours * 60);
                continue;
            }
            let clock_before = session.clock;
            try_action(&mut session, "auction_house", "unload_catch");
            try_action(&mut session, "fishing_dock", "sort_nets");
            try_action(&mut session, "shipyard", "assist_repairs");
            try_action(&mut session, "neighbor_house", "help_neighbor_chores");
            try_action(&mut session, "shared_warehouse", "haul_warehouse_supplies");
            for fish in ["halfbeak", "rockfish", "black_rockfish", "black_sea_bream"] {
                while session.carried_count(fish) > 0 && (8..18).contains(&session.clock.hour) {
                    goto(&mut session, "auction_house");
                    if session.perform_action(&format!("sell_{fish}")).is_err() {
                        break;
                    }
                }
            }
            if session.clock.hour < 20 {
                try_action(&mut session, "breakwater", "shore_fishing");
            }
            if session.clock == clock_before {
                // 폭풍 등으로 아무 일도 못 했으면 집에서 쉬며 시간을 보낸다.
                try_action(&mut session, "home", "rest_at_home");
            }
        };
        assert!(
            days <= 365,
            "시드 {seed}에서 1년 안에 대출을 갚으며 3백만 원을 못 모았다 ({days}일)"
        );
    }
}

#[test]
fn boat_fishing_beats_shore_fishing_per_trip_once_skilled() {
    let content = content();
    let open_total_fuel = content.sea.fuel_cost_near_krw + content.sea.fuel_cost_open_krw;
    // 한 번 출항해 1회 낚시(어업 8 기준) — 먼바다는 왕복 구간 유류비 합계(25,000원)를 뺀다.
    let shore_1 = trip_expected_value(&content, "shore_fishing", 8, 1, 0);
    let near_1 = trip_expected_value(
        &content,
        "near_sea_fishing",
        8,
        1,
        content.sea.fuel_cost_near_krw,
    );
    let open_1 = trip_expected_value(&content, "open_sea_fishing", 8, 1, open_total_fuel);
    assert!(
        open_1 > near_1 && near_1 > shore_1 && shore_1 > 0.0,
        "1회 낚시 기준 먼바다({open_1:.0}) > 앞바다({near_1:.0}) > 방파제({shore_1:.0}) 순이어야 한다"
    );
    assert!(
        open_1 > shore_1 * 2.0,
        "먼바다는 1회 낚시만으로도 방파제의 두 배를 넘어야 한다: {open_1:.0}원 대 {shore_1:.0}원"
    );

    // 한 번 출항해 2회 낚시하면 초보(어업 2)도 앞바다에서 유류비를 넘겨 흑자가 난다.
    let near_novice_2 = trip_expected_value(
        &content,
        "near_sea_fishing",
        2,
        2,
        content.sea.fuel_cost_near_krw,
    );
    assert!(
        near_novice_2 > 0.0,
        "어업 2에서도 앞바다 2회 낚시는 흑자여야 한다: {near_novice_2:.0}원"
    );
}
