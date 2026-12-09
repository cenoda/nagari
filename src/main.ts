// UI 진입점. 렌더링·입력·Tauri IPC만 담당하며 게임 규칙은 코어에 있다.

import { invoke } from "@tauri-apps/api/core";

import type {
  ActionView,
  ChangeView,
  ExitView,
  GameStatus,
  GameView,
  LogView,
  PlayerView,
} from "./types.ts";

type VitalKey = "health" | "hunger" | "temperature" | "stress" | "pain";

interface VitalRow {
  key: VitalKey;
  bar: HTMLElement;
  value: HTMLElement;
}

const VITAL_DEFS: ReadonlyArray<{ key: VitalKey; label: string; hint?: string }> = [
  { key: "health", label: "체력" },
  { key: "hunger", label: "허기" },
  { key: "temperature", label: "체온", hint: "0 추움 · 50 쾌적 · 100 더움" },
  { key: "stress", label: "스트레스" },
  { key: "pain", label: "고통" },
];

function requireElement<T extends HTMLElement>(id: string): T {
  const element = document.getElementById(id);
  if (!element) {
    throw new Error(`#${id} 요소를 찾을 수 없다`);
  }
  return element as T;
}

const app = requireElement<HTMLDivElement>("app");
const ui = {
  date: requireElement<HTMLSpanElement>("status-date"),
  time: requireElement<HTMLSpanElement>("status-time"),
  weather: requireElement<HTMLSpanElement>("status-weather"),
  place: requireElement<HTMLSpanElement>("status-place"),
  money: requireElement<HTMLSpanElement>("status-money"),
  turn: requireElement<HTMLSpanElement>("status-turn"),
  flag: requireElement<HTMLSpanElement>("status-flag"),
  restart: requireElement<HTMLButtonElement>("restart-button"),
  vitals: requireElement<HTMLUListElement>("vitals"),
  muscle: requireElement<HTMLElement>("readout-muscle"),
  season: requireElement<HTMLElement>("readout-season"),
  sceneTitle: requireElement<HTMLHeadingElement>("scene-title"),
  sceneZone: requireElement<HTMLSpanElement>("scene-zone"),
  description: requireElement<HTMLParagraphElement>("location-description"),
  latestEvents: requireElement<HTMLUListElement>("latest-events"),
  latestChanges: requireElement<HTMLUListElement>("latest-changes"),
  historyDetails: requireElement<HTMLDetailsElement>("history-details"),
  historySummary: requireElement<HTMLElement>("history-summary"),
  log: requireElement<HTMLOListElement>("log"),
  exits: requireElement<HTMLDivElement>("exits"),
  exitsEmpty: requireElement<HTMLParagraphElement>("exits-empty"),
  actions: requireElement<HTMLDivElement>("actions"),
  actionsEmpty: requireElement<HTMLParagraphElement>("actions-empty"),
  notice: requireElement<HTMLDivElement>("notice"),
};

const moneyFormatter = new Intl.NumberFormat("ko-KR");

let busy = false;

function createVitalRows(container: HTMLUListElement): VitalRow[] {
  return VITAL_DEFS.map(({ key, label, hint }) => {
    const row = document.createElement("li");
    row.className = "vital";
    if (hint) {
      row.title = hint;
    }

    const name = document.createElement("span");
    name.className = "vital-name";
    name.textContent = label;

    const track = document.createElement("span");
    track.className = "vital-track";
    const bar = document.createElement("span");
    bar.className = "vital-bar";
    track.append(bar);

    const value = document.createElement("span");
    value.className = "vital-value";
    value.textContent = "0";

    row.append(name, track, value);
    container.append(row);
    return { key, bar, value };
  });
}

const vitalRows = createVitalRows(ui.vitals);

function renderVitals(player: PlayerView): void {
  for (const row of vitalRows) {
    const value = player[row.key];
    row.value.textContent = String(value);
    row.bar.style.width = `${value}%`;
  }
  ui.muscle.textContent = String(player.muscle);
}

function renderLatest(events: LogView[], changes: ChangeView[]): void {
  const eventFragment = document.createDocumentFragment();
  for (const entry of events) {
    const item = document.createElement("li");
    item.className = `latest-event log-${entry.kind}`;
    item.textContent = entry.text;
    eventFragment.append(item);
  }
  ui.latestEvents.replaceChildren(eventFragment);

  const changeFragment = document.createDocumentFragment();
  for (const change of changes) {
    const chip = document.createElement("li");
    chip.className = `change-chip change-${change.tone}`;

    const label = document.createElement("span");
    label.className = "change-label";
    label.textContent = change.label;

    const value = document.createElement("span");
    value.className = "change-value";
    value.textContent = change.value;

    chip.append(label, value);
    changeFragment.append(chip);
  }
  ui.latestChanges.replaceChildren(changeFragment);
  ui.latestChanges.hidden = changes.length === 0;
}

function renderHistory(entries: LogView[]): void {
  ui.historySummary.textContent = `이전 기록 보기 (${entries.length}건)`;

  const fragment = document.createDocumentFragment();
  for (const entry of entries) {
    const item = document.createElement("li");
    item.className = `log-entry log-${entry.kind}`;

    const stamp = document.createElement("span");
    stamp.className = "log-stamp";
    stamp.textContent = entry.timeText;

    const text = document.createElement("span");
    text.className = "log-text";
    text.textContent = entry.text;

    item.append(stamp, text);
    fragment.append(item);
  }
  ui.log.replaceChildren(fragment);
  if (ui.historyDetails.open) {
    ui.log.scrollTop = ui.log.scrollHeight;
  }
}

ui.historyDetails.addEventListener("toggle", () => {
  if (ui.historyDetails.open) {
    ui.log.scrollTop = ui.log.scrollHeight;
  }
});

function createChoiceButton(label: string, meta: string, hint: string): HTMLButtonElement {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "choice";
  button.title = hint;

  const title = document.createElement("span");
  title.className = "choice-label";
  title.textContent = label;

  const detail = document.createElement("span");
  detail.className = "choice-meta";
  detail.textContent = meta;

  button.append(title, detail);
  return button;
}

function renderExits(exits: ExitView[]): void {
  const fragment = document.createDocumentFragment();
  for (const exit of exits) {
    const button = createChoiceButton(
      exit.name,
      `${exit.zoneName} · ${exit.estimatedMinutes}분`,
      exit.estimatedMinutes === exit.baseMinutes
        ? `${exit.zoneName} ${exit.name}으로 이동한다.`
        : `${exit.zoneName} ${exit.name}으로 이동한다. (기본 ${exit.baseMinutes}분, 지금 조건 ${exit.estimatedMinutes}분)`,
    );
    button.addEventListener("click", () => {
      void runCommand(() =>
        invoke<GameView>("perform_travel", { targetLocationId: exit.locationId }),
      );
    });
    fragment.append(button);
  }
  ui.exits.replaceChildren(fragment);
  ui.exitsEmpty.hidden = exits.length > 0;
}

function formatActionMeta(action: ActionView): string {
  const parts = [`${action.estimatedMinutes}분`, `성공 ${action.successChance}%`];
  if (action.costKrw > 0) {
    const costLabel = `${moneyFormatter.format(action.costKrw)}원`;
    parts.push(action.canAfford ? costLabel : `${costLabel} (부족)`);
  }
  return parts.join(" · ");
}

function renderActions(actions: ActionView[], status: GameStatus): void {
  const fragment = document.createDocumentFragment();
  for (const action of actions) {
    const hint =
      action.costKrw > 0 && !action.canAfford
        ? `${action.description} (소지금 ${moneyFormatter.format(action.costKrw)}원이 필요하다.)`
        : action.description;
    const button = createChoiceButton(action.name, formatActionMeta(action), hint);
    if (!action.canAfford) {
      button.dataset["locked"] = "true";
      button.disabled = true;
    }
    button.addEventListener("click", () => {
      void runCommand(() => invoke<GameView>("perform_action", { actionId: action.id }));
    });
    fragment.append(button);
  }

  if (status === "hospitalized") {
    const button = createChoiceButton(
      "퇴원하기",
      "턴을 쓰지 않는다",
      "보건소에서 나가 회복한 몸으로 돌아간다.",
    );
    button.addEventListener("click", () => {
      void runCommand(() => invoke<GameView>("leave_hospital"));
    });
    fragment.append(button);
  }

  ui.actions.replaceChildren(fragment);
  ui.actionsEmpty.hidden = fragment.childElementCount > 0;
  ui.actionsEmpty.textContent =
    status === "deceased" ? "더 이상 할 수 있는 일이 없다." : "이 장소에서 할 수 있는 일이 없다.";
}

function render(view: GameView): void {
  ui.date.textContent = view.dateText;
  ui.time.textContent = view.timeText;
  ui.weather.textContent = `${view.weather.label} · ${view.weather.temperatureC}°C`;
  ui.place.textContent = `${view.zone.name} · ${view.location.name}`;
  ui.money.textContent = `${moneyFormatter.format(view.player.moneyKrw)}원`;
  ui.turn.textContent = `${view.turn}턴`;
  ui.flag.textContent = view.statusLabel;
  ui.flag.dataset["state"] = view.status;
  ui.season.textContent = view.seasonLabel;
  ui.sceneTitle.textContent = view.location.name;
  ui.sceneZone.textContent = view.zone.name;
  ui.description.textContent = view.location.description;

  renderVitals(view.player);
  renderLatest(view.latestEvents, view.latestChanges);
  renderHistory(view.log);
  renderExits(view.exits);
  renderActions(view.actions, view.status);
}

function describeError(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error instanceof Error) {
    return error.message;
  }
  return "알 수 없는 오류가 발생했다.";
}

function showNotice(message: string): void {
  ui.notice.textContent = message;
  ui.notice.hidden = false;
}

function hideNotice(): void {
  ui.notice.textContent = "";
  ui.notice.hidden = true;
}

function setBusy(value: boolean): void {
  busy = value;
  app.classList.toggle("is-busy", value);
  ui.restart.disabled = value;
  const buttons = document.querySelectorAll<HTMLButtonElement>(
    "#exits button, #actions button",
  );
  for (const button of buttons) {
    button.disabled = value || button.dataset["locked"] === "true";
  }
}

async function runCommand(command: () => Promise<GameView>): Promise<void> {
  if (busy) {
    return;
  }
  setBusy(true);
  try {
    render(await command());
    hideNotice();
  } catch (error) {
    showNotice(describeError(error));
  } finally {
    setBusy(false);
  }
}

ui.restart.addEventListener("click", () => {
  void runCommand(() => invoke<GameView>("new_game", { seed: null }));
});

async function boot(): Promise<void> {
  try {
    const view = await invoke<GameView>("get_state");
    render(view);
  } catch (error) {
    showNotice(
      `Tauri 셸과 연결하지 못했다. \`pnpm tauri dev\`로 실행해야 한다. (${describeError(error)})`,
    );
  }
}

void boot();
