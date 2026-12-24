import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type {
  AppliedSettings,
  ApplyManifest,
  ApplyResult,
  CompatibilityReport,
  DataPaths,
  EngineInventory,
  GameInfo,
  GpuInfo,
  ReleaseInfo,
  RestoreResult,
  Settings,
  StatusMessage,
  UpdateProgress,
  UpdateState,
} from './types';

/** Exact Rust command names registered in `src-tauri/src/lib.rs`. */
export const COMMANDS = {
  getGames: 'get_games',
  refreshGames: 'refresh_games',
  addGameFolder: 'add_game_folder',
  removeGameFolder: 'remove_game_folder',
  pickGameFolder: 'pick_game_folder',
  getGpu: 'get_gpu',
  getCompatibility: 'get_compatibility',
  getEngineInventory: 'get_engine_inventory',
  getSettings: 'get_settings',
  updateSettings: 'update_settings',
  getDataPaths: 'get_data_paths',
  getOpencodePrompt: 'get_opencode_prompt',
  getAppliedSettings: 'get_applied_settings',
  applyGameSettings: 'apply_game_settings',
  restoreGameFiles: 'restore_game_files',
  getUpdateStatus: 'get_update_status',
  checkUpdatesNow: 'check_updates_now',
  getLatestRelease: 'get_latest_release',
  openUpdateWindow: 'open_update_window',
  installLatestUpdate: 'install_latest_update',
} as const;

export type CommandName = (typeof COMMANDS)[keyof typeof COMMANDS];

/** Arguments passed to `invoke` (Tauri camelCases Rust snake_case parameter names). */
export interface CommandArgs {
  get_games: Record<string, never>;
  refresh_games: Record<string, never>;
  add_game_folder: { path: string };
  remove_game_folder: { gameId: string };
  pick_game_folder: Record<string, never>;
  get_gpu: Record<string, never>;
  get_compatibility: { gameId: string };
  get_engine_inventory: Record<string, never>;
  get_settings: Record<string, never>;
  update_settings: { settings: Settings };
  get_data_paths: Record<string, never>;
  get_opencode_prompt: Record<string, never>;
  get_applied_settings: { gameId: string };
  apply_game_settings: { gameId: string; upscaling: string; frameGeneration: string };
  restore_game_files: { gameId: string };
  get_update_status: Record<string, never>;
  check_updates_now: { force: boolean };
  get_latest_release: Record<string, never>;
  open_update_window: Record<string, never>;
  install_latest_update: Record<string, never>;
}

/** Return types of `invoke` for each Rust command. */
export interface CommandResults {
  get_games: GameInfo[];
  refresh_games: GameInfo[];
  add_game_folder: GameInfo;
  remove_game_folder: null;
  pick_game_folder: string | null;
  get_gpu: GpuInfo;
  get_compatibility: CompatibilityReport;
  get_engine_inventory: EngineInventory;
  get_settings: Settings;
  update_settings: Settings;
  get_data_paths: DataPaths;
  get_opencode_prompt: string;
  get_applied_settings: AppliedSettings | null;
  apply_game_settings: ApplyResult;
  restore_game_files: RestoreResult;
  get_update_status: UpdateState;
  check_updates_now: UpdateState;
  get_latest_release: ReleaseInfo | null;
  open_update_window: null;
  install_latest_update: string;
}

export function call<K extends CommandName>(
  command: K,
  args: CommandArgs[K] = {} as CommandArgs[K],
): Promise<CommandResults[K]> {
  return invoke<CommandResults[K]>(command, args);
}

/** Exact event names emitted by the Rust backend. */
export const EVENTS = {
  status: 'framepilot://status',
  gamesUpdated: 'framepilot://games-updated',
  applied: 'framepilot://applied',
  restored: 'framepilot://restored',
  updateStatus: 'framepilot://update-status',
  updateAvailable: 'framepilot://update-available',
  updateProgress: 'framepilot://update-progress',
} as const;

export type EventName = (typeof EVENTS)[keyof typeof EVENTS];

/** Payload types for each emitted Tauri event. */
export interface EventPayloads {
  'framepilot://status': StatusMessage;
  'framepilot://games-updated': GameInfo[];
  'framepilot://applied': { game_id: string; manifest: ApplyManifest };
  'framepilot://restored': { game_id: string; restored_files: string[] };
  'framepilot://update-status': UpdateState;
  'framepilot://update-available': ReleaseInfo;
  'framepilot://update-progress': UpdateProgress;
}

export function onEvent<K extends EventName>(
  event: K,
  fn: (payload: EventPayloads[K]) => void,
): Promise<UnlistenFn> {
  return listen<EventPayloads[K]>(event, (e) => fn(e.payload));
}

export const api = {
  getGames: () => call('get_games'),
  refreshGames: () => call('refresh_games'),
  addGameFolder: (path: string) => call('add_game_folder', { path }),
  removeGameFolder: (gameId: string) => call('remove_game_folder', { gameId }),
  pickGameFolder: () => call('pick_game_folder'),
  getGpu: () => call('get_gpu'),
  getCompatibility: (gameId: string) => call('get_compatibility', { gameId }),
  getEngineInventory: () => call('get_engine_inventory'),
  getSettings: () => call('get_settings'),
  updateSettings: (settings: Settings) => call('update_settings', { settings }),
  getDataPaths: () => call('get_data_paths'),
  getOpencodePrompt: () => call('get_opencode_prompt'),
  getAppliedSettings: (gameId: string) => call('get_applied_settings', { gameId }),
  applyGameSettings: (gameId: string, upscaling: string, frameGeneration: string) =>
    call('apply_game_settings', { gameId, upscaling, frameGeneration }),
  restoreGameFiles: (gameId: string) => call('restore_game_files', { gameId }),
  getUpdateStatus: () => call('get_update_status'),
  checkUpdatesNow: (force = false) => call('check_updates_now', { force }),
  getLatestRelease: () => call('get_latest_release'),
  openUpdateWindow: () => call('open_update_window'),
  installLatestUpdate: () => call('install_latest_update'),
};

export function onStatus(fn: (payload: StatusMessage) => void): Promise<UnlistenFn> {
  return onEvent(EVENTS.status, fn);
}
export function onGamesUpdated(fn: (payload: GameInfo[]) => void): Promise<UnlistenFn> {
  return onEvent(EVENTS.gamesUpdated, fn);
}
export function onApplied(
  fn: (payload: EventPayloads['framepilot://applied']) => void,
): Promise<UnlistenFn> {
  return onEvent(EVENTS.applied, fn);
}
export function onRestored(
  fn: (payload: EventPayloads['framepilot://restored']) => void,
): Promise<UnlistenFn> {
  return onEvent(EVENTS.restored, fn);
}
export function onUpdateStatus(fn: (payload: UpdateState) => void): Promise<UnlistenFn> {
  return onEvent(EVENTS.updateStatus, fn);
}
export function onUpdateAvailable(fn: (payload: ReleaseInfo) => void): Promise<UnlistenFn> {
  return onEvent(EVENTS.updateAvailable, fn);
}
export function onUpdateProgress(fn: (payload: UpdateProgress) => void): Promise<UnlistenFn> {
  return onEvent(EVENTS.updateProgress, fn);
}
