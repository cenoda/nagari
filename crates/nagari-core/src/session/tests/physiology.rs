use super::activities::force_action;
use super::equipment::mini_session;
use super::*;

#[test]
fn fatigue_gain_is_identical_split_or_continuous() {
    let mut continuous = session(71);
    continuous.advance_minutes(960);
    let mut split = session(71);
    for _ in 0..16 {
        split.advance_minutes(60);
    }
    // 중립 구간 960분 × 8단위 = 76.80포인트.
    for who in [&continuous, &split] {
        assert_eq!(who.player.vitals.fatigue, 76);
        assert_eq!(who.fatigue_remainder, 80);
    }
    assert_eq!(split.rhythm_hundredths, continuous.rhythm_hundredths);
    assert_eq!(split.player.vitals.hunger, continuous.player.vitals.hunger);
}

#[test]
fn rhythm_and_fatigue_clamp_at_both_ends() {
    let mut low = session(72);
    low.clock = GameDateTime::new(2007, 3, 1, 22, 0).unwrap();
    low.rhythm_hundredths = 5;
    low.player.vitals.fatigue = 99;
    low.fatigue_remainder = 99;
    low.advance_minutes(10);
    assert_eq!(low.rhythm_hundredths, 0);
    assert_eq!(low.player.vitals.fatigue, 100);
    assert_eq!(low.fatigue_remainder, 0);

    let mut high = session(72);
    high.clock = GameDateTime::new(2007, 3, 1, 22, 0).unwrap();
    high.rhythm_hundredths = 9999;
    high.player.vitals.fatigue = 50;
    high.perform_sleep(480).unwrap();
    assert_eq!(high.rhythm_hundredths, 10000);
    assert_eq!(high.player.vitals.fatigue, 0);
    assert_eq!(high.fatigue_remainder, 0);
}

#[test]
fn rhythm_band_edges_set_gain_check_and_latency() {
    for (rhythm, gain) in [(3999, 10), (4000, 8), (7999, 8), (8000, 7)] {
        let mut s = session(73);
        s.clock = GameDateTime::new(2007, 3, 1, 22, 0).unwrap();
        s.rhythm_hundredths = rhythm;
        s.advance_minutes(1);
        assert_eq!(s.fatigue_remainder, gain, "리듬 {rhythm}의 분당 피로");
        assert_eq!(s.player.vitals.fatigue, 0);
    }
    // 밤·집·피로 50이면 잠들기 시간은 5 + 구간 추가분이다.
    for (rhythm, slept) in [(3999, 25), (4000, 45), (7999, 45), (8000, 55)] {
        let mut s = session(73);
        s.clock = GameDateTime::new(2007, 3, 1, 22, 0).unwrap();
        s.rhythm_hundredths = rhythm;
        s.player.vitals.fatigue = 50;
        s.perform_sleep(60).unwrap();
        let report = s.latest_events.last().unwrap();
        assert!(
            report.text.contains(&format!("{slept}분 잤다")),
            "리듬 {rhythm}: {}",
            report.text
        );
    }
    for (rhythm, points) in [(3999, -5), (4000, 0), (7999, 0), (8000, 3)] {
        let mut s = session(73);
        s.actions = vec![home_check_action(&s, 50)];
        s.rhythm_hundredths = rhythm;
        assert_eq!(
            s.view().actions[0].success_chance,
            50 + points,
            "리듬 {rhythm}의 판정 보정"
        );
    }
}

#[test]
fn fatigue_bands_adjust_preview_and_roll_together() {
    for (fatigue, chance) in [(69, 50), (70, 40), (89, 40), (90, 30)] {
        let mut s = session(74);
        s.actions = vec![home_check_action(&s, 50)];
        s.player.vitals.fatigue = fatigue;
        assert_eq!(s.view().actions[0].success_chance, chance, "피로 {fatigue}");
        s.perform_action("rest_at_home").unwrap();
        let report = s
            .latest_events
            .iter()
            .find(|entry| entry.text.contains("성공 확률"))
            .unwrap();
        assert!(
            report.text.contains(&format!("성공 확률 {chance}%")),
            "피로 {fatigue}: {}",
            report.text
        );
    }
    let mut both = session(74);
    both.actions = vec![home_check_action(&both, 50)];
    both.rhythm_hundredths = 0;
    both.player.vitals.fatigue = 90;
    assert_eq!(both.view().actions[0].success_chance, 25);
}

#[test]
fn guaranteed_actions_ignore_condition_and_stay_quiet() {
    for base in [0, 100] {
        let mut s = session(75);
        s.actions = vec![home_check_action(&s, base)];
        s.rhythm_hundredths = 0;
        s.player.vitals.fatigue = 100;
        assert_eq!(s.view().actions[0].success_chance, base);
        s.perform_action("rest_at_home").unwrap();
        let report = s
            .latest_events
            .iter()
            .find(|entry| entry.text.contains("성공 확률"))
            .unwrap();
        assert!(report.text.contains(&format!("성공 확률 {base}%")));
        for flavor in ["눈꺼풀이", "몸이 무겁", "피로가 몰려", "정신이 맑"] {
            assert!(
                !report.text.contains(flavor),
                "확정 판정에 간접 문구가 없어야 한다: {}",
                report.text
            );
        }
    }
    let mut s = session(75);
    s.actions = vec![home_check_action(&s, 50)];
    s.rhythm_hundredths = 9000;
    s.perform_action("rest_at_home").unwrap();
    let report = s
        .latest_events
        .iter()
        .find(|entry| entry.text.contains("성공 확률"))
        .unwrap();
    assert!(report.text.contains("이상하게 정신이 맑다."));
}

#[test]
fn sleep_latency_and_tossing_when_rested_in_daytime() {
    let mut home = session(76);
    home.clock = GameDateTime::new(2007, 3, 1, 22, 0).unwrap();
    home.player.vitals.fatigue = 50;
    let view = home.perform_sleep(60).unwrap();
    assert_eq!(view.turn, 1);
    assert_eq!(home.clock, GameDateTime::new(2007, 3, 1, 23, 0).unwrap());
    let report = home.latest_events.last().unwrap();
    assert!(
        report.text.contains("15분 만에 잠들어 45분 잤다"),
        "{}",
        report.text
    );

    let mut restless = session(76);
    restless.clock = GameDateTime::new(2007, 3, 1, 13, 0).unwrap();
    restless.rhythm_hundredths = 2_000;
    restless.player.vitals.fatigue = 10;
    restless.perform_sleep(60).unwrap();
    assert_eq!(
        restless.clock,
        GameDateTime::new(2007, 3, 1, 14, 0).unwrap()
    );
    let report = restless.latest_events.last().unwrap();
    assert!(
        report.text.contains("60분 내내 뒤척이기만 했다"),
        "{}",
        report.text
    );
}

#[test]
fn sleep_rejects_non_sleep_spot_without_side_effects() {
    let mut s = session(76);
    s.clock = GameDateTime::new(2007, 3, 1, 22, 0).unwrap();
    s.location = "neighbor_house".to_string();
    s.player.vitals.fatigue = 50;
    let clock = s.clock;
    let words = s.rng.state().words;
    assert!(matches!(
        s.perform_sleep(60),
        Err(SessionError::CannotSleepHere)
    ));
    assert_eq!(s.turn, 0);
    assert_eq!(s.clock, clock);
    assert_eq!(s.rng.state().words, words);
    assert_eq!(s.night_away_minutes, 0);
}

#[test]
fn eight_quiet_hours_at_home_match_the_spec_example() {
    let mut s = session(77);
    s.clock = GameDateTime::new(2007, 3, 1, 22, 0).unwrap();
    s.player.vitals.fatigue = 80;
    s.perform_sleep(480).unwrap();
    assert_eq!(s.clock, GameDateTime::new(2007, 3, 2, 6, 0).unwrap());
    // 80 + 15×0.08 − 465×0.15 = 11.45.
    assert_eq!(s.player.vitals.fatigue, 11);
    assert_eq!(s.fatigue_remainder, 45);
    assert_eq!(s.rhythm_hundredths, 8385);
    assert_eq!(s.turn, 1);
}

#[test]
fn sleep_crosses_sunset_and_sunrise_with_exact_time() {
    let mut s = session(78);
    s.clock = GameDateTime::new(2007, 3, 1, 17, 0).unwrap();
    s.player.vitals.fatigue = 50;
    s.perform_sleep(480).unwrap();
    assert_eq!(s.clock, GameDateTime::new(2007, 3, 2, 1, 0).unwrap());
    assert_eq!(s.turn, 1);

    let mut dawn = session(78);
    dawn.clock = GameDateTime::new(2007, 3, 1, 23, 0).unwrap();
    dawn.player.vitals.fatigue = 50;
    dawn.night_away_minutes = 100;
    dawn.perform_sleep(480).unwrap();
    assert_eq!(dawn.clock, GameDateTime::new(2007, 3, 2, 7, 0).unwrap());
    // 일출에 정산하고 낮에는 다시 쌓이지 않는다.
    assert_eq!(dawn.night_away_minutes, 0);
}

#[test]
fn sleep_interruption_reports_actual_time_and_resolves_emergency_once() {
    let mut s = session(79);
    s.clock = GameDateTime::new(2007, 3, 1, 22, 0).unwrap();
    s.player.vitals.health = 1;
    s.player.vitals.hunger = 100;
    s.player.vitals.fatigue = 50;
    s.perform_sleep(480).unwrap();
    // 굶주림 틱 60분째에 체력이 0이 되어 멈춘다.
    assert_eq!(s.clock, GameDateTime::new(2007, 3, 1, 23, 0).unwrap());
    assert_eq!(s.turn, 1);
    assert_ne!(s.status, GameStatus::Alive);
    assert_eq!(s.location, s.world.emergency_destination().to_string());
    let report = s
        .latest_events
        .iter()
        .find(|entry| entry.text.contains("잠을 청"))
        .unwrap();
    assert!(
        report.text.contains("15분 만에 잠들어 45분 잤다"),
        "{}",
        report.text
    );
    assert!(
        s.latest_changes
            .iter()
            .any(|change| change.label == "시간" && change.value == "+60분")
    );
}

#[test]
fn sleep_keeps_weather_and_hunger_ticks_and_reports_them() {
    let mut s = session(80);
    s.clock = GameDateTime::new(2007, 3, 1, 22, 0).unwrap();
    s.minutes_until_weather_change = 10;
    // 22시 칸에 비가 오도록 정해 날씨 변화를 보장한다.
    set_weather_tenths(&mut s, WeatherKind::Clear, 100);
    s.weather.wet_day = true;
    s.weather.precip_mask = 1 << 5;
    s.player.vitals.fatigue = 50;
    let hunger_before = s.player.vitals.hunger;
    s.perform_sleep(60).unwrap();
    assert!(s.player.vitals.hunger > hunger_before);
    assert!(s.latest_events.len() >= 2);
    assert!(
        s.latest_events
            .iter()
            .any(|entry| entry.text.contains("날씨가 바뀌었다"))
    );
    let last = s.latest_events.last().unwrap();
    assert!(last.text.contains("잠을 청"), "{}", last.text);
    assert!(s.latest_changes.iter().any(|change| change.label == "피로"));
}

#[test]
fn sleep_rejects_bad_minutes_and_statuses_without_side_effects() {
    let mut s = session(81);
    let clock = s.clock;
    let words = s.rng.state().words;
    assert!(matches!(
        s.perform_sleep(30),
        Err(SessionError::InvalidSleepMinutes { minutes: 30 })
    ));
    assert!(matches!(
        s.perform_sleep(0),
        Err(SessionError::InvalidSleepMinutes { .. })
    ));
    assert!(matches!(
        s.perform_sleep(90),
        Err(SessionError::InvalidSleepMinutes { minutes: 90 })
    ));
    assert!(matches!(
        s.perform_sleep(780),
        Err(SessionError::InvalidSleepMinutes { minutes: 780 })
    ));
    assert_eq!(s.turn, 0);
    assert_eq!(s.clock, clock);
    assert_eq!(s.rng.state().words, words);

    s.status = GameStatus::Hospitalized;
    assert!(matches!(
        s.perform_sleep(60),
        Err(SessionError::Hospitalized)
    ));
    s.status = GameStatus::Deceased;
    assert!(matches!(s.perform_sleep(60), Err(SessionError::Deceased)));
    assert_eq!(s.turn, 0);
    assert_eq!(s.clock, clock);
    assert_eq!(s.rng.state().words, words);
}

#[test]
fn sleep_view_offers_hourly_options_only_at_sleep_spot() {
    let home = session(82);
    let options = home.view().sleep_options;
    assert_eq!(options.len(), 12);
    assert_eq!(options[0].minutes, 60);
    assert_eq!(options[0].label, "1시간");
    assert_eq!(options[11].minutes, 720);
    assert_eq!(options[11].label, "12시간");
    assert_eq!(home.view().daylight_label, "낮");
    assert_eq!(home.view().sunrise_text, "일출 06:46");
    assert_eq!(home.view().sunset_text, "일몰 18:10");

    let mut away = session(82);
    away.location = "neighbor_house".to_string();
    assert!(away.view().sleep_options.is_empty());

    let mut night = session(82);
    night.clock = GameDateTime::new(2007, 3, 1, 22, 0).unwrap();
    assert_eq!(night.view().daylight_label, "밤");

    let mut ill = session(82);
    ill.status = GameStatus::Hospitalized;
    assert!(ill.view().sleep_options.is_empty());
}

#[test]
fn same_seed_replays_sleep_commands() {
    let mut a = session(400);
    let mut b = session(400);
    a.perform_sleep(480).unwrap();
    b.perform_sleep(480).unwrap();
    assert_eq!(json(&a.view()), json(&b.view()));
    a.travel("neighbor_house").unwrap();
    b.travel("neighbor_house").unwrap();
    a.travel("home").unwrap();
    b.travel("home").unwrap();
    a.perform_sleep(60).unwrap();
    b.perform_sleep(60).unwrap();
    assert_eq!(json(&a.view()), json(&b.view()));
    assert_eq!(a.night_away_minutes, b.night_away_minutes);
    assert_eq!(a.rhythm_hundredths, b.rhythm_hundredths);
}

#[test]
fn night_absence_accumulates_across_midnight() {
    let mut s = session(83);
    s.location = "neighbor_house".to_string();
    s.clock = GameDateTime::new(2007, 3, 1, 23, 30).unwrap();
    s.advance_minutes(60);
    assert_eq!(s.night_away_minutes, 60);
    s.advance_minutes(60);
    // 자정을 넘겨도 0으로 돌아가지 않는다.
    assert_eq!(s.night_away_minutes, 120);
    assert_eq!(s.clock, GameDateTime::new(2007, 3, 2, 1, 30).unwrap());
}

#[test]
fn travel_minutes_count_as_away_at_night_only() {
    let mut night = session(84);
    night.clock = GameDateTime::new(2007, 3, 1, 20, 0).unwrap();
    night.travel("neighbor_house").unwrap();
    // 집에서 출발해도 이동 분은 전부 부재다.
    assert!(night.night_away_minutes > 0);

    let mut indoor = session(84);
    indoor.clock = GameDateTime::new(2007, 3, 1, 20, 0).unwrap();
    indoor.traveling = true;
    indoor.advance_minutes(5);
    indoor.traveling = false;
    assert_eq!(indoor.night_away_minutes, 5);

    let mut day = session(84);
    day.travel("neighbor_house").unwrap();
    assert_eq!(day.night_away_minutes, 0);
}

#[test]
fn staying_away_counts_but_sleeping_home_is_safe() {
    let mut away = session(85);
    away.clock = GameDateTime::new(2007, 3, 1, 22, 0).unwrap();
    away.location = "neighbor_house".to_string();
    away.advance_minutes(60);
    assert_eq!(away.night_away_minutes, 60);

    let mut home = session(85);
    home.clock = GameDateTime::new(2007, 3, 1, 22, 0).unwrap();
    home.player.vitals.fatigue = 50;
    home.perform_sleep(60).unwrap();
    assert_eq!(home.night_away_minutes, 0);
}

#[test]
fn returning_home_before_sunrise_keeps_the_nights_absence() {
    let mut s = session(93);
    s.location = "neighbor_house".to_string();
    s.clock = GameDateTime::new(2007, 3, 2, 6, 30).unwrap();
    s.night_away_minutes = 400;
    s.travel("home").unwrap();
    // 일출(06:45) 전에 돌아와도 그 밤의 부재는 정산에 그대로 들어간다.
    assert!(s.clock < GameDateTime::new(2007, 3, 2, 6, 45).unwrap());
    assert!(s.night_away_minutes > 400);
    let remaining = 6 * 60 + 45 - s.clock.minute_of_day();
    s.advance_minutes(remaining);
    assert_eq!(s.clock, GameDateTime::new(2007, 3, 2, 6, 45).unwrap());
    assert_eq!(s.night_away_minutes, 0);
}

#[test]
fn theft_roll_matches_replicated_rng_for_zero_half_and_full_absence() {
    for (seed, absence) in [(90u64, 0u32), (90, 377), (90, 754), (91, 754), (92, 377)] {
        let mut s = session(seed);
        s.clock = GameDateTime::new(2007, 3, 2, 6, 44).unwrap();
        s.night_away_minutes = absence;
        s.storage_items = vec![
            crate::item::ItemInstance {
                uid: 101,
                item_id: "wool_cap".to_string(),
                durability: 0,
            },
            crate::item::ItemInstance {
                uid: 102,
                item_id: "wool_cap".to_string(),
                durability: 0,
            },
        ];
        s.stored_cash_krw = 10_000;
        let dawn = GameDateTime::new(2007, 3, 2, 6, 45).unwrap();
        assert_eq!(s.solar.preceding_night_length(&dawn), 755);
        let words_before = s.rng.state().words;
        let mut replica = CoreRng::from_state(s.rng.state());
        let success = replica.roll_below(10 * 755) < absence;
        let take_cash = success && replica.roll_below(2) == 0;
        let victim = if success && !take_cash {
            Some([101u64, 102][replica.roll_below(2) as usize])
        } else {
            None
        };

        s.advance_minutes(1);

        assert_eq!(s.clock, dawn, "시드 {seed} 부재 {absence}");
        assert_eq!(s.night_away_minutes, 0);
        if absence == 0 {
            assert!(!success);
            assert_eq!(s.rng.state().words, words_before);
            assert_eq!(s.storage_items.len(), 2);
            assert_eq!(s.stored_cash_krw, 10_000);
            continue;
        }
        if take_cash {
            assert_eq!(s.stored_cash_krw, 8_000, "시드 {seed} 부재 {absence}");
            assert_eq!(s.storage_items.len(), 2);
            assert!(
                s.latest_events
                    .iter()
                    .any(|entry| entry.text.contains("2,000원"))
            );
        } else if let Some(uid) = victim {
            assert_eq!(s.storage_items.len(), 1, "시드 {seed} 부재 {absence}");
            assert!(!s.storage_items.iter().any(|row| row.uid == uid));
            assert_eq!(s.stored_cash_krw, 10_000);
        } else {
            assert!(!success);
            assert_eq!(s.storage_items.len(), 2);
            assert_eq!(s.stored_cash_krw, 10_000);
        }
    }
}

#[test]
fn theft_protects_the_last_item_small_cash_and_everything_carried() {
    // 마지막 한 개와 4원은 주사위도 굴리지 않고 지킨다.
    for seed in 0..8u64 {
        let mut s = session(100 + seed);
        s.clock = GameDateTime::new(2007, 3, 2, 6, 44).unwrap();
        s.night_away_minutes = 754;
        s.storage_items = vec![crate::item::ItemInstance {
            uid: 101,
            item_id: "wool_cap".to_string(),
            durability: 0,
        }];
        s.stored_cash_krw = 4;
        let words = s.rng.state().words;
        s.advance_minutes(1);
        assert_eq!(s.rng.state().words, words, "시드 {seed}는 건너뛰어야 한다");
        assert_eq!(s.storage_items.len(), 1);
        assert_eq!(s.stored_cash_krw, 4);
        assert_eq!(s.night_away_minutes, 0);
    }

    // 실제로 털려도 몸에 지닌 것과 지갑은 그대로다.
    let mut saw_loss = false;
    for seed in 0..500u64 {
        let mut s = session(1000 + seed);
        s.clock = GameDateTime::new(2007, 3, 2, 6, 44).unwrap();
        s.night_away_minutes = 754;
        s.storage_items = vec![
            crate::item::ItemInstance {
                uid: 101,
                item_id: "wool_cap".to_string(),
                durability: 0,
            },
            crate::item::ItemInstance {
                uid: 102,
                item_id: "wool_cap".to_string(),
                durability: 0,
            },
        ];
        s.stored_cash_krw = 10_000;
        let carried = s.player.inventory.carried().to_vec();
        let equipped: Vec<_> = ITEM_SLOTS
            .iter()
            .map(|slot| s.player.inventory.equipped(*slot).cloned())
            .collect();
        let wallet = s.player.money_krw;
        s.advance_minutes(1);
        let lost_item = s.storage_items.len() == 1;
        let lost_cash = s.stored_cash_krw == 8_000;
        assert!(!(lost_item && lost_cash), "한 번에 한 가지만 잃는다");
        if lost_item || lost_cash {
            saw_loss = true;
            assert_eq!(s.player.inventory.carried(), carried.as_slice());
            for (slot, before) in ITEM_SLOTS.iter().zip(equipped.iter()) {
                assert_eq!(s.player.inventory.equipped(*slot), before.as_ref());
            }
            assert_eq!(s.player.money_krw, wallet);
            if lost_cash {
                assert_eq!(s.storage_items.len(), 2);
            } else {
                assert_eq!(s.stored_cash_krw, 10_000);
            }
        }
    }
    assert!(saw_loss, "500개 시드 중 한 번은 털려야 한다");
}

#[test]
fn theft_is_skipped_without_rng_when_home_has_no_storage() {
    // 보관함 없는 세계(MINI)에서는 밤을 새워도 주사위를 굴리지 않는다.
    let mut s = mini_session(55);
    s.clock = GameDateTime::new(2007, 3, 1, 5, 59).unwrap();
    s.minutes_until_weather_change = 10_000;
    s.night_away_minutes = 300;
    let words = s.rng.state().words;
    s.advance_minutes(2);
    assert_eq!(s.clock, GameDateTime::new(2007, 3, 1, 6, 1).unwrap());
    assert_eq!(s.rng.state().words, words);
}

#[test]
fn storing_and_taking_at_sunrise_settle_on_post_transfer_counts() {
    // 넣기: 1개 → 2개가 되어 도둑맞을 수 있다.
    let mut saw_theft = false;
    for seed in 0..500u64 {
        let mut s = session(2000 + seed);
        s.clock = GameDateTime::new(2007, 3, 2, 6, 44).unwrap();
        s.night_away_minutes = 754;
        s.storage_items = vec![crate::item::ItemInstance {
            uid: 101,
            item_id: "wool_cap".to_string(),
            durability: 0,
        }];
        let cap = s
            .player
            .inventory
            .carried()
            .iter()
            .find(|row| row.item_id == "wool_cap")
            .unwrap()
            .uid;
        s.store_item(cap).unwrap();
        assert_eq!(s.clock, GameDateTime::new(2007, 3, 2, 6, 45).unwrap());
        assert_eq!(s.night_away_minutes, 0);
        if s.storage_items.len() == 1 {
            saw_theft = true;
            let kept = s.storage_items[0].uid;
            assert!(kept == 101 || kept == cap, "옮긴 뒤 둘 중 하나가 남는다");
            assert!(s.player.inventory.carried_instance(cap).is_none());
            break;
        }
        assert_eq!(s.storage_items.len(), 2);
    }
    assert!(saw_theft, "넣기로 2개가 되면 털리는 시드가 있어야 한다");

    // 꺼내기: 2개 → 1개가 되면 마지막 한 개라 지켜진다.
    for seed in 0..8u64 {
        let mut s = session(3000 + seed);
        s.clock = GameDateTime::new(2007, 3, 2, 6, 44).unwrap();
        s.night_away_minutes = 754;
        s.storage_items = vec![
            crate::item::ItemInstance {
                uid: 101,
                item_id: "wool_cap".to_string(),
                durability: 0,
            },
            crate::item::ItemInstance {
                uid: 102,
                item_id: "wool_cap".to_string(),
                durability: 0,
            },
        ];
        let words = s.rng.state().words;
        s.take_item(101).unwrap();
        assert_eq!(s.rng.state().words, words, "지키면 주사위를 굴리지 않는다");
        assert_eq!(s.storage_items.len(), 1);
        assert_eq!(s.storage_items[0].uid, 102);
        assert!(s.player.inventory.carried_instance(101).is_some());
    }
}

#[test]
fn cash_transfers_at_sunrise_settle_on_post_transfer_balances() {
    // 넣기: 0원 → 5,000원이 되어 1,000원을 잃을 수 있다.
    let mut saw_theft = false;
    for seed in 0..500u64 {
        let mut s = session(4000 + seed);
        s.clock = GameDateTime::new(2007, 3, 2, 6, 44).unwrap();
        s.night_away_minutes = 754;
        let wallet_before = s.player.money_krw;
        s.stash_cash(5_000).unwrap();
        let wallet = s.player.money_krw;
        let stored = s.stored_cash_krw;
        if stored == 4_000 {
            saw_theft = true;
            assert_eq!(wallet + stored + 1_000, wallet_before);
            assert!(
                s.latest_events
                    .iter()
                    .any(|entry| entry.text.contains("1,000원"))
            );
            break;
        }
        assert_eq!(stored, 5_000, "시드 {seed}는 무사해야 한다");
        assert_eq!(wallet + stored, wallet_before);
    }
    assert!(saw_theft, "넣기로 5,000원이 되면 털리는 시드가 있어야 한다");

    // 찾기: 10,000원 → 5,000원이 되어 1,000원을 잃을 수 있다.
    let mut saw_withdraw_theft = false;
    for seed in 0..500u64 {
        let mut s = session(5000 + seed);
        s.clock = GameDateTime::new(2007, 3, 2, 6, 44).unwrap();
        s.night_away_minutes = 754;
        s.stored_cash_krw = 10_000;
        let wallet_before = s.player.money_krw;
        s.withdraw_cash(5_000).unwrap();
        let wallet = s.player.money_krw;
        let stored = s.stored_cash_krw;
        if stored == 4_000 {
            saw_withdraw_theft = true;
            assert_eq!(wallet + stored + 1_000, wallet_before + 10_000);
            break;
        }
        assert_eq!(stored, 5_000, "시드 {seed}는 무사해야 한다");
        assert_eq!(wallet + stored, wallet_before + 10_000);
    }
    assert!(
        saw_withdraw_theft,
        "찾은 뒤 잔액에서도 털리는 시드가 있어야 한다"
    );
}

// ── 난이도: 몸 상태 불이익·쿨다운·성장 ────────────────────────────

#[test]
fn body_condition_penalties_apply_in_bands_and_cap_at_forty() {
    let mut s = session(900);
    s.actions = vec![home_check_action(&s, 50)];
    s.rhythm_hundredths = 4000;
    s.player.vitals.fatigue = 0;
    let chance = |s: &GameSession| s.view().actions[0].success_chance;

    for (stress, expect) in [(59, 50), (60, 45), (79, 45), (80, 40), (100, 40)] {
        s.player.vitals.stress = stress;
        assert_eq!(chance(&s), expect, "스트레스 {stress}");
    }
    s.player.vitals.stress = 15;
    for (pain, expect) in [(29, 50), (30, 45), (59, 45), (60, 40), (100, 40)] {
        s.player.vitals.pain = pain;
        assert_eq!(chance(&s), expect, "고통 {pain}");
    }
    s.player.vitals.pain = 0;
    for (temperature, expect) in [
        (0, 40),
        (19, 40),
        (20, 45),
        (39, 45),
        (40, 50),
        (60, 50),
        (61, 45),
        (80, 45),
        (81, 40),
        (100, 40),
    ] {
        s.player.vitals.temperature = temperature;
        assert_eq!(chance(&s), expect, "체온 {temperature}");
    }

    // 피로·리듬까지 더하면 -55가 되지만 감소 폭은 -40이 한계다.
    s.player.vitals.stress = 80;
    s.player.vitals.pain = 60;
    s.player.vitals.temperature = 10;
    s.player.vitals.fatigue = 90;
    s.rhythm_hundredths = 0;
    assert_eq!(chance(&s), 10);
    let report = {
        s.perform_action("rest_at_home").unwrap();
        s.latest_events
            .iter()
            .find(|entry| entry.text.contains("성공 확률"))
            .unwrap()
            .text
            .clone()
    };
    assert!(report.contains("성공 확률 10%"), "{report}");

    // 기본 100% 행동은 몸 상태를 무시한다.
    let mut certain = session(901);
    certain.actions = vec![home_check_action(&certain, 100)];
    certain.player.vitals.stress = 100;
    certain.player.vitals.pain = 100;
    certain.player.vitals.temperature = 0;
    certain.player.vitals.fatigue = 100;
    assert_eq!(certain.view().actions[0].success_chance, 100);

    // 기본 1~99% 행동의 최종 상한은 95%다.
    let mut capped = session(902);
    capped.actions = vec![home_check_action(&capped, 95)];
    capped.rhythm_hundredths = 9000;
    assert_eq!(capped.view().actions[0].success_chance, 95);
}

#[test]
fn temperature_moves_faster_outdoors_and_recovers_indoors() {
    let mut s = session(910);
    s.minutes_until_weather_change = 10_000;
    let tick = s.balance.condition.temperature_tick_minutes;
    assert_eq!(tick, 10);
    set_weather_tenths(&mut s, WeatherKind::Clear, -200);
    s.location = "breakwater".to_string();
    s.player.vitals.temperature = 50;
    s.advance_minutes(tick);
    assert_eq!(s.player.vitals.temperature, 49);

    s.location = "home".to_string();
    s.player.vitals.temperature = 40;
    s.advance_minutes(tick);
    assert_eq!(s.player.vitals.temperature, 41);
}

#[test]
fn dangerous_temperature_costs_health_every_hour() {
    let mut cold = session(911);
    cold.minutes_until_weather_change = 10_000;
    cold.location = "breakwater".to_string();
    set_weather_tenths(&mut cold, WeatherKind::Clear, -200);
    cold.player.vitals.temperature = 15;
    let damage_minutes = cold.balance.condition.temperature_damage_minutes;
    cold.advance_minutes(damage_minutes - 1);
    assert_eq!(cold.player.vitals.health, 100, "아직 1분 남았다");
    cold.advance_minutes(1);
    assert_eq!(cold.player.vitals.health, 99);
    cold.advance_minutes(damage_minutes);
    assert_eq!(cold.player.vitals.health, 98);

    // 안전한 곳으로 돌아가면 카운터가 초기화된다.
    cold.location = "home".to_string();
    cold.player.vitals.temperature = 50;
    cold.advance_minutes(1);
    assert_eq!(
        cold.temperature_damage_tick,
        cold.balance.condition.temperature_damage_minutes
    );

    let mut hot = session(912);
    hot.minutes_until_weather_change = 10_000;
    hot.location = "breakwater".to_string();
    set_weather_tenths(&mut hot, WeatherKind::Clear, 400);
    hot.player.vitals.temperature = 85;
    hot.advance_minutes(damage_minutes - 1);
    assert_eq!(hot.player.vitals.health, 100);
    hot.advance_minutes(1);
    assert_eq!(hot.player.vitals.health, 99);
}

#[test]
fn high_stress_delays_falling_asleep_by_twenty_minutes() {
    let mut calm = session(920);
    calm.clock = GameDateTime::new(2007, 3, 1, 22, 0).unwrap();
    calm.rhythm_hundredths = 4000;
    calm.player.vitals.fatigue = 50;
    calm.player.vitals.stress = 79;
    calm.perform_sleep(60).unwrap();
    assert!(
        calm.latest_events
            .last()
            .unwrap()
            .text
            .contains("15분 만에 잠들어 45분 잤다")
    );

    let mut stressed = session(920);
    stressed.clock = GameDateTime::new(2007, 3, 1, 22, 0).unwrap();
    stressed.rhythm_hundredths = 4000;
    stressed.player.vitals.fatigue = 50;
    stressed.player.vitals.stress = 80;
    stressed.perform_sleep(60).unwrap();
    assert!(
        stressed
            .latest_events
            .last()
            .unwrap()
            .text
            .contains("35분 만에 잠들어 25분 잤다")
    );
}

fn cooldown_action(session: &GameSession, days: u32, chance: i32) -> ActionDef {
    let mut def = session
        .actions
        .iter()
        .find(|definition| definition.id == "rest_at_home")
        .cloned()
        .expect("휴식 행동이 있어야 한다");
    def.id = "shift".to_string();
    def.name = "품삯 일".to_string();
    def.location_id = "home".to_string();
    def.base_success_chance = chance;
    def.chance_modifiers.clear();
    def.opens_at_hour = None;
    def.closes_at_hour = None;
    def.cooldown_days = days;
    def
}

#[test]
fn cooldown_blocks_until_the_day_boundary_and_applies_on_failure() {
    let mut s = session(930);
    s.minutes_until_weather_change = 10_000;
    s.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    s.actions = vec![cooldown_action(&s, 2, 100)];
    s.perform_action("shift").unwrap();

    let reason = |s: &GameSession| {
        s.view()
            .actions
            .iter()
            .find(|action| action.id == "shift")
            .and_then(|action| action.blocked_reason.clone())
    };
    assert_eq!(reason(&s).as_deref(), Some("오늘 일은 끝났다"));
    assert!(matches!(
        s.perform_action("shift"),
        Err(SessionError::ActionCooldown { .. })
    ));

    // 다음 날 자정을 넘으면 남은 날짜로 이유가 바뀐다.
    s.clock = GameDateTime::new(2007, 3, 2, 0, 0).unwrap();
    assert_eq!(reason(&s).as_deref(), Some("내일 다시 일이 있다"));
    assert!(matches!(
        s.perform_action("shift"),
        Err(SessionError::ActionCooldown { .. })
    ));

    // 이틀 뒤 자정을 넘기면 다시 할 수 있다.
    s.clock = GameDateTime::new(2007, 3, 3, 0, 0).unwrap();
    assert_eq!(reason(&s), None);
    s.perform_action("shift").unwrap();

    // 실패해도 쿨다운이 걸린다.
    let mut failed = session(931);
    failed.minutes_until_weather_change = 10_000;
    failed.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    failed.actions = vec![cooldown_action(&failed, 1, 0)];
    failed.perform_action("shift").unwrap();
    assert_eq!(reason(&failed).as_deref(), Some("오늘 일은 끝났다"));
    failed.clock = GameDateTime::new(2007, 3, 2, 0, 0).unwrap();
    assert_eq!(reason(&failed), None);
}

#[test]
fn cooldown_counts_from_the_completion_date_across_midnight() {
    let mut s = session(932);
    s.minutes_until_weather_change = 10_000;
    s.clock = GameDateTime::new(2007, 3, 1, 23, 30).unwrap();
    let mut def = cooldown_action(&s, 1, 100);
    def.base_minutes = 60;
    s.actions = vec![def];
    s.perform_action("shift").unwrap();
    assert_eq!(s.clock, GameDateTime::new(2007, 3, 2, 0, 30).unwrap());

    s.clock = GameDateTime::new(2007, 3, 2, 23, 59).unwrap();
    assert!(matches!(
        s.perform_action("shift"),
        Err(SessionError::ActionCooldown { .. })
    ));
    s.clock = GameDateTime::new(2007, 3, 3, 0, 0).unwrap();
    s.perform_action("shift").unwrap();
}

#[test]
fn neighbor_work_shows_cooldown_reason_and_three_day_gap() {
    let mut s = session(933);
    s.minutes_until_weather_change = 10_000;
    s.location = "neighbor_house".to_string();
    s.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
    force_action(&mut s, "help_neighbor_chores", 100);
    s.perform_action("help_neighbor_chores").unwrap();

    let view = s.view();
    let action = view
        .actions
        .iter()
        .find(|action| action.id == "help_neighbor_chores")
        .expect("할 수 없는 일도 목록에 남는다");
    assert_eq!(action.blocked_reason.as_deref(), Some("오늘 일은 끝났다"));

    s.clock = GameDateTime::new(2007, 3, 2, 10, 0).unwrap();
    let view = s.view();
    let action = view
        .actions
        .iter()
        .find(|action| action.id == "help_neighbor_chores")
        .unwrap();
    assert_eq!(
        action.blocked_reason.as_deref(),
        Some("모레 다시 일이 있다")
    );

    s.clock = GameDateTime::new(2007, 3, 4, 7, 0).unwrap();
    let view = s.view();
    let action = view
        .actions
        .iter()
        .find(|action| action.id == "help_neighbor_chores")
        .unwrap();
    assert!(!action.open);
    assert_eq!(action.closed_reason.as_deref(), Some("08:00에 연다"));
    assert_eq!(action.blocked_reason, None);
    s.clock = GameDateTime::new(2007, 3, 4, 8, 0).unwrap();
    s.perform_action("help_neighbor_chores").unwrap();
}

#[test]
fn korean_particles_match_final_consonant() {
    assert_eq!(object_particle("봄 외투"), "를");
    assert_eq!(object_particle("털모자"), "를");
    assert_eq!(object_particle("면 양말"), "을");
    assert_eq!(topic_particle("봄 외투"), "는");
    assert_eq!(topic_particle("면 양말"), "은");
    assert_eq!(subject_particle("계란"), "이");
    assert_eq!(subject_particle("두부"), "가");
    assert_eq!(direction_particle("보건소"), "로");
    assert_eq!(direction_particle("마을"), "로");
    assert_eq!(direction_particle("집"), "으로");
}
