//! 게임 세션의 화면 표시용 DTO와 스냅숏 조립.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::action;
use crate::item::{ITEM_SLOTS, ItemSlot};
use crate::player::{PlayerGender, VITAL_KINDS, VitalKind, VitalLevel};
use crate::time::minute_label;
use crate::weather::WeatherKind;
use crate::world::MapPosition;

use super::actions::sleep_options;
use super::banking::FinanceView;
use super::sea::{BoatView, FerryView, HarborBoardView, RepairView, SeaView};
use super::text::{format_signed, format_signed_krw, skill_label};
use super::{ChangeTone, GameSession, GameStatus, LogEntry, LogKind, TurnSnapshot, VIEW_LOG_LIMIT};

impl GameSession {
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
                .map(|(target, connection)| {
                    let gate = self.sea_gate(&self.location, &target.id);
                    let estimated = self.sea_scaled_minutes(
                        connection.sea_travel,
                        action::modified_minutes(
                            connection.base_minutes,
                            connection.outdoor,
                            self.weather.kind,
                            &self.player.vitals,
                        ),
                    );
                    ExitView {
                        location_id: target.id.clone(),
                        name: target.name.clone(),
                        zone_name: self
                            .world
                            .zone(&target.zone_id)
                            .map_or_else(String::new, |zone| zone.name.clone()),
                        map: target.map,
                        base_minutes: connection.base_minutes,
                        estimated_minutes: estimated,
                        outdoor: connection.outdoor,
                        locked_reason: gate.as_ref().and_then(|gate| gate.block_reason.clone()),
                        fuel_cost_krw: gate
                            .as_ref()
                            .and_then(|gate| (gate.fuel_krw > 0).then_some(gate.fuel_krw)),
                    }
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
                        self.condition_adjustment(definition),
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
        let finance = self.finance_view(can_act);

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
            sea: self.sea_view(),
            boat: self.boat_view(),
            repair: self.repair_view(can_act),
            harbor_board: self.harbor_board_view(),
            ferry: self.ferry_view(),
            zone,
            zones,
            location,
            player: PlayerView {
                gender: self.player.gender,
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
            finance,
            latest_events: self.latest_events.iter().map(LogEntry::to_view).collect(),
            latest_changes: self.latest_changes.clone(),
            log: self.log[log_start..]
                .iter()
                .map(LogEntry::to_view)
                .collect(),
        }
    }

    /// 슬롯 한 칸의 표시 상태.
    pub(super) fn slot_view(&self, slot: ItemSlot, can_act: bool) -> SlotView {
        let Some(instance) = self.player.inventory.equipped(slot) else {
            return SlotView {
                slot,
                slot_label: slot.label().to_string(),
                item_id: None,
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
            item_id: Some(instance.item_id.clone()),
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

    /// 보관함 표시. 보관 장소가 아니면 `None`.
    pub(super) fn storage_view(&self, can_act: bool) -> Option<StorageView> {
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

    pub(super) fn build_changes(
        &self,
        before: &TurnSnapshot,
        elapsed_minutes: u32,
    ) -> Vec<ChangeView> {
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

        for (label, delta, more_is_better) in [
            ("통장", self.finance.account_krw - before.account_krw, true),
            (
                "남은 빚",
                self.finance.payoff_krw() - before.debt_krw,
                false,
            ),
        ] {
            if delta != 0 {
                changes.push(ChangeView {
                    label: label.to_string(),
                    value: format_signed_krw(delta),
                    tone: if (delta > 0) == more_is_better {
                        ChangeTone::Positive
                    } else {
                        ChangeTone::Negative
                    },
                });
            }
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
    pub sea: SeaView,
    pub boat: BoatView,
    /// 배 수리. 수리소가 있는 곳에서만 값이 있다.
    pub repair: Option<RepairView>,
    /// 항구 날씨 게시판. 게시판이 있는 곳에서만 값이 있다.
    pub harbor_board: Option<HarborBoardView>,
    /// 여객선 결항 안내. 여객선 부두에서만 값이 있다.
    pub ferry: Option<FerryView>,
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
    /// 수협 통장과 배 대출.
    pub finance: FinanceView,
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
    pub gender: PlayerGender,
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
    /// 출항 통제 같은 잠금 사유. 막히지 않으면 `null`이다.
    pub locked_reason: Option<String>,
    /// 출항 유류비(원). 해상 이동이 아니면 `null`이다.
    pub fuel_cost_krw: Option<i64>,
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
    /// 착용한 물건 id. 비어 있으면 `None`이다.
    pub item_id: Option<String>,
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
