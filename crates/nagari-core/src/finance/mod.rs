//! 수협 통장과 배 대출: 이자, 정기 상환, 연체 단계.
//!
//! 난수를 쓰지 않고 장소도 모른다. 세션은 이 모듈을 부르고 돌려받은 사건을
//! 기록과 스트레스로 옮긴다.

mod def;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};

use crate::time::Date;

pub use def::{FinanceDef, FinanceStress, INTEREST_UNITS_PER_KRW, MonthDay};

/// 갚지 못하고 남은 회차 하나.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnpaidInstallment {
    /// 실제로 청구한 날.
    pub due: Date,
    pub remaining_krw: i64,
}

/// 대출 진행 단계.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LoanStage {
    /// 밀린 돈이 없다.
    Current,
    /// 한 회차가 밀렸다.
    Overdue,
    /// 독촉을 받았다.
    Dunned,
    /// 최고장을 받았다. 정한 날까지 줄이지 못하면 기한의 이익을 잃는다.
    FinalNotice { accelerate_on: Date },
    /// 기한의 이익을 잃었다. 밀린 회차를 다 갚지 못하면 배가 팔린다.
    Accelerated { sale_on: Date },
    /// 배가 팔리고 남은 빚을 갚는 중이다.
    Residual { since: Date },
    /// 다 갚았다.
    PaidOff,
}

/// 대출에서 일어난 일. 세션이 문구와 스트레스로 옮긴다.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinanceEvent {
    Reminder { due: Date, amount_krw: i64 },
    Debited { amount_krw: i64 },
    FellShort { unpaid_krw: i64 },
    Dunned,
    FinalNotice { accelerate_on: Date },
    NoticeCancelled { unpaid_krw: i64 },
    Accelerated { sale_on: Date },
    BoatSold { price_krw: i64, debt_krw: i64 },
    CreditRecorded,
    Restored,
    PaidOff,
}

/// 통장과 대출 상태.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinanceState {
    /// 통장 잔액.
    pub account_krw: i64,
    /// 남은 원금.
    pub principal_krw: i64,
    /// 쌓인 이자. `INTEREST_UNITS_PER_KRW`가 1원이다.
    pub interest_units: i64,
    /// 다음에 청구할 명목상 상환일. 쉬는 날이면 다음 영업일에 청구한다.
    pub next_due: Date,
    /// 밀린 회차. 오래된 것부터 둔다.
    pub unpaid: Vec<UnpaidInstallment>,
    pub stage: LoanStage,
    pub boat_owned: bool,
    /// 연체 기록이 올라가 있는지.
    pub credit_recorded: bool,
}

impl FinanceState {
    /// 대출을 막 받은 상태.
    #[must_use]
    pub fn opening(def: &FinanceDef, start: Date) -> Self {
        Self {
            account_krw: 0,
            principal_krw: def.principal_krw,
            interest_units: 0,
            next_due: def.first_due(start),
            unpaid: Vec::new(),
            stage: LoanStage::Current,
            boat_owned: true,
            credit_recorded: false,
        }
    }

    /// 원 단위로 자른 이자.
    #[must_use]
    pub fn interest_krw(&self) -> i64 {
        self.interest_units / INTEREST_UNITS_PER_KRW
    }

    /// 지금 한꺼번에 갚으면 빚이 끝나는 금액.
    #[must_use]
    pub fn payoff_krw(&self) -> i64 {
        self.principal_krw + self.interest_krw()
    }

    /// 밀린 회차의 합.
    #[must_use]
    pub fn unpaid_krw(&self) -> i64 {
        self.unpaid.iter().map(|row| row.remaining_krw).sum()
    }

    /// 지금 당장 갚아야 하는 금액. 배가 팔린 뒤에는 남은 빚 전부다.
    #[must_use]
    pub fn owed_now_krw(&self) -> i64 {
        if matches!(self.stage, LoanStage::Residual { .. }) {
            self.payoff_krw()
        } else {
            self.unpaid_krw()
        }
    }

    /// 정기 상환이 아직 이어지는 단계인지.
    #[must_use]
    pub fn has_installments(&self) -> bool {
        !matches!(self.stage, LoanStage::Residual { .. } | LoanStage::PaidOff)
    }

    /// 다음 회차 청구액. 마지막 회차는 남은 빚만큼만 청구한다.
    #[must_use]
    pub fn next_bill_krw(&self, def: &FinanceDef) -> i64 {
        def.installment_krw
            .min(self.payoff_krw() - self.unpaid_krw())
    }

    /// 다음 회차가 실제로 빠져나가는 날.
    #[must_use]
    pub fn next_debit_date(&self, def: &FinanceDef, today: Date) -> Date {
        def.banking_day_on_or_after(self.next_due.max(today))
    }

    /// 하루치 이자를 쌓는다. 자정에 막 끝난 날의 몫을 센다.
    pub fn accrue_day(&mut self, def: &FinanceDef) {
        let late_base = match self.stage {
            LoanStage::PaidOff => return,
            LoanStage::Accelerated { .. } | LoanStage::Residual { .. } => self.principal_krw,
            _ => self.unpaid_krw(),
        };
        self.interest_units +=
            self.principal_krw * def.annual_rate_bp + late_base * def.late_surcharge_bp;
    }

    /// 상환일 며칠 전이면 알림을 돌려준다. 창구가 여는 시각에 한 번 부른다.
    #[must_use]
    pub fn reminder(&self, def: &FinanceDef, today: Date) -> Option<FinanceEvent> {
        if !self.has_installments() {
            return None;
        }
        let due = self.next_debit_date(def, today);
        if today.add_days(def.reminder_days) != due {
            return None;
        }
        Some(FinanceEvent::Reminder {
            due,
            amount_krw: self.next_bill_krw(def).max(0) + self.unpaid_krw(),
        })
    }

    /// 빚을 갚는다. 금액은 1 이상이고 남은 빚을 넘지 않아야 한다.
    pub fn pay(&mut self, amount_krw: i64) -> Vec<FinanceEvent> {
        self.reduce_debt(amount_krw);
        let rows_before = self.unpaid.len();
        let mut left = amount_krw;
        while left > 0 && !self.unpaid.is_empty() {
            let row = &mut self.unpaid[0];
            let part = left.min(row.remaining_krw);
            row.remaining_krw -= part;
            left -= part;
            if row.remaining_krw == 0 {
                self.unpaid.remove(0);
            }
        }
        if self.payoff_krw() == 0 {
            self.finish();
            return vec![FinanceEvent::PaidOff];
        }
        let cleared_row = self.unpaid.len() < rows_before;
        match self.stage {
            LoanStage::Current | LoanStage::Residual { .. } | LoanStage::PaidOff => Vec::new(),
            _ if self.unpaid.is_empty() => {
                self.stage = LoanStage::Current;
                self.credit_recorded = false;
                vec![FinanceEvent::Restored]
            }
            LoanStage::FinalNotice { .. } if self.unpaid.len() < 2 => {
                self.stage = LoanStage::Overdue;
                vec![FinanceEvent::NoticeCancelled {
                    unpaid_krw: self.unpaid_krw(),
                }]
            }
            LoanStage::Dunned if cleared_row => {
                self.stage = LoanStage::Overdue;
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// 영업일 마감 정산: 청구, 자동 이체, 연체 단계, 연체 기록 순서다.
    pub fn close_day(&mut self, def: &FinanceDef, today: Date) -> Vec<FinanceEvent> {
        let mut events = Vec::new();
        let mut billed = false;
        if self.has_installments() && today >= self.next_due {
            let bill = self.next_bill_krw(def);
            if bill > 0 {
                self.unpaid.push(UnpaidInstallment {
                    due: today,
                    remaining_krw: bill,
                });
                billed = true;
            }
            self.next_due = Date {
                day: def.due_day,
                ..self.next_due.add_months(1)
            };
        }

        let debit = self.account_krw.min(self.owed_now_krw());
        if debit > 0 {
            self.account_krw -= debit;
            events.push(FinanceEvent::Debited { amount_krw: debit });
            events.extend(self.pay(debit));
        }

        self.escalate(def, today, billed, &mut events);
        self.update_credit(def, today, &mut events);
        events
    }

    /// 연체 단계를 한 칸까지만 올린다.
    fn escalate(
        &mut self,
        def: &FinanceDef,
        today: Date,
        billed: bool,
        events: &mut Vec<FinanceEvent>,
    ) {
        let Some(oldest) = self.unpaid.first().map(|row| row.due) else {
            return;
        };
        match self.stage {
            LoanStage::Residual { .. } | LoanStage::PaidOff => {}
            LoanStage::Accelerated { sale_on } => {
                if today >= sale_on {
                    self.sell_boat(def, oldest, events);
                }
            }
            LoanStage::FinalNotice { accelerate_on } => {
                if today >= accelerate_on {
                    let sale_on = today.add_days(def.sale_notice_days);
                    self.stage = LoanStage::Accelerated { sale_on };
                    events.push(FinanceEvent::Accelerated { sale_on });
                }
            }
            _ if self.unpaid.len() >= 2 => {
                let accelerate_on = today.add_days(def.acceleration_notice_days);
                self.stage = LoanStage::FinalNotice { accelerate_on };
                events.push(FinanceEvent::FinalNotice { accelerate_on });
            }
            LoanStage::Overdue if today >= oldest.add_days(def.dunning_days) => {
                self.stage = LoanStage::Dunned;
                events.push(FinanceEvent::Dunned);
            }
            LoanStage::Current | LoanStage::Overdue => {
                self.stage = LoanStage::Overdue;
                if billed {
                    events.push(FinanceEvent::FellShort {
                        unpaid_krw: self.unpaid_krw(),
                    });
                }
            }
            LoanStage::Dunned => {}
        }
    }

    /// 배를 팔아 빚에 보탠다. 남는 돈은 통장에 들어간다.
    fn sell_boat(&mut self, def: &FinanceDef, since: Date, events: &mut Vec<FinanceEvent>) {
        let price_krw = def.boat_sale_krw;
        let used = price_krw.min(self.payoff_krw());
        self.boat_owned = false;
        self.reduce_debt(used);
        self.account_krw += price_krw - used;
        self.unpaid.clear();
        let debt_krw = self.payoff_krw();
        events.push(FinanceEvent::BoatSold {
            price_krw,
            debt_krw,
        });
        if debt_krw == 0 {
            self.finish();
            events.push(FinanceEvent::PaidOff);
        } else {
            self.stage = LoanStage::Residual { since };
        }
    }

    fn update_credit(&mut self, def: &FinanceDef, today: Date, events: &mut Vec<FinanceEvent>) {
        if self.credit_recorded {
            return;
        }
        let since = match self.stage {
            LoanStage::Residual { since } => Some(since),
            _ => self.unpaid.first().map(|row| row.due),
        };
        if since.is_some_and(|date| today >= date.add_months(def.credit_months))
            && self.owed_now_krw() >= def.credit_min_krw
        {
            self.credit_recorded = true;
            events.push(FinanceEvent::CreditRecorded);
        }
    }

    /// 이자부터, 그다음 원금을 줄인다.
    fn reduce_debt(&mut self, amount_krw: i64) {
        let interest = amount_krw.min(self.interest_krw());
        self.interest_units -= interest * INTEREST_UNITS_PER_KRW;
        self.principal_krw -= amount_krw - interest;
    }

    fn finish(&mut self) {
        self.interest_units = 0;
        self.unpaid.clear();
        self.stage = LoanStage::PaidOff;
        self.credit_recorded = false;
    }

    /// 세이브에서 읽은 상태가 앞뒤가 맞는지 검사한다.
    ///
    /// 상환액 같은 콘텐츠 수치는 나중에 조정될 수 있으므로 여기서 비교하지 않는다.
    #[must_use]
    pub fn is_consistent(&self, today: Date) -> bool {
        let amounts_ok =
            self.account_krw >= 0 && self.principal_krw >= 0 && self.interest_units >= 0;
        let rows_ok = self
            .unpaid
            .iter()
            .all(|row| row.remaining_krw > 0 && row.due.is_valid() && row.due <= today)
            && self.unpaid.windows(2).all(|pair| pair[0].due < pair[1].due);
        if !amounts_ok || !rows_ok || !self.next_due.is_valid() {
            return false;
        }
        let rows = self.unpaid.len();
        let in_debt = self.payoff_krw() > 0;
        let stage_ok = match self.stage {
            LoanStage::Current => in_debt && self.boat_owned && rows == 0,
            LoanStage::Overdue | LoanStage::Dunned => self.boat_owned && rows >= 1,
            LoanStage::FinalNotice { accelerate_on } => {
                self.boat_owned && rows >= 2 && accelerate_on.is_valid()
            }
            LoanStage::Accelerated { sale_on } => {
                self.boat_owned && rows >= 1 && sale_on.is_valid()
            }
            LoanStage::Residual { since } => {
                in_debt && !self.boat_owned && rows == 0 && since.is_valid() && since <= today
            }
            LoanStage::PaidOff => self.principal_krw == 0 && self.interest_units == 0 && rows == 0,
        };
        stage_ok
            && self.unpaid_krw() <= self.payoff_krw()
            && !(self.credit_recorded && self.owed_now_krw() == 0)
    }
}
