//! 세션 표시용 한글 조사·숫자·동사 포매팅.

use crate::item::ItemSlot;

pub(super) fn format_signed(delta: i32) -> String {
    if delta > 0 {
        format!("+{delta}")
    } else {
        delta.to_string()
    }
}

pub(super) fn format_signed_krw(delta: i64) -> String {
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

pub(super) fn skill_label(id: &str) -> &str {
    match id {
        "fishing" => "어업",
        "farming" => "농업",
        "repair" => "수리",
        "nursing" => "간호",
        "cooking" => "요리",
        _ => id,
    }
}

/// 금액을 쉼표로 묶는다. 예: 10000 → `10,000`.
pub(super) fn format_krw(amount: i64) -> String {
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
pub(super) fn hangul_jongseong(name: &str) -> Option<u32> {
    let last = name.chars().last()?;
    let code = last as u32;
    if !(0xAC00..=0xD7A3).contains(&code) {
        return None;
    }
    Some((code - 0xAC00) % 28)
}

/// 목적격 조사. 받침이 있으면 `을`, 없으면 `를`.
pub(super) fn object_particle(name: &str) -> &'static str {
    match hangul_jongseong(name) {
        Some(0) => "를",
        Some(_) => "을",
        None => "을(를)",
    }
}

/// 보조사. 받침이 있으면 `은`, 없으면 `는`.
pub(super) fn topic_particle(name: &str) -> &'static str {
    match hangul_jongseong(name) {
        Some(0) => "는",
        Some(_) => "은",
        None => "은(는)",
    }
}

/// 주격 조사. 받침이 있으면 `이`, 없으면 `가`.
pub(super) fn subject_particle(name: &str) -> &'static str {
    match hangul_jongseong(name) {
        Some(0) => "가",
        Some(_) => "이",
        None => "이(가)",
    }
}

/// 방향 조사. 받침이 없거나 `ㄹ` 받침이면 `로`, 그 외 받침이 있으면 `으로`.
pub(super) fn direction_particle(name: &str) -> &'static str {
    match hangul_jongseong(name) {
        Some(0 | 8) => "로",
        Some(_) => "으로",
        None => "(으)로",
    }
}

/// 슬롯에 맞는 착용 동사.
pub(super) fn equip_verb(slot: ItemSlot) -> &'static str {
    match slot {
        ItemSlot::Hat => "쓰고 나섰다",
        ItemSlot::Socks | ItemSlot::Shoes => "신었다",
        ItemSlot::Bag => "멨다",
        ItemSlot::Tool => "챙겨 들었다",
        ItemSlot::Coat | ItemSlot::Top | ItemSlot::Bottom | ItemSlot::Underwear => "입었다",
    }
}
