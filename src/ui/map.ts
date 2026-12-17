// 미니맵과 전체 지도 오버레이.
// 미니맵은 지금 장소와 바로 갈 수 있는 곳만 그리며, 이웃은 좌표 방향대로 놓고 거리는 같은 반지름으로 맞춘다.
// 전체 지도는 보기 전용이며, 열기·닫기·구역 보기는 시간을 쓰지 않는다.

import { invoke } from "@tauri-apps/api/core";

import type { CommandResult, GameView } from "../types.ts";
import { describeError, requireElement, svg } from "./dom.ts";

const MAP_CENTER = { x: 100, y: 75 };
const MAP_RADIUS = { x: 66, y: 54 };

const FULL_MAP_HINT = "구역 이름을 누르면 설명이 나옵니다. 이동은 미니맵이나 선택지에서 합니다.";
// 배경 그림의 원본 크기(640×400)에 맞춘 viewBox. 구역 앵커(0~100)를 이 크기로 늘려 쓴다.
const FULL_MAP_WIDTH = 160;
const FULL_MAP_HEIGHT = 100;
const FULL_MAP_BACKGROUND = "/art/scenes/island_full.png";

export interface MapControllerDeps {
  isBusy: () => boolean;
  runCommand: (command: () => Promise<CommandResult>) => Promise<boolean>;
  showNotice: (message: string) => void;
}

export interface MapController {
  renderMinimap(view: GameView): void;
  renderFullMap(view: GameView): void;
  isOpen(): boolean;
  close(): void;
  setBusy(value: boolean): void;
}

export function createMapController(deps: MapControllerDeps): MapController {
  const minimap = requireElement<SVGSVGElement>("minimap");
  const openMap = requireElement<HTMLButtonElement>("open-map-button");
  const closeMap = requireElement<HTMLButtonElement>("close-map-button");
  const fullmapOverlay = requireElement<HTMLDivElement>("fullmap-overlay");
  const fullmap = requireElement<SVGSVGElement>("fullmap");
  const fullmapCurrentZone = requireElement<HTMLSpanElement>("fullmap-current-zone");
  const fullmapHint = requireElement<HTMLParagraphElement>("fullmap-hint");

  let selectedZoneId: string | null = null;

  function renderMinimap(view: GameView): void {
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

      const locked = exit.lockedReason !== null;
      const group = svg("g", {
        class:
          exit.zoneName === view.zone.name
            ? `map-node${locked ? " map-node-locked" : ""}`
            : `map-node map-node-other-zone${locked ? " map-node-locked" : ""}`,
      });
      group.append(
        svg(
          "title",
          {},
          locked
            ? `${exit.zoneName} ${exit.name} · ${exit.lockedReason ?? ""}`
            : `${exit.zoneName} ${exit.name} · ${exit.estimatedMinutes}분`,
        ),
        svg("rect", { x: x - 4, y: y - 4, width: 8, height: 8, class: "map-dot" }),
        svg("text", { x, y: above ? y - 9 : y + 17, class: "map-label" }, exit.name),
      );
      group.addEventListener("click", () => {
        if (locked) {
          deps.showNotice(exit.lockedReason ?? "지금은 갈 수 없다.");
          return;
        }
        void deps.runCommand(() =>
          invoke<CommandResult>("perform_travel", { targetLocationId: exit.locationId }),
        );
      });
      nodes.push(group);
    }

    const current = svg("g", { class: "map-here" });
    current.append(
      svg("rect", {
        x: MAP_CENTER.x - 6,
        y: MAP_CENTER.y - 6,
        width: 12,
        height: 12,
        class: "map-dot",
      }),
    );
    const hereLabel = svg("text", { x: MAP_CENTER.x, y: MAP_CENTER.y + 20, class: "map-label" });
    hereLabel.textContent = view.location.name;
    current.append(hereLabel);

    minimap.replaceChildren(...lines, ...nodes, current);
  }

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
        fullmapHint.textContent = `${zone.name}${zone.playable ? "" : " · 미개방"} — ${zone.description}`;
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

    fullmap.replaceChildren(...elements);
    fullmapCurrentZone.textContent = view.zone.name;
  }

  function isOpen(): boolean {
    return !fullmapOverlay.hidden;
  }

  function open(view: GameView): void {
    selectedZoneId = null;
    fullmapHint.textContent = FULL_MAP_HINT;
    renderFullMap(view);
    fullmapOverlay.hidden = false;
    closeMap.focus();
  }

  function close(): void {
    fullmapOverlay.hidden = true;
    openMap.focus();
  }

  function setBusy(value: boolean): void {
    openMap.disabled = value;
  }

  openMap.addEventListener("click", () => {
    if (deps.isBusy()) {
      return;
    }
    invoke<GameView>("get_state")
      .then(open)
      .catch((error: unknown) => {
        deps.showNotice(describeError(error));
      });
  });

  closeMap.addEventListener("click", close);

  fullmapOverlay.addEventListener("click", (event) => {
    if (event.target === fullmapOverlay) {
      close();
    }
  });

  return { renderMinimap, renderFullMap, isOpen, close, setBusy };
}
