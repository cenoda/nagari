# 에셋 구조 및 제작 규칙

로컬 이미지 모델로 제작하는 2D 도트 에셋의 배치 구조와 파일 명명 규칙이다.
기존 코드(`crates/`, `src-tauri/`, `src/`, `content/`, `phase/`)와 겹치지 않도록 에셋 작업 공간과 배포용 에셋 경로를 분리해 관리한다.

## 어느 폴더에 넣나

- `art-work/`는 게임 저장소 안의 **로컬 작업 공간**이다. `raw/`는 생성 원본, `staged/`는 후처리·비교가 필요한 후보용이다. 둘 다 Git·빌드에 넣지 않는다.
- `public/art/`는 **게임이 실제로 읽고 배포하는 에셋**이다. 데모와 릴리즈의 에셋 폴더를 따로 두지 않는다. 데모에 넣는 PNG는 곧 배포 대상이므로 재배포 조건을 확인한 뒤 이곳에 둔다.
- `D:/projects/nagari-art-pipeline/`은 이 PC에서 쓰는 **저장소 밖 실행 도구 폴더**다. `M-P1` 모델·Python 환경·시험 출력은 여기에 둔다. 추가 설치나 작업 환경 복원은 `phase/phase-4/pipeline.md`를 참고한다.

`raw/` → `staged/` → `public/art/`를 반드시 전부 거칠 필요는 없다. 예를 들어 `M-P1`의 16×16 PNG가 수정 없이 쓸 만하면, 원래 위치에서 확인한 뒤 최종본만 `public/art/`에 바로 복사한다. 후처리나 후보 비교가 필요할 때만 `art-work/`를 쓴다.

## 디렉터리 구조

```text
art-work/                  # (git 제외) 로컬 AI 생성 원본·후보·후처리 작업 공간
├── raw/                   # 모델 직출력 원본 (1024×1024 등)
│   ├── portraits/
│   ├── items/
│   ├── ui/
│   └── scenes/
└── staged/                # 다운스케일·배경 제거·팔레트 정리 중인 검수 후보
    ├── portraits/
    ├── items/
    ├── ui/
    └── scenes/

public/art/                # 커밋·번들 대상 최종 픽셀아트 (Vite가 dist/art/로 그대로 복사)
├── portraits/
│   ├── player/            # 주인공 도트 (1차 목표: base.png 32×32)
│   └── npcs/              # 추후 NPC 도트 (<npc_id>.png)
├── items/                 # 아이템·의복 아이콘 (<item_id>.png)
├── ui/                    # 날씨·상태 등 최소 UI 아이콘
└── scenes/                # 추후 구역·장소 썸네일 (<zone_id>.png 또는 <location_id>.png)
```

- `public/art/`를 쓰는 이유:
  - Vite가 JS/CSS 번들을 넣는 `dist/assets/`와 경로가 겹치지 않는다.
  - 실행 시 `/art/...` 경로로 바로 참조할 수 있어, `src-tauri/tauri.conf.json`의 현재 CSP(`img-src 'self' data:`)와 그대로 호환된다.
  - `src/`나 `crates/`를 건드리지 않고 콘텐츠 ID 기준으로 독립 확장할 수 있다.
- 주의: `public/` 아래의 모든 파일은 그대로 `dist/`와 배포 빌드에 포함되므로, 원본 고해상도 이미지·임시 파일·문서(`.md`)는 `public/art/`에 넣지 않는다.

## 규격과 파일명

파일명은 `content/*.json` 및 `src/types.ts`의 영문 ID(`snake_case`)와 일치시킨다. 최종 파일은 **PNG**, **안티앨리어싱 없는 정수 픽셀**을 기준으로 한다. 아이콘처럼 배경이 없어야 하는 파일은 투명 배경으로 저장한다. 이미 목표 격자로 생성된 파일은 리사이즈하지 않는다.

| 분류 | 경로 | 권장 해상도 | 현재 기준 파일명 예시 |
|---|---|---|---|
| 주인공 도트 (1차 목표) | `public/art/portraits/player/` | `32×32` | `base.png` (추후 상태 변주: `cold.png`, `hot.png`, `tired.png`, `hungry.png`, `hurt.png`, `hospitalized.png`) |
| 아이템·의복 | `public/art/items/` | `16×16` 또는 `32×32` | `cotton_underwear.png`, `knit_shirt.png`, `work_trousers.png`, `cotton_socks.png`, `rubber_shoes.png`, `spring_coat.png`, `wool_cap.png`, `cloth_bag.png` |
| 날씨 UI | `public/art/ui/` | `16×16` | `weather_clear.png`, `weather_cloudy.png`, `weather_rain.png`, `weather_windy.png` |
| 착용 슬롯 UI (선택) | `public/art/ui/` | `16×16` | `slot_hat.png`, `slot_coat.png`, `slot_top.png`, `slot_bottom.png`, `slot_underwear.png`, `slot_socks.png`, `slot_shoes.png`, `slot_tool.png`, `slot_bag.png` |
| NPC 도트 (추후) | `public/art/portraits/npcs/` | `32×32` | `<npc_id>.png` |
| 실제 맵 배경 (Phase 4) | `public/art/scenes/` | 샘플 후 확정(제안 `384×256`) | `island_full.png` |
| 구역·장소 (추후) | `public/art/scenes/` | 추후 확정 | `village.png`, `village_center.png`, `harbor.png` 등 |

## 시각 톤 가이드 (`design.md` 기준)

- 배경: 2007년, 울릉도 모티프의 밝고 평화로운 현대 한국 섬마을 일상.
- 화면 톤: 무채색 기반 UI(`#f4f4f4` 라이트 / `#151515` 다크 모드 모두 대응)에 어우러지도록 과도한 네온·형광·광택 셰이딩을 피하고, 라이트/다크 양쪽 배경에서 실루엣이 읽히게 어두운 외곽선이나 적절한 명도 대비를 둔다.
- 현재 UI의 `.portrait-canvas`는 `8rem × 8rem`(`128×128px`, `image-rendering: pixelated`)이므로 `32×32` 도트가 정확히 4배 정수 배율로 선명하게 표시된다.
- 실제 맵 배경(Phase 4)은 저채도 컬러로 시작한다. 그림에 구역명·현재 위치·미개방 표시·이동 경로를 그려 넣지 않고, `바다` 라벨을 놓을 여백을 둔다. 경고(`caution`/`danger`)·증감(초록/빨강) 색과 겹치지 않게 하고 라이트·다크 양쪽에서 라벨이 읽히는지 확인한다. 원본 해상도와 표시 배율은 샘플과 최소 창 확인 뒤 확정한다.

## 커밋 전 라이선스 확인

- 이 리포지토리는 퍼블릭 **MIT**(`LICENSE`)이다.
- 로컬 AI 모델로 직접 생성한 이미지라도, 사용한 **체크포인트와 LoRA 모두** 생성 결과물의 상업적 이용 및 재배포를 허용하는 라이선스인지 확인한 뒤에만 `public/art/`로 옮겨 커밋한다.
- 외부 에셋(타인 제작 리소스)은 `AGENTS.md`의 허용 라이선스와 `CREDITS.md` 기록 규칙을 따른다.
