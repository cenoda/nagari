// 바다 날씨·배 수리·항구 게시판·여객선 안내 렌더링. 규칙과 문구는 코어가 정한다.

import { invoke } from "@tauri-apps/api/core";

import type { CommandResult, GameView } from "../types.ts";
import { element, moneyFormatter, requireElement } from "./dom.ts";

export interface SeaControllerDeps {
  isBusy: () => boolean;
  runCommand: (command: () => Promise<CommandResult>) => Promise<boolean>;
}

export interface SeaController {
  render(view: GameView): void;
  setBusy(value: boolean): void;
}

export function createSeaController(deps: SeaControllerDeps): SeaController {
  const boatStatus = requireElement<HTMLParagraphElement>("boat-status");
  const board = requireElement<HTMLElement>("harbor-board");
  const boardList = requireElement<HTMLUListElement>("harbor-board-list");
  const ferryNotice = requireElement<HTMLParagraphElement>("ferry-notice");
  const repair = requireElement<HTMLElement>("boat-repair");
  const repairClosed = requireElement<HTMLParagraphElement>("repair-closed");
  const repairDetails = requireElement<HTMLUListElement>("repair-details");
  const repairBlocked = requireElement<HTMLParagraphElement>("repair-blocked");
  const repairButton = requireElement<HTMLButtonElement>("repair-boat-button");

  /** 코어가 허락한 수리. 렌더링마다 갱신한다. */
  let allowed = false;

  function updateButton(): void {
    repairButton.disabled = deps.isBusy() || !allowed;
  }

  function line(label: string, value: string): HTMLLIElement {
    const row = element("li", "finance-line");
    row.append(element("span", "finance-label", label), element("span", "finance-value", value));
    return row;
  }

  function pad(hour: number): string {
    return String(hour).padStart(2, "0");
  }

  function render(view: GameView): void {
    boatStatus.textContent = `배: ${view.boat.label}`;

    const harbor = view.harborBoard;
    board.hidden = harbor === null;
    if (harbor !== null) {
      boardList.replaceChildren(
        line("지금 바다", harbor.seaLabel),
        line("앞바다", harbor.nearDeparture),
        line("먼바다", harbor.openDeparture),
        line("예보", `${harbor.todayForecast} / ${harbor.tomorrowForecast}`),
      );
    }

    const ferry = view.ferry;
    ferryNotice.hidden = ferry === null;
    ferryNotice.textContent = ferry?.text ?? "";
    ferryNotice.dataset["cancelled"] = ferry?.cancelled === true ? "true" : "false";

    const repairView = view.repair;
    repair.hidden = repairView === null;
    if (repairView === null) {
      allowed = false;
      updateButton();
      return;
    }
    repairClosed.hidden = repairView.closedReason === null;
    repairClosed.textContent = repairView.closedReason ?? "";
    repairDetails.replaceChildren(
      line("수리비", `${moneyFormatter.format(repairView.costKrw)}원`),
      line("기간", `${repairView.repairDays}일 (맡기는 데 ${repairView.handoverMinutes}분)`),
      line("영업", `${pad(repairView.opensHour)}:00–${pad(repairView.closesHour)}:00`),
    );
    repairBlocked.hidden = repairView.blockedReason === null;
    repairBlocked.textContent = repairView.blockedReason ?? "";
    allowed = repairView.canRepair;
    updateButton();
  }

  repairButton.addEventListener("click", () => {
    void deps.runCommand(() => invoke<CommandResult>("repair_boat"));
  });

  return { render, setBusy: updateButton };
}
