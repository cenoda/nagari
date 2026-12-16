// NAGARI 에이전트·개발자용 유연한 WebView2 CDP 플레이테스트 러너.
// 스텝 인자(--step)나 파일(--steps-file)로 실제 Tauri 앱을 조작하고 상태를 출력한다.

import fs from "node:fs/promises";
import process from "node:process";

import { DEFAULT_SEED, formatSnapshot, launchNagariSession } from "./cdp.mjs";

function printHelp() {
  console.log(
    [
      "사용법: node tools/playtest/run.mjs [옵션]",
      "",
      "옵션:",
      "  --seed <u64>          새 게임 시드 (기본값: 42)",
      "  --save-dir <dir>      세이브 디렉터리 지정 (미지정 시 임시 폴더 사용 후 삭제)",
      "  --keep-save           임시 세이브 디렉터리를 종료 후에도 보존",
      "  --port <port>         WebView2 CDP 포트 지정",
      "  --connect <url>       이미 실행 중인 WebView2 CDP URL에 연결",
      "  --skip-build          cargo build -p nagari 생략",
      "  --json                스냅숏을 JSON으로 출력",
      "  --step <command>      실행할 단계 (여러 번 지정 가능)",
      "  --steps-file <path>   줄 단위 단계 목록 파일 ('-'는 표준 입력)",
      "",
      "지원하는 단계 명령:",
      "  snapshot              현재 화면 상태 출력",
      "  key:<key>             키 입력 (예: key:1, key:Escape)",
      "  choice:<번호|이름>    선택지 클릭 (예: choice:1, choice:이웃집)",
      "  click:<버튼 텍스트>   보이는 버튼 클릭 (예: click:전체 지도)",
      "  selector:<CSS선택자>  CSS 선택자로 요소 클릭",
      "  map:open | map:close  전체 지도 열기 / 닫기",
      "  save:open | save:close 저장 화면 열기 / 닫기",
      "  screenshot:<경로>     스크린샷 저장",
      "  wait:<ms>             지정 밀리초 대기",
    ].join("\n"),
  );
}

function parseArgs(argv) {
  const options = {
    seed: DEFAULT_SEED,
    saveDir: undefined,
    keepSaveDir: false,
    cdpPort: undefined,
    connectUrl: undefined,
    skipBuild: false,
    json: false,
    steps: [],
    stepsFile: null,
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--") {
      continue;
    } else if (arg === "--help" || arg === "-h") {
      printHelp();
      process.exit(0);
    } else if (arg === "--seed") {
      const value = argv[i + 1];
      if (!value || !/^\d+$/.test(value)) {
        throw new Error("--seed 뒤에 정수 시드가 필요하다.");
      }
      options.seed = Number.parseInt(value, 10);
      i += 1;
    } else if (arg === "--save-dir") {
      const value = argv[i + 1];
      if (!value) {
        throw new Error("--save-dir 뒤에 경로가 필요하다.");
      }
      options.saveDir = value;
      i += 1;
    } else if (arg === "--keep-save") {
      options.keepSaveDir = true;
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
    } else if (arg === "--json") {
      options.json = true;
    } else if (arg === "--step") {
      const value = argv[i + 1];
      if (!value) {
        throw new Error("--step 뒤에 명령 문자열이 필요하다.");
      }
      options.steps.push(value);
      i += 1;
    } else if (arg === "--steps-file") {
      const value = argv[i + 1];
      if (!value) {
        throw new Error("--steps-file 뒤에 파일 경로가 필요하다.");
      }
      options.stepsFile = value;
      i += 1;
    } else {
      throw new Error(`알 수 없는 옵션: ${arg}`);
    }
  }

  return options;
}

async function readStepsFile(filePath) {
  let raw;
  if (filePath === "-") {
    const chunks = [];
    for await (const chunk of process.stdin) {
      chunks.push(Buffer.from(chunk));
    }
    raw = Buffer.concat(chunks).toString("utf8");
  } else {
    raw = await fs.readFile(filePath, "utf8");
  }
  return raw
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => line.length > 0 && !line.startsWith("#"));
}

async function runStep(session, step, asJson) {
  if (step === "snapshot") {
    const snap = await session.snapshot();
    console.log(asJson ? JSON.stringify(snap, null, 2) : formatSnapshot(snap));
    return;
  }
  if (step === "map:open") {
    await session.openFullMap();
    return;
  }
  if (step === "map:close") {
    await session.closeFullMap();
    return;
  }
  if (step === "save:open") {
    await session.openSave();
    return;
  }
  if (step === "save:close") {
    await session.closeSave();
    return;
  }

  const colon = step.indexOf(":");
  if (colon === -1) {
    throw new Error(`알 수 없는 단계 명령: "${step}"`);
  }
  const command = step.slice(0, colon);
  const argument = step.slice(colon + 1);

  switch (command) {
    case "key":
      await session.pressKey(argument);
      break;
    case "choice":
      await session.clickChoice(argument);
      break;
    case "click":
      await session.clickText(argument);
      break;
    case "selector":
      await session.clickSelector(argument);
      break;
    case "screenshot": {
      const saved = await session.screenshot(argument);
      console.log(`screenshot: ${saved}`);
      break;
    }
    case "wait": {
      const ms = Number.parseInt(argument, 10);
      if (Number.isNaN(ms) || ms < 0) {
        throw new Error(`잘못된 대기 시간: "${argument}"`);
      }
      await new Promise((resolve) => setTimeout(resolve, ms));
      break;
    }
    default:
      throw new Error(`지원하지 않는 단계 명령: "${step}"`);
  }
}

async function main() {
  const options = parseArgs(process.argv.slice(2));
  const steps = [...options.steps];
  if (options.stepsFile) {
    steps.push(...(await readStepsFile(options.stepsFile)));
  }
  if (steps.length === 0) {
    steps.push("snapshot");
  }

  const session = await launchNagariSession({
    seed: options.seed,
    saveDir: options.saveDir,
    keepSaveDir: options.keepSaveDir,
    cdpPort: options.cdpPort,
    connectUrl: options.connectUrl,
    skipBuild: options.skipBuild,
  });

  try {
    for (const step of steps) {
      await runStep(session, step, options.json);
    }
    if (session.errors.length > 0) {
      throw new Error(`런타임 오류가 발생했다:\n${session.errors.join("\n")}`);
    }
  } finally {
    await session.close();
  }
}

main().catch((error) => {
  console.error("플레이테스트 실행 실패:", error);
  process.exit(1);
});
