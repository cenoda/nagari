//! 대출·창구 정의(`finance.json`)와 영업일 규칙.

use serde::Deserialize;

use crate::time::{Date, Weekday, days_in_month};

/// 1원을 나타내는 이자 단위. 연 이율(0.01%)과 365일을 곱해 나머지 없이 센다.
pub const INTEREST_UNITS_PER_KRW: i64 = 365 * 10_000;

/// 첫 문구에 쓸 수 있는 자리표시자.
const OPENING_PLACEHOLDERS: [&str; 4] = ["principal", "due_day", "installment", "first_due"];

/// 해마다 같은 날짜에 쉬는 공휴일. `"03-01"` 형식으로 적는다.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct MonthDay {
    pub month: u32,
    pub day: u32,
}

impl TryFrom<String> for MonthDay {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let parsed = text
            .split_once('-')
            .and_then(|(month, day)| Some((month.parse().ok()?, day.parse().ok()?)));
        match parsed {
            // 해마다 있는 날이어야 하므로 평년 기준으로 검사한다.
            Some((month, day)) if day >= 1 && day <= days_in_month(2007, month) => {
                Ok(Self { month, day })
            }
            _ => Err(format!("쉬는 날 '{text}'이(가) 올바른 월-일이 아니다")),
        }
    }
}

/// 대출 단계가 바뀔 때 더해지는 스트레스.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct FinanceStress {
    pub overdue: i32,
    pub dunned: i32,
    pub final_notice: i32,
    pub accelerated: i32,
    pub boat_sold: i32,
    pub paid_off: i32,
}

/// 수협 대출과 창구 정의.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct FinanceDef {
    /// 처음 빌린 돈.
    pub principal_krw: i64,
    /// 매달 빠져나가는 돈.
    pub installment_krw: i64,
    /// 매달 상환하는 날(1~28).
    pub due_day: u32,
    /// 시작일부터 첫 상환일까지 두는 최소 일수.
    pub first_due_min_days: u32,
    /// 연 이율(0.01% 단위).
    pub annual_rate_bp: i64,
    /// 연체 가산 이율(0.01% 단위).
    pub late_surcharge_bp: i64,
    /// 창구가 여는 시각(자정 기준 분).
    pub window_opens_minute: u32,
    /// 창구가 닫고 자동 이체를 정산하는 시각(자정 기준 분).
    pub window_closes_minute: u32,
    /// 창구 일 한 번에 걸리는 시간(분).
    pub window_minutes: u32,
    /// 상환일 며칠 전에 알리는지.
    pub reminder_days: u32,
    /// 밀린 지 며칠째에 독촉하는지.
    pub dunning_days: u32,
    /// 최고장부터 기한의 이익 상실까지의 일수.
    pub acceleration_notice_days: u32,
    /// 기한의 이익 상실부터 배 매각까지의 일수.
    pub sale_notice_days: u32,
    /// 배가 팔리는 값.
    pub boat_sale_krw: i64,
    /// 연체 기록이 오르기까지의 개월 수.
    pub credit_months: u32,
    /// 연체 기록이 오르는 최소 금액.
    pub credit_min_krw: i64,
    pub stress: FinanceStress,
    /// 양력으로 고정된 쉬는 날.
    pub fixed_holidays: Vec<MonthDay>,
    /// 새 게임 첫머리에 남기는 문구.
    pub opening_lines: Vec<String>,
}

impl Default for FinanceDef {
    fn default() -> Self {
        Self {
            principal_krw: 12_000_000,
            installment_krw: 250_000,
            due_day: 5,
            first_due_min_days: 28,
            annual_rate_bp: 750,
            late_surcharge_bp: 700,
            window_opens_minute: 570,
            window_closes_minute: 990,
            window_minutes: 10,
            reminder_days: 3,
            dunning_days: 7,
            acceleration_notice_days: 14,
            sale_notice_days: 30,
            boat_sale_krw: 4_500_000,
            credit_months: 3,
            credit_min_krw: 500_000,
            stress: FinanceStress {
                overdue: 3,
                dunned: 5,
                final_notice: 10,
                accelerated: 10,
                boat_sold: 15,
                paid_off: -30,
            },
            fixed_holidays: Vec::new(),
            opening_lines: Vec::new(),
        }
    }
}

impl FinanceDef {
    /// 수치와 문구가 쓸 수 있는 값인지 검사한다.
    pub fn validate(&self) -> Result<(), String> {
        for (name, value) in [
            ("principal_krw", self.principal_krw),
            ("installment_krw", self.installment_krw),
            ("boat_sale_krw", self.boat_sale_krw),
            ("credit_min_krw", self.credit_min_krw),
            ("first_due_min_days", i64::from(self.first_due_min_days)),
            ("window_minutes", i64::from(self.window_minutes)),
            ("reminder_days", i64::from(self.reminder_days)),
            ("dunning_days", i64::from(self.dunning_days)),
            (
                "acceleration_notice_days",
                i64::from(self.acceleration_notice_days),
            ),
            ("sale_notice_days", i64::from(self.sale_notice_days)),
            ("credit_months", i64::from(self.credit_months)),
        ] {
            if value < 1 {
                return Err(format!("금융 수치 {name}이(가) 1 미만이다: {value}"));
            }
        }
        if self.annual_rate_bp < 0 || self.late_surcharge_bp < 0 {
            return Err("금융 이율이 음수다".to_string());
        }
        if !(1..=28).contains(&self.due_day) {
            return Err(format!("due_day가 1~28 범위를 벗어났다: {}", self.due_day));
        }
        if self.window_opens_minute == 0
            || self.window_opens_minute >= self.window_closes_minute
            || self.window_closes_minute >= 24 * 60
        {
            return Err("창구 여닫는 시각이 올바르지 않다".to_string());
        }
        // 한 달 이자도 못 갚는 상환액이면 빚이 끝나지 않는다.
        let monthly_interest =
            self.principal_krw * self.annual_rate_bp * 31 / INTEREST_UNITS_PER_KRW;
        if self.installment_krw <= monthly_interest {
            return Err(format!(
                "installment_krw가 한 달 이자({monthly_interest}원) 이하다: {}",
                self.installment_krw
            ));
        }
        for line in &self.opening_lines {
            if line.trim().is_empty() {
                return Err("opening_lines에 빈 줄이 있다".to_string());
            }
            for part in line.split('{').skip(1) {
                let known = part
                    .split_once('}')
                    .is_some_and(|(name, _)| OPENING_PLACEHOLDERS.contains(&name));
                if !known {
                    return Err(format!("opening_lines의 자리표시자를 알 수 없다: {line}"));
                }
            }
        }
        Ok(())
    }

    /// 창구가 여는 날인지. 주말과 고정 공휴일에는 쉰다.
    #[must_use]
    pub fn is_banking_day(&self, date: Date) -> bool {
        !matches!(date.weekday(), Weekday::Saturday | Weekday::Sunday)
            && !self
                .fixed_holidays
                .iter()
                .any(|holiday| holiday.month == date.month && holiday.day == date.day)
    }

    /// 그날이거나 그 뒤로 가장 가까운 영업일.
    #[must_use]
    pub fn banking_day_on_or_after(&self, date: Date) -> Date {
        let mut day = date;
        while !self.is_banking_day(day) {
            day = day.add_days(1);
        }
        day
    }

    /// 시작일에서 최소 일수가 지난 뒤의 첫 상환일.
    #[must_use]
    pub fn first_due(&self, start: Date) -> Date {
        let earliest = start.add_days(self.first_due_min_days);
        let due = Date {
            day: self.due_day,
            ..earliest
        };
        if due >= earliest {
            due
        } else {
            due.add_months(1)
        }
    }
}
