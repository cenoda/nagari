//! 사람과 에이전트가 읽기 쉬운 텍스트 형식 출력.

use std::fmt::Write as _;

use nagari_core::{GameView, VitalLevel};

/// `GameView`를 밀도 높은 텍스트 블록으로 정리한다.
pub fn render_view(view: &GameView) -> String {
    let mut out = String::new();

    let _ = writeln!(
        out,
        "=== 턴 {} | {} {} ({}, {}) | {} / {} ===",
        view.turn,
        view.date_text,
        view.time_text,
        view.season_label,
        view.daylight_label,
        view.sunrise_text,
        view.sunset_text,
    );
    let _ = writeln!(
        out,
        "날씨: {} {}°C | 바다: {} | 소지금: {}원 | 상태: {}",
        view.weather.label,
        view.weather.temperature_c,
        view.sea.label,
        format_krw(view.player.money_krw),
        view.status_label,
    );
    let _ = writeln!(out, "배: {}", view.boat.label);
    let _ = writeln!(
        out,
        "위치: {} > {} ({})",
        view.zone.name, view.location.name, view.location.id,
    );
    if !view.location.description.is_empty() {
        let _ = writeln!(out, "  {}", view.location.description);
    }

    // 주요 스탯
    let vitals: Vec<String> = view
        .player
        .vitals
        .iter()
        .map(|vital| {
            let tag = match vital.level {
                VitalLevel::Fine => "",
                VitalLevel::Caution => "[주의]",
                VitalLevel::Danger => "[위험]",
            };
            format!("{}:{}({}){tag}", vital.label, vital.condition, vital.value)
        })
        .collect();
    let _ = writeln!(out, "신체: {}", vitals.join(" | "));

    // 통장과 대출
    let finance = &view.finance;
    let mut money = vec![
        format!("통장 {}원", format_krw(finance.account_krw)),
        format!(
            "빚 {}원({})",
            format_krw(finance.debt_krw),
            finance.stage_label
        ),
    ];
    if finance.unpaid_krw > 0 {
        money.push(format!("밀린 돈 {}원", format_krw(finance.unpaid_krw)));
    }
    if let Some(next) = &finance.next_payment_text {
        money.push(format!("다음 상환 {next}"));
    }
    money.extend(finance.deadline_text.clone());
    money.push(format!("배: {}", finance.boat_text));
    money.extend(finance.credit_text.clone());
    let _ = writeln!(out, "수협: {}", money.join(" | "));
    if let Some(branch) = &finance.branch {
        let state = branch
            .closed_reason
            .as_deref()
            .unwrap_or("열림 (bank-deposit, bank-withdraw, repay <금액>)");
        let _ = writeln!(out, "창구: {state}");
    }
    if let Some(board) = &view.harbor_board {
        let _ = writeln!(
            out,
            "항구 게시판 ({}): {} | {} | {} | {}",
            board.sea_label,
            board.near_departure,
            board.open_departure,
            board.today_forecast,
            board.tomorrow_forecast,
        );
    }
    if let Some(ferry) = &view.ferry {
        let _ = writeln!(out, "여객선: {}", ferry.text);
    }
    if let Some(repair) = &view.repair {
        let mut parts = vec![
            format!("수리비 {}원", format_krw(repair.cost_krw)),
            format!("{}일", repair.repair_days),
            format!("{:02}:00-{:02}:00", repair.opens_hour, repair.closes_hour),
        ];
        if let Some(reason) = repair.closed_reason.as_deref() {
            parts.push(reason.to_string());
        }
        if let Some(reason) = repair.blocked_reason.as_deref() {
            parts.push(reason.to_string());
        }
        if repair.can_repair {
            parts.push("수리 가능 (repair)".to_string());
        }
        let _ = writeln!(out, "배 수리: {}", parts.join(" | "));
    }

    // 직전 턴 결과 및 변화
    if !view.latest_events.is_empty() {
        let _ = writeln!(out, "결과:");
        for entry in &view.latest_events {
            let _ = writeln!(out, "  [{}] {}", entry.time_text, entry.text);
        }
    }
    if !view.latest_changes.is_empty() {
        let changes: Vec<String> = view
            .latest_changes
            .iter()
            .map(|change| format!("{} {}", change.label, change.value))
            .collect();
        let _ = writeln!(out, "변화: {}", changes.join(", "));
    }

    // 이동 선택지
    if !view.exits.is_empty() {
        let _ = writeln!(out, "이동:");
        for exit in &view.exits {
            let env = if exit.outdoor { "야외" } else { "실내" };
            let time = if exit.estimated_minutes == exit.base_minutes {
                format!("{}분", exit.estimated_minutes)
            } else {
                format!("{}분(기본 {}분)", exit.estimated_minutes, exit.base_minutes)
            };
            let mut suffix = String::new();
            if let Some(fuel) = exit.fuel_cost_krw {
                suffix.push_str(&format!(" [유류비 {}원]", format_krw(fuel)));
            }
            if let Some(reason) = &exit.locked_reason {
                suffix.push_str(&format!(" [막힘: {reason}]"));
            }
            let _ = writeln!(
                out,
                "  - {} : {} ({time}, {env}){suffix}",
                exit.location_id, exit.name
            );
        }
    }

    // 행동 선택지
    if !view.actions.is_empty() {
        let _ = writeln!(out, "행동:");
        for action in &view.actions {
            let mut meta = Vec::new();
            meta.push(format!("{}분", action.estimated_minutes));
            if action.cost_krw > 0 {
                meta.push(format!("{}원", format_krw(action.cost_krw)));
            }
            meta.push(format!("{}%", action.success_chance));

            let mut flags = Vec::new();
            if !action.open {
                let reason = action.closed_reason.as_deref().unwrap_or("영업시간 외");
                flags.push(format!("[닫힘: {reason}]"));
            }
            if let Some(reason) = &action.blocked_reason {
                flags.push(format!("[잠김: {reason}]"));
            }
            if !action.can_afford {
                flags.push("[소지금 부족]".to_string());
            }

            let mut line = format!("  - {} : {} ({})", action.id, action.name, meta.join(", "));
            if let Some(ingredients) = &action.ingredients_text {
                let _ = write!(line, " [{ingredients}]");
            }
            if !flags.is_empty() {
                let _ = write!(line, " {}", flags.join(" "));
            }
            let _ = writeln!(out, "{line}");
        }
    }

    // 수면 선택지
    if !view.sleep_options.is_empty() {
        let min_h = view.sleep_options.first().map_or(1, |opt| opt.minutes / 60);
        let max_h = view.sleep_options.last().map_or(12, |opt| opt.minutes / 60);
        let _ = writeln!(out, "수면: {min_h}~{max_h}시간 (sleep <시간>)");
    }

    // 착용 장비
    let equipped: Vec<String> = view
        .equipped
        .iter()
        .map(|slot| {
            let key = slot.slot.key();
            if slot.uid.is_some() {
                match (slot.durability, slot.max_durability) {
                    (Some(cur), Some(max)) => {
                        format!("{}({key}):{}({cur}/{max})", slot.slot_label, slot.name)
                    }
                    _ => format!("{}({key}):{}", slot.slot_label, slot.name),
                }
            } else {
                format!("{}({key}):-", slot.slot_label)
            }
        })
        .collect();
    let _ = writeln!(out, "착용: {}", equipped.join(", "));

    // 소지품
    let _ = writeln!(out, "소지품 ({}/{}):", view.carry_count, view.carry_limit);
    if view.carried.is_empty() {
        let _ = writeln!(out, "  (없음)");
    } else {
        for item in &view.carried {
            let mut details = Vec::new();
            if let (Some(cur), Some(max)) = (item.durability, item.max_durability) {
                details.push(format!("내구 {cur}/{max}"));
            }
            if item.can_equip {
                details.push("착용가능".to_string());
            }
            if item.can_store {
                details.push("보관가능".to_string());
            }
            let count = if item.count > 1 {
                format!(" x{}", item.count)
            } else {
                String::new()
            };
            let suffix = if details.is_empty() {
                String::new()
            } else {
                format!(" [{}]", details.join(", "))
            };
            let _ = writeln!(out, "  - #{} {}{count}{suffix}", item.uid, item.name);
        }
    }

    // 보관함
    if let Some(storage) = &view.storage {
        let _ = writeln!(
            out,
            "보관함 '{}' ({}/{}, 현금 {}원):",
            storage.name,
            storage.count,
            storage.capacity,
            format_krw(storage.cash_krw),
        );
        if storage.items.is_empty() {
            let _ = writeln!(out, "  (없음)");
        } else {
            for item in &storage.items {
                let count = if item.count > 1 {
                    format!(" x{}", item.count)
                } else {
                    String::new()
                };
                let dur = match (item.durability, item.max_durability) {
                    (Some(cur), Some(max)) => format!(" [내구 {cur}/{max}]"),
                    _ => String::new(),
                };
                let _ = writeln!(out, "  - #{} {}{count}{dur}", item.uid, item.name);
            }
        }
    }

    out
}

/// 금액에 천 단위 쉼표를 붙인다.
pub fn format_krw(amount: i64) -> String {
    let sign = if amount < 0 { "-" } else { "" };
    let digits = amount.unsigned_abs().to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (idx, ch) in digits.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    let formatted: String = grouped.chars().rev().collect();
    format!("{sign}{formatted}")
}
