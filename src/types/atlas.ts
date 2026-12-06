import type {
  OverlayOverviewArea,
  OverlayOverviewTeleport,
  OverlayRoutePayload,
  OverlayRouteQuickItem,
  OverlayTeleportHint,
} from './routes';
import type { ShinySightingEvent } from './shiny';

export * from './routes';
export * from './shiny';

export type WikiFeature =
  | 'None'
  | 'ChipoPuzzle'
  | 'ExplorationChallenge'
  | 'Umi'
  | 'Astraxiom'
  | 'StarNode'
  | 'SimpleNode'
  | 'TeleportPortal'
  | 'Reading'
  | 'FixedChest';

export type EncounterKind =
  | 'ChipoPuzzle'
  | 'ExplorationChallenge'
  | 'Umi'
  | 'Astraxiom'
  | 'FixedChest'
  | 'Reading';

export interface TileGridDef {
  zoom: number;
  left: number;
  right: number;
  top: number;
  bottom: number;
}

export interface MapDefinition {
  id: string;
  name: string;
  width: number;
  height: number;
  minZoom: number;
  maxZoom: number;
  tileUrl: string | null;
  overviewImage: string | null;
  tileGrid: TileGridDef | null;
}

export interface MapCatalogFile {
  packageVersion: string;
  maps: MapDefinition[];
}

export interface ExplorationArea {
  id: number;
  name: string;
  outline: [number, number][];
}

export interface MapPoint {
  id: string;
  name: string;
  markerType: string;
  keys: string[];
  x: number;
  y: number;
  feature: WikiFeature;
  icon: WikiFeature;
  regionCounted: boolean;
  areaId: number;
  teleportLandingId: string | null;
  chipoIds: string[];
  conditionalChipos: string[];
  storyCondition: string | null;
  sceneImage: string | null;
  landmark: string | null;
}

export interface MapDataset {
  map: MapDefinition;
  areas: ExplorationArea[];
  points: MapPoint[];
}

export interface PortraitRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface ChipoHabitat {
  map: string;
  anchor: string;
}

export interface ChipoSpecies {
  id: string;
  name: string;
  number: string;
  rewardGoal: number;
  regions: string[];
  spawnRegions: string[];
  habitats: ChipoHabitat[];
  portrait: PortraitRect | null;
}

export interface ChipoCatalogFile {
  packageVersion: string;
  spriteSheet: string;
  cellSize: number;
  columns: number;
  items: ChipoSpecies[];
}

export interface ChipoAreaRosterFile {
  areas: { id: number; species: string[] }[];
}

export type StarbondStatus = 'unknown' | 'undiscovered' | 'remaining' | 'completed' | 'no_reward';

export type ProgressSource =
  | 'none'
  | 'static_config'
  | 'catalog_scan'
  | 'manual_override'
  | 'live_reward'
  | 'historical_archive';

export interface ProgressBreakdownItem {
  source: ProgressSource;
  label: string;
  description: string;
}

export interface EffectiveChipoProgress {
  speciesId: string;
  status: StarbondStatus;
  remaining: number | null;
  caught: number | null;
  goal: number;
  source: ProgressSource;
  isFavorite: boolean;
  accountVerified: boolean;
  needsStarbonds: boolean;
  breakdown: ProgressBreakdownItem[];
}

export type PointCompletionKind = 'uncompleted' | 'manual' | 'automatic' | 'wiki_import';

export interface PointProgressRecord {
  mapId: string;
  pointKey: string;
  status: PointCompletionKind;
  ignoreAutoComplete: boolean;
  isAerial: boolean;
  customLabel: string | null;
  customX: number | null;
  customY: number | null;
  customAngle: number | null;
  customScale: number | null;
  customTemplateB64: string | null;
  updatedAt: number;
}

export interface AccountProfile {
  accountHash: string;
  alias: string | null;
  starLevel: number | null;
  homeLevel: number | null;
  mainStoryTitle: string | null;
  mainStoryObjective: string | null;
  hasStoryImage: boolean;
  updatedAt: number;
}

export interface ScanRunSummary {
  runId: string;
  accountHash: string | null;
  isSupplement: boolean;
  isComplete: boolean;
  confirmedCount: number;
  totalCount: number;
  elapsedMs: number;
  createdAt: number;
}

export type RecognitionState = 'ready' | 'missing' | 'unavailable';
export type DesktopMode = 'standalone' | 'overlay' | 'snap_dock';
export type NavSection = 'explore' | 'chipo' | 'routes' | 'favorites' | 'scanner';
export type ResolutionTier = 'compact720' | 'standard1080' | 'high_res';

export interface TrackingTelemetry {
  connected: boolean;
  gameStatus: string;
  trackingActive: boolean;
  isFresh: boolean;
  isLoadingScreen: boolean;
  mapId: string | null;
  x: number | null;
  y: number | null;
  heading: number | null;
  miniScale: number | null;
  matchScore: number | null;
  statusText: string;
  activeAnchorName: string | null;
  activeAccountHash: string | null;
  accountVerified: boolean;
  clientWidth?: number | null;
  clientHeight?: number | null;
  resolutionTier?: ResolutionTier | null;
}

export interface DockLayoutState {
  docked: boolean;
  leftWidth: number;
  topHeight: number;
  gameWidth: number;
  gameHeight: number;
}

export interface ElevationStatus {
  appElevated: boolean;
  gameRunning: boolean;
  gameElevated: boolean | null;
  needsElevation: boolean;
}

export interface BackupExportSummary {
  filePath: string;
  accountsCount: number;
  pointsCount: number;
  chiposCount: number;
  scanRunsCount: number;
}

export interface BackupRestoreSummary {
  accountsCount: number;
  pointsCount: number;
  chiposCount: number;
  scanRunsCount: number;
  restoredAccountHash: string;
}

export type ResetProgressScope = 'points_only' | 'chipo_only' | 'all';

export interface ResetProgressSummary {
  scope: ResetProgressScope;
  clearedPoints: number;
  clearedChipos: number;
  clearedScanRuns: number;
}

export interface HotkeyBindings {
  guideHotkey: string;
  toggleHotkey: string;
  stopHotkey: string;
}

export interface BootstrapPayload {
  maps: MapCatalogFile;
  chipoCatalog: ChipoCatalogFile;
  areaRoster: ChipoAreaRosterFile;
  account: AccountProfile;
  accounts: AccountProfile[];
  ocrState: RecognitionState;
  desktopMode: DesktopMode;
  dockLayout?: DockLayoutState;
  elevation?: ElevationStatus;
  scanRuns: ScanRunSummary[];
  telemetry: TrackingTelemetry;
  guideHotkey: string;
  toggleHotkey?: string;
  stopHotkey?: string;
  theme: 'dark' | 'light';
  assetsRoot?: string;
}

export interface MapDataBundle {
  dataset: MapDataset;
  progress: PointProgressRecord[];
  customImages: Record<string, string>;
}

export interface UndoPointEntry {
  id: number;
  accountHash: string;
  mapId: string;
  pointKey: string;
  previousStatus: PointCompletionKind;
  label: string;
  isAutomatic: boolean;
}

export interface AutoCompletionEvent {
  mapId: string;
  pointKey: string;
  label: string;
  reason: string;
}

export interface LiveRewardEvent {
  accountHash: string;
  accountVerified: boolean;
  speciesId: string;
  speciesName: string;
  remaining: number;
}

export interface AutomationProgressEvent {
  task: string;
  running: boolean;
  stage: string;
  confirmed: number;
  total: number;
  elapsedMs: number;
  error: string | null;
  runId: string | null;
}

export interface OverlayMapMarker {
  id: string;
  x: number;
  y: number;
  color: string;
  kind: string;
  isTarget: boolean;
  isConditional?: boolean;
  isAerial?: boolean;
}

export interface OverlayChipoQuickItem {
  id: string;
  name: string;
  number: string;
  portrait: PortraitRect | null;
  remaining: number | null;
  goal: number;
  hasSpawnsInCurrentMap: boolean;
  isFavorite: boolean;
}

export type OverlayAction =
  | { type: 'switch_explore' }
  | { type: 'switch_route' }
  | { type: 'toggle_encounter_kind'; kind: EncounterKind }
  | { type: 'toggle_only_aerial' }
  | { type: 'select_chipo'; speciesId: string }
  | { type: 'select_route'; routeId: string }
  | { type: 'step_route_segment'; delta: number }
  | { type: 'relocate' }
  | { type: 'start_catalog_scan' }
  | { type: 'start_read_account' }
  | { type: 'stop_automation' }
  | { type: 'toggle_main_window' }
  | { type: 'switch_desktop_mode'; mode: DesktopMode }
  | { type: 'toggle_shiny_radar' }
  | { type: 'toggle_shiny_sound' };

export interface OverlayHudPayload {
  mapId: string;
  mapName: string;
  mapWidth: number;
  mapHeight: number;
  overviewImage: string | null;
  tileGrid: TileGridDef | null;
  tileBaseUrl: string | null;
  areaName: string | null;
  trackingFresh: boolean;
  statusText: string;
  playerX: number | null;
  playerY: number | null;
  playerHeading: number | null;
  targetX: number | null;
  targetY: number | null;
  targetName: string | null;
  targetCategory: string | null;
  targetDistance: number | null;
  targetLandmark: string | null;
  targetSceneImage: string | null;
  hotkeyLabel: string;
  toggleHotkeyLabel?: string;
  toastMessage: string | null;
  markers: OverlayMapMarker[];
  remainingCount: number;
  interactive: boolean;
  zoom: number;
  mode: 'explore' | 'chipo' | 'route';
  enabledKinds: EncounterKind[];
  onlyAerial: boolean;
  chipoSpeciesId: string | null;
  chipoName: string | null;
  chipoPortrait: PortraitRect | null;
  chipoPortraitSheet: string | null;
  chipoStarbondLabel: string | null;
  chipoQuickList: OverlayChipoQuickItem[];
  automationRunning: boolean;
  automationStage: string | null;
  activeRoute?: OverlayRoutePayload | null;
  teleportHint?: OverlayTeleportHint | null;
  routeQuickList?: OverlayRouteQuickItem[];
  overviewAreas?: OverlayOverviewArea[];
  overviewTeleports?: OverlayOverviewTeleport[];
  activeShiny?: ShinySightingEvent | null;
  shinyRadarEnabled?: boolean;
  shinySoundEnabled?: boolean;
}

export interface CalibrationLandmark {
  from: { x: number; y: number };
  to: { x: number; y: number };
}

export const ENCOUNTER_META: Record<
  EncounterKind,
  { label: string; shortLabel: string; iconFile: string | null; color: string }
> = {
  ChipoPuzzle: { label: '奇波解谜', shortLabel: '解谜', iconFile: 'icons/kibo-puzzle.png', color: '#38bdf8' },
  ExplorationChallenge: { label: '探索挑战', shortLabel: '挑战', iconFile: 'icons/challenge.png', color: '#f59e0b' },
  Umi: { label: '乌咪', shortLabel: '乌咪', iconFile: 'icons/wumi.png', color: '#ec4899' },
  Astraxiom: { label: '星律', shortLabel: '星律', iconFile: 'icons/astraxiom.png', color: '#2dd4bf' },
  FixedChest: { label: '固定宝箱', shortLabel: '宝箱', iconFile: null, color: '#eab308' },
  Reading: { label: '阅读物', shortLabel: '书籍', iconFile: null, color: '#a78bfa' },
};

export function pointInArea(area: ExplorationArea, x: number, y: number): boolean {
  const pts = area.outline;
  if (pts.length < 3) return false;
  let inside = false;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
    const [ax, ay] = pts[i];
    const [bx, by] = pts[j];
    if (ay > y !== by > y && x < ax + ((bx - ax) * (y - ay)) / (by - ay)) {
      inside = !inside;
    }
  }
  return inside;
}

export function pointEncounterKind(p: MapPoint): EncounterKind | null {
  if (p.icon === 'FixedChest' || p.icon === 'Reading') return p.icon;
  if (
    p.feature === 'ChipoPuzzle' ||
    p.feature === 'ExplorationChallenge' ||
    p.feature === 'Umi' ||
    p.feature === 'Astraxiom'
  ) {
    return p.feature;
  }
  return null;
}

let assetBaseUrl = '/assets-3217420';

export function setAssetBaseUrl(baseUrl: string): void {
  assetBaseUrl = baseUrl.replace(/\/+$/, '');
}

export function assetUrl(relativePath: string): string {
  const clean = relativePath.replace(/^\/+/, '');
  return `${assetBaseUrl}/${clean}`;
}
