//! NAGARI 데스크톱 셸.
//!
//! 게임 규칙은 모두 `nagari-core`에 있고, 이 계층은 세션을 보관하고
//! 파일 입출력·시계 읽기·IPC 전달만 담당한다.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use nagari_core::content::Content;
use nagari_core::{DEFAULT_SEED, GameSession, GameStatus, GameView, SaveFile, SaveSummary};
use serde::{Deserialize, Serialize};
use tauri::Manager;

/// Tauri가 관리하는 셸 상태.
struct AppState {
    /// 시작 시 한 번 읽어 둔 콘텐츠. 새 게임·세이브 복원에서 재사용한다.
    content: Content,
    /// 세이브 파일을 저장하는 디렉터리.
    save_dir: PathBuf,
    /// 현재 게임 세션.
    session: Mutex<GameSession>,
}

/// 세이브 슬롯 식별자.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum SaveSlot {
    Auto,
    Slot1,
    Slot2,
    Slot3,
}

impl SaveSlot {
    const ALL: [SaveSlot; 4] = [
        SaveSlot::Auto,
        SaveSlot::Slot1,
        SaveSlot::Slot2,
        SaveSlot::Slot3,
    ];

    const fn filename(self) -> &'static str {
        match self {
            SaveSlot::Auto => "autosave.json",
            SaveSlot::Slot1 => "slot1.json",
            SaveSlot::Slot2 => "slot2.json",
            SaveSlot::Slot3 => "slot3.json",
        }
    }
}

/// 상태를 바꾸는 커맨드의 반환값.
#[derive(Debug, Serialize)]
struct CommandResult {
    view: GameView,
    autosave_error: Option<String>,
}

/// 세이브 목록 한 칸의 상태.
#[derive(Debug, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum SaveSlotStatus {
    Empty,
    Valid {
        saved_at_ms: u64,
        summary: SaveSummary,
    },
    Unreadable {
        reason: String,
    },
}

/// 프런트엔드 세이브 목록 항목.
#[derive(Debug, Serialize)]
struct SaveSlotEntry {
    slot: SaveSlot,
    #[serde(flatten)]
    status: SaveSlotStatus,
}

/// 현재 시각을 에포크 밀리초로 읽는다. 시계를 읽는 곳은 이 셸 계층뿐이다.
fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// `NAGARI_SEED` 환경변수 문자열이 유효한 `u64`이면 그 값을 쓰고, 아니면 기본 시드를 쓴다.
fn resolve_seed(override_raw: Option<&str>, fallback: u64) -> u64 {
    override_raw
        .and_then(|raw| raw.trim().parse::<u64>().ok())
        .unwrap_or(fallback)
}

/// `NAGARI_SAVE_DIR` 환경변수 문자열이 비어 있지 않으면 그 경로를 쓰고, 아니면 기본 경로를 쓴다.
fn resolve_save_dir(override_raw: Option<&str>, default_dir: PathBuf) -> PathBuf {
    match override_raw.map(str::trim).filter(|raw| !raw.is_empty()) {
        Some(dir) => PathBuf::from(dir),
        None => default_dir,
    }
}

/// 새 게임 시드를 만든다.
fn fresh_seed() -> u64 {
    let fallback = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(DEFAULT_SEED, |elapsed| elapsed.as_millis() as u64);
    let override_raw = std::env::var("NAGARI_SEED").ok();
    resolve_seed(override_raw.as_deref(), fallback)
}

/// 같은 디렉터리에 임시 파일을 쓴 뒤 이름을 바꿔 반쯤 쓰인 세이브가 남지 않게 한다.
fn write_atomic(dir: &Path, filename: &str, contents: &str) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|error| format!("저장 폴더를 만들지 못했다: {error}"))?;
    let target = dir.join(filename);
    let tmp = dir.join(format!("{filename}.tmp"));
    fs::write(&tmp, contents).map_err(|error| format!("임시 저장 파일을 쓰지 못했다: {error}"))?;
    if let Err(error) = fs::rename(&tmp, &target) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("저장 파일을 교체하지 못했다: {error}"));
    }
    Ok(())
}

/// 지정한 슬롯에 세션을 저장한다.
fn write_slot(save_dir: &Path, slot: SaveSlot, session: &GameSession) -> Result<(), String> {
    let save = session.to_save(now_ms());
    let json = save.to_json().map_err(|error| error.to_string())?;
    write_atomic(save_dir, slot.filename(), &json)
}

/// 자동 저장을 시도하고 실패 시 오류 문자열만 돌려준다.
fn try_autosave(save_dir: &Path, session: &GameSession) -> Option<String> {
    write_slot(save_dir, SaveSlot::Auto, session).err()
}

/// 네 슬롯 파일을 읽어 목록 정보를 만든다.
fn inspect_all_slots(save_dir: &Path) -> Vec<SaveSlotEntry> {
    SaveSlot::ALL
        .into_iter()
        .map(|slot| {
            let path = save_dir.join(slot.filename());
            let status = match fs::read_to_string(&path) {
                Ok(json) => match SaveFile::from_json(&json) {
                    Ok(save) => SaveSlotStatus::Valid {
                        saved_at_ms: save.saved_at_ms,
                        summary: save.summary,
                    },
                    Err(error) => SaveSlotStatus::Unreadable {
                        reason: error.to_string(),
                    },
                },
                Err(error) if error.kind() == ErrorKind::NotFound => SaveSlotStatus::Empty,
                Err(error) => SaveSlotStatus::Unreadable {
                    reason: format!("파일을 읽지 못했다: {error}"),
                },
            };
            SaveSlotEntry { slot, status }
        })
        .collect()
}

/// 복원할 수 없는 자동 저장 파일을 다른 이름으로 옮겨 둔다.
///
/// 그대로 두면 다음 자동 저장이 덮어써서 원래 진행이 사라지므로, 실행 시 한 번 확인한다.
fn set_aside_unrestorable_autosave(content: &Content, save_dir: &Path) {
    let path = save_dir.join(SaveSlot::Auto.filename());
    let Ok(json) = fs::read_to_string(&path) else {
        return;
    };
    let restorable = SaveFile::from_json(&json)
        .ok()
        .is_some_and(|save| GameSession::from_save(content.clone(), save).is_ok());
    if restorable {
        return;
    }
    let backup = save_dir.join(format!("autosave.unreadable-{}.json", now_ms()));
    if let Err(error) = fs::rename(&path, &backup) {
        eprintln!("복원할 수 없는 자동 저장을 옮기지 못했다: {error}");
    }
}

/// 실행 시 가장 최근의 유효한 세이브를 복원하고, 없으면 새 게임을 시작해 자동 저장한다.
fn restore_latest_or_new(content: &Content, save_dir: &Path) -> GameSession {
    set_aside_unrestorable_autosave(content, save_dir);
    let mut candidates: Vec<(u64, SaveSlot, SaveFile)> = SaveSlot::ALL
        .into_iter()
        .filter_map(|slot| {
            let json = fs::read_to_string(save_dir.join(slot.filename())).ok()?;
            let save = SaveFile::from_json(&json).ok()?;
            Some((save.saved_at_ms, slot, save))
        })
        .collect();

    // saved_at_ms 내림차순, 같으면 Auto → Slot1..3 순서.
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    for (_, _, save) in candidates {
        if let Ok(session) = GameSession::from_save(content.clone(), save) {
            return session;
        }
    }

    let session = GameSession::new(content.clone(), fresh_seed());
    if let Some(error) = try_autosave(save_dir, &session) {
        eprintln!("초기 자동 저장에 실패했다: {error}");
    }
    session
}

/// 현재 상태 스냅숏.
#[tauri::command]
fn get_state(state: tauri::State<'_, AppState>) -> Result<GameView, String> {
    let session = state.session.lock().map_err(|error| error.to_string())?;
    Ok(session.view())
}

/// 네 세이브 슬롯의 목록을 조회한다.
#[tauri::command]
fn list_saves(state: tauri::State<'_, AppState>) -> Result<Vec<SaveSlotEntry>, String> {
    let _session = state.session.lock().map_err(|error| error.to_string())?;
    Ok(inspect_all_slots(&state.save_dir))
}

/// 수동 슬롯(1~3)에 현재 세션을 저장한다.
#[tauri::command]
fn save_to_slot(state: tauri::State<'_, AppState>, slot: SaveSlot) -> Result<(), String> {
    if slot == SaveSlot::Auto {
        return Err("자동 저장 슬롯에는 수동 저장할 수 없다".to_string());
    }
    let session = state.session.lock().map_err(|error| error.to_string())?;
    write_slot(&state.save_dir, slot, &session)
}

/// 지정한 슬롯에서 세션을 불러온 뒤 자동 저장한다.
#[tauri::command]
fn load_save(state: tauri::State<'_, AppState>, slot: SaveSlot) -> Result<CommandResult, String> {
    let path = state.save_dir.join(slot.filename());
    let json = fs::read_to_string(&path).map_err(|error| {
        if error.kind() == ErrorKind::NotFound {
            "해당 슬롯에 저장된 게임이 없다".to_string()
        } else {
            format!("세이브 파일을 읽지 못했다: {error}")
        }
    })?;
    let save = SaveFile::from_json(&json).map_err(|error| error.to_string())?;
    let restored =
        GameSession::from_save(state.content.clone(), save).map_err(|error| error.to_string())?;

    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    *session = restored;
    let view = session.view();
    let autosave_error = try_autosave(&state.save_dir, &session);
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 새 게임을 시작하고 자동 저장한다.
#[tauri::command]
fn new_game(
    state: tauri::State<'_, AppState>,
    seed: Option<u64>,
    gender: Option<nagari_core::PlayerGender>,
) -> Result<CommandResult, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    *session = GameSession::with_gender(
        state.content.clone(),
        seed.unwrap_or_else(fresh_seed),
        gender.unwrap_or_default(),
    );
    let view = session.view();
    let autosave_error = try_autosave(&state.save_dir, &session);
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 들고 있는 물건을 착용한다.
#[tauri::command]
fn equip_item(state: tauri::State<'_, AppState>, uid: u64) -> Result<CommandResult, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    let view = session.equip(uid).map_err(|error| error.to_string())?;
    let autosave_error = try_autosave(&state.save_dir, &session);
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 착용한 물건을 벗는다.
#[tauri::command]
fn unequip_item(state: tauri::State<'_, AppState>, slot: String) -> Result<CommandResult, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    let view = session.unequip(&slot).map_err(|error| error.to_string())?;
    let autosave_error = try_autosave(&state.save_dir, &session);
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 들고 있는 물건을 집 보관함에 넣는다.
#[tauri::command]
fn store_item(state: tauri::State<'_, AppState>, uid: u64) -> Result<CommandResult, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    let view = session.store_item(uid).map_err(|error| error.to_string())?;
    let autosave_error = try_autosave(&state.save_dir, &session);
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 집 보관함에서 물건을 꺼낸다.
#[tauri::command]
fn take_item(state: tauri::State<'_, AppState>, uid: u64) -> Result<CommandResult, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    let view = session.take_item(uid).map_err(|error| error.to_string())?;
    let autosave_error = try_autosave(&state.save_dir, &session);
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 들고 있는 현금을 보관함에 넣는다.
#[tauri::command]
fn stash_cash(state: tauri::State<'_, AppState>, amount: i64) -> Result<CommandResult, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    let view = session
        .stash_cash(amount)
        .map_err(|error| error.to_string())?;
    let autosave_error = try_autosave(&state.save_dir, &session);
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 보관함에 둔 돈을 찾는다.
#[tauri::command]
fn withdraw_cash(state: tauri::State<'_, AppState>, amount: i64) -> Result<CommandResult, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    let view = session
        .withdraw_cash(amount)
        .map_err(|error| error.to_string())?;
    let autosave_error = try_autosave(&state.save_dir, &session);
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 들고 있는 현금을 통장에 넣는다.
#[tauri::command]
fn bank_deposit(state: tauri::State<'_, AppState>, amount: i64) -> Result<CommandResult, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    let view = session
        .bank_deposit(amount)
        .map_err(|error| error.to_string())?;
    let autosave_error = try_autosave(&state.save_dir, &session);
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 통장에서 현금을 찾는다.
#[tauri::command]
fn bank_withdraw(state: tauri::State<'_, AppState>, amount: i64) -> Result<CommandResult, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    let view = session
        .bank_withdraw(amount)
        .map_err(|error| error.to_string())?;
    let autosave_error = try_autosave(&state.save_dir, &session);
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 들고 있는 현금으로 빚을 갚는다.
#[tauri::command]
fn bank_repay(state: tauri::State<'_, AppState>, amount: i64) -> Result<CommandResult, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    let view = session
        .bank_repay(amount)
        .map_err(|error| error.to_string())?;
    let autosave_error = try_autosave(&state.save_dir, &session);
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 배를 수리소에 맡긴다.
#[tauri::command]
fn repair_boat(state: tauri::State<'_, AppState>) -> Result<CommandResult, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    let view = session.repair_boat().map_err(|error| error.to_string())?;
    let autosave_error = try_autosave(&state.save_dir, &session);
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 보건소 퇴원.
#[tauri::command]
fn leave_hospital(state: tauri::State<'_, AppState>) -> Result<CommandResult, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    let changed = session.status() == GameStatus::Hospitalized;
    let view = session.discharge();
    let autosave_error = if changed {
        try_autosave(&state.save_dir, &session)
    } else {
        None
    };
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 장소 이동.
#[tauri::command]
fn perform_travel(
    state: tauri::State<'_, AppState>,
    target_location_id: String,
) -> Result<CommandResult, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    let view = session
        .travel(&target_location_id)
        .map_err(|error| error.to_string())?;
    let autosave_error = try_autosave(&state.save_dir, &session);
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 잠자기.
#[tauri::command]
fn perform_sleep(state: tauri::State<'_, AppState>, minutes: u32) -> Result<CommandResult, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    let view = session
        .perform_sleep(minutes)
        .map_err(|error| error.to_string())?;
    let autosave_error = try_autosave(&state.save_dir, &session);
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 행동 실행.
#[tauri::command]
fn perform_action(
    state: tauri::State<'_, AppState>,
    action_id: String,
) -> Result<CommandResult, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    let view = session
        .perform_action(&action_id)
        .map_err(|error| error.to_string())?;
    let autosave_error = try_autosave(&state.save_dir, &session);
    Ok(CommandResult {
        view,
        autosave_error,
    })
}

/// 콘텐츠 디렉터리 후보 목록.
fn content_dir_candidates(app: &tauri::AppHandle) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(dir) = std::env::var("NAGARI_CONTENT_DIR") {
        candidates.push(PathBuf::from(dir));
    }
    // 개발 빌드에서는 워크스페이스의 원본 `content/`를 번들 복사본보다 우선 읽는다.
    #[cfg(debug_assertions)]
    {
        candidates.push(PathBuf::from("../content"));
        candidates.push(PathBuf::from("content"));
    }
    if let Ok(dir) = app.path().resource_dir() {
        candidates.push(dir.join("content"));
    }
    #[cfg(not(debug_assertions))]
    {
        candidates.push(PathBuf::from("../content"));
        candidates.push(PathBuf::from("content"));
    }
    candidates
}

/// 실제로 zones.json이 있는 첫 후보에서 콘텐츠를 읽는다.
fn load_content(app: &tauri::AppHandle) -> Result<Content, String> {
    let candidates = content_dir_candidates(app);
    for dir in &candidates {
        if !dir.join("zones.json").is_file() {
            continue;
        }
        return Content::load_dir(dir).map_err(|error| error.to_string());
    }
    let searched: Vec<String> = candidates
        .iter()
        .map(|dir| dir.display().to_string())
        .collect();
    Err(format!(
        "content/ 디렉터리를 찾지 못했다. 확인한 경로: {}",
        searched.join(", ")
    ))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let content = load_content(app.handle())?;
            let default_save_dir = app
                .path()
                .app_data_dir()
                .map_err(|error| error.to_string())?
                .join("saves");
            let override_save_dir = std::env::var("NAGARI_SAVE_DIR").ok();
            let save_dir = resolve_save_dir(override_save_dir.as_deref(), default_save_dir);
            let session = restore_latest_or_new(&content, &save_dir);
            app.manage(AppState {
                content,
                save_dir,
                session: Mutex::new(session),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            list_saves,
            save_to_slot,
            load_save,
            new_game,
            leave_hospital,
            perform_travel,
            perform_action,
            perform_sleep,
            equip_item,
            unequip_item,
            store_item,
            take_item,
            stash_cash,
            withdraw_cash,
            bank_deposit,
            bank_withdraw,
            bank_repay,
            repair_boat
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_content() -> Content {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        Content::load_dir(&dir).expect("content/ 파일을 읽어야 한다")
    }

    fn temp_save_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nagari_shell_test_{name}_{}_{}",
            std::process::id(),
            now_ms()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("임시 저장 폴더 생성");
        dir
    }

    #[test]
    fn launch_picks_newest_valid_save_and_leaves_unreadable_files() {
        let content = test_content();
        let dir = temp_save_dir("newest");

        let mut s_auto = GameSession::new(content.clone(), 1);
        s_auto.travel("neighbor_house").unwrap();
        let auto_json = s_auto.to_save(1_000).to_json().unwrap();
        write_atomic(&dir, SaveSlot::Auto.filename(), &auto_json).unwrap();

        let mut s_slot1 = GameSession::new(content.clone(), 2);
        s_slot1.travel("village_hall").unwrap();
        let slot1_json = s_slot1.to_save(2_000).to_json().unwrap();
        write_atomic(&dir, SaveSlot::Slot1.filename(), &slot1_json).unwrap();

        // 깨진 파일은 saved_at_ms 비교에서 무시되고 디스크에 그대로 남는다.
        write_atomic(&dir, SaveSlot::Slot2.filename(), "{ broken").unwrap();

        let restored = restore_latest_or_new(&content, &dir);
        assert_eq!(restored.view(), s_slot1.view());
        assert_eq!(
            fs::read_to_string(dir.join(SaveSlot::Slot2.filename())).unwrap(),
            "{ broken"
        );

        let entries = inspect_all_slots(&dir);
        assert!(matches!(entries[0].status, SaveSlotStatus::Valid { .. }));
        assert!(matches!(entries[1].status, SaveSlotStatus::Valid { .. }));
        assert!(matches!(
            entries[2].status,
            SaveSlotStatus::Unreadable { .. }
        ));
        assert!(matches!(entries[3].status, SaveSlotStatus::Empty));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn launch_with_no_valid_saves_starts_new_game_and_autosaves() {
        let content = test_content();
        let dir = temp_save_dir("fresh");

        write_atomic(&dir, SaveSlot::Slot1.filename(), "not json").unwrap();
        let session = restore_latest_or_new(&content, &dir);
        assert_eq!(session.view().turn, 0);
        assert!(dir.join(SaveSlot::Auto.filename()).is_file());
        assert_eq!(
            fs::read_to_string(dir.join(SaveSlot::Slot1.filename())).unwrap(),
            "not json"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn launch_sets_aside_unrestorable_autosave_instead_of_overwriting() {
        let content = test_content();
        let dir = temp_save_dir("aside");

        // 형식은 맞지만 현재 콘텐츠에 없는 장소를 가리키는 자동 저장.
        let session = GameSession::new(content.clone(), 3);
        let start = session.view().location.id;
        let valid = session.to_save(1_000).to_json().unwrap();
        let broken = valid.replace(
            &format!("\"location\": \"{start}\""),
            "\"location\": \"removed_place\"",
        );
        assert_ne!(broken, valid);
        write_atomic(&dir, SaveSlot::Auto.filename(), &broken).unwrap();

        let session = restore_latest_or_new(&content, &dir);
        assert_eq!(session.view().turn, 0);

        let backups: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("autosave.unreadable-"))
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read_to_string(dir.join(&backups[0])).unwrap(), broken);
        // 새 게임의 자동 저장은 새 파일로 생긴다.
        assert!(dir.join(SaveSlot::Auto.filename()).is_file());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_atomic_overwrites_cleanly_without_leaving_temp_file() {
        let dir = temp_save_dir("atomic");
        write_atomic(&dir, "slot1.json", "{\"a\":1}").unwrap();
        write_atomic(&dir, "slot1.json", "{\"a\":2}").unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("slot1.json")).unwrap(),
            "{\"a\":2}"
        );
        assert!(!dir.join("slot1.json.tmp").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolve_seed_uses_valid_override_and_falls_back_otherwise() {
        assert_eq!(resolve_seed(Some("42"), 999), 42);
        assert_eq!(resolve_seed(Some(" 12345 "), 999), 12345);
        assert_eq!(resolve_seed(Some("0"), 999), 0);
        assert_eq!(resolve_seed(Some(""), 999), 999);
        assert_eq!(resolve_seed(Some("not-a-number"), 999), 999);
        assert_eq!(resolve_seed(Some("-5"), 999), 999);
        assert_eq!(resolve_seed(None, 999), 999);
    }

    #[test]
    fn resolve_save_dir_uses_non_empty_override_and_falls_back_otherwise() {
        let default = PathBuf::from("default/saves");
        assert_eq!(
            resolve_save_dir(Some("custom/saves"), default.clone()),
            PathBuf::from("custom/saves")
        );
        assert_eq!(
            resolve_save_dir(Some("  trimmed/saves  "), default.clone()),
            PathBuf::from("trimmed/saves")
        );
        assert_eq!(resolve_save_dir(Some(""), default.clone()), default);
        assert_eq!(resolve_save_dir(Some("   "), default.clone()), default);
        assert_eq!(resolve_save_dir(None, default.clone()), default);
    }
}
