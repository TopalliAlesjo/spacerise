// Typed wrappers around Tauri commands. Every call to the Rust side goes through here.
import { Channel, invoke } from "@tauri-apps/api/core";

export interface EngineInfo {
  version: string;
  os: "macos" | "windows" | "linux" | string;
}

export interface DiskInfo {
  label: string;
  name: string;
  mountPoint: string;
  scanRoot: string;
  fileSystem: string;
  total: number;
  available: number;
  used: number;
  removable: boolean;
}

export interface UserFolders {
  home: string | null;
  downloads: string | null;
  desktop: string | null;
}

export type AccessStatus = "granted" | "denied" | "unknown" | "notApplicable";

export type NodeKind = "file" | "dir" | "symlink" | "other";

export interface NodeView {
  id: number;
  name: string;
  kind: NodeKind;
  size: number;
  apparentSize: number;
  files: number;
  mtime: number | null;
  newestMtime: number | null;
  cloudOnly: boolean;
  hardlink: boolean;
  incomplete: boolean;
  mountPoint: boolean;
  hasChildren: boolean;
}

export interface ScanProgress {
  files: number;
  dirs: number;
  bytes: number;
  errors: number;
  elapsedMs: number;
  current: string | null;
}

export interface ScanStats {
  files: number;
  dirs: number;
  errors: number;
  cloudOnly: number;
  durationMs: number;
}

export interface ScanSummary {
  root: NodeView;
  rootPath: string;
  stats: ScanStats;
  permissionDenied: number;
  /** What changed since an earlier scan of the same folder, if there was one. */
  changes: ScanChanges | null;
}

export interface FolderChange {
  path: string;
  before: number;
  after: number;
}

export interface ScanChanges {
  /** Unix seconds of the earlier scan. */
  since: number;
  before: number;
  after: number;
  grew: FolderChange[];
  shrank: FolderChange[];
  /** Folders under this size were not recorded: a size of 0 means "under this". */
  threshold: number;
  unreadableBefore: number;
  unreadableAfter: number;
}

export interface SearchResult extends NodeView {
  parent: number | null;
  path: string;
}

export interface SearchResults {
  results: SearchResult[];
  total: number;
}

export interface Listing {
  node: NodeView & { path: string };
  ancestry: NodeView[];
  children: NodeView[];
  omittedCount: number;
  omittedSize: number;
}

export interface TreemapNode {
  id: number | null;
  name: string;
  size: number;
  kind: NodeKind;
  children?: TreemapNode[];
}

export const engineInfo = () => invoke<EngineInfo>("engine_info");
export const listDisks = () => invoke<DiskInfo[]>("list_disks");
export const userFolders = () => invoke<UserFolders>("user_folders");
export const fullDiskAccess = () => invoke<AccessStatus>("full_disk_access");
export const openFullDiskAccessSettings = () => invoke<void>("open_full_disk_access_settings");
export const revealPath = (path: string) => invoke<void>("reveal_path", { path });
export const openTrash = () => invoke<void>("open_trash");
export const cancelOperation = () => invoke<void>("cancel_operation");
export const currentScan = () => invoke<ScanSummary | null>("current_scan");
export const listChildren = (id: number, limit = 300) =>
  invoke<Listing>("list_children", { id, limit });
export const nodePath = (id: number) => invoke<string>("node_path", { id });
export const searchScan = (query: string, limit = 200) =>
  invoke<SearchResults>("search_scan", { query, limit });
export const findNode = (path: string) => invoke<number | null>("find_node", { path });
export const treemap = (id: number, depth = 2, maxChildren = 120) =>
  invoke<TreemapNode>("treemap", { id, depth, maxChildren });

export function startScan(
  path: string,
  crossFilesystems: boolean,
  onProgress: (p: ScanProgress) => void,
): Promise<ScanSummary> {
  const channel = new Channel<ScanProgress>();
  channel.onmessage = onProgress;
  return invoke<ScanSummary>("start_scan", { path, crossFilesystems, onProgress: channel });
}

/** Turns a rejected invoke into a readable message. */
export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return String(e);
}

// ── Smart Clean ───────────────────────────────────────────────────────────────

export type Category =
  | "system-cache"
  | "dev-artifacts"
  | "package-cache"
  | "docker"
  | "logs"
  | "downloads"
  | "leftovers"
  | "trash";
export type Risk = "safe" | "review" | "caution";

export const CATEGORY_LABELS: Record<Category, string> = {
  "system-cache": "System & app caches",
  "dev-artifacts": "Developer artifacts",
  "package-cache": "Package manager caches",
  docker: "Docker",
  logs: "Logs & crash reports",
  downloads: "Old downloads",
  leftovers: "App leftovers",
  trash: "Trash",
};

export interface Rule {
  id: string;
  name: string;
  description: string;
  category: Category;
  risk: Risk;
  note?: string;
  minAgeDays?: number;
}

export type Action =
  | { type: "delete"; path: string }
  | { type: "provider"; op: string };

export interface CleanItem {
  id: number;
  label: string;
  action: Action;
  size: number;
  files: number;
  newestMtime: number | null;
  risk: Risk;
  permanent: boolean;
  ruleId: string;
  category: Category;
}

export interface ToVerify {
  path: string;
  size: number;
  count: number;
  examples: string[];
}

export interface Finding {
  rule: Rule;
  size: number;
  error: string | null;
  skippedRecent: number;
  /** Items the safety guard refuses, for example work in a git repository. */
  skippedProtected: number;
  /** DLL files, and folders kept because they contain some. Never items, never in `size`. */
  toVerify: ToVerify[];
  items: CleanItem[];
}

export interface AnalysisView {
  findings: Finding[];
  total: number;
  durationMs: number;
  warnings: string[];
}

export interface AnalyzeProgress {
  step: string;
  done: number;
  total: number;
  folders: number;
}

export function analyzeClean(
  categories: string[],
  onProgress: (p: AnalyzeProgress) => void,
): Promise<AnalysisView> {
  const channel = new Channel<AnalyzeProgress>();
  channel.onmessage = onProgress;
  return invoke<AnalysisView>("analyze_clean", { categories, onProgress: channel });
}

// ── Preview, cleaning and history ─────────────────────────────────────────────

export type Mode = "dryRun" | "trash" | "permanent";

export interface PlanEntry extends Omit<CleanItem, "id"> {
  index: number;
  forced: boolean;
}

export interface Refused {
  label: string;
  path: string | null;
  message: string;
  overridable: boolean;
  /** Set when it is refused because it is, or contains, DLL files. */
  verify: { count: number; examples: string[] } | null;
}

export interface PlanView {
  planId: number;
  entries: PlanEntry[];
  refused: Refused[];
  totalBytes: number;
  trashBytes: number;
  permanentBytes: number;
}

export type Outcome =
  | { status: "trashed" }
  | { status: "deleted" }
  | { status: "skipped"; reason: string }
  | { status: "failed"; error: string };

export interface EntryResult {
  label: string;
  path: string | null;
  size: number;
  ruleId: string;
  outcome: Outcome;
  /** Bytes removed permanently before a deletion that ended early. */
  partlyFreed: number;
}

export interface CleanReport {
  mode: Mode;
  startedAt: number;
  durationMs: number;
  freedBytes: number;
  cleaned: number;
  skipped: number;
  failed: number;
  results: EntryResult[];
}

export interface CleanProgress {
  done: number;
  total: number;
  current: string;
}

export interface HistoryRecord extends CleanReport {
  version: number;
  source: string;
}

export const previewClean = (itemIds: number[]) => invoke<PlanView>("preview_clean", { itemIds });
export const previewPaths = (paths: string[]) => invoke<PlanView>("preview_paths", { paths });
export const forcePlan = (planId: number) => invoke<PlanView>("force_plan", { planId });
export const planFiles = (planId: number, index: number, limit = 500) =>
  invoke<{ files: string[]; truncated: boolean }>("plan_files", { planId, index, limit });
export const cleanHistory = () => invoke<HistoryRecord[]>("clean_history");

export function executeClean(
  planId: number,
  mode: Mode,
  confirmPermanent: boolean,
  onProgress: (p: CleanProgress) => void,
): Promise<CleanReport> {
  const channel = new Channel<CleanProgress>();
  channel.onmessage = onProgress;
  return invoke<CleanReport>("execute_clean", { planId, mode, confirmPermanent, onProgress: channel });
}

// ── Finders ───────────────────────────────────────────────────────────────────

export type FileType = "video" | "image" | "audio" | "archive" | "disk-image" | "installer" | "document" | "other";

export const FILE_TYPES: { id: FileType; label: string; color: string }[] = [
  { id: "video", label: "Videos", color: "hsl(348 70% 58%)" },
  { id: "image", label: "Images", color: "hsl(32 85% 55%)" },
  { id: "audio", label: "Audio", color: "hsl(280 55% 60%)" },
  { id: "archive", label: "Archives", color: "hsl(190 65% 45%)" },
  { id: "disk-image", label: "Disk images", color: "hsl(217 75% 58%)" },
  { id: "installer", label: "Installers", color: "hsl(162 55% 42%)" },
  { id: "document", label: "Documents", color: "hsl(95 45% 45%)" },
  { id: "other", label: "Other", color: "hsl(220 10% 62%)" },
];

export interface TypeTotal {
  fileType: FileType;
  size: number;
  files: number;
}

export const fileTypes = (id: number) => invoke<TypeTotal[]>("file_types", { id });

export interface FoundFile {
  path: string;
  size: number;
  mtime: number | null;
  lastUsed: number | null;
  fileType: FileType;
}

export interface FoundFiles {
  roots: string[];
  files: FoundFile[];
}

export interface DuplicateGroup {
  size: number;
  hash: string;
  files: { path: string; mtime: number | null }[];
  wasted: number;
}

export interface DuplicateReport {
  groups: DuplicateGroup[];
  filesConsidered: number;
  filesHashed: number;
  wasted: number;
  durationMs: number;
}

export interface DuplicateProgress {
  phase: "scan" | "partial" | "full";
  done: number;
  total: number;
}

export function largeFiles(
  minSize: number,
  limit: number,
  fileType: FileType | null,
  onProgress: (p: ScanProgress) => void,
) {
  const channel = new Channel<ScanProgress>();
  channel.onmessage = onProgress;
  return invoke<FoundFiles>("large_files", { minSize, limit, fileType, onProgress: channel });
}

export const oldFiles = (months: number, minSize: number) => invoke<FoundFiles>("old_files", { months, minSize });

export function duplicates(root: string, minSize: number, onProgress: (p: DuplicateProgress) => void) {
  const channel = new Channel<DuplicateProgress>();
  channel.onmessage = onProgress;
  return invoke<DuplicateReport>("duplicates", { root, minSize, onProgress: channel });
}

// ── Memory ────────────────────────────────────────────────────────────────────

export interface AppMemory {
  name: string;
  memory: number;
  pids: number[];
  background: boolean;
  canQuit: boolean;
  canStop: boolean;
  note: string | null;
}

export interface MemoryReport {
  status: { total: number; used: number; available: number; swapTotal: number; swapUsed: number };
  apps: AppMemory[];
  otherMemory: number;
  quitSupported: boolean;
}

export const memoryStatus = (limit = 60) => invoke<MemoryReport>("memory_status", { limit });
export const quitApplication = (app: AppMemory) =>
  invoke<void>("quit_application", { request: { name: app.name, pids: app.pids } });

// ── Settings ──────────────────────────────────────────────────────────────────

export interface SettingsView {
  protected: string[];
  forceWithoutAsking: boolean;
  keepScanHistory: boolean;
  settingsFile: string | null;
  logFile: string | null;
}

export const getSettings = () => invoke<SettingsView>("get_settings");
export const protectFolder = (path: string) => invoke<SettingsView>("protect_folder", { path });
export const setForceWithoutAsking = (value: boolean) =>
  invoke<SettingsView>("set_force_without_asking", { value });
export const unprotectFolder = (path: string) => invoke<SettingsView>("unprotect_folder", { path });
export const setKeepScanHistory = (value: boolean) =>
  invoke<SettingsView>("set_keep_scan_history", { value });
export const forgetScanHistory = () => invoke<void>("forget_scan_history");

// ── Startup & background ──────────────────────────────────────────────────────

export type StartupKind = "launch-agent" | "run-entry" | "startup-folder" | "background-app" | "autostart" | "systemd-service";

export const STARTUP_KIND_LABELS: Record<StartupKind, string> = {
  "launch-agent": "Launch agent",
  "run-entry": "Starts at sign-in",
  "startup-folder": "Startup folder",
  "background-app": "Background app",
  autostart: "Autostart",
  "systemd-service": "User service",
};

export interface StartupItem {
  id: string;
  name: string;
  kind: StartupKind;
  command: string;
  enabled: boolean;
  canChange: boolean;
  note: string | null;
  running: boolean;
  memory: number;
  pids: number[];
  /** A program with the same name is running, but it may be another one: never stopped. */
  uncertain: boolean;
  suggestion: { risk: Risk; name: string; reason: string } | null;
}

export const startupItems = () => invoke<StartupItem[]>("startup_items");
export const setStartupEnabled = (id: string, enabled: boolean, stopNow: boolean) =>
  invoke<StartupItem>("set_startup_enabled", { id, enabled, stopNow });
export const stopStartupItem = (id: string) => invoke<void>("stop_startup_item", { id });
export const stopApplication = (app: AppMemory) =>
  invoke<void>("stop_application", { request: { name: app.name, pids: app.pids } });
