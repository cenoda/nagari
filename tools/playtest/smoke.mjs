// NAGARI Tauri 2 WebView2 CDP 스모크 플레이테스트.
// 실제 데스크톱 앱을 임시 세이브 폴더·고정 시드로 띄워 렌더링·IPC·단축키·오버레이를 검증한다.

import assert from "node:assert/strict";
import fs from "node:fs/promises";
import path from "node:path";
import process from "node:process";

import { DEFAULT_SEED, formatSnapshot, launchNagariSession } from "./cdp.mjs";

function parseArgs(argv) {
  const options = {
    seed: DEFAULT_SEED,
    screenshot: null,
    skipBuild: false,
    cdpPort: undefined,
    connectUrl: undefined,
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--") {
      continue;
    } else if (arg === "--screenshot") {
      const value = argv[i + 1];
      if (!value) {
        throw new Error("--screenshot 뒤에 파일 경로가 필요하다.");
      }
      options.screenshot = value;
      i += 1;
    } else if (arg === "--seed") {
      const value = argv[i + 1];
      if (!value || !/^\d+$/.test(value)) {
        throw new Error("--seed 뒤에 정수 시드가 필요하다.");
      }
      options.seed = Number.parseInt(value, 10);
      i += 1;
    } else if (arg === "--port") {
      const value = argv[i + 1];
      if (!value || !/^\d+$/.test(value)) {
        throw new Error("--port 뒤에 포트 번호가 필요하다.");
      }
      options.cdpPort = Number.parseInt(value, 10);
      i += 1;
    } else if (arg === "--connect") {
      const value = argv[i + 1];
      if (!value) {
        throw new Error("--connect 뒤에 CDP URL이 필요하다.");
      }
      options.connectUrl = value;
      i += 1;
    } else if (arg === "--skip-build") {
      options.skipBuild = true;
    } else if (arg === "--help" || arg === "-h") {
      console.log(
        [
          "사용법: node tools/playtest/smoke.mjs [옵션]",
          "  --seed <u64>          새 게임 시드 (기본값: 42)",
          "  --screenshot <path>   지정 시 최종 화면 스크린샷 저장",
          "  --port <port>         WebView2 CDP 포트 지정",
          "  --connect <url>       이미 실행 중인 WebView2 CDP URL에 연결",
          "  --skip-build          cargo build -p nagari 생략",
        ].join("\n"),
      );
      process.exit(0);
    } else {
      throw new Error(`알 수 없는 옵션: ${arg}`);
    }
  }

  return options;
}

function parseHistoryCount(summary) {
  const match = summary.match(/(\d+)/);
  return match ? Number.parseInt(match[1], 10) : 0;
}

async function main() {
  const options = parseArgs(process.argv.slice(2));
  const session = await launchNagariSession({
    seed: options.seed,
    skipBuild: options.skipBuild,
    cdpPort: options.cdpPort,
    connectUrl: options.connectUrl,
  });

  try {
    // 1. 초기 렌더링 및 IPC 부팅 검증
    const initial = await session.snapshot();
    assert.equal(initial.notice, null, `초기 알림 오류가 표시되었다: ${initial.notice}`);
    assert.notEqual(initial.time, "", "시각이 비어 있다");
    assert.notEqual(initial.time, "—", "시각이 렌더링되지 않았다");
    assert.notEqual(initial.date, "—", "날짜가 렌더링되지 않았다");
    assert.notEqual(initial.weather, "—", "날씨가 렌더링되지 않았다");
    assert.notEqual(initial.money, "—", "소지금이 렌더링되지 않았다");
    assert.notEqual(initial.zone, "—", "구역 이름이 렌더링되지 않았다");
    assert.notEqual(initial.location, "—", "장소 이름이 렌더링되지 않았다");
    assert.ok(initial.vitals.length > 0, "몸 상태 항목이 비어 있다");
    assert.ok(
      initial.actions.length + initial.exits.length > 0,
      "할 일 또는 갈 곳 선택지가 하나 이상 있어야 한다",
    );

    // 2. 전체 지도 오버레이 열기·닫기 검증
    await session.openFullMap();
    const zoneCount = await session.page.locator("#fullmap .zone").count();
    assert.ok(zoneCount > 0, "전체 지도에 구역 노드가 렌더링되어야 한다");
    await session.closeFullMap();

    // 3. 저장 화면 열기·닫기 검증 (부팅 시 자동 저장이 생성되었는지 확인)
    await session.openSave();
    const slotCount = await session.page.locator("#save-list li.save-slot").count();
    assert.equal(slotCount, 4, "저장 화면에 4개의 슬롯이 표시되어야 한다");
    await session.pressKey("Escape");
    const afterSaveClose = await session.snapshot();
    assert.equal(afterSaveClose.overlays.save, false, "Escape로 저장 화면이 닫혀야 한다");

    // 4. 숫자 단축키로 실제 이동(또는 행동) IPC 실행 및 상태 갱신 검증
    const candidate =
      initial.exits.find((choice) => !choice.disabled && /^[1-9]$/.test(choice.key)) ??
      initial.actions.find(
        (choice) => !choice.disabled && /^[1-9]$/.test(choice.key) && choice.label !== "잠들기",
      );
    assert.ok(candidate, "단축키로 실행할 수 있는 활성 선택지가 없다");

    const beforeHistory = parseHistoryCount(initial.historySummary);
    await session.pressKey(candidate.key);

    await session.page.waitForFunction(
      ({ prevTime, prevLocation, prevSummary }) => {
        const curTime = document.querySelector("#status-time")?.textContent?.trim() ?? "";
        const curLocation = document.querySelector("#scene-title")?.textContent?.trim() ?? "";
        const curSummary = document.querySelector("#history-summary")?.textContent?.trim() ?? "";
        return curTime !== prevTime || curLocation !== prevLocation || curSummary !== prevSummary;
      },
      {
        prevTime: initial.time,
        prevLocation: initial.location,
        prevSummary: initial.historySummary,
      },
      { timeout: 10_000 },
    );

    const afterAction = await session.snapshot();
    assert.equal(afterAction.notice, null, `행동 후 알림 오류가 표시되었다: ${afterAction.notice}`);
    const afterHistory = parseHistoryCount(afterAction.historySummary);
    assert.ok(
      afterAction.time !== initial.time ||
        afterAction.location !== initial.location ||
        afterHistory > beforeHistory,
      "실제 Rust IPC 이후 시간·위치·기록 중 하나 이상이 바뀌어야 한다",
    );

    // 5. 수협 요약과 창구 표시 검증. 첫날(3월 1일)은 쉬는 날이라 창구가 닫혀 있다.
    const summaryRows = await session.page.locator("#finance-summary li").count();
    assert.ok(summaryRows >= 2, "통장과 다음 상환이 왼쪽 열에 보여야 한다");
    assert.equal(
      await session.page.locator("#bank").isVisible(),
      false,
      "창구가 없는 장소에서는 창구를 보이지 않아야 한다",
    );
    const route = ["마을회관", "우체국", "여객선 부두", "어선 선착장", "수협 위판장"];
    if (afterAction.location !== "주인공 집" && afterAction.location !== "마을회관") {
      route.unshift("주인공 집");
    }
    for (const place of route) {
      if ((await session.snapshot()).location !== place) {
        await session.clickChoice(place);
      }
    }
    await session.page.locator("#bank").waitFor({ state: "visible" });
    const closedText = (await session.page.locator("#bank-closed").textContent()) ?? "";
    assert.match(closedText, /쉬는 날/, "쉬는 날 안내가 보여야 한다");
    await session.page.locator("#bank-amount").fill("1000");
    for (const id of ["deposit", "withdraw", "repay"]) {
      assert.ok(
        await session.page.locator(`#bank-${id}-button`).isDisabled(),
        `닫힌 창구에서는 ${id} 버튼이 잠겨야 한다`,
      );
    }

    // 5b. Phase 9 바다 날씨·배 수리 UI 검증
    const seaLabels = ["잔잔함", "너울", "풍랑", "높은 파도", "폭풍"];
    const weatherText = (await session.page.locator("#status-weather-text").textContent()) ?? "";
    assert.ok(
      seaLabels.some((label) => weatherText.includes(label)),
      `상단 날씨에 바다 상태가 보여야 한다: ${weatherText}`,
    );
    const boatText = (await session.page.locator("#boat-status").textContent()) ?? "";
    assert.match(boatText, /배: 고장/, "왼쪽 열에 배 상태가 보여야 한다");

    await session.clickChoice("어선 선착장");
    await session.page.locator("#harbor-board").waitFor({ state: "visible" });
    const boardRows = await session.page.locator("#harbor-board-list li").count();
    assert.equal(boardRows, 4, "항구 게시판에 바다·출항·예보 4줄이 보여야 한다");
    const dockSnapshot = await session.snapshot();
    const nearSea = dockSnapshot.exits.find((choice) => choice.label === "앞바다");
    assert.ok(nearSea, "갈 곳에 앞바다가 있어야 한다");
    assert.equal(nearSea.disabled, true, "고장 난 배로는 앞바다가 잠겨야 한다");
    assert.ok(nearSea.warning.length > 0, "앞바다 잠금 사유가 보여야 한다");

    await session.clickChoice("여객선 부두");
    await session.page.locator("#ferry-notice").waitFor({ state: "visible" });
    const ferryText = (await session.page.locator("#ferry-notice").textContent()) ?? "";
    assert.match(ferryText, /여객선/, "부두에 여객선 안내가 보여야 한다");

    await session.clickChoice("어선 선착장");
    await session.clickChoice("선박 수리소");
    await session.page.locator("#boat-repair").waitFor({ state: "visible" });
    assert.ok(
      await session.page.locator("#repair-boat-button").isDisabled(),
      "돈이 모자라 수리 버튼이 잠겨야 한다",
    );
    const closedVisible = await session.page.locator("#repair-closed").isVisible();
    const blockedVisible = await session.page.locator("#repair-blocked").isVisible();
    assert.ok(
      closedVisible || blockedVisible,
      "수리소 휴무 안내나 잠금 사유가 보여야 한다",
    );

    // 6. 격리된 임시 저장 폴더에 자동 저장 파일이 기록되었는지 확인
    if (session.saveDir) {
      const autosavePath = path.join(session.saveDir, "autosave.json");
      const stat = await fs.stat(autosavePath);
      assert.ok(stat.isFile() && stat.size > 0, "임시 저장 폴더에 autosave.json이 생성되어야 한다");
    }

    // 7. 옵션 지정 시에만 스크린샷 저장
    if (options.screenshot) {
      const savedPath = await session.screenshot(options.screenshot);
      console.log(`스크린샷 저장: ${savedPath}`);
    }

    // 8. 콘솔·페이지 미처리 오류 없음 확인
    assert.deepEqual(session.errors, [], `런타임 오류가 발생했다:\n${session.errors.join("\n")}`);

    console.log("스모크 플레이테스트 통과!");
    console.log(`실행한 단축키: [${candidate.key}] ${candidate.label}`);
    console.log(formatSnapshot(afterAction));
  } finally {
    await session.close();
  }
}

main().catch((error) => {
  console.error("스모크 플레이테스트 실패:", error);
  process.exit(1);
});
