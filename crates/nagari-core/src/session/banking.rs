//! 수협 창구 명령, 대출 사건의 기록·스트레스, 금융 화면 값.

use serde::Serialize;

use crate::finance::{FinanceDef, FinanceEvent, LoanStage};
use crate::player::VitalLevel;
use crate::time::{Date, minute_label};

use super::text::format_krw;
use super::view::GameView;
use super::{GameSession, LogKind, SessionError};

impl GameSession {
    /// 들고 있는 현금을 통장에 넣는다.
    pub fn bank_deposit(&mut self, amount: i64) -> Result<GameView, SessionError> {
        self.ensure_bank_open()?;
        self.ensure_wallet_covers(amount)?;
        Ok(self.run_bank_command(|session| {
            session.player.money_krw -= amount;
            session.finance.account_krw += amount;
            session.push_log(
                LogKind::Action,
                format!("창구에서 통장에 {}원을 넣었다.", format_krw(amount)),
            );
        }))
    }

    /// 통장에서 현금을 찾는다.
    pub fn bank_withdraw(&mut self, amount: i64) -> Result<GameView, SessionError> {
        self.ensure_bank_open()?;
        if amount < 1 {
            return Err(SessionError::InvalidCashAmount { amount });
        }
        if amount > self.finance.account_krw {
            return Err(SessionError::NotEnoughAccount {
                available: self.finance.account_krw,
            });
        }
        Ok(self.run_bank_command(|session| {
            session.finance.account_krw -= amount;
            session.player.money_krw += amount;
            session.push_log(
                LogKind::Action,
                format!("창구에서 통장의 {}원을 찾았다.", format_krw(amount)),
            );
        }))
    }

    /// 들고 있는 현금으로 빚을 갚는다. 밀린 회차부터 줄어든다.
    pub fn bank_repay(&mut self, amount: i64) -> Result<GameView, SessionError> {
        self.ensure_bank_open()?;
        if self.finance.stage == LoanStage::PaidOff {
            return Err(SessionError::NoDebt);
        }
        self.ensure_wallet_covers(amount)?;
        let payoff = self.finance.payoff_krw();
        if amount > payoff {
            return Err(SessionError::RepayTooMuch { payoff });
        }
        Ok(self.run_bank_command(|session| {
            session.player.money_krw -= amount;
            session.push_log(
                LogKind::Action,
                format!("창구에서 빚 {}원을 갚았다.", format_krw(amount)),
            );
            let events = session.finance.pay(amount);
            session.apply_finance_events(&events);
        }))
    }

    /// 돈을 먼저 옮기고 시간을 보낸다. 마감에 걸쳐도 넣은 돈이 그날 정산에 든다.
    fn run_bank_command(&mut self, transfer: impl FnOnce(&mut Self)) -> GameView {
        let before = self.capture_snapshot();
        self.latest_events.clear();
        self.turn += 1;
        transfer(self);
        let minutes = self.finance_def.window_minutes;
        self.advance_minutes(minutes);
        self.check_emergency();
        self.latest_changes = self.build_changes(&before, minutes);
        self.view()
    }

    fn ensure_wallet_covers(&self, amount: i64) -> Result<(), SessionError> {
        if amount < 1 {
            return Err(SessionError::InvalidCashAmount { amount });
        }
        if amount > self.player.money_krw {
            return Err(SessionError::NotEnoughCash {
                available: self.player.money_krw,
            });
        }
        Ok(())
    }

    fn ensure_bank_open(&self) -> Result<(), SessionError> {
        self.ensure_can_act()?;
        if !self.at_bank_branch() {
            return Err(SessionError::NotAtBank);
        }
        match self.bank_closed_reason() {
            Some(reason) => Err(SessionError::BankClosed { reason }),
            None => Ok(()),
        }
    }

    fn at_bank_branch(&self) -> bool {
        self.world
            .location(&self.location)
            .is_some_and(|def| def.bank_branch)
    }

    /// 창구가 닫혀 있으면 안내 문구를 돌려준다.
    fn bank_closed_reason(&self) -> Option<String> {
        let def = &self.finance_def;
        if !def.is_banking_day(self.clock.date()) {
            return Some("오늘은 창구가 쉬는 날이다".to_string());
        }
        let open = (def.window_opens_minute..def.window_closes_minute)
            .contains(&self.clock.minute_of_day());
        (!open).then(|| {
            format!(
                "창구는 평일 {}부터 {}까지다",
                minute_label(def.window_opens_minute),
                minute_label(def.window_closes_minute)
            )
        })
    }

    /// 자정 이자, 상환 알림, 영업일 마감 정산. 난수를 쓰지 않는다.
    pub(super) fn tick_finance(&mut self) {
        let today = self.clock.date();
        let minute = self.clock.minute_of_day();
        if minute == 0 {
            self.finance.accrue_day(&self.finance_def);
        } else if minute == self.finance_def.window_opens_minute {
            if let Some(event) = self.finance.reminder(&self.finance_def, today) {
                self.apply_finance_events(&[event]);
            }
        } else if minute == self.finance_def.window_closes_minute
            && self.finance_def.is_banking_day(today)
        {
            let events = self.finance.close_day(&self.finance_def, today);
            self.apply_finance_events(&events);
        }
    }

    /// 대출 사건을 기록과 스트레스로 옮긴다.
    fn apply_finance_events(&mut self, events: &[FinanceEvent]) {
        if events.is_empty() {
            return;
        }
        let stress = self.finance_def.stress;
        for event in events {
            let (kind, text, delta) = match *event {
                FinanceEvent::Reminder { due, amount_krw } => (
                    LogKind::System,
                    format!(
                        "수협에서 문자가 왔다. {}에 {}원이 빠져나간다. 통장에는 {}원이 있다.",
                        due.short_label(),
                        format_krw(amount_krw),
                        format_krw(self.finance.account_krw)
                    ),
                    0,
                ),
                FinanceEvent::Debited { amount_krw } => (
                    LogKind::System,
                    format!("통장에서 대출금 {}원이 빠져나갔다.", format_krw(amount_krw)),
                    0,
                ),
                FinanceEvent::FellShort { unpaid_krw } => (
                    LogKind::Danger,
                    format!(
                        "통장 잔액이 모자랐다. {}원이 밀렸다.",
                        format_krw(unpaid_krw)
                    ),
                    stress.overdue,
                ),
                FinanceEvent::Dunned => (
                    LogKind::Danger,
                    "수협에서 전화가 왔다. 목소리는 친절했다. 그래서 더 무서웠다.".to_string(),
                    stress.dunned,
                ),
                FinanceEvent::FinalNotice { accelerate_on } => (
                    LogKind::Danger,
                    format!(
                        "최고장이 왔다. {}까지 밀린 돈을 갚지 않으면 배를 지키기 어렵다.",
                        accelerate_on.short_label()
                    ),
                    stress.final_notice,
                ),
                FinanceEvent::NoticeCancelled { unpaid_krw } => (
                    LogKind::System,
                    format!(
                        "최고장은 없던 일이 됐다. 아직 {}원이 밀려 있다.",
                        format_krw(unpaid_krw)
                    ),
                    0,
                ),
                FinanceEvent::Accelerated { sale_on } => (
                    LogKind::Danger,
                    format!(
                        "기한의 이익을 잃었다. 이익을 본 기억은 없다. 밀린 돈을 다 갚지 않으면 {}에 배가 팔린다.",
                        sale_on.short_label()
                    ),
                    stress.accelerated,
                ),
                FinanceEvent::BoatSold {
                    price_krw,
                    debt_krw,
                } => (
                    LogKind::Danger,
                    format!(
                        "배가 {}원에 팔렸다. 한 번도 바다에 나가 보지 못한 배였다. 빚은 {}원 남았다.",
                        format_krw(price_krw),
                        format_krw(debt_krw)
                    ),
                    stress.boat_sold,
                ),
                FinanceEvent::CreditRecorded => (
                    LogKind::Danger,
                    "연체 기록이 은행연합회에 올라갔다.".to_string(),
                    0,
                ),
                FinanceEvent::Restored => (
                    LogKind::System,
                    "밀린 돈을 다 갚았다. 배는 아직 내 것이다. 여전히 고장 나 있지만.".to_string(),
                    0,
                ),
                FinanceEvent::PaidOff => (
                    LogKind::System,
                    "빚을 다 갚았다. 창구 직원이 도장을 찍고 작게 박수를 쳤다.".to_string(),
                    stress.paid_off,
                ),
            };
            self.push_log(kind, text);
            self.player.vitals.stress += delta;
        }
        self.player.vitals.clamp();
    }

    /// 새 게임 첫머리의 사연을 기록에 남긴다.
    pub(super) fn push_opening_story(&mut self) {
        for line in opening_story(&self.finance_def, self.finance.next_due) {
            self.push_log(LogKind::System, line);
        }
    }

    /// 대출이 없던 예전 세이브에 빚이 생긴 까닭을 남긴다.
    pub(crate) fn push_loan_catch_up_log(&mut self) {
        let due = self
            .finance_def
            .banking_day_on_or_after(self.finance.next_due);
        let text = format!(
            "수협에서 연락이 왔다. 배를 사면서 빌린 {}원이 있다. 첫 상환일은 {}이다.",
            format_krw(self.finance.payoff_krw()),
            due.short_label()
        );
        self.push_log(LogKind::System, text);
    }

    pub(super) fn finance_view(&self, can_act: bool) -> FinanceView {
        let finance = &self.finance;
        let def = &self.finance_def;
        let (stage_label, level) = match finance.stage {
            LoanStage::Current => ("갚는 중", VitalLevel::Fine),
            LoanStage::Overdue => ("밀림", VitalLevel::Caution),
            LoanStage::Dunned => ("독촉받는 중", VitalLevel::Caution),
            LoanStage::FinalNotice { .. } => ("최고장 받음", VitalLevel::Danger),
            LoanStage::Accelerated { .. } => ("배 매각 예고", VitalLevel::Danger),
            LoanStage::Residual { .. } => ("배를 잃고 남은 빚", VitalLevel::Danger),
            LoanStage::PaidOff => ("다 갚음", VitalLevel::Fine),
        };
        let bill = finance.next_bill_krw(def);
        let next_payment_text = (finance.has_installments() && bill > 0).then(|| {
            let due = finance.next_debit_date(def, self.next_close_date());
            format!("{} {}원", due.short_label(), format_krw(bill))
        });
        let deadline_text = match finance.stage {
            LoanStage::FinalNotice { accelerate_on } => Some(format!(
                "{}까지 밀린 돈을 갚아야 한다",
                accelerate_on.short_label()
            )),
            LoanStage::Accelerated { sale_on } => Some(format!(
                "{}까지 밀린 돈을 다 안 갚으면 배가 팔린다",
                sale_on.short_label()
            )),
            LoanStage::Residual { .. } => {
                Some("통장에 넣은 돈은 마감 때 빚으로 빠져나간다".to_string())
            }
            _ => None,
        };
        let boat_text = if !finance.boat_owned {
            "팔렸다".to_string()
        } else {
            match self.boat.status {
                crate::sea::BoatStatus::Broken => "고장 난 채 선착장에 묶여 있다".to_string(),
                crate::sea::BoatStatus::InRepair { ready_on } => {
                    format!("수리 중이다 ({} 완료)", ready_on.short_label())
                }
                crate::sea::BoatStatus::Ready => "수리가 끝나 출항할 수 있다".to_string(),
            }
        };
        FinanceView {
            account_krw: finance.account_krw,
            debt_krw: finance.payoff_krw(),
            unpaid_krw: finance.owed_now_krw(),
            stage_label: stage_label.to_string(),
            level,
            next_payment_text,
            deadline_text,
            boat_text,
            credit_text: finance
                .credit_recorded
                .then(|| "연체 기록이 올라가 있다".to_string()),
            branch: self.at_bank_branch().then(|| self.branch_view(can_act)),
        }
    }

    fn branch_view(&self, can_act: bool) -> BranchView {
        let stage = self.finance.stage;
        let closed_reason = self.bank_closed_reason();
        let usable = can_act && closed_reason.is_none();
        let has_cash = self.player.money_krw > 0;
        BranchView {
            open: closed_reason.is_none(),
            closed_reason,
            can_deposit: usable && has_cash,
            can_withdraw: usable && self.finance.account_krw > 0,
            can_repay: usable && has_cash && stage != LoanStage::PaidOff,
            repay_note: (stage == LoanStage::Current).then(|| {
                "빚을 미리 갚으면 남은 빚이 줄어든다. 다음 상환은 통장에서 그대로 빠져나간다."
                    .to_string()
            }),
        }
    }

    /// 다음 마감 정산이 올 수 있는 가장 이른 날.
    fn next_close_date(&self) -> Date {
        let today = self.clock.date();
        if self.clock.minute_of_day() < self.finance_def.window_closes_minute {
            today
        } else {
            today.add_days(1)
        }
    }
}

/// 첫 문구의 자리표시자를 실제 대출 값으로 채운다.
fn opening_story(def: &FinanceDef, first_due: Date) -> Vec<String> {
    let first_due = def.banking_day_on_or_after(first_due).short_label();
    def.opening_lines
        .iter()
        .map(|line| {
            line.replace("{principal}", &format_man(def.principal_krw))
                .replace("{installment}", &format_man(def.installment_krw))
                .replace("{due_day}", &def.due_day.to_string())
                .replace("{first_due}", &first_due)
        })
        .collect()
}

/// 만 원 단위로 떨어지는 금액은 `1,200만`처럼 줄여 적는다.
fn format_man(amount: i64) -> String {
    if amount % 10_000 == 0 {
        format!("{}만", format_krw(amount / 10_000))
    } else {
        format_krw(amount)
    }
}

/// 통장과 대출 표시. 어디서나 보인다.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FinanceView {
    pub account_krw: i64,
    /// 지금 다 갚는 데 드는 돈.
    pub debt_krw: i64,
    /// 당장 갚아야 하는 돈. 밀린 것이 없으면 0이다.
    pub unpaid_krw: i64,
    pub stage_label: String,
    pub level: VitalLevel,
    /// 다음 상환일과 금액. 정기 상환이 끝났으면 `null`이다.
    pub next_payment_text: Option<String>,
    /// 연체 단계의 기한 안내.
    pub deadline_text: Option<String>,
    pub boat_text: String,
    pub credit_text: Option<String>,
    /// 수협 창구. 창구가 있는 장소가 아니면 `null`이다.
    pub branch: Option<BranchView>,
}

/// 수협 창구 표시.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchView {
    pub open: bool,
    pub closed_reason: Option<String>,
    pub can_deposit: bool,
    pub can_withdraw: bool,
    pub can_repay: bool,
    /// 미리 갚을 때의 안내.
    pub repay_note: Option<String>,
}
