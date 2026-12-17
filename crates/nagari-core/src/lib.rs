//! NAGARI game core.
//!
//! All game logic and world state live in this crate.
//! It must stay independent of Tauri and any UI layer.

pub mod action;
pub mod balance;
pub mod climate;
pub mod content;
pub mod finance;
pub mod item;
pub mod player;
pub mod rng;
pub mod save;
pub mod sea;
pub mod session;
pub mod solar;
pub mod time;
pub mod weather;
pub mod world;

pub use action::{ActionDef, ActionOutcome, CatchRow, ChanceModifier, Ingredient, ItemCount};
pub use balance::{Balance, ComfortBalance, ConditionBalance, DietBalance, GrowthBalance};
pub use climate::{ClimateNormals, MonthClimate};
pub use content::{Content, ContentError};
pub use finance::{FinanceDef, FinanceState, LoanStage};
pub use item::{ITEM_SLOTS, Inventory, ItemDef, ItemInstance, ItemSlot, Items, StarterItem};
pub use player::{Player, PlayerGender, VitalKind, VitalLevel, Vitals};
pub use rng::RngState;
pub use save::{SAVE_FORMAT, SAVE_VERSION, SaveError, SaveFile, SaveState, SaveSummary};
pub use sea::{BoatState, BoatStatus, ForecastSummary, SeaDef, SeaState, SeaWeatherState};
pub use session::{
    ActionView, BoatView, BranchView, ChangeTone, ChangeView, DEFAULT_SEED, ExitView, FerryView,
    FinanceView, GameSession, GameStatus, GameView, HarborBoardView, ItemView, RepairView, SeaView,
    SessionError, SleepOptionView, SlotView, StorageView, StoredItemView, VitalView,
};
pub use solar::{SolarTerm, SolarTerms};
pub use time::{Date, GameDateTime, Season};
pub use weather::{Weather, WeatherKind};
pub use world::{MapPosition, StorageDef, World};
