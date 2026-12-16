// 수협 통장·대출 요약과 창구 렌더링. 금액 규칙과 문구는 코어가 정한다.

import { invoke } from "@tauri-apps/api/core";

import type { CommandResult, FinanceView } from "../types.ts";
import { element, moneyFormatter, requireElement } from "./dom.ts";

export interface FinanceControllerDeps {
  isBusy: () => boolean;
  runCommand: (command: () => Promise<CommandResult>) => Promise<boolean>;
}

export interface FinanceController {
  render(finance: FinanceView): void;
  setBusy(value: boolean): void;
}

function won(amount: number): string {
  return `${moneyFormatter.format(amount)}원`;
}

export function createFinanceController(deps: FinanceControllerDeps): FinanceController {
  const summary = requireElement<HTMLUListElement>("finance-summary");
  const section = requireElement<HTMLElement>("bank");
  const closed = requireElement<HTMLParagraphElement>("bank-closed");
  const details = requireElement<HTMLUListElement>("bank-details");
  const input = requireElement<HTMLInputElement>("bank-amount");
  const note = requireElement<HTMLParagraphElement>("bank-note");

  const commands = [
    { button: requireElement<HTMLButtonElement>("bank-deposit-button"), name: "bank_deposit" },
    { button: requireElement<HTMLButtonElement>("bank-withdraw-button"), name: "bank_withdraw" },
    { button: requireElement<HTMLButtonElement>("bank-repay-button"), name: "bank_repay" },
  ];
  /** 코어가 허락한 명령. `commands`와 같은 순서다. */
  let allowed = [false, false, false];

  function parseAmount(): number | null {
    const raw = input.value.trim();
    const amount = Number(raw);
    return raw !== "" && Number.isInteger(amount) ? amount : null;
  }

  function updateButtons(): void {
    const locked = deps.isBusy() || parseAmount() === null;
    commands.forEach(({ button }, index) => {
      button.disabled = locked || allowed[index] !== true;
    });
  }

  function line(label: string, value: string, level = "fine"): HTMLLIElement {
    const row = element("li", `finance-line level-${level}`);
    row.append(element("span", "finance-label", label), element("span", "finance-value", value));
    return row;
  }

  function render(finance: FinanceView): void {
    const rows = [line("통장", won(finance.accountKrw))];
    if (finance.unpaidKrw > 0) {
      rows.push(line(finance.stageLabel, won(finance.unpaidKrw), finance.level));
    }
    if (finance.nextPaymentText !== null) {
      rows.push(line("상환", finance.nextPaymentText));
    }
    if (finance.deadlineText !== null) {
      rows.push(element("li", `finance-deadline level-${finance.level}`, finance.deadlineText));
    }
    summary.replaceChildren(...rows);

    const branch = finance.branch;
    section.hidden = branch === null;
    if (branch === null) {
      allowed = [false, false, false];
      updateButtons();
      return;
    }
    closed.hidden = branch.closedReason === null;
    closed.textContent = branch.closedReason ?? "";
    const detailRows = [
      line("통장 잔액", won(finance.accountKrw)),
      line("남은 빚", won(finance.debtKrw)),
      line("상태", finance.stageLabel, finance.level),
      line("배", finance.boatText),
    ];
    if (finance.creditText !== null) {
      detailRows.push(line("신용", finance.creditText, "danger"));
    }
    details.replaceChildren(...detailRows);
    note.hidden = branch.repayNote === null;
    note.textContent = branch.repayNote ?? "";
    allowed = [branch.canDeposit, branch.canWithdraw, branch.canRepay];
    updateButtons();
  }

  input.addEventListener("input", updateButtons);
  for (const { button, name } of commands) {
    button.addEventListener("click", () => {
      const amount = parseAmount();
      if (amount === null) {
        return;
      }
      void deps.runCommand(() => invoke<CommandResult>(name, { amount }));
    });
  }

  return { render, setBusy: updateButtons };
}
