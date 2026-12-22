// Mock backend for UI development in a plain browser: `npm run dev:mock`.
// It answers the same commands as the Rust side with fake, deterministic data, so the
// interface can be built and reviewed without touching real files or OS permissions.
import { mockIPC } from "@tauri-apps/api/mocks";
import type { NodeView, ToVerify, TreemapNode } from "../lib/api";

interface FakeNode {
  id: number;
  name: string;
  kind: "file" | "dir";
  size: number;
  parent: number | null;
  children: number[];
  mtime: number;
}

const nodes: FakeNode[] = [];
let seed = 42;
function random() {
  seed = (seed * 1_103_515_245 + 12_345) % 2_147_483_648;
  return seed / 2_147_483_648;
}

function add(name: string, kind: "file" | "dir", parent: number | null, size = 0): number {
  const id = nodes.length;
  nodes.push({ id, name, kind, size, parent, children: [], mtime: 1_760_000_000 - Math.floor(random() * 60_000_000) });
  if (parent !== null) nodes[parent].children.push(id);
  return id;
}

function folder(parent: number, name: string, files: number, scale: number, depth = 0) {
  const id = add(name, "dir", parent);
  for (let i = 0; i < files; i++) {
    add(`${name.replace(/\W/g, "")}-${i}.${["bin", "mp4", "zip", "log", "dat"][i % 5]}`, "file", id, Math.floor(random() * scale));
  }
  if (depth < 2) {
    for (let i = 0; i < 3; i++) folder(id, `${name}-sub${i}`, 6, scale / 3, depth + 1);
  }
  return id;
}

const root = add("/Users/demo", "dir", null);
folder(root, "Projects", 8, 900_000_000);
folder(root, "Movies", 5, 4_000_000_000);
folder(root, "Library", 10, 600_000_000);
folder(root, "Downloads", 12, 300_000_000);
folder(root, "Music", 6, 200_000_000);
add("big-backup.dmg", "file", root, 7_300_000_000);
add("notes.txt", "file", root, 4_200);
// DLL files "to verify": alone, in upper case, and inside a folder.
add("RenderEngine.DLL", "file", root, 620_000_000);
const oldGame = add("OldGame", "dir", root);
add("game-data.zip", "file", oldGame, 900_000_000);
const oldGameBin = add("bin", "dir", oldGame);
add("physics.dll", "file", oldGameBin, 48_000_000);
add("Audio.DLL", "file", oldGameBin, 22_000_000);
add("driver.sys", "file", oldGameBin, 3_000_000);

const VERIFY = /[^\\/]\.(dll|ocx|sys|drv|cpl)$/i;

/** DLL files at or under a node, like the backend guard finds them. */
function verifyFiles(id: number): string[] {
  const n = nodes[id];
  if (n.kind === "file") return VERIFY.test(n.name) ? [path(id)] : [];
  return n.children.flatMap(verifyFiles);
}

function total(id: number): number {
  const n = nodes[id];
  if (n.kind === "file") return n.size;
  n.size = n.children.reduce((sum, c) => sum + total(c), 0);
  return n.size;
}
total(root);

function files(id: number): number {
  const n = nodes[id];
  return n.kind === "file" ? 1 : n.children.reduce((s, c) => s + files(c), 0);
}

function view(id: number): NodeView {
  const n = nodes[id];
  return {
    id,
    name: n.name,
    kind: n.kind,
    size: n.size,
    apparentSize: n.size,
    files: files(id),
    mtime: n.mtime,
    newestMtime: n.mtime,
    cloudOnly: n.name.includes("Music-sub1"),
    hardlink: false,
    incomplete: n.name === "Library",
    mountPoint: false,
    hasChildren: n.children.length > 0,
  };
}

const bySize = (ids: number[]) => [...ids].sort((a, b) => nodes[b].size - nodes[a].size);

function treemap(id: number, depth: number): TreemapNode {
  const n = nodes[id];
  return {
    id,
    name: n.name,
    size: n.size,
    kind: n.kind,
    children: depth > 0 ? bySize(n.children).map((c) => treemap(c, depth - 1)) : [],
  };
}

function path(id: number): string {
  const parts: string[] = [];
  let current: number | null = id;
  while (current !== null && current !== root) {
    parts.unshift(nodes[current].name);
    current = nodes[current].parent;
  }
  return [nodes[root].name, ...parts].join("/");
}

/** Mirrors ScanTree::remove_path: unlink the node and subtract its size upwards. */
function removeByPath(target: string) {
  const node = nodes.find((n) => n.parent !== null && path(n.id) === target);
  if (!node || node.parent === null) return;
  const parent = nodes[node.parent];
  parent.children = parent.children.filter((c) => c !== node.id);
  let current: number | null = node.parent;
  while (current !== null) {
    nodes[current].size -= node.size;
    current = nodes[current].parent;
  }
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

let scanned = false;
let protectedFolders = ["/Users/demo/Pictures/Archive"];
let forceWithoutAsking = false;
let keepScanHistory = true;
let scans = 0;
const startup = [
  { id: "background:Microsoft.XboxGamingOverlay_8wekyb3d8bbwe", name: "Xbox Game Bar", kind: "background-app", command: "Microsoft.XboxGamingOverlay_8wekyb3d8bbwe", enabled: true, canChange: true, note: null as string | null, running: true, memory: 182e6, pids: [4012], uncertain: false, suggestion: { risk: "safe", name: "Xbox Game Bar", reason: "Game overlay for recording and chat. Not needed unless you record or stream games." } as { risk: string; name: string; reason: string } | null },
  { id: "background:Microsoft.WindowsCalculator_8wekyb3d8bbwe", name: "Calculator", kind: "background-app", command: "Microsoft.WindowsCalculator_8wekyb3d8bbwe", enabled: true, canChange: true, note: null, running: true, memory: 41e6, pids: [5120], uncertain: false, suggestion: { risk: "safe", name: "Calculator", reason: "Works the same when you open it; it does not need to run in the background." } },
  { id: "run-user:Spotify", name: "Spotify", kind: "run-entry", command: "C:\\Users\\demo\\AppData\\Roaming\\Spotify\\Spotify.exe --autostart", enabled: true, canChange: true, note: null, running: true, memory: 310e6, pids: [6001, 6002], uncertain: false, suggestion: { risk: "safe", name: "Spotify", reason: "Opens Spotify at sign-in. It starts normally when you open it." } },
  { id: "run-user:OneDrive", name: "OneDrive", kind: "run-entry", command: "C:\\Program Files\\Microsoft OneDrive\\OneDrive.exe /background", enabled: true, canChange: true, note: null, running: true, memory: 96e6, pids: [7001], uncertain: false, suggestion: { risk: "review", name: "OneDrive", reason: "Keeps your files in sync. Turn off only if you do not use OneDrive." } },
  { id: "run-machine:SecurityHealth", name: "SecurityHealth", kind: "run-entry", command: "C:\\Windows\\system32\\SecurityHealthSystray.exe", enabled: true, canChange: false, note: "Part of the system", running: true, memory: 12e6, pids: [900], uncertain: false, suggestion: null },
  { id: "run-user:Logitech", name: "Logi Options+", kind: "run-entry", command: "C:\\Program Files\\LogiOptionsPlus\\logioptionsplus_agent.exe", enabled: true, canChange: true, note: null, running: false, memory: 0, pids: [] as number[], uncertain: false, suggestion: null },
  { id: "startup-folder:Discord.lnk", name: "Discord", kind: "startup-folder", command: "C:\\Users\\demo\\AppData\\Roaming\\Microsoft\\Windows\\Start Menu\\Programs\\Startup\\Discord.lnk", enabled: true, canChange: true, note: null, running: false, memory: 0, pids: [], uncertain: true, suggestion: { risk: "safe", name: "Discord", reason: "Opens Discord at sign-in. It starts normally when you open it." } },
];
function settingsView() {
  return {
    protected: [...protectedFolders],
    forceWithoutAsking,
    keepScanHistory,
    settingsFile: "/Users/demo/Library/Application Support/dev.spacerise.Spacerise/settings.json",
    logFile: "/Users/demo/Library/Application Support/dev.spacerise.Spacerise/clean-log.jsonl",
  };
}
/** From the second scan on, pretend an earlier scan of 5 days ago exists. */
function changes() {
  if (scans < 2 || !keepScanHistory) return null;
  const now = nodes[root].size;
  return {
    since: Math.floor(Date.now() / 1000) - 5 * 86_400,
    before: now - 9.1e9,
    after: now,
    grew: [
      { path: "/Users/demo/Movies/Movies-sub0", before: 1.2e9, after: 6.9e9 },
      { path: "/Users/demo/Library/Library-sub2/Library-sub2-sub1", before: 0.3e9, after: 2.6e9 },
      { path: "/Users/demo/Downloads", before: 2.1e9, after: 3.4e9 },
    ],
    shrank: [{ path: "/Users/demo/Projects/Projects-sub1", before: 1.9e9, after: 0.4e9 }],
    threshold: 6.6e6,
    unreadableBefore: 140,
    unreadableAfter: 3,
  };
}

function summary() {
  return { root: view(root), rootPath: nodes[root].name, stats: { files: files(root), dirs: 120, errors: 3, cloudOnly: 6, durationMs: 1200 }, permissionDenied: 3, changes: changes() };
}

type Args = Record<string, unknown>;
type Handler = (args: Args) => unknown;

export const handlers: Record<string, Handler> = {
  engine_info: () => ({ version: "0.1.0-mock", os: "macos" }),
  list_disks: () => [
    { label: "Macintosh HD", name: "Macintosh HD", mountPoint: "/", scanRoot: "/System/Volumes/Data", fileSystem: "apfs", total: 494e9, available: 120e9, used: 374e9, removable: false },
    { label: "Backup", name: "Backup", mountPoint: "/Volumes/Backup", scanRoot: "/Volumes/Backup", fileSystem: "apfs", total: 1e12, available: 80e9, used: 920e9, removable: true },
  ],
  user_folders: () => ({ home: "/Users/demo", downloads: "/Users/demo/Downloads", desktop: "/Users/demo/Desktop" }),
  full_disk_access: () => "denied",
  open_full_disk_access_settings: () => null,
  reveal_path: (args) => {
    // One path fails, to see how the interface reports it.
    if (String(args.path).includes("holiday-copy")) throw "no longer exists";
    return null;
  },
  open_trash: () => null,
  cancel_operation: () => null,
  current_scan: () => (scanned ? summary() : null),
  start_scan: async (args) => {
    const channel = args.onProgress as { onmessage?: (p: unknown) => void } | undefined;
    for (let step = 1; step <= 8; step++) {
      await sleep(400);
      const current = ["/Users/demo/Projects/web/node_modules/react", "/Users/demo/Movies/Holiday 2024", "/Users/demo/Library/Caches/com.spotify.client/Data"][step % 3];
      channel?.onmessage?.({ files: step * 4_000, dirs: step * 300, bytes: step * 2.4e9, errors: 0, elapsedMs: step * 150, current });
    }
    scanned = true;
    scans += 1;
    return summary();
  },
  list_children: (args) => {
    const id = args.id as number;
    const limit = (args.limit as number) ?? 300;
    const ids = bySize(nodes[id].children);
    const ancestry: NodeView[] = [];
    let current: number | null = id;
    while (current !== null) {
      ancestry.unshift(view(current));
      current = nodes[current].parent;
    }
    return {
      node: { ...view(id), path: path(id) },
      ancestry,
      children: ids.slice(0, limit).map(view),
      omittedCount: Math.max(0, ids.length - limit),
      omittedSize: ids.slice(limit).reduce((s, c) => s + nodes[c].size, 0),
    };
  },
  node_path: (args) => path(args.id as number),
  search_scan: (args) => {
    const query = String(args.query).trim().toLowerCase();
    const limit = args.limit as number;
    const wildcard = /[*?]/.test(query);
    const pattern = new RegExp(`^${query.replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*").replace(/\?/g, ".")}$`, "i");
    const hits = nodes
      .filter((n) => n.id !== root && (wildcard ? pattern.test(n.name) : n.name.toLowerCase().includes(query)))
      .filter((n) => { let c: number | null = n.id; while (c !== null && c !== root) { const p: number | null = nodes[c].parent; if (p === null || !nodes[p].children.includes(c)) return false; c = p; } return true; })
      .sort((a, b) => b.size - a.size);
    return { results: hits.slice(0, limit).map((n) => ({ ...view(n.id), parent: n.parent, path: path(n.id) })), total: hits.length };
  },
  find_node: (args) => nodes.find((n) => path(n.id) === args.path)?.id ?? null,
  treemap: (args) => treemap(args.id as number, args.depth as number),
  preview_clean: async (args) => {
    await sleep(200);
    const ids = args.itemIds as number[];
    const items = mockAnalysis().findings.flatMap((f) => f.items).filter((i) => ids.includes(i.id));
    return mockPlan(items, [
      { label: "/Users/demo/Projects/app/build", path: "/Users/demo/Projects/app/build", message: "git: not ignored by .gitignore in /Users/demo/Projects/app", overridable: true, verify: null },
      { label: "/Users/demo/.ssh", path: "/Users/demo/.ssh", message: "protected: credentials or personal data (/Users/demo/.ssh)", overridable: false, verify: null },
      { label: "/Users/demo/Projects/plugin/build", path: "/Users/demo/Projects/plugin/build", message: "contains files to verify", overridable: false, verify: { count: 14, examples: ["/Users/demo/Projects/plugin/build/host.dll", "/Users/demo/Projects/plugin/build/x64/CODEC.DLL", "/Users/demo/Projects/plugin/build/x64/panel.cpl"] } },
    ]);
  },
  preview_paths: async (args) => {
    await sleep(200);
    const paths = args.paths as string[];
    const allowed: string[] = [];
    const refused: unknown[] = [];
    for (const p of paths) {
      const node = nodes.find((n) => path(n.id) === p);
      const found = node ? verifyFiles(node.id) : VERIFY.test(p) ? [p] : [];
      if (found.length === 0) allowed.push(p);
      else refused.push({ label: p, path: p, message: "contains files to verify", overridable: false, verify: { count: found.length, examples: found.slice(0, 3) } });
    }
    return mockPlan(allowed.map((p, i) => ({ ...item(p, 1.5e9 / (i + 1), "review", "user", "system-cache") })), refused);
  },
  plan_files: (args) => ({ files: Array.from({ length: 8 }, (_, i) => `/Users/demo/Projects/old-site/node_modules/pkg-${args.index}/file-${i}.js`), truncated: true }),
  execute_clean: async (args) => {
    const channel = args.onProgress as { onmessage?: (p: unknown) => void } | undefined;
    const plan = lastPlan;
    for (let i = 0; i <= plan.entries.length; i++) {
      await sleep(150);
      channel?.onmessage?.({ done: i, total: plan.entries.length, current: plan.entries[i]?.label ?? "" });
    }
    const mode = args.mode as string;
    const results = plan.entries.map((e) => ({
      label: e.label, path: e.label, size: e.size, ruleId: e.ruleId, partlyFreed: 0,
      outcome: mode === "dryRun" ? { status: "skipped", reason: "dry run" } : e.permanent && !args.confirmPermanent ? { status: "skipped", reason: "permanent action not confirmed" } : { status: mode === "permanent" || e.permanent ? "deleted" : "trashed" },
    }));
    const cleaned = results.filter((r) => r.outcome.status === "trashed" || r.outcome.status === "deleted");
    const report = { mode, startedAt: Math.floor(Date.now() / 1000), durationMs: 900, freedBytes: cleaned.reduce((s, r) => s + r.size, 0), cleaned: cleaned.length, skipped: results.length - cleaned.length, failed: 0, results };
    if (mode !== "dryRun") {
      history.unshift({ ...report, version: 1, source: "app" });
      cleaned.forEach((r) => removeByPath(r.path));
    }
    return report;
  },
  clean_history: () => history,
  memory_status: () => ({
    status: { total: 16e9, used: 12.9e9, available: 3.1e9, swapTotal: 4e9, swapUsed: 1.2e9 },
    apps: [
      { name: "Google Chrome", memory: 3.4e9, pids: [101, 102, 103, 104, 105, 106], background: false, canQuit: true, canStop: true, note: null },
      { name: "Xcode", memory: 2.1e9, pids: [201], background: false, canQuit: true, canStop: true, note: null },
      { name: "Slack", memory: 980e6, pids: [301, 302, 303], background: false, canQuit: true, canStop: true, note: null },
      { name: "WindowServer", memory: 720e6, pids: [88], background: false, canQuit: false, canStop: false, note: "Part of the system" },
      { name: "Spotify", memory: 610e6, pids: [401, 402], background: false, canQuit: true, canStop: true, note: null },
      { name: "mds_stores", memory: 450e6, pids: [91], background: true, canQuit: false, canStop: true, note: "Background process" },
      { name: "Finder", memory: 220e6, pids: [77], background: false, canQuit: false, canStop: false, note: "Part of the system" },
      { name: "Spacerise", memory: 140e6, pids: [500], background: false, canQuit: false, canStop: false, note: "Running Spacerise" },
    ],
    otherMemory: 4.1e9,
    quitSupported: true,
  }),
  get_settings: () => settingsView(),
  set_keep_scan_history: (args) => {
    keepScanHistory = Boolean(args.value);
    return settingsView();
  },
  forget_scan_history: () => {
    scans = Math.min(scans, 1);
    return null;
  },
  set_force_without_asking: (args) => {
    forceWithoutAsking = args.value as boolean;
    return settingsView();
  },
  force_plan: async () => {
    await sleep(200);
    const forced = { ...item("/Users/demo/Projects/app/build", 820e6, "review", "user", "system-cache"), index: lastPlan.entries.length, forced: true };
    const entries = [...lastPlan.entries, forced];
    lastPlan = { entries };
    const total = entries.reduce((s, e) => s + e.size, 0);
    const permanent = entries.filter((e) => e.permanent).reduce((s, e) => s + e.size, 0);
    return { planId: Date.now(), entries, refused: [{ label: "/Users/demo/.ssh", path: "/Users/demo/.ssh", message: "protected: credentials or personal data (/Users/demo/.ssh)", overridable: false, verify: null }], totalBytes: total, trashBytes: total - permanent, permanentBytes: permanent };
  },
  protect_folder: (args) => {
    protectedFolders.push(args.path as string);
    return settingsView();
  },
  unprotect_folder: (args) => {
    protectedFolders = protectedFolders.filter((p) => p !== args.path);
    return settingsView();
  },
  stop_application: async () => {
    await sleep(300);
    return null;
  },
  startup_items: async () => {
    await sleep(300);
    return startup.map((i) => ({ ...i }));
  },
  set_startup_enabled: async (args) => {
    await sleep(200);
    const item = startup.find((i) => i.id === args.id);
    if (!item) throw new Error("not found");
    item.enabled = args.enabled as boolean;
    if (!item.enabled && args.stopNow) {
      item.running = false;
      item.memory = 0;
    }
    return { ...item };
  },
  stop_startup_item: async (args) => {
    const item = startup.find((i) => i.id === args.id);
    if (item) {
      item.running = false;
      item.memory = 0;
    }
    return null;
  },
  quit_application: async () => {
    await sleep(400);
    return null;
  },
  file_types: () => [
    { fileType: "video", size: 31e9, files: 40 },
    { fileType: "disk-image", size: 7.3e9, files: 1 },
    { fileType: "archive", size: 9.8e9, files: 60 },
    { fileType: "other", size: 12e9, files: 280 },
    { fileType: "document", size: 3.1e9, files: 20 },
    { fileType: "audio", size: 2.7e9, files: 2 },
  ].sort((a, b) => b.size - a.size),
  large_files: async (args) => {
    await sleep(300);
    const typeOf = (name: string) => (/\.(mp4|mov)$/.test(name) ? "video" : /\.(zip)$/.test(name) ? "archive" : /\.dmg$/.test(name) ? "disk-image" : "other");
    const files = nodes
      .filter((n) => n.kind === "file" && n.size > 400e6)
      .map((n) => ({ path: path(n.id), size: n.size, mtime: n.mtime, lastUsed: n.mtime, fileType: typeOf(n.name) }))
      .filter((f) => !args.fileType || f.fileType === args.fileType)
      .sort((a, b) => b.size - a.size);
    return { roots: ["/Users/demo"], files };
  },
  old_files: async () => {
    await sleep(300);
    return { roots: ["/Users/demo/Downloads", "/Users/demo/Desktop"], files: [
      { path: "/Users/demo/Downloads/Xcode_15.xip", size: 7.1e9, mtime: 1_690_000_000, lastUsed: 1_690_000_000, fileType: "installer" },
      { path: "/Users/demo/Downloads/old-installer.dmg", size: 320e6, mtime: 1_700_000_000, lastUsed: 1_700_100_000, fileType: "disk-image" },
      { path: "/Users/demo/Downloads/PrinterDriver.SYS", size: 12e6, mtime: 1_690_000_000, lastUsed: 1_690_000_000, fileType: "other" },
    ] };
  },
  duplicates: async (args) => {
    const channel = args.onProgress as { onmessage?: (p: unknown) => void } | undefined;
    for (const phase of ["scan", "partial", "full"]) {
      await sleep(250);
      channel?.onmessage?.({ phase, done: 50, total: 100 });
    }
    const group = (size: number, hash: string, paths: string[]) => ({ size, hash, wasted: size * (paths.length - 1), files: paths.map((p, i) => ({ path: p, mtime: 1_700_000_000 + i * 86_400 })) });
    const groups = [
      group(1.2e9, "a1b2c3d4e5f60718", ["/Users/demo/Movies/holiday.mov", "/Users/demo/Downloads/holiday (1).mov", "/Users/demo/Desktop/holiday-copy.mov"]),
      group(48e6, "0f1e2d3c4b5a6978", ["/Users/demo/Documents/report.pdf", "/Users/demo/Downloads/report.pdf"]),
      group(30e6, "1122334455667788", ["/Users/demo/OldGame/bin/codec.dll", "/Users/demo/Downloads/CODEC.DLL"]),
      group(9e6, "8877665544332211", ["/Users/demo/Desktop/helper-backup.bin", "/Users/demo/OldGame/bin/helper.Dll", "/Users/demo/Downloads/helper-copy.bin"]),
    ];
    return { groups, filesConsidered: 12_000, filesHashed: 40, wasted: groups.reduce((s, g) => s + g.wasted, 0), durationMs: 2100 };
  },
  analyze_clean: async (args) => {
    const channel = args.onProgress as { onmessage?: (p: unknown) => void } | undefined;
    for (let step = 0; step < 5; step++) {
      await sleep(120);
      channel?.onmessage?.({ step: step === 0 ? "Searching your projects" : "App caches", done: step, total: 5, folders: step === 0 ? 12_345 : 0 });
    }
    return mockAnalysis();
  },
};

// eslint-disable-next-line @typescript-eslint/no-explicit-any
const history: any[] = [];
let lastPlan = { entries: [] as Array<ReturnType<typeof item> & { index: number; forced: boolean }> };
function mockPlan(items: ReturnType<typeof item>[], refused: unknown[]) {
  const entries = items.map((it, index) => ({ ...it, index, forced: false }));
  lastPlan = { entries };
  const total = items.reduce((s, i) => s + i.size, 0);
  const permanent = items.filter((i) => i.permanent).reduce((s, i) => s + i.size, 0);
  return { planId: Date.now(), entries, refused, totalBytes: total, trashBytes: total - permanent, permanentBytes: permanent };
}

let nextItem = 0;
function item(label: string, size: number, risk: string, ruleId: string, category: string, extra: Partial<Record<string, unknown>> = {}) {
  const action: Record<string, string> = { type: "delete", path: label };
  return { id: nextItem++, label, action, size, files: Math.round(size / 40_000), newestMtime: 1_700_000_000, risk, permanent: false, ruleId, category, ...extra };
}
function finding(rule: Record<string, unknown>, items: ReturnType<typeof item>[], error: string | null = null, toVerify: ToVerify[] = []) {
  return { rule, items, size: items.reduce((s, i) => s + i.size, 0), error, skippedRecent: 2, skippedProtected: 1, toVerify };
}
function mockAnalysis() {
  nextItem = 0;
  const findings = [
    finding({ id: "macos.user-caches", name: "App caches", description: "Caches that apps keep in ~/Library/Caches. Apps rebuild them as needed.", category: "system-cache", risk: "safe", note: "Quit apps before cleaning their caches." }, [
      item("/Users/demo/Library/Caches/com.spotify.client", 2.1e9, "safe", "macos.user-caches", "system-cache"),
      item("/Users/demo/Library/Caches/Google", 860e6, "safe", "macos.user-caches", "system-cache"),
    ]),
    finding({ id: "common.node-modules", name: "node_modules", description: "Installed JavaScript dependencies. Run `npm install` to get them back.", category: "dev-artifacts", risk: "safe" }, [
      item("/Users/demo/Projects/old-site/node_modules", 640e6, "safe", "common.node-modules", "dev-artifacts"),
      item("/Users/demo/Projects/experiment/node_modules", 310e6, "safe", "common.node-modules", "dev-artifacts"),
    ], null, [
      { path: "/Users/demo/Projects/desktop-app/node_modules", size: 410e6, count: 5, examples: ["/Users/demo/Projects/desktop-app/node_modules/electron/ffmpeg.dll", "/Users/demo/Projects/desktop-app/node_modules/electron/LIBEGL.DLL", "/Users/demo/Projects/desktop-app/node_modules/addon/build/helper.dll"] },
    ]),
    // Only DLL files: no items to clean.
    finding({ id: "common.rust-target", name: "Rust build folders (target)", description: "Compiled output.", category: "dev-artifacts", risk: "safe" }, [], null, [
      { path: "/Users/demo/Projects/plugin/target", size: 1.2e9, count: 1, examples: ["/Users/demo/Projects/plugin/target/release/plugin.dll"] },
      { path: "/Users/demo/Library/Caches/installer/SETUP.DLL", size: 8e6, count: 1, examples: ["/Users/demo/Library/Caches/installer/SETUP.DLL"] },
    ]),
    finding({ id: "common.python-venv", name: "Python virtual environments (.venv)", description: "Project-local Python installs.", category: "dev-artifacts", risk: "review", note: "Packages you installed by hand will need to be reinstalled." }, [
      item("/Users/demo/Projects/ml/.venv", 1.4e9, "review", "common.python-venv", "dev-artifacts"),
    ]),
    finding({ id: "macos.npm-cache", name: "npm cache", description: "Packages downloaded by npm.", category: "package-cache", risk: "safe" }, [
      item("/Users/demo/.npm/_cacache", 290e6, "safe", "macos.npm-cache", "package-cache"),
    ]),
    finding({ id: "macos.downloaded-installers", name: "Installers in Downloads", description: "Disk images and installer packages (.dmg, .pkg, .xip) downloaded more than 14 days ago.", category: "downloads", risk: "review", note: "Keep installers of apps you cannot download again." }, [
      item("/Users/demo/Downloads/Xcode_16.xip", 3.1e9, "review", "macos.downloaded-installers", "downloads"),
      item("/Users/demo/Downloads/Firefox 131.0.dmg", 140e6, "review", "macos.downloaded-installers", "downloads"),
    ]),
    finding({ id: "common.app-leftovers", name: "Leftovers of uninstalled apps", description: "Data that apps left behind when they were removed.", category: "leftovers", risk: "review", note: "Check the names: if you plan to install the app again, its settings will be gone." }, [
      item("/Users/demo/Library/Containers/com.example.OldEditor", 1.8e9, "review", "common.app-leftovers", "leftovers"),
      item("/Users/demo/Library/Application Support/com.operasoftware.Opera", 420e6, "review", "common.app-leftovers", "leftovers"),
    ]),
    finding({ id: "common.docker", name: "Docker unused data", description: "Unused images, containers, volumes and build cache.", category: "docker", risk: "review", note: "Docker deletes these permanently." }, [
      { ...item("Unused images (12 total)", 4.2e9, "review", "common.docker", "docker"), action: { type: "provider", op: "docker-images" }, permanent: true },
      { ...item("Unused volumes (3 total)", 900e6, "caution", "common.docker", "docker"), action: { type: "provider", op: "docker-volumes" }, permanent: true },
    ]),
    finding({ id: "common.trash", name: "Trash", description: "Files you already moved to the trash.", category: "trash", risk: "caution" }, [], "the Trash cannot be read without Full Disk Access"),
  ];
  return { findings, total: findings.reduce((s, f) => s + f.size, 0), durationMs: 2900, warnings: [] };
}

mockIPC(async (cmd, args) => {
  const handler = handlers[cmd];
  if (!handler) throw new Error(`mock: no handler for ${cmd}`);
  return handler((args ?? {}) as Args);
});

console.info("Spacerise is running with the mock backend (no real files are touched).");
