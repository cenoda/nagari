# 나가리 (NAGARI)

울릉도를 모티프로 한 가상의 현대 섬마을을 배경으로 하는 텍스트 기반 하드코어 싱글플레이 생활 RPG / TRPG.

밝고 평화로운 일상의 분위기 위에 복잡하고 난이도 높은 시스템을 얹는다. 행동과 시간 소모 기반 턴제, 비선형 다중 엔딩(엔딩 이후에도 같은 세계에서 계속 플레이 가능).

> 현재 상태: Phase 1 수직 슬라이스 구현 완료. 분 단위 시간·날씨, 2계층 장소 이동, 주요 스탯·소지금, 확률 판정, JSON 콘텐츠 로더, Tauri IPC, 최소 UI가 연결되어 있다.

## 요구 사항

- Rust (stable, MSVC 툴체인)
- Microsoft C++ Build Tools (Windows)
- WebView2 (Windows 10/11 기본 포함)
- Node.js 20.19+ / 22.12+
- pnpm

## 실행

```sh
pnpm install
pnpm tauri dev     # 개발 실행
pnpm tauri build   # 배포 빌드 (target/release/bundle)
```

## 구조

```
crates/nagari-core/   게임 코어 (모든 게임 로직·세계 상태, Tauri 비의존)
src-tauri/            Tauri 셸 (IPC 연결)
src/                  프런트엔드 (Vanilla TypeScript)
content/              게임 콘텐츠 데이터 (JSON)
```

개발 규칙은 [AGENTS.md](AGENTS.md)를 따른다.

## 라이선스

[MIT](LICENSE). 포함된 외부 에셋의 출처와 라이선스는 [CREDITS.md](CREDITS.md)에 있다.
