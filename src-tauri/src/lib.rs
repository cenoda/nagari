//! NAGARI 데스크톱 셸.
//!
//! 게임 규칙은 모두 `nagari-core`에 있고, 이 계층은 세션을 보관하고
//! IPC로 상태를 전달하는 역할만 한다.

use std::path::PathBuf;
use std::sync::Mutex;

use nagari_core::content::Content;
use nagari_core::{DEFAULT_SEED, GameSession, GameView};
use tauri::Manager;

/// Tauri가 관리하는 셸 상태.
struct AppState {
    /// 시작 시 한 번 읽어 둔 콘텐츠. 새 게임에서 재사용한다.
    content: Content,
    /// 현재 게임 세션.
    session: Mutex<GameSession>,
}

/// 현재 상태 스냅숏.
#[tauri::command]
fn get_state(state: tauri::State<'_, AppState>) -> Result<GameView, String> {
    let session = state.session.lock().map_err(|error| error.to_string())?;
    Ok(session.view())
}

/// 새 게임을 시작한다.
#[tauri::command]
fn new_game(state: tauri::State<'_, AppState>, seed: Option<u64>) -> Result<GameView, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    *session = GameSession::new(state.content.clone(), seed.unwrap_or(DEFAULT_SEED));
    Ok(session.view())
}

/// 보건소 퇴원.
#[tauri::command]
fn leave_hospital(state: tauri::State<'_, AppState>) -> Result<GameView, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    Ok(session.discharge())
}

/// 장소 이동.
#[tauri::command]
fn perform_travel(
    state: tauri::State<'_, AppState>,
    target_location_id: String,
) -> Result<GameView, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    session
        .travel(&target_location_id)
        .map_err(|error| error.to_string())
}

/// 행동 실행.
#[tauri::command]
fn perform_action(
    state: tauri::State<'_, AppState>,
    action_id: String,
) -> Result<GameView, String> {
    let mut session = state.session.lock().map_err(|error| error.to_string())?;
    session
        .perform_action(&action_id)
        .map_err(|error| error.to_string())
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
            let session = GameSession::new(content.clone(), DEFAULT_SEED);
            app.manage(AppState {
                content,
                session: Mutex::new(session),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            new_game,
            leave_hospital,
            perform_travel,
            perform_action
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
