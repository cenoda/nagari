// 저장 화면 오버레이. 전체 지도와 같은 방식이며 열기·닫기에 시간을 쓰지 않는다.

import { invoke } from "@tauri-apps/api/core";

import type {
  CommandResult,
  GameStatus,
  PlayerGender,
  SaveSlotEntry,
  SaveSlotId,
} from "../types.ts";
import { describeError, element, objectParticle, requireElement } from "./dom.ts";

const saveTimeFormatter = new Intl.DateTimeFormat("ko-KR", {
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
  hour12: false,
});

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

export interface SaveControllerDeps {
  isBusy: () => boolean;
  setBusy: (value: boolean) => void;
  runCommand: (command: () => Promise<CommandResult>) => Promise<boolean>;
  showNotice: (message: string) => void;
  hideNotice: () => void;
}

export interface SaveController {
  isOpen(): boolean;
  handleEscape(): void;
  setBusy(value: boolean): void;
}

export function createSaveController(deps: SaveControllerDeps): SaveController {
  const openSave = requireElement<HTMLButtonElement>("open-save-button");
  const closeSave = requireElement<HTMLButtonElement>("close-save-button");
  const saveOverlay = requireElement<HTMLDivElement>("save-overlay");
  const saveList = requireElement<HTMLUListElement>("save-list");
  const saveConfirm = requireElement<HTMLDivElement>("save-confirm");
  const saveConfirmMessage = requireElement<HTMLParagraphElement>("save-confirm-message");
  const genderPicker = requireElement<HTMLDivElement>("new-game-gender");
  const genderButtons = Array.from(
    genderPicker.querySelectorAll<HTMLButtonElement>(".gender-option"),
  );
  const saveConfirmOk = requireElement<HTMLButtonElement>("save-confirm-ok");
  const saveConfirmCancel = requireElement<HTMLButtonElement>("save-confirm-cancel");
  const newGameButton = requireElement<HTMLButtonElement>("new-game-button");

  let pendingSaveConfirm: (() => Promise<void>) | null = null;
  let saveButtons: HTMLButtonElement[] = [];
  let selectedGender: PlayerGender = "male";

  function setSelectedGender(gender: PlayerGender): void {
    selectedGender = gender;
    for (const button of genderButtons) {
      const active = button.dataset["gender"] === gender;
      button.classList.toggle("is-selected", active);
      button.setAttribute("aria-pressed", active ? "true" : "false");
    }
  }

  function isOpen(): boolean {
    return !saveOverlay.hidden;
  }

  function clearSaveConfirm(): void {
    pendingSaveConfirm = null;
    saveConfirm.hidden = true;
    genderPicker.hidden = true;
    saveConfirmMessage.textContent = "";
  }

  function askSaveConfirm(
    message: string,
    action: () => Promise<void>,
    showGenderPicker = false,
  ): void {
    pendingSaveConfirm = action;
    saveConfirmMessage.textContent = message;
    genderPicker.hidden = !showGenderPicker;
    saveConfirm.hidden = false;
    saveConfirmCancel.focus();
  }

  function close(): void {
    clearSaveConfirm();
    saveOverlay.hidden = true;
    openSave.focus();
  }

  function renderSaveList(entries: SaveSlotEntry[]): void {
    saveButtons = [];
    saveList.replaceChildren(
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
          saveBtn.disabled = deps.isBusy();
          saveBtn.addEventListener("click", () => {
            const runSave = async (): Promise<void> => {
              if (deps.isBusy()) {
                return;
              }
              deps.setBusy(true);
              try {
                await invoke<void>("save_to_slot", { slot: entry.slot });
                deps.hideNotice();
                renderSaveList(await invoke<SaveSlotEntry[]>("list_saves"));
              } catch (error) {
                deps.showNotice(describeError(error));
              } finally {
                deps.setBusy(false);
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
          loadBtn.disabled = deps.isBusy();
        }
        loadBtn.addEventListener("click", () => {
          if (entry.state !== "valid") {
            return;
          }
          const label = slotLabel(entry.slot);
          askSaveConfirm(
            `${label}${objectParticle(label)} 불러올까요? 현재 진행(자동 저장)은 대체됩니다.`,
            async () => {
              const ok = await deps.runCommand(() =>
                invoke<CommandResult>("load_save", { slot: entry.slot }),
              );
              if (ok) {
                close();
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

  function open(entries: SaveSlotEntry[]): void {
    clearSaveConfirm();
    renderSaveList(entries);
    saveOverlay.hidden = false;
    closeSave.focus();
  }

  function handleEscape(): void {
    if (!saveConfirm.hidden) {
      clearSaveConfirm();
    } else {
      close();
    }
  }

  function setBusy(value: boolean): void {
    openSave.disabled = value;
    newGameButton.disabled = value;
    saveConfirmOk.disabled = value;
    saveConfirmCancel.disabled = value;
    for (const button of genderButtons) {
      button.disabled = value;
    }
    for (const button of saveButtons) {
      button.disabled = value || button.dataset["locked"] === "true";
    }
  }

  openSave.addEventListener("click", () => {
    if (deps.isBusy()) {
      return;
    }
    invoke<SaveSlotEntry[]>("list_saves")
      .then(open)
      .catch((error: unknown) => {
        deps.showNotice(describeError(error));
      });
  });

  closeSave.addEventListener("click", close);

  saveOverlay.addEventListener("click", (event) => {
    if (event.target === saveOverlay) {
      close();
    }
  });

  saveConfirmCancel.addEventListener("click", clearSaveConfirm);

  saveConfirmOk.addEventListener("click", () => {
    const action = pendingSaveConfirm;
    clearSaveConfirm();
    if (action) {
      void action();
    }
  });

  for (const button of genderButtons) {
    button.addEventListener("click", () => {
      const value = button.dataset["gender"];
      if (value === "male" || value === "female") {
        setSelectedGender(value);
      }
    });
  }

  newGameButton.addEventListener("click", () => {
    askSaveConfirm(
      "새 게임을 시작할까요? 주인공 성별을 고를 수 있으며 현재 진행(자동 저장)은 대체되고 수동 슬롯은 유지됩니다.",
      async () => {
        const ok = await deps.runCommand(() =>
          invoke<CommandResult>("new_game", { seed: null, gender: selectedGender }),
        );
        if (ok) {
          close();
        }
      },
      true,
    );
  });

  return { isOpen, handleEscape, setBusy };
}
