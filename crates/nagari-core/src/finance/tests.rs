use super::*;

fn def() -> FinanceDef {
    serde_json::from_str(include_str!("../../../../content/finance.json"))
        .expect("finance.json을 읽어야 한다")
}

fn date(year: i32, month: u32, day: u32) -> Date {
    Date { year, month, day }
}

fn start() -> Date {
    date(2007, 3, 1)
}

/// `from`부터 `until`까지 하루씩 마감한다. `deposit`은 그날 마감 전에 넣을 돈이다.
/// 마지막 날의 이자는 쌓지 않아 마감 직후 상태로 끝난다.
fn run(
    state: &mut FinanceState,
    def: &FinanceDef,
    from: Date,
    until: Date,
    mut deposit: impl FnMut(Date, &FinanceState) -> i64,
) -> Vec<(Date, FinanceEvent)> {
    let mut events = Vec::new();
    let mut today = from;
    loop {
        state.account_krw += deposit(today, state);
        if def.is_banking_day(today) {
            let closed = state.close_day(def, today);
            events.extend(closed.into_iter().map(|event| (today, event)));
        }
        assert!(state.is_consistent(today), "{today:?}: {state:?}");
        if today >= until {
            return events;
        }
        state.accrue_day(def);
        today = today.add_days(1);
    }
}

/// 그 달 회차가 실제로 빠져나가는 날.
fn bill_day(def: &FinanceDef, today: Date) -> Date {
    def.banking_day_on_or_after(Date { day: 5, ..today })
}

/// 한 번도 갚지 않은 채 그날 마감까지 간 상태.
fn unpaid_until(def: &FinanceDef, until: Date) -> FinanceState {
    let mut state = FinanceState::opening(def, start());
    run(&mut state, def, start(), until, |_, _| 0);
    state
}

#[test]
fn content_matches_default_numbers_and_rejects_bad_values() {
    let def = def();
    assert!(def.validate().is_ok());
    assert_eq!(
        FinanceDef {
            fixed_holidays: def.fixed_holidays.clone(),
            opening_lines: def.opening_lines.clone(),
            ..FinanceDef::default()
        },
        def
    );
    let broken: [fn(&mut FinanceDef); 11] = [
        |d| d.principal_krw = 0,
        |d| d.installment_krw = 70_000,
        |d| d.due_day = 29,
        |d| d.due_day = 0,
        |d| d.annual_rate_bp = -1,
        |d| d.late_surcharge_bp = -1,
        |d| d.window_opens_minute = 990,
        |d| d.window_closes_minute = 1440,
        |d| d.dunning_days = 0,
        |d| d.opening_lines = vec![" ".to_string()],
        |d| d.opening_lines = vec!["{boat}".to_string()],
    ];
    for (index, change) in broken.iter().enumerate() {
        let mut bad = def.clone();
        change(&mut bad);
        assert!(bad.validate().is_err(), "{index}번째 값은 거부해야 한다");
    }
    for text in ["2-30", "02-29", "13-01", "03/01", ""] {
        assert!(MonthDay::try_from(text.to_string()).is_err(), "{text}");
    }
}

#[test]
fn banking_days_skip_weekends_and_fixed_holidays() {
    let def = def();
    assert!(!def.is_banking_day(start()), "삼일절");
    assert!(def.is_banking_day(date(2007, 3, 2)));
    assert!(!def.is_banking_day(date(2007, 3, 3)));
    assert_eq!(
        def.banking_day_on_or_after(date(2007, 5, 5)),
        date(2007, 5, 7)
    );
    assert_eq!(
        def.banking_day_on_or_after(date(2007, 12, 25)),
        date(2007, 12, 26)
    );
}

#[test]
fn first_due_leaves_enough_days() {
    let def = def();
    assert_eq!(def.first_due(start()), date(2007, 4, 5));
    assert_eq!(def.first_due(date(2007, 3, 8)), date(2007, 4, 5));
    assert_eq!(def.first_due(date(2007, 3, 9)), date(2007, 5, 5));
    assert_eq!(def.first_due(date(2007, 12, 10)), date(2008, 2, 5));
}

#[test]
fn paying_every_month_finishes_in_58_installments() {
    let def = def();
    let top_up = |_: Date, state: &FinanceState| 250_000 - state.account_krw;
    let mut state = FinanceState::opening(&def, start());
    run(&mut state, &def, start(), date(2007, 4, 5), top_up);
    assert_eq!((state.principal_krw, state.interest_krw()), (11_836_301, 0));

    let mut state = FinanceState::opening(&def, start());
    let events = run(&mut state, &def, start(), date(2012, 1, 5), top_up);
    let debits: Vec<i64> = events
        .iter()
        .filter_map(|(_, event)| match event {
            FinanceEvent::Debited { amount_krw } => Some(*amount_krw),
            _ => None,
        })
        .collect();
    assert_eq!(debits.len(), 58);
    assert_eq!(debits.iter().sum::<i64>(), 14_334_016);
    assert_eq!(
        events.last(),
        Some(&(date(2012, 1, 5), FinanceEvent::PaidOff))
    );
    assert_eq!(events.len(), 59, "제때 갚으면 다른 일은 없다");
    assert_eq!(state.stage, LoanStage::PaidOff);
    assert!(state.boat_owned);
}

#[test]
fn never_paying_follows_the_reference_timeline() {
    let def = def();
    let mut state = FinanceState::opening(&def, start());
    // 배를 잃은 뒤 8월부터 매달 30만 원을 넣는다.
    let events = run(&mut state, &def, start(), date(2010, 3, 2), |today, _| {
        if today.day == 1 && today >= date(2007, 8, 1) {
            300_000
        } else {
            0
        }
    });
    let unpaid_krw = 250_000;
    assert_eq!(
        events[..6],
        [
            (date(2007, 4, 5), FinanceEvent::FellShort { unpaid_krw }),
            (date(2007, 4, 12), FinanceEvent::Dunned),
            (
                date(2007, 5, 7),
                FinanceEvent::FinalNotice {
                    accelerate_on: date(2007, 5, 21)
                }
            ),
            (
                date(2007, 5, 21),
                FinanceEvent::Accelerated {
                    sale_on: date(2007, 6, 20)
                }
            ),
            (
                date(2007, 6, 20),
                FinanceEvent::BoatSold {
                    price_krw: 4_500_000,
                    debt_krw: 7_845_616
                }
            ),
            (date(2007, 7, 5), FinanceEvent::CreditRecorded),
        ]
    );
    assert_eq!(
        events.last(),
        Some(&(date(2010, 3, 2), FinanceEvent::PaidOff))
    );
    assert!(!state.boat_owned);
    assert!(!state.credit_recorded);
}

#[test]
fn interest_matches_the_reference_at_each_stage() {
    let def = def();
    for (until, interest) in [
        (date(2007, 4, 5), 86_301),
        (date(2007, 4, 12), 103_897),
        (date(2007, 5, 7), 166_739),
        (date(2007, 5, 21), 202_602),
        (date(2007, 6, 20), 0),
        (date(2007, 7, 5), 46_751),
    ] {
        let state = unpaid_until(&def, until);
        assert_eq!(state.interest_krw(), interest, "{until:?}");
    }
}

#[test]
fn partial_debit_takes_what_is_there() {
    let def = def();
    let due = date(2007, 4, 5);
    let mut state = FinanceState::opening(&def, start());
    let events = run(&mut state, &def, start(), due, |today, _| {
        if today == due { 80_000 } else { 0 }
    });
    assert_eq!(
        events,
        [
            (due, FinanceEvent::Debited { amount_krw: 80_000 }),
            (
                due,
                FinanceEvent::FellShort {
                    unpaid_krw: 170_000
                }
            ),
        ]
    );
    assert_eq!(state.account_krw, 0);
    assert_eq!(state.interest_krw(), 6_301);
    assert_eq!(state.principal_krw, 12_000_000);
}

#[test]
fn payments_relax_each_stage() {
    let def = def();
    let mut notice = unpaid_until(&def, date(2007, 5, 7));
    assert_eq!(notice.pay(100_000), []);
    assert!(matches!(notice.stage, LoanStage::FinalNotice { .. }));
    assert_eq!(
        notice.pay(150_000),
        [FinanceEvent::NoticeCancelled {
            unpaid_krw: 250_000
        }]
    );
    assert_eq!(notice.stage, LoanStage::Overdue);
    assert_eq!(notice.pay(250_000), [FinanceEvent::Restored]);
    assert_eq!(notice.stage, LoanStage::Current);

    // 기한의 이익을 잃은 뒤에는 밀린 회차를 모두 갚아야 돌아온다.
    let mut accelerated = unpaid_until(&def, date(2007, 6, 5));
    assert_eq!(accelerated.unpaid.len(), 3);
    assert_eq!(accelerated.pay(749_999), []);
    assert!(matches!(accelerated.stage, LoanStage::Accelerated { .. }));
    assert_eq!(accelerated.pay(1), [FinanceEvent::Restored]);
    assert!(accelerated.boat_owned);
}

#[test]
fn always_one_month_behind_never_reaches_the_final_notice() {
    let def = def();
    let mut state = FinanceState::opening(&def, start());
    let events = run(&mut state, &def, start(), date(2007, 12, 31), |today, _| {
        if today >= date(2007, 5, 7) && today == bill_day(&def, today) {
            250_000
        } else {
            0
        }
    });
    assert!(events.iter().all(|(_, event)| !matches!(
        event,
        FinanceEvent::FinalNotice { .. } | FinanceEvent::CreditRecorded
    )));
    let short = events
        .iter()
        .filter(|(_, event)| matches!(event, FinanceEvent::FellShort { .. }))
        .count();
    assert_eq!(short, 9, "달마다 새 회차가 밀린다");
}

#[test]
fn every_stage_can_be_paid_off_at_once() {
    let def = def();
    for until in [
        date(2007, 3, 20),
        date(2007, 4, 5),
        date(2007, 4, 12),
        date(2007, 5, 7),
        date(2007, 5, 21),
        date(2007, 7, 5),
    ] {
        let mut state = unpaid_until(&def, until);
        let payoff = state.payoff_krw();
        assert_eq!(state.pay(payoff), [FinanceEvent::PaidOff], "{until:?}");
        assert!(state.is_consistent(until));
        state.accrue_day(&def);
        assert_eq!(state.payoff_krw(), 0);
        assert!(state.close_day(&def, until.add_days(40)).is_empty());
    }
}

#[test]
fn early_repayment_keeps_the_next_installment() {
    let def = def();
    let mut state = FinanceState::opening(&def, start());
    assert_eq!(state.pay(1_000_000), []);
    assert_eq!(state.principal_krw, 11_000_000);
    assert_eq!(state.next_due, date(2007, 4, 5));
    assert_eq!(state.next_bill_krw(&def), 250_000);
}

#[test]
fn sale_surplus_goes_to_the_account() {
    let def = FinanceDef {
        boat_sale_krw: 13_000_000,
        ..def()
    };
    let state = unpaid_until(&def, date(2007, 6, 20));
    assert_eq!(state.stage, LoanStage::PaidOff);
    assert!(!state.boat_owned);
    assert_eq!(state.account_krw, 13_000_000 - 12_345_616);
}

#[test]
fn reminder_comes_three_days_before_the_actual_debit() {
    let def = def();
    let mut state = FinanceState::opening(&def, start());
    assert_eq!(state.reminder(&def, date(2007, 4, 1)), None);
    assert_eq!(
        state.reminder(&def, date(2007, 4, 2)),
        Some(FinanceEvent::Reminder {
            due: date(2007, 4, 5),
            amount_krw: 250_000
        })
    );
    // 5월 5일은 토요일이라 7일에 빠져나간다.
    state.next_due = date(2007, 5, 5);
    assert_eq!(state.reminder(&def, date(2007, 5, 2)), None);
    assert!(state.reminder(&def, date(2007, 5, 4)).is_some());
}

#[test]
fn inconsistent_states_are_detected() {
    let def = def();
    let today = date(2007, 5, 7);
    let good = unpaid_until(&def, today);
    assert!(good.is_consistent(today));
    let broken: [fn(&mut FinanceState); 12] = [
        |s| s.account_krw = -1,
        |s| s.principal_krw = -1,
        |s| s.interest_units = -1,
        |s| s.next_due.month = 13,
        |s| s.unpaid[0].remaining_krw = 0,
        |s| s.unpaid.reverse(),
        |s| s.unpaid[1].due.year = 2008,
        |s| s.principal_krw = 1,
        |s| s.stage = LoanStage::Current,
        |s| s.stage = LoanStage::PaidOff,
        |s| s.boat_owned = false,
        |s| {
            s.unpaid.clear();
            s.stage = LoanStage::Current;
            s.credit_recorded = true;
        },
    ];
    for (index, change) in broken.iter().enumerate() {
        let mut bad = good.clone();
        change(&mut bad);
        assert!(
            !bad.is_consistent(today),
            "{index}번째 상태는 거부해야 한다"
        );
    }
}
