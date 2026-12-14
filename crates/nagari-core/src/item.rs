//! 아이템 정의, 소지품 인스턴스, 아홉 개의 착용 슬롯.
//!
//! 소지품은 겹치지 않는 인스턴스 단위로 다룬다. `uid`는 세션 카운터에서 나오며
//! 난수를 쓰지 않으므로 같은 시드·같은 명령 순서면 항상 같은 값이 나온다.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// 착용 슬롯. 의복 7개와 장비 2개를 합친 아홉 칸이다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ItemSlot {
    Hat,
    Coat,
    Top,
    Bottom,
    Underwear,
    Socks,
    Shoes,
    Tool,
    Bag,
}

/// 화면에 보여 주는 슬롯 순서.
pub const ITEM_SLOTS: [ItemSlot; 9] = [
    ItemSlot::Hat,
    ItemSlot::Coat,
    ItemSlot::Top,
    ItemSlot::Bottom,
    ItemSlot::Underwear,
    ItemSlot::Socks,
    ItemSlot::Shoes,
    ItemSlot::Tool,
    ItemSlot::Bag,
];

impl ItemSlot {
    /// 화면 표시용 한국어 이름.
    pub const fn label(self) -> &'static str {
        match self {
            ItemSlot::Hat => "모자",
            ItemSlot::Coat => "외투",
            ItemSlot::Top => "상의",
            ItemSlot::Bottom => "하의",
            ItemSlot::Underwear => "속옷",
            ItemSlot::Socks => "양말",
            ItemSlot::Shoes => "신발",
            ItemSlot::Tool => "손도구",
            ItemSlot::Bag => "가방",
        }
    }

    /// 데이터에 쓰는 키. 예: `underwear`
    pub const fn key(self) -> &'static str {
        match self {
            ItemSlot::Hat => "hat",
            ItemSlot::Coat => "coat",
            ItemSlot::Top => "top",
            ItemSlot::Bottom => "bottom",
            ItemSlot::Underwear => "underwear",
            ItemSlot::Socks => "socks",
            ItemSlot::Shoes => "shoes",
            ItemSlot::Tool => "tool",
            ItemSlot::Bag => "bag",
        }
    }

    /// 데이터 키를 해석한다. 형식이 잘못되면 `None`.
    pub fn parse(key: &str) -> Option<Self> {
        ITEM_SLOTS.into_iter().find(|slot| slot.key() == key)
    }

    /// 슬롯 배열에서의 위치.
    pub const fn index(self) -> usize {
        match self {
            ItemSlot::Hat => 0,
            ItemSlot::Coat => 1,
            ItemSlot::Top => 2,
            ItemSlot::Bottom => 3,
            ItemSlot::Underwear => 4,
            ItemSlot::Socks => 5,
            ItemSlot::Shoes => 6,
            ItemSlot::Tool => 7,
            ItemSlot::Bag => 8,
        }
    }

    /// 슬롯이 비었을 때 보여 줄 문구.
    pub fn empty_label(self) -> String {
        format!("{} 없음", self.label())
    }
}

/// 콘텐츠의 아이템 정의.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ItemDef {
    pub id: String,
    pub name: String,
    pub description: String,
    /// 착용 슬롯. 슬롯이 없으면 들고만 다닐 수 있다.
    #[serde(default)]
    pub slot: Option<ItemSlot>,
    /// 보온 수치. 의복이 아니면 0.
    #[serde(default)]
    pub warmth: i32,
    /// 가방이 늘려 주는 소지 한도. 가방이 아니면 0.
    #[serde(default)]
    pub capacity: u32,
    /// 속옷 최대 내구도. 속옷이 아니면 0.
    #[serde(default)]
    pub max_durability: u32,
}

impl ItemDef {
    /// 새 인스턴스가 가지는 내구도.
    pub const fn initial_durability(&self) -> u32 {
        match self.slot {
            Some(ItemSlot::Underwear) => self.max_durability,
            _ => 0,
        }
    }

    /// 내구도를 표시하는 물건인지.
    pub const fn has_durability(&self) -> bool {
        self.max_durability > 0
    }
}

/// 게임을 시작할 때 챙기는 물건 한 줄.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct StarterItem {
    pub id: String,
    /// 참이면 해당 슬롯에 착용한 채로 시작한다.
    #[serde(default)]
    pub equipped: bool,
}

/// 검증된 아이템 목록과 시작 소지품.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Items {
    definitions: BTreeMap<String, ItemDef>,
    starter: Vec<StarterItem>,
    carry_limit: u32,
}

impl Items {
    /// 아이템·시작 소지품을 검증하고 만든다.
    pub fn new(
        defs: Vec<ItemDef>,
        starter: Vec<StarterItem>,
        carry_limit: u32,
    ) -> Result<Self, String> {
        let mut definitions = BTreeMap::new();
        for def in defs {
            if def.id.trim().is_empty() {
                return Err("아이템 id가 비어 있다".to_string());
            }
            let id = def.id.clone();
            if definitions.insert(id.clone(), def).is_some() {
                return Err(format!("중복된 아이템 id: {id}"));
            }
        }

        for def in definitions.values() {
            match def.slot {
                Some(ItemSlot::Bag) if def.capacity < 1 => {
                    return Err(format!(
                        "가방 '{}'의 수용량이 1 미만이다: {}",
                        def.id, def.capacity
                    ));
                }
                Some(ItemSlot::Underwear) if def.max_durability < 1 => {
                    return Err(format!(
                        "속옷 '{}'의 최대 내구도가 1 미만이다: {}",
                        def.id, def.max_durability
                    ));
                }
                _ => {}
            }
        }

        let mut equipped_slots = BTreeSet::new();
        for row in &starter {
            let Some(def) = definitions.get(&row.id) else {
                return Err(format!("시작 소지품에 없는 아이템 id가 있다: {}", row.id));
            };
            if !row.equipped {
                continue;
            }
            let Some(slot) = def.slot else {
                return Err(format!(
                    "시작 소지품 '{}'은(는) 슬롯이 없어 착용할 수 없다",
                    row.id
                ));
            };
            if !equipped_slots.insert(slot) {
                return Err(format!(
                    "시작 소지품에서 같은 슬롯({})을 두 번 착용했다",
                    slot.key()
                ));
            }
        }

        if !equipped_slots.contains(&ItemSlot::Underwear) {
            return Err("시작 소지품에 착용한 속옷이 없다".to_string());
        }

        Ok(Self {
            definitions,
            starter,
            carry_limit,
        })
    }

    /// id로 아이템 정의를 찾는다.
    pub fn get(&self, id: &str) -> Option<&ItemDef> {
        self.definitions.get(id)
    }

    /// 가방 없이 들 수 있는 개수.
    pub const fn carry_limit(&self) -> u32 {
        self.carry_limit
    }

    /// 시작 소지품 목록.
    pub fn starter(&self) -> &[StarterItem] {
        &self.starter
    }

    /// 전체 아이템 정의.
    pub fn defs(&self) -> impl Iterator<Item = &ItemDef> {
        self.definitions.values()
    }
}

/// 소지품 한 개. 겹치지 않는 인스턴스다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemInstance {
    /// 세션 카운터에서 나온 고유 번호.
    pub uid: u64,
    pub item_id: String,
    /// 내구도. 내구도가 없는 물건은 0이다.
    pub durability: u32,
}

/// 들고 있는 물건과 아홉 슬롯에 착용한 물건.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    carried: Vec<ItemInstance>,
    equipped: [Option<ItemInstance>; 9],
    next_uid: u64,
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            carried: Vec::new(),
            equipped: std::array::from_fn(|_| None),
            next_uid: 1,
        }
    }
}

impl Inventory {
    /// 시작 소지품으로 채운 소지품.
    pub fn from_starter(items: &Items) -> Self {
        let mut inventory = Self::default();
        for row in items.starter() {
            let Some(def) = items.get(&row.id) else {
                continue;
            };
            let durability = def.initial_durability();
            match (row.equipped, def.slot) {
                (true, Some(slot)) => {
                    inventory.add_worn(slot, &row.id, durability);
                }
                _ => {
                    inventory.add_carried(&row.id, durability);
                }
            }
        }
        inventory
    }

    /// 들고 있는 물건들.
    pub fn carried(&self) -> &[ItemInstance] {
        &self.carried
    }

    /// 들고 있는 개수.
    pub fn carried_len(&self) -> usize {
        self.carried.len()
    }

    /// 다음에 매길 uid. 보관함 검증에 쓴다.
    pub(crate) fn next_uid(&self) -> u64 {
        self.next_uid
    }

    /// 슬롯에 착용한 물건.
    pub fn equipped(&self, slot: ItemSlot) -> Option<&ItemInstance> {
        self.equipped[slot.index()].as_ref()
    }

    /// 슬롯에 착용한 물건을 고칠 수 있게 돌려준다.
    pub fn equipped_mut(&mut self, slot: ItemSlot) -> Option<&mut ItemInstance> {
        self.equipped[slot.index()].as_mut()
    }

    /// 슬롯에 착용한 물건의 uid.
    pub fn equipped_uid(&self, slot: ItemSlot) -> Option<u64> {
        self.equipped(slot).map(|instance| instance.uid)
    }

    /// uid로 들고 있는 물건을 찾는다.
    pub fn carried_instance(&self, uid: u64) -> Option<&ItemInstance> {
        self.carried.iter().find(|instance| instance.uid == uid)
    }

    /// 새 물건을 들고 있는 목록에 넣는다. uid를 돌려준다.
    pub fn add_carried(&mut self, item_id: &str, durability: u32) -> u64 {
        let instance = self.create(item_id, durability);
        let uid = instance.uid;
        self.carried.push(instance);
        uid
    }

    /// 새 물건을 슬롯에 착용한 채로 넣는다. uid를 돌려준다.
    pub fn add_worn(&mut self, slot: ItemSlot, item_id: &str, durability: u32) -> u64 {
        let instance = self.create(item_id, durability);
        let uid = instance.uid;
        let previous = self.equipped[slot.index()].replace(instance);
        if let Some(previous) = previous {
            self.carried.push(previous);
        }
        uid
    }

    /// 이미 만든 인스턴스를 들고 있는 목록에 넣는다.
    pub fn add_carried_instance(&mut self, instance: ItemInstance) {
        self.carried.push(instance);
    }

    /// 들고 있는 물건을 목록에서 뺀다.
    pub fn remove_carried(&mut self, uid: u64) -> Option<ItemInstance> {
        let index = self
            .carried
            .iter()
            .position(|instance| instance.uid == uid)?;
        Some(self.carried.remove(index))
    }

    /// 슬롯에 물건을 착용하고, 그 자리에 있던 물건을 돌려준다.
    pub fn place_equipped(
        &mut self,
        slot: ItemSlot,
        instance: ItemInstance,
    ) -> Option<ItemInstance> {
        self.equipped[slot.index()].replace(instance)
    }

    /// 슬롯에서 물건을 뺀다.
    pub fn take_equipped(&mut self, slot: ItemSlot) -> Option<ItemInstance> {
        self.equipped[slot.index()].take()
    }

    /// 착용한 의복의 보온 합계. 가방과 손도구는 0으로 들어 있다.
    pub fn warmth_sum(&self, items: &Items) -> i32 {
        self.equipped
            .iter()
            .flatten()
            .map(|instance| items.get(&instance.item_id).map_or(0, |def| def.warmth))
            .sum()
    }

    /// 착용한 가방이 늘려 주는 소지 한도.
    pub fn bag_capacity(&self, items: &Items) -> u32 {
        self.equipped[ItemSlot::Bag.index()]
            .as_ref()
            .and_then(|instance| items.get(&instance.item_id))
            .map_or(0, |def| def.capacity)
    }

    /// 지금 적용되는 소지 한도.
    pub fn carry_limit(&self, items: &Items) -> u32 {
        items.carry_limit().saturating_add(self.bag_capacity(items))
    }

    /// 착용했거나 들고 있는 특정 아이템이 있는지.
    pub fn owns(&self, item_id: &str) -> bool {
        self.carried
            .iter()
            .chain(self.equipped.iter().flatten())
            .any(|instance| instance.item_id == item_id)
    }

    /// 조건에 맞는 아이템을 하나라도 착용했거나 들고 있는지.
    pub fn owns_any(&self, mut matches: impl FnMut(&str) -> bool) -> bool {
        self.carried
            .iter()
            .chain(self.equipped.iter().flatten())
            .any(|instance| matches(&instance.item_id))
    }

    fn create(&mut self, item_id: &str, durability: u32) -> ItemInstance {
        let uid = self.next_uid;
        self.next_uid += 1;
        ItemInstance {
            uid,
            item_id: item_id.to_string(),
            durability,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Items {
        Items::new(
            vec![
                ItemDef {
                    id: "shirt".to_string(),
                    name: "셔츠".to_string(),
                    description: String::new(),
                    slot: Some(ItemSlot::Top),
                    warmth: 4,
                    capacity: 0,
                    max_durability: 0,
                },
                ItemDef {
                    id: "bag".to_string(),
                    name: "가방".to_string(),
                    description: String::new(),
                    slot: Some(ItemSlot::Bag),
                    warmth: 0,
                    capacity: 4,
                    max_durability: 0,
                },
                ItemDef {
                    id: "underwear".to_string(),
                    name: "속옷".to_string(),
                    description: String::new(),
                    slot: Some(ItemSlot::Underwear),
                    warmth: 1,
                    capacity: 0,
                    max_durability: 10,
                },
                ItemDef {
                    id: "rope".to_string(),
                    name: "밧줄".to_string(),
                    description: String::new(),
                    slot: None,
                    warmth: 0,
                    capacity: 0,
                    max_durability: 0,
                },
            ],
            vec![
                StarterItem {
                    id: "shirt".to_string(),
                    equipped: true,
                },
                StarterItem {
                    id: "underwear".to_string(),
                    equipped: true,
                },
                StarterItem {
                    id: "bag".to_string(),
                    equipped: true,
                },
                StarterItem {
                    id: "rope".to_string(),
                    equipped: false,
                },
            ],
            6,
        )
        .expect("검증을 통과해야 한다")
    }

    #[test]
    fn starter_without_worn_underwear_is_rejected() {
        let underwear = ItemDef {
            id: "underwear".to_string(),
            name: "속옷".to_string(),
            description: String::new(),
            slot: Some(ItemSlot::Underwear),
            warmth: 1,
            capacity: 0,
            max_durability: 10,
        };
        let starter = vec![StarterItem {
            id: "underwear".to_string(),
            equipped: false,
        }];
        assert!(Items::new(vec![underwear], starter, 6).is_err());
    }

    #[test]
    fn slot_keys_round_trip() {
        for slot in ITEM_SLOTS {
            assert_eq!(ItemSlot::parse(slot.key()), Some(slot));
            assert!(!slot.label().is_empty());
            assert!(!slot.empty_label().is_empty());
        }
        assert_eq!(ItemSlot::parse("gloves"), None);
    }

    #[test]
    fn starter_fills_slots_and_carried_list() {
        let inventory = Inventory::from_starter(&items());
        assert_eq!(inventory.equipped_uid(ItemSlot::Top), Some(1));
        assert_eq!(inventory.equipped_uid(ItemSlot::Underwear), Some(2));
        assert_eq!(inventory.equipped_uid(ItemSlot::Bag), Some(3));
        assert_eq!(inventory.carried().len(), 1);
        assert_eq!(inventory.carried()[0].uid, 4);
        assert_eq!(inventory.carried()[0].item_id, "rope");
        // 속옷은 최대 내구도로 시작한다.
        assert_eq!(
            inventory.carried()[0].durability,
            0,
            "내구도가 없는 물건은 0이다"
        );
        assert_eq!(
            inventory.equipped(ItemSlot::Underwear).unwrap().durability,
            10
        );
    }

    #[test]
    fn owned_instances_are_counted_once_and_limits_add_up() {
        let items = items();
        let mut inventory = Inventory::from_starter(&items);
        assert_eq!(inventory.carry_limit(&items), 6 + 4);
        assert_eq!(inventory.warmth_sum(&items), 5);

        let uid = inventory.add_carried("shirt", 0);
        assert_eq!(inventory.carried_len(), 2);
        assert!(inventory.owns("shirt"));

        let shirt = inventory.remove_carried(uid).unwrap();
        assert_eq!(shirt.uid, uid);
        assert_eq!(inventory.carried_len(), 1);

        let bag = inventory.take_equipped(ItemSlot::Bag).unwrap();
        assert_eq!(inventory.carry_limit(&items), 6);
        inventory.carried.push(bag);
        assert_eq!(inventory.carried_len(), 2);
    }

    #[test]
    fn swapping_a_slot_returns_the_previous_item() {
        let items = items();
        let mut inventory = Inventory::from_starter(&items);
        let previous_uid = inventory.equipped_uid(ItemSlot::Top).unwrap();
        let uid = inventory.add_carried("shirt", 0);
        let shirt = inventory.remove_carried(uid).unwrap();
        let displaced = inventory.place_equipped(ItemSlot::Top, shirt).unwrap();
        assert_eq!(displaced.uid, previous_uid);
        assert_eq!(inventory.equipped_uid(ItemSlot::Top), Some(uid));
        // 밀려난 물건은 부르는 쪽이 다시 가방에 넣는다.
        assert_eq!(inventory.carried_len(), 1);
        inventory.add_carried_instance(displaced);
        assert_eq!(inventory.carried_len(), 2);
    }
}
