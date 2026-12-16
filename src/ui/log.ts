// 직전 결과와 지난 기록 렌더링.

import type { ChangeView, LogView } from "../types.ts";
import { element, requireElement } from "./dom.ts";

export interface LogController {
  renderLatest(events: LogView[], changes: ChangeView[]): void;
  renderHistory(entries: LogView[]): void;
}

export function createLogController(): LogController {
  const latestEvents = requireElement<HTMLUListElement>("latest-events");
  const latestChanges = requireElement<HTMLParagraphElement>("latest-changes");
  const historySummary = requireElement<HTMLElement>("history-summary");
  const historyDetails = requireElement<HTMLDetailsElement>("history-details");
  const log = requireElement<HTMLOListElement>("log");

  historyDetails.addEventListener("toggle", () => {
    if (historyDetails.open) {
      log.scrollTop = log.scrollHeight;
    }
  });

  function renderLatest(events: LogView[], changes: ChangeView[]): void {
    latestEvents.replaceChildren(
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
    latestChanges.replaceChildren(fragment);
    latestChanges.hidden = changes.length === 0;
  }

  function renderHistory(entries: LogView[]): void {
    historySummary.textContent = `지난 기록 ${entries.length}건`;
    log.replaceChildren(
      ...entries.map((entry) => {
        const item = element("li", `log-entry log-${entry.kind}`);
        item.append(
          element("span", "log-stamp", entry.timeText),
          element("span", "log-text", entry.text),
        );
        return item;
      }),
    );
    if (historyDetails.open) {
      log.scrollTop = log.scrollHeight;
    }
  }

  return { renderLatest, renderHistory };
}
