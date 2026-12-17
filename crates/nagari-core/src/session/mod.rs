//! 게임 세션: 턴 실행, 시간 진행, 상태 스냅숏.

mod actions;
mod banking;
mod inventory;
mod sea;
mod text;
mod tick;
mod view;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::action::ActionDef;
use crate::balance::Balance;
use crate::climate::ClimateNormals;
use crate::content::Content;
use crate::finance::{FinanceDef, FinanceState};
use crate::item::{ItemSlot, Items};
use crate::player::{Player, PlayerGender};
use crate::rng::CoreRng;
use crate::sea::{BoatState, SeaDef, SeaWeatherState};
use crate::solar::SolarTerms;
use crate::time::GameDateTime;
use crate::weather::{Weather, WeatherKind, minutes_until_next_weather_slot};
use crate::world::World;

pub use self::banking::{BranchView, FinanceView};
pub use self::sea::{BoatView, FerryView, HarborBoardView, RepairView, SeaView};
use self::text::{object_particle, subject_particle, topic_particle};
pub use self::view::{
    ActionView, ChangeView, ExitView, GameView, ItemView, LocationView, LogView, PlayerView,
    SleepOptionView, SlotView, StorageView, StoredItemView, VitalView, WeatherView, ZoneMapView,
    ZoneView,
};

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
    /// 수협 창구가 있는 곳이 아니다.
    NotAtBank,
    /// 창구가 닫혀 있다.
    BankClosed { reason: String },
    /// 통장 잔액이 모자란다.
    NotEnoughAccount { available: i64 },
    /// 남은 빚보다 많이 갚으려 했다.
    RepayTooMuch { payoff: i64 },
    /// 갚을 빚이 없다.
    NoDebt,
    /// 잘 수 있는 시간이 아니다.
    InvalidSleepMinutes { minutes: u32 },
    /// 잘 수 없는 장소다.
    CannotSleepHere,
    /// 마친 뒤 일정 기간이 지나지 않아 다시 할 수 없는 일이다.
    ActionCooldown { action: String, reason: String },
    /// 배 수리소가 있는 곳이 아니다.
    NotAtShipyard,
    /// 수리소가 닫혀 있다.
    ShipyardClosed { reason: String },
    /// 배가 없다.
    NoBoat,
    /// 배 수리가 진행 중이다.
    BoatInRepair,
    /// 배는 이미 수리되었다.
    BoatAlreadyReady,
    /// 바다 날씨·출항 조건 때문에 막혔다.
    SeaBlocked { reason: String },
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
            SessionError::NotAtBank => write!(f, "수협 창구에서만 할 수 있다"),
            SessionError::BankClosed { reason } => write!(f, "{reason}"),
            SessionError::NotEnoughAccount { available } => {
                write!(f, "통장 잔액이 모자란다 (잔액 {available}원)")
            }
            SessionError::RepayTooMuch { payoff } => {
                write!(f, "남은 빚보다 많다 (남은 빚 {payoff}원)")
            }
            SessionError::NoDebt => write!(f, "갚을 빚이 없다"),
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
            SessionError::NotAtShipyard => {
                write!(f, "선박 수리소에서만 배를 맡길 수 있다")
            }
            SessionError::ShipyardClosed { reason } => write!(f, "{reason}"),
            SessionError::NoBoat => write!(f, "배가 없다"),
            SessionError::BoatInRepair => write!(f, "수리가 진행 중이다"),
            SessionError::BoatAlreadyReady => write!(f, "배는 이미 수리되었다"),
            SessionError::SeaBlocked { reason } => write!(f, "{reason}"),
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
    account_krw: i64,
    debt_krw: i64,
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
    pub(crate) finance_def: FinanceDef,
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
    /// 수협 통장과 배 대출.
    pub(crate) finance: FinanceState,
    /// 바다 날씨 수치.
    pub(crate) sea_def: SeaDef,
    /// 바다 날씨 상태.
    pub(crate) sea: SeaWeatherState,
    /// 배 수리 상태. 소유 여부는 `finance.boat_owned`이 원본이다.
    pub(crate) boat: BoatState,
}

impl GameSession {
    /// 기본 시작 시각으로 새 게임을 만든다.
    pub fn new(content: Content, seed: u64) -> Self {
        Self::with_gender(content, seed, PlayerGender::default())
    }

    /// 성별을 지정해 새 게임을 만든다.
    pub fn with_gender(content: Content, seed: u64, gender: PlayerGender) -> Self {
        let mut session = Self::with_start(content, seed, GameDateTime::start());
        session.player.gender = gender;
        session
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
            finance: finance_def,
            sea: sea_def,
        } = content;
        let finance = FinanceState::opening(&finance_def, start.date());
        let mut rng = CoreRng::from_seed(seed);
        let weather = Weather::initial(&climate, &start, &mut rng);
        let sea = SeaWeatherState::initial(&mut rng, &sea_def, &climate, &start, &weather);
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
            finance_def,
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
            finance,
            sea_def,
            sea,
            boat: BoatState::default(),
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
        session.push_opening_story();
        session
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

    fn capture_snapshot(&self) -> TurnSnapshot {
        TurnSnapshot {
            status: self.status,
            location: self.location.clone(),
            weather_kind: self.weather.kind,
            player: self.player.clone(),
            account_krw: self.finance.account_krw,
            debt_krw: self.finance.payoff_krw(),
        }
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
