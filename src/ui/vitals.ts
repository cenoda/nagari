// 몸 상태 목록 렌더링.

import type { VitalView } from "../types.ts";
import { element, requireElement } from "./dom.ts";

const vitalsList = requireElement<HTMLUListElement>("vitals");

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

export function renderVitals(vitals: VitalView[]): void {
  vitalsList.replaceChildren(...vitals.map(renderVital));
}
