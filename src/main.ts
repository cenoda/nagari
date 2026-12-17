// UI 진입점. 렌더링·입력·Tauri IPC만 담당하며 게임 규칙은 코어에 있다.

import { invoke } from "@tauri-apps/api/core";

import type { CommandResult, GameStatus, GameView } from "./types.ts";
import { createChoicesController } from "./ui/choices.ts";
import { describeError, moneyFormatter, requireElement } from "./ui/dom.ts";
import { createFinanceController } from "./ui/finance.ts";
import { createInventoryController } from "./ui/inventory.ts";
import { createLogController } from "./ui/log.ts";
import { createMapController } from "./ui/map.ts";
import { createSaveController } from "./ui/save.ts";
import { createSeaController } from "./ui/sea.ts";
import { renderVitals } from "./ui/vitals.ts";

const app = requireElement<HTMLDivElement>("app");
const ui = {
  date: requireElement<HTMLSpanElement>("status-date"),
  time: requireElement<HTMLSpanElement>("status-time"),
  daylight: requireElement<HTMLSpanElement>("status-daylight"),
  weather: requireElement<HTMLSpanElement>("status-weather"),
  weatherIcon: requireElement<HTMLImageElement>("status-weather-icon"),
  weatherText: requireElement<HTMLSpanElement>("status-weather-text"),
  money: requireElement<HTMLSpanElement>("status-money"),
  portrait: requireElement<HTMLImageElement>("player-portrait"),
  story: requireElement<HTMLElement>("story"),
  banner: requireElement<HTMLParagraphElement>("status-banner"),
  sceneTitle: requireElement<HTMLHeadingElement>("scene-title"),
  sceneZone: requireElement<HTMLSpanElement>("scene-zone"),
  description: requireElement<HTMLParagraphElement>("location-description"),
  notice: requireElement<HTMLDivElement>("notice"),
};

let busy = false;
/** 직전 렌더링의 장소 id. 장소가 바뀔 때만 본문 스크롤을 맨 위로 올린다. */
let lastLocationId: string | null = null;

function isBusy(): boolean {
  return busy;
}

function showNotice(message: string): void {
  ui.notice.textContent = message;
  ui.notice.hidden = false;
}

function hideNotice(): void {
  ui.notice.textContent = "";
  ui.notice.hidden = true;
}

const mapUi = createMapController({ isBusy, runCommand, showNotice });
const saveUi = createSaveController({ isBusy, setBusy, runCommand, showNotice, hideNotice });
const inventoryUi = createInventoryController({ isBusy, runCommand });
const financeUi = createFinanceController({ isBusy, runCommand });
const choicesUi = createChoicesController({ isBusy, runCommand });
const seaUi = createSeaController({ isBusy, runCommand });
const logUi = createLogController();

function renderStatus(status: GameStatus, label: string): void {
  ui.banner.hidden = status === "alive";
  ui.banner.dataset["state"] = status;
  ui.banner.textContent = status === "deceased" ? `${label}. 이야기는 여기서 끝났다.` : label;
}

function render(view: GameView): void {
  ui.time.textContent = view.timeText;
  ui.date.textContent = `${view.dateText} · ${view.seasonLabel}`;
  ui.daylight.textContent = `${view.daylightLabel} · ${view.sunriseText} · ${view.sunsetText}`;
  ui.weatherText.textContent = `${view.weather.label} ${view.weather.temperatureC}°C · ${view.sea.label}`;
  ui.weatherIcon.src = `/art/ui/weather_${view.weather.kind}.png`;
  ui.weatherIcon.hidden = false;
  ui.weather.dataset["kind"] = view.weather.kind;
  ui.money.textContent = `${moneyFormatter.format(view.player.moneyKrw)}원`;
  const portraitSrc = `/art/portraits/player/${view.player.gender}.png`;
  if (!ui.portrait.src.endsWith(portraitSrc)) {
    ui.portrait.src = portraitSrc;
  }

  ui.sceneZone.textContent = view.zone.name;
  ui.sceneTitle.textContent = view.location.name;
  ui.description.textContent = view.location.description;

  renderStatus(view.status, view.statusLabel);
  renderVitals(view.player.vitals);
  financeUi.render(view.finance);
  seaUi.render(view);
  inventoryUi.renderEquipment(view.equipped);
  mapUi.renderMinimap(view);
  if (choicesUi.isSleepOpen()) {
    choicesUi.closeSleepDialog();
    return;
  }
  if (mapUi.isOpen()) {
    mapUi.renderFullMap(view);
  }
  inventoryUi.renderInventory(view);
  logUi.renderLatest(view.latestEvents, view.latestChanges);
  choicesUi.renderChoices(view);
  logUi.renderHistory(view.log);

  if (lastLocationId !== null && lastLocationId !== view.location.id) {
    ui.story.scrollTop = 0;
    window.scrollTo(0, 0);
  }
  lastLocationId = view.location.id;
}

function setBusy(value: boolean): void {
  busy = value;
  app.classList.toggle("is-busy", value);
  mapUi.setBusy(value);
  saveUi.setBusy(value);
  choicesUi.setBusy(value);
  inventoryUi.setBusy(value);
  financeUi.setBusy(value);
  seaUi.setBusy(value);
}

async function runCommand(command: () => Promise<CommandResult>): Promise<boolean> {
  if (busy) {
    return false;
  }
  setBusy(true);
  try {
    const result = await command();
    render(result.view);
    if (result.autosave_error !== null) {
      showNotice(`자동 저장에 실패했다: ${result.autosave_error}`);
    } else {
      hideNotice();
    }
    return true;
  } catch (error) {
    showNotice(describeError(error));
    return false;
  } finally {
    setBusy(false);
  }
}

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    if (choicesUi.isSleepOpen()) {
      choicesUi.closeSleepDialog();
      return;
    }
    if (mapUi.isOpen()) {
      mapUi.close();
      return;
    }
    if (saveUi.isOpen()) {
      saveUi.handleEscape();
    }
    return;
  }

  // 숫자 키 1~9로 선택지를 고른다. 오버레이가 열려 있는 동안에는 행동하지 않는다.
  if (
    event.ctrlKey ||
    event.altKey ||
    event.metaKey ||
    event.repeat ||
    mapUi.isOpen() ||
    saveUi.isOpen() ||
    choicesUi.isSleepOpen()
  ) {
    return;
  }
  // 입력칸(보관함 금액 등)에 숫자를 칠 때는 행동 단축키로 쓰지 않는다.
  if (event.target instanceof HTMLInputElement || event.target instanceof HTMLTextAreaElement) {
    return;
  }
  const index = Number.parseInt(event.key, 10);
  if (Number.isNaN(index) || index < 1 || index > 9) {
    return;
  }
  if (choicesUi.clickShortcut(index)) {
    event.preventDefault();
  }
});

async function boot(): Promise<void> {
  try {
    render(await invoke<GameView>("get_state"));
  } catch (error) {
    showNotice(
      `Tauri 셸과 연결하지 못했다. \`pnpm tauri dev\`로 실행해야 한다. (${describeError(error)})`,
    );
  }
}

void boot();
