//! 이동·행동·수면 실행과 확률·재료·쿨다운 판정.

use crate::action::{self, ActionDef, ActionOutcome};
use crate::player::{
    PAIN_CAUTION_THRESHOLD, PAIN_DANGER_THRESHOLD, STRESS_CAUTION_THRESHOLD,
    STRESS_DANGER_THRESHOLD, TEMPERATURE_CAUTION_HIGH, TEMPERATURE_CAUTION_LOW,
    TEMPERATURE_DANGER_HIGH, TEMPERATURE_DANGER_LOW,
};

use super::view::{GameView, SleepOptionView};
use super::{
    BLOCKED_BAG_FULL, FATIGUE_HEAVY_THRESHOLD, GameSession, LogKind, RHYTHM_LOW_END,
    SLEEP_BASE_LATENCY, SLEEP_DAY_LATENCY, SLEEP_MAX_HOURS, SLEEP_MIN_HOURS, SLEEP_RESTED_FATIGUE,
    SLEEP_RESTED_LATENCY, SessionError, condition_flavor, fatigue_penalty, rhythm_band,
};

impl GameSession {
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
        let gate = self.sea_gate(&self.location, target_location_id);
        if let Some(reason) = gate.as_ref().and_then(|gate| gate.block_reason.clone()) {
            return Err(SessionError::SeaBlocked { reason });
        }

        let minutes = action::modified_minutes(
            connection.base_minutes,
            connection.outdoor,
            self.weather.kind,
            &self.player.vitals,
        );
        let minutes = self.sea_scaled_minutes(connection.sea_travel, minutes);
        let origin_name = self.location_name(&self.location);
        let destination_name = self.location_name(target_location_id);

        let before = self.capture_snapshot();
        self.latest_events.clear();
        self.turn += 1;
        let from = self.location.clone();
        if let Some(gate) = &gate {
            self.player.money_krw -= gate.fuel_krw;
        }
        self.walking_outdoors = connection.outdoor;
        self.traveling = true;
        self.advance_minutes(minutes);
        self.traveling = false;
        self.walking_outdoors = false;
        self.location = target_location_id.to_string();
        let how = if connection.sea_travel {
            "배로 이동했다"
        } else {
            "걸어 이동했다"
        };
        self.push_log(
            LogKind::Travel,
            format!("{origin_name}에서 {destination_name}까지 {minutes}분 {how}."),
        );
        if connection.sea_travel && super::sea::is_inbound_sea_leg(&from, target_location_id) {
            self.apply_sea_return_hazard();
        }
        self.supply_hall_underwear();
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
        if !definition.is_open_at(self.clock.hour) {
            let reason = definition
                .closed_reason(self.clock.hour)
                .unwrap_or_default();
            return Err(SessionError::ActionClosed {
                action: definition.name,
                reason,
            });
        }
        if let Some(reason) = self.sea_blocked_reason(&definition) {
            return Err(SessionError::SeaBlocked { reason });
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
        let chance = action::success_chance_adjusted(
            &definition,
            &self.player,
            self.condition_adjustment(&definition),
        );
        let dice = self.rng.roll_percent(chance);
        let outcome = if dice.success {
            &definition.success
        } else {
            &definition.failure
        };
        let catches = if dice.success {
            self.roll_catches(&definition)
        } else {
            Vec::new()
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
        let mut notes = self.apply_outcome(&definition.id, outcome);
        self.apply_sea_mishap(&definition, dice.success);
        notes.extend(self.catch_notes(&catches));
        if !definition.broadcast_windows.is_empty() {
            notes.extend(self.forecast_log_lines());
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

    /// 생체리듬·피로·몸 상태·바다 날씨에 따른 판정 보정 합계. 목록과 판정이 함께 쓴다.
    /// 감소 폭은 `balance.json`의 최대치를 넘지 않는다.
    pub(super) fn condition_adjustment(&self, definition: &ActionDef) -> i32 {
        let total = self.body_condition_penalty()
            + rhythm_band(self.rhythm_hundredths).check_points
            + fatigue_penalty(self.player.vitals.fatigue)
            + self.sea_chance_adjustment(definition);
        total.max(-self.balance.condition.max_penalty)
    }

    /// 스트레스·고통·체온 구간에 따른 성공 확률 감소(<0).
    pub(super) fn body_condition_penalty(&self) -> i32 {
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
    pub(super) fn cooldown_reason(&self, definition: &ActionDef) -> Option<String> {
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
    pub(super) fn has_required_items(&self, definition: &ActionDef) -> bool {
        match &definition.requires_item {
            Some(requirement) => self.carried_count(&requirement.id) >= requirement.count,
            None => true,
        }
    }

    /// 핵심(`key`) 재료가 모두 모였는지. 핵심 재료가 모자라면 목록에서 뺀다.
    pub(super) fn has_key_ingredients(&self, definition: &ActionDef) -> bool {
        definition
            .ingredients
            .iter()
            .filter(|row| row.key)
            .all(|row| self.ingredient_available(&row.id) >= row.count)
    }

    /// 재료 안내 문구. 재료가 없으면 `None`.
    pub(super) fn ingredients_text(&self, definition: &ActionDef) -> Option<String> {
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
    pub(super) fn missing_ingredients_text(&self, definition: &ActionDef) -> Option<String> {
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

    /// 목록에 잠금 사유를 붙인다. 폭풍이 먼저고, 다음이 쿨다운·재료 부족·가방 자리다.
    pub(super) fn blocked_reason(&self, definition: &ActionDef) -> Option<String> {
        if let Some(reason) = self.sea_blocked_reason(definition) {
            return Some(reason);
        }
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
    pub(super) fn success_grants_fit(&self, definition: &ActionDef) -> bool {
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
    pub(super) fn ingredient_available(&self, item_id: &str) -> u32 {
        let mut count = self.carried_count(item_id);
        if self.at_storage_location() {
            count = count.saturating_add(self.stored_count(item_id));
        }
        count
    }

    /// 보관함은 보관 장소에 있을 때만 쓴다(`ingredient_available`과 같은 기준).
    /// 재료를 가방과 보관함에서 가장 낮은 uid부터 뺀다. 성공·실패 모두 부른다.
    pub(super) fn consume_ingredients(&mut self, definition: &ActionDef) {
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

    pub(super) fn apply_outcome(
        &mut self,
        action_id: &str,
        outcome: &ActionOutcome,
    ) -> Vec<String> {
        let mut notes = Vec::new();
        let mut hunger_delta = outcome.hunger;
        let mut extra_stress = 0;

        if outcome.hunger < 0 {
            let streak = self.player.record_meal(action_id);
            let repeats = i32::try_from(streak.saturating_sub(1)).unwrap_or(i32::MAX);
            if repeats > 0 {
                let diet = self.balance.diet;
                let satiety_percent = (100 - repeats.saturating_mul(diet.satiety_drop_percent))
                    .max(diet.min_satiety_percent);
                hunger_delta = -(((-outcome.hunger) * satiety_percent) / 100);
                extra_stress = repeats
                    .saturating_mul(diet.stress_per_repeat)
                    .min(diet.max_stress_penalty);
                if hunger_delta != outcome.hunger || extra_stress > 0 {
                    let message = if repeats == 1 {
                        "또 같은 음식이라 조금 물린다."
                    } else {
                        "연달아 같은 음식만 먹었더니 물려서 속이 더부룩하다."
                    };
                    notes.push(message.to_string());
                }
            }
        }

        let vitals = &mut self.player.vitals;
        vitals.health += outcome.health;
        vitals.hunger += hunger_delta;
        vitals.temperature += outcome.temperature;
        vitals.stress += outcome.stress + extra_stress;
        vitals.pain += outcome.pain;
        vitals.clamp();

        self.player.money_krw = (self.player.money_krw + outcome.money_krw).max(0);
        let growth = self.balance.growth;
        self.player.gain_muscle_xp(outcome.muscle, &growth);
        if let Some(gain) = &outcome.skill_gain {
            self.player.gain_skill_xp(&gain.id, gain.amount, &growth);
        }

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
    pub(super) fn consume_items(&mut self, item_id: &str, count: u32) {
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
    pub(super) fn add_carried_up_to(&mut self, item_id: &str, count: u32) -> (u32, u32) {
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
    pub(super) fn grant_items(&mut self, item_id: &str, count: u32) -> Vec<String> {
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
}

/// 허용된 수면 시간(1~12시간, 1시간 단위)인지 검사한다.
fn is_valid_sleep_minutes(minutes: u32) -> bool {
    (SLEEP_MIN_HOURS * 60..=SLEEP_MAX_HOURS * 60).contains(&minutes) && minutes.is_multiple_of(60)
}

/// 수면 선택지(1~12시간). 예상 수면 시간이나 숨은 수치는 내보내지 않는다.
pub(super) fn sleep_options() -> Vec<SleepOptionView> {
    (SLEEP_MIN_HOURS..=SLEEP_MAX_HOURS)
        .map(|hours| SleepOptionView {
            minutes: hours * 60,
            label: format!("{hours}시간"),
        })
        .collect()
}
