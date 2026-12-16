# PLAYTEST.md — 에이전트·개발자 플레이테스트 도구

Phase 작업과 별개로, AI 에이전트와 개발자가 게임을 직접 플레이하며 규칙·밸런스·UI·IPC를 검증할 수 있도록 마련한 개발 전용 도구 기록이다.

## 개요

| 도구 | 경로 | 용도 |
|---|---|---|
| Rust CLI 러너 | `crates/nagari-cli/` | `nagari-core`를 Tauri 없이 터미널에서 직접 실행. 빠른 장기 턴 시뮬레이션, 밸런스·규칙 검증, 고정 시드 재현 |
| Playwright WebView2 CDP | `tools/playtest/` | 실제 실행 중인 Tauri 2 앱(WebView2)에 `playwright-core`로 CDP 연결. DOM·클릭·단축키 `1~9`·스크린샷·실제 IPC·세이브/로드 E2E 검증 |

---

## 1. Rust CLI 플레이 러너 (`nagari-cli`)

추가 외부 크레이트 없이 `nagari-core`와 `serde_json`만 사용한다.

### 실행

```sh
# 대화형 REPL
cargo run -p nagari-cli -- --seed 42

# 비대화형 명령 실행 (에이전트 스크립트용)
cargo run -p nagari-cli -- --seed 42 --exec "action rest_at_home" --exec "travel neighbor_house"

# JSON 출력 (NDJSON: 매 턴 GameView 또는 {"error": "..."})
cargo run -p nagari-cli -- --seed 42 --json --exec "state" --exec "action rest_at_home"

# 기존 세이브 불러와 이어하기
cargo run -p nagari-cli -- --load path/to/autosave.json
```

### CLI 옵션

- `--content <dir>`: 콘텐츠 디렉터리 지정 (기본 탐색 순서: `NAGARI_CONTENT_DIR` → `./content` → `../content`)
- `--seed <u64>`: 시작 시드 지정 (기본값: `DEFAULT_SEED`)
- `--load <path>`: 세이브 JSON 파일로 시작
- `--json`: 텍스트 요약 대신 NDJSON으로 출력
- `--exec <cmd>`: 명령을 순서대로 실행 후 종료 (반복 지정 가능, 표준입력 파이프도 지원)
- `-h` / `--help`: 사용법 출력

### 지원 명령 (대소문자 무시)

- `state` / `s` — 현재 상태 출력
- `travel <location_id>` / `go <location_id>` — 장소 이동
- `action <action_id>` / `do <action_id>` — 행동 실행
- `sleep <hours>` — 수면 (1~12시간)
- `equip <uid>` / `unequip <slot>` — 의복·장비 착용/해제 (`hat`, `coat`, `top`, `bottom`, `underwear`, `socks`, `shoes`, `tool`, `bag`)
- `store <uid>` / `take <uid>` — 집 보관함 넣기/꺼내기
- `stash <amount>` / `withdraw <amount>` — 집 보관함 현금 넣기/꺼내기
- `bank-deposit <amount>` / `bank-withdraw <amount>` / `repay <amount>` — 수협 창구에서 통장 넣기/찾기, 빚 갚기
- `leave_hospital` / `discharge` — 퇴원하기
- `new [seed]` — 새 게임 시작
- `save <path>` / `load <path>` — 세이브 파일 저장/불러오기
- `help` / `?`, `quit` / `exit` / `q`

---

## 2. Playwright + Tauri 2 WebView2 CDP (`tools/playtest/`)

Windows의 Tauri 2는 Edge WebView2를 사용하므로, `playwright-core`(Apache-2.0, 별도 Chromium 다운로드 없음)로 원격 디버깅 포트에 붙어 실제 데스크톱 앱 창을 조작한다.

### 테스트 격리용 환경변수 (`src-tauri`)

- `NAGARI_SAVE_DIR`: 앱 데이터 폴더 대신 지정 경로에 세이브를 읽고 쓴다.
- `NAGARI_SEED`: 새 게임 시작 시 시계 대신 지정한 정수(`u64`) 시드를 사용한다.

하네스(`tools/playtest/cdp.mjs`)는 기본적으로 임시 `NAGARI_SAVE_DIR`과 임시 `WEBVIEW2_USER_DATA_FOLDER`를 만들고, 종료 시 앱 프로세스 트리(`taskkill /T /F`)와 임시 폴더를 정리한다.

### 스모크 테스트

```sh
pnpm playtest:smoke
pnpm playtest:smoke -- --skip-build --seed 42
pnpm playtest:smoke -- --skip-build --screenshot path/to/shot.png
```

검증 항목: 초기 DOM·IPC 렌더, 전체 지도 열기/닫기, 저장 화면 열기/닫기(4슬롯), 숫자 키 단축키(`1~9`) 행동 실행 후 시각·장소·로그 갱신, 임시 폴더 수협 요약과 쉬는 날 창구 잠금, `autosave.json` 생성, 런타임 콘솔/페이지 오류 0건.

### 에이전트 단계 실행 러너 (`playtest:run`)

```sh
pnpm playtest:run -- --skip-build --seed 42 --step "choice:이웃집" --step "snapshot"
pnpm playtest:run -- --skip-build --json --step "map:open" --step "screenshot:tmp_map.png" --step "map:close"
```

- 옵션: `--seed <u64>`, `--save-dir <dir>`, `--keep-save`, `--port <port>`, `--connect <url>`, `--skip-build`, `--json`, `--step <cmd>` (반복 가능), `--steps-file <path|->`
- 지원 스텝: `snapshot`, `key:<key>`, `choice:<index|label>`, `click:<text>`, `selector:<css>`, `map:open`, `map:close`, `save:open`, `save:close`, `screenshot:<path>`, `wait:<ms>`
