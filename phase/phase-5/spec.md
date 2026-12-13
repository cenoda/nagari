# Phase 5 Specification — Save and Load

## Objective

Keep progress across launches. The game autosaves after every command that changes state, the player can also keep up to three manual saves, and launching the game continues the most recent save.

Phases 1–4 stay as they are. This phase adds no new gameplay, content, zone, NPC, shop, or art.

Decisions confirmed by the decision-maker (2026-12-13):

- Phase 5 is save/load.
- One autosave plus manual slots. Manual slots make save-scumming possible; that is accepted.
- Death does not delete anything. The autosave keeps the dead state. A manual save from before death can still be loaded.
- No title screen. On launch, continue the most recently written save. With no save, start a new game as today.
- New game is started from the save screen, not from a separate title screen.

Planning defaults (change only with the decision-maker):

- Three manual slots (`slot1`–`slot3`).
- Loading a save or starting a new game replaces the current autosave, after a confirmation.

## Scope

### In Scope

1. **Save data in core (`crates/nagari-core`)**
   - New module `save.rs`. Core owns the format, serialization, validation, and restore. Core does not touch the save directory or read the wall clock.
   - File shape (JSON, serde):

     ```json
     {
       "format": "nagari-save",
       "version": 1,
       "saved_at_ms": 0,
       "summary": { "date_text": "", "time_text": "", "location_name": "", "status": "alive", "turn": 0 },
       "state": { }
     }
     ```

   - `saved_at_ms` is passed in by the shell. `summary` is written by core from the session so the save list can show slots without restoring them.
   - `state` holds every non-content field of `GameSession`: player (vitals, money, muscle, skills, traits, inventory including its uid counter), clock, turn, seed, weather, `minutes_until_weather_change`, RNG state (see 2), status, location, log, `latest_events`, `latest_changes`, every tick counter, `underwear_uid`, and `walking_outdoors`. Content (`world`, `actions`, `items`) is not saved; it comes from `content/` at load time.
   - API sketch (names may change, responsibilities may not): `GameSession::to_save(saved_at_ms) -> SaveFile`, `GameSession::from_save(content, SaveFile) -> Result<GameSession, SaveError>`, `SaveFile::to_json` / `SaveFile::from_json`.
   - Restore rejects, without changing anything: wrong `format`, a `version` other than 1, broken JSON, a location id not in content, an item id not in content, an `underwear_uid` that is not a worn underwear instance. No migration between versions in this phase.
   - Round trip: `from_save(to_save(s)).view()` equals `s.view()`.

2. **RNG continuity**
   - `StdRng` state cannot be serialized as is. Keep `StdRng` and the current sequences. Wrap it so `CoreRng` counts the 32-bit words it consumes (`next_u32` = 1, `next_u64` = 2, `fill_bytes` = rounded up to words). Save `{ seed, words }`. Restore reseeds and discards `words` words.
   - Saving must not change future rolls. A session that saves and continues, and a session loaded from that save, produce identical results for the same commands.
   - Do not add a crate. If the wrapper needs a `rand_core` trait, use the one `rand` re-exports. If counting turns out to be impossible without a new crate, stop and ask; do not switch to reseed-on-save without approval.
   - Note: `rand` does not promise the same `StdRng` stream across its versions. A `rand` upgrade may change what happens after loading an old save. It must not crash.

3. **Shell (`src-tauri`)**
   - Save directory: `app_data_dir()/saves/`. Files: `autosave.json`, `slot1.json`, `slot2.json`, `slot3.json`. Write to a temporary file in the same directory, then rename, so a crash never leaves a half-written save.
   - The shell reads the clock for `saved_at_ms`, as it already does for the seed.
   - Autosave after every command that succeeds and changes state: `new_game`, `perform_travel`, `perform_action`, `equip_item`, `unequip_item`, `leave_hospital`, `load_save`. A rejected command does not save. `get_state`, `list_saves`, and opening/closing UI do not save.
   - Autosave failure does not undo the command. Mutating commands return `{ view: GameView, autosave_error: string | null }` so the UI can show the failure.
   - New commands:
     - `list_saves` → the four entries (`auto`, `slot1`–`slot3`), each empty, valid with its `summary` and `saved_at_ms`, or unreadable with a short reason.
     - `save_to_slot(slot)` → manual save to `slot1`–`slot3`. Allowed in every status, including dead and hospitalized. Overwrites without asking in core; the UI confirms.
     - `load_save(slot)` → restore from `auto` or `slot1`–`slot3`, then autosave. On failure the current session and every file stay as they are.
     - `new_game` keeps its seed argument and now autosaves.
   - Launch: read all four files, pick the valid one with the largest `saved_at_ms`, and restore it. If none is valid, start a new game (and autosave it). Unreadable files are left on disk untouched. An `autosave.json` that cannot be restored is renamed to `autosave.unreadable-<ms>.json` first, so the next autosave does not overwrite it.

4. **Save screen (frontend)**
   - A `저장` button opens a save screen, built the same way as the Full Map overlay: close button, Escape, outside click; number-key choices are ignored while it is open. Opening it spends no game time.
   - It lists 자동 저장 and 슬롯 1–3 with in-game date and time, location, status (alive/hospitalized/dead), turn, and the real save time (formatted by the frontend from `saved_at_ms`). Empty and unreadable slots say so.
   - Per manual slot: `여기에 저장` (confirm if the slot is not empty) and `불러오기`. For the autosave: `불러오기`. Loading confirms that current progress (the autosave) will be replaced.
   - `새 게임` moves into this screen and confirms that the autosave will be replaced. Manual slots are kept.
   - When `autosave_error` is set, show a short notice that autosave failed. Keep playing.
   - The frontend computes nothing about saves beyond formatting the timestamp. Which save is newest is decided by the shell.

### Out of Scope

Save version migration, save import/export, renaming or deleting slots from the UI, more than three manual slots, cloud sync, settings persistence, compression or encryption, a title screen, and any gameplay change.

## Tests (core)

- Round trip: after a mix of travel, actions, equip, and hospitalization, `view()` is identical after save → JSON → load.
- RNG continuity: from the same save, a continuing session and a loaded session give identical views over the same 50+ commands. Include actions that roll catch tables and weather changes.
- Saving mid-game does not change later results compared with a session that never saved.
- Rejections: wrong format, wrong version, broken JSON, unknown location, unknown item id, bad `underwear_uid`.
- Dead and hospitalized sessions round-trip.

## Checks

`pnpm build`, `cargo fmt --all`, `cargo clippy --workspace` (no warnings), `cargo test --workspace`.

Manual check by the decision-maker in `pnpm tauri dev`:

1. First launch with no saves: a new game starts and `autosave.json` appears.
2. Travel once and do one action, close the app, relaunch: same time, place, money, and log.
3. Save to slot 1, act a few more turns, load slot 1: state matches the slot. Close and relaunch: the loaded state continues (autosave is now the newest).
4. Repeat the same actions after loading the same save twice: the outcomes match (no reroll by reloading).
5. `새 게임` from the save screen: a new game starts and slot 1 is still there.
6. Opening and closing the save screen does not move the clock.
