//! 바다 이동·배 수리 명령, 어획 굴림, 예보 문구와 바다 화면 값.
//!
//! 배 소유 여부는 `FinanceState.boat_owned`이 유일한 원본이다.
//! 바다로 나가는 길은 막힐 수 있어도 돌아오는 길은 언제나 열린다.

use serde::Serialize;

use crate::action::ActionDef;
use crate::sea::{BoatStatus, SeaState};

use super::text::format_krw;
use super::view::GameView;
use super::{GameSession, LogKind, SessionError};

/// 어선 선착장. 바다로 나가는 출발점이다.
const FISHING_DOCK: &str = "fishing_dock";
/// 앞바다. 선착장과 먼바다 사이에 있다.
const NEAR_SEA: &str = "near_sea";
/// 먼바다. 바다 구역의 끝이다.
const OPEN_SEA: &str = "open_sea";

/// 폭풍에 바다 일을 막을 때 보여 주는 문구.
const STORM_BLOCKED: &str = "파도가 너무 거세 작업을 할 수 없다";

/// 해상 이동 출항 판정. 유류비와 막힌 사유를 함께 둔다.
pub(super) struct SeaGate {
    /// 나갈 때 내는 유류비(원). 돌아올 때는 0이다.
    pub(super) fuel_krw: i64,
    /// 막혔으면 사유, 나갈 수 있으면 `None`.
    pub(super) block_reason: Option<String>,
}

impl GameSession {
    /// 배를 수리소에 맡긴다. 일시불이며 찾는 날 아침 9시에 끝난다.
    pub fn repair_boat(&mut self) -> Result<GameView, SessionError> {
        self.ensure_can_act()?;
        let at_shipyard = self
            .world
            .location(&self.location)
            .is_some_and(|def| def.boat_repair);
        if !at_shipyard {
            return Err(SessionError::NotAtShipyard);
        }
        if let Some(reason) = self.shipyard_closed_reason() {
            return Err(SessionError::ShipyardClosed { reason });
        }
        if !self.finance.boat_owned {
            return Err(SessionError::NoBoat);
        }
        match self.boat.status {
            BoatStatus::InRepair { .. } => return Err(SessionError::BoatInRepair),
            BoatStatus::Ready => return Err(SessionError::BoatAlreadyReady),
            BoatStatus::Broken => {}
        }
        let cost = self.sea_def.repair_cost_krw;
        if self.player.money_krw < cost {
            return Err(SessionError::NotEnoughCash {
                available: self.player.money_krw,
            });
        }

        let ready_on = self.clock.date().add_days(self.sea_def.repair_days);
        let minutes = self.sea_def.repair_handover_minutes;
        let before = self.capture_snapshot();
        self.latest_events.clear();
        self.turn += 1;
        self.player.money_krw -= cost;
        self.boat.status = BoatStatus::InRepair { ready_on };
        self.advance_minutes(minutes);
        self.push_log(
            LogKind::Action,
            format!(
                "배를 수리소에 맡겼다. 수리비 {}원, {} 09:00에 찾으러 오자.",
                format_krw(cost),
                ready_on.short_label()
            ),
        );
        self.check_emergency();
        self.latest_changes = self.build_changes(&before, minutes);
        Ok(self.view())
    }

    /// 수리소가 닫혀 있으면 안내 문구를 돌려준다.
    fn shipyard_closed_reason(&self) -> Option<String> {
        let def = &self.sea_def;
        let open = (def.shipyard_opens_hour..def.shipyard_closes_hour).contains(&self.clock.hour);
        (!open).then(|| {
            format!(
                "수리소는 {:02}:00부터 {:02}:00까지 연다",
                def.shipyard_opens_hour, def.shipyard_closes_hour
            )
        })
    }

    /// 매일 09:00에 끝난 배 수리를 완료한다. 배가 팔린 뒤에는 완료되지 않는다.
    pub(super) fn settle_boat_repair(&mut self) {
        if self.clock.minute_of_day() != 9 * 60 {
            return;
        }
        let BoatStatus::InRepair { ready_on } = self.boat.status else {
            return;
        };
        if self.clock.date() < ready_on || !self.finance.boat_owned {
            return;
        }
        self.boat.status = BoatStatus::Ready;
        self.push_log(
            LogKind::System,
            "배 수리가 끝났다. 이제 바다로 나갈 수 있다.".to_string(),
        );
    }

    /// 해상 이동 여부를 보고 출항 판정을 돌려준다. 해상 이동이 아니면 `None`.
    ///
    /// 나가는 길은 배·수리·바다 날씨·유류비를 따지고, 돌아오는 길은
    /// 날씨·소유와 관계없이 언제나 연다. 배가 바다에서 팔려도 돌아올 수 있다.
    pub(super) fn sea_gate(&self, from: &str, to: &str) -> Option<SeaGate> {
        let connection = self.world.connection(from, to)?;
        if !connection.sea_travel {
            return None;
        }
        if is_inbound_sea_leg(from, to) {
            return Some(SeaGate {
                fuel_krw: 0,
                block_reason: None,
            });
        }
        let fuel_krw = if to == OPEN_SEA {
            self.sea_def.fuel_cost_open_krw
        } else {
            self.sea_def.fuel_cost_near_krw
        };
        let block_reason = self.outbound_block_reason(to).or_else(|| {
            (self.player.money_krw < fuel_krw).then(|| "기름값이 모자란다".to_string())
        });
        Some(SeaGate {
            fuel_krw,
            block_reason,
        })
    }

    /// 나가는 길의 막힘 사유. 유류비는 따로 본다.
    fn outbound_block_reason(&self, to: &str) -> Option<String> {
        if !self.finance.boat_owned {
            return Some("배가 없어 출항할 수 없다".to_string());
        }
        match self.boat.status {
            BoatStatus::Broken => return Some("배가 고장 나 출항할 수 없다".to_string()),
            BoatStatus::InRepair { .. } => return Some("배를 수리하는 중이다".to_string()),
            BoatStatus::Ready => {}
        }
        let sea = self.sea.current;
        if to == OPEN_SEA {
            if !sea.open_sea_open() {
                return Some("너울이 거세 먼바다로 나갈 수 없다".to_string());
            }
        } else if !sea.near_sea_open() {
            return Some("파도가 거세 출항이 통제되었다".to_string());
        }
        None
    }

    /// 해상 이동이면 바다 날씨만큼 소요 시간을 늘린다.
    pub(super) fn sea_scaled_minutes(&self, sea_travel: bool, minutes: u32) -> u32 {
        if !sea_travel {
            return minutes;
        }
        let percent = self.sea_def.travel_penalty_percent(self.sea.current);
        let factor = (100 + percent).max(1) as u32;
        let scaled = u64::from(minutes) * u64::from(factor) / 100;
        u32::try_from(scaled).unwrap_or(u32::MAX).max(1)
    }

    /// 거친 바다에서 돌아올 때의 몸 상태 변화를 적용하고 기록에 남긴다.
    pub(super) fn apply_sea_return_hazard(&mut self) {
        let (hazard, text) = match self.sea.current {
            SeaState::Storm => (
                self.sea_def.storm_return,
                "폭풍우를 뚫고 겨우 돌아왔다. 죽을 고비를 넘겼다.",
            ),
            SeaState::Rough => (
                self.sea_def.rough_return,
                "높은 파도를 뚫고 돌아왔다. 몸이 욱신거린다.",
            ),
            _ => return,
        };
        self.player.vitals.stress += hazard.stress;
        self.player.vitals.pain += hazard.pain;
        self.player.vitals.health += hazard.health;
        self.player.vitals.clamp();
        self.push_log(LogKind::Danger, text.to_string());
    }

    /// 폭풍에 바다 일을 막을 때의 사유. 막지 않으면 `None`.
    pub(super) fn sea_blocked_reason(&self, definition: &ActionDef) -> Option<String> {
        if definition.sea_affected && self.sea.current == SeaState::Storm {
            Some(STORM_BLOCKED.to_string())
        } else {
            None
        }
    }

    /// 바다 날씨에 따른 성공 확률 보정(0 이하). 목록과 판정이 함께 쓴다.
    pub(super) fn sea_chance_adjustment(&self, definition: &ActionDef) -> i32 {
        if definition.sea_affected {
            -self.sea_def.fishing_penalty(self.sea.current)
        } else {
            0
        }
    }

    /// 거친 바다에서 바다 일을 실패했을 때의 추가 몸 상태 변화.
    pub(super) fn apply_sea_mishap(&mut self, definition: &ActionDef, success: bool) {
        if success || !definition.sea_affected {
            return;
        }
        let mishap = match self.sea.current {
            SeaState::Rough => Some(self.sea_def.rough_fail),
            SeaState::Choppy => Some(self.sea_def.choppy_fail),
            _ => None,
        };
        let Some(mishap) = mishap else {
            return;
        };
        self.player.vitals.stress += mishap.stress;
        self.player.vitals.pain += mishap.pain;
        self.player.vitals.clamp();
    }

    /// 성공한 행동의 어획 횟수를 굴리고 어획표를 그 횟수만큼 굴린다.
    /// 횟수가 하나로 정해져 있으면 횟수 주사위를 굴리지 않는다.
    pub(super) fn roll_catches(&mut self, definition: &ActionDef) -> Vec<String> {
        if definition.catch_table.is_empty() {
            return Vec::new();
        }
        let count = if definition.catch_count_max <= definition.catch_count_min {
            definition.catch_count_min
        } else {
            self.rng
                .roll_range(
                    definition.catch_count_min as i32,
                    definition.catch_count_max as i32,
                )
                .max(0) as u32
        };
        let weights = definition.catch_weights(&self.player);
        let all_zero = weights.iter().all(|weight| *weight == 0);
        (0..count)
            .filter_map(|_| {
                let index = if all_zero {
                    0
                } else {
                    self.rng.pick_weighted(&weights)
                };
                definition.catch_table.get(index).map(|row| row.id.clone())
            })
            .collect()
    }

    /// 잡은 고기를 가방에 넣고 기록 문구를 만든다.
    /// 한 마리일 때는 기존 문구를 그대로 쓰고, 여러 마리면 종별로 묶는다.
    pub(super) fn catch_notes(&mut self, catches: &[String]) -> Vec<String> {
        if catches.len() <= 1 {
            return catches
                .first()
                .map(|caught| {
                    let name = self.item_name(caught);
                    let (taken, _) = self.add_carried_up_to(caught, 1);
                    if taken > 0 {
                        vec![format!("{name} 한 마리를 낚았다.")]
                    } else {
                        vec![format!(
                            "{name} 한 마리를 낚았지만 가방이 가득 차 두고 왔다."
                        )]
                    }
                })
                .unwrap_or_default();
        }
        // 종별로 묶되 처음 잡힌 순서를 지킨다.
        let mut order: Vec<String> = Vec::new();
        for caught in catches {
            if !order.contains(caught) {
                order.push(caught.clone());
            }
        }
        let mut notes = Vec::new();
        for id in order {
            let total = catches.iter().filter(|caught| **caught == id).count() as u32;
            let (taken, left) = self.add_carried_up_to(&id, total);
            let name = self.item_name(&id);
            if taken > 0 {
                notes.push(format!("{name} {taken}마리를 낚았다."));
            }
            if left > 0 {
                notes.push(format!("가방이 가득 차 {name} {left}마리는 두고 왔다."));
            }
        }
        notes
    }

    /// 저장해 둔 예보 요약을 읽어 기록 문구 세 줄을 만든다. 다시 굴리지 않는다.
    pub(super) fn forecast_log_lines(&self) -> Vec<String> {
        let labels = ["오늘 남은 바다", "내일 바다", "모레 바다"];
        self.sea
            .forecast
            .iter()
            .zip(labels)
            .map(|(summary, day)| {
                let mut line = format!("{day}: {}.", summary.peak.label());
                if summary.precip_expected {
                    line.push_str(" 비나 눈이 올 수 있다.");
                }
                line
            })
            .collect()
    }

    /// 배 상태 한 줄. 왼쪽 열에 `배: …`로 보인다.
    pub(super) fn boat_label(&self) -> String {
        if !self.finance.boat_owned {
            return "없음".to_string();
        }
        match self.boat.status {
            BoatStatus::Broken => "고장".to_string(),
            BoatStatus::InRepair { ready_on } => {
                format!("수리 중 ({}/{} 완료)", ready_on.month, ready_on.day)
            }
            BoatStatus::Ready => "출항 가능".to_string(),
        }
    }

    pub(super) fn sea_view(&self) -> SeaView {
        SeaView {
            kind: self.sea.current,
            label: self.sea.current.label().to_string(),
        }
    }

    pub(super) fn boat_view(&self) -> BoatView {
        BoatView {
            label: self.boat_label(),
        }
    }

    /// 수리소 화면 값. 수리소가 있는 곳에서만 `Some`이다.
    pub(super) fn repair_view(&self, can_act: bool) -> Option<RepairView> {
        let at_shipyard = self
            .world
            .location(&self.location)
            .is_some_and(|def| def.boat_repair);
        if !at_shipyard {
            return None;
        }
        let def = &self.sea_def;
        let closed_reason = self.shipyard_closed_reason();
        let blocked_reason = if !self.finance.boat_owned {
            Some("배가 없다".to_string())
        } else {
            match self.boat.status {
                BoatStatus::InRepair { .. } => Some("수리가 진행 중이다".to_string()),
                BoatStatus::Ready => Some("배는 이미 수리되었다".to_string()),
                BoatStatus::Broken if self.player.money_krw < def.repair_cost_krw => {
                    Some("돈이 모자란다".to_string())
                }
                BoatStatus::Broken => None,
            }
        };
        Some(RepairView {
            cost_krw: def.repair_cost_krw,
            repair_days: def.repair_days,
            handover_minutes: def.repair_handover_minutes,
            opens_hour: def.shipyard_opens_hour,
            closes_hour: def.shipyard_closes_hour,
            open: closed_reason.is_none(),
            closed_reason,
            can_repair: can_act
                && blocked_reason.is_none()
                && self.shipyard_closed_reason().is_none(),
            blocked_reason,
        })
    }

    /// 항구 날씨 게시판 화면 값. 게시판이 있는 곳에서만 `Some`이다.
    pub(super) fn harbor_board_view(&self) -> Option<HarborBoardView> {
        let at_board = self
            .world
            .location(&self.location)
            .is_some_and(|def| def.weather_board);
        if !at_board {
            return None;
        }
        let sea = self.sea.current;
        let near = if sea.near_sea_open() {
            "앞바다 출항 가능"
        } else {
            "앞바다 출항 통제"
        };
        let open = if sea.open_sea_open() {
            "먼바다 출항 가능"
        } else {
            "먼바다 출항 통제"
        };
        Some(HarborBoardView {
            sea_label: sea.label().to_string(),
            near_departure: near.to_string(),
            open_departure: open.to_string(),
            today_forecast: format!("오늘 남은 바다: {}", self.sea.forecast[0].peak.label()),
            tomorrow_forecast: format!("내일 바다: {}", self.sea.forecast[1].peak.label()),
        })
    }

    /// 여객선 결항 안내 화면 값. 여객선 부두에서만 `Some`이다.
    pub(super) fn ferry_view(&self) -> Option<FerryView> {
        let at_pier = self
            .world
            .location(&self.location)
            .is_some_and(|def| def.ferry_pier);
        if !at_pier {
            return None;
        }
        let cancelled = self.sea.current.ferry_cancelled();
        Some(FerryView {
            cancelled,
            text: if cancelled {
                "여객선 풍랑으로 결항".to_string()
            } else {
                "여객선 정상 운항".to_string()
            },
        })
    }
}

/// 바다에서 항구 쪽으로 돌아오는 길인지. 돌아오는 길은 언제나 열린다.
pub(super) fn is_inbound_sea_leg(from: &str, to: &str) -> bool {
    (from == OPEN_SEA && to == NEAR_SEA) || (from == NEAR_SEA && to == FISHING_DOCK)
}

/// 바다 날씨 표시. 상단 줄에 날씨와 함께 보인다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeaView {
    pub kind: SeaState,
    pub label: String,
}

/// 배 상태 표시. 왼쪽 열에 `배: …` 한 줄로 보인다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BoatView {
    pub label: String,
}

/// 배 수리 화면 값. 수리소에서만 보인다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairView {
    pub cost_krw: i64,
    pub repair_days: u32,
    pub handover_minutes: u32,
    pub opens_hour: u32,
    pub closes_hour: u32,
    pub open: bool,
    pub closed_reason: Option<String>,
    pub can_repair: bool,
    pub blocked_reason: Option<String>,
}

/// 항구 날씨 게시판 화면 값.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarborBoardView {
    pub sea_label: String,
    pub near_departure: String,
    pub open_departure: String,
    pub today_forecast: String,
    pub tomorrow_forecast: String,
}

/// 여객선 결항 안내 화면 값.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FerryView {
    pub cancelled: bool,
    pub text: String,
}
