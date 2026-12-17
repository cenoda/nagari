//! CLI 명령 해석.

/// 사용자가 입력할 수 있는 플레이테스트 명령.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    State,
    Travel(String),
    Action(String),
    Sleep(u32),
    Equip(u64),
    Unequip(String),
    Store(u64),
    Take(u64),
    Stash(i64),
    Withdraw(i64),
    BankDeposit(i64),
    BankWithdraw(i64),
    BankRepay(i64),
    Repair,
    LeaveHospital,
    New(Option<u64>),
    Save(String),
    Load(String),
    Help,
    Quit,
}

/// 한 줄 입력을 명령으로 해석한다. 빈 줄이나 `#` 주석은 `Ok(None)`을 돌려준다.
pub fn parse_command(line: &str) -> Result<Option<Command>, String> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return Ok(None);
    }

    let (head, rest) = split_first_token(trimmed);
    let cmd = head.to_ascii_lowercase();

    match cmd.as_str() {
        "state" | "s" => {
            ensure_no_args(&cmd, rest)?;
            Ok(Some(Command::State))
        }
        "travel" | "go" => {
            let location = single_token(&cmd, rest, "<location_id>")?;
            Ok(Some(Command::Travel(location.to_string())))
        }
        "action" | "do" => {
            let action = single_token(&cmd, rest, "<action_id>")?;
            Ok(Some(Command::Action(action.to_string())))
        }
        "sleep" => {
            let token = single_token(&cmd, rest, "<hours>")?;
            let hours = token
                .parse::<u32>()
                .map_err(|_| format!("수면 시간은 양의 정수여야 한다: {token}"))?;
            Ok(Some(Command::Sleep(hours)))
        }
        "equip" => {
            let token = single_token(&cmd, rest, "<uid>")?;
            let uid = parse_u64(token, "물건 번호(uid)")?;
            Ok(Some(Command::Equip(uid)))
        }
        "unequip" => {
            let slot = single_token(&cmd, rest, "<slot>")?;
            Ok(Some(Command::Unequip(slot.to_ascii_lowercase())))
        }
        "store" => {
            let token = single_token(&cmd, rest, "<uid>")?;
            let uid = parse_u64(token, "물건 번호(uid)")?;
            Ok(Some(Command::Store(uid)))
        }
        "take" => {
            let token = single_token(&cmd, rest, "<uid>")?;
            let uid = parse_u64(token, "물건 번호(uid)")?;
            Ok(Some(Command::Take(uid)))
        }
        "stash" => {
            let token = single_token(&cmd, rest, "<amount>")?;
            let amount = parse_i64(token, "금액")?;
            Ok(Some(Command::Stash(amount)))
        }
        "withdraw" => {
            let token = single_token(&cmd, rest, "<amount>")?;
            let amount = parse_i64(token, "금액")?;
            Ok(Some(Command::Withdraw(amount)))
        }
        "bank-deposit" => {
            let token = single_token(&cmd, rest, "<amount>")?;
            let amount = parse_i64(token, "금액")?;
            Ok(Some(Command::BankDeposit(amount)))
        }
        "bank-withdraw" => {
            let token = single_token(&cmd, rest, "<amount>")?;
            let amount = parse_i64(token, "금액")?;
            Ok(Some(Command::BankWithdraw(amount)))
        }
        "repay" => {
            let token = single_token(&cmd, rest, "<amount>")?;
            let amount = parse_i64(token, "금액")?;
            Ok(Some(Command::BankRepay(amount)))
        }
        "repair" => {
            ensure_no_args(&cmd, rest)?;
            Ok(Some(Command::Repair))
        }
        "leave_hospital" | "discharge" => {
            ensure_no_args(&cmd, rest)?;
            Ok(Some(Command::LeaveHospital))
        }
        "new" => {
            if rest.is_empty() {
                return Ok(Some(Command::New(None)));
            }
            let token = single_token(&cmd, rest, "[seed]")?;
            let seed = parse_u64(token, "시드")?;
            Ok(Some(Command::New(Some(seed))))
        }
        "save" => {
            let path = parse_path_arg(&cmd, rest)?;
            Ok(Some(Command::Save(path)))
        }
        "load" => {
            let path = parse_path_arg(&cmd, rest)?;
            Ok(Some(Command::Load(path)))
        }
        "help" | "?" => {
            ensure_no_args(&cmd, rest)?;
            Ok(Some(Command::Help))
        }
        "quit" | "exit" | "q" => {
            ensure_no_args(&cmd, rest)?;
            Ok(Some(Command::Quit))
        }
        _ => Err(format!(
            "알 수 없는 명령이다: {head} (명령 목록은 `help`를 입력한다)"
        )),
    }
}

/// 대화형·배치 공통 명령어 도움말.
pub const fn help_text() -> &'static str {
    "사용 가능한 명령:
  state | s               현재 상태 출력
  travel | go <id>        인접 장소로 이동
  action | do <id>        현재 장소에서 행동 실행
  sleep <hours>           지정한 시간(1~12시간) 동안 잠자기
  equip <uid>             소지품 착용
  unequip <slot>          착용 해제 (hat, coat, top, bottom, underwear, socks, shoes, tool, bag)
  store <uid>             소지품을 보관함에 넣기
  take <uid>              보관함에서 물건 꺼내기
  stash <amount>          현금을 보관함에 넣기
  withdraw <amount>       보관함에서 현금 찾기
  bank-deposit <amount>   수협 창구에서 통장에 넣기
  bank-withdraw <amount>  수협 창구에서 통장의 돈 찾기
  repay <amount>          수협 창구에서 빚 갚기
  repair                  선박 수리소에서 배 수리 맡기기
  leave_hospital          보건소에서 퇴원 (별칭: discharge)
  new [seed]              새 게임 시작 (시드 생략 시 기본 시드)
  save <path>             현재 상태를 세이브 JSON으로 저장
  load <path>             세이브 JSON 파일 불러오기
  help | ?                이 도움말 출력
  quit | exit | q         종료"
}

fn split_first_token(input: &str) -> (&str, &str) {
    match input.find(char::is_whitespace) {
        Some(idx) => (&input[..idx], input[idx..].trim()),
        None => (input, ""),
    }
}

fn ensure_no_args(cmd: &str, rest: &str) -> Result<(), String> {
    if rest.is_empty() {
        Ok(())
    } else {
        Err(format!("`{cmd}` 명령은 인자를 받지 않는다: {rest}"))
    }
}

fn single_token<'a>(cmd: &str, rest: &'a str, usage: &str) -> Result<&'a str, String> {
    let mut parts = rest.split_whitespace();
    let Some(first) = parts.next() else {
        return Err(format!("사용법: {cmd} {usage}"));
    };
    if parts.next().is_some() {
        return Err(format!("인자가 너무 많다. 사용법: {cmd} {usage}"));
    }
    Ok(first)
}

fn parse_path_arg(cmd: &str, rest: &str) -> Result<String, String> {
    let trimmed = rest.trim();
    if trimmed.is_empty() {
        return Err(format!("사용법: {cmd} <path>"));
    }
    let unquoted = strip_matching_quotes(trimmed);
    if unquoted.is_empty() {
        return Err(format!("사용법: {cmd} <path>"));
    }
    Ok(unquoted.to_string())
}

fn strip_matching_quotes(value: &str) -> &str {
    if value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')))
    {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

fn parse_u64(token: &str, label: &str) -> Result<u64, String> {
    token
        .parse::<u64>()
        .map_err(|_| format!("{label}은(는) 0 이상의 정수여야 한다: {token}"))
}

fn parse_i64(token: &str, label: &str) -> Result<i64, String> {
    token
        .parse::<i64>()
        .map_err(|_| format!("{label}은(는) 정수여야 한다: {token}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_empty_and_comment_lines() {
        assert_eq!(parse_command("").unwrap(), None);
        assert_eq!(parse_command("   \t  ").unwrap(), None);
        assert_eq!(parse_command("# 주석").unwrap(), None);
    }

    #[test]
    fn parses_case_insensitive_commands_and_aliases() {
        assert_eq!(parse_command("STATE").unwrap(), Some(Command::State));
        assert_eq!(parse_command("s").unwrap(), Some(Command::State));
        assert_eq!(
            parse_command("Go neighbor_house").unwrap(),
            Some(Command::Travel("neighbor_house".to_string()))
        );
        assert_eq!(
            parse_command("DO rest_at_home").unwrap(),
            Some(Command::Action("rest_at_home".to_string()))
        );
        assert_eq!(parse_command("SLEEP 8").unwrap(), Some(Command::Sleep(8)));
        assert_eq!(parse_command("equip 12").unwrap(), Some(Command::Equip(12)));
        assert_eq!(
            parse_command("unequip COAT").unwrap(),
            Some(Command::Unequip("coat".to_string()))
        );
        assert_eq!(parse_command("store 3").unwrap(), Some(Command::Store(3)));
        assert_eq!(parse_command("take 4").unwrap(), Some(Command::Take(4)));
        assert_eq!(
            parse_command("stash 5000").unwrap(),
            Some(Command::Stash(5000))
        );
        assert_eq!(
            parse_command("withdraw 2000").unwrap(),
            Some(Command::Withdraw(2000))
        );
        assert_eq!(
            parse_command("bank-deposit 2000").unwrap(),
            Some(Command::BankDeposit(2000))
        );
        assert_eq!(
            parse_command("bank-withdraw 1000").unwrap(),
            Some(Command::BankWithdraw(1000))
        );
        assert_eq!(
            parse_command("repay 500").unwrap(),
            Some(Command::BankRepay(500))
        );
        assert_eq!(parse_command("repair").unwrap(), Some(Command::Repair));
        assert_eq!(
            parse_command("leave_hospital").unwrap(),
            Some(Command::LeaveHospital)
        );
        assert_eq!(
            parse_command("discharge").unwrap(),
            Some(Command::LeaveHospital)
        );
        assert_eq!(parse_command("new").unwrap(), Some(Command::New(None)));
        assert_eq!(
            parse_command("new 42").unwrap(),
            Some(Command::New(Some(42)))
        );
        assert_eq!(parse_command("?").unwrap(), Some(Command::Help));
        assert_eq!(parse_command("q").unwrap(), Some(Command::Quit));
    }

    #[test]
    fn parses_paths_with_spaces_and_quotes() {
        assert_eq!(
            parse_command("save \"tmp/my save.json\"").unwrap(),
            Some(Command::Save("tmp/my save.json".to_string()))
        );
        assert_eq!(
            parse_command("load tmp/slot 1.json").unwrap(),
            Some(Command::Load("tmp/slot 1.json".to_string()))
        );
    }

    #[test]
    fn rejects_invalid_arguments_and_unknown_commands() {
        assert!(parse_command("travel").is_err());
        assert!(parse_command("travel a b").is_err());
        assert!(parse_command("sleep -1").is_err());
        assert!(parse_command("equip nope").is_err());
        assert!(parse_command("state extra").is_err());
        assert!(parse_command("fly moon").is_err());
    }
}
