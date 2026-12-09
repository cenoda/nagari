//! 게임 세션: 턴 실행, 시간 진행, 상태 스냅숏.

use std::collections::BTreeMap;
use std::fmt;

use serde::Serialize;

use crate::action::{self, ActionDef, ActionOutcome};
use crate::content::Content;
use crate::player::{Player, VITAL_KINDS, VitalKind, VitalLevel};
use crate::rng::CoreRng;
use crate::time::GameDateTime;
use crate::weather::{WEATHER_INTERVAL_MINUTES, Weather, WeatherKind};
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
/// 체온 쾌적도가 50으로 돌아오는 주기(분).
pub const TEMPERATURE_TICK_MINUTES: u32 = 60;
/// 이 배고픔 이상이면 체력이 줄어든다.
pub const STARVATION_HUNGER: i32 = 80;
/// 굶주림으로 체력이 줄어드는 주기(분).
pub const STARVATION_HEALTH_TICK_MINUTES: u32 = 60;
/// 체력 0에서 살아남을 기본 확률(%).
pub const SURVIVAL_CHANCE_PERCENT: i32 = 60;
/// 보건소 이송 직후 체력.
pub const HOSPITAL_RECOVERY_HEALTH: i32 = 20;

/// 게임 진행 상태.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
                write!(f, "지금 장소({location})에서는 '{action}'을(를) 할 수 없다")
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
        }
    }
}

impl std::error::Error for SessionError {}

/// 로그 종류.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LogKind {
    System,
    Travel,
    Action,
    Weather,
    Danger,
}

/// 직전 변화의 시각적 성격.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeTone {
    Positive,
    Negative,
    Neutral,
}

/// 세션 내부 로그 한 줄.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LogEntry {
    turn: u32,
    time_text: String,
    text: String,
    kind: LogKind,
}

/// 직전 명령 전후를 비교하기 위한 스냅숏.
struct TurnSnapshot {
    status: GameStatus,
    location: String,
    weather_kind: WeatherKind,
    player: Player,
}

/// 게임 세션 전체.
pub struct GameSession {
    world: World,
    actions: Vec<ActionDef>,
    player: Player,
    clock: GameDateTime,
    turn: u32,
    weather: Weather,
    minutes_until_weather_change: u32,
    rng: CoreRng,
    status: GameStatus,
    location: String,
    log: Vec<LogEntry>,
    latest_events: Vec<LogEntry>,
    latest_changes: Vec<ChangeView>,
    hunger_tick: u32,
    stress_tick: u32,
    pain_tick: u32,
    temperature_tick: u32,
    starvation_tick: u32,
}

impl GameSession {
    /// 기본 시작 시각으로 새 게임을 만든다.
    pub fn new(content: Content, seed: u64) -> Self {
        Self::with_start(content, seed, GameDateTime::start())
    }

    /// 시작 시각을 지정해 새 게임을 만든다.
    pub fn with_start(content: Content, seed: u64, start: GameDateTime) -> Self {
        let Content { world, actions } = content;
        let mut rng = CoreRng::from_seed(seed);
        let weather = Weather::generate(&mut rng, start.season(), start.hour);
        let location = world.start_location().to_string();
        let location_name = world
            .location(&location)
            .map(|def| def.name.clone())
            .unwrap_or_else(|| location.clone());

        let mut session = Self {
            world,
            actions,
            player: Player::starter(),
            clock: start,
            turn: 0,
            weather,
            minutes_until_weather_change: WEATHER_INTERVAL_MINUTES,
            rng,
            status: GameStatus::Alive,
            location,
            log: Vec::new(),
            latest_events: Vec::new(),
            latest_changes: Vec::new(),
            hunger_tick: HUNGER_TICK_MINUTES,
            stress_tick: STRESS_TICK_MINUTES,
            pain_tick: PAIN_RECOVERY_MINUTES,
            temperature_tick: TEMPERATURE_TICK_MINUTES,
            starvation_tick: STARVATION_HEALTH_TICK_MINUTES,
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
            session.weather.ambient_temperature_c(session.clock.hour)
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
                .map(|definition| ActionView {
                    id: definition.id.clone(),
                    name: definition.name.clone(),
                    description: definition.description.clone(),
                    cost_krw: definition.cost_krw,
                    can_afford: self.player.money_krw >= definition.cost_krw,
                    base_minutes: definition.base_minutes,
                    estimated_minutes: action::modified_minutes(
                        definition.base_minutes,
                        definition.outdoor,
                        self.weather.kind,
                        &self.player.vitals,
                    ),
                    success_chance: action::success_chance(definition, &self.player),
                })
                .collect()
        } else {
            Vec::new()
        };

        let log_start = self.log.len().saturating_sub(VIEW_LOG_LIMIT);
        GameView {
            date_text: self.clock.date_label(),
            time_text: self.clock.time_label(),
            season_label: self.clock.season().label().to_string(),
            turn: self.turn,
            status: self.status,
            status_label: self.status.description().to_string(),
            weather: WeatherView {
                kind: self.weather.kind,
                label: self.weather.kind.label().to_string(),
                temperature_c: self.weather.ambient_temperature_c(self.clock.hour),
            },
            zone,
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
            latest_events: self.latest_events.iter().map(LogEntry::to_view).collect(),
            latest_changes: self.latest_changes.clone(),
            log: self.log[log_start..]
                .iter()
                .map(LogEntry::to_view)
                .collect(),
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
        self.advance_minutes(minutes);
        self.location = target_location_id.to_string();
        self.push_log(
            LogKind::Travel,
            format!("{origin_name}에서 {destination_name}까지 {minutes}분 걸어 이동했다."),
        );
        self.check_emergency();
        self.latest_changes = self.build_changes(&before, minutes);
        Ok(self.view())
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
        let chance = action::success_chance(&definition, &self.player);
        let dice = self.rng.roll_percent(chance);
        let outcome = if dice.success {
            &definition.success
        } else {
            &definition.failure
        };
        let text = format!(
            "{} — 성공 확률 {}%, 판정 {} ({}). {}",
            definition.name,
            dice.chance,
            dice.roll,
            if dice.success { "성공" } else { "실패" },
            outcome.message
        );

        let before = self.capture_snapshot();
        self.latest_events.clear();
        self.turn += 1;
        self.player.money_krw -= definition.cost_krw;
        self.apply_outcome(outcome);
        self.advance_minutes(minutes);
        self.push_log(LogKind::Action, text);
        self.check_emergency();
        self.latest_changes = self.build_changes(&before, minutes);
        Ok(self.view())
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

    fn location_name(&self, location_id: &str) -> String {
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

    fn apply_outcome(&mut self, outcome: &ActionOutcome) {
        let vitals = &mut self.player.vitals;
        vitals.health += outcome.health;
        vitals.hunger += outcome.hunger;
        vitals.temperature += outcome.temperature;
        vitals.stress += outcome.stress;
        vitals.pain += outcome.pain;
        vitals.clamp();

        self.player.money_krw = (self.player.money_krw + outcome.money_krw).max(0);
        self.player.muscle = (self.player.muscle + outcome.muscle).clamp(0, 100);
        if let Some(gain) = &outcome.skill_gain {
            let skill = self.player.skills.entry(gain.id.clone()).or_insert(0);
            *skill = (*skill + gain.amount).max(0);
        }
    }

    fn advance_minutes(&mut self, minutes: u32) {
        for _ in 0..minutes {
            self.clock.advance_minutes(1);
            self.tick_weather();
            self.tick_vitals();
        }
    }

    fn tick_weather(&mut self) {
        self.minutes_until_weather_change = self.minutes_until_weather_change.saturating_sub(1);
        if self.minutes_until_weather_change > 0 {
            return;
        }
        self.weather = Weather::generate(&mut self.rng, self.clock.season(), self.clock.hour);
        self.minutes_until_weather_change = WEATHER_INTERVAL_MINUTES;
        let text = format!(
            "날씨가 바뀌었다: {}, 기온 {}°C.",
            self.weather.kind.label(),
            self.weather.ambient_temperature_c(self.clock.hour)
        );
        self.push_log(LogKind::Weather, text);
    }

    fn tick_vitals(&mut self) {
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

        if self.player.vitals.temperature == 50 {
            self.temperature_tick = TEMPERATURE_TICK_MINUTES;
        } else {
            self.temperature_tick = self.temperature_tick.saturating_sub(1);
            if self.temperature_tick == 0 {
                self.temperature_tick = TEMPERATURE_TICK_MINUTES;
                if self.player.vitals.temperature < 50 {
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

        self.player.vitals.clamp();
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
                    "쓰러졌다. {place}(으)로 옮겨졌다. 생존 판정 {}%, 판정 {}.",
                    dice.chance, dice.roll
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
        _ => id,
    }
}

/// 화면에 전달하는 전체 상태.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameView {
    pub date_text: String,
    pub time_text: String,
    pub season_label: String,
    pub turn: u32,
    pub status: GameStatus,
    pub status_label: String,
    pub weather: WeatherView,
    pub zone: ZoneView,
    pub location: LocationView,
    pub player: PlayerView,
    pub exits: Vec<ExitView>,
    pub actions: Vec<ActionView>,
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
    pub base_minutes: u32,
    pub estimated_minutes: u32,
    pub success_chance: i32,
}

/// 직전 명령으로 바뀐 항목 하나.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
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

        assert_eq!(views_a, views_b);
        assert!(views_a.len() > 1);
    }

    #[test]
    fn travel_uses_rain_penalty_for_outdoor_routes() {
        let mut session = session(7);
        session.weather = Weather {
            kind: WeatherKind::Rain,
            base_temperature_c: 10,
        };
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
}
