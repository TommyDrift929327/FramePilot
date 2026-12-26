export type GpuVendor = 'nvidia' | 'amd' | 'intel' | 'other';

export interface GpuInfo {
  name: string;
  vendor: GpuVendor;
  driver_version: string;
  vram_mb: number | null;
  is_rtx: boolean;
  is_rdna3_or_4: boolean;
  is_arc: boolean;
  note: string | null;
}

export type GameSource = 'Steam' | 'Epic' | 'Xbox' | 'Manual';

export interface AppliedSettings {
  upscaling: string;
  frame_generation: string;
  engine: string;
  proxy_dll: string;
  applied_at: string;
}

export interface GameInfo {
  id: string;
  name: string;
  path: string;
  source: GameSource;
  executable: string | null;
  detected_files: string[];
  api: string | null;
  proxy_dll: string | null;
  applied: AppliedSettings | null;
  issues: string[];
  is_unreal_engine: boolean;
}

export interface OptionStatus {
  available: boolean;
  reason: string;
  missing: string[];
  fix: string | null;
  engine: string | null;
}

export interface EngineComponent {
  name: string;
  path: string;
  files: string[];
}

export interface EngineInventory {
  engines: EngineComponent[];
  dlls: Record<string, string[]>;
  errors: string[];
}

export interface CompatibilityReport {
  game_id: string;
  gpu: GpuInfo;
  upscaling: Record<string, OptionStatus>;
  frame_generation: Record<string, OptionStatus>;
  engine_files: EngineInventory;
  warnings: string[];
  blocker: string | null;
}

export interface Settings {
  version: number;
  github_repo: string;
  autostart: boolean;
}

export interface DataPaths {
  root: string;
  engines: string;
  dll: string;
  config: string;
  backups: string;
  settings_json: string;
  games_json: string;
  update_cache_json: string;
}

export interface FileChange {
  relative_path: string;
  action: 'added' | 'replaced';
  sha256: string;
  original_sha256: string | null;
  backup_path: string | null;
  absolute_path?: string | null;
}

export interface ApplyManifest {
  game_id: string;
  game_path: string;
  engine: string;
  upscaling: string;
  frame_generation: string;
  applied_at: string;
  files: FileChange[];
}

export interface ApplyResult {
  game: GameInfo;
  manifest: ApplyManifest;
}

export interface RestoreResult {
  game_id: string;
  restored_files: string[];
  had_backup: boolean;
}

export interface ReleaseInfo {
  version: string;
  tag: string;
  name: string;
  body: string;
  url: string;
  published_at: string | null;
}

export interface UpdateState {
  status: 'up_to_date' | 'available' | 'checking' | 'error' | 'disabled';
  current_version: string;
  release: ReleaseInfo | null;
  message: string | null;
  checked_at: string | null;
}

export interface StatusMessage {
  level: 'info' | 'warning' | 'error';
  message: string;
}

export interface UpdateProgress {
  stage: 'download' | 'verify';
  chunk: number;
  total: number | null;
}

export const UPSCALING_OPTIONS = ['DLSS', 'FSR', 'XeSS', 'Disabled'] as const;
export const FRAME_GEN_OPTIONS = ['Off', 'x2', 'x3', 'x4', 'x5', 'x6'] as const;
