//! 세이브 데이터 직렬화, 검증, 세션 복원.
//!
//! 코어는 파일 경로나 실제 시계에 접근하지 않으며, 전달받은 `saved_at_ms`와 JSON만 다룬다.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::balance::Balance;
use crate::content::Content;
use crate::finance::FinanceState;
use crate::item::{ITEM_SLOTS, ItemInstance, ItemSlot};
use crate::player::Player;
use crate::rng::{CoreRng, RngState};
use crate::sea::{BoatState, BoatStatus, SeaWeatherState};
use crate::session::{ChangeView, GameSession, GameStatus, LogEntry, RHYTHM_INITIAL, RHYTHM_MAX};
use crate::time::{GameDateTime, TimeError};
use crate::weather::Weather;

/// 세이브 파일 형식 식별자.
pub const SAVE_FORMAT: &str = "nagari-save";
/// 지원하는 세이브 파일 버전.
pub const SAVE_VERSION: u32 = 1;

/// 세이브 목록에 표시할 요약 정보.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveSummary {
    pub date_text: String,
    pub time_text: String,
    pub location_name: String,
    pub status: GameStatus,
    pub turn: u32,
}

/// 세션에서 콘텐츠를 제외한 모든 비정적 상태.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveState {
    pub(crate) player: Player,
    pub(crate) clock: GameDateTime,
    pub(crate) turn: u32,
    pub(crate) seed: u64,
    pub(crate) weather: Weather,
    pub(crate) minutes_until_weather_change: u32,
    pub(crate) rng: RngState,
    pub(crate) status: GameStatus,
    pub(crate) location: String,
    pub(crate) log: Vec<LogEntry>,
    pub(crate) latest_events: Vec<LogEntry>,
    pub(crate) latest_changes: Vec<ChangeView>,
    pub(crate) hunger_tick: u32,
    pub(crate) stress_tick: u32,
    pub(crate) pain_tick: u32,
    pub(crate) temperature_tick: u32,
    /// 체온 위험 구간에서 체력이 줄어들 때까지 남은 분. 옛날 세이브에는 없어 기본값으로 둔다.
    #[serde(default = "default_temperature_damage_tick")]
    pub(crate) temperature_damage_tick: u32,
    pub(crate) starvation_tick: u32,
    pub(crate) underwear_tick: u32,
    pub(crate) underwear_uid: Option<u64>,
    pub(crate) walking_outdoors: bool,
    /// 집 보관함에 둔 물건들. 옛날 세이브에는 없어 비어 있게 둔다.
    #[serde(default)]
    pub(crate) storage_items: Vec<ItemInstance>,
    /// 보관함에 둔 돈. 옛날 세이브에는 없어 0으로 둔다.
    #[serde(default)]
    pub(crate) stored_cash_krw: i64,
    /// 숨은 생체리듬(1/100 단위). 옛날 세이브에는 없어 초기값으로 둔다.
    #[serde(default = "default_rhythm_hundredths")]
    pub(crate) rhythm_hundredths: i32,
    /// 피로 단위의 100 미만 나머지. 옛날 세이브에는 없어 0으로 둔다.
    #[serde(default)]
    pub(crate) fatigue_remainder: u32,
    /// 이번 밤에 집을 비운 분. 옛날 세이브에는 없어 0으로 둔다.
    #[serde(default)]
    pub(crate) night_away_minutes: u32,
    /// 행동별 마지막 완료 날짜(1970-01-01 기준 일수). 옛날 세이브에는 없어 비어 있다.
    #[serde(default)]
    pub(crate) action_cooldowns: BTreeMap<String, i64>,
    /// 수협 통장과 배 대출. 옛날 세이브에는 없어 불러온 날짜로 새로 만든다.
    #[serde(default)]
    pub(crate) finance: Option<FinanceState>,
    /// 바다 날씨 상태. 옛날 세이브에는 없어 불러올 때 정한다.
    #[serde(default)]
    pub(crate) sea: Option<SeaWeatherState>,
    /// 배 수리 상태. 옛날 세이브에는 없어 고장으로 둔다.
    #[serde(default)]
    pub(crate) boat: BoatState,
}

/// 옛날 세이브에 없는 체온 피해 주기 기본값.
fn default_temperature_damage_tick() -> u32 {
    Balance::default().condition.temperature_damage_minutes
}

/// 옛날 세이브에 없는 생체리듬 기본값.
fn default_rhythm_hundredths() -> i32 {
    RHYTHM_INITIAL
}

/// 세이브 파일 전체 구조.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveFile {
    pub format: String,
    pub version: u32,
    pub saved_at_ms: u64,
    pub summary: SaveSummary,
    pub state: SaveState,
}

/// 형식과 버전을 먼저 검사하기 위한 중간 구조.
#[derive(Deserialize)]
struct RawSaveFile {
    format: String,
    version: u32,
    saved_at_ms: u64,
    summary: SaveSummary,
    state: serde_json::Value,
}

/// 세이브 직렬화·해석·검증 오류.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    /// JSON 직렬화에 실패했다.
    Serialize(String),
    /// JSON 형식이 잘못되었거나 필수 필드가 빠졌다.
    Parse(String),
    /// `format` 값이 `nagari-save`가 아니다.
    InvalidFormat(String),
    /// 지원하지 않는 세이브 버전이다.
    UnsupportedVersion(u32),
    /// 날짜·시각 값이 유효 범위를 벗어났다.
    InvalidClock(TimeError),
    /// 현재 콘텐츠에 없는 장소 id다.
    UnknownLocation(String),
    /// 현재 콘텐츠에 없는 아이템 id다.
    UnknownItem(String),
    /// 착용 슬롯에 맞지 않는 아이템이 들어 있다.
    InvalidEquippedSlot { item_id: String, slot: String },
    /// `underwear_uid`가 현재 착용 중인 속옷 인스턴스를 가리키지 않는다.
    InvalidUnderwearUid(u64),
    /// 같은 uid가 둘 이상 있다.
    DuplicateUid(u64),
    /// 보관한 물건의 uid가 소지품 번호 범위를 벗어났다.
    StoredUidOutOfRange(u64),
    /// 보관함에 둔 돈이 음수다.
    NegativeStoredCash(i64),
    /// 피로가 0~100 범위를 벗어났다.
    InvalidFatigue(i32),
    /// 생체리듬이 0~10000 범위를 벗어났다.
    InvalidRhythm(i32),
    /// 피로 소수점 정보가 올바르지 않다.
    InvalidFatigueRemainder(u32),
    /// 밤 부재 시간이 올바르지 않다.
    InvalidNightAbsence(u32),
    /// 근육 경험치가 음수다.
    InvalidMuscleXp(i32),
    /// 기술 경험치가 음수다.
    InvalidSkillXp { skill: String, xp: i32 },
    /// 체온 피해 카운터가 올바르지 않다.
    InvalidTemperatureDamageTick(u32),
    /// 연속 식사 기록이 서로 맞지 않는다.
    InvalidDietState,
    /// 통장·대출 기록이 서로 맞지 않는다.
    InvalidFinanceState,
    /// 바다 날씨 기록이 서로 맞지 않는다.
    InvalidSeaState,
    /// 배 수리 기록이 서로 맞지 않는다.
    InvalidBoatState,
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::Serialize(message) => {
                write!(f, "세이브 데이터를 직렬화하지 못했다: {message}")
            }
            SaveError::Parse(message) => write!(f, "세이브 파일을 읽지 못했다: {message}"),
            SaveError::InvalidFormat(format) => {
                write!(f, "올바른 세이브 형식이 아니다: {format}")
            }
            SaveError::UnsupportedVersion(version) => {
                write!(f, "지원하지 않는 세이브 버전이다: {version}")
            }
            SaveError::InvalidClock(error) => {
                write!(f, "세이브의 날짜·시각이 올바르지 않다: {error}")
            }
            SaveError::UnknownLocation(id) => {
                write!(f, "세이브의 장소가 현재 콘텐츠에 없다: {id}")
            }
            SaveError::UnknownItem(id) => {
                write!(f, "세이브의 물건이 현재 콘텐츠에 없다: {id}")
            }
            SaveError::InvalidEquippedSlot { item_id, slot } => {
                write!(f, "착용 슬롯({slot})에 맞지 않는 물건이다: {item_id}")
            }
            SaveError::InvalidUnderwearUid(uid) => {
                write!(f, "세이브의 속옷 정보가 올바르지 않다: {uid}")
            }
            SaveError::DuplicateUid(uid) => {
                write!(f, "세이브에 중복된 물건 번호가 있다: {uid}")
            }
            SaveError::StoredUidOutOfRange(uid) => {
                write!(f, "보관한 물건의 번호가 올바르지 않다: {uid}")
            }
            SaveError::NegativeStoredCash(amount) => {
                write!(f, "보관함에 둔 돈이 음수다: {amount}")
            }
            SaveError::InvalidFatigue(value) => {
                write!(f, "세이브의 피로가 0~100 범위를 벗어났다: {value}")
            }
            SaveError::InvalidRhythm(value) => {
                write!(f, "세이브의 생체리듬이 0~10000 범위를 벗어났다: {value}")
            }
            SaveError::InvalidFatigueRemainder(value) => {
                write!(f, "세이브의 피로 소수점 정보가 올바르지 않다: {value}")
            }
            SaveError::InvalidNightAbsence(minutes) => {
                write!(f, "세이브의 밤 부재 시간이 올바르지 않다: {minutes}분")
            }
            SaveError::InvalidMuscleXp(xp) => {
                write!(f, "세이브의 근육 경험치가 음수다: {xp}")
            }
            SaveError::InvalidSkillXp { skill, xp } => {
                write!(f, "세이브의 기술 '{skill}' 경험치가 음수다: {xp}")
            }
            SaveError::InvalidTemperatureDamageTick(tick) => {
                write!(f, "세이브의 체온 피해 카운터가 올바르지 않다: {tick}")
            }
            SaveError::InvalidDietState => {
                write!(f, "세이브의 식단 기록이 올바르지 않다")
            }
            SaveError::InvalidFinanceState => {
                write!(f, "세이브의 통장·대출 기록이 올바르지 않다")
            }
            SaveError::InvalidSeaState => {
                write!(f, "세이브의 바다 날씨 기록이 올바르지 않다")
            }
            SaveError::InvalidBoatState => {
                write!(f, "세이브의 배 수리 기록이 올바르지 않다")
            }
        }
    }
}

impl std::error::Error for SaveError {}

impl SaveFile {
    /// 세이브 데이터를 JSON 문자열로 직렬화한다.
    pub fn to_json(&self) -> Result<String, SaveError> {
        serde_json::to_string_pretty(self).map_err(|error| SaveError::Serialize(error.to_string()))
    }

    /// JSON 문자열에서 세이브 데이터를 읽고 형식·버전을 검사한다.
    pub fn from_json(json: &str) -> Result<Self, SaveError> {
        let raw: RawSaveFile =
            serde_json::from_str(json).map_err(|error| SaveError::Parse(error.to_string()))?;
        if raw.format != SAVE_FORMAT {
            return Err(SaveError::InvalidFormat(raw.format));
        }
        if raw.version != SAVE_VERSION {
            return Err(SaveError::UnsupportedVersion(raw.version));
        }
        let state: SaveState = serde_json::from_value(raw.state)
            .map_err(|error| SaveError::Parse(error.to_string()))?;
        Ok(Self {
            format: raw.format,
            version: raw.version,
            saved_at_ms: raw.saved_at_ms,
            summary: raw.summary,
            state,
        })
    }
}

impl GameSession {
    /// 현재 세션을 세이브 파일 구조로 내보낸다.
    #[must_use]
    pub fn to_save(&self, saved_at_ms: u64) -> SaveFile {
        SaveFile {
            format: SAVE_FORMAT.to_string(),
            version: SAVE_VERSION,
            saved_at_ms,
            summary: SaveSummary {
                date_text: self.clock.date_label(),
                time_text: self.clock.time_label(),
                location_name: self.location_name(&self.location),
                status: self.status,
                turn: self.turn,
            },
            state: SaveState {
                player: self.player.clone(),
                clock: self.clock,
                turn: self.turn,
                seed: self.seed,
                weather: self.weather,
                minutes_until_weather_change: self.minutes_until_weather_change,
                rng: self.rng.state(),
                status: self.status,
                location: self.location.clone(),
                log: self.log.clone(),
                latest_events: self.latest_events.clone(),
                latest_changes: self.latest_changes.clone(),
                hunger_tick: self.hunger_tick,
                stress_tick: self.stress_tick,
                pain_tick: self.pain_tick,
                temperature_tick: self.temperature_tick,
                temperature_damage_tick: self.temperature_damage_tick,
                starvation_tick: self.starvation_tick,
                underwear_tick: self.underwear_tick,
                underwear_uid: self.underwear_uid,
                walking_outdoors: self.walking_outdoors,
                storage_items: self.storage_items.clone(),
                stored_cash_krw: self.stored_cash_krw,
                rhythm_hundredths: self.rhythm_hundredths,
                fatigue_remainder: self.fatigue_remainder,
                night_away_minutes: self.night_away_minutes,
                action_cooldowns: self.action_cooldowns.clone(),
                finance: Some(self.finance.clone()),
                sea: Some(self.sea.clone()),
                boat: self.boat,
            },
        }
    }

    /// 세이브 파일과 콘텐츠로 세션을 검증하고 복원한다.
    pub fn from_save(content: Content, save: SaveFile) -> Result<Self, SaveError> {
        if save.format != SAVE_FORMAT {
            return Err(SaveError::InvalidFormat(save.format));
        }
        if save.version != SAVE_VERSION {
            return Err(SaveError::UnsupportedVersion(save.version));
        }

        let mut state = save.state;
        GameDateTime::new(
            state.clock.year,
            state.clock.month,
            state.clock.day,
            state.clock.hour,
            state.clock.minute,
        )
        .map_err(SaveError::InvalidClock)?;

        if content.world.location(&state.location).is_none() {
            return Err(SaveError::UnknownLocation(state.location));
        }

        for instance in state.player.inventory.carried() {
            if content.items.get(&instance.item_id).is_none() {
                return Err(SaveError::UnknownItem(instance.item_id.clone()));
            }
        }

        for slot in ITEM_SLOTS {
            if let Some(instance) = state.player.inventory.equipped(slot) {
                let Some(def) = content.items.get(&instance.item_id) else {
                    return Err(SaveError::UnknownItem(instance.item_id.clone()));
                };
                if def.slot != Some(slot) {
                    return Err(SaveError::InvalidEquippedSlot {
                        item_id: instance.item_id.clone(),
                        slot: slot.key().to_string(),
                    });
                }
            }
        }

        for instance in &state.storage_items {
            if content.items.get(&instance.item_id).is_none() {
                return Err(SaveError::UnknownItem(instance.item_id.clone()));
            }
        }
        if state.stored_cash_krw < 0 {
            return Err(SaveError::NegativeStoredCash(state.stored_cash_krw));
        }
        let next_uid = state.player.inventory.next_uid();
        for instance in &state.storage_items {
            if instance.uid >= next_uid {
                return Err(SaveError::StoredUidOutOfRange(instance.uid));
            }
        }
        {
            use std::collections::BTreeSet;
            let mut seen = BTreeSet::new();
            let carried = state.player.inventory.carried().iter().map(|row| row.uid);
            let worn = ITEM_SLOTS
                .into_iter()
                .filter_map(|slot| state.player.inventory.equipped(slot).map(|row| row.uid));
            let stored = state.storage_items.iter().map(|row| row.uid);
            for uid in carried.chain(worn).chain(stored) {
                if !seen.insert(uid) {
                    return Err(SaveError::DuplicateUid(uid));
                }
            }
        }

        if let Some(uid) = state.underwear_uid {
            let matches_worn = state
                .player
                .inventory
                .equipped(ItemSlot::Underwear)
                .is_some_and(|instance| {
                    instance.uid == uid
                        && content
                            .items
                            .get(&instance.item_id)
                            .and_then(|def| def.slot)
                            == Some(ItemSlot::Underwear)
                });
            if !matches_worn {
                return Err(SaveError::InvalidUnderwearUid(uid));
            }
        }

        if !(0..=100).contains(&state.player.vitals.fatigue) {
            return Err(SaveError::InvalidFatigue(state.player.vitals.fatigue));
        }
        if state.player.muscle_xp < 0 {
            return Err(SaveError::InvalidMuscleXp(state.player.muscle_xp));
        }
        for (skill, xp) in &state.player.skill_xp {
            if *xp < 0 {
                return Err(SaveError::InvalidSkillXp {
                    skill: skill.clone(),
                    xp: *xp,
                });
            }
        }
        let diet_valid = match &state.player.last_meal_id {
            None => state.player.same_meal_streak == 0,
            Some(id) => !id.is_empty() && state.player.same_meal_streak >= 1,
        };
        if !diet_valid {
            return Err(SaveError::InvalidDietState);
        }
        let today = state.clock.date();
        if state
            .finance
            .as_ref()
            .is_some_and(|finance| !finance.is_consistent(today))
        {
            return Err(SaveError::InvalidFinanceState);
        }
        // 체온 피해 주기는 밸런스 수치에 따라 달라질 수 있으므로 저장값은
        // 0이 아닌 합리적 범위만 검사하고, 복원할 때 현재 설정 이하로 맞춘다.
        if state.temperature_damage_tick == 0 || state.temperature_damage_tick > 24 * 60 {
            return Err(SaveError::InvalidTemperatureDamageTick(
                state.temperature_damage_tick,
            ));
        }
        if !(0..=RHYTHM_MAX).contains(&state.rhythm_hundredths) {
            return Err(SaveError::InvalidRhythm(state.rhythm_hundredths));
        }
        if state.fatigue_remainder > 99
            || (state.player.vitals.fatigue == 100 && state.fatigue_remainder != 0)
        {
            return Err(SaveError::InvalidFatigueRemainder(state.fatigue_remainder));
        }
        match content.solar.elapsed_night_minutes(&state.clock) {
            None => {
                if state.night_away_minutes != 0 {
                    return Err(SaveError::InvalidNightAbsence(state.night_away_minutes));
                }
            }
            Some(elapsed) => {
                if state.night_away_minutes > elapsed {
                    return Err(SaveError::InvalidNightAbsence(state.night_away_minutes));
                }
            }
        }

        if state.sea.as_ref().is_some_and(|sea| !sea.is_consistent()) {
            return Err(SaveError::InvalidSeaState);
        }
        if let BoatStatus::InRepair { ready_on } = state.boat.status
            && !ready_on.is_valid()
        {
            return Err(SaveError::InvalidBoatState);
        }

        let rng = CoreRng::from_state(state.rng);
        state.weather.migrate_legacy(&content.climate, &state.clock);
        // 바다 기록이 없던 옛날 세이브는 주 난수 흐름을 건드리지 않고 정한다.
        let sea = state.sea.unwrap_or_else(|| {
            SeaWeatherState::from_legacy(
                state.seed,
                &content.sea,
                &content.climate,
                &state.clock,
                &state.weather,
            )
        });
        // 체온 주기가 60분이던 예전 세이브도 현재 주기로 맞춘다.
        state.temperature_tick = state
            .temperature_tick
            .min(content.balance.condition.temperature_tick_minutes);
        state.temperature_damage_tick = state
            .temperature_damage_tick
            .min(content.balance.condition.temperature_damage_minutes);

        let lacks_loan = state.finance.is_none();
        let finance = state
            .finance
            .unwrap_or_else(|| FinanceState::opening(&content.finance, today));

        let mut session = Self {
            world: content.world,
            actions: content.actions,
            items: content.items,
            solar: content.solar,
            climate: content.climate,
            balance: content.balance,
            finance_def: content.finance,
            sea_def: content.sea,
            sea,
            boat: state.boat,
            player: state.player,
            clock: state.clock,
            turn: state.turn,
            seed: state.seed,
            weather: state.weather,
            minutes_until_weather_change: state.minutes_until_weather_change,
            rng,
            status: state.status,
            location: state.location,
            log: state.log,
            latest_events: state.latest_events,
            latest_changes: state.latest_changes,
            hunger_tick: state.hunger_tick,
            stress_tick: state.stress_tick,
            pain_tick: state.pain_tick,
            temperature_tick: state.temperature_tick,
            temperature_damage_tick: state.temperature_damage_tick,
            starvation_tick: state.starvation_tick,
            underwear_tick: state.underwear_tick,
            underwear_uid: state.underwear_uid,
            walking_outdoors: state.walking_outdoors,
            traveling: false,
            storage_items: state.storage_items,
            stored_cash_krw: state.stored_cash_krw,
            rhythm_hundredths: state.rhythm_hundredths,
            fatigue_remainder: state.fatigue_remainder,
            night_away_minutes: state.night_away_minutes,
            action_cooldowns: state.action_cooldowns,
            finance,
        };
        if lacks_loan && session.status != GameStatus::Deceased {
            session.push_loan_catch_up_log();
        }
        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::SessionError;

    fn load_content() -> Content {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        Content::load_dir(&dir).expect("content/ 파일을 읽어야 한다")
    }

    fn find_emergency_session(status_target: GameStatus) -> GameSession {
        let content = load_content();
        for seed in 0..128 {
            let mut session = GameSession::new(content.clone(), seed);
            session.player.vitals.health = 0;
            if session.travel("neighbor_house").is_ok() && session.status == status_target {
                return session;
            }
        }
        panic!("{status_target:?} 상태에 도달하는 시드를 찾지 못했다");
    }

    #[test]
    fn round_trip_after_mixed_commands_preserves_view() {
        let content = load_content();
        let mut session = find_emergency_session(GameStatus::Hospitalized);
        // 입원 상태로 한 번 저장-복원 확인
        let hospital_save = SaveFile::from_json(
            &session
                .to_save(1_700_000_000_000)
                .to_json()
                .expect("직렬화 성공"),
        )
        .expect("역직렬화 성공");
        let mut restored =
            GameSession::from_save(content.clone(), hospital_save).expect("복원 성공");
        assert_eq!(restored.view(), session.view());

        // 퇴원 후 이동·착용·행동을 섞어 진행한 뒤 다시 라운드트립
        session.discharge();
        restored.discharge();
        let cap_uid = session
            .player
            .inventory
            .carried()
            .iter()
            .find(|item| item.item_id == "wool_cap")
            .expect("털모자가 있어야 한다")
            .uid;
        session.equip(cap_uid).expect("착용 성공");
        session.travel("village_hall").expect("이동 성공");
        session.travel("post_office").expect("이동 성공");
        session.travel("passenger_pier").expect("이동 성공");
        session.travel("fishing_dock").expect("이동 성공");
        session.travel("breakwater").expect("이동 성공");
        session.perform_action("shore_fishing").expect("낚시 성공");
        session.unequip("hat").expect("해제 성공");

        let save = session.to_save(1_700_000_123_456);
        assert_eq!(save.format, SAVE_FORMAT);
        assert_eq!(save.version, SAVE_VERSION);
        assert_eq!(save.saved_at_ms, 1_700_000_123_456);
        assert_eq!(save.summary.turn, session.turn);
        assert_eq!(save.summary.status, GameStatus::Alive);

        let json = save.to_json().expect("직렬화 성공");
        let parsed = SaveFile::from_json(&json).expect("파싱 성공");
        let reloaded = GameSession::from_save(content, parsed).expect("복원 성공");
        assert_eq!(reloaded.view(), session.view());
    }

    #[test]
    fn rng_continuity_over_fifty_plus_commands_including_catch_and_weather() {
        let content = load_content();
        let mut continuing = GameSession::new(content.clone(), 2026);

        // 초반 몇 턴 진행 후 저장
        let cap_uid = continuing
            .player
            .inventory
            .carried()
            .iter()
            .find(|item| item.item_id == "wool_cap")
            .unwrap()
            .uid;
        continuing.equip(cap_uid).unwrap();
        continuing.travel("village_hall").unwrap();
        continuing.travel("post_office").unwrap();
        continuing.travel("passenger_pier").unwrap();
        continuing.travel("fishing_dock").unwrap();
        continuing.travel("breakwater").unwrap();
        continuing.perform_action("shore_fishing").unwrap();

        let json = continuing.to_save(1000).to_json().unwrap();
        let mut loaded =
            GameSession::from_save(content, SaveFile::from_json(&json).unwrap()).unwrap();
        assert_eq!(loaded.view(), continuing.view());

        let initial_weather = continuing.weather;
        let mut saw_weather_change = false;
        let mut saw_fish_catch = false;
        let mut command_count = 0;

        // 50회 이상 동일 명령을 두 세션에 실행하면서 매 단계 뷰가 같은지 검증
        for round in 0..15 {
            // 방파제 낚시 3회 (어획표 판정 + 450분 경과로 날씨 변화 유발)
            for _ in 0..3 {
                if continuing.status() == GameStatus::Hospitalized {
                    continuing.discharge();
                    loaded.discharge();
                }
                if continuing.status() != GameStatus::Alive {
                    break;
                }
                let a = continuing.perform_action("shore_fishing");
                let b = loaded.perform_action("shore_fishing");
                assert_eq!(a.is_ok(), b.is_ok(), "round {round} fishing");
                assert_eq!(continuing.view(), loaded.view());
                command_count += 1;

                if continuing.weather != initial_weather {
                    saw_weather_change = true;
                }
                if continuing.player.inventory.carried().iter().any(|item| {
                    matches!(
                        item.item_id.as_str(),
                        "halfbeak" | "rockfish" | "black_rockfish" | "black_sea_bream"
                    )
                }) {
                    saw_fish_catch = true;
                }
            }

            // 선착장으로 이동해 그물 손질 후 다시 방파제로 이동
            for step in [
                ("travel", "fishing_dock"),
                ("action", "sort_nets"),
                ("travel", "breakwater"),
            ] {
                if continuing.status() == GameStatus::Hospitalized {
                    continuing.discharge();
                    loaded.discharge();
                }
                if continuing.status() != GameStatus::Alive {
                    break;
                }
                match step.0 {
                    "travel" => {
                        let _ = continuing.travel(step.1);
                        let _ = loaded.travel(step.1);
                    }
                    _ => {
                        let _ = continuing.perform_action(step.1);
                        let _ = loaded.perform_action(step.1);
                    }
                }
                assert_eq!(continuing.view(), loaded.view());
                command_count += 1;
            }
        }

        assert!(
            command_count >= 50,
            "최소 50개 이상의 명령을 실행해야 한다: {command_count}"
        );
        assert!(saw_weather_change, "날씨 변화가 한 번 이상 발생해야 한다");
        assert!(
            saw_fish_catch,
            "어획표 판정으로 생선을 한 마리 이상 낚아야 한다"
        );
    }

    #[test]
    fn saving_mid_game_does_not_change_later_results() {
        let content = load_content();
        let mut never_saved = GameSession::new(content.clone(), 777);
        let mut saved_often = GameSession::new(content, 777);

        let script: Vec<(&str, &str)> = vec![
            ("travel", "neighbor_house"),
            ("action", "help_neighbor_chores"),
            ("travel", "alley_laundry"),
            ("action", "do_laundry"),
            ("travel", "shared_warehouse"),
            ("action", "haul_warehouse_supplies"),
            ("travel", "village_hall"),
            ("action", "check_notice_board"),
            ("travel", "post_office"),
            ("travel", "passenger_pier"),
            ("travel", "fishing_dock"),
            ("action", "sort_nets"),
            ("travel", "breakwater"),
            ("action", "shore_fishing"),
            ("action", "shore_fishing"),
            ("action", "shore_fishing"),
            ("travel", "fishing_dock"),
            ("travel", "auction_house"),
            ("action", "unload_catch"),
            ("travel", "fishing_dock"),
            ("travel", "passenger_pier"),
            ("travel", "post_office"),
            ("travel", "village_hall"),
            ("travel", "home"),
            ("action", "rest_at_home"),
        ];

        for (i, (kind, arg)) in script.into_iter().enumerate() {
            let _ = saved_often.to_save(i as u64 * 1000).to_json().unwrap();
            match kind {
                "travel" => {
                    let _ = never_saved.travel(arg);
                    let _ = saved_often.travel(arg);
                }
                _ => {
                    let _ = never_saved.perform_action(arg);
                    let _ = saved_often.perform_action(arg);
                }
            }
            assert_eq!(never_saved.view(), saved_often.view());
        }
    }

    #[test]
    fn rejections_cover_format_version_json_location_item_and_underwear_uid() {
        let content = load_content();
        let session = GameSession::new(content.clone(), 55);
        let valid_save = session.to_save(500);
        let valid_json = valid_save.to_json().unwrap();

        // 잘못된 format (JSON 파싱 단계 및 from_save 단계)
        let bad_format_json = valid_json.replace("\"nagari-save\"", "\"other-save\"");
        assert!(matches!(
            SaveFile::from_json(&bad_format_json),
            Err(SaveError::InvalidFormat(_))
        ));
        let mut bad_format = valid_save.clone();
        bad_format.format = "other-save".to_string();
        assert!(matches!(
            GameSession::from_save(content.clone(), bad_format),
            Err(SaveError::InvalidFormat(_))
        ));

        // 잘못된 version
        let bad_version_json = valid_json.replace("\"version\": 1", "\"version\": 2");
        assert!(matches!(
            SaveFile::from_json(&bad_version_json),
            Err(SaveError::UnsupportedVersion(2))
        ));
        let mut bad_version = valid_save.clone();
        bad_version.version = 2;
        assert!(matches!(
            GameSession::from_save(content.clone(), bad_version),
            Err(SaveError::UnsupportedVersion(2))
        ));

        // 깨진 JSON
        assert!(matches!(
            SaveFile::from_json("{ broken"),
            Err(SaveError::Parse(_))
        ));

        // 존재하지 않는 장소 id
        let mut bad_location = valid_save.clone();
        bad_location.state.location = "unknown_place".to_string();
        assert!(matches!(
            GameSession::from_save(content.clone(), bad_location),
            Err(SaveError::UnknownLocation(_))
        ));

        // 존재하지 않는 아이템 id (소지품)
        let mut bad_carried_item = valid_save.clone();
        bad_carried_item
            .state
            .player
            .inventory
            .add_carried("ghost_item", 0);
        assert!(matches!(
            GameSession::from_save(content.clone(), bad_carried_item),
            Err(SaveError::UnknownItem(_))
        ));

        // 존재하지 않는 아이템 id (착용 슬롯)
        let mut bad_worn_item = valid_save.clone();
        bad_worn_item
            .state
            .player
            .inventory
            .equipped_mut(ItemSlot::Top)
            .unwrap()
            .item_id = "ghost_shirt".to_string();
        assert!(matches!(
            GameSession::from_save(content.clone(), bad_worn_item),
            Err(SaveError::UnknownItem(_))
        ));

        // 잘못된 underwear_uid (존재하지 않는 uid)
        let mut bad_underwear_uid = valid_save.clone();
        bad_underwear_uid.state.underwear_uid = Some(99_999);
        assert!(matches!(
            GameSession::from_save(content.clone(), bad_underwear_uid),
            Err(SaveError::InvalidUnderwearUid(99_999))
        ));

        // 잘못된 underwear_uid (들고 있는 다른 물건의 uid)
        let cap_uid = valid_save.state.player.inventory.carried()[0].uid;
        let mut cap_as_underwear = valid_save.clone();
        cap_as_underwear.state.underwear_uid = Some(cap_uid);
        assert!(matches!(
            GameSession::from_save(content.clone(), cap_as_underwear),
            Err(SaveError::InvalidUnderwearUid(_))
        ));

        // 잘못된 underwear_uid (속옷 슬롯이 비어 있는데 uid가 남아 있는 경우)
        let mut missing_worn_underwear = valid_save.clone();
        missing_worn_underwear
            .state
            .player
            .inventory
            .take_equipped(ItemSlot::Underwear);
        assert!(matches!(
            GameSession::from_save(content.clone(), missing_worn_underwear.clone()),
            Err(SaveError::InvalidUnderwearUid(_))
        ));

        // 속옷이 없고 underwear_uid도 None이면 정상 복원된다
        missing_worn_underwear.state.underwear_uid = None;
        assert!(GameSession::from_save(content, missing_worn_underwear).is_ok());
    }

    #[test]
    fn hospitalized_and_dead_sessions_round_trip() {
        let content = load_content();

        let hospitalized = find_emergency_session(GameStatus::Hospitalized);
        let hosp_json = hospitalized.to_save(10).to_json().unwrap();
        let mut hosp_loaded =
            GameSession::from_save(content.clone(), SaveFile::from_json(&hosp_json).unwrap())
                .unwrap();
        assert_eq!(hosp_loaded.view(), hospitalized.view());
        assert_eq!(hosp_loaded.status(), GameStatus::Hospitalized);
        assert!(matches!(
            hosp_loaded.travel("village_hall"),
            Err(SessionError::Hospitalized)
        ));
        hosp_loaded.discharge();
        assert_eq!(hosp_loaded.status(), GameStatus::Alive);

        let deceased = find_emergency_session(GameStatus::Deceased);
        let dead_json = deceased.to_save(20).to_json().unwrap();
        let mut dead_loaded =
            GameSession::from_save(content, SaveFile::from_json(&dead_json).unwrap()).unwrap();
        assert_eq!(dead_loaded.view(), deceased.view());
        assert_eq!(dead_loaded.status(), GameStatus::Deceased);
        assert!(matches!(
            dead_loaded.perform_action("rest_at_home"),
            Err(SessionError::Deceased)
        ));
    }

    #[test]
    fn storage_items_and_cash_round_trip() {
        let content = load_content();
        let mut session = GameSession::new(content.clone(), 606);
        session.location = "home".to_string();
        let cap = session
            .player
            .inventory
            .carried()
            .iter()
            .find(|row| row.item_id == "wool_cap")
            .unwrap()
            .uid;
        session.store_item(cap).unwrap();
        session.stash_cash(12_000).unwrap();

        let json = session.to_save(6_060_000).to_json().unwrap();
        let parsed = SaveFile::from_json(&json).unwrap();
        assert_eq!(parsed.version, 1);
        let loaded = GameSession::from_save(content, parsed).unwrap();
        assert_eq!(loaded.view(), session.view());
        assert_eq!(loaded.stored_cash_krw, 12_000);
        assert_eq!(loaded.storage_items.len(), 1);
        assert_eq!(loaded.storage_items[0].uid, cap);
    }

    #[test]
    fn phase5_shaped_save_without_storage_loads_empty() {
        let content = load_content();
        let session = GameSession::new(content.clone(), 607);
        let mut json_value: serde_json::Value =
            serde_json::from_str(&session.to_save(607).to_json().unwrap()).unwrap();
        // Phase 5 모양처럼 새 필드를 지운다. 버전은 그대로 1이다.
        json_value["state"]
            .as_object_mut()
            .unwrap()
            .remove("storage_items");
        json_value["state"]
            .as_object_mut()
            .unwrap()
            .remove("stored_cash_krw");
        let json = serde_json::to_string(&json_value).unwrap();
        let parsed = SaveFile::from_json(&json).unwrap();
        let loaded = GameSession::from_save(content, parsed).unwrap();
        assert!(loaded.storage_items.is_empty());
        assert_eq!(loaded.stored_cash_krw, 0);
        assert_eq!(loaded.view(), session.view());
    }

    #[test]
    fn save_rejects_bad_storage_uids_cash_and_unknown_items() {
        let content = load_content();
        let session = GameSession::new(content.clone(), 608);
        let valid = session.to_save(608);

        // 가방과 보관함에 같은 uid
        let mut duplicate = valid.clone();
        let carried_uid = duplicate.state.player.inventory.carried()[0].uid;
        duplicate
            .state
            .storage_items
            .push(crate::item::ItemInstance {
                uid: carried_uid,
                item_id: "ramyeon".to_string(),
                durability: 0,
            });
        assert!(matches!(
            GameSession::from_save(content.clone(), duplicate),
            Err(SaveError::DuplicateUid(_))
        ));

        // 보관함 uid가 다음 번호를 넘는다.
        let mut out_of_range = valid.clone();
        let next = out_of_range.state.player.inventory.next_uid();
        out_of_range
            .state
            .storage_items
            .push(crate::item::ItemInstance {
                uid: next + 10,
                item_id: "ramyeon".to_string(),
                durability: 0,
            });
        assert!(matches!(
            GameSession::from_save(content.clone(), out_of_range),
            Err(SaveError::StoredUidOutOfRange(_))
        ));

        // 보관함에 없는 아이템 id (uid는 유효하게 만든다).
        let mut maker = GameSession::new(content.clone(), 609);
        let free_uid = maker.player.inventory.add_carried("ramyeon", 0);
        maker.player.inventory.remove_carried(free_uid);
        let mut ghost = maker.to_save(609);
        ghost.state.storage_items.push(crate::item::ItemInstance {
            uid: free_uid,
            item_id: "ghost_snack".to_string(),
            durability: 0,
        });
        assert!(matches!(
            GameSession::from_save(content.clone(), ghost),
            Err(SaveError::UnknownItem(_))
        ));

        // 보관 현금 음수
        let mut negative = valid.clone();
        negative.state.stored_cash_krw = -100;
        assert!(matches!(
            GameSession::from_save(content.clone(), negative),
            Err(SaveError::NegativeStoredCash(_))
        ));

        // 수용량을 넘긴 보관함은 거부하지 않는다.
        let mut maker = GameSession::new(content.clone(), 610);
        let mut overfull = maker.to_save(610);
        for _ in 0..25 {
            let uid = maker.player.inventory.add_carried("ramyeon", 0);
            maker.player.inventory.remove_carried(uid);
            overfull
                .state
                .storage_items
                .push(crate::item::ItemInstance {
                    uid,
                    item_id: "ramyeon".to_string(),
                    durability: 0,
                });
        }
        overfull.state.player = maker.player.clone();
        overfull.state.underwear_uid = maker.underwear_uid;
        let loaded = GameSession::from_save(content, overfull).unwrap();
        assert_eq!(loaded.storage_items.len(), 25);
    }

    #[test]
    fn phase6_shaped_save_without_phase7_fields_loads_defaults() {
        let content = load_content();
        let session = GameSession::new(content.clone(), 611);
        let mut json_value: serde_json::Value =
            serde_json::from_str(&session.to_save(611).to_json().unwrap()).unwrap();
        // Phase 6 모양처럼 새 필드를 지운다. 버전은 그대로 1이다.
        let state = json_value["state"].as_object_mut().unwrap();
        state.remove("rhythm_hundredths");
        state.remove("fatigue_remainder");
        state.remove("night_away_minutes");
        json_value["state"]["player"]["vitals"]
            .as_object_mut()
            .unwrap()
            .remove("fatigue");
        let json = serde_json::to_string(&json_value).unwrap();
        let parsed = SaveFile::from_json(&json).unwrap();
        let loaded = GameSession::from_save(content, parsed).unwrap();
        assert_eq!(loaded.player.vitals.fatigue, 0);
        assert_eq!(loaded.rhythm_hundredths, 7500);
        assert_eq!(loaded.fatigue_remainder, 0);
        assert_eq!(loaded.night_away_minutes, 0);
        assert_eq!(loaded.view(), session.view());
    }

    #[test]
    fn save_rejects_bad_phase7_ranges() {
        let content = load_content();
        let session = GameSession::new(content.clone(), 612);
        let valid = session.to_save(612);

        for fatigue in [-1, 101] {
            let mut bad = valid.clone();
            bad.state.player.vitals.fatigue = fatigue;
            assert!(matches!(
                GameSession::from_save(content.clone(), bad),
                Err(SaveError::InvalidFatigue(_))
            ));
        }
        for rhythm in [-1, 10_001] {
            let mut bad = valid.clone();
            bad.state.rhythm_hundredths = rhythm;
            assert!(matches!(
                GameSession::from_save(content.clone(), bad),
                Err(SaveError::InvalidRhythm(_))
            ));
        }
        let mut bad_remainder = valid.clone();
        bad_remainder.state.fatigue_remainder = 100;
        assert!(matches!(
            GameSession::from_save(content.clone(), bad_remainder),
            Err(SaveError::InvalidFatigueRemainder(_))
        ));
        let mut full_with_remainder = valid.clone();
        full_with_remainder.state.player.vitals.fatigue = 100;
        full_with_remainder.state.fatigue_remainder = 5;
        assert!(matches!(
            GameSession::from_save(content.clone(), full_with_remainder),
            Err(SaveError::InvalidFatigueRemainder(_))
        ));

        // 낮 세이브에 부재 시간이 있으면 거부한다.
        let mut day_absence = valid.clone();
        day_absence.state.night_away_minutes = 5;
        assert!(matches!(
            GameSession::from_save(content.clone(), day_absence),
            Err(SaveError::InvalidNightAbsence(5))
        ));

        // 밤에는 흐른 밤 시간을 넘기면 거부한다.
        let mut night = GameSession::new(content.clone(), 613);
        night.clock = GameDateTime::new(2007, 3, 1, 23, 0).unwrap();
        night.location = "neighbor_house".to_string();
        // 18:10 일몰부터 23:00까지 290분이 흘렀다.
        let mut over = night.to_save(613);
        over.state.night_away_minutes = 291;
        assert!(matches!(
            GameSession::from_save(content.clone(), over),
            Err(SaveError::InvalidNightAbsence(291))
        ));
        let mut exact = night.to_save(614);
        exact.state.night_away_minutes = 290;
        assert!(GameSession::from_save(content, exact).is_ok());
    }

    #[test]
    fn midnight_save_restores_exactly_and_continues_rng() {
        let content = load_content();
        let mut session = GameSession::new(content.clone(), 615);
        session.clock = GameDateTime::new(2007, 3, 1, 23, 55).unwrap();
        session.location = "neighbor_house".to_string();
        session.travel("home").unwrap();
        session.perform_sleep(60).unwrap();
        assert!(session.night_away_minutes > 0);

        let json = session.to_save(615).to_json().unwrap();
        let mut loaded =
            GameSession::from_save(content, SaveFile::from_json(&json).unwrap()).unwrap();
        assert_eq!(loaded.view(), session.view());
        assert_eq!(loaded.rhythm_hundredths, session.rhythm_hundredths);
        assert_eq!(loaded.fatigue_remainder, session.fatigue_remainder);
        assert_eq!(loaded.night_away_minutes, session.night_away_minutes);

        // 복원 뒤 같은 명령을 내리면 주사위까지 똑같이 이어진다.
        loaded.perform_sleep(240).unwrap();
        session.perform_sleep(240).unwrap();
        assert_eq!(loaded.view(), session.view());
        assert_eq!(loaded.night_away_minutes, session.night_away_minutes);
        assert_eq!(loaded.storage_items, session.storage_items);
        assert_eq!(loaded.stored_cash_krw, session.stored_cash_krw);
    }

    #[test]
    fn save_load_around_sunrise_keeps_one_settlement() {
        let content = load_content();
        // 일출 1분 전 저장: 불러와도 정산은 양쪽에서 한 번씩 똑같이 난다.
        let mut before = GameSession::new(content.clone(), 616);
        before.clock = GameDateTime::new(2007, 3, 2, 6, 44).unwrap();
        before.night_away_minutes = 754;
        for _ in 0..2 {
            let uid = before.player.inventory.add_carried("wool_cap", 0);
            before.player.inventory.remove_carried(uid);
            before.storage_items.push(crate::item::ItemInstance {
                uid,
                item_id: "wool_cap".to_string(),
                durability: 0,
            });
        }
        before.stored_cash_krw = 10_000;
        let json = before.to_save(616).to_json().unwrap();
        let mut loaded =
            GameSession::from_save(content.clone(), SaveFile::from_json(&json).unwrap()).unwrap();
        // 불러오기 자체는 정산하지 않는다.
        assert_eq!(loaded.storage_items, before.storage_items);
        assert_eq!(loaded.stored_cash_krw, before.stored_cash_krw);
        assert_eq!(loaded.night_away_minutes, 754);

        loaded.perform_sleep(60).unwrap();
        before.perform_sleep(60).unwrap();
        assert_eq!(loaded.view(), before.view());
        assert_eq!(loaded.storage_items, before.storage_items);
        assert_eq!(loaded.stored_cash_krw, before.stored_cash_krw);
        assert_eq!(loaded.night_away_minutes, 0);
        assert_eq!(before.night_away_minutes, 0);

        // 일출 직후 저장도 그대로 복원된다.
        let json = before.to_save(617).to_json().unwrap();
        let after = GameSession::from_save(content, SaveFile::from_json(&json).unwrap()).unwrap();
        assert_eq!(after.view(), before.view());
    }

    #[test]
    fn weather_state_survives_save_and_continues_deterministically() {
        let content = load_content();
        let mut continuing = GameSession::new(content.clone(), 909);
        continuing.perform_sleep(480).unwrap();
        continuing.perform_sleep(240).unwrap();

        let json = continuing.to_save(9090).to_json().unwrap();
        let mut loaded =
            GameSession::from_save(content, SaveFile::from_json(&json).unwrap()).unwrap();
        assert_eq!(loaded.view(), continuing.view());
        assert_eq!(loaded.weather, continuing.weather);

        for _ in 0..3 {
            if continuing.status() == GameStatus::Hospitalized {
                continuing.discharge();
                loaded.discharge();
            }
            continuing.perform_sleep(120).unwrap();
            loaded.perform_sleep(120).unwrap();
            assert_eq!(loaded.view(), continuing.view());
            assert_eq!(loaded.weather, continuing.weather);
            assert_eq!(loaded.rng.state(), continuing.rng.state());
        }
    }

    #[test]
    fn view_and_save_do_not_consume_rng() {
        let content = load_content();
        let session = GameSession::new(content, 912);
        let before = session.rng.state();
        let _ = session.view();
        let save = session.to_save(9120);
        let _ = save.to_json().unwrap();
        assert_eq!(session.rng.state(), before);
    }

    #[test]
    fn old_weather_save_loads_without_a_temperature_jump() {
        let content = load_content();
        let session = GameSession::new(content.clone(), 910);
        let mut value: serde_json::Value =
            serde_json::from_str(&session.to_save(910).to_json().unwrap()).unwrap();
        // 예전 형식: 날씨 종류와 기준 기온만 있고 새 기온 상태 필드는 없다.
        value["state"]["weather"] = serde_json::json!({
            "kind": "rain",
            "base_temperature_c": 10
        });
        let json = serde_json::to_string(&value).unwrap();
        let parsed = SaveFile::from_json(&json).unwrap();
        assert_eq!(parsed.version, 1);
        let mut old = GameSession::from_save(content.clone(), parsed).unwrap();
        // 옛 표시 기온 10 + 7시 보정(-1) = 9°C가 그대로 이어진다.
        assert_eq!(old.view().weather.kind, crate::weather::WeatherKind::Rain);
        assert_eq!(old.view().weather.temperature_c, 9);
        assert!(old.weather.legacy_base_temperature_c.is_none());

        let resaved = old.to_save(911).to_json().unwrap();
        assert!(!resaved.contains("base_temperature_c"));
        let mut reloaded =
            GameSession::from_save(content, SaveFile::from_json(&resaved).unwrap()).unwrap();
        assert_eq!(reloaded.view(), old.view());
        old.perform_sleep(60).unwrap();
        reloaded.perform_sleep(60).unwrap();
        assert_eq!(old.view(), reloaded.view());
        assert_eq!(old.weather, reloaded.weather);
    }

    #[test]
    fn hidden_rhythm_stays_out_of_views_and_summaries() {
        let content = load_content();
        let mut session = GameSession::new(content, 617);
        session.rhythm_hundredths = 1234;
        session.perform_sleep(60).unwrap();
        let view_json = serde_json::to_string(&session.view()).unwrap();
        assert!(!view_json.contains("hythm"), "{view_json}");
        let save = session.to_save(617);
        let summary_json = serde_json::to_string(&save.summary).unwrap();
        assert!(!summary_json.contains("hythm"), "{summary_json}");
        // 간접 문구에 수치 보정이 적히지 않는다.
        for entry in &session.latest_events {
            assert!(!entry.text.contains("+3"), "{}", entry.text);
            assert!(!entry.text.contains("-5"), "{}", entry.text);
        }
    }

    #[test]
    fn old_save_without_difficulty_fields_loads_defaults() {
        let content = load_content();
        let session = GameSession::new(content.clone(), 618);
        let mut value: serde_json::Value =
            serde_json::from_str(&session.to_save(618).to_json().unwrap()).unwrap();
        {
            let state = value["state"].as_object_mut().unwrap();
            state.remove("temperature_damage_tick");
            state.remove("action_cooldowns");
            let player = value["state"]["player"].as_object_mut().unwrap();
            player.remove("muscle_xp");
            player.remove("skill_xp");
        }
        let json = serde_json::to_string(&value).unwrap();
        let parsed = SaveFile::from_json(&json).unwrap();
        assert_eq!(parsed.version, 1);
        let loaded = GameSession::from_save(content, parsed).unwrap();
        assert_eq!(loaded.player.muscle_xp, 0);
        assert!(loaded.player.skill_xp.is_empty());
        assert!(loaded.action_cooldowns.is_empty());
        assert_eq!(
            loaded.temperature_damage_tick,
            loaded.balance.condition.temperature_damage_minutes
        );
        assert_eq!(loaded.view(), session.view());
    }

    #[test]
    fn growth_xp_and_cooldowns_round_trip_and_continue_after_load() {
        let mut content = load_content();
        {
            let def = content
                .actions
                .iter_mut()
                .find(|definition| definition.id == "help_neighbor_chores")
                .unwrap();
            def.base_success_chance = 100;
            def.chance_modifiers.clear();
        }
        let mut session = GameSession::new(content.clone(), 620);
        session.minutes_until_weather_change = 10_000;
        session.location = "neighbor_house".to_string();
        session.clock = GameDateTime::new(2007, 3, 1, 10, 0).unwrap();
        session.perform_action("help_neighbor_chores").unwrap();
        session.player.muscle_xp = 4;
        session.player.skill_xp.insert("fishing".to_string(), 2);
        session.temperature_damage_tick = 17;

        let json = session.to_save(620).to_json().unwrap();
        let mut loaded =
            GameSession::from_save(content, SaveFile::from_json(&json).expect("세이브 해석"))
                .expect("복원");
        assert_eq!(loaded.player.muscle_xp, 4);
        assert_eq!(loaded.player.skill_xp.get("fishing"), Some(&2));
        assert_eq!(loaded.temperature_damage_tick, 17);
        assert_eq!(loaded.action_cooldowns, session.action_cooldowns);
        assert_eq!(loaded.view(), session.view());

        // 불러온 뒤에도 같은 날은 쿨다운이 걸려 있다.
        assert!(matches!(
            loaded.perform_action("help_neighbor_chores"),
            Err(SessionError::ActionCooldown { .. })
        ));
        loaded.clock = GameDateTime::new(2007, 3, 4, 10, 0).unwrap();
        let action = loaded
            .view()
            .actions
            .into_iter()
            .find(|action| action.id == "help_neighbor_chores")
            .unwrap();
        assert_eq!(action.blocked_reason, None);
    }

    #[test]
    fn old_skill_above_the_cap_is_kept_and_never_grows() {
        let content = load_content();
        let mut session = GameSession::new(content.clone(), 621);
        session.player.skills.insert("fishing".to_string(), 25);
        let json = session.to_save(621).to_json().unwrap();
        let parsed = SaveFile::from_json(&json).unwrap();
        let mut loaded = GameSession::from_save(content, parsed).unwrap();
        assert_eq!(loaded.player.skill("fishing"), 25);

        loaded.location = "breakwater".to_string();
        loaded.clock = GameDateTime::new(2007, 3, 1, 12, 0).unwrap();
        loaded.minutes_until_weather_change = 10_000;
        // 기술 상한이 관심사이므로 바다는 잔잔하게 둔다(폭풍이면 낚시가 막힌다).
        loaded.sea.current = crate::sea::SeaState::Calm;
        {
            let def = loaded
                .actions
                .iter_mut()
                .find(|definition| definition.id == "shore_fishing")
                .unwrap();
            def.base_success_chance = 100;
            def.chance_modifiers.clear();
        }
        loaded.perform_action("shore_fishing").unwrap();
        assert_eq!(loaded.player.skill("fishing"), 25);
    }

    #[test]
    fn save_rejects_negative_growth_xp_and_bad_temperature_damage_tick() {
        let content = load_content();
        let session = GameSession::new(content.clone(), 622);
        let valid = session.to_save(622);

        let mut bad_muscle = valid.clone();
        bad_muscle.state.player.muscle_xp = -1;
        assert!(matches!(
            GameSession::from_save(content.clone(), bad_muscle),
            Err(SaveError::InvalidMuscleXp(-1))
        ));

        let mut bad_skill = valid.clone();
        bad_skill
            .state
            .player
            .skill_xp
            .insert("fishing".to_string(), -2);
        assert!(matches!(
            GameSession::from_save(content.clone(), bad_skill),
            Err(SaveError::InvalidSkillXp { .. })
        ));

        for tick in [0, 24 * 60 + 1] {
            let mut bad_tick = valid.clone();
            bad_tick.state.temperature_damage_tick = tick;
            assert!(matches!(
                GameSession::from_save(content.clone(), bad_tick),
                Err(SaveError::InvalidTemperatureDamageTick(_))
            ));
        }

        // 밸런스의 체온 피해 주기가 짧아져도 옛 세이브는 현재 주기로 맞춰 불러온다.
        let mut shorter = content.clone();
        shorter.balance.condition.temperature_damage_minutes = 30;
        let mut old_valid = valid;
        old_valid.state.temperature_damage_tick = 60;
        old_valid.state.temperature_tick = 60;
        let loaded = GameSession::from_save(shorter, old_valid).unwrap();
        assert_eq!(loaded.temperature_damage_tick, 30);
        assert_eq!(
            loaded.temperature_tick,
            loaded.balance.condition.temperature_tick_minutes
        );
    }

    #[test]
    fn save_preserves_and_validates_diet_streak() {
        let content = load_content();
        let mut session = GameSession::new(content.clone(), 623);
        session.player.record_meal("cook_ramyeon");
        session.player.record_meal("cook_ramyeon");

        let save = session.to_save(623);
        let json = save.to_json().unwrap();
        let restored =
            GameSession::from_save(content.clone(), SaveFile::from_json(&json).unwrap()).unwrap();
        assert_eq!(
            restored.player.last_meal_id.as_deref(),
            Some("cook_ramyeon")
        );
        assert_eq!(restored.player.same_meal_streak, 2);

        let mut bad_none = save.clone();
        bad_none.state.player.last_meal_id = None;
        bad_none.state.player.same_meal_streak = 2;
        assert!(matches!(
            GameSession::from_save(content.clone(), bad_none),
            Err(SaveError::InvalidDietState)
        ));

        let mut bad_zero = save;
        bad_zero.state.player.same_meal_streak = 0;
        assert!(matches!(
            GameSession::from_save(content, bad_zero),
            Err(SaveError::InvalidDietState)
        ));
    }
}
