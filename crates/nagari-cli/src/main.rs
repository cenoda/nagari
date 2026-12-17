//! NAGARI CLI 플레이테스트 러너.
//!
//! Tauri나 UI 없이 `nagari-core`를 터미널에서 직접 구동한다.

mod command;
mod render;

use std::env;
use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use nagari_core::{Content, DEFAULT_SEED, GameSession, GameView, SaveFile};

use crate::command::{Command, help_text, parse_command};
use crate::render::render_view;

/// CLI 실행 옵션.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CliOptions {
    content_dir: Option<PathBuf>,
    seed: u64,
    load_path: Option<PathBuf>,
    json: bool,
    exec: Vec<String>,
    help: bool,
}

impl Default for CliOptions {
    fn default() -> Self {
        Self {
            content_dir: None,
            seed: DEFAULT_SEED,
            load_path: None,
            json: false,
            exec: Vec::new(),
            help: false,
        }
    }
}

fn cli_usage() -> &'static str {
    "사용법: nagari-cli [옵션]

옵션:
  --content <dir>   콘텐츠 디렉터리 (기본: NAGARI_CONTENT_DIR -> ./content -> ../content)
  --seed <u64>      새 게임 시드 (기본: DEFAULT_SEED)
  --load <path>     시작 시 불러올 세이브 JSON 파일 경로
  --json            텍스트 대신 줄 단위 JSON(GameView 또는 {\"error\": ...}) 출력
  --exec <cmd>      비대화형으로 실행할 명령 (여러 번 지정 가능)
  -h, --help        이 도움말 출력

비대화형 모드:
  --exec를 지정하거나 표준 입력이 파이프로 연결되면 프롬프트 없이 명령을 순서대로 실행한다.
  명령 실행 중 게임 오류가 발생하면 오류를 출력하고 다음 명령을 계속 처리한다."
}

fn parse_args<I, S>(args: I) -> Result<CliOptions, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut options = CliOptions::default();
    let mut iter = args.into_iter().map(Into::into);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--content" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "`--content` 뒤에 경로가 필요하다".to_string())?;
                options.content_dir = Some(PathBuf::from(value));
            }
            "--seed" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "`--seed` 뒤에 정수가 필요하다".to_string())?;
                options.seed = value
                    .parse::<u64>()
                    .map_err(|_| format!("시드는 0 이상의 정수여야 한다: {value}"))?;
            }
            "--load" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "`--load` 뒤에 세이브 파일 경로가 필요하다".to_string())?;
                options.load_path = Some(PathBuf::from(value));
            }
            "--json" => {
                options.json = true;
            }
            "--exec" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "`--exec` 뒤에 실행할 명령이 필요하다".to_string())?;
                options.exec.push(value);
            }
            "-h" | "--help" => {
                options.help = true;
            }
            _ => {
                return Err(format!(
                    "알 수 없는 옵션이다: {arg} (도움말은 `--help`를 확인한다)"
                ));
            }
        }
    }
    Ok(options)
}

fn resolve_content_dir(explicit: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = explicit {
        return dir;
    }
    if let Some(env_dir) = env::var_os("NAGARI_CONTENT_DIR")
        && !env_dir.is_empty()
    {
        return PathBuf::from(env_dir);
    }
    let current = PathBuf::from("content");
    if current.is_dir() {
        return current;
    }
    let parent = PathBuf::from("../content");
    if parent.is_dir() {
        return parent;
    }
    current
}

fn load_session_from_file(content: Content, path: &Path) -> Result<GameSession, String> {
    let raw = fs::read_to_string(path)
        .map_err(|error| format!("세이브 파일을 읽지 못했다 ({}): {error}", path.display()))?;
    let save = SaveFile::from_json(&raw).map_err(|error| error.to_string())?;
    GameSession::from_save(content, save).map_err(|error| error.to_string())
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
        })
}

/// CLI 세션 실행기.
struct Runner {
    content: Content,
    session: GameSession,
    json: bool,
}

impl Runner {
    fn new(content: Content, session: GameSession, json: bool) -> Self {
        Self {
            content,
            session,
            json,
        }
    }

    fn emit_view(&self, out: &mut impl Write, view: &GameView) -> io::Result<()> {
        if self.json {
            let line =
                serde_json::to_string(view).map_err(|error| io::Error::other(error.to_string()))?;
            writeln!(out, "{line}")
        } else {
            write!(out, "{}", render_view(view))
        }
    }

    fn emit_error(&self, out: &mut impl Write, message: &str) -> io::Result<()> {
        if self.json {
            let line = serde_json::json!({ "error": message }).to_string();
            writeln!(out, "{line}")
        } else {
            writeln!(out, "오류: {message}")
        }
    }

    fn emit_saved(&self, out: &mut impl Write, path: &str) -> io::Result<()> {
        if self.json {
            let line = serde_json::json!({ "saved": path }).to_string();
            writeln!(out, "{line}")
        } else {
            writeln!(out, "저장 완료: {path}")
        }
    }

    fn emit_help(&self, out: &mut impl Write) -> io::Result<()> {
        if self.json {
            let line = serde_json::json!({ "help": help_text() }).to_string();
            writeln!(out, "{line}")
        } else {
            writeln!(out, "{}", help_text())
        }
    }

    /// 한 줄을 해석하고 실행한다. 계속 실행하면 `true`, 종료하면 `false`.
    fn execute_line(&mut self, line: &str, out: &mut impl Write) -> io::Result<bool> {
        let parsed = match parse_command(line) {
            Ok(Some(cmd)) => cmd,
            Ok(None) => return Ok(true),
            Err(message) => {
                self.emit_error(out, &message)?;
                return Ok(true);
            }
        };

        match parsed {
            Command::State => {
                let view = self.session.view();
                self.emit_view(out, &view)?;
            }
            Command::Travel(location_id) => match self.session.travel(&location_id) {
                Ok(view) => self.emit_view(out, &view)?,
                Err(error) => self.emit_error(out, &error.to_string())?,
            },
            Command::Action(action_id) => match self.session.perform_action(&action_id) {
                Ok(view) => self.emit_view(out, &view)?,
                Err(error) => self.emit_error(out, &error.to_string())?,
            },
            Command::Sleep(hours) => match hours.checked_mul(60) {
                Some(minutes) => match self.session.perform_sleep(minutes) {
                    Ok(view) => self.emit_view(out, &view)?,
                    Err(error) => self.emit_error(out, &error.to_string())?,
                },
                None => self.emit_error(out, "수면 시간이 너무 크다")?,
            },
            Command::Equip(uid) => match self.session.equip(uid) {
                Ok(view) => self.emit_view(out, &view)?,
                Err(error) => self.emit_error(out, &error.to_string())?,
            },
            Command::Unequip(slot) => match self.session.unequip(&slot) {
                Ok(view) => self.emit_view(out, &view)?,
                Err(error) => self.emit_error(out, &error.to_string())?,
            },
            Command::Store(uid) => match self.session.store_item(uid) {
                Ok(view) => self.emit_view(out, &view)?,
                Err(error) => self.emit_error(out, &error.to_string())?,
            },
            Command::Take(uid) => match self.session.take_item(uid) {
                Ok(view) => self.emit_view(out, &view)?,
                Err(error) => self.emit_error(out, &error.to_string())?,
            },
            Command::Stash(amount) => match self.session.stash_cash(amount) {
                Ok(view) => self.emit_view(out, &view)?,
                Err(error) => self.emit_error(out, &error.to_string())?,
            },
            Command::Withdraw(amount) => match self.session.withdraw_cash(amount) {
                Ok(view) => self.emit_view(out, &view)?,
                Err(error) => self.emit_error(out, &error.to_string())?,
            },
            Command::BankDeposit(amount) => match self.session.bank_deposit(amount) {
                Ok(view) => self.emit_view(out, &view)?,
                Err(error) => self.emit_error(out, &error.to_string())?,
            },
            Command::BankWithdraw(amount) => match self.session.bank_withdraw(amount) {
                Ok(view) => self.emit_view(out, &view)?,
                Err(error) => self.emit_error(out, &error.to_string())?,
            },
            Command::BankRepay(amount) => match self.session.bank_repay(amount) {
                Ok(view) => self.emit_view(out, &view)?,
                Err(error) => self.emit_error(out, &error.to_string())?,
            },
            Command::Repair => match self.session.repair_boat() {
                Ok(view) => self.emit_view(out, &view)?,
                Err(error) => self.emit_error(out, &error.to_string())?,
            },
            Command::LeaveHospital => {
                let view = self.session.discharge();
                self.emit_view(out, &view)?;
            }
            Command::New(seed) => {
                let next_seed = seed.unwrap_or(DEFAULT_SEED);
                self.session = GameSession::new(self.content.clone(), next_seed);
                let view = self.session.view();
                self.emit_view(out, &view)?;
            }
            Command::Save(path) => match self.save_to_file(&path) {
                Ok(()) => self.emit_saved(out, &path)?,
                Err(message) => self.emit_error(out, &message)?,
            },
            Command::Load(path) => {
                match load_session_from_file(self.content.clone(), Path::new(&path)) {
                    Ok(session) => {
                        self.session = session;
                        let view = self.session.view();
                        self.emit_view(out, &view)?;
                    }
                    Err(message) => self.emit_error(out, &message)?,
                }
            }
            Command::Help => {
                self.emit_help(out)?;
            }
            Command::Quit => return Ok(false),
        }

        Ok(true)
    }

    fn save_to_file(&self, path: &str) -> Result<(), String> {
        let save = self.session.to_save(now_unix_ms());
        let json = save.to_json().map_err(|error| error.to_string())?;
        let target = Path::new(path);
        if let Some(parent) = target.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .map_err(|error| format!("저장 폴더를 만들지 못했다: {error}"))?;
        }
        fs::write(target, json)
            .map_err(|error| format!("세이브 파일을 쓰지 못했다 ({path}): {error}"))
    }
}

fn run() -> Result<(), String> {
    let options = parse_args(env::args().skip(1))?;
    if options.help {
        println!("{}", cli_usage());
        return Ok(());
    }

    let content_dir = resolve_content_dir(options.content_dir);
    let content = Content::load_dir(&content_dir).map_err(|error| error.to_string())?;
    let session = match options.load_path {
        Some(path) => load_session_from_file(content.clone(), &path)?,
        None => GameSession::new(content.clone(), options.seed),
    };

    let mut runner = Runner::new(content, session, options.json);
    let stdout = io::stdout();
    let mut out = stdout.lock();

    // 초기 상태 출력
    let initial_view = runner.session.view();
    runner
        .emit_view(&mut out, &initial_view)
        .map_err(|error| error.to_string())?;
    out.flush().map_err(|error| error.to_string())?;

    if !options.exec.is_empty() {
        for cmd in &options.exec {
            let keep_going = runner
                .execute_line(cmd, &mut out)
                .map_err(|error| error.to_string())?;
            out.flush().map_err(|error| error.to_string())?;
            if !keep_going {
                break;
            }
        }
        return Ok(());
    }

    let stdin = io::stdin();
    let interactive = stdin.is_terminal();
    let mut reader = stdin.lock();
    let mut line = String::new();

    loop {
        if interactive {
            write!(out, "> ").map_err(|error| error.to_string())?;
            out.flush().map_err(|error| error.to_string())?;
        }
        line.clear();
        let bytes = reader
            .read_line(&mut line)
            .map_err(|error| error.to_string())?;
        if bytes == 0 {
            break;
        }
        let keep_going = runner
            .execute_line(&line, &mut out)
            .map_err(|error| error.to_string())?;
        out.flush().map_err(|error| error.to_string())?;
        if !keep_going {
            break;
        }
    }

    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("오류: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_real_content() -> Content {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content");
        Content::load_dir(&dir).expect("content/ 파일을 읽어야 한다")
    }

    #[test]
    fn parses_cli_flags() {
        let opts = parse_args([
            "--content",
            "./content",
            "--seed",
            "42",
            "--json",
            "--exec",
            "state",
            "--exec",
            "action rest_at_home",
        ])
        .unwrap();
        assert_eq!(opts.content_dir, Some(PathBuf::from("./content")));
        assert_eq!(opts.seed, 42);
        assert!(opts.json);
        assert_eq!(opts.exec, vec!["state", "action rest_at_home"]);
    }

    #[test]
    fn rejects_invalid_cli_flags() {
        assert!(parse_args(["--unknown"]).is_err());
        assert!(parse_args(["--seed", "abc"]).is_err());
        assert!(parse_args(["--exec"]).is_err());
    }

    #[test]
    fn scripted_multi_turn_session_in_json_and_text_modes() {
        let content = load_real_content();
        let session = GameSession::new(content.clone(), 42);
        let mut runner = Runner::new(content, session, true);
        let mut buf = Vec::new();

        let save_path = env::temp_dir().join(format!(
            "nagari_cli_test_{}_{}.json",
            std::process::id(),
            now_unix_ms()
        ));
        let save_cmd = format!("save {}", save_path.display());
        let load_cmd = format!("load {}", save_path.display());

        let commands = [
            "state",
            "action rest_at_home",
            "action nonexistent_action",
            "travel neighbor_house",
            "travel home",
            "stash 1000",
            "withdraw 500",
            "sleep 1",
            &save_cmd,
            "new 99",
            &load_cmd,
            "quit",
        ];

        let mut quit_seen = false;
        for cmd in commands {
            let keep_going = runner.execute_line(cmd, &mut buf).unwrap();
            if !keep_going {
                quit_seen = true;
                break;
            }
        }
        let _ = fs::remove_file(&save_path);

        assert!(quit_seen);
        let output = String::from_utf8(buf).unwrap();
        let lines: Vec<&str> = output.lines().collect();
        // quit을 제외한 11개 명령마다 JSON 한 줄씩 출력된다.
        assert_eq!(lines.len(), 11);

        let parsed: Vec<serde_json::Value> = lines
            .iter()
            .map(|line| serde_json::from_str(line).expect("유효한 JSON이어야 한다"))
            .collect();

        // 0: state (turn 0)
        assert_eq!(parsed[0]["turn"], 0);
        // 1: action rest_at_home (turn 1)
        assert_eq!(parsed[1]["turn"], 1);
        // 2: action nonexistent_action -> error
        assert!(parsed[2]["error"].is_string());
        // 3: travel neighbor_house (turn 2)
        assert_eq!(parsed[3]["location"]["id"], "neighbor_house");
        // 4: travel home (turn 3)
        assert_eq!(parsed[4]["location"]["id"], "home");
        // 5: stash 1000 -> storage.cashKrw == 1000
        assert_eq!(parsed[5]["storage"]["cashKrw"], 1000);
        // 6: withdraw 500 -> storage.cashKrw == 500
        assert_eq!(parsed[6]["storage"]["cashKrw"], 500);
        // 7: sleep 1 -> turn 6
        assert_eq!(parsed[7]["turn"], 6);
        // 8: save -> {"saved": ...}
        assert!(parsed[8]["saved"].is_string());
        // 9: new 99 -> turn 0, seed 99
        assert_eq!(parsed[9]["turn"], 0);
        assert_eq!(parsed[9]["seed"], 99);
        // 10: load -> turn 6, seed 42 복원
        assert_eq!(parsed[10]["turn"], 6);
        assert_eq!(parsed[10]["seed"], 42);

        // 텍스트 렌더링 스모크 확인
        let rendered = render_view(&runner.session.view());
        assert!(rendered.contains("턴 6"));
        assert!(rendered.contains("보관함"));
        assert!(rendered.contains("수면:"));
    }
}
