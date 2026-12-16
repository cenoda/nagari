//! 수협 창구 명령과 시간 진행에 얹힌 금융 정산.

use super::*;
use crate::finance::LoanStage;
use crate::save::{SaveError, SaveFile};
use crate::time::Date;

fn at_bank(month: u32, day: u32, hour: u32, minute: u32) -> GameSession {
    let mut session = session(8);
    session.location = "auction_house".to_string();
    session.clock = GameDateTime::new(2007, month, day, hour, minute).unwrap();
    session.player.money_krw = 1_000_000;
    session
}

fn logged(session: &GameSession, needle: &str) -> usize {
    session
        .log
        .iter()
        .filter(|entry| entry.text.contains(needle))
        .count()
}

fn restore(session: &GameSession) -> GameSession {
    let json = session.to_save(1).to_json().unwrap();
    GameSession::from_save(content(), SaveFile::from_json(&json).unwrap()).unwrap()
}

#[test]
fn opening_tells_the_story_with_real_numbers() {
    let session = session(1);
    assert_eq!(logged(&session, "수협 대출 1,200만 원을 얹어"), 1);
    assert_eq!(
        logged(
            &session,
            "매달 5일, 통장에서 25만 원이 빠져나간다. 첫 상환일은 4월 5일이다."
        ),
        1
    );
    let view = session.view();
    assert_eq!(view.player.money_krw, 30_000);
    assert_eq!(view.finance.account_krw, 0);
    assert_eq!(view.finance.debt_krw, 12_000_000);
    assert_eq!(
        view.finance.next_payment_text.as_deref(),
        Some("4월 5일 250,000원")
    );
    assert!(view.finance.branch.is_none(), "창구 밖에서는 잔액만 보인다");
}

#[test]
fn window_moves_money_and_takes_ten_minutes() {
    let mut session = at_bank(3, 2, 10, 0);
    let turn = session.turn;
    let view = session.bank_deposit(300_000).unwrap();
    assert_eq!(view.time_text, "10:10");
    assert_eq!(view.turn, turn + 1);
    assert_eq!(view.player.money_krw, 700_000);
    assert_eq!(view.finance.account_krw, 300_000);
    assert!(
        view.latest_changes
            .iter()
            .any(|change| change.label == "통장" && change.value == "+300,000원")
    );

    let view = session.bank_withdraw(100_000).unwrap();
    assert_eq!(view.player.money_krw, 800_000);
    assert_eq!(view.finance.account_krw, 200_000);

    let view = session.bank_repay(500_000).unwrap();
    assert_eq!(view.player.money_krw, 300_000);
    assert_eq!(view.finance.account_krw, 200_000);
    assert_eq!(view.finance.debt_krw, 11_500_000);
    assert!(
        view.latest_changes
            .iter()
            .any(|change| change.label == "남은 빚" && change.tone == ChangeTone::Positive)
    );
}

#[test]
fn window_hours_and_holidays_are_enforced() {
    for (day, hour, minute, open) in [
        (2, 9, 29, false),
        (2, 9, 30, true),
        (2, 16, 29, true),
        (2, 16, 30, false),
        (1, 12, 0, false),
        (3, 12, 0, false),
        (4, 12, 0, false),
    ] {
        let mut session = at_bank(3, day, hour, minute);
        let branch = session.view().finance.branch.unwrap();
        assert_eq!(branch.open, open, "3월 {day}일 {hour}:{minute}");
        assert_eq!(branch.closed_reason.is_none(), open);
        assert_eq!(branch.can_deposit, open);
        let result = session.bank_deposit(1_000);
        assert_eq!(result.is_ok(), open);
    }
}

#[test]
fn rejected_commands_leave_everything_unchanged() {
    let mut session = at_bank(3, 2, 10, 0);
    session.bank_deposit(50_000).unwrap();
    let before = session.to_save(0);
    assert!(matches!(
        session.bank_deposit(0),
        Err(SessionError::InvalidCashAmount { amount: 0 })
    ));
    assert!(matches!(
        session.bank_deposit(950_001),
        Err(SessionError::NotEnoughCash { .. })
    ));
    assert!(matches!(
        session.bank_withdraw(-1),
        Err(SessionError::InvalidCashAmount { .. })
    ));
    assert!(matches!(
        session.bank_withdraw(50_001),
        Err(SessionError::NotEnoughAccount { available: 50_000 })
    ));
    assert!(matches!(
        session.bank_repay(950_001),
        Err(SessionError::NotEnoughCash { .. })
    ));
    assert_eq!(session.to_save(0), before);

    session.location = "home".to_string();
    assert_eq!(session.bank_deposit(1), Err(SessionError::NotAtBank));
    session.location = "auction_house".to_string();
    session.status = GameStatus::Hospitalized;
    assert_eq!(session.bank_repay(1), Err(SessionError::Hospitalized));
    session.status = GameStatus::Deceased;
    assert_eq!(session.bank_withdraw(1), Err(SessionError::Deceased));

    let mut rich = at_bank(3, 2, 10, 0);
    rich.player.money_krw = 20_000_000;
    assert_eq!(
        rich.bank_repay(12_000_001),
        Err(SessionError::RepayTooMuch { payoff: 12_000_000 })
    );
    rich.player.vitals.stress = 50;
    let view = rich.bank_repay(12_000_000).unwrap();
    assert_eq!(view.finance.debt_krw, 0);
    assert_eq!(rich.player.vitals.stress, 20);
    assert_eq!(logged(&rich, "빚을 다 갚았다"), 1);
    assert_eq!(rich.bank_repay(1), Err(SessionError::NoDebt));
}

#[test]
fn deposit_started_before_closing_counts_that_day() {
    let mut session = at_bank(4, 5, 16, 25);
    let view = session.bank_deposit(250_000).unwrap();
    assert_eq!(view.time_text, "16:35");
    assert_eq!(session.finance.stage, LoanStage::Current);
    assert_eq!(view.finance.account_krw, 0);
    assert_eq!(
        session.finance.next_due,
        Date {
            year: 2007,
            month: 5,
            day: 5
        }
    );
    assert_eq!(
        view.finance.next_payment_text.as_deref(),
        Some("5월 7일 250,000원")
    );
    assert_eq!(
        logged(&session, "통장에서 대출금 250,000원이 빠져나갔다"),
        1
    );
    assert_eq!(logged(&session, "밀렸다"), 0);
}

#[test]
fn sleep_travel_and_hospital_settle_exactly_once() {
    // 잠든 사이 마감.
    let mut asleep = session(8);
    asleep.clock = GameDateTime::new(2007, 4, 5, 14, 0).unwrap();
    asleep.player.vitals.stress = 10;
    asleep.perform_sleep(240).unwrap();
    assert_eq!(logged(&asleep, "250,000원이 밀렸다"), 1);
    assert_eq!(asleep.finance.stage, LoanStage::Overdue);

    // 걷는 사이 마감.
    let mut walking = session(8);
    walking.clock = GameDateTime::new(2007, 4, 5, 16, 28).unwrap();
    walking.travel("neighbor_house").unwrap();
    assert_eq!(logged(&walking, "250,000원이 밀렸다"), 1);

    // 자정을 넘긴 잠은 이자를 하루치만 쌓는다.
    let mut overnight = session(8);
    overnight.clock = GameDateTime::new(2007, 3, 5, 22, 0).unwrap();
    overnight.perform_sleep(480).unwrap();
    assert_eq!(overnight.finance.interest_units, 12_000_000 * 750);

    // 입원 중에 흐른 시간도 그대로 정산한다.
    let mut hospital = session(8);
    hospital.clock = GameDateTime::new(2007, 4, 5, 16, 0).unwrap();
    hospital.status = GameStatus::Hospitalized;
    hospital.advance_minutes(60);
    assert_eq!(hospital.finance.stage, LoanStage::Overdue);
}

#[test]
fn reminder_arrives_once_at_opening_time() {
    let mut session = session(8);
    session.clock = GameDateTime::new(2007, 4, 1, 12, 0).unwrap();
    session.advance_minutes(3 * 24 * 60);
    assert_eq!(
        logged(
            &session,
            "4월 5일에 250,000원이 빠져나간다. 통장에는 0원이 있다."
        ),
        1
    );
}

#[test]
fn finance_settlement_never_draws_dice() {
    let mut owing = session(77);
    let mut paid = session(77);
    let payoff = paid.finance.payoff_krw();
    paid.finance.pay(payoff);
    for session in [&mut owing, &mut paid] {
        session.storage_items.clear();
        session.advance_minutes(130 * 24 * 60);
    }
    assert!(matches!(owing.finance.stage, LoanStage::Residual { .. }));
    assert!(!owing.finance.boat_owned);
    assert!(owing.finance.credit_recorded);
    assert_eq!(owing.rng.state(), paid.rng.state());
    assert_eq!(owing.weather, paid.weather);
    let view = owing.view().finance;
    assert_eq!(view.level, crate::player::VitalLevel::Danger);
    assert_eq!(view.unpaid_krw, view.debt_krw);
    assert!(view.next_payment_text.is_none());
    assert_eq!(view.boat_text, "팔렸다");
}

#[test]
fn saves_continue_identically_around_each_settlement() {
    // 알림, 마감, 자정, 독촉, 최고장, 상실, 매각, 기록 등록의 바로 앞뒤.
    for (month, day, hour, minute) in [
        (4, 2, 9, 29),
        (4, 5, 16, 29),
        (4, 5, 16, 30),
        (4, 5, 23, 59),
        (4, 12, 16, 29),
        (5, 7, 16, 29),
        (5, 21, 16, 29),
        (6, 20, 16, 29),
        (7, 5, 16, 29),
        (7, 5, 16, 30),
    ] {
        let mut session = session(3);
        let target = GameDateTime::new(2007, month, day, hour, minute).unwrap();
        while session.clock < target {
            session.advance_minutes(1);
        }
        session.player.vitals.health = 100;
        let mut loaded = restore(&session);
        assert_eq!(loaded.finance, session.finance);
        assert_eq!(loaded.view(), session.view());
        session.advance_minutes(600);
        loaded.advance_minutes(600);
        assert_eq!(
            loaded.view(),
            session.view(),
            "{month}/{day} {hour}:{minute}"
        );
        assert_eq!(loaded.finance, session.finance);
    }
}

#[test]
fn old_saves_get_a_fresh_loan_from_the_saved_date() {
    let mut session = session(3);
    session.clock = GameDateTime::new(2008, 1, 20, 9, 0).unwrap();
    session.night_away_minutes = 0;
    let json = session.to_save(1).to_json().unwrap();
    let mut raw: serde_json::Value = serde_json::from_str(&json).unwrap();
    raw["state"].as_object_mut().unwrap().remove("finance");
    let save = SaveFile::from_json(&raw.to_string()).unwrap();
    let loaded = GameSession::from_save(content(), save).unwrap();
    assert_eq!(loaded.finance.stage, LoanStage::Current);
    assert_eq!(loaded.finance.payoff_krw(), 12_000_000);
    assert_eq!(
        loaded.finance.next_due,
        Date {
            year: 2008,
            month: 3,
            day: 5
        }
    );
    assert_eq!(logged(&loaded, "첫 상환일은 3월 5일이다"), 1);
    // 다시 저장하면 새로 만들지 않는다.
    assert_eq!(logged(&restore(&loaded), "첫 상환일은 3월 5일이다"), 1);
}

#[test]
fn broken_finance_saves_are_rejected() {
    let mut save = session(3).to_save(1);
    save.state.finance.as_mut().unwrap().account_krw = -1;
    assert!(matches!(
        GameSession::from_save(content(), save),
        Err(SaveError::InvalidFinanceState)
    ));
}
