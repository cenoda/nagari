// UI 진입점. 렌더링·입력·Tauri IPC만 담당하며 게임 규칙은 코어에 있다.

import { invoke } from "@tauri-apps/api/core";

import type {
  ActionView,
  ChangeView,
  CommandResult,
  ExitView,
  GameStatus,
  GameView,
  ItemView,
  LogView,
  SaveSlotEntry,
  SaveSlotId,
  SleepOptionView,
  SlotView,
  StorageView,
  StoredItemView,
  VitalView,
} from "./types.ts";

function requireElement<T extends Element>(id: string): T {
  const element = document.querySelector<T>(`#${id}`);
  if (!element) {
    throw new Error(`#${id} 요소를 찾을 수 없다`);
  }
  return element;
}

const app = requireElement<HTMLDivElement>("app");
const ui = {
  date: requireElement<HTMLSpanElement>("status-date"),
  time: requireElement<HTMLSpanElement>("status-time"),
  daylight: requireElement<HTMLSpanElement>("status-daylight"),
  weather: requireElement<HTMLSpanElement>("status-weather"),
  money: requireElement<HTMLSpanElement>("status-money"),
  openMap: requireElement<HTMLButtonElement>("open-map-button"),
  closeMap: requireElement<HTMLButtonElement>("close-map-button"),
  fullmapOverlay: requireElement<HTMLDivElement>("fullmap-overlay"),
  fullmap: requireElement<SVGSVGElement>("fullmap"),
  fullmapCurrentZone: requireElement<HTMLSpanElement>("fullmap-current-zone"),
  fullmapHint: requireElement<HTMLParagraphElement>("fullmap-hint"),
  openSave: requireElement<HTMLButtonElement>("open-save-button"),
  closeSave: requireElement<HTMLButtonElement>("close-save-button"),
  saveOverlay: requireElement<HTMLDivElement>("save-overlay"),
  saveList: requireElement<HTMLUListElement>("save-list"),
  saveConfirm: requireElement<HTMLDivElement>("save-confirm"),
  saveConfirmMessage: requireElement<HTMLParagraphElement>("save-confirm-message"),
  saveConfirmOk: requireElement<HTMLButtonElement>("save-confirm-ok"),
  saveConfirmCancel: requireElement<HTMLButtonElement>("save-confirm-cancel"),
  newGameButton: requireElement<HTMLButtonElement>("new-game-button"),
  vitals: requireElement<HTMLUListElement>("vitals"),
  equipment: requireElement<HTMLUListElement>("equipment"),
  minimap: requireElement<SVGSVGElement>("minimap"),
  story: requireElement<HTMLElement>("story"),
  banner: requireElement<HTMLParagraphElement>("status-banner"),
  sceneTitle: requireElement<HTMLHeadingElement>("scene-title"),
  sceneZone: requireElement<HTMLSpanElement>("scene-zone"),
  description: requireElement<HTMLParagraphElement>("location-description"),
  latestEvents: requireElement<HTMLUListElement>("latest-events"),
  latestChanges: requireElement<HTMLParagraphElement>("latest-changes"),
  actionsHeading: requireElement<HTMLHeadingElement>("actions-heading"),
  actions: requireElement<HTMLOListElement>("actions"),
  sleepOverlay: requireElement<HTMLDivElement>("sleep-overlay"),
  sleepOptions: requireElement<HTMLDivElement>("sleep-options"),
  closeSleep: requireElement<HTMLButtonElement>("close-sleep-button"),
  exitsHeading: requireElement<HTMLHeadingElement>("exits-heading"),
  exits: requireElement<HTMLOListElement>("exits"),
  choicesEmpty: requireElement<HTMLParagraphElement>("choices-empty"),
  carryCount: requireElement<HTMLSpanElement>("carry-count"),
  carried: requireElement<HTMLUListElement>("carried"),
  storageHeading: requireElement<HTMLHeadingElement>("storage-heading"),
  stored: requireElement<HTMLUListElement>("stored"),
  storageCash: requireElement<HTMLDivElement>("storage-cash"),
  storageCashText: requireElement<HTMLSpanElement>("storage-cash-text"),
  storageCashInput: requireElement<HTMLInputElement>("storage-cash-input"),
  stashCashButton: requireElement<HTMLButtonElement>("stash-cash-button"),
  withdrawCashButton: requireElement<HTMLButtonElement>("withdraw-cash-button"),
  unequipHeading: requireElement<HTMLHeadingElement>("unequip-heading"),
  unequip: requireElement<HTMLUListElement>("unequip"),
  historySummary: requireElement<HTMLElement>("history-summary"),
  historyDetails: requireElement<HTMLDetailsElement>("history-details"),
  log: requireElement<HTMLOListElement>("log"),
  notice: requireElement<HTMLDivElement>("notice"),
};

const moneyFormatter = new Intl.NumberFormat("ko-KR");
const saveTimeFormatter = new Intl.DateTimeFormat("ko-KR", {
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  hour12: false,
});

let busy = false;
/** 직전 렌더링의 장소 id. 장소가 바뀔 때만 본문 스크롤을 맨 위로 올린다. */
let lastLocationId: string | null = null;
/** 모든 선택지 버튼(busy 잠금 제어용). */
let choiceButtons: HTMLButtonElement[] = [];
/** 숫자 키 1~9 단축키 순서대로 놓인 실행 가능한 선택지 버튼. */
let shortcutButtons: HTMLButtonElement[] = [];
/** 착용·해제 버튼. 숫자 키를 쓰지 않는다. */
let inventoryButtons: HTMLButtonElement[] = [];
/** 수면 버튼. 숫자 키를 쓰지 않는다. */
let sleepButtons: HTMLButtonElement[] = [];
/** 저장 화면 슬롯 버튼. */
let saveButtons: HTMLButtonElement[] = [];

function objectParticle(name: string): string {
  if (name.length === 0) {
    return "을(를)";
  }
  const code = name.charCodeAt(name.length - 1);
  if (code < 0xac00 || code > 0xd7a3) {
    return "을(를)";
  }
  return (code - 0xac00) % 28 === 0 ? "를" : "을";
}

function element<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className: string,
  text?: string,
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  node.className = className;
  if (text !== undefined) {
    node.textContent = text;
  }
  return node;
}

// 몸 상태

function renderVital(vital: VitalView): HTMLLIElement {
  const row = element("li", `vital level-${vital.level}`);
  row.title = `${vital.label} ${vital.value}`;

  const head = element("div", "vital-head");
  head.append(
    element("span", "vital-label", vital.label),
    element("span", "vital-condition", vital.condition),
  );

  // 체온은 50이 쾌적한 양방향 값이라 채움 막대 대신 위치 표시를 쓴다.
  const track = element("div", `vital-track vital-track-${vital.kind}`);
  const mark = element("span", vital.kind === "temperature" ? "vital-marker" : "vital-fill");
  const position = `${Math.min(100, Math.max(0, vital.value))}%`;
  if (vital.kind === "temperature") {
    mark.style.left = position;
  } else {
    mark.style.width = position;
  }
  track.append(mark);

  row.append(head, track);
  return row;
}

function renderVitals(vitals: VitalView[]): void {
  ui.vitals.replaceChildren(...vitals.map(renderVital));
}

// 미니맵: 지금 장소와 바로 갈 수 있는 곳만 그린다.
// 이웃은 콘텐츠의 지도 좌표 방향대로 놓고, 거리는 읽기 쉽게 같은 반지름으로 맞춘다.

const SVG_NS = "http://www.w3.org/2000/svg";
const MAP_CENTER = { x: 100, y: 75 };
const MAP_RADIUS = { x: 66, y: 54 };

function svg<K extends keyof SVGElementTagNameMap>(
  tag: K,
  attributes: Record<string, string | number>,
  text?: string,
): SVGElementTagNameMap[K] {
  const node = document.createElementNS(SVG_NS, tag);
  for (const [name, value] of Object.entries(attributes)) {
    node.setAttribute(name, String(value));
  }
  if (text !== undefined) {
    node.textContent = text;
  }
  return node;
}

function renderMinimap(view: GameView): void {
  const map = ui.minimap;
  const lines: SVGElement[] = [];
  const nodes: SVGElement[] = [];

  const here = view.location.map;
  for (const exit of view.exits) {
    const angle = Math.atan2(exit.map.y - here.y, exit.map.x - here.x);
    const x = MAP_CENTER.x + MAP_RADIUS.x * Math.cos(angle);
    const y = MAP_CENTER.y + MAP_RADIUS.y * Math.sin(angle);
    const above = y < MAP_CENTER.y - 10;

    lines.push(
      svg("line", { x1: MAP_CENTER.x, y1: MAP_CENTER.y, x2: x, y2: y, class: "map-edge" }),
    );

    const group = svg("g", {
      class: exit.zoneName === view.zone.name ? "map-node" : "map-node map-node-other-zone",
    });
    group.append(
      svg("title", {}, `${exit.zoneName} ${exit.name} · ${exit.estimatedMinutes}분`),
      svg("rect", { x: x - 4, y: y - 4, width: 8, height: 8, class: "map-dot" }),
      svg("text", { x, y: above ? y - 9 : y + 17, class: "map-label" }, exit.name),
    );
    group.addEventListener("click", () => {
      void runCommand(() =>
        invoke<CommandResult>("perform_travel", { targetLocationId: exit.locationId }),
      );
    });
    nodes.push(group);
  }

  const current = svg("g", { class: "map-here" });
  current.append(
    svg("rect", { x: MAP_CENTER.x - 6, y: MAP_CENTER.y - 6, width: 12, height: 12, class: "map-dot" }),
  );
  const hereLabel = svg("text", { x: MAP_CENTER.x, y: MAP_CENTER.y + 20, class: "map-label" });
  hereLabel.textContent = view.location.name;
  current.append(hereLabel);

  map.replaceChildren(...lines, ...nodes, current);
}

// 전체 지도: 코어가 준 모든 구역을 그린다. 좌표는 viewBox 0~100 기준이다.
// 지도는 보기 전용이다. 이동은 미니맵과 선택지에서만 하며, 열기·닫기·구역 보기는 시간을 쓰지 않는다.

const FULL_MAP_HINT = "구역 이름을 누르면 설명이 나옵니다. 이동은 미니맵이나 선택지에서 합니다.";
let selectedZoneId: string | null = null;

// 배경 그림의 원본 크기(640×400)에 맞춘 viewBox. 구역 앵커(0~100)를 이 크기로 늘려 쓴다.
const FULL_MAP_WIDTH = 160;
const FULL_MAP_HEIGHT = 100;
const FULL_MAP_BACKGROUND = "/art/scenes/island_full.png";

function renderFullMap(view: GameView): void {
  const elements: SVGElement[] = [
    svg("image", {
      href: FULL_MAP_BACKGROUND,
      x: 0,
      y: 0,
      width: FULL_MAP_WIDTH,
      height: FULL_MAP_HEIGHT,
      class: "fullmap-art",
    }),
  ];

  for (const zone of view.zones) {
    const x = (zone.map.x / 100) * FULL_MAP_WIDTH;
    const y = (zone.map.y / 100) * FULL_MAP_HEIGHT;
    const state = zone.playable ? "playable" : "planned";
    const group = svg("g", {
      class: `zone zone-${state}${zone.id === selectedZoneId ? " zone-selected" : ""}`,
      role: "button",
      tabindex: 0,
      "aria-label": `${zone.name}${zone.playable ? "" : " (미개방)"}${zone.current ? " (현재 구역)" : ""}`,
    });

    if (zone.current) {
      group.append(svg("circle", { cx: x, cy: y, r: 2.6, class: "zone-marker-ring" }));
    }
    group.append(
      svg("circle", { cx: x, cy: y, r: 1.1, class: "zone-dot" }),
      svg("text", { x, y: y - 3.4, class: "zone-label" }, zone.name),
    );

    const select = (): void => {
      selectedZoneId = zone.id;
      ui.fullmapHint.textContent = `${zone.name}${zone.playable ? "" : " · 미개방"} — ${zone.description}`;
      renderFullMap(view);
    };
    group.addEventListener("click", select);
    group.addEventListener("keydown", (event) => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        select();
      }
    });
    elements.push(group);
  }

  ui.fullmap.replaceChildren(...elements);
  ui.fullmapCurrentZone.textContent = view.zone.name;
}

function isFullMapOpen(): boolean {
  return !ui.fullmapOverlay.hidden;
}

function openFullMap(view: GameView): void {
  selectedZoneId = null;
  ui.fullmapHint.textContent = FULL_MAP_HINT;
  renderFullMap(view);
  ui.fullmapOverlay.hidden = false;
  ui.closeMap.focus();
}

function closeFullMap(): void {
  ui.fullmapOverlay.hidden = true;
  ui.openMap.focus();
}

ui.openMap.addEventListener("click", () => {
  if (busy) {
    return;
  }
  invoke<GameView>("get_state")
    .then(openFullMap)
    .catch((error: unknown) => {
      showNotice(describeError(error));
    });
});

ui.closeMap.addEventListener("click", closeFullMap);

ui.fullmapOverlay.addEventListener("click", (event) => {
  if (event.target === ui.fullmapOverlay) {
    closeFullMap();
  }
});

// 저장 화면: 전체 지도와 같은 방식의 오버레이로 열기·닫기에 시간을 쓰지 않는다.

let pendingSaveConfirm: (() => Promise<void>) | null = null;

function isSaveOpen(): boolean {
  return !ui.saveOverlay.hidden;
}

function slotLabel(slot: SaveSlotId): string {
  switch (slot) {
    case "auto":
      return "자동 저장";
    case "slot1":
      return "슬롯 1";
    case "slot2":
      return "슬롯 2";
    case "slot3":
      return "슬롯 3";
  }
}

function statusLabel(status: GameStatus): string {
  switch (status) {
    case "alive":
      return "생존";
    case "hospitalized":
      return "입원 중";
    case "deceased":
      return "사망";
  }
}

function clearSaveConfirm(): void {
  pendingSaveConfirm = null;
  ui.saveConfirm.hidden = true;
  ui.saveConfirmMessage.textContent = "";
}

function askSaveConfirm(message: string, action: () => Promise<void>): void {
  pendingSaveConfirm = action;
  ui.saveConfirmMessage.textContent = message;
  ui.saveConfirm.hidden = false;
  ui.saveConfirmCancel.focus();
}

function renderSaveList(entries: SaveSlotEntry[]): void {
  saveButtons = [];
  ui.saveList.replaceChildren(
    ...entries.map((entry) => {
      const item = element("li", "save-slot");
      const info = element("div", "save-slot-info");
      const head = element("div", "save-slot-head");
      head.append(element("span", "save-slot-name", slotLabel(entry.slot)));

      let detail: HTMLDivElement;
      if (entry.state === "valid") {
        head.append(
          element("span", "save-slot-saved-at", saveTimeFormatter.format(entry.saved_at_ms)),
        );
        const { summary } = entry;
        detail = element(
          "div",
          "save-slot-detail",
          `${summary.date_text} ${summary.time_text} · ${summary.location_name} · ${summary.turn}턴 · ${statusLabel(summary.status)}`,
        );
      } else if (entry.state === "empty") {
        detail = element("div", "save-slot-detail is-empty", "비어 있음");
      } else {
        detail = element("div", "save-slot-detail is-unreadable", `읽을 수 없음: ${entry.reason}`);
      }
      info.append(head, detail);

      const actions = element("div", "save-slot-actions");
      if (entry.slot !== "auto") {
        const saveBtn = element("button", "save-action-button", "여기에 저장");
        saveBtn.type = "button";
        saveBtn.disabled = busy;
        saveBtn.addEventListener("click", () => {
          const runSave = async (): Promise<void> => {
            if (busy) {
              return;
            }
            setBusy(true);
            try {
              await invoke<void>("save_to_slot", { slot: entry.slot });
              hideNotice();
              renderSaveList(await invoke<SaveSlotEntry[]>("list_saves"));
            } catch (error) {
              showNotice(describeError(error));
            } finally {
              setBusy(false);
            }
          };
          if (entry.state === "empty") {
            clearSaveConfirm();
            void runSave();
          } else {
            askSaveConfirm(
              `${slotLabel(entry.slot)}에 덮어쓸까요? 기존 저장은 사라집니다.`,
              runSave,
            );
          }
        });
        saveButtons.push(saveBtn);
        actions.append(saveBtn);
      }

      const loadBtn = element("button", "save-action-button", "불러오기");
      loadBtn.type = "button";
      const loadLocked = entry.state !== "valid";
      if (loadLocked) {
        loadBtn.dataset["locked"] = "true";
        loadBtn.disabled = true;
      } else {
        loadBtn.disabled = busy;
      }
      loadBtn.addEventListener("click", () => {
        if (entry.state !== "valid") {
          return;
        }
        const label = slotLabel(entry.slot);
        askSaveConfirm(
          `${label}${objectParticle(label)} 불러올까요? 현재 진행(자동 저장)은 대체됩니다.`,
          async () => {
            const ok = await runCommand(() =>
              invoke<CommandResult>("load_save", { slot: entry.slot }),
            );
            if (ok) {
              closeSaveScreen();
            }
          },
        );
      });
      saveButtons.push(loadBtn);
      actions.append(loadBtn);

      item.append(info, actions);
      return item;
    }),
  );
}

function openSaveScreen(entries: SaveSlotEntry[]): void {
  clearSaveConfirm();
  renderSaveList(entries);
  ui.saveOverlay.hidden = false;
  ui.closeSave.focus();
}

function closeSaveScreen(): void {
  clearSaveConfirm();
  ui.saveOverlay.hidden = true;
  ui.openSave.focus();
}

ui.openSave.addEventListener("click", () => {
  if (busy) {
    return;
  }
  invoke<SaveSlotEntry[]>("list_saves")
    .then(openSaveScreen)
    .catch((error: unknown) => {
      showNotice(describeError(error));
    });
});

ui.closeSave.addEventListener("click", closeSaveScreen);

ui.saveOverlay.addEventListener("click", (event) => {
  if (event.target === ui.saveOverlay) {
    closeSaveScreen();
  }
});

ui.saveConfirmCancel.addEventListener("click", clearSaveConfirm);

ui.saveConfirmOk.addEventListener("click", () => {
  const action = pendingSaveConfirm;
  clearSaveConfirm();
  if (action) {
    void action();
  }
});

ui.newGameButton.addEventListener("click", () => {
  askSaveConfirm(
    "새 게임을 시작할까요? 현재 진행(자동 저장)은 대체되고 수동 슬롯은 유지됩니다.",
    async () => {
      const ok = await runCommand(() => invoke<CommandResult>("new_game", { seed: null }));
      if (ok) {
        closeSaveScreen();
      }
    },
  );
});

document.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") {
    return;
  }
  if (isSleepOpen()) {
    closeSleepDialog();
    return;
  }
  if (isFullMapOpen()) {
    closeFullMap();
    return;
  }
  if (isSaveOpen()) {
    if (!ui.saveConfirm.hidden) {
      clearSaveConfirm();
    } else {
      closeSaveScreen();
    }
  }
});

// 착용 슬롯과 소지품

function itemNotes(warmth: number, durability: number | null, maxDurability: number | null): string {
  const notes: string[] = [];
  if (warmth !== 0) {
    notes.push(`보온 ${warmth}`);
  }
  if (durability !== null && maxDurability !== null) {
    notes.push(`내구도 ${durability}/${maxDurability}`);
  }
  return notes.join(" · ");
}

function renderEquipment(slots: SlotView[]): void {
  ui.equipment.replaceChildren(
    ...slots.map((slot) => {
      const empty = slot.uid === null;
      const row = element("li", empty ? "equipment-line is-empty" : "equipment-line");
      row.dataset["slot"] = slot.slot;
      row.append(
        element("span", "equipment-slot", slot.slotLabel),
        element("span", "equipment-name", slot.name),
      );
      const notes = itemNotes(slot.warmth, slot.durability, slot.maxDurability);
      if (!empty && notes.length > 0) {
        row.title = notes;
      }
      return row;
    }),
  );
}

function inventoryButton(
  label: string,
  hint: string,
  run: () => Promise<CommandResult>,
): HTMLButtonElement {
  const button = element("button", "item-button", label);
  button.type = "button";
  button.title = hint;
  button.addEventListener("click", () => {
    void runCommand(run);
  });
  inventoryButtons.push(button);
  return button;
}

function carriedRow(item: ItemView): HTMLLIElement {
  const row = element("li", "carried-line");
  const text = element("span", "carried-text");
  text.append(element("span", "carried-name", item.count > 1 ? `${item.name} ×${item.count}` : item.name));
  const notes = itemNotes(item.warmth, item.durability, item.maxDurability);
  if (notes.length > 0) {
    text.append(element("span", "carried-meta", notes));
  }
  row.append(text);
  if (item.canEquip) {
    row.append(
      inventoryButton(
        "착용",
        `${item.name}${objectParticle(item.name)} 입는다. 1분이 걸린다.`,
        () => invoke<CommandResult>("equip_item", { uid: item.uid }),
      ),
    );
  }
  if (item.canStore) {
    row.append(
      inventoryButton(
        "보관함에 넣기",
        `${item.name}${objectParticle(item.name)} 집 보관함에 넣는다. 1분이 걸린다.`,
        () => invoke<CommandResult>("store_item", { uid: item.uid }),
      ),
    );
  }
  return row;
}

function storedRow(item: StoredItemView): HTMLLIElement {
  const row = element("li", "carried-line");
  const text = element("span", "carried-text");
  text.append(element("span", "carried-name", item.count > 1 ? `${item.name} ×${item.count}` : item.name));
  const notes = itemNotes(0, item.durability, item.maxDurability);
  if (notes.length > 0) {
    text.append(element("span", "carried-meta", notes));
  }
  row.append(text);
  const button = inventoryButton(
    "꺼내기",
    `${item.name}${objectParticle(item.name)} 집 보관함에서 꺼낸다. 1분이 걸린다.`,
    () => invoke<CommandResult>("take_item", { uid: item.uid }),
  );
  if (!item.canTake) {
    button.dataset["locked"] = "true";
    button.disabled = true;
  }
  row.append(button);
  return row;
}

function renderStorage(storage: StorageView | null): void {
  if (storage === null) {
    ui.storageHeading.hidden = true;
    ui.stored.hidden = true;
    ui.storageCash.hidden = true;
    return;
  }
  ui.storageHeading.hidden = false;
  ui.storageHeading.textContent = `${storage.name} (${storage.count}/${storage.capacity})`;
  ui.stored.hidden = false;
  if (storage.items.length === 0) {
    ui.stored.replaceChildren(
      element("li", "carried-line is-empty", "보관함이 비어 있다."),
    );
  } else {
    ui.stored.replaceChildren(...storage.items.map(storedRow));
  }
  ui.storageCash.hidden = false;
  ui.storageCashText.textContent = `보관함에 둔 돈 ${moneyFormatter.format(storage.cashKrw)}원`;
  updateCashButtons();
}

function parseCashInput(): number | null {
  const raw = ui.storageCashInput.value.trim();
  if (raw === "") {
    return null;
  }
  const amount = Number(raw);
  if (!Number.isInteger(amount)) {
    return null;
  }
  return amount;
}

function updateCashButtons(): void {
  const valid = parseCashInput() !== null;
  const locked = busy || !valid;
  ui.stashCashButton.disabled = locked;
  ui.withdrawCashButton.disabled = locked;
}

function renderInventory(view: GameView): void {
  inventoryButtons = [];
  ui.carryCount.textContent = `${view.carryCount}/${view.carryLimit}개`;

  if (view.carried.length === 0) {
    ui.carried.replaceChildren(element("li", "carried-line is-empty", "아무것도 들고 있지 않다."));
  } else {
    ui.carried.replaceChildren(...view.carried.map(carriedRow));
  }

  renderStorage(view.storage);

  const removable = view.equipped.filter((slot) => slot.canUnequip);
  ui.unequip.replaceChildren(
    ...removable.map((slot) => {
      const row = element("li", "unequip-line");
      row.append(
        inventoryButton(
          `${slot.slotLabel} 벗기`,
          `${slot.name}${objectParticle(slot.name)} 벗어 가방에 넣는다. 1분이 걸린다.`,
          () => invoke<CommandResult>("unequip_item", { slot: slot.slot }),
        ),
      );
      return row;
    }),
  );
  ui.unequipHeading.hidden = removable.length === 0;
  ui.unequip.hidden = removable.length === 0;
}

// 직전 결과

function renderLatest(events: LogView[], changes: ChangeView[]): void {
  ui.latestEvents.replaceChildren(
    ...events.map((entry) => element("li", `latest-event log-${entry.kind}`, entry.text)),
  );

  const parts = changes.map((change) => {
    const part = element("span", `change change-${change.tone}`);
    part.append(`${change.label} `, element("b", "", change.value));
    return part;
  });
  const fragment = document.createDocumentFragment();
  parts.forEach((part, index) => {
    if (index > 0) {
      fragment.append(element("span", "change-sep", " · "));
    }
    fragment.append(part);
  });
  ui.latestChanges.replaceChildren(fragment);
  ui.latestChanges.hidden = changes.length === 0;
}

function renderHistory(entries: LogView[]): void {
  ui.historySummary.textContent = `지난 기록 ${entries.length}건`;
  ui.log.replaceChildren(
    ...entries.map((entry) => {
      const item = element("li", `log-entry log-${entry.kind}`);
      item.append(
        element("span", "log-stamp", entry.timeText),
        element("span", "log-text", entry.text),
      );
      return item;
    }),
  );
  if (ui.historyDetails.open) {
    ui.log.scrollTop = ui.log.scrollHeight;
  }
}

ui.historyDetails.addEventListener("toggle", () => {
  if (ui.historyDetails.open) {
    ui.log.scrollTop = ui.log.scrollHeight;
  }
});

// 선택지

interface Choice {
  label: string;
  meta: string;
  hint: string;
  warning?: string;
  locked?: boolean;
  run?: () => Promise<CommandResult>;
  onSelect?: () => void;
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
      void runCommand(choice.run);
    }
  });

  choiceButtons.push(button);
  item.append(button);
  return item;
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
  const meta = [`${exit.estimatedMinutes}분`];
  if (exit.zoneName !== currentZone) {
    meta.unshift(exit.zoneName);
  }
  return {
    label: exit.name,
    meta: meta.join(" · "),
    hint: slower
      ? `평소 ${exit.baseMinutes}분 걸리는 길이 지금은 ${exit.estimatedMinutes}분 걸린다.`
      : `${exit.zoneName} ${exit.name}`,
    warning: slower ? `평소 ${exit.baseMinutes}분` : undefined,
    run: () => invoke<CommandResult>("perform_travel", { targetLocationId: exit.locationId }),
  };
}

function isSleepOpen(): boolean {
  return !ui.sleepOverlay.hidden;
}

function closeSleepDialog(): void {
  ui.sleepOverlay.hidden = true;
}

function openSleepDialog(options: SleepOptionView[]): void {
  if (busy || options.length === 0) {
    return;
  }
  sleepButtons = [];
  ui.sleepOptions.replaceChildren(
    ...options.map((option) => {
      const button = element("button", "sleep-button", option.label);
      button.type = "button";
      button.addEventListener("click", () => {
        closeSleepDialog();
        void runCommand(() => invoke<CommandResult>("perform_sleep", { minutes: option.minutes }));
      });
      sleepButtons.push(button);
      return button;
    }),
  );
  ui.sleepOverlay.hidden = false;
  (sleepButtons[0] ?? ui.closeSleep).focus();
}

ui.closeSleep.addEventListener("click", closeSleepDialog);

ui.sleepOverlay.addEventListener("click", (event) => {
  if (event.target === ui.sleepOverlay) {
    closeSleepDialog();
  }
});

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

  ui.actions.replaceChildren(...actionItems);
  ui.exits.replaceChildren(...exitItems);
  ui.actionsHeading.hidden = actionItems.length === 0;
  ui.exitsHeading.hidden = exitItems.length === 0;

  const empty = actionItems.length + exitItems.length === 0;
  ui.choicesEmpty.hidden = !empty;
  ui.choicesEmpty.textContent =
    view.status === "deceased" ? "더 이상 할 수 있는 일이 없다." : "지금은 할 수 있는 일이 없다.";
}

// 상단·전체

function renderStatus(status: GameStatus, label: string): void {
  ui.banner.hidden = status === "alive";
  ui.banner.dataset["state"] = status;
  ui.banner.textContent = status === "deceased" ? `${label}. 이야기는 여기서 끝났다.` : label;
}

function render(view: GameView): void {
  ui.time.textContent = view.timeText;
  ui.date.textContent = `${view.dateText} · ${view.seasonLabel}`;
  ui.daylight.textContent = `${view.daylightLabel} · ${view.sunriseText} · ${view.sunsetText}`;
  ui.weather.textContent = `${view.weather.label} ${view.weather.temperatureC}°C`;
  ui.weather.dataset["kind"] = view.weather.kind;
  ui.money.textContent = `${moneyFormatter.format(view.player.moneyKrw)}원`;

  ui.sceneZone.textContent = view.zone.name;
  ui.sceneTitle.textContent = view.location.name;
  ui.description.textContent = view.location.description;

  renderStatus(view.status, view.statusLabel);
  renderVitals(view.player.vitals);
  renderEquipment(view.equipped);
  renderMinimap(view);
  if (isSleepOpen()) {
    closeSleepDialog();
    return;
  }
  if (isFullMapOpen()) {
    renderFullMap(view);
  }
  renderInventory(view);
  renderLatest(view.latestEvents, view.latestChanges);
  renderChoices(view);
  renderHistory(view.log);

  if (lastLocationId !== null && lastLocationId !== view.location.id) {
    ui.story.scrollTop = 0;
    window.scrollTo(0, 0);
  }
  lastLocationId = view.location.id;
}

// 명령 실행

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
  ui.openMap.disabled = value;
  ui.openSave.disabled = value;
  ui.newGameButton.disabled = value;
  ui.saveConfirmOk.disabled = value;
  ui.saveConfirmCancel.disabled = value;
  for (const button of choiceButtons) {
    button.disabled = value || button.dataset["locked"] === "true";
  }
  for (const button of inventoryButtons) {
    button.disabled = value || button.dataset["locked"] === "true";
  }
  for (const button of sleepButtons) {
    button.disabled = value;
  }
  for (const button of saveButtons) {
    button.disabled = value || button.dataset["locked"] === "true";
  }
  updateCashButtons();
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

// 숫자 키 1~9로 선택지를 고른다.
document.addEventListener("keydown", (event) => {
  // 전체 지도나 저장 화면이 열려 있는 동안에는 숫자 키로 행동하지 않는다.
  if (
    event.ctrlKey ||
    event.altKey ||
    event.metaKey ||
    event.repeat ||
    isFullMapOpen() ||
    isSaveOpen() ||
    isSleepOpen()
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
  const button = shortcutButtons[index - 1];
  if (button && !button.disabled) {
    event.preventDefault();
    button.click();
  }
});

ui.storageCashInput.addEventListener("input", () => {
  updateCashButtons();
});

ui.stashCashButton.addEventListener("click", () => {
  const amount = parseCashInput();
  if (amount === null) {
    return;
  }
  void runCommand(() => invoke<CommandResult>("stash_cash", { amount }));
});

ui.withdrawCashButton.addEventListener("click", () => {
  const amount = parseCashInput();
  if (amount === null) {
    return;
  }
  void runCommand(() => invoke<CommandResult>("withdraw_cash", { amount }));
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
