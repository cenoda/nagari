//! 게임 세션: 턴 실행, 시간 진행, 상태 스냅숏.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::action::{self, ActionDef, ActionOutcome};
use crate::balance::Balance;
use crate::climate::ClimateNormals;
use crate::content::Content;
use crate::item::{ITEM_SLOTS, ItemDef, ItemSlot, Items};
use crate::player::{
    PAIN_CAUTION_THRESHOLD, PAIN_DANGER_THRESHOLD, Player, STRESS_CAUTION_THRESHOLD,
    STRESS_DANGER_THRESHOLD, TEMPERATURE_CAUTION_HIGH, TEMPERATURE_CAUTION_LOW,
    TEMPERATURE_DANGER_HIGH, TEMPERATURE_DANGER_LOW, VITAL_KINDS, VitalKind, VitalLevel,
};
use crate::rng::CoreRng;
use crate::solar::SolarTerms;
use crate::time::{GameDateTime, minute_label};
use crate::weather::{
    WEATHER_INTERVAL_MINUTES, Weather, WeatherKind, minutes_until_next_weather_slot,
};
use crate::world::{MapPosition, World};

/// 시드를 지정하지 않았을 때 쓰는 기본 시드.
pub const DEFAULT_SEED: u64 = 0x4E41_4741_5249_0001;

/// 보관하는 최대 로그 수.
pub const LOG_CAPACITY: usize = 200;
/// 화면에 전달하는 최대 로그 수.
pub const VIEW_LOG_LIMIT: usize = 40;

/// 배고픔이 오르는 주기(분).
pub const HUNGER_TICK_MINUTES: u32 = 30;
/// 스트레스가 오르는 주기(분).
pub const STRESS_TICK_MINUTES: u32 = 120;
/// 통증이 줄어드는 주기(분).
pub const PAIN_RECOVERY_MINUTES: u32 = 180;
/// 착용·해제에 드는 시간(분).
pub const EQUIP_MINUTES: u32 = 1;
/// 보관함 넣기·꺼내기·현금 넣기·찾기에 드는 시간(분).
pub const STORAGE_MINUTES: u32 = 1;
/// 유료 행동의 결과물이 가방에 다 들어가지 않을 때 보여 주는 문구.
pub const BLOCKED_BAG_FULL: &str = "가방에 자리가 없다";
/// 착용한 속옷 내구도가 1 줄어드는 주기(분).
pub const UNDERWEAR_WEAR_MINUTES: u32 = 180;
/// 기본 속옷을 보내 주는 장소.
pub const HALL_SUPPLY_LOCATION: &str = "village_hall";
/// 마을회관이 보내 주는 기본 속옷.
pub const HALL_SUPPLY_ITEM: &str = "cotton_underwear";
/// 이 배고픔 이상이면 체력이 줄어든다.
pub const STARVATION_HUNGER: i32 = 80;
/// 굶주림으로 체력이 줄어드는 주기(분).
pub const STARVATION_HEALTH_TICK_MINUTES: u32 = 60;
/// 체력 0에서 살아남을 기본 확률(%).
pub const SURVIVAL_CHANCE_PERCENT: i32 = 60;
/// 보건소 이송 직후 체력.
pub const HOSPITAL_RECOVERY_HEALTH: i32 = 20;
/// 생체리듬 초기값(1/100 단위).
pub const RHYTHM_INITIAL: i32 = 7500;
/// 생체리듬 상한(1/100 단위).
pub const RHYTHM_MAX: i32 = 10000;
/// 생체리듬 하위 구간 끝(0 이상 이 값 미만).
pub const RHYTHM_LOW_END: i32 = 4000;
/// 생체리듬 상위 구간 시작(이 값 이상).
pub const RHYTHM_HIGH_START: i32 = 8000;
/// 피로 1포인트당 단위.
pub const FATIGUE_UNITS_PER_POINT: i32 = 100;
/// 피로 판정 보정이 시작되는 값.
pub const FATIGUE_PENALTY_THRESHOLD: i32 = 70;
/// 피로 판정 보정이 커지는 값.
pub const FATIGUE_HEAVY_THRESHOLD: i32 = 90;
/// 최소 수면 시간(시간).
pub const SLEEP_MIN_HOURS: u32 = 1;
/// 최대 수면 시간(시간).
pub const SLEEP_MAX_HOURS: u32 = 12;
/// 잠들기 기본 시간(분).
pub const SLEEP_BASE_LATENCY: u32 = 5;
/// 낮에 잘 때 늘어나는 잠들기 시간(분).
pub const SLEEP_DAY_LATENCY: u32 = 20;
/// 이 피로 미만이면 개운해서 잠들기 어렵다.
pub const SLEEP_RESTED_FATIGUE: i32 = 40;
/// 개운할 때 늘어나는 잠들기 시간(분).
pub const SLEEP_RESTED_LATENCY: u32 = 20;

/// 게임 진행 상태.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameStatus {
    /// 정상 플레이.
    Alive,
    /// 체력 0으로 보건소에 이송된 상태. `discharge`로 퇴원해야 움직일 수 있다.
    Hospitalized,
    /// 영구 사망. 새 게임으로만 이어갈 수 있다.
    Deceased,
}

impl GameStatus {
    /// 화면 표시용 설명.
    pub const fn description(self) -> &'static str {
        match self {
            GameStatus::Alive => "생존",
            GameStatus::Hospitalized => "보건소에서 회복 중",
            GameStatus::Deceased => "사망",
        }
    }
}

/// 세션 명령 오류.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionError {
    /// 존재하지 않는 장소로 이동하려 했다.
    UnknownLocation(String),
    /// 현재 장소에서 직접 갈 수 없는 곳이다.
    NoRoute { from: String, to: String },
    /// 존재하지 않는 행동이다.
    UnknownAction(String),
    /// 지금 장소에서 할 수 없는 행동이다.
    ActionUnavailable { action: String, location: String },
    /// 행동에 필요한 소지금이 부족하다.
    InsufficientFunds {
        action: String,
        required: i64,
        available: i64,
    },
    /// 체력 0으로 인한 이송 상태에서는 먼저 퇴원해야 한다.
    Hospitalized,
    /// 사망한 상태에서는 행동할 수 없다.
    Deceased,
    /// 들고 있는 물건 중에 그 uid가 없다.
    UnknownItem(u64),
    /// 착용 슬롯이 없는 물건이라 입을 수 없다.
    ItemHasNoSlot(String),
    /// 존재하지 않는 착용 슬롯이다.
    UnknownSlot(String),
    /// 슬롯이 비어 있다.
    EmptySlot(String),
    /// 속옷은 벗을 수 없고 갈아입기만 할 수 있다.
    UnderwearCannotBeRemoved,
    /// 더 들 수 있는 물건이 없다.
    CarryFull { limit: u32 },
    /// 지금은 문을 닫은 행동이다.
    ActionClosed { action: String, reason: String },
    /// 행동에 필요한 물건을 들고 있지 않다.
    MissingRequiredItem {
        action: String,
        item: String,
        required: u32,
        available: u32,
    },
    /// 요리에 필요한 재료가 모자란다.
    MissingIngredients { action: String, missing: String },
    /// 유료 행동의 결과물이 가방에 다 들어가지 않는다.
    NoRoomInBag { action: String },
    /// 보관함이 있는 곳이 아니다.
    NotAtStorage,
    /// 보관함이 가득 찼다.
    StorageFull { limit: u32 },
    /// 보관함에 없는 물건이다.
    UnknownStoredItem(u64),
    /// 착용한 물건은 보관함에 넣을 수 없다.
    CannotStoreWorn,
    /// 금액이 1원 미만이다.
    InvalidCashAmount { amount: i64 },
    /// 들고 있는 현금이 모자란다.
    NotEnoughCash { available: i64 },
    /// 보관함에 둔 돈이 모자란다.
    NotEnoughStoredCash { available: i64 },
    /// 잘 수 있는 시간이 아니다.
    InvalidSleepMinutes { minutes: u32 },
    /// 잘 수 없는 장소다.
    CannotSleepHere,
    /// 마친 뒤 일정 기간이 지나지 않아 다시 할 수 없는 일이다.
    ActionCooldown { action: String, reason: String },
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SessionError::UnknownLocation(id) => {
                write!(f, "존재하지 않는 장소다: {id}")
            }
            SessionError::NoRoute { from, to } => {
                write!(
                    f,
                    "지금 있는 곳에서 그곳으로 바로 갈 수 없다 ({from} → {to})"
                )
            }
            SessionError::UnknownAction(id) => write!(f, "존재하지 않는 행동이다: {id}"),
            SessionError::ActionUnavailable { action, location } => {
                write!(
                    f,
                    "지금 장소({location})에서는 '{action}'{} 할 수 없다",
                    object_particle(action)
                )
            }
            SessionError::InsufficientFunds {
                action,
                required,
                available,
            } => {
                write!(
                    f,
                    "'{action}'에 {required}원이 필요하지만 소지금이 {available}원뿐이다"
                )
            }
            SessionError::Hospitalized => {
                write!(f, "보건소에서 회복 중이라 먼저 퇴원해야 한다")
            }
            SessionError::Deceased => write!(f, "이미 사망했다. 새 게임으로 다시 시작해야 한다"),
            SessionError::UnknownItem(uid) => write!(f, "소지품에 없는 물건이다: {uid}"),
            SessionError::ItemHasNoSlot(name) => {
                write!(
                    f,
                    "'{name}'{} 몸에 걸칠 수 있는 물건이 아니다",
                    topic_particle(name)
                )
            }
            SessionError::UnknownSlot(slot) => write!(f, "존재하지 않는 착용 슬롯이다: {slot}"),
            SessionError::EmptySlot(slot) => write!(f, "{slot} 칸이 비어 있다"),
            SessionError::UnderwearCannotBeRemoved => {
                write!(f, "속옷은 벗을 수 없다. 다른 속옷으로 갈아입어야 한다")
            }
            SessionError::CarryFull { limit } => {
                write!(f, "더 들 수 있는 물건이 없다 (한도 {limit}개)")
            }
            SessionError::ActionClosed { action, reason } => {
                write!(
                    f,
                    "'{action}'{} 지금 할 수 없다. {reason}",
                    topic_particle(action)
                )
            }
            SessionError::MissingRequiredItem {
                action,
                item,
                required,
                available,
            } => {
                write!(
                    f,
                    "'{action}'에는 '{item}'{} {required}개 필요한데 {available}개뿐이다",
                    subject_particle(item)
                )
            }
            SessionError::MissingIngredients { action, missing } => {
                write!(f, "'{action}'에는 재료가 모자란다: {missing}")
            }
            SessionError::NoRoomInBag { action } => {
                write!(
                    f,
                    "'{action}'{} 하려면 가방에 자리가 있어야 한다",
                    object_particle(action)
                )
            }
            SessionError::NotAtStorage => {
                write!(f, "보관함이 있는 곳에서만 할 수 있다")
            }
            SessionError::StorageFull { limit } => {
                write!(f, "보관함이 가득 찼다 (한도 {limit}개)")
            }
            SessionError::UnknownStoredItem(uid) => {
                write!(f, "보관함에 없는 물건이다: {uid}")
            }
            SessionError::CannotStoreWorn => {
                write!(f, "착용한 물건은 보관함에 넣을 수 없다")
            }
            SessionError::InvalidCashAmount { amount } => {
                write!(f, "금액이 올바르지 않다: {amount}")
            }
            SessionError::NotEnoughCash { available } => {
                write!(f, "소지금이 모자란다 (가진 돈 {available}원)")
            }
            SessionError::NotEnoughStoredCash { available } => {
                write!(f, "보관함에 둔 돈이 모자란다 (보관한 돈 {available}원)")
            }
            SessionError::InvalidSleepMinutes { minutes } => {
                write!(
                    f,
                    "잘 수 있는 시간은 {SLEEP_MIN_HOURS}~{SLEEP_MAX_HOURS}시간(1시간 단위)이다: {minutes}분"
                )
            }
            SessionError::CannotSleepHere => write!(f, "여기서는 잘 수 없다"),
            SessionError::ActionCooldown { action, reason } => {
                write!(
                    f,
                    "'{action}'{} 할 수 없다. {reason}",
                    object_particle(action)
                )
            }
        }
    }
}

impl std::error::Error for SessionError {}

/// 로그 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogKind {
    System,
    Travel,
    Action,
    Weather,
    Danger,
}

/// 직전 변화의 시각적 성격.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeTone {
    Positive,
    Negative,
    Neutral,
}

/// 세션 내부 로그 한 줄.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LogEntry {
    pub(crate) turn: u32,
    pub(crate) time_text: String,
    pub(crate) text: String,
    pub(crate) kind: LogKind,
}

/// 직전 명령 전후를 비교하기 위한 스냅숏.
struct TurnSnapshot {
    status: GameStatus,
    location: String,
    weather_kind: WeatherKind,
    player: Player,
}

/// 생체리듬 구간별 수치.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RhythmBand {
    /// 깨어 있을 때 분당 쌓이는 피로 단위.
    awake_gain: u32,
    /// 판정 보정.
    check_points: i32,
    /// 잠들기 추가 시간(분).
    extra_latency: u32,
    /// 잘 때 분당 회복되는 피로 단위.
    recovery: u32,
}

/// 생체리듬 값(1/100 단위)이 속한 구간.
const fn rhythm_band(rhythm_hundredths: i32) -> RhythmBand {
    if rhythm_hundredths < RHYTHM_LOW_END {
        RhythmBand {
            awake_gain: 10,
            check_points: -5,
            extra_latency: 30,
            recovery: 12,
        }
    } else if rhythm_hundredths < RHYTHM_HIGH_START {
        RhythmBand {
            awake_gain: 8,
            check_points: 0,
            extra_latency: 10,
            recovery: 15,
        }
    } else {
        RhythmBand {
            awake_gain: 7,
            check_points: 3,
            extra_latency: 0,
            recovery: 18,
        }
    }
}

/// 피로에 따른 판정 보정. 70 미만 0, 70~89 -10, 90 이상 -20.
const fn fatigue_penalty(fatigue: i32) -> i32 {
    if fatigue >= FATIGUE_HEAVY_THRESHOLD {
        -20
    } else if fatigue >= FATIGUE_PENALTY_THRESHOLD {
        -10
    } else {
        0
    }
}

/// 판정·수면에 붙는 간접 문구. 숨은 수치를 직접 말하지 않는다.
fn condition_flavor(rhythm_hundredths: i32, fatigue: i32) -> Option<&'static str> {
    if fatigue >= FATIGUE_HEAVY_THRESHOLD {
        Some("눈꺼풀이 저절로 감긴다.")
    } else if rhythm_hundredths < RHYTHM_LOW_END {
        Some("몸이 무겁고 머리가 멍하다.")
    } else if fatigue >= FATIGUE_PENALTY_THRESHOLD {
        Some("피로가 몰려온다.")
    } else if rhythm_hundredths >= RHYTHM_HIGH_START {
        Some("이상하게 정신이 맑다.")
    } else {
        None
    }
}

/// 게임 세션 전체.
pub struct GameSession {
    pub(crate) world: World,
    pub(crate) actions: Vec<ActionDef>,
    pub(crate) items: Items,
    pub(crate) solar: SolarTerms,
    pub(crate) climate: ClimateNormals,
    pub(crate) balance: Balance,
    pub(crate) player: Player,
    pub(crate) clock: GameDateTime,
    pub(crate) turn: u32,
    pub(crate) seed: u64,
    pub(crate) weather: Weather,
    pub(crate) minutes_until_weather_change: u32,
    pub(crate) rng: CoreRng,
    pub(crate) status: GameStatus,
    pub(crate) location: String,
    pub(crate) log: Vec<LogEntry>,
    pub(crate) latest_events: Vec<LogEntry>,
    pub(crate) latest_changes: Vec<ChangeView>,
    pub(crate) hunger_tick: u32,
    pub(crate) stress_tick: u32,
    pub(crate) pain_tick: u32,
    pub(crate) temperature_tick: u32,
    pub(crate) temperature_damage_tick: u32,
    pub(crate) starvation_tick: u32,
    pub(crate) underwear_tick: u32,
    /// 내구도 주기를 세고 있는 속옷 인스턴스.
    pub(crate) underwear_uid: Option<u64>,
    /// 실외 길을 걷는 중인지. 걷는 동안은 출발지가 실내여도 노출로 계산한다.
    pub(crate) walking_outdoors: bool,
    /// 이동 중인지. 이동 분은 밤에 집 안팎을 가리지 않고 부재로 센다.
    pub(crate) traveling: bool,
    /// 집 보관함에 둔 물건들. uid를 그대로 둔다.
    pub(crate) storage_items: Vec<crate::item::ItemInstance>,
    /// 보관함에 둔 돈(원). 0 이상이다.
    pub(crate) stored_cash_krw: i64,
    /// 숨은 생체리듬(1/100 단위). 화면·세이브 요약에 노출하지 않는다.
    pub(crate) rhythm_hundredths: i32,
    /// 피로 단위의 100 미만 나머지.
    pub(crate) fatigue_remainder: u32,
    /// 이번 밤에 집을 비운 분. 일출 정산 때마다 0으로 돌아간다.
    pub(crate) night_away_minutes: u32,
    /// 행동별 마지막 완료 날짜(1970-01-01 기준 일수). 쿨다운 계산에 쓴다.
    pub(crate) action_cooldowns: BTreeMap<String, i64>,
}

impl GameSession {
    /// 기본 시작 시각으로 새 게임을 만든다.
    pub fn new(content: Content, seed: u64) -> Self {
        Self::with_start(content, seed, GameDateTime::start())
    }

    /// 시작 시각을 지정해 새 게임을 만든다.
    pub fn with_start(content: Content, seed: u64, start: GameDateTime) -> Self {
        let Content {
            world,
            actions,
            items,
            solar,
            climate,
            balance,
        } = content;
        let mut rng = CoreRng::from_seed(seed);
        let weather = Weather::initial(&climate, &start, &mut rng);
        let location = world.start_location().to_string();
        let location_name = world
            .location(&location)
            .map(|def| def.name.clone())
            .unwrap_or_else(|| location.clone());

        let mut player = Player::starter();
        player.inventory = crate::item::Inventory::from_starter(&items);
        let underwear_uid = player.inventory.equipped_uid(ItemSlot::Underwear);
        let temperature_tick = balance.condition.temperature_tick_minutes;
        let temperature_damage_tick = balance.condition.temperature_damage_minutes;

        let mut session = Self {
            world,
            actions,
            items,
            solar,
            climate,
            balance,
            player,
            clock: start,
            turn: 0,
            seed,
            weather,
            minutes_until_weather_change: minutes_until_next_weather_slot(&start),
            rng,
            status: GameStatus::Alive,
            location,
            log: Vec::new(),
            latest_events: Vec::new(),
            latest_changes: Vec::new(),
            hunger_tick: HUNGER_TICK_MINUTES,
            stress_tick: STRESS_TICK_MINUTES,
            pain_tick: PAIN_RECOVERY_MINUTES,
            temperature_tick,
            temperature_damage_tick,
            starvation_tick: STARVATION_HEALTH_TICK_MINUTES,
            underwear_tick: UNDERWEAR_WEAR_MINUTES,
            underwear_uid,
            walking_outdoors: false,
            traveling: false,
            storage_items: Vec::new(),
            stored_cash_krw: 0,
            rhythm_hundredths: RHYTHM_INITIAL,
            fatigue_remainder: 0,
            night_away_minutes: 0,
            action_cooldowns: BTreeMap::new(),
        };

        let opening = format!(
            "{} {}, {}에서 하루를 시작한다.",
            start.date_label(),
            start.time_label(),
            location_name
        );
        session.push_log(LogKind::System, opening);
        let weather_text = format!(
            "지금 날씨는 {}, 기온은 {}°C.",
            session.weather.kind.label(),
            session.ambient_temperature_c()
        );
        session.push_log(LogKind::Weather, weather_text);
        session
    }

    /// 현재 상태 스냅숏.
    #[must_use]
    pub fn view(&self) -> GameView {
        let zone = self
            .world
            .zone_of(&self.location)
            .map(|zone| ZoneView {
                id: zone.id.clone(),
                name: zone.name.clone(),
            })
            .unwrap_or_else(|| ZoneView {
                id: String::new(),
                name: String::new(),
            });
        let zones = self
            .world
            .zones()
            .map(|def| ZoneMapView {
                id: def.id.clone(),
                name: def.name.clone(),
                description: def.description.clone(),
                map: def.map,
                playable: self.world.zone_is_playable(&def.id),
                current: def.id == zone.id,
            })
            .collect();
        let location = self
            .world
            .location(&self.location)
            .map(|def| LocationView {
                id: def.id.clone(),
                name: def.name.clone(),
                description: def.description.clone(),
                map: def.map,
            })
            .unwrap_or_else(|| LocationView {
                id: self.location.clone(),
                name: self.location.clone(),
                description: String::new(),
                map: MapPosition { x: 0, y: 0 },
            });

        let can_act = self.status == GameStatus::Alive;
        let exits = if can_act {
            self.world
                .exits(&self.location)
                .into_iter()
                .map(|(target, connection)| ExitView {
                    location_id: target.id.clone(),
                    name: target.name.clone(),
                    zone_name: self
                        .world
                        .zone(&target.zone_id)
                        .map_or_else(String::new, |zone| zone.name.clone()),
                    map: target.map,
                    base_minutes: connection.base_minutes,
                    estimated_minutes: action::modified_minutes(
                        connection.base_minutes,
                        connection.outdoor,
                        self.weather.kind,
                        &self.player.vitals,
                    ),
                    outdoor: connection.outdoor,
                })
                .collect()
        } else {
            Vec::new()
        };

        let actions = if can_act {
            self.actions
                .iter()
                .filter(|definition| definition.location_id == self.location)
                .filter(|definition| self.has_required_items(definition))
                .filter(|definition| self.has_key_ingredients(definition))
                .map(|definition| ActionView {
                    id: definition.id.clone(),
                    name: definition.name.clone(),
                    description: definition.description.clone(),
                    cost_krw: definition.cost_krw,
                    can_afford: self.player.money_krw >= definition.cost_krw,
                    open: definition.is_open_at(self.clock.hour),
                    closed_reason: definition.closed_reason(self.clock.hour),
                    blocked_reason: self.blocked_reason(definition),
                    ingredients_text: self.ingredients_text(definition),
                    base_minutes: definition.base_minutes,
                    estimated_minutes: action::modified_minutes(
                        definition.base_minutes,
                        definition.outdoor,
                        self.weather.kind,
                        &self.player.vitals,
                    ),
                    success_chance: action::success_chance_adjusted(
                        definition,
                        &self.player,
                        self.condition_adjustment(),
                    ),
                })
                .collect()
        } else {
            Vec::new()
        };

        let carried_count = u32::try_from(self.player.inventory.carried_len()).unwrap_or(u32::MAX);
        let carry_limit = self.player.inventory.carry_limit(&self.items);
        let equipped = ITEM_SLOTS
            .into_iter()
            .map(|slot| self.slot_view(slot, can_act))
            .collect();
        let storage_room = self.storage_has_room();
        let at_storage = self.at_storage_location();
        let carried = group_instances(self.player.inventory.carried())
            .into_iter()
            .map(|(instance, count)| {
                let def = self.items.get(&instance.item_id);
                ItemView {
                    uid: instance.uid,
                    count,
                    item_id: instance.item_id.clone(),
                    name: def.map_or_else(
                        || instance.item_id.clone(),
                        |definition| definition.name.clone(),
                    ),
                    slot: def.and_then(|definition| definition.slot),
                    warmth: def.map_or(0, |definition| definition.warmth),
                    durability: def
                        .filter(|definition| definition.has_durability())
                        .map(|_| instance.durability),
                    max_durability: def
                        .filter(|definition| definition.has_durability())
                        .map(|definition| definition.max_durability),
                    can_equip: can_act
                        && def.is_some_and(|definition| {
                            definition
                                .slot
                                .is_some_and(|slot| self.carry_fits_after(slot, Some(definition)))
                        }),
                    can_store: can_act && at_storage && storage_room,
                }
            })
            .collect();
        let storage = self.storage_view(can_act);

        let log_start = self.log.len().saturating_sub(VIEW_LOG_LIMIT);
        let (sunrise, sunset) = self.solar.sun_times(&self.clock);
        let sleep_spot = self
            .world
            .location(&self.location)
            .is_some_and(|def| def.sleep_spot);
        GameView {
            seed: self.seed,
            date_text: self.clock.date_label(),
            time_text: self.clock.time_label(),
            season_label: self.clock.season().label().to_string(),
            daylight_label: if self.solar.is_day(&self.clock) {
                "낮".to_string()
            } else {
                "밤".to_string()
            },
            sunrise_text: format!("일출 {}", minute_label(sunrise)),
            sunset_text: format!("일몰 {}", minute_label(sunset)),
            sleep_options: if can_act && sleep_spot {
                sleep_options()
            } else {
                Vec::new()
            },
            turn: self.turn,
            status: self.status,
            status_label: self.status.description().to_string(),
            weather: WeatherView {
                kind: self.weather.kind,
                label: self.weather.kind.label().to_string(),
                temperature_c: self.ambient_temperature_c(),
            },
            zone,
            zones,
            location,
            player: PlayerView {
                money_krw: self.player.money_krw,
                vitals: VITAL_KINDS
                    .iter()
                    .map(|&kind| {
                        let value = self.player.vitals.get(kind);
                        let (condition, level) = kind.condition(value);
                        VitalView {
                            kind,
                            label: kind.label().to_string(),
                            value,
                            condition: condition.to_string(),
                            level,
                        }
                    })
                    .collect(),
                muscle: self.player.muscle,
                skills: self.player.skills.clone(),
                traits: self.player.traits.clone(),
            },
            exits,
            actions,
            carry_count: carried_count,
            carry_limit,
            equipped,
            carried,
            storage,
            latest_events: self.latest_events.iter().map(LogEntry::to_view).collect(),
            latest_changes: self.latest_changes.clone(),
            log: self.log[log_start..]
                .iter()
                .map(LogEntry::to_view)
                .collect(),
        }
    }

    /// 슬롯 한 칸의 표시 상태.
    fn slot_view(&self, slot: ItemSlot, can_act: bool) -> SlotView {
        let Some(instance) = self.player.inventory.equipped(slot) else {
            return SlotView {
                slot,
                slot_label: slot.label().to_string(),
                name: slot.empty_label(),
                uid: None,
                warmth: 0,
                durability: None,
                max_durability: None,
                can_unequip: false,
            };
        };
        let def = self.items.get(&instance.item_id);
        SlotView {
            slot,
            slot_label: slot.label().to_string(),
            name: def.map_or_else(
                || instance.item_id.clone(),
                |definition| definition.name.clone(),
            ),
            uid: Some(instance.uid),
            warmth: def.map_or(0, |definition| definition.warmth),
            durability: def
                .filter(|definition| definition.has_durability())
                .map(|_| instance.durability),
            max_durability: def
                .filter(|definition| definition.has_durability())
                .map(|definition| definition.max_durability),
            can_unequip: can_act
                && slot != ItemSlot::Underwear
                && self.carry_fits_after(slot, None),
        }
    }

    /// 현재 상태.
    #[must_use]
    pub fn status(&self) -> GameStatus {
        self.status
    }

    /// 현재 시각.
    #[must_use]
    pub fn clock(&self) -> GameDateTime {
        self.clock
    }

    /// 보건소에서 퇴원한다. 턴을 소모하지 않는다.
    pub fn discharge(&mut self) -> GameView {
        if self.status == GameStatus::Hospitalized {
            let before = self.capture_snapshot();
            self.latest_events.clear();
            self.status = GameStatus::Alive;
            self.push_log(
                LogKind::Danger,
                "보건소에서 퇴원했다. 몸이 아직 무겁다.".to_string(),
            );
            self.latest_changes = self.build_changes(&before, 0);
        }
        self.view()
    }

    /// 장소 이동. 1턴을 소모한다.
    pub fn travel(&mut self, target_location_id: &str) -> Result<GameView, SessionError> {
        self.ensure_can_act()?;

        if self.world.location(target_location_id).is_none() {
            return Err(SessionError::UnknownLocation(
                target_location_id.to_string(),
            ));
        }
        let connection = self
            .world
            .connection(&self.location, target_location_id)
            .ok_or_else(|| SessionError::NoRoute {
                from: self.location.clone(),
                to: target_location_id.to_string(),
            })?
            .clone();

        let minutes = action::modified_minutes(
            connection.base_minutes,
            connection.outdoor,
            self.weather.kind,
            &self.player.vitals,
        );
        let origin_name = self.location_name(&self.location);
        let destination_name = self.location_name(target_location_id);

        let before = self.capture_snapshot();
        self.latest_events.clear();
        self.turn += 1;
        self.walking_outdoors = connection.outdoor;
        self.traveling = true;
        self.advance_minutes(minutes);
        self.traveling = false;
        self.walking_outdoors = false;
        self.location = target_location_id.to_string();
        self.push_log(
            LogKind::Travel,
            format!("{origin_name}에서 {destination_name}까지 {minutes}분 걸어 이동했다."),
        );
        self.supply_hall_underwear();
        self.check_emergency();
        self.latest_changes = self.build_changes(&before, minutes);
        Ok(self.view())
    }

    /// 들고 있는 물건을 해당 슬롯에 착용한다. 1분이 걸린다.
    pub fn equip(&mut self, uid: u64) -> Result<GameView, SessionError> {
        self.ensure_can_act()?;

        let Some(instance) = self.player.inventory.carried_instance(uid).cloned() else {
            return Err(SessionError::UnknownItem(uid));
        };
        let Some(def) = self.items.get(&instance.item_id).cloned() else {
            return Err(SessionError::UnknownItem(uid));
        };
        let Some(slot) = def.slot else {
            return Err(SessionError::ItemHasNoSlot(def.name));
        };
        if !self.carry_fits_after(slot, Some(&def)) {
            return Err(SessionError::CarryFull {
                limit: self.carry_limit_after(slot, Some(&def)),
            });
        }
        let previous_name = self
            .player
            .inventory
            .equipped(slot)
            .and_then(|previous| self.items.get(&previous.item_id))
            .map(|previous| previous.name.clone());

        let before = self.capture_snapshot();
        self.latest_events.clear();
        self.turn += 1;
        self.advance_minutes(EQUIP_MINUTES);
        // 입는 1분 사이에 속옷이 해져 바로 이 여벌로 자동으로 갈아입었으면
        // 이미 가방에 없다. 다시 입히면 물건이 복제되므로 그대로 둔다.
        if self.player.inventory.remove_carried(uid).is_some() {
            if let Some(previous) = self.player.inventory.place_equipped(slot, instance) {
                self.player.inventory.add_carried_instance(previous);
            }
            let text = match previous_name {
                Some(previous) => format!(
                    "{}{} 벗고 {}{} {}.",
                    previous,
                    object_particle(&previous),
                    def.name,
                    object_particle(&def.name),
                    equip_verb(slot)
                ),
                None => format!(
                    "{}{} {}.",
                    def.name,
                    object_particle(&def.name),
                    equip_verb(slot)
                ),
            };
            self.push_log(LogKind::Action, text);
        }
        self.check_emergency();
        self.latest_changes = self.build_changes(&before, EQUIP_MINUTES);
        Ok(self.view())
    }

    /// 슬롯에 착용한 물건을 가방으로 넣는다. 1분이 걸린다.
    pub fn unequip(&mut self, slot_key: &str) -> Result<GameView, SessionError> {
        self.ensure_can_act()?;

        let slot = ItemSlot::parse(slot_key)
            .ok_or_else(|| SessionError::UnknownSlot(slot_key.to_string()))?;
        if slot == ItemSlot::Underwear {
            return Err(SessionError::UnderwearCannotBeRemoved);
        }
        let Some(instance) = self.player.inventory.equipped(slot).cloned() else {
            return Err(SessionError::EmptySlot(slot.label().to_string()));
        };
        if !self.carry_fits_after(slot, None) {
            return Err(SessionError::CarryFull {
                limit: self.carry_limit_after(slot, None),
            });
        }
        let name = self
            .items
            .get(&instance.item_id)
            .map_or_else(|| instance.item_id.clone(), |def| def.name.clone());

        let before = self.capture_snapshot();
        self.latest_events.clear();
        self.turn += 1;
        self.advance_minutes(EQUIP_MINUTES);
        self.player.inventory.take_equipped(slot);
        self.player.inventory.add_carried_instance(instance);
        self.push_log(
            LogKind::Action,
            format!("{}{} 벗어 가방에 넣었다.", name, object_particle(&name)),
        );
        self.check_emergency();
        self.latest_changes = self.build_changes(&before, EQUIP_MINUTES);
        Ok(self.view())
    }

    /// 들고 있는 물건을 집 보관함에 넣는다. 1분이 걸린다.
    pub fn store_item(&mut self, uid: u64) -> Result<GameView, SessionError> {
        self.ensure_can_act()?;
        let (storage_name, storage_capacity) = self.storage_info()?;
        if !self.at_storage_location() {
            return Err(SessionError::NotAtStorage);
        }
        let count = u32::try_from(self.storage_items.len()).unwrap_or(u32::MAX);
        if count >= storage_capacity {
            return Err(SessionError::StorageFull {
                limit: storage_capacity,
            });
        }
        let Some(instance) = self.player.inventory.carried_instance(uid).cloned() else {
            if self.is_worn_uid(uid) {
                return Err(SessionError::CannotStoreWorn);
            }
            return Err(SessionError::UnknownItem(uid));
        };
        let name = self.item_name(&instance.item_id);

        let before = self.capture_snapshot();
        self.latest_events.clear();
        self.turn += 1;
        // 일출에 걸치는 틱이 보관 상태를 기준으로 도난을 정하도록 옮기기부터 한다.
        self.player.inventory.remove_carried(uid);
        self.storage_items.push(instance);
        self.advance_minutes(STORAGE_MINUTES);
        self.push_log(
            LogKind::Action,
            format!(
                "{}{} {storage_name}에 넣었다.",
                name,
                object_particle(&name)
            ),
        );
        self.check_emergency();
        self.latest_changes = self.build_changes(&before, STORAGE_MINUTES);
        Ok(self.view())
    }

    /// 집 보관함에서 물건을 꺼내 가방에 넣는다. 1분이 걸린다.
    pub fn take_item(&mut self, uid: u64) -> Result<GameView, SessionError> {
        self.ensure_can_act()?;
        let (storage_name, _) = self.storage_info()?;
        if !self.at_storage_location() {
            return Err(SessionError::NotAtStorage);
        }
        let Some(index) = self
            .storage_items
            .iter()
            .position(|instance| instance.uid == uid)
        else {
            return Err(SessionError::UnknownStoredItem(uid));
        };
        let carried = u32::try_from(self.player.inventory.carried_len()).unwrap_or(u32::MAX);
        let limit = self.player.inventory.carry_limit(&self.items);
        if carried >= limit {
            return Err(SessionError::CarryFull { limit });
        }
        let name = self.item_name(&self.storage_items[index].item_id);

        let before = self.capture_snapshot();
        self.latest_events.clear();
        self.turn += 1;
        let instance = self.storage_items.remove(index);
        self.player.inventory.add_carried_instance(instance);
        self.advance_minutes(STORAGE_MINUTES);
        self.push_log(
            LogKind::Action,
            format!(
                "{storage_name}에서 {}{} 꺼냈다.",
                name,
                object_particle(&name)
            ),
        );
        self.check_emergency();
        self.latest_changes = self.build_changes(&before, STORAGE_MINUTES);
        Ok(self.view())
    }

    /// 들고 있는 현금을 보관함에 넣는다. 1분이 걸린다.
    pub fn stash_cash(&mut self, amount: i64) -> Result<GameView, SessionError> {
        self.ensure_can_act()?;
        let (storage_name, _) = self.storage_info()?;
        if !self.at_storage_location() {
            return Err(SessionError::NotAtStorage);
        }
        if amount < 1 {
            return Err(SessionError::InvalidCashAmount { amount });
        }
        if amount > self.player.money_krw {
            return Err(SessionError::NotEnoughCash {
                available: self.player.money_krw,
            });
        }

        let before = self.capture_snapshot();
        self.latest_events.clear();
        self.turn += 1;
        self.player.money_krw -= amount;
        self.stored_cash_krw += amount;
        self.advance_minutes(STORAGE_MINUTES);
        self.push_log(
            LogKind::Action,
            format!("{storage_name}에 {}원을 넣었다.", format_krw(amount)),
        );
        self.check_emergency();
        self.latest_changes = self.build_changes(&before, STORAGE_MINUTES);
        Ok(self.view())
    }

    /// 보관함에 둔 돈을 찾아 가방에 넣는다. 1분이 걸린다.
    pub fn withdraw_cash(&mut self, amount: i64) -> Result<GameView, SessionError> {
        self.ensure_can_act()?;
        let (storage_name, _) = self.storage_info()?;
        if !self.at_storage_location() {
            return Err(SessionError::NotAtStorage);
        }
        if amount < 1 {
            return Err(SessionError::InvalidCashAmount { amount });
        }
        if amount > self.stored_cash_krw {
            return Err(SessionError::NotEnoughStoredCash {
                available: self.stored_cash_krw,
            });
        }

        let before = self.capture_snapshot();
        self.latest_events.clear();
        self.turn += 1;
        self.player.money_krw += amount;
        self.stored_cash_krw -= amount;
        self.advance_minutes(STORAGE_MINUTES);
        self.push_log(
            LogKind::Action,
            format!("{storage_name}에서 {}원을 꺼냈다.", format_krw(amount)),
        );
        self.check_emergency();
        self.latest_changes = self.build_changes(&before, STORAGE_MINUTES);
        Ok(self.view())
    }

    /// 보관함 이름과 수용량. 보관함이 없으면 보관 장소 오류를 돌려준다.
    fn storage_info(&self) -> Result<(String, u32), SessionError> {
        self.world
            .storage_location()
            .and_then(|def| {
                def.storage
                    .as_ref()
                    .map(|storage| (storage.name.clone(), storage.capacity))
            })
            .ok_or(SessionError::NotAtStorage)
    }

    /// 착용한 물건의 uid인지.
    fn is_worn_uid(&self, uid: u64) -> bool {
        ITEM_SLOTS
            .into_iter()
            .any(|slot| self.player.inventory.equipped_uid(slot) == Some(uid))
    }

    /// 행동 실행. 1턴을 소모한다.
    pub fn perform_action(&mut self, action_id: &str) -> Result<GameView, SessionError> {
        self.ensure_can_act()?;

        let definition = self
            .actions
            .iter()
            .find(|definition| definition.id == action_id)
            .cloned()
            .ok_or_else(|| SessionError::UnknownAction(action_id.to_string()))?;
        if definition.location_id != self.location {
            return Err(SessionError::ActionUnavailable {
                action: definition.name,
                location: self.location_name(&self.location),
            });
        }
        if !definition.is_open_at(self.clock.hour) {
            let reason = definition
                .closed_reason(self.clock.hour)
                .unwrap_or_default();
            return Err(SessionError::ActionClosed {
                action: definition.name,
                reason,
            });
        }
        if let Some(reason) = self.cooldown_reason(&definition) {
            return Err(SessionError::ActionCooldown {
                action: definition.name,
                reason,
            });
        }
        if let Some(requirement) = &definition.requires_item {
            let available = self.carried_count(&requirement.id);
            if available < requirement.count {
                return Err(SessionError::MissingRequiredItem {
                    action: definition.name,
                    item: self.item_name(&requirement.id),
                    required: requirement.count,
                    available,
                });
            }
        }
        if let Some(missing) = self.missing_ingredients_text(&definition) {
            return Err(SessionError::MissingIngredients {
                action: definition.name,
                missing,
            });
        }
        if definition.cost_krw > 0 && !self.success_grants_fit(&definition) {
            return Err(SessionError::NoRoomInBag {
                action: definition.name,
            });
        }
        if self.player.money_krw < definition.cost_krw {
            return Err(SessionError::InsufficientFunds {
                action: definition.name,
                required: definition.cost_krw,
                available: self.player.money_krw,
            });
        }

        let minutes = action::modified_minutes(
            definition.base_minutes,
            definition.outdoor,
            self.weather.kind,
            &self.player.vitals,
        );
        let chance =
            action::success_chance_adjusted(&definition, &self.player, self.condition_adjustment());
        let dice = self.rng.roll_percent(chance);
        let outcome = if dice.success {
            &definition.success
        } else {
            &definition.failure
        };
        let caught = if dice.success {
            self.roll_catch(&definition)
        } else {
            None
        };
        let mut text = format!(
            "{} — 성공 확률 {}%, 판정 {} ({}). {}",
            definition.name,
            dice.chance,
            dice.roll,
            if dice.success { "성공" } else { "실패" },
            outcome.message
        );
        if definition.base_success_chance > 0
            && definition.base_success_chance < 100
            && let Some(flavor) =
                condition_flavor(self.rhythm_hundredths, self.player.vitals.fatigue)
        {
            text.push(' ');
            text.push_str(flavor);
        }

        let before = self.capture_snapshot();
        self.latest_events.clear();
        self.turn += 1;
        self.player.money_krw -= definition.cost_krw;
        // 재료는 성공·실패 모두 쓴다. 판정이 끝난 뒤에 가장 낮은 uid부터 뺀다.
        self.consume_ingredients(&definition);
        let mut notes = self.apply_outcome(outcome);
        if let Some(caught) = caught {
            let name = self.item_name(&caught);
            let (taken, _) = self.add_carried_up_to(&caught, 1);
            if taken > 0 {
                notes.push(format!("{name} 한 마리를 낚았다."));
            } else {
                notes.push(format!(
                    "{name} 한 마리를 낚았지만 가방이 가득 차 두고 왔다."
                ));
            }
        }
        self.advance_minutes(minutes);
        if definition.cooldown_days > 0 {
            self.action_cooldowns
                .insert(definition.id.clone(), self.clock.days_since_epoch());
        }
        self.push_log(LogKind::Action, text);
        for note in notes {
            self.push_log(LogKind::Action, note);
        }
        self.check_emergency();
        self.latest_changes = self.build_changes(&before, minutes);
        Ok(self.view())
    }

    /// 잠자기. 잘 수 있는 장소에서만 가능하며 1턴과 정확히 선택한 시간을 쓴다.
    ///
    /// 잠드는 데 걸리는 시간도 예산에 들어간다. 소요 시간 보정은 받지 않는다.
    /// 체력이 0이 되면 그 분까지만 자고 기존 이송 규칙을 그대로 따른다.
    pub fn perform_sleep(&mut self, minutes: u32) -> Result<GameView, SessionError> {
        self.ensure_can_act()?;
        let sleep_spot = self
            .world
            .location(&self.location)
            .is_some_and(|def| def.sleep_spot);
        if !sleep_spot {
            return Err(SessionError::CannotSleepHere);
        }
        if !is_valid_sleep_minutes(minutes) {
            return Err(SessionError::InvalidSleepMinutes { minutes });
        }
        let band = rhythm_band(self.rhythm_hundredths);
        let mut latency = SLEEP_BASE_LATENCY + band.extra_latency;
        if self.solar.is_day(&self.clock) {
            latency += SLEEP_DAY_LATENCY;
        }
        if self.player.vitals.fatigue < SLEEP_RESTED_FATIGUE {
            latency += SLEEP_RESTED_LATENCY;
        }
        if self.player.vitals.stress >= STRESS_DANGER_THRESHOLD {
            latency += self.balance.condition.stress_sleep_latency_minutes;
        }
        let awake_budget = latency.min(minutes);
        let rhythm_before = self.rhythm_hundredths;
        let fatigue_before = self.player.vitals.fatigue;

        let before = self.capture_snapshot();
        self.latest_events.clear();
        self.turn += 1;
        let mut elapsed = 0;
        for minute in 0..minutes {
            let asleep = minute >= awake_budget;
            let recovery = if asleep { band.recovery } else { 0 };
            self.tick_minute(asleep, recovery);
            elapsed += 1;
            if self.player.vitals.health == 0 {
                break;
            }
        }
        let awake_used = awake_budget.min(elapsed);
        let slept = elapsed - awake_used;
        let mut text = if slept == 0 {
            format!("잠을 청했지만 {elapsed}분 내내 뒤척이기만 했다.")
        } else {
            format!("잠을 청했다. {awake_used}분 만에 잠들어 {slept}분 잤다.")
        };
        if fatigue_before >= FATIGUE_HEAVY_THRESHOLD && slept > 0 {
            text.push_str(" 눕자마자 정신이 끊겼다.");
        } else if rhythm_before < RHYTHM_LOW_END {
            text.push_str(" 몸이 무겁다.");
        }
        self.push_log(LogKind::Action, text);
        self.check_emergency();
        self.latest_changes = self.build_changes(&before, elapsed);
        Ok(self.view())
    }

    /// 생체리듬·피로·몸 상태에 따른 판정 보정 합계. 목록과 판정이 함께 쓴다.
    /// 감소 폭은 `balance.json`의 최대치를 넘지 않는다.
    fn condition_adjustment(&self) -> i32 {
        let total = self.body_condition_penalty()
            + rhythm_band(self.rhythm_hundredths).check_points
            + fatigue_penalty(self.player.vitals.fatigue);
        total.max(-self.balance.condition.max_penalty)
    }

    /// 스트레스·고통·체온 구간에 따른 성공 확률 감소(<0).
    fn body_condition_penalty(&self) -> i32 {
        let vitals = &self.player.vitals;
        let balance = &self.balance.condition;
        let mut penalty = 0;
        if vitals.stress >= STRESS_DANGER_THRESHOLD {
            penalty -= balance.stress_heavy_penalty;
        } else if vitals.stress >= STRESS_CAUTION_THRESHOLD {
            penalty -= balance.stress_penalty;
        }
        if vitals.pain >= PAIN_DANGER_THRESHOLD {
            penalty -= balance.pain_heavy_penalty;
        } else if vitals.pain >= PAIN_CAUTION_THRESHOLD {
            penalty -= balance.pain_penalty;
        }
        if vitals.temperature < TEMPERATURE_DANGER_LOW
            || vitals.temperature > TEMPERATURE_DANGER_HIGH
        {
            penalty -= balance.temperature_heavy_penalty;
        } else if vitals.temperature < TEMPERATURE_CAUTION_LOW
            || vitals.temperature > TEMPERATURE_CAUTION_HIGH
        {
            penalty -= balance.temperature_penalty;
        }
        penalty
    }

    /// 쿨다운 중인 행동이면 코어가 만든 안내 문구를 돌려준다.
    fn cooldown_reason(&self, definition: &ActionDef) -> Option<String> {
        let days = definition.cooldown_days;
        if days == 0 {
            return None;
        }
        let completed_day = *self.action_cooldowns.get(&definition.id)?;
        let elapsed = (self.clock.days_since_epoch() - completed_day).max(0);
        let cooldown = i64::from(days);
        if elapsed >= cooldown {
            return None;
        }
        let remaining = cooldown - elapsed;
        let reason = if elapsed == 0 {
            "오늘 일은 끝났다".to_string()
        } else if remaining == 1 {
            "내일 다시 일이 있다".to_string()
        } else if remaining == 2 {
            "모레 다시 일이 있다".to_string()
        } else {
            format!("{remaining}일 뒤에 다시 일이 있다")
        };
        Some(reason)
    }

    /// 행동이 요구하는 물건을 충분히 들고 있는지. 요구가 없으면 늘 참이다.
    fn has_required_items(&self, definition: &ActionDef) -> bool {
        match &definition.requires_item {
            Some(requirement) => self.carried_count(&requirement.id) >= requirement.count,
            None => true,
        }
    }

    /// 핵심(`key`) 재료가 모두 모였는지. 핵심 재료가 모자라면 목록에서 뺀다.
    fn has_key_ingredients(&self, definition: &ActionDef) -> bool {
        definition
            .ingredients
            .iter()
            .filter(|row| row.key)
            .all(|row| self.ingredient_available(&row.id) >= row.count)
    }

    /// 재료 안내 문구. 재료가 없으면 `None`.
    fn ingredients_text(&self, definition: &ActionDef) -> Option<String> {
        if definition.ingredients.is_empty() {
            return None;
        }
        let parts: Vec<String> = definition
            .ingredients
            .iter()
            .map(|row| format!("{} {}", self.item_name(&row.id), row.count))
            .collect();
        Some(format!("재료: {}", parts.join(", ")))
    }

    /// 모자란 재료 목록을 `두부 1개, 무 1개` 형태로 묶는다. 모자람이 없으면 `None`.
    fn missing_ingredients_text(&self, definition: &ActionDef) -> Option<String> {
        if definition.ingredients.is_empty() {
            return None;
        }
        let parts: Vec<String> = definition
            .ingredients
            .iter()
            .filter_map(|row| {
                let available = self.ingredient_available(&row.id);
                if available >= row.count {
                    return None;
                }
                let short = row.count - available;
                Some(format!("{} {short}개", self.item_name(&row.id)))
            })
            .collect();
        if parts.is_empty() {
            None
        } else {
            Some(parts.join(", "))
        }
    }

    /// 목록에 잠금 사유를 붙인다. 쿨다운이 먼저고, 다음이 재료 부족, 다음이 가방 자리다.
    fn blocked_reason(&self, definition: &ActionDef) -> Option<String> {
        if let Some(reason) = self.cooldown_reason(definition) {
            return Some(reason);
        }
        if let Some(missing) = self.missing_ingredients_text(definition) {
            return Some(format!("재료가 모자란다: {missing}"));
        }
        if definition.cost_krw > 0 && !self.success_grants_fit(definition) {
            return Some(BLOCKED_BAG_FULL.to_string());
        }
        None
    }

    /// 유료 행동의 성공 보상이 가방에 다 들어가는지.
    fn success_grants_fit(&self, definition: &ActionDef) -> bool {
        let needed: u32 = definition
            .success
            .grant_items
            .iter()
            .map(|grant| grant.count)
            .sum();
        let carried = u32::try_from(self.player.inventory.carried_len()).unwrap_or(u32::MAX);
        let limit = self.player.inventory.carry_limit(&self.items);
        carried.saturating_add(needed) <= limit
    }

    /// 재료로 쓸 수 있는 개수. 가방에 든 것에 보관함(보관 장소에 있을 때만)을 더한다.
    fn ingredient_available(&self, item_id: &str) -> u32 {
        let mut count = self.carried_count(item_id);
        if self.at_storage_location() {
            count = count.saturating_add(self.stored_count(item_id));
        }
        count
    }

    /// 보관함에 든 특정 아이템의 개수.
    fn stored_count(&self, item_id: &str) -> u32 {
        u32::try_from(
            self.storage_items
                .iter()
                .filter(|instance| instance.item_id == item_id)
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    /// 재료를 가방과 보관함에서 가장 낮은 uid부터 뺀다. 성공·실패 모두 부른다.
    /// 보관함은 보관 장소에 있을 때만 쓴다(`ingredient_available`과 같은 기준).
    fn consume_ingredients(&mut self, definition: &ActionDef) {
        let use_storage = self.at_storage_location();
        for row in &definition.ingredients {
            if row.count == 0 {
                continue;
            }
            let mut uids: Vec<u64> = self
                .player
                .inventory
                .carried()
                .iter()
                .filter(|instance| instance.item_id == row.id)
                .map(|instance| instance.uid)
                .chain(
                    self.storage_items
                        .iter()
                        .filter(|instance| use_storage && instance.item_id == row.id)
                        .map(|instance| instance.uid),
                )
                .collect();
            uids.sort_unstable();
            for uid in uids.into_iter().take(row.count as usize) {
                if self.player.inventory.remove_carried(uid).is_none() {
                    self.storage_items.retain(|instance| instance.uid != uid);
                }
            }
        }
    }

    /// 보관함이 있는 장소에 서 있는지.
    fn at_storage_location(&self) -> bool {
        self.world
            .storage_location()
            .is_some_and(|def| def.id == self.location)
    }

    /// 보관함에 한 칸이라도 남았는지. 보관함이 없으면 거짓이다.
    fn storage_has_room(&self) -> bool {
        let Some(location) = self.world.storage_location() else {
            return false;
        };
        let Some(storage) = &location.storage else {
            return false;
        };
        let count = u32::try_from(self.storage_items.len()).unwrap_or(u32::MAX);
        count < storage.capacity
    }

    /// 보관함 표시. 보관 장소가 아니면 `None`.
    fn storage_view(&self, can_act: bool) -> Option<StorageView> {
        let location = self.world.storage_location()?;
        if location.id != self.location {
            return None;
        }
        let storage = location.storage.as_ref()?;
        let carried = u32::try_from(self.player.inventory.carried_len()).unwrap_or(u32::MAX);
        let limit = self.player.inventory.carry_limit(&self.items);
        let can_take = can_act && carried < limit;
        let items = group_instances(&self.storage_items)
            .into_iter()
            .map(|(instance, count)| {
                let def = self.items.get(&instance.item_id);
                StoredItemView {
                    uid: instance.uid,
                    count,
                    item_id: instance.item_id.clone(),
                    name: def.map_or_else(
                        || instance.item_id.clone(),
                        |definition| definition.name.clone(),
                    ),
                    durability: def
                        .filter(|definition| definition.has_durability())
                        .map(|_| instance.durability),
                    max_durability: def
                        .filter(|definition| definition.has_durability())
                        .map(|definition| definition.max_durability),
                    can_take,
                }
            })
            .collect();
        Some(StorageView {
            name: storage.name.clone(),
            capacity: storage.capacity,
            count: u32::try_from(self.storage_items.len()).unwrap_or(u32::MAX),
            cash_krw: self.stored_cash_krw,
            items,
        })
    }

    /// 들고 있는 특정 아이템의 개수. 착용한 물건은 세지 않는다.
    fn carried_count(&self, item_id: &str) -> u32 {
        u32::try_from(
            self.player
                .inventory
                .carried()
                .iter()
                .filter(|instance| instance.item_id == item_id)
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    fn item_name(&self, item_id: &str) -> String {
        self.items
            .get(item_id)
            .map_or_else(|| item_id.to_string(), |def| def.name.clone())
    }

    /// 성공한 행동의 어획표를 굴려 잡힌 물고기 id를 돌려준다.
    fn roll_catch(&mut self, definition: &ActionDef) -> Option<String> {
        if definition.catch_table.is_empty() {
            return None;
        }
        let weights = definition.catch_weights(&self.player);
        let index = if weights.iter().all(|weight| *weight == 0) {
            0
        } else {
            self.rng.pick_weighted(&weights)
        };
        definition.catch_table.get(index).map(|row| row.id.clone())
    }

    /// 슬롯을 바꾼 뒤의 소지 한도. 가방 슬롯이면 새 가방(또는 가방 없음) 기준으로 다시 센다.
    fn carry_limit_after(&self, slot: ItemSlot, incoming: Option<&ItemDef>) -> u32 {
        if slot != ItemSlot::Bag {
            return self.player.inventory.carry_limit(&self.items);
        }
        self.items
            .carry_limit()
            .saturating_add(incoming.map_or(0, |def| def.capacity))
    }

    /// 슬롯에 `incoming`을 입거나(`Some`) 벗었을 때(`None`) 들고 있는 개수가 한도 안에 드는지.
    /// 가방이 아닌 물건을 입는 일은 들고 있는 개수를 늘리지 않으므로 늘 허용한다.
    fn carry_fits_after(&self, slot: ItemSlot, incoming: Option<&ItemDef>) -> bool {
        let inventory = &self.player.inventory;
        let carried = u32::try_from(inventory.carried_len()).unwrap_or(u32::MAX);
        let occupied = u32::from(inventory.equipped(slot).is_some());
        let count = match incoming {
            Some(_) if slot != ItemSlot::Bag => return true,
            Some(_) => carried.saturating_sub(1) + occupied,
            None => carried.saturating_add(1),
        };
        count <= self.carry_limit_after(slot, incoming)
    }

    fn capture_snapshot(&self) -> TurnSnapshot {
        TurnSnapshot {
            status: self.status,
            location: self.location.clone(),
            weather_kind: self.weather.kind,
            player: self.player.clone(),
        }
    }

    fn build_changes(&self, before: &TurnSnapshot, elapsed_minutes: u32) -> Vec<ChangeView> {
        let mut changes = Vec::new();
        if elapsed_minutes > 0 {
            changes.push(ChangeView {
                label: "시간".to_string(),
                value: format!("+{elapsed_minutes}분"),
                tone: ChangeTone::Neutral,
            });
        }
        if before.location != self.location {
            changes.push(ChangeView {
                label: "장소".to_string(),
                value: format!(
                    "{} → {}",
                    self.location_name(&before.location),
                    self.location_name(&self.location)
                ),
                tone: ChangeTone::Neutral,
            });
        }
        if before.weather_kind != self.weather.kind {
            changes.push(ChangeView {
                label: "날씨".to_string(),
                value: format!(
                    "{} → {}",
                    before.weather_kind.label(),
                    self.weather.kind.label()
                ),
                tone: ChangeTone::Neutral,
            });
        }
        if before.status != self.status {
            changes.push(ChangeView {
                label: "상태".to_string(),
                value: format!(
                    "{} → {}",
                    before.status.description(),
                    self.status.description()
                ),
                tone: if self.status == GameStatus::Alive {
                    ChangeTone::Positive
                } else {
                    ChangeTone::Negative
                },
            });
        }

        let money_delta = self.player.money_krw - before.player.money_krw;
        if money_delta != 0 {
            changes.push(ChangeView {
                label: "소지금".to_string(),
                value: format_signed_krw(money_delta),
                tone: if money_delta > 0 {
                    ChangeTone::Positive
                } else {
                    ChangeTone::Negative
                },
            });
        }

        push_stat_delta(
            &mut changes,
            "체력",
            self.player.vitals.health - before.player.vitals.health,
            true,
        );
        push_stat_delta(
            &mut changes,
            "허기",
            self.player.vitals.hunger - before.player.vitals.hunger,
            false,
        );
        let temp_delta = self.player.vitals.temperature - before.player.vitals.temperature;
        if temp_delta != 0 {
            let before_dist = (before.player.vitals.temperature - 50).abs();
            let after_dist = (self.player.vitals.temperature - 50).abs();
            let tone = match after_dist.cmp(&before_dist) {
                std::cmp::Ordering::Less => ChangeTone::Positive,
                std::cmp::Ordering::Greater => ChangeTone::Negative,
                std::cmp::Ordering::Equal => ChangeTone::Neutral,
            };
            changes.push(ChangeView {
                label: "체온".to_string(),
                value: format_signed(temp_delta),
                tone,
            });
        }
        push_stat_delta(
            &mut changes,
            "스트레스",
            self.player.vitals.stress - before.player.vitals.stress,
            false,
        );
        push_stat_delta(
            &mut changes,
            "고통",
            self.player.vitals.pain - before.player.vitals.pain,
            false,
        );
        push_stat_delta(
            &mut changes,
            "피로",
            self.player.vitals.fatigue - before.player.vitals.fatigue,
            false,
        );
        push_stat_delta(
            &mut changes,
            "근육량",
            self.player.muscle - before.player.muscle,
            true,
        );

        for (skill_id, &after_val) in &self.player.skills {
            let before_val = before.player.skill(skill_id);
            let delta = after_val - before_val;
            if delta != 0 {
                changes.push(ChangeView {
                    label: skill_label(skill_id).to_string(),
                    value: format_signed(delta),
                    tone: if delta > 0 {
                        ChangeTone::Positive
                    } else {
                        ChangeTone::Negative
                    },
                });
            }
        }

        changes
    }

    pub(crate) fn location_name(&self, location_id: &str) -> String {
        self.world
            .location(location_id)
            .map_or_else(|| location_id.to_string(), |def| def.name.clone())
    }

    fn ensure_can_act(&self) -> Result<(), SessionError> {
        match self.status {
            GameStatus::Alive => Ok(()),
            GameStatus::Hospitalized => Err(SessionError::Hospitalized),
            GameStatus::Deceased => Err(SessionError::Deceased),
        }
    }

    fn apply_outcome(&mut self, outcome: &ActionOutcome) -> Vec<String> {
        let vitals = &mut self.player.vitals;
        vitals.health += outcome.health;
        vitals.hunger += outcome.hunger;
        vitals.temperature += outcome.temperature;
        vitals.stress += outcome.stress;
        vitals.pain += outcome.pain;
        vitals.clamp();

        self.player.money_krw = (self.player.money_krw + outcome.money_krw).max(0);
        let growth = self.balance.growth;
        self.player.gain_muscle_xp(outcome.muscle, &growth);
        if let Some(gain) = &outcome.skill_gain {
            self.player.gain_skill_xp(&gain.id, gain.amount, &growth);
        }

        let mut notes = Vec::new();
        for consume in &outcome.consume_items {
            self.consume_items(&consume.id, consume.count);
        }
        for grant in &outcome.grant_items {
            notes.extend(self.grant_items(&grant.id, grant.count));
        }
        if outcome.restore_worn_underwear && self.restore_worn_underwear() {
            notes.push("속옷도 함께 빨아 말렸다.".to_string());
        }
        notes
    }

    /// 아이템을 개수만큼 소비한다. uid가 낮은 것부터 빠진다.
    fn consume_items(&mut self, item_id: &str, count: u32) {
        let mut uids: Vec<u64> = self
            .player
            .inventory
            .carried()
            .iter()
            .filter(|instance| instance.item_id == item_id)
            .map(|instance| instance.uid)
            .collect();
        uids.sort_unstable();
        for uid in uids.into_iter().take(count as usize) {
            self.player.inventory.remove_carried(uid);
        }
    }

    /// 아이템을 가방 한도 안에서 가능한 만큼 넣는다. `(챙긴 수, 두고 온 수)`를 돌려준다.
    fn add_carried_up_to(&mut self, item_id: &str, count: u32) -> (u32, u32) {
        let Some(def) = self.items.get(item_id).cloned() else {
            return (0, 0);
        };
        let durability = def.initial_durability();
        let mut taken = 0;
        let mut left = 0;
        for _ in 0..count {
            let limit = self.player.inventory.carry_limit(&self.items);
            let carried = u32::try_from(self.player.inventory.carried_len()).unwrap_or(u32::MAX);
            if carried >= limit {
                left += 1;
            } else {
                self.player.inventory.add_carried(item_id, durability);
                taken += 1;
            }
        }
        (taken, left)
    }

    /// 아이템을 개수만큼 얻는다. 가방이 가득 차면 남은 것은 두고 온다.
    fn grant_items(&mut self, item_id: &str, count: u32) -> Vec<String> {
        let Some(name) = self.items.get(item_id).map(|def| def.name.clone()) else {
            return Vec::new();
        };
        let (taken, left) = self.add_carried_up_to(item_id, count);

        let mut notes = Vec::new();
        if taken > 0 {
            notes.push(format!("{name} {taken}개를 챙겼다."));
        }
        if left > 0 {
            notes.push(format!("가방이 가득 차 {name} {left}개는 두고 왔다."));
        }
        notes
    }

    /// 착용 중인 속옷을 최대 내구도로 되돌린다. 입고 있지 않으면 아무 일도 없다.
    fn restore_worn_underwear(&mut self) -> bool {
        let Some(item_id) = self
            .player
            .inventory
            .equipped(ItemSlot::Underwear)
            .map(|instance| instance.item_id.clone())
        else {
            return false;
        };
        let Some(max_durability) = self.items.get(&item_id).map(|def| def.max_durability) else {
            return false;
        };
        let Some(instance) = self.player.inventory.equipped_mut(ItemSlot::Underwear) else {
            return false;
        };
        instance.durability = max_durability;
        true
    }

    /// 가방에서 가장 낮은 uid의 속옷을 꺼내 바로 입힌다. 입힐 속옷이 없으면 아무 일도 하지 않는다.
    ///
    /// 시간·턴·난수를 쓰지 않으며, 새로 입은 속옷의 내구도 주기를 처음부터 센다.
    fn wear_carried_underwear(&mut self) -> bool {
        let target = self
            .player
            .inventory
            .carried()
            .iter()
            .filter(|instance| {
                self.items.get(&instance.item_id).and_then(|def| def.slot)
                    == Some(ItemSlot::Underwear)
            })
            .min_by_key(|instance| instance.uid)
            .map(|instance| instance.uid);
        let Some(uid) = target else {
            return false;
        };
        let Some(instance) = self.player.inventory.remove_carried(uid) else {
            return false;
        };
        self.player
            .inventory
            .place_equipped(ItemSlot::Underwear, instance);
        self.underwear_uid = Some(uid);
        self.underwear_tick = UNDERWEAR_WEAR_MINUTES;
        true
    }

    /// 마을회관에 도착했는데 속옷 칸이 비어 있으면 기본 속옷을 바로 입힌다.
    fn supply_hall_underwear(&mut self) {
        if self.location != HALL_SUPPLY_LOCATION || self.items.get(HALL_SUPPLY_ITEM).is_none() {
            return;
        }
        if self
            .player
            .inventory
            .equipped(ItemSlot::Underwear)
            .is_some()
        {
            return;
        }

        // 가방에 있던 속옷이 있으면 새로 주지 않고 그걸 입힌다.
        if self.wear_carried_underwear() {
            self.push_log(
                LogKind::System,
                "가방에 있던 속옷으로 갈아입었다.".to_string(),
            );
            return;
        }

        let durability = self
            .items
            .get(HALL_SUPPLY_ITEM)
            .map_or(0, |def| def.initial_durability());
        let uid = self
            .player
            .inventory
            .add_worn(ItemSlot::Underwear, HALL_SUPPLY_ITEM, durability);
        self.underwear_uid = Some(uid);
        self.underwear_tick = UNDERWEAR_WEAR_MINUTES;
        self.push_log(
            LogKind::System,
            "마을회관에서 기본 속옷을 받아 갈아입었다.".to_string(),
        );
    }

    /// 현재 표시 기온(정수 °C).
    fn ambient_temperature_c(&self) -> i16 {
        self.weather
            .ambient_temperature_c(&self.climate, &self.clock)
    }

    /// 지금 장소와 날씨·복장에 따른 체온 쾌적 목표.
    fn comfort_target(&self) -> i32 {
        let comfort = &self.balance.condition.comfort;
        if !self.walking_outdoors && self.world.is_sheltered(&self.location) {
            return comfort.sheltered_target;
        }
        let ambient = i32::from(self.ambient_temperature_c());
        let warmth = self.player.inventory.warmth_sum(&self.items);
        let mut target = comfort.sheltered_target
            + (ambient - comfort.exposed_base_ambient_c) * comfort.exposed_per_degree
            + warmth;
        if matches!(self.weather.kind, WeatherKind::Rain | WeatherKind::Snow)
            && self.player.inventory.equipped(ItemSlot::Coat).is_none()
        {
            target -= comfort.rain_without_coat_penalty;
        }
        target.clamp(0, 100)
    }

    /// 깨어 있는 채로 분을 보낸다. 이동·행동·착용·보관 이동에 쓴다.
    fn advance_minutes(&mut self, minutes: u32) {
        for _ in 0..minutes {
            self.tick_minute(false, 0);
        }
    }

    /// 1분을 보낸다. 구간 [t, t+1)의 낮·밤은 t 기준으로 정한 뒤 시계를
    /// 밀고 날씨·기존 스탯·생리·부재를 순서대로 처리한 뒤 일출이면 도난을 정산한다.
    fn tick_minute(&mut self, asleep: bool, sleep_recovery_rate: u32) {
        let night = self.solar.is_night(&self.clock);
        let traveling = self.traveling;
        self.clock.advance_minutes(1);
        self.tick_weather();
        self.tick_vitals();
        self.tick_physiology(night, asleep, sleep_recovery_rate);
        self.tick_absence(night, traveling);
        self.settle_theft_if_sunrise();
    }

    /// 생체리듬과 피로를 1분치 바꾼다. 낮·밤은 분이 시작되던 때 기준이다.
    ///
    /// 깨어 있을 때의 피로 증가는 분 시작 때의 생체리듬 구간으로 정하고,
    /// 잘 때의 회복 속도는 수면 명령 시작 때 정한 값을 그대로 쓴다.
    fn tick_physiology(&mut self, night: bool, asleep: bool, sleep_recovery_rate: u32) {
        let before = self.rhythm_hundredths;
        let drift = match (asleep, night) {
            (false, true) => -3,
            (true, false) => -4,
            (true, true) => 2,
            (false, false) => 0,
        };
        self.rhythm_hundredths = (before + drift).clamp(0, RHYTHM_MAX);
        let delta = if asleep {
            -(sleep_recovery_rate as i32)
        } else {
            rhythm_band(before).awake_gain as i32
        };
        let total = self.player.vitals.fatigue * FATIGUE_UNITS_PER_POINT
            + self.fatigue_remainder as i32
            + delta;
        let total = total.clamp(0, FATIGUE_UNITS_PER_POINT * 100);
        self.player.vitals.fatigue = total / FATIGUE_UNITS_PER_POINT;
        self.fatigue_remainder = (total % FATIGUE_UNITS_PER_POINT) as u32;
    }

    /// 밤 부재 시간을 1분치 센다. 낮에는 세지 않고 자정은 무시한다.
    ///
    /// 이동 분은 경로·출발지·도착지를 가리지 않고 부재로 치고,
    /// 그 밖에는 집(보관함이 있는 장소)에 있는지 없는지로만 가른다.
    fn tick_absence(&mut self, night: bool, traveling: bool) {
        if !night {
            return;
        }
        let Some(home) = self.world.storage_location() else {
            return;
        };
        let away = traveling || home.id != self.location;
        if away {
            self.night_away_minutes += 1;
        }
    }

    /// 일출 시점에 밤 도둑을 정산한다. 밤새 집을 비운 비율만큼 10%까지 걸린다.
    ///
    /// 물건은 두 개 이상 있을 때 하나, 현금은 5원 이상 있을 때 5분의 1을 잃는다.
    /// 마지막 한 개와 몸에 지닌 것·지갑은 건드리지 않는다. 잃을 게 없거나
    /// 밤새 집에 있었으면 주사위를 굴리지 않는다.
    fn settle_theft_if_sunrise(&mut self) {
        let (sunrise, _) = self.solar.sun_times(&self.clock);
        if self.clock.minute_of_day() != sunrise {
            return;
        }
        let night_length = self.solar.preceding_night_length(&self.clock);
        let absence = self.night_away_minutes;
        self.night_away_minutes = 0;
        let Some(home) = self.world.storage_location() else {
            return;
        };
        let storage_name = home
            .storage
            .as_ref()
            .map_or("집 보관함", |storage| storage.name.as_str())
            .to_string();
        if absence == 0 {
            return;
        }
        let item_eligible = self.storage_items.len() >= 2;
        let cash_loss = self.stored_cash_krw / 5;
        let cash_eligible = self.stored_cash_krw >= 5;
        if !item_eligible && !cash_eligible {
            return;
        }
        if self.rng.roll_below(10 * night_length) >= absence {
            return;
        }
        let take_cash = if item_eligible && cash_eligible {
            self.rng.roll_below(2) == 0
        } else {
            cash_eligible
        };
        if take_cash {
            self.stored_cash_krw -= cash_loss;
            self.push_log(
                LogKind::Danger,
                format!(
                    "아침에 보니 {storage_name}에 둔 돈 {}원이 없어졌다.",
                    format_krw(cash_loss)
                ),
            );
            return;
        }
        let mut uids: Vec<u64> = self.storage_items.iter().map(|row| row.uid).collect();
        uids.sort_unstable();
        let Some(&uid) = uids.get(self.rng.roll_below(uids.len() as u32) as usize) else {
            return;
        };
        let Some(index) = self.storage_items.iter().position(|row| row.uid == uid) else {
            return;
        };
        let stolen = self.storage_items.remove(index);
        let name = self.item_name(&stolen.item_id);
        self.push_log(
            LogKind::Danger,
            format!("아침에 보니 {storage_name}에 둔 {name} 한 개가 없어졌다."),
        );
    }

    fn tick_weather(&mut self) {
        if self.clock.hour == 0 && self.clock.minute == 0 {
            self.weather
                .start_new_day(&mut self.rng, &self.climate, &self.clock);
        }
        self.weather.smooth_temperatures(&self.clock);
        self.minutes_until_weather_change = self.minutes_until_weather_change.saturating_sub(1);
        if self.minutes_until_weather_change > 0 {
            return;
        }
        let previous = self.weather.kind;
        self.weather
            .update_weather_slot(&mut self.rng, &self.climate, &self.clock);
        self.minutes_until_weather_change = WEATHER_INTERVAL_MINUTES;
        if self.weather.kind != previous {
            let text = format!(
                "날씨가 바뀌었다: {}, 기온 {}°C.",
                self.weather.kind.label(),
                self.ambient_temperature_c()
            );
            self.push_log(LogKind::Weather, text);
        }
    }

    fn tick_vitals(&mut self) {
        let temperature_tick_minutes = self.balance.condition.temperature_tick_minutes;
        let temperature_damage_minutes = self.balance.condition.temperature_damage_minutes;
        self.hunger_tick = self.hunger_tick.saturating_sub(1);
        if self.hunger_tick == 0 {
            self.hunger_tick = HUNGER_TICK_MINUTES;
            self.player.vitals.hunger += 1;
        }

        self.stress_tick = self.stress_tick.saturating_sub(1);
        if self.stress_tick == 0 {
            self.stress_tick = STRESS_TICK_MINUTES;
            self.player.vitals.stress += 1;
        }

        if self.player.vitals.pain > 0 {
            self.pain_tick = self.pain_tick.saturating_sub(1);
            if self.pain_tick == 0 {
                self.pain_tick = PAIN_RECOVERY_MINUTES;
                self.player.vitals.pain -= 1;
            }
        } else {
            self.pain_tick = PAIN_RECOVERY_MINUTES;
        }

        let target = self.comfort_target();
        if self.player.vitals.temperature == target {
            self.temperature_tick = temperature_tick_minutes;
        } else {
            self.temperature_tick = self.temperature_tick.saturating_sub(1);
            if self.temperature_tick == 0 {
                self.temperature_tick = temperature_tick_minutes;
                if self.player.vitals.temperature < target {
                    self.player.vitals.temperature += 1;
                } else {
                    self.player.vitals.temperature -= 1;
                }
            }
        }

        if self.player.vitals.hunger >= STARVATION_HUNGER {
            self.starvation_tick = self.starvation_tick.saturating_sub(1);
            if self.starvation_tick == 0 {
                self.starvation_tick = STARVATION_HEALTH_TICK_MINUTES;
                self.player.vitals.health -= 1;
            }
        } else {
            self.starvation_tick = STARVATION_HEALTH_TICK_MINUTES;
        }

        if self.player.vitals.temperature < TEMPERATURE_DANGER_LOW
            || self.player.vitals.temperature > TEMPERATURE_DANGER_HIGH
        {
            self.temperature_damage_tick = self.temperature_damage_tick.saturating_sub(1);
            if self.temperature_damage_tick == 0 {
                self.temperature_damage_tick = temperature_damage_minutes;
                self.player.vitals.health -= 1;
            }
        } else {
            self.temperature_damage_tick = temperature_damage_minutes;
        }

        self.tick_underwear();
        self.player.vitals.clamp();
    }

    /// 착용한 속옷의 내구도를 줄이고, 다 닳으면 옷을 벗겨 버린다.
    fn tick_underwear(&mut self) {
        let Some(uid) = self.player.inventory.equipped_uid(ItemSlot::Underwear) else {
            self.underwear_uid = None;
            self.underwear_tick = UNDERWEAR_WEAR_MINUTES;
            return;
        };
        if self.underwear_uid != Some(uid) {
            // 새로 갈아입은 속옷은 주기를 처음부터 센다.
            self.underwear_uid = Some(uid);
            self.underwear_tick = UNDERWEAR_WEAR_MINUTES;
            return;
        }
        self.underwear_tick = self.underwear_tick.saturating_sub(1);
        if self.underwear_tick > 0 {
            return;
        }
        self.underwear_tick = UNDERWEAR_WEAR_MINUTES;

        let worn_out = match self.player.inventory.equipped_mut(ItemSlot::Underwear) {
            Some(instance) => {
                instance.durability = instance.durability.saturating_sub(1);
                instance.durability == 0
            }
            None => false,
        };
        if worn_out {
            self.player.inventory.take_equipped(ItemSlot::Underwear);
            self.underwear_uid = None;
            self.push_log(
                LogKind::Danger,
                "입고 있던 속옷이 다 해어져 버렸다.".to_string(),
            );
            // 여벌이 있으면 그 자리에서 갈아입는다.
            if self.wear_carried_underwear() {
                self.push_log(
                    LogKind::System,
                    "가방에 있던 여벌 속옷으로 갈아입었다.".to_string(),
                );
            }
        }
    }

    /// 체력 0이면 보건소 이송과 생존 판정을 수행한다.
    fn check_emergency(&mut self) {
        if self.status != GameStatus::Alive || self.player.vitals.health > 0 {
            return;
        }

        let dice = self.rng.roll_percent(SURVIVAL_CHANCE_PERCENT);
        if dice.success {
            self.status = GameStatus::Hospitalized;
            self.player.vitals.health = HOSPITAL_RECOVERY_HEALTH;
            self.player.vitals.stress += 10;
            self.player.vitals.clamp();
            self.location = self.world.emergency_destination().to_string();
            let place = self.location_name(&self.location);
            self.push_log(
                LogKind::Danger,
                format!(
                    "쓰러졌다. {place}{} 옮겨졌다. 생존 판정 {}%, 판정 {}.",
                    direction_particle(&place),
                    dice.chance,
                    dice.roll
                ),
            );
        } else {
            self.status = GameStatus::Deceased;
            self.location = self.world.emergency_destination().to_string();
            let place = self.location_name(&self.location);
            self.push_log(
                LogKind::Danger,
                format!(
                    "쓰러진 채로 {place}에 실려 갔지만 끝내 눈을 뜨지 못했다. 생존 판정 {}%, 판정 {}.",
                    dice.chance, dice.roll
                ),
            );
        }
    }

    fn push_log(&mut self, kind: LogKind, text: String) {
        let entry = LogEntry {
            turn: self.turn,
            time_text: self.clock.time_label(),
            text,
            kind,
        };
        if self.log.len() >= LOG_CAPACITY {
            self.log.remove(0);
        }
        self.log.push(entry.clone());
        self.latest_events.push(entry);
    }
}

impl LogEntry {
    fn to_view(&self) -> LogView {
        LogView {
            turn: self.turn,
            time_text: self.time_text.clone(),
            text: self.text.clone(),
            kind: self.kind,
        }
    }
}

fn push_stat_delta(changes: &mut Vec<ChangeView>, label: &str, delta: i32, higher_is_better: bool) {
    if delta == 0 {
        return;
    }
    let positive = if higher_is_better {
        delta > 0
    } else {
        delta < 0
    };
    changes.push(ChangeView {
        label: label.to_string(),
        value: format_signed(delta),
        tone: if positive {
            ChangeTone::Positive
        } else {
            ChangeTone::Negative
        },
    });
}

fn format_signed(delta: i32) -> String {
    if delta > 0 {
        format!("+{delta}")
    } else {
        delta.to_string()
    }
}

fn format_signed_krw(delta: i64) -> String {
    let sign = if delta > 0 { "+" } else { "-" };
    let digits = delta.unsigned_abs().to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (idx, ch) in digits.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let formatted: String = grouped.chars().rev().collect();
    format!("{sign}{formatted}원")
}

fn skill_label(id: &str) -> &str {
    match id {
        "fishing" => "어업",
        "farming" => "농업",
        "repair" => "수리",
        "nursing" => "간호",
        "cooking" => "요리",
        _ => id,
    }
}

/// 허용된 수면 시간(1~12시간, 1시간 단위)인지 검사한다.
fn is_valid_sleep_minutes(minutes: u32) -> bool {
    (SLEEP_MIN_HOURS * 60..=SLEEP_MAX_HOURS * 60).contains(&minutes) && minutes.is_multiple_of(60)
}

/// 수면 선택지(1~12시간). 예상 수면 시간이나 숨은 수치는 내보내지 않는다.
fn sleep_options() -> Vec<SleepOptionView> {
    (SLEEP_MIN_HOURS..=SLEEP_MAX_HOURS)
        .map(|hours| SleepOptionView {
            minutes: hours * 60,
            label: format!("{hours}시간"),
        })
        .collect()
}

/// 같은 물건(같은 id·같은 내구도)을 한 줄로 묶는다. 처음 나온 순서를 지키고,
/// 대표 인스턴스는 가장 낮은 uid다. 소지 한도 계산과는 관계없는 표시용 묶음이다.
fn group_instances(
    instances: &[crate::item::ItemInstance],
) -> Vec<(&crate::item::ItemInstance, u32)> {
    let mut groups: Vec<(&crate::item::ItemInstance, u32)> = Vec::new();
    for instance in instances {
        if let Some(group) = groups.iter_mut().find(|(first, _)| {
            first.item_id == instance.item_id && first.durability == instance.durability
        }) {
            group.1 += 1;
            if instance.uid < group.0.uid {
                group.0 = instance;
            }
        } else {
            groups.push((instance, 1));
        }
    }
    groups
}

/// 금액을 쉼표로 묶는다. 예: 10000 → `10,000`.
fn format_krw(amount: i64) -> String {
    let digits = amount.unsigned_abs().to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (idx, ch) in digits.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    grouped.chars().rev().collect()
}

/// 마지막 글자의 한글 종성 인덱스(0이면 받침 없음, 8이면 `ㄹ` 받침).
fn hangul_jongseong(name: &str) -> Option<u32> {
    let last = name.chars().last()?;
    let code = last as u32;
    if !(0xAC00..=0xD7A3).contains(&code) {
        return None;
    }
    Some((code - 0xAC00) % 28)
}

/// 목적격 조사. 받침이 있으면 `을`, 없으면 `를`.
fn object_particle(name: &str) -> &'static str {
    match hangul_jongseong(name) {
        Some(0) => "를",
        Some(_) => "을",
        None => "을(를)",
    }
}

/// 보조사. 받침이 있으면 `은`, 없으면 `는`.
fn topic_particle(name: &str) -> &'static str {
    match hangul_jongseong(name) {
        Some(0) => "는",
        Some(_) => "은",
        None => "은(는)",
    }
}

/// 주격 조사. 받침이 있으면 `이`, 없으면 `가`.
fn subject_particle(name: &str) -> &'static str {
    match hangul_jongseong(name) {
        Some(0) => "가",
        Some(_) => "이",
        None => "이(가)",
    }
}

/// 방향 조사. 받침이 없거나 `ㄹ` 받침이면 `로`, 그 외 받침이 있으면 `으로`.
fn direction_particle(name: &str) -> &'static str {
    match hangul_jongseong(name) {
        Some(0 | 8) => "로",
        Some(_) => "으로",
        None => "(으)로",
    }
}

/// 슬롯에 맞는 착용 동사.
fn equip_verb(slot: ItemSlot) -> &'static str {
    match slot {
        ItemSlot::Hat => "쓰고 나섰다",
        ItemSlot::Socks | ItemSlot::Shoes => "신었다",
        ItemSlot::Bag => "멨다",
        ItemSlot::Tool => "챙겨 들었다",
        ItemSlot::Coat | ItemSlot::Top | ItemSlot::Bottom | ItemSlot::Underwear => "입었다",
    }
}

/// 화면에 전달하는 전체 상태.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameView {
    /// 새 게임에 쓰인 시드. 화면 상태줄에는 표시하지 않는다.
    pub seed: u64,
    pub date_text: String,
    pub time_text: String,
    pub season_label: String,
    /// 낮·밤 표시. 시계 곁에 둔다.
    pub daylight_label: String,
    /// 오늘의 일출 시각 문구.
    pub sunrise_text: String,
    /// 오늘의 일몰 시각 문구.
    pub sunset_text: String,
    /// 수면 선택지. 움직일 수 없으면 비어 있다.
    pub sleep_options: Vec<SleepOptionView>,
    pub turn: u32,
    pub status: GameStatus,
    pub status_label: String,
    pub weather: WeatherView,
    pub zone: ZoneView,
    /// 전체 지도에 그릴 모든 구역.
    pub zones: Vec<ZoneMapView>,
    pub location: LocationView,
    pub player: PlayerView,
    pub exits: Vec<ExitView>,
    pub actions: Vec<ActionView>,
    /// 들고 있는 개수. 착용한 물건은 세지 않는다.
    pub carry_count: u32,
    /// 지금 적용되는 소지 한도. 착용한 가방의 수용량이 더해진다.
    pub carry_limit: u32,
    /// 아홉 슬롯. `ITEM_SLOTS` 순서.
    pub equipped: Vec<SlotView>,
    /// 들고 있는 물건들.
    pub carried: Vec<ItemView>,
    /// 집 보관함. 보관 장소가 아니면 `null`이다.
    pub storage: Option<StorageView>,
    pub latest_events: Vec<LogView>,
    pub latest_changes: Vec<ChangeView>,
    pub log: Vec<LogView>,
}

/// 날씨 표시.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WeatherView {
    pub kind: WeatherKind,
    pub label: String,
    pub temperature_c: i16,
}

/// 현재 구역.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoneView {
    pub id: String,
    pub name: String,
}

/// 전체 지도의 구역 하나.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoneMapView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub map: MapPosition,
    /// 갈 수 있는 장소가 있는 구역인지.
    pub playable: bool,
    /// 플레이어가 지금 있는 구역인지.
    pub current: bool,
}

/// 현재 장소.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocationView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub map: MapPosition,
}

/// 플레이어 표시.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerView {
    pub money_krw: i64,
    /// 주요 스탯. `VITAL_KINDS` 순서.
    pub vitals: Vec<VitalView>,
    pub muscle: i32,
    pub skills: BTreeMap<String, i32>,
    pub traits: Vec<String>,
}

/// 주요 스탯 하나와 그 해석.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VitalView {
    pub kind: VitalKind,
    pub label: String,
    pub value: i32,
    /// 지금 몸 상태를 한마디로 표현한 문구. 예: `배고픔`
    pub condition: String,
    pub level: VitalLevel,
}

/// 이동 선택지.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExitView {
    pub location_id: String,
    pub name: String,
    pub zone_name: String,
    pub map: MapPosition,
    pub base_minutes: u32,
    pub estimated_minutes: u32,
    pub outdoor: bool,
}

/// 행동 선택지.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionView {
    pub id: String,
    pub name: String,
    pub description: String,
    pub cost_krw: i64,
    pub can_afford: bool,
    /// 지금 영업시간 안인지.
    pub open: bool,
    /// 닫혀 있을 때 보여 줄 코어 안내 문구. 열려 있으면 `null`이다.
    pub closed_reason: Option<String>,
    /// 재료 부족·가방 자리 같은 잠금 사유. 잠기지 않으면 `null`이다.
    pub blocked_reason: Option<String>,
    /// 재료 안내 문구. 재료가 없으면 `null`이다.
    pub ingredients_text: Option<String>,
    pub base_minutes: u32,
    pub estimated_minutes: u32,
    pub success_chance: i32,
}

/// 수면 선택지 하나.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SleepOptionView {
    /// 자는 시간(분). 잠드는 시간까지 포함한 예산이다.
    pub minutes: u32,
    /// 화면 표시 문구.
    pub label: String,
}

/// 착용 슬롯 한 칸의 표시 상태.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SlotView {
    pub slot: ItemSlot,
    /// 슬롯 이름. 예: `모자`
    pub slot_label: String,
    /// 착용한 물건 이름. 비어 있으면 코어가 정한 빈 칸 문구다.
    pub name: String,
    pub uid: Option<u64>,
    pub warmth: i32,
    /// 내구도가 있는 물건만 값이 있다.
    pub durability: Option<u32>,
    pub max_durability: Option<u32>,
    pub can_unequip: bool,
}

/// 들고 있는 물건 하나의 표시 상태.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemView {
    /// 묶음의 대표 uid(가장 낮은 것). 착용·보관은 이 물건에 적용된다.
    pub uid: u64,
    /// 같은 물건(같은 id·같은 내구도)을 묶은 개수. 한 칸씩 차지하는 것은 그대로다.
    pub count: u32,
    pub item_id: String,
    pub name: String,
    /// 착용 슬롯. 슬롯이 없는 물건은 `null`이다.
    pub slot: Option<ItemSlot>,
    pub warmth: i32,
    /// 내구도가 있는 물건만 값이 있다.
    pub durability: Option<u32>,
    pub max_durability: Option<u32>,
    pub can_equip: bool,
    pub can_store: bool,
}

/// 집 보관함 표시.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageView {
    pub name: String,
    pub capacity: u32,
    pub count: u32,
    pub cash_krw: i64,
    pub items: Vec<StoredItemView>,
}

/// 보관함에 둔 물건 하나의 표시 상태.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredItemView {
    /// 묶음의 대표 uid(가장 낮은 것). 꺼내기는 이 물건에 적용된다.
    pub uid: u64,
    /// 같은 물건을 묶은 개수.
    pub count: u32,
    pub item_id: String,
    pub name: String,
    /// 내구도가 있는 물건만 값이 있다.
    pub durability: Option<u32>,
    pub max_durability: Option<u32>,
    pub can_take: bool,
}

/// 직전 명령으로 바뀐 항목 하나.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeView {
    pub label: String,
    pub value: String,
    pub tone: ChangeTone,
}

/// 로그 한 줄.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogView {
    pub turn: u32,
    pub time_text: String,
    pub text: String,
    pub kind: LogKind,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{ChanceModifier, SkillGain};
    use crate::content::Content;
    use crate::time::GameDateTime;

    fn content() -> Content {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        Content::load_dir(&dir).expect("content/ 파일을 읽어야 한다")
    }

    fn session(seed: u64) -> GameSession {
        GameSession::new(content(), seed)
    }

    fn json(view: &GameView) -> String {
        serde_json::to_string(view).expect("직렬화 가능해야 한다")
    }

    /// 시험에서 원하는 기온(0.1°C)이 나오도록 날씨 상태를 맞춘다.
    fn set_weather_tenths(session: &mut GameSession, kind: WeatherKind, temperature_tenths: i32) {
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
    fn home_check_action(session: &GameSession, base: i32) -> ActionDef {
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
        assert_eq!(view.zones.iter().filter(|zone| zone.playable).count(), 3);
        assert!(!find(&view, "sea").playable);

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

    fn mini_session(seed: u64) -> GameSession {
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
        assert_eq!(session.log.len(), log_len, "같은 날씨면 로그가 없어야 한다");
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
        assert_eq!(session.log.len(), log_len + 1);
        assert!(session.log.last().unwrap().text.contains("날씨가 바뀌었다"));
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

    fn force_action(session: &mut GameSession, id: &str, chance: i32) -> ActionDef {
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
}
