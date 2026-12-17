// `nagari-core`의 GameView DTO와 1:1로 대응하는 타입. UI는 이 값을 표시만 한다.

export type WeatherKind = "clear" | "cloudy" | "rain" | "snow" | "windy";
export type SeaState = "calm" | "breezy" | "choppy" | "rough" | "storm";
export type PlayerGender = "male" | "female";
export type LogKind = "system" | "travel" | "action" | "weather" | "danger";
export type ChangeTone = "positive" | "negative" | "neutral";
export type GameStatus = "alive" | "hospitalized" | "deceased";
export type VitalKind = "health" | "hunger" | "temperature" | "stress" | "pain" | "fatigue";
export type VitalLevel = "fine" | "caution" | "danger";
export type ItemSlot =
  | "hat"
  | "coat"
  | "top"
  | "bottom"
  | "underwear"
  | "socks"
  | "shoes"
  | "tool"
  | "bag";

export interface WeatherView {
  kind: WeatherKind;
  label: string;
  temperatureC: number;
}

export interface SeaView {
  kind: SeaState;
  label: string;
}

export interface BoatView {
  label: string;
}

export interface RepairView {
  costKrw: number;
  repairDays: number;
  handoverMinutes: number;
  opensHour: number;
  closesHour: number;
  open: boolean;
  closedReason: string | null;
  canRepair: boolean;
  blockedReason: string | null;
}

export interface HarborBoardView {
  seaLabel: string;
  nearDeparture: string;
  openDeparture: string;
  todayForecast: string;
  tomorrowForecast: string;
}

export interface FerryView {
  cancelled: boolean;
  text: string;
}

export interface ZoneView {
  id: string;
  name: string;
}

export interface MapPosition {
  x: number;
  y: number;
}

export interface ZoneMapView {
  id: string;
  name: string;
  description: string;
  map: MapPosition;
  playable: boolean;
  current: boolean;
}

export interface LocationView {
  id: string;
  name: string;
  description: string;
  map: MapPosition;
}

export interface VitalView {
  kind: VitalKind;
  label: string;
  value: number;
  condition: string;
  level: VitalLevel;
}

export interface PlayerView {
  gender: PlayerGender;
  moneyKrw: number;
  vitals: VitalView[];
  muscle: number;
  skills: Record<string, number>;
  traits: string[];
}

export interface ExitView {
  locationId: string;
  name: string;
  zoneName: string;
  map: MapPosition;
  baseMinutes: number;
  estimatedMinutes: number;
  outdoor: boolean;
  lockedReason: string | null;
  fuelCostKrw: number | null;
}

export interface ActionView {
  id: string;
  name: string;
  description: string;
  costKrw: number;
  canAfford: boolean;
  open: boolean;
  closedReason: string | null;
  blockedReason: string | null;
  ingredientsText: string | null;
  baseMinutes: number;
  estimatedMinutes: number;
  successChance: number;
}

export interface SleepOptionView {
  minutes: number;
  label: string;
}

export interface SlotView {
  slot: ItemSlot;
  slotLabel: string;
  itemId: string | null;
  name: string;
  uid: number | null;
  warmth: number;
  durability: number | null;
  maxDurability: number | null;
  canUnequip: boolean;
}

export interface ItemView {
  uid: number;
  count: number;
  itemId: string;
  name: string;
  slot: ItemSlot | null;
  warmth: number;
  durability: number | null;
  maxDurability: number | null;
  canEquip: boolean;
  canStore: boolean;
}

export interface StoredItemView {
  uid: number;
  count: number;
  itemId: string;
  name: string;
  durability: number | null;
  maxDurability: number | null;
  canTake: boolean;
}

export interface StorageView {
  name: string;
  capacity: number;
  count: number;
  cashKrw: number;
  items: StoredItemView[];
}

export interface BranchView {
  open: boolean;
  closedReason: string | null;
  canDeposit: boolean;
  canWithdraw: boolean;
  canRepay: boolean;
  repayNote: string | null;
}

export interface FinanceView {
  accountKrw: number;
  debtKrw: number;
  unpaidKrw: number;
  stageLabel: string;
  level: VitalLevel;
  nextPaymentText: string | null;
  deadlineText: string | null;
  boatText: string;
  creditText: string | null;
  branch: BranchView | null;
}

export interface ChangeView {
  label: string;
  value: string;
  tone: ChangeTone;
}

export interface LogView {
  turn: number;
  timeText: string;
  text: string;
  kind: LogKind;
}

export interface GameView {
  seed: number;
  dateText: string;
  timeText: string;
  seasonLabel: string;
  daylightLabel: string;
  sunriseText: string;
  sunsetText: string;
  sleepOptions: SleepOptionView[];
  turn: number;
  status: GameStatus;
  statusLabel: string;
  weather: WeatherView;
  sea: SeaView;
  boat: BoatView;
  repair: RepairView | null;
  harborBoard: HarborBoardView | null;
  ferry: FerryView | null;
  zone: ZoneView;
  zones: ZoneMapView[];
  location: LocationView;
  player: PlayerView;
  exits: ExitView[];
  actions: ActionView[];
  carryCount: number;
  carryLimit: number;
  equipped: SlotView[];
  carried: ItemView[];
  storage: StorageView | null;
  finance: FinanceView;
  latestEvents: LogView[];
  latestChanges: ChangeView[];
  log: LogView[];
}

export type SaveSlotId = "auto" | "slot1" | "slot2" | "slot3";

export interface SaveSummary {
  date_text: string;
  time_text: string;
  location_name: string;
  status: GameStatus;
  turn: number;
}

export type SaveSlotEntry =
  | { slot: SaveSlotId; state: "empty" }
  | {
      slot: SaveSlotId;
      state: "valid";
      saved_at_ms: number;
      summary: SaveSummary;
    }
  | { slot: SaveSlotId; state: "unreadable"; reason: string };

export interface CommandResult {
  view: GameView;
  autosave_error: string | null;
}
