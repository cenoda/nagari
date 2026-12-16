//! 착용·해제·집 보관함·속옷 보급 로직.

use crate::item::{ITEM_SLOTS, ItemDef, ItemSlot};

use super::text::{equip_verb, format_krw, object_particle};
use super::view::GameView;
use super::{
    EQUIP_MINUTES, GameSession, HALL_SUPPLY_ITEM, HALL_SUPPLY_LOCATION, LogKind, STORAGE_MINUTES,
    SessionError, UNDERWEAR_WEAR_MINUTES,
};

impl GameSession {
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
    pub(super) fn storage_info(&self) -> Result<(String, u32), SessionError> {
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
    pub(super) fn is_worn_uid(&self, uid: u64) -> bool {
        ITEM_SLOTS
            .into_iter()
            .any(|slot| self.player.inventory.equipped_uid(slot) == Some(uid))
    }

    /// 보관함에 든 특정 아이템의 개수.
    pub(super) fn stored_count(&self, item_id: &str) -> u32 {
        u32::try_from(
            self.storage_items
                .iter()
                .filter(|instance| instance.item_id == item_id)
                .count(),
        )
        .unwrap_or(u32::MAX)
    }

    /// 보관함이 있는 장소에 서 있는지.
    pub(super) fn at_storage_location(&self) -> bool {
        self.world
            .storage_location()
            .is_some_and(|def| def.id == self.location)
    }

    /// 보관함에 한 칸이라도 남았는지. 보관함이 없으면 거짓이다.
    pub(super) fn storage_has_room(&self) -> bool {
        let Some(location) = self.world.storage_location() else {
            return false;
        };
        let Some(storage) = &location.storage else {
            return false;
        };
        let count = u32::try_from(self.storage_items.len()).unwrap_or(u32::MAX);
        count < storage.capacity
    }

    /// 들고 있는 특정 아이템의 개수. 착용한 물건은 세지 않는다.
    pub(super) fn carried_count(&self, item_id: &str) -> u32 {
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

    pub(super) fn item_name(&self, item_id: &str) -> String {
        self.items
            .get(item_id)
            .map_or_else(|| item_id.to_string(), |def| def.name.clone())
    }

    /// 슬롯을 바꾼 뒤의 소지 한도. 가방 슬롯이면 새 가방(또는 가방 없음) 기준으로 다시 센다.
    pub(super) fn carry_limit_after(&self, slot: ItemSlot, incoming: Option<&ItemDef>) -> u32 {
        if slot != ItemSlot::Bag {
            return self.player.inventory.carry_limit(&self.items);
        }
        self.items
            .carry_limit()
            .saturating_add(incoming.map_or(0, |def| def.capacity))
    }

    /// 슬롯에 `incoming`을 입거나(`Some`) 벗었을 때(`None`) 들고 있는 개수가 한도 안에 드는지.
    /// 가방이 아닌 물건을 입는 일은 들고 있는 개수를 늘리지 않으므로 늘 허용한다.
    pub(super) fn carry_fits_after(&self, slot: ItemSlot, incoming: Option<&ItemDef>) -> bool {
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

    /// 착용 중인 속옷을 최대 내구도로 되돌린다. 입고 있지 않으면 아무 일도 없다.
    pub(super) fn restore_worn_underwear(&mut self) -> bool {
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
    pub(super) fn wear_carried_underwear(&mut self) -> bool {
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
    pub(super) fn supply_hall_underwear(&mut self) {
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
}
