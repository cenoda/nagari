//! 분 단위 시간 진행: 날씨, 몸 상태, 체온, 생체리듬, 속옷 내구도, 밤 도난, 위급 이송.

use crate::item::ItemSlot;
use crate::player::{TEMPERATURE_DANGER_HIGH, TEMPERATURE_DANGER_LOW};
use crate::weather::{WEATHER_INTERVAL_MINUTES, WeatherKind};

use super::text::{direction_particle, format_krw};
use super::{
    FATIGUE_UNITS_PER_POINT, GameSession, GameStatus, HOSPITAL_RECOVERY_HEALTH,
    HUNGER_TICK_MINUTES, LogKind, PAIN_RECOVERY_MINUTES, RHYTHM_MAX,
    STARVATION_HEALTH_TICK_MINUTES, STARVATION_HUNGER, STRESS_TICK_MINUTES,
    SURVIVAL_CHANCE_PERCENT, UNDERWEAR_WEAR_MINUTES, rhythm_band,
};

impl GameSession {
    /// 현재 표시 기온(정수 °C).
    pub(super) fn ambient_temperature_c(&self) -> i16 {
        self.weather
            .ambient_temperature_c(&self.climate, &self.clock)
    }

    /// 지금 장소와 날씨·복장에 따른 체온 쾌적 목표.
    pub(super) fn comfort_target(&self) -> i32 {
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
        // 여기까지 왔으면 노출 상태다. 해안·바다 장소는 바다 날씨만큼 더 춥다.
        if self
            .world
            .location(&self.location)
            .is_some_and(|def| def.coastal || def.sea)
        {
            target -= self.sea_def.wind_chill(self.sea.current);
        }
        target.clamp(0, 100)
    }

    /// 깨어 있는 채로 분을 보낸다. 이동·행동·착용·보관 이동에 쓴다.
    pub(super) fn advance_minutes(&mut self, minutes: u32) {
        for _ in 0..minutes {
            self.tick_minute(false, 0);
        }
    }

    /// 1분을 보낸다. 구간 [t, t+1)의 낮·밤은 t 기준으로 정한 뒤 시계를
    /// 밀고 날씨·기존 스탯·생리·부재를 순서대로 처리한 뒤 도난·금융·배 수리를 차례로 정산한다.
    pub(super) fn tick_minute(&mut self, asleep: bool, sleep_recovery_rate: u32) {
        let night = self.solar.is_night(&self.clock);
        let traveling = self.traveling;
        self.clock.advance_minutes(1);
        self.tick_weather();
        self.tick_vitals();
        self.tick_physiology(night, asleep, sleep_recovery_rate);
        self.tick_absence(night, traveling);
        self.settle_theft_if_sunrise();
        self.tick_finance();
        self.settle_boat_repair();
    }

    /// 생체리듬과 피로를 1분치 바꾼다. 낮·밤은 분이 시작되던 때 기준이다.
    ///
    /// 깨어 있을 때의 피로 증가는 분 시작 때의 생체리듬 구간으로 정하고,
    /// 잘 때의 회복 속도는 수면 명령 시작 때 정한 값을 그대로 쓴다.
    pub(super) fn tick_physiology(&mut self, night: bool, asleep: bool, sleep_recovery_rate: u32) {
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
    pub(super) fn tick_absence(&mut self, night: bool, traveling: bool) {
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
    pub(super) fn settle_theft_if_sunrise(&mut self) {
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

    pub(super) fn tick_weather(&mut self) {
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
        // 바다는 날씨와 같은 칸에 맞춰 바뀐다. 자정에는 바뀐 칸부터 예보를 다시 정한다.
        let sea_changed =
            self.sea
                .advance_slot(&mut self.rng, &self.sea_def, &self.clock, self.weather.kind);
        if self.clock.hour == 0 && self.clock.minute == 0 {
            self.sea.refresh_forecast(
                &mut self.rng,
                &self.sea_def,
                &self.climate,
                &self.clock,
                &self.weather,
            );
        }
        if sea_changed {
            let text = format!("바다 날씨가 바뀌었다: {}.", self.sea.current.label());
            self.push_log(LogKind::Weather, text);
        }
    }

    pub(super) fn tick_vitals(&mut self) {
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
    pub(super) fn tick_underwear(&mut self) {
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
    pub(super) fn check_emergency(&mut self) {
        if self.status != GameStatus::Alive || self.player.vitals.health > 0 {
            return;
        }

        let was_at_sea = self
            .world
            .location(&self.location)
            .is_some_and(|def| def.sea);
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
        if was_at_sea {
            self.push_log(
                LogKind::System,
                "이웃이 빈 배를 어선 선착장까지 끌고 와 주었다.".to_string(),
            );
        }
    }
}
