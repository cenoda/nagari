//! 바다 날씨 단위 테스트.

use super::*;
use crate::rng::CoreRng;
use crate::time::GameDateTime;
use crate::weather::WeatherKind;

fn real_climate() -> ClimateNormals {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/climate.json");
    let json = std::fs::read_to_string(&path).expect("content/climate.json을 읽어야 한다");
    #[derive(serde::Deserialize)]
    struct ClimateFile {
        #[serde(default)]
        source: String,
        record_high_c_tenths: i32,
        record_low_c_tenths: i32,
        #[serde(default)]
        months: Vec<crate::climate::MonthClimate>,
    }
    let file: ClimateFile = serde_json::from_str(&json).expect("기후 JSON이 해석되어야 한다");
    ClimateNormals::new(
        file.months,
        file.record_high_c_tenths,
        file.record_low_c_tenths,
        file.source,
    )
    .expect("실제 기후 표가 검증을 통과해야 한다")
}

fn real_sea_def() -> SeaDef {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/sea.json");
    let json = std::fs::read_to_string(&path).expect("content/sea.json을 읽어야 한다");
    let def: SeaDef = serde_json::from_str(&json).expect("바다 JSON이 해석되어야 한다");
    def.validate()
        .expect("실제 바다 수치가 검증을 통과해야 한다");
    def
}

fn weather(kind: WeatherKind) -> Weather {
    Weather {
        kind,
        anomaly_tenths: 0,
        anomaly_target_tenths: 0,
        offset_tenths: kind.temperature_offset_tenths(),
        wet_day: kind.is_precip(),
        precip_mask: 0,
        legacy_base_temperature_c: None,
    }
}

#[test]
fn labels_and_thresholds_match_the_spec() {
    assert_eq!(SeaState::Calm.label(), "잔잔함");
    assert_eq!(SeaState::Breezy.label(), "너울");
    assert_eq!(SeaState::Choppy.label(), "풍랑");
    assert_eq!(SeaState::Rough.label(), "높은 파도");
    assert_eq!(SeaState::Storm.label(), "폭풍");
    assert_eq!(SeaState::from_level(9), SeaState::Storm);

    assert!(SeaState::Choppy.near_sea_open());
    assert!(!SeaState::Rough.near_sea_open());
    assert!(SeaState::Breezy.open_sea_open());
    assert!(!SeaState::Choppy.open_sea_open());
    assert!(!SeaState::Choppy.ferry_cancelled());
    assert!(SeaState::Rough.ferry_cancelled());
    assert!(SeaState::Storm.ferry_cancelled());

    assert_eq!(BoatState::default().status, BoatStatus::Broken);
}

#[test]
fn default_sea_def_matches_real_content() {
    assert_eq!(SeaDef::default().validate(), Ok(()));
    assert_eq!(real_sea_def(), SeaDef::default());
}

#[test]
fn sea_def_validation_rejects_bad_tables() {
    let mut def = SeaDef::default();
    def.months.pop();
    assert!(def.validate().is_err());

    let mut def = SeaDef::default();
    def.months[0].weights = [0, 0, 0, 0, 0];
    assert!(def.validate().is_err());

    let mut def = SeaDef::default();
    def.wind_chill[0] = 1;
    assert!(def.validate().is_err());

    let mut def = SeaDef::default();
    def.storm_return.health = 1;
    assert!(def.validate().is_err());

    let mut def = SeaDef::default();
    def.forecast_accuracy.today = 101;
    assert!(def.validate().is_err());

    let mut def = SeaDef::default();
    def.forecast_error_max.day_after = 5;
    assert!(def.validate().is_err());

    let def = SeaDef {
        repair_cost_krw: 0,
        ..SeaDef::default()
    };
    assert!(def.validate().is_err());

    let def = SeaDef {
        shipyard_opens_hour: 18,
        ..SeaDef::default()
    };
    assert!(def.validate().is_err());
}

#[test]
fn initial_fill_is_deterministic_and_keeps_twelve_slots() {
    let def = SeaDef::default();
    let climate = real_climate();
    let clock = GameDateTime::start();
    let weather = weather(WeatherKind::Clear);
    let mut a = CoreRng::from_seed(42);
    let mut b = CoreRng::from_seed(42);
    let first = SeaWeatherState::initial(&mut a, &def, &climate, &clock, &weather);
    let second = SeaWeatherState::initial(&mut b, &def, &climate, &clock, &weather);
    assert_eq!(first, second);
    assert_eq!(a.state(), b.state());
    assert_eq!(first.queue.len(), SEA_QUEUE_LEN);
    assert!(first.is_consistent());
}

#[test]
fn slot_advance_pops_the_front_and_pushes_one_back() {
    let def = SeaDef::default();
    let climate = real_climate();
    let clock = GameDateTime::start();
    let weather = weather(WeatherKind::Clear);
    let mut rng = CoreRng::from_seed(7);
    let mut state = SeaWeatherState::initial(&mut rng, &def, &climate, &clock, &weather);
    let expected_next = state.queue[0];
    let expected_tail = state.queue[SEA_QUEUE_LEN - 1];
    let changed = state.advance_slot(&mut rng, &def, &clock, WeatherKind::Clear);
    assert_eq!(
        changed,
        expected_next != {
            let mut probe = CoreRng::from_seed(7);
            SeaWeatherState::initial(&mut probe, &def, &climate, &clock, &weather).current
        }
    );
    assert_eq!(state.current, expected_next);
    assert_eq!(state.queue.len(), SEA_QUEUE_LEN);
    assert_eq!(state.queue[SEA_QUEUE_LEN - 2], expected_tail);
}

#[test]
fn winter_is_rougher_than_summer() {
    let def = SeaDef::default();
    let mut winter_rough = 0;
    let mut summer_rough = 0;
    let rounds = 4_000;
    for seed in 0..rounds {
        let mut rng = CoreRng::from_seed(seed);
        let winter =
            SeaWeatherState::initial(&mut rng, &def, &real_climate(), &january(), &clear()).current;
        if winter.level() >= SeaState::Rough.level() {
            winter_rough += 1;
        }
        let mut rng = CoreRng::from_seed(seed);
        let summer =
            SeaWeatherState::initial(&mut rng, &def, &real_climate(), &july(), &clear()).current;
        if summer.level() >= SeaState::Rough.level() {
            summer_rough += 1;
        }
    }
    assert!(
        winter_rough > summer_rough * 3,
        "겨울({winter_rough})이 여름({summer_rough})보다 훨씬 거칠어야 한다"
    );

    fn january() -> GameDateTime {
        GameDateTime::new(2007, 1, 15, 12, 0).unwrap()
    }
    fn july() -> GameDateTime {
        GameDateTime::new(2007, 7, 15, 12, 0).unwrap()
    }
    fn clear() -> Weather {
        weather(WeatherKind::Clear)
    }
}

#[test]
fn bad_weather_pushes_the_target_at_least_one_level_up() {
    let def = SeaDef::default();
    // 목표 뽑기를 여러 번 반복해 비 오는 날의 목표가 맑은 날보다 낮지 않은지 본다.
    let mut calm_targets = [0; 5];
    let mut rain_targets = [0; 5];
    for seed in 0..2_000 {
        let mut rng = CoreRng::from_seed(seed);
        calm_targets[draw_target(&mut rng, &def, 3, WeatherKind::Clear) as usize] += 1;
        let mut rng = CoreRng::from_seed(seed);
        rain_targets[draw_target(&mut rng, &def, 3, WeatherKind::Rain) as usize] += 1;
    }
    assert_eq!(rain_targets[0], 0, "비 오는 날 목표가 잔잔함이면 안 된다");
    assert!(calm_targets[0] > 0, "맑은 날은 잔잔함 목표가 나와야 한다");
}

#[test]
fn forecast_errors_stay_within_the_daily_limit() {
    let def = SeaDef::default();
    let accuracy = def.forecast_accuracy;
    let error_max = def.forecast_error_max;
    let days = [
        (accuracy.today, error_max.today),
        (accuracy.tomorrow, error_max.tomorrow),
        (accuracy.day_after, error_max.day_after),
    ];
    let mut hits = [0; 3];
    for seed in 0..2_000 {
        let mut rng = CoreRng::from_seed(seed);
        // 중간 단계(풍랑)에서 굴리면 경계 잘림 없이 오차 범위를 본다.
        for (index, (chance, max)) in days.iter().enumerate() {
            let peak = apply_forecast_error(&mut rng, SeaState::Choppy, *chance, *max);
            let diff = (peak.level() as i32 - SeaState::Choppy.level() as i32).abs();
            assert!(diff <= *max as i32, "예보 오차가 하루 한도를 넘었다");
            if diff == 0 {
                hits[index] += 1;
            }
        }
    }
    assert!(
        hits[0] > hits[1] && hits[1] > hits[2],
        "가까운 날 예보가 더 자주 맞아야 한다: {hits:?}"
    );
}

#[test]
fn legacy_init_does_not_touch_the_main_rng_stream() {
    let def = SeaDef::default();
    let climate = real_climate();
    let clock = GameDateTime::start();
    let weather = weather(WeatherKind::Clear);
    let first = SeaWeatherState::from_legacy(99, &def, &climate, &clock, &weather);
    let second = SeaWeatherState::from_legacy(99, &def, &climate, &clock, &weather);
    assert_eq!(first, second);
    assert!(first.is_consistent());
    // 날짜가 다르면 다른 바다가 나온다.
    let noon = GameDateTime::new(2007, 5, 1, 12, 0).unwrap();
    let other = SeaWeatherState::from_legacy(99, &def, &climate, &noon, &weather);
    assert_ne!(first.queue, other.queue);
}
