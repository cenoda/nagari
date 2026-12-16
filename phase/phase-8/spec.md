# Phase 8 — Debt and the bank account

Approved by the decision-maker on 2026-12-16 and implemented. Numbers remain provisional and live in `content/finance.json`.

Goal: give each month a deadline. The player must carry cash to a window that is only open on weekday daytimes, and missing that has consequences that unfold over months, not a game over. Tone: deadpan comedy about a get-rich plan meeting reality. No villain.

## Scope

In: one bank account, one boat loan, monthly auto-debit, arrears stages, loss of the boat, payoff, opening text, UI, CLI, save.

Out: deposit interest and products, new loans, transfers, debt restructuring, house rent, boat repair and boat fishing (Phase 9), NPC story about the seller, an ending screen. Do not add stubs for these.

## Approved decisions

1. **Installment 250,000 won a month**, principal 12,000,000 won. The rotating-diet bot saves about 430,000 in March (range 330,000–510,000) and 420,000 in January among survivors (290,000 counting deaths). This leaves roughly 180,000 a month in an average month. If never prepaid, the loan ends after 58 installments (January 2012), having cost 14,334,016 won. Boat fishing is meant to shorten that.
2. **The boat is transferred security (양도담보), not a mortgage**, and is sold by the co-op through a bid, not a court auction. See "2007 facts".
3. **House rent is deferred.** The March 2008 renewal needs rules for losing the home (storage, sleep, cooking). It should get its own phase before players reach that date. Do not mention a rent deadline in game text yet.

## 2007 facts

| Point | Finding | Used as |
|---|---|---|
| Boats under 20 t | Could not be mortgaged until the Small Vessel Mortgage Act (promulgated 2007-08-03, in force 2008-07-01). [Reason for amendment, law.go.kr](https://www.law.go.kr/LSW/lsRvsRsnListP.do?lsId=009325&chrClsCd=010102) | Transferred security. This choice is our inference, not a sourced co-op practice |
| Loan rate | Mutual-finance lenders averaged 7.52% at the end of 2007. [etoday](https://www.etoday.co.kr/news/view/327445) | 7.5% |
| Late surcharge | Nonghyup local co-op caps, about 2007–2009: 6 points to 31 days, 7 to 90 days, 9 after. [Seoul Shinmun](https://seoul.co.kr/news/society/2011/05/13/20110513009016) | Flat 7 points |
| Credit record | "Credit delinquent" label abolished 2005-04-28. Threshold reported as 3 months and 500,000 won by the government, 300,000 in one newspaper. [korea.kr](https://www.korea.kr/news/policyNewsView.do?newsId=70087804), [Hankook Ilbo](https://www.hankookilbo.com/news/article/200503070027536526) | 3 months, 500,000. Never use 신용불량자 as an official term |
| Acceleration | Later standard terms use two consecutive missed installments. No 2007 original, Suhyup rate sheet or notice period was found. [Hana Bank table](https://image.kebhana.com/cont/download/documents/provide/b000003061031_20161028_table.pdf) | Two missed. The 14-day notice and 30-day sale are game rules |
| Window hours | 09:30–16:30 is from general knowledge, not a source | 09:30–16:30 |

## Content

Add `content/finance.json`, loaded and validated like `balance.json`:

| Field | Value |
|---|---:|
| `principal_krw` | 12000000 |
| `installment_krw` | 250000 |
| `due_day` | 5 |
| `first_due_min_days` | 28 |
| `annual_rate_bp` / `late_surcharge_bp` | 750 / 700 |
| `window_opens_minute` / `window_closes_minute` | 570 / 990 |
| `window_minutes` | 10 |
| `reminder_days` | 3 |
| `dunning_days` | 7 |
| `acceleration_notice_days` / `sale_notice_days` | 14 / 30 |
| `boat_sale_krw` | 4500000 |
| `credit_months` / `credit_min_krw` | 3 / 500000 |
| `stress` | `overdue` 3, `dunned` 5, `final_notice` 10, `accelerated` 10, `boat_sold` 15, `paid_off` -30 |
| `fixed_holidays` | 01-01, 03-01, 05-01, 05-05, 06-06, 08-15, 10-03, 12-25 |
| `opening_lines` | Korean copy below |

Reject: non-positive amounts or day counts, negative rates, `due_day` outside 1–28, opening not before closing or outside 0–1439, invalid holiday dates, blank opening lines, and an installment not above one 31-day month of base interest.

Add optional `bank_branch` (bool, default false) to locations. Set it only on `auction_house` and extend its description to mention a small co-op window in one corner. At most one branch is allowed. Lunar holidays are left out on purpose.

A **banking day** is Monday–Friday and not a fixed holiday. 1 March 2007 is a holiday, so the window is shut on the first day.

## State

New module `crates/nagari-core/src/finance.rs` (split only if it outgrows the size guideline). It owns definitions, state and pure ledger rules, with no RNG and no knowledge of location. `session/` only calls it, applies stress and writes logs. Put banking commands in `session/banking.rs`.

Add a small date-only type to `time.rs` (ordering, weekday, epoch days, add days, add months) instead of repeating date maths.

`FinanceState`:
- `account_krw: i64`
- `principal_krw: i64`
- `interest_units: i64`, where 1 won = 3,650,000 units (365 × 10,000)
- `next_due: Date`, always the nominal 5th
- `unpaid: Vec<{ due, remaining_krw }>`, oldest first. `due` is the date it was actually billed
- `stage`: `Current`, `Overdue`, `Dunned`, `FinalNotice { accelerate_on }`, `Accelerated { sale_on }`, `Residual { since }`, `PaidOff`
- `boat_owned: bool`
- `credit_recorded: bool`

Definitions: interest won = floor(`interest_units` / 3,650,000). Payoff = principal + interest won. Unpaid total = sum of `remaining_krw`. **Amount owed now** = payoff in `Residual`, otherwise the unpaid total.

## Ledger rules

**Payment of X** (from the account, wallet or sale; never above payoff):
1. Reduce interest first, then principal.
2. Independently reduce `unpaid` from the oldest, dropping rows that reach zero. In `Current` there are none, so the payment is an early repayment. It does not replace the next installment, and the UI must say so.
3. If payoff is now zero, clear the fractional units and `unpaid` and enter `PaidOff`.
4. Otherwise relax the stage:
   - `unpaid` empty and stage is not `Residual`: `Current`. This also cancels an acceleration and the sale.
   - `Dunned`, if its oldest row was cleared but another remains: `Overdue`.
   - `FinalNotice`, if fewer than two rows remain: `Overdue`.
   - `Accelerated` stays until every row is cleared.

**Every midnight**, for the day just ended: add `principal × annual_rate_bp + late_base × late_surcharge_bp`. `late_base` is the principal in `Accelerated` and `Residual`, otherwise the unpaid total. Nothing accrues in `PaidOff`.

**09:30, `reminder_days` before the effective due date**, when not `Residual` or `PaidOff`: one reminder with the amount and the current balance. The effective due date is the first banking day on or after `next_due`.

**16:30 on each banking day**, in this order:
1. If not `Residual` and today ≥ `next_due`: bill `min(installment, payoff − unpaid total)` if positive, and move `next_due` one month on.
2. Auto-debit `min(account, amount owed now)` as a payment. Partial debits are allowed.
3. Escalate by at most one step, then apply that step's stress and log:
   - `Accelerated` and today ≥ `sale_on`: sell the boat. `boat_owned` = false, pay `min(boat_sale_krw, payoff)`, put any surplus in the account. If debt remains, set `Residual { since: oldest unpaid due }` and clear `unpaid`.
   - `FinalNotice` and today ≥ `accelerate_on`: `Accelerated { sale_on: today + 30 }`.
   - Two or more unpaid rows and stage below `FinalNotice`: `FinalNotice { accelerate_on: today + 14 }`.
   - One unpaid row, at least 7 days old, in `Overdue`: `Dunned`.
   - Any unpaid row in `Current`: `Overdue`.
4. If not yet recorded, the oldest unpaid date (or `Residual.since`) is at least 3 calendar months past, and the amount owed now is ≥ 500,000: set `credit_recorded`. Clear it as soon as nothing is owed. It has no mechanical effect in this phase beyond text, because there is nothing to borrow.

Being hospitalised or asleep does not stop any of this. Death does.

`Residual` has no more installments. The player pays at the window, and any money left in the account is taken at the next close. Life goes on without the boat; paying it all off still reaches `PaidOff`.

Call finance last in `tick_minute`, after theft, so existing order and RNG use do not change.

## Commands

`bank_deposit(amount)`, `bank_withdraw(amount)`, `bank_repay(amount)` (from the wallet). Each takes one turn and `window_minutes`. Move the money **before** ticking, as storage transfers do, so a deposit begun at 16:25 counts at 16:30.

Reject before any change: not alive, not at the branch, window closed, amount below 1, too little cash or balance, repayment above payoff, repayment when `PaidOff`. Closed reasons come from the core: `창구는 평일 9시 30분부터 4시 30분까지다`, `오늘은 쉬는 날이다`.

Include account balance and payoff in the turn snapshot so automatic changes show as `통장` and `남은 빚` in the change line.

## Start and old saves

A new game starts with account 0, the loan at full principal, the boat owned, and `next_due` at the first 5th at least 28 days after the start. From 1 March 2007 that is 5 April. Starting cash stays 30,000 won.

Keep save version 1 and add `finance: Option<FinanceState>` with a serde default. When it is missing, build the same opening state from the saved clock and add one log line explaining the loan, so nobody loads straight into arrears.

Reject saves with: negative amounts, zero unpaid rows, unpaid rows out of date order or in the future, unpaid total above payoff, an invalid `next_due`, a stage that contradicts its data (`Current` with unpaid rows, `PaidOff` with debt, `Residual` with a boat or unpaid rows, any earlier stage without a boat), or `credit_recorded` with nothing owed. Do not compare saved values with `installment_krw` or `due_day`, so later tuning does not invalidate saves.

## View and UI

`GameView.finance` is always present: account, payoff, stage label and level (`fine` / `caution` / `danger`), next due text and amount, unpaid total, deadline text for the two dated stages, boat text, credit text, and `branch` (null away from the window; otherwise open flag, closed reason, and whether each command is usable). All wording and severity come from Rust. Levels: `Current` and `PaidOff` fine; `Overdue` and `Dunned` caution; the rest danger.

- New `src/ui/finance.ts`, wired from `main.ts`.
- One line under the body conditions in the left column: balance, next payment or current deadline.
- At the branch, a `수협 창구` section after the storage block: amount input, `넣기`, `찾기`, `빚 갚기`, and a short breakdown of the debt. When closed, show the reason and disable the buttons.
- Follow existing colours, shortcuts and cash-input behaviour.
- CLI: `bank-deposit`, `bank-withdraw`, `repay`, and finance lines in `state`.

## Draft Korean copy

Opening (`opening_lines`, after the existing first log lines):
- `뭍 생활을 정리하고 섬에 들어왔다. 계획은 단순했다. 배를 산다. 고기를 잡는다. 떼돈을 번다.`
- `전 재산에 수협 대출 1,200만 원을 얹어 중고 어선을 샀다. 시동을 걸자 배는 기침을 한 번 하고 조용해졌다.`
- `배는 선착장에 묶여 있다. 이자는 묶여 있지 않다.`
- `매달 5일, 통장에서 25만 원이 빠져나간다. 첫 상환일은 4월 5일이다.`

The amounts and dates in these lines must be filled from the definition and state, through the placeholders `{principal}`, `{due_day}`, `{installment}` and `{first_due}`. Reject unknown placeholders.

Events:
- Reminder: `수협에서 문자가 왔다. 4월 5일에 250,000원이 빠져나간다. 통장에는 80,000원이 있다.`
- Debited: `통장에서 대출금 250,000원이 빠져나갔다.`
- Overdue: `통장 잔액이 모자랐다. 170,000원이 밀렸다.`
- Dunned: `수협에서 전화가 왔다. 목소리는 친절했다. 그래서 더 무서웠다.`
- Final notice: `최고장이 왔다. 5월 21일까지 밀린 돈을 갚지 않으면 배를 지키기 어렵다.`
- Notice cancelled: `최고장은 없던 일이 됐다. 아직 250,000원이 밀려 있다.`
- Accelerated: `기한의 이익을 잃었다. 이익을 본 기억은 없다. 밀린 돈을 다 갚지 않으면 6월 20일에 배가 팔린다.`
- Sold: `배가 4,500,000원에 팔렸다. 한 번도 바다에 나가 보지 못한 배였다. 빚은 7,845,616원 남았다.`
- Credit: `연체 기록이 은행연합회에 올라갔다.`
- Restored: `밀린 돈을 다 갚았다. 배는 아직 내 것이다. 여전히 고장 나 있지만.`
- Paid off: `빚을 다 갚았다. 창구 직원이 도장을 찍고 작게 박수를 쳤다.`

Payoff only logs this and relieves stress. The ending scene comes later; the saved `PaidOff` stage is enough for it to detect.

## Reference timelines

Checked with a throwaway simulation of the rules above. Use them as tests.

Always 250,000 in the account before each close:
- 2007-04-05: principal 11,836,301, interest 0 (35 days cost 86,301).
- 2012-01-05: paid off at the 58th billing, 14,334,016 paid in total.

Never paying:

| Date | Result | Interest won |
|---|---|---:|
| 2007-04-05 Thu | `Overdue`, unpaid 250,000 | 86,301 |
| 2007-04-12 Thu | `Dunned` | 103,897 |
| 2007-05-07 Mon | `FinalNotice`, unpaid 500,000 (the 5th is a Saturday) | 166,739 |
| 2007-05-21 Mon | `Accelerated` | 202,602 |
| 2007-06-20 Wed | Boat sold, `Residual`, principal 7,845,616 | 0 |
| 2007-07-05 Thu | Credit record | 46,751 |

After that, depositing 300,000 on the first of each month from August 2007 clears the rest on 2010-03-02. The path without the boat can be finished.

## Balance acceptance

Rerun the rotating-diet bot for 90 days from 1 March with weekly trips to the window, over at least 100 seeds. Target: at least 80% of surviving runs meet all installments billed in that period. Report the result, including deaths. If it misses, propose an installment change instead of changing food or wages.
