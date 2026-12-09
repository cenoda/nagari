//! NAGARI game core.
//!
//! All game logic and world state live in this crate.
//! It must stay independent of Tauri and any UI layer.

pub mod action;
pub mod content;
pub mod player;
pub mod rng;
pub mod session;
pub mod time;
pub mod weather;
pub mod world;

pub use action::{ActionDef, ActionOutcome, ChanceModifier};
pub use content::{Content, ContentError};
pub use player::{Player, VitalKind, VitalLevel, Vitals};
pub use session::{
    ActionView, ChangeTone, ChangeView, DEFAULT_SEED, ExitView, GameSession, GameStatus, GameView,
    SessionError, VitalView,
};
pub use time::{GameDateTime, Season};
pub use weather::{Weather, WeatherKind};
pub use world::{MapPosition, World};
