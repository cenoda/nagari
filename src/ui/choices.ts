// 할 일·갈 곳 선택지 목록과 수면 시간 선택 오버레이.

import { invoke } from "@tauri-apps/api/core";

import type {
  ActionView,
  CommandResult,
  ExitView,
  GameView,
  SleepOptionView,
} from "../types.ts";
import { element, moneyFormatter, requireElement } from "./dom.ts";

interface Choice {
  label: string;
  meta: string;
  hint: string;
  warning?: string;
  locked?: boolean;
  run?: () => Promise<CommandResult>;
  onSelect?: () => void;
}

function actionChoice(action: ActionView): Choice {
  const meta = [`${action.estimatedMinutes}분`, `성공 ${action.successChance}%`];
  if (action.costKrw > 0) {
    meta.push(`${moneyFormatter.format(action.costKrw)}원`);
  }
  if (action.ingredientsText) {
    meta.push(action.ingredientsText);
  }
  // 닫힌 안내 → 막힌 사유 → 돈 부족 순으로 보여 준다.
  const warning = !action.open
    ? (action.closedReason ?? undefined)
    : action.blockedReason !== null
      ? action.blockedReason
      : action.canAfford
        ? undefined
        : "돈이 모자란다";
  return {
    label: action.name,
    meta: meta.join(" · "),
    hint: action.description,
    warning,
    locked: !action.open || action.blockedReason !== null || !action.canAfford,
    run: () => invoke<CommandResult>("perform_action", { actionId: action.id }),
  };
}

function exitChoice(exit: ExitView, currentZone: string): Choice {
  const slower = exit.estimatedMinutes > exit.baseMinutes;
  const locked = exit.lockedReason !== null;
  const meta = [`${exit.estimatedMinutes}분`];
  if (exit.zoneName !== currentZone) {
    meta.unshift(exit.zoneName);
  }
  if (exit.fuelCostKrw !== null) {
    meta.push(`유류비 ${moneyFormatter.format(exit.fuelCostKrw)}원`);
  }
  return {
    label: exit.name,
    meta: meta.join(" · "),
    hint: locked
      ? (exit.lockedReason ?? "")
      : slower
        ? `평소 ${exit.baseMinutes}분 걸리는 길이 지금은 ${exit.estimatedMinutes}분 걸린다.`
        : `${exit.zoneName} ${exit.name}`,
    warning: locked ? exit.lockedReason ?? undefined : slower ? `평소 ${exit.baseMinutes}분` : undefined,
    locked,
    run: () => invoke<CommandResult>("perform_travel", { targetLocationId: exit.locationId }),
  };
}

export interface ChoicesControllerDeps {
  isBusy: () => boolean;
  runCommand: (command: () => Promise<CommandResult>) => Promise<boolean>;
}

export interface ChoicesController {
  renderChoices(view: GameView): void;
  isSleepOpen(): boolean;
  closeSleepDialog(): void;
  clickShortcut(index: number): boolean;
  setBusy(value: boolean): void;
}

export function createChoicesController(deps: ChoicesControllerDeps): ChoicesController {
  const actionsHeading = requireElement<HTMLHeadingElement>("actions-heading");
  const actions = requireElement<HTMLOListElement>("actions");
  const exitsHeading = requireElement<HTMLHeadingElement>("exits-heading");
  const exits = requireElement<HTMLOListElement>("exits");
  const choicesEmpty = requireElement<HTMLParagraphElement>("choices-empty");
  const sleepOverlay = requireElement<HTMLDivElement>("sleep-overlay");
  const sleepOptionsEl = requireElement<HTMLDivElement>("sleep-options");
  const closeSleep = requireElement<HTMLButtonElement>("close-sleep-button");

  /** 모든 선택지 버튼(busy 잠금 제어용). */
  let choiceButtons: HTMLButtonElement[] = [];
  /** 숫자 키 1~9 단축키 순서대로 놓인 실행 가능한 선택지 버튼. */
  let shortcutButtons: HTMLButtonElement[] = [];
  /** 수면 버튼. 숫자 키를 쓰지 않는다. */
  let sleepButtons: HTMLButtonElement[] = [];

  function isSleepOpen(): boolean {
    return !sleepOverlay.hidden;
  }

  function closeSleepDialog(): void {
    sleepOverlay.hidden = true;
  }

  function openSleepDialog(options: SleepOptionView[]): void {
    if (deps.isBusy() || options.length === 0) {
      return;
    }
    sleepButtons = [];
    sleepOptionsEl.replaceChildren(
      ...options.map((option) => {
        const button = element("button", "sleep-button", option.label);
        button.type = "button";
        button.addEventListener("click", () => {
          closeSleepDialog();
          void deps.runCommand(() =>
            invoke<CommandResult>("perform_sleep", { minutes: option.minutes }),
          );
        });
        sleepButtons.push(button);
        return button;
      }),
    );
    sleepOverlay.hidden = false;
    (sleepButtons[0] ?? closeSleep).focus();
  }

  function createChoice(choice: Choice): HTMLLIElement {
    const item = document.createElement("li");
    const button = element("button", "choice");
    button.type = "button";
    button.title = choice.hint;

    let shortcut = "";
    if (!choice.locked) {
      shortcutButtons.push(button);
      if (shortcutButtons.length <= 9) {
        shortcut = String(shortcutButtons.length);
      }
    }
    const key = element("span", "choice-key", shortcut);
    const label = element("span", "choice-label", choice.label);
    const meta = element("span", "choice-meta", choice.meta);
    if (choice.warning) {
      meta.append(element("span", "choice-warning", choice.warning));
    }
    button.append(key, label, meta);

    if (choice.locked) {
      button.dataset["locked"] = "true";
      button.disabled = true;
    }
    button.addEventListener("click", () => {
      if (choice.onSelect) {
        choice.onSelect();
      } else if (choice.run) {
        void deps.runCommand(choice.run);
      }
    });

    choiceButtons.push(button);
    item.append(button);
    return item;
  }

  function renderChoices(view: GameView): void {
    choiceButtons = [];
    shortcutButtons = [];

    const actionItems: HTMLLIElement[] = [];
    if (view.sleepOptions.length > 0) {
      const sleepOptions = view.sleepOptions;
      actionItems.push(
        createChoice({
          label: "잠들기",
          meta: "시간 선택",
          hint: "몇 시간 잘지 정한다.",
          onSelect: () => openSleepDialog(sleepOptions),
        }),
      );
    } else if (isSleepOpen()) {
      closeSleepDialog();
    }
    for (const action of view.actions) {
      actionItems.push(createChoice(actionChoice(action)));
    }
    if (view.status === "hospitalized") {
      actionItems.push(
        createChoice({
          label: "퇴원하기",
          meta: "시간이 들지 않는다",
          hint: "보건소에서 나가 다시 움직일 수 있게 된다.",
          run: () => invoke<CommandResult>("leave_hospital"),
        }),
      );
    }
    if (view.status === "deceased") {
      actionItems.push(
        createChoice({
          label: "새 게임",
          meta: "처음부터 다시 시작",
          hint: "자동 저장을 덮어쓰고 새 게임을 시작한다. 수동 슬롯은 유지된다.",
          run: () => invoke<CommandResult>("new_game", { seed: null }),
        }),
      );
    }
    const exitItems = view.exits.map((exit) => createChoice(exitChoice(exit, view.zone.name)));

    actions.replaceChildren(...actionItems);
    exits.replaceChildren(...exitItems);
    actionsHeading.hidden = actionItems.length === 0;
    exitsHeading.hidden = exitItems.length === 0;

    const empty = actionItems.length + exitItems.length === 0;
    choicesEmpty.hidden = !empty;
    choicesEmpty.textContent =
      view.status === "deceased" ? "더 이상 할 수 있는 일이 없다." : "지금은 할 수 있는 일이 없다.";
  }

  function clickShortcut(index: number): boolean {
    const button = shortcutButtons[index - 1];
    if (button && !button.disabled) {
      button.click();
      return true;
    }
    return false;
  }

  function setBusy(value: boolean): void {
    for (const button of choiceButtons) {
      button.disabled = value || button.dataset["locked"] === "true";
    }
    for (const button of sleepButtons) {
      button.disabled = value;
    }
  }

  closeSleep.addEventListener("click", closeSleepDialog);

  sleepOverlay.addEventListener("click", (event) => {
    if (event.target === sleepOverlay) {
      closeSleepDialog();
    }
  });

  return { renderChoices, isSleepOpen, closeSleepDialog, clickShortcut, setBusy };
}
