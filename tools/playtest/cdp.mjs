// Playwright + Tauri 2 WebView2 CDP 플레이테스트 드라이버.
// 실제 Windows Tauri 앱을 격리된 세이브/프로필로 띄워 DOM·입력·IPC를 검증한다.

import { spawn } from "node:child_process";
import fs from "node:fs/promises";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";

export const DEFAULT_DEV_URL = "http://localhost:1420";
export const DEFAULT_SEED = 42;

const THIS_DIR = path.dirname(fileURLToPath(import.meta.url));
export const REPO_ROOT = path.resolve(THIS_DIR, "..", "..");

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

/** 사용 가능한 로컬 TCP 포트를 하나 고른다. */
async function findFreePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.unref();
    server.on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const address = server.address();
      if (!address || typeof address === "string") {
        server.close(() => reject(new Error("사용 가능한 포트를 찾지 못했다.")));
        return;
      }
      const { port } = address;
      server.close((error) => {
        if (error) {
          reject(error);
        } else {
          resolve(port);
        }
      });
    });
  });
}

/** 지정 URL이 HTTP 응답을 돌려줄 때까지 확인한다. */
async function isHttpReady(url) {
  try {
    const response = await fetch(url, { signal: AbortSignal.timeout(1000) });
    return response.ok;
  } catch {
    return false;
  }
}

/** 조건이 참이 되거나 시간 초과가 날 때까지 기다린다. */
async function waitUntil(check, timeoutMs, intervalMs, label) {
  const deadline = Date.now() + timeoutMs;
  let lastError = null;
  while (Date.now() < deadline) {
    try {
      const value = await check();
      if (value) {
        return value;
      }
    } catch (error) {
      lastError = error;
    }
    await sleep(intervalMs);
  }
  const detail = lastError instanceof Error ? ` (${lastError.message})` : "";
  throw new Error(`${label} 대기 시간 초과 (${timeoutMs}ms)${detail}`);
}

/** 자식 프로세스와 그 하위 트리를 정리한다. */
async function terminateProcessTree(child) {
  if (!child || child.exitCode !== null || child.pid === undefined) {
    return;
  }
  const exited = new Promise((resolve) => {
    child.once("exit", resolve);
  });

  if (process.platform === "win32") {
    const killer = spawn("taskkill", ["/PID", String(child.pid), "/T", "/F"], {
      stdio: "ignore",
      windowsHide: true,
    });
    await new Promise((resolve) => killer.once("exit", resolve));
  } else {
    child.kill("SIGTERM");
  }

  await Promise.race([exited, sleep(3000)]);
}

/** Windows 파일 잠금 해제를 기다리며 임시 디렉터리를 지운다. */
async function removeDirWithRetry(dirPath) {
  for (let attempt = 0; attempt < 8; attempt += 1) {
    try {
      await fs.rm(dirPath, { recursive: true, force: true });
      return;
    } catch (error) {
      const code = error && typeof error === "object" && "code" in error ? error.code : null;
      if (code !== "EBUSY" && code !== "EPERM" && code !== "ENOTEMPTY") {
        throw error;
      }
      await sleep(250);
    }
  }
}

/** 디버그 Tauri 바이너리를 빌드한다. */
async function buildTauriDebugBinary() {
  const args = ["build", "-p", "nagari"];
  await new Promise((resolve, reject) => {
    const child = spawn("cargo", args, {
      cwd: REPO_ROOT,
      stdio: ["ignore", "pipe", "pipe"],
      windowsHide: true,
    });
    let stderr = "";
    child.stderr.on("data", (chunk) => {
      stderr += String(chunk);
    });
    child.on("error", reject);
    child.on("exit", (code) => {
      if (code === 0) {
        resolve();
      } else {
        reject(new Error(`cargo build -p nagari 실패 (exit ${code}):\n${stderr.trim()}`));
      }
    });
  });
}

/** Vite 개발 서버가 떠 있지 않으면 직접 띄운다. */
async function ensureViteServer(devUrl, timeoutMs) {
  if (await isHttpReady(devUrl)) {
    return null;
  }
  const viteBin = path.join(REPO_ROOT, "node_modules", "vite", "bin", "vite.js");
  const child = spawn(process.execPath, [viteBin], {
    cwd: REPO_ROOT,
    stdio: ["ignore", "pipe", "pipe"],
    windowsHide: true,
  });

  let stderr = "";
  child.stderr.on("data", (chunk) => {
    stderr += String(chunk);
  });

  try {
    await waitUntil(
      async () => {
        if (child.exitCode !== null) {
          throw new Error(`Vite 서버가 조기 종료됨 (exit ${child.exitCode}): ${stderr.trim()}`);
        }
        return isHttpReady(devUrl);
      },
      timeoutMs,
      200,
      `Vite 개발 서버 (${devUrl})`,
    );
    return child;
  } catch (error) {
    await terminateProcessTree(child);
    throw error;
  }
}

/** WebView2 CDP 엔드포인트가 준비될 때까지 기다린다. */
async function waitForCdpEndpoint(cdpOrigin, appProcess, getAppStderr, timeoutMs) {
  const versionUrl = `${cdpOrigin}/json/version`;
  return waitUntil(
    async () => {
      if (appProcess && appProcess.exitCode !== null) {
        const stderr = getAppStderr().trim();
        throw new Error(
          `NAGARI 앱이 조기 종료됨 (exit ${appProcess.exitCode})${stderr ? `:\n${stderr}` : ""}`,
        );
      }
      const response = await fetch(versionUrl, { signal: AbortSignal.timeout(1000) });
      if (!response.ok) {
        return null;
      }
      const data = await response.json();
      return typeof data?.webSocketDebuggerUrl === "string" ? data : null;
    },
    timeoutMs,
    200,
    `WebView2 CDP (${versionUrl})`,
  );
}

/** 연결된 브라우저에서 NAGARI 메인 페이지를 찾는다. */
async function findNagariPage(browser, timeoutMs) {
  return waitUntil(
    async () => {
      for (const context of browser.contexts()) {
        for (const page of context.pages()) {
          const url = page.url();
          if (url.includes("localhost:1420") || url.startsWith("tauri://")) {
            return page;
          }
          try {
            const hasApp = (await page.locator("#app").count()) > 0;
            if (hasApp) {
              return page;
            }
          } catch {
            // 페이지 초기화 중에는 무시하고 다시 확인한다.
          }
        }
      }
      return null;
    },
    timeoutMs,
    200,
    "NAGARI 페이지",
  );
}

/**
 * 실제 Tauri 2 앱을 WebView2 CDP로 띄우거나 기존 CDP 엔드포인트에 연결한다.
 *
 * @param {object} [options]
 * @param {number} [options.cdpPort]
 * @param {string} [options.connectUrl]
 * @param {number | string} [options.seed]
 * @param {string} [options.saveDir]
 * @param {boolean} [options.keepSaveDir]
 * @param {boolean} [options.skipBuild]
 * @param {string} [options.devUrl]
 * @param {number} [options.startupTimeoutMs]
 */
export async function launchNagariSession(options = {}) {
  const {
    cdpPort: requestedPort,
    connectUrl,
    seed = DEFAULT_SEED,
    saveDir: requestedSaveDir,
    keepSaveDir = false,
    skipBuild = false,
    devUrl = DEFAULT_DEV_URL,
    startupTimeoutMs = 30_000,
  } = options;

  let tempRoot = null;
  let saveDir = requestedSaveDir ? path.resolve(requestedSaveDir) : null;
  let viteProcess = null;
  let appProcess = null;
  let browser = null;
  let cdpPort = requestedPort ?? null;

  const cleanup = async () => {
    if (browser) {
      try {
        await browser.close();
      } catch {
        // 이미 닫힌 연결은 무시한다.
      }
      browser = null;
    }
    if (appProcess) {
      await terminateProcessTree(appProcess);
      appProcess = null;
    }
    if (viteProcess) {
      await terminateProcessTree(viteProcess);
      viteProcess = null;
    }
    if (tempRoot) {
      if (keepSaveDir && saveDir && saveDir.startsWith(tempRoot)) {
        const webviewDir = path.join(tempRoot, "webview2");
        await removeDirWithRetry(webviewDir);
      } else {
        await removeDirWithRetry(tempRoot);
      }
      tempRoot = null;
    }
  };

  try {
    let cdpOrigin;

    if (connectUrl) {
      cdpOrigin = connectUrl.replace(/\/+$/, "");
    } else {
      if (!skipBuild) {
        await buildTauriDebugBinary();
      }

      const binaryName = process.platform === "win32" ? "nagari.exe" : "nagari";
      const binaryPath = path.join(REPO_ROOT, "target", "debug", binaryName);
      await fs.access(binaryPath);

      viteProcess = await ensureViteServer(devUrl, startupTimeoutMs);

      cdpPort = requestedPort ?? (await findFreePort());
      cdpOrigin = `http://127.0.0.1:${cdpPort}`;

      tempRoot = await fs.mkdtemp(path.join(os.tmpdir(), "nagari-playtest-"));
      if (!saveDir) {
        saveDir = path.join(tempRoot, "saves");
      }
      await fs.mkdir(saveDir, { recursive: true });
      const webviewDataDir = path.join(tempRoot, "webview2");
      await fs.mkdir(webviewDataDir, { recursive: true });

      const existingWebviewArgs = process.env.WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS?.trim();
      const debugArg = `--remote-debugging-port=${cdpPort}`;
      const webviewArgs = existingWebviewArgs ? `${existingWebviewArgs} ${debugArg}` : debugArg;

      let appStderr = "";
      appProcess = spawn(binaryPath, [], {
        cwd: REPO_ROOT,
        stdio: ["ignore", "pipe", "pipe"],
        env: {
          ...process.env,
          WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: webviewArgs,
          WEBVIEW2_USER_DATA_FOLDER: webviewDataDir,
          NAGARI_SAVE_DIR: saveDir,
          NAGARI_SEED: String(seed),
          NAGARI_CONTENT_DIR: path.join(REPO_ROOT, "content"),
        },
      });
      appProcess.stderr.on("data", (chunk) => {
        appStderr += String(chunk);
      });

      await waitForCdpEndpoint(cdpOrigin, appProcess, () => appStderr, startupTimeoutMs);
    }

    browser = await chromium.connectOverCDP(cdpOrigin);
    const page = await findNagariPage(browser, startupTimeoutMs);

    const errors = [];
    page.on("pageerror", (error) => {
      errors.push(`pageerror: ${error.message}`);
    });
    page.on("console", (message) => {
      if (message.type() === "error") {
        const url = message.location()?.url ?? "";
        // 개발 서버에 favicon.ico가 없을 때 WebView2가 내는 404는 무시한다.
        if (url.endsWith("/favicon.ico") && message.text().includes("404")) {
          return;
        }
        const suffix = url ? ` (${url})` : "";
        errors.push(`console.error: ${message.text()}${suffix}`);
      }
    });

    const waitForIdle = async (timeoutMs = 10_000) => {
      await page.waitForFunction(
        () => {
          const appEl = document.querySelector("#app");
          return appEl !== null && !appEl.classList.contains("is-busy");
        },
        undefined,
        { timeout: timeoutMs },
      );
    };

    const waitForReady = async (timeoutMs = 15_000) => {
      await page.waitForFunction(
        () => {
          const title = document.querySelector("#scene-title")?.textContent?.trim() ?? "";
          const notice = document.querySelector("#notice");
          const noticeVisible = notice instanceof HTMLElement && !notice.hidden;
          return (title.length > 0 && title !== "—") || noticeVisible;
        },
        undefined,
        { timeout: timeoutMs },
      );
      await waitForIdle(timeoutMs);
    };

    await waitForReady(startupTimeoutMs);

    const snapshot = async () => {
      await waitForIdle();
      return page.evaluate(() => {
        const textOf = (selector) =>
          document.querySelector(selector)?.textContent?.trim() ?? "";
        const isVisible = (selector) => {
          const el = document.querySelector(selector);
          return el instanceof HTMLElement && !el.hidden;
        };
        const readChoices = (listSelector) =>
          Array.from(document.querySelectorAll(`${listSelector} button.choice`)).map((button) => ({
            key: button.querySelector(".choice-key")?.textContent?.trim() ?? "",
            label: button.querySelector(".choice-label")?.textContent?.trim() ?? "",
            meta: button.querySelector(".choice-meta")?.textContent?.trim() ?? "",
            warning: button.querySelector(".choice-warning")?.textContent?.trim() ?? "",
            disabled: button instanceof HTMLButtonElement ? button.disabled : false,
          }));

        return {
          time: textOf("#status-time"),
          date: textOf("#status-date"),
          daylight: textOf("#status-daylight"),
          weather: textOf("#status-weather"),
          money: textOf("#status-money"),
          zone: textOf("#scene-zone"),
          location: textOf("#scene-title"),
          description: textOf("#location-description"),
          banner: isVisible("#status-banner") ? textOf("#status-banner") : null,
          notice: isVisible("#notice") ? textOf("#notice") : null,
          vitals: Array.from(document.querySelectorAll("#vitals li.vital")).map((item) => ({
            label: item.querySelector(".vital-label")?.textContent?.trim() ?? "",
            condition: item.querySelector(".vital-condition")?.textContent?.trim() ?? "",
            title: item.getAttribute("title") ?? "",
          })),
          equipment: Array.from(document.querySelectorAll("#equipment li.equipment-line")).map(
            (item) => ({
              slot: item.querySelector(".equipment-slot")?.textContent?.trim() ?? "",
              name: item.querySelector(".equipment-name")?.textContent?.trim() ?? "",
            }),
          ),
          latestEvents: Array.from(document.querySelectorAll("#latest-events li")).map(
            (item) => item.textContent?.trim() ?? "",
          ),
          latestChanges: isVisible("#latest-changes") ? textOf("#latest-changes") : "",
          actions: readChoices("#actions"),
          exits: readChoices("#exits"),
          carryCount: textOf("#carry-count"),
          carried: Array.from(document.querySelectorAll("#carried li")).map((item) => {
            const name = item.querySelector(".carried-name")?.textContent?.trim();
            if (!name) {
              return item.textContent?.trim() ?? "";
            }
            const meta = item.querySelector(".carried-meta")?.textContent?.trim();
            return meta ? `${name} (${meta})` : name;
          }),
          historySummary: textOf("#history-summary"),
          overlays: {
            fullmap: isVisible("#fullmap-overlay"),
            save: isVisible("#save-overlay"),
            sleep: isVisible("#sleep-overlay"),
          },
        };
      });
    };

    const clickChoice = async (query) => {
      await waitForIdle();
      const buttons = page.locator("#actions button.choice, #exits button.choice");
      const count = await buttons.count();
      const numeric = /^\d+$/.test(String(query)) ? Number.parseInt(String(query), 10) : null;

      if (numeric !== null) {
        if (numeric < 1 || numeric > count) {
          throw new Error(`선택지 번호 ${numeric}가 범위를 벗어났다 (1..${count}).`);
        }
        await buttons.nth(numeric - 1).click();
        await waitForIdle();
        return;
      }

      const targetText = String(query);
      for (let i = 0; i < count; i += 1) {
        const button = buttons.nth(i);
        const label = (await button.locator(".choice-label").textContent())?.trim() ?? "";
        if (label.includes(targetText)) {
          await button.click();
          await waitForIdle();
          return;
        }
      }
      throw new Error(`선택지를 찾지 못했다: "${targetText}"`);
    };

    const pressKey = async (key) => {
      await waitForIdle();
      await page.keyboard.press(key);
      await waitForIdle();
    };

    const clickSelector = async (selector) => {
      await waitForIdle();
      await page.locator(selector).first().click();
      await waitForIdle();
    };

    const clickText = async (text) => {
      await waitForIdle();
      await page.getByRole("button", { name: text }).first().click();
      await waitForIdle();
    };

    const openFullMap = async () => {
      await clickSelector("#open-map-button");
      await page.waitForFunction(() => {
        const overlay = document.querySelector("#fullmap-overlay");
        return overlay instanceof HTMLElement && !overlay.hidden;
      });
    };

    const closeFullMap = async () => {
      await clickSelector("#close-map-button");
      await page.waitForFunction(() => {
        const overlay = document.querySelector("#fullmap-overlay");
        return overlay instanceof HTMLElement && overlay.hidden;
      });
    };

    const openSave = async () => {
      await clickSelector("#open-save-button");
      await page.waitForFunction(() => {
        const overlay = document.querySelector("#save-overlay");
        return overlay instanceof HTMLElement && !overlay.hidden;
      });
    };

    const closeSave = async () => {
      await clickSelector("#close-save-button");
      await page.waitForFunction(() => {
        const overlay = document.querySelector("#save-overlay");
        return overlay instanceof HTMLElement && overlay.hidden;
      });
    };

    const screenshot = async (outputPath) => {
      const resolved = path.resolve(outputPath);
      await fs.mkdir(path.dirname(resolved), { recursive: true });
      await page.screenshot({ path: resolved, fullPage: false });
      return resolved;
    };

    return {
      browser,
      page,
      cdpPort,
      cdpOrigin,
      saveDir,
      errors,
      waitForReady,
      waitForIdle,
      snapshot,
      clickChoice,
      pressKey,
      clickSelector,
      clickText,
      openFullMap,
      closeFullMap,
      openSave,
      closeSave,
      screenshot,
      close: cleanup,
    };
  } catch (error) {
    await cleanup();
    throw error;
  }
}

/** 스냅숏을 터미널에 읽기 쉬운 텍스트로 정리한다. */
export function formatSnapshot(snap) {
  const lines = [
    `[${snap.date} ${snap.time}] ${snap.daylight} | ${snap.weather} | ${snap.money}`,
    `위치: ${snap.zone} — ${snap.location}`,
  ];
  if (snap.banner) {
    lines.push(`상태: ${snap.banner}`);
  }
  if (snap.notice) {
    lines.push(`알림: ${snap.notice}`);
  }
  if (snap.vitals.length > 0) {
    lines.push(`몸 상태: ${snap.vitals.map((v) => `${v.label}(${v.condition})`).join(", ")}`);
  }
  if (snap.latestEvents.length > 0) {
    lines.push(`직전 결과: ${snap.latestEvents.join(" / ")}`);
  }
  if (snap.latestChanges) {
    lines.push(`변화: ${snap.latestChanges}`);
  }
  if (snap.actions.length > 0) {
    lines.push("할 일:");
    for (const choice of snap.actions) {
      const tag = choice.key ? `[${choice.key}]` : "[-]";
      const lock = choice.disabled ? " (잠김)" : "";
      lines.push(`  ${tag} ${choice.label} — ${choice.meta}${lock}`);
    }
  }
  if (snap.exits.length > 0) {
    lines.push("갈 곳:");
    for (const choice of snap.exits) {
      const tag = choice.key ? `[${choice.key}]` : "[-]";
      const lock = choice.disabled ? " (잠김)" : "";
      lines.push(`  ${tag} ${choice.label} — ${choice.meta}${lock}`);
    }
  }
  lines.push(`소지품 (${snap.carryCount}): ${snap.carried.join(", ")}`);
  lines.push(`기록: ${snap.historySummary}`);
  return lines.join("\n");
}
