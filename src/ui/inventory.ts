// 착용 슬롯·가방·집 보관함·보관함 현금 렌더링.

import { invoke } from "@tauri-apps/api/core";

import type {
  CommandResult,
  GameView,
  ItemView,
  SlotView,
  StorageView,
  StoredItemView,
} from "../types.ts";
import { element, moneyFormatter, objectParticle, requireElement } from "./dom.ts";

function createItemIcon(itemId: string): HTMLImageElement {
  const img = element("img", "pixel-icon item-icon");
  img.src = `/art/items/${itemId}.png`;
  img.width = 16;
  img.height = 16;
  img.alt = "";
  img.addEventListener("error", () => {
    img.hidden = true;
  });
  return img;
}

function itemNotes(
  warmth: number,
  durability: number | null,
  maxDurability: number | null,
): string {
  const notes: string[] = [];
  if (warmth !== 0) {
    notes.push(`보온 ${warmth}`);
  }
  if (durability !== null && maxDurability !== null) {
    notes.push(`내구도 ${durability}/${maxDurability}`);
  }
  return notes.join(" · ");
}

export interface InventoryControllerDeps {
  isBusy: () => boolean;
  runCommand: (command: () => Promise<CommandResult>) => Promise<boolean>;
}

export interface InventoryController {
  renderEquipment(slots: SlotView[]): void;
  renderInventory(view: GameView): void;
  setBusy(value: boolean): void;
}

export function createInventoryController(deps: InventoryControllerDeps): InventoryController {
  const equipment = requireElement<HTMLUListElement>("equipment");
  const carryCount = requireElement<HTMLSpanElement>("carry-count");
  const carried = requireElement<HTMLUListElement>("carried");
  const storageHeading = requireElement<HTMLHeadingElement>("storage-heading");
  const stored = requireElement<HTMLUListElement>("stored");
  const storageCash = requireElement<HTMLDivElement>("storage-cash");
  const storageCashText = requireElement<HTMLSpanElement>("storage-cash-text");
  const storageCashInput = requireElement<HTMLInputElement>("storage-cash-input");
  const stashCashButton = requireElement<HTMLButtonElement>("stash-cash-button");
  const withdrawCashButton = requireElement<HTMLButtonElement>("withdraw-cash-button");
  const unequipHeading = requireElement<HTMLHeadingElement>("unequip-heading");
  const unequip = requireElement<HTMLUListElement>("unequip");

  /** 착용·해제·보관 버튼. 숫자 키를 쓰지 않는다. */
  let inventoryButtons: HTMLButtonElement[] = [];

  function parseCashInput(): number | null {
    const raw = storageCashInput.value.trim();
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
    const locked = deps.isBusy() || !valid;
    stashCashButton.disabled = locked;
    withdrawCashButton.disabled = locked;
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
      void deps.runCommand(run);
    });
    inventoryButtons.push(button);
    return button;
  }

  function carriedRow(item: ItemView): HTMLLIElement {
    const row = element("li", "carried-line");
    const text = element("span", "carried-text");
    text.append(
      createItemIcon(item.itemId),
      element("span", "carried-name", item.count > 1 ? `${item.name} ×${item.count}` : item.name),
    );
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
    text.append(
      createItemIcon(item.itemId),
      element("span", "carried-name", item.count > 1 ? `${item.name} ×${item.count}` : item.name),
    );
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
      storageHeading.hidden = true;
      stored.hidden = true;
      storageCash.hidden = true;
      return;
    }
    storageHeading.hidden = false;
    storageHeading.textContent = `${storage.name} (${storage.count}/${storage.capacity})`;
    stored.hidden = false;
    if (storage.items.length === 0) {
      stored.replaceChildren(element("li", "carried-line is-empty", "보관함이 비어 있다."));
    } else {
      stored.replaceChildren(...storage.items.map(storedRow));
    }
    storageCash.hidden = false;
    storageCashText.textContent = `보관함에 둔 돈 ${moneyFormatter.format(storage.cashKrw)}원`;
    updateCashButtons();
  }

  function renderEquipment(slots: SlotView[]): void {
    equipment.replaceChildren(
      ...slots.map((slot) => {
        const empty = slot.uid === null;
        const row = element("li", empty ? "equipment-line is-empty" : "equipment-line");
        row.dataset["slot"] = slot.slot;
        const nameWrap = element("span", "equipment-value");
        if (slot.itemId !== null) {
          nameWrap.append(createItemIcon(slot.itemId));
        }
        nameWrap.append(element("span", "equipment-name", slot.name));
        row.append(element("span", "equipment-slot", slot.slotLabel), nameWrap);
        const notes = itemNotes(slot.warmth, slot.durability, slot.maxDurability);
        if (!empty && notes.length > 0) {
          row.title = notes;
        }
        return row;
      }),
    );
  }

  function renderInventory(view: GameView): void {
    inventoryButtons = [];
    carryCount.textContent = `${view.carryCount}/${view.carryLimit}개`;

    if (view.carried.length === 0) {
      carried.replaceChildren(element("li", "carried-line is-empty", "아무것도 들고 있지 않다."));
    } else {
      carried.replaceChildren(...view.carried.map(carriedRow));
    }

    renderStorage(view.storage);

    const removable = view.equipped.filter((slot) => slot.canUnequip);
    unequip.replaceChildren(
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
    unequipHeading.hidden = removable.length === 0;
    unequip.hidden = removable.length === 0;
  }

  function setBusy(value: boolean): void {
    for (const button of inventoryButtons) {
      button.disabled = value || button.dataset["locked"] === "true";
    }
    updateCashButtons();
  }

  storageCashInput.addEventListener("input", () => {
    updateCashButtons();
  });

  stashCashButton.addEventListener("click", () => {
    const amount = parseCashInput();
    if (amount === null) {
      return;
    }
    void deps.runCommand(() => invoke<CommandResult>("stash_cash", { amount }));
  });

  withdrawCashButton.addEventListener("click", () => {
    const amount = parseCashInput();
    if (amount === null) {
      return;
    }
    void deps.runCommand(() => invoke<CommandResult>("withdraw_cash", { amount }));
  });

  return { renderEquipment, renderInventory, setBusy };
}
