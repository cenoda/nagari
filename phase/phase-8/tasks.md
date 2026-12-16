# Phase 8 Tasks

Status: **Done.** Manual acceptance confirmed on 2026-12-16. The three decisions in spec.md were approved on 2026-12-16.

## 8.1 Dates, content and ledger

- [x] Add the date-only type. Test month ends, leap day, year change and weekdays.
- [x] Add `content/finance.json`, its loader and `bank_branch`. Confirm the file is bundled in the Tauri build. Test each rejection.
- [x] Add `finance.rs`: accrual, payment, billing, escalation and relaxation. Test both reference timelines to the won.
- [x] Test partial debits, early repayment, the final smaller installment, payoff from each stage, restoring during `Accelerated`, sale surplus, and a due date on a weekend and on a fixed holiday.

## 8.2 Session and saves

- [x] Call finance last in `tick_minute`. Test that RNG use and earlier event order are unchanged, and that sleep, travel and hospitalisation crossing 16:30 and midnight each settle exactly once.
- [x] Add the three commands. Test window edges (09:29, 09:30, 16:25, 16:29, 16:30), weekends, holidays and unchanged state on every rejection.
- [x] Save and restore in every stage, just before and after 16:30 and midnight. Test a save without `finance` at a late date, and each malformed case.

## 8.3 Shell, CLI and UI

- [x] Register the commands with autosave, extend `types.ts`, add CLI commands and help.
- [x] Add `src/ui/finance.ts`, the left-column line and the window section. Check light and dark themes and keyboard shortcuts.
- [x] Add a window visit to the smoke playtest.

## 8.4 Verification

- [x] Run the balance acceptance and record the numbers here.
- [x] Run `cargo fmt --all`, `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `pnpm build` and `pnpm playtest:smoke`.
- [x] Update design.md and todo.md. Leave manual acceptance open until the decision-maker confirms it in `pnpm tauri dev`.

## Verification notes

- Passed: fmt, check, clippy with `-D warnings`, 257 tests (244 core, 7 CLI, 6 shell), `pnpm build` and the smoke playtest. Both reference timelines match to the won.
- The smoke playtest checks the closed window on 1 March. Deposit, repayment and the final-notice display were also checked in the real app from prepared saves, the display in both themes. The boat sale and payoff were only checked by core tests.
- Balance, 120 seeds per season, temporary bot (removed). It rotates three home-cooked meals, works harbor jobs, fishes, and deposits about weekly and near the due date:

| Period | Deaths | All three installments on time | Saved per 30 days before repayment | After repayment |
|---|---:|---:|---:|---:|
| 2007-03-01 to 06-06 | 0 | 119/120 | about 630,000 | about 400,000 |
| 2007-12-01 to 2008-03-06 | 0 | 119/120 | about 547,000 | about 312,000 |

- The one late run per season was a bot quirk: it skips deposits under 1,000 won and fell 300 and 800 won short.
- This bot earns more than the one behind the 430,000 estimate, so the target (80%) is met but the installment may feel light to an efficient player. No change was made.
- Manual acceptance in `pnpm tauri dev` confirmed by the decision-maker on 2026-12-16.
