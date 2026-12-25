// Mock backend for UI development in a plain browser: `npm run dev:mock`.
// It answers the same commands as the Rust side with fake, deterministic data, so the
// interface can be built and reviewed without touching real files or OS permissions.
import { mockIPC } from "@tauri-apps/api/mocks";
import { QUIT_FIRST } from "../lib/api";
import type { AppView, DiskHistory, EmptyFolder, LibraryInfo, NodeView, RestoreStatus, ToVerify, TreemapNode } from "../lib/api";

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

// ── Scenarios ────────────────────────────────────────────────────────────────
// Chosen in the address, for example `/?apps=300&disk=full&slow`:
//   apps=300|empty|error|twice|windows|broken · disk=full · history=none|one · folders=empty|error|many · slow
//   undo=ok|error · export=error|cancel · changes=none · dll=error · preview=error · quit=error · refuse
const scenario = new URLSearchParams(location.search);
const is = (name: string, value: string) => scenario.get(name) === value;

const DAY = 86_400;
const nowSecs = () => Math.floor(Date.now() / 1000);

/** Pretends the user quits it after the first "Check again". */
let slackOpen = true;
let appLists = 0;

function quitSlack() {
  slackOpen = false;
  const quit = mockApps().find((a) => a.name === "Slack");
  apps = apps.map((a) => (quit && a.id === quit.id ? quit : a));
}

function mockApps(): AppView[] {
  const app = (name: string, size: number, dataSize: number, days: number | null, extra: Partial<AppView> = {}): AppView => ({
    id: `mock:${name}`,
    name,
    version: "4.2.1",
    publisher: "Example Software",
    path: `/Applications/${name}.app`,
    size,
    dataSize,
    data:
      dataSize > 0
        ? [
            { path: `/Users/demo/Library/Application Support/${name}`, size: Math.round(dataSize * 0.7) },
            { path: `/Users/demo/Library/Caches/com.example.${name.replace(/\W/g, "")}`, size: dataSize - Math.round(dataSize * 0.7) },
          ]
        : [],
    lastUsed: days === null ? null : nowSecs() - days * DAY,
    running: false,
    removal: "trash",
    reason: null,
    startupItems: [],
    ...extra,
  });
  const list = [
    app("Xcode", 11.8e9, 24.1e9, 3, { publisher: "Apple", version: "16.2" }),
    app("Slack", 480e6, 1.9e9, 0, slackOpen ? { running: true, removal: "none", reason: QUIT_FIRST } : {}),
    app("Blender", 1.1e9, 0, 212, { data: [{ path: "/Users/demo/Library/Containers/org.example.blender", size: 0 }], startupItems: ["org.example.updater", "org.example.helper"] }),
    app("Équipe Notes", 96e6, 12e6, 45),
    app("Night Sky", 60e6, 0, 30, { dataReason: "Spotlight is off, incomplete or did not answer, so another app could be using this data: it stays" }),
    app("The Extraordinarily Long Named Photo Editor and Digital Asset Manager Professional Edition 2026", 3.2e9, 640e6, 400, {
      publisher: "A Company With a Rather Long Name GmbH & Co. KG",
    }),
    app("OBS Studio", 390e6, 24e6, null, { removal: "system", path: "C:\\Program Files\\obs-studio", publisher: "OBS Project" }),
    app("Broken Uninstaller", 39e6, 0, null, { removal: "system" }),
    app("Safari", 14e6, 310e6, 0, { removal: "none", reason: "made by Apple: remove it in Finder, if macOS allows it", publisher: "Apple" }),
    app("Company VPN", 210e6, 3e6, 1, { removal: "none", reason: "installed for all users or from the App Store: remove it in Finder" }),
    app("Windows Game Launcher", 5.4e9, 80e6, 90, { removal: "none", reason: "14 DLL or driver files to verify by hand" }),
  ];
  // As Windows lists a Store app that was just updated: two entries, one id.
  if (is("apps", "twice")) list.push(app("Calculator", 0, 0, null, { id: "Store:Calc", removal: "system", path: null }), app("Calculator", 0, 0, null, { id: "Store:Calc", version: "4.2.2", removal: "system", path: null }));
  // An answer the page cannot draw: it must fail alone.
  if (is("apps", "broken")) list.push(app("Broken", 1e6, 0, 1, { data: null as unknown as [] }));
  // Windows knows neither the last use nor, for Store apps, the size.
  if (is("apps", "windows"))
    return list.slice(0, 8).map((a, i) => ({ ...a, id: `HKLM:${a.name}`, path: i % 2 ? null : a.path, size: i % 2 ? 0 : a.size, dataSize: 0, data: [], lastUsed: null, running: i === 0, removal: i === 7 ? "system" : i % 2 ? "store" : "uninstaller", reason: null, startupItems: [], dataReason: null }));
  const wanted = Number(scenario.get("apps")) || 0;
  for (let i = list.length; i < wanted; i++) list.push(app(`Demo app ${i}`, ((i * 7919) % 900) * 1e6 + 1e6, ((i * 104_729) % 400) * 1e6, (i * 37) % 700));
  return list;
}
let apps = is("apps", "empty") ? [] : mockApps();
let appsFailed = false;

function mockDiskHistory(): DiskHistory[] {
  if (is("history", "none")) return [];
  const series = (now: number, total: number, drop: number, count: number) =>
    Array.from({ length: count }, (_, i) => {
      const back = count - 1 - i;
      return { time: nowSecs() - back * DAY, available: i === count - 1 ? now : now + drop * (back / (count - 1)) + Math.sin(i * 1.7) * 2.5e9, total };
    });
  if (is("history", "one")) return [{ mountPoint: "/", label: "Macintosh HD", points: series(120e9, 494e9, 0, 1) }];
  return [
    { mountPoint: "/", label: "Macintosh HD", points: series(is("disk", "full") ? 31e9 : 120e9, 494e9, 12e9, 31) },
    { mountPoint: "/Volumes/Backup", label: "Backup", points: series(80e9, 1e12, -0.5e9, 2) },
  ];
}

const LIBRARIES: [RegExp, Partial<LibraryInfo>][] = [
  [/ffmpeg|libegl/i, { description: "FFmpeg media library", company: "The FFmpeg Project", product: "FFmpeg", version: "6.1.0", usedBy: ["electron.exe"], hint: "development" }],
  [/render|physics|audio|codec/i, { description: "Rendering engine", company: "Old Game Studio", product: "Old Game", version: "2.0.4.118", originalName: "RenderCore.dll", signed: "embedded", usedBy: ["OldGame.exe", "Launcher.exe"], ownerApp: "Old Game", hint: "installedApp" }],
  [/driver|\.sys$|\.cpl$/i, { description: "Printer driver", company: "Example Printers", version: "10.0.1", signed: "embedded", hint: "system", usedByChecked: false }],
];

function mockLibrary(path: string): LibraryInfo {
  const found = LIBRARIES.find(([pattern]) => pattern.test(path.split(/[\\/]/).pop() ?? ""))?.[1] ?? {};
  return {
    path, size: 4_300_000, modified: 1_700_000_000, description: null, company: null, product: null, version: null, originalName: null,
    architecture: "x64", signed: "none", usedBy: [], usedByChecked: true, ownerApp: null, hint: "unknown", ...found,
  };
}

function mockEmptyFolders(): EmptyFolder[] {
  if (is("folders", "empty")) return [];
  const list: EmptyFolder[] = [
    { path: "/Users/demo/Documents/New folder", folders: 0, modified: 1_700_000_000 },
    { path: "/Users/demo/Projects/old-site/assets", folders: 6, modified: 1_690_000_000 },
    { path: "/Users/demo/Projects/a-client-with-a-very-long-name/2023/deliverables/final version (approved)/exports for print and web", folders: 1, modified: null },
  ];
  if (is("folders", "many")) for (let i = 0; i < 1000; i++) list.push({ path: `/Users/demo/Archive/year-${i}/untitled folder`, folders: i % 3, modified: 1_600_000_000 + i * DAY });
  return list.filter((f) => !cleanedPaths.has(f.path));
}
const cleanedPaths = new Set<string>();

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Like the backend: a new long task stops the one before, which then rejects. */
let operation = 0;
function beginOperation() {
  const mine = ++operation;
  return async (ms: number) => {
    for (let left = ms; left > 0; left -= 50) {
      await sleep(Math.min(left, 50));
      if (mine !== operation) throw "cancelled";
    }
  };
}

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

let scanId = 0;
function summary() {
  return { scanId, root: view(root), rootPath: nodes[root].name, stats: { files: files(root), dirs: 120, errors: 3, cloudOnly: 6, durationMs: 1200 }, permissionDenied: 3, changes: changes() };
}

type Args = Record<string, unknown>;
type Handler = (args: Args) => unknown;

export const handlers: Record<string, Handler> = {
  engine_info: () => ({ version: "0.1.0-mock", os: "macos" }),
  list_disks: () => [
    { label: "Macintosh HD", name: "Macintosh HD", mountPoint: "/", scanRoot: "/System/Volumes/Data", fileSystem: "apfs", total: 494e9, available: is("disk", "full") ? 31e9 : 120e9, used: is("disk", "full") ? 463e9 : 374e9, removable: false },
    { label: "Backup", name: "Backup", mountPoint: "/Volumes/Backup", scanRoot: "/Volumes/Backup", fileSystem: "apfs", total: 1e12, available: 80e9, used: 920e9, removable: true },
  ],
  user_folders: () => ({ home: "/Users/demo", downloads: "/Users/demo/Downloads", desktop: "/Users/demo/Desktop" }),
  full_disk_access: () => "denied",
  open_full_disk_access_settings: () => null,
  reveal_path: (args) => {
    // One path fails, to see how the interface reports it.
    if (String(args.path).includes("holiday-copy")) throw `${args.path} no longer exists`;
    return null;
  },
  open_trash: () => null,
  cancel_operation: () => {
    operation++;
    return null;
  },
  current_scan: () => (scanned ? summary() : null),
  start_scan: async (args) => {
    const channel = args.onProgress as { onmessage?: (p: unknown) => void } | undefined;
    const work = beginOperation();
    if (scenario.has("refuse")) throw "Spacerise is cleaning or putting items back. Wait until it is done, then try again.";
    for (let step = 1; step <= 8; step++) {
      await work(scenario.has("slow") ? 2500 : 400);
      const current = ["/Users/demo/Projects/web/node_modules/react", "/Users/demo/Movies/Holiday 2024", "/Users/demo/Library/Caches/com.spotify.client/Data"][step % 3];
      channel?.onmessage?.({ files: step * 4_000, dirs: step * 300, bytes: step * 2.4e9, errors: 0, elapsedMs: step * 150, current });
    }
    scanned = true;
    scans += 1;
    scanId += 1;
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
    beginOperation();
    for (let i = 0; i <= plan.entries.length; i++) {
      await sleep(150);
      channel?.onmessage?.({ done: i, total: plan.entries.length, current: plan.entries[i]?.label ?? "" });
    }
    const mode = args.mode as string;
    const results = plan.entries.map((e) => ({
      label: e.label, path: e.label, size: e.size, ruleId: e.ruleId, partlyFreed: 0, restored: false,
      outcome: mode === "dryRun" ? { status: "skipped", reason: "dry run" } : e.permanent && !args.confirmPermanent ? { status: "skipped", reason: "permanent action not confirmed" } : { status: mode === "permanent" || e.permanent ? "deleted" : "trashed" },
    }));
    const cleaned = results.filter((r) => r.outcome.status === "trashed" || r.outcome.status === "deleted");
    const restorable = cleaned.filter((r) => r.outcome.status === "trashed").length;
    const id = mode === "dryRun" ? null : `mock-${++cleanCount}`;
    const report = { id, mode, startedAt: Math.floor(Date.now() / 1000), durationMs: 900, freedBytes: cleaned.reduce((s, r) => s + r.size, 0), cleaned: cleaned.length, skipped: results.length - cleaned.length, failed: 0, results };
    if (mode !== "dryRun") {
      history.unshift({ ...report, restorable, version: 1, source: "app" });
      cleaned.forEach((r) => cleanedPaths.add(r.path));
      apps = apps.filter((a) => !cleaned.some((r) => r.path === a.path));
      cleaned.forEach((r) => removeByPath(r.path));
    }
    return report;
  },
  clean_history: () => history.map((r) => ({ ...r })),
  restore_clean: async (args) => {
    await sleep(scenario.has("slow") ? 6000 : 500);
    if (is("undo", "error")) throw "invalid input: everything in this clean was already put back";
    const record = history.find((r) => r.id === args.id);
    const trashed: { path: string; size: number }[] = record.results.filter((r: { outcome: { status: string } }) => r.outcome.status === "trashed");
    // Of several items, one is gone from the trash and one has its place taken.
    const results = trashed.map((r, i) => {
      const status: RestoreStatus = is("undo", "ok") || i === 0 ? "restored" : (["missing", "occupied", "failed", "restored"] as const)[(i - 1) % 4];
      return { path: r.path, status, message: status === "failed" ? "the clean log does not match the trash" : null, size: r.size };
    });
    const restored = results.filter((r) => r.status === "restored");
    restored.forEach((r) => cleanedPaths.delete(r.path));
    apps = [...apps, ...mockApps().filter((a) => restored.some((r) => r.path === a.path))];
    for (const r of record.results) r.restored = restored.some((x) => x.path === r.path);
    record.restorable = 0;
    return { restored: restored.length, failed: results.length - restored.length, bytes: restored.reduce((s, r) => s + r.size, 0), scanOutdated: scanned, results };
  },
  purge_clean: async (args) => {
    await sleep(scenario.has("slow") ? 6000 : 700);
    if (is("purge", "error")) throw "the Trash cannot be read without Full Disk Access";
    const record = history.find((r) => r.id === args.id);
    const trashed: { path: string; size: number }[] = record.results.filter((r: { outcome: { status: string }; restored: boolean }) => r.outcome.status === "trashed" && !r.restored);
    const stays = is("purge", "partly") ? trashed.splice(0, 1) : [];
    record.restorable = stays.length;
    return { deleted: trashed.length, bytes: trashed.reduce((s, r) => s + r.size, 0), problems: stays.map((r) => ({ path: r.path, message: "contains files to verify" })) };
  },
  left_behind: async () => (await sleep(400), is("left", "none") ? null : { count: 2, size: 1.712e9 }),
  preview_left_behind: async (args) => {
    await sleep(400);
    if (is("left", "none")) return null;
    const name = String(args.id).split(":").pop();
    return mockPlan([item(`/Users/demo/AppData/Roaming/${name}`, 412e6, "review", "user", "leftovers"), item(`/Users/demo/AppData/Local/${name}`, 1.3e9, "review", "user", "leftovers")], []);
  },
  disk_history: () => mockDiskHistory(),
  export_scan: async () => {
    await sleep(500);
    if (is("export", "error")) throw "I/O error at /Users/demo/Desktop: No space left on device";
    return 1284;
  },
  "plugin:dialog|save": () => (is("export", "cancel") ? null : "/Users/demo/Desktop/Spacerise demo.csv"),
  "plugin:dialog|open": (args) => ((args.options as { directory?: boolean })?.directory ? "/Users/demo/Projects" : "/Users/demo/OldGame/bin/codec.dll"),
  list_apps: async () => {
    await beginOperation()(scenario.has("slow") ? 6000 : 500);
    if (++appLists === 3) quitSlack();
    if (is("apps", "error") && !appsFailed) {
      appsFailed = true;
      throw "I/O error at /Applications: permission denied";
    }
    return apps;
  },
  preview_uninstall: async (args) => {
    await sleep(200);
    if (is("preview", "error")) throw "I/O error at /Applications/Xcode.app: Permission denied (os error 13)";
    const app = apps.find((a) => a.id === args.id);
    if (!app?.path) throw "no longer exists";
    const paths = [{ path: app.path, size: app.size }, ...(args.includeData ? app.data : [])];
    return mockPlan(paths.map((p) => item(p.path, p.size, "review", "uninstall", "leftovers")), [], true);
  },
  start_uninstall: async (args) => {
    const id = String(args.id);
    const removal = apps.find((a) => a.id === id)?.removal;
    await sleep(removal === "store" ? 1500 : 400);
    if (is("uninstall", "refused")) throw "cancelled";
    if (is("uninstall", "error")) throw "no longer exists";
    const remove = () => (apps = apps.filter((a) => a.id !== id));
    if (removal === "store") return remove(), "removed";
    if (removal !== "uninstaller") return "systemPage";
    setTimeout(remove, 5000);
    return "started";
  },
  app_installed: (args) => apps.some((a) => a.id === args.id),
  inspect_library: async (args) => {
    await sleep(scenario.has("slow") ? 3000 : 250);
    if (is("dll", "error")) throw "no longer exists";
    return mockLibrary(String(args.path));
  },
  empty_folders: async (args) => {
    await beginOperation()(scenario.has("slow") ? 4000 : 300);
    if (is("folders", "error")) throw "I/O error at /Users/demo: permission denied";
    return { root: args.path ?? "/Users/demo", folders: mockEmptyFolders(), truncated: is("folders", "many") };
  },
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
    ].filter((a) => a.name !== "Slack" || slackOpen),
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
    return { planId: Date.now(), entries, refused: [{ label: "/Users/demo/.ssh", path: "/Users/demo/.ssh", message: "protected: credentials or personal data (/Users/demo/.ssh)", overridable: false, verify: null }], totalBytes: total, trashBytes: total - permanent, permanentBytes: permanent, trashOnly: false };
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
  quit_application: async (args) => {
    await sleep(400);
    if (is("quit", "error")) throw "Permission denied (os error 13)";
    // "?quit=stays": it went back to unsaved work.
    if ((args.request as { name: string }).name === "Slack" && !is("quit", "stays")) setTimeout(quitSlack, 1500);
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
    const channel = args.onProgress as { onmessage?: (p: unknown) => void } | undefined;
    if (!scanned) {
      await beginOperation()(scenario.has("slow") ? 6000 : 300);
      channel?.onmessage?.({ files: 32_000, dirs: 2_400, bytes: 19e9, errors: 0, elapsedMs: 300, current: null });
      scanned = true;
    }
    const typeOf = (name: string) => (/\.(mp4|mov)$/.test(name) ? "video" : /\.(zip)$/.test(name) ? "archive" : /\.dmg$/.test(name) ? "disk-image" : "other");
    const files = nodes
      .filter((n) => n.kind === "file" && n.size > 400e6)
      .map((n) => ({ path: path(n.id), size: n.size, mtime: n.mtime, lastUsed: n.mtime, fileType: typeOf(n.name) }))
      .filter((f) => !args.fileType || f.fileType === args.fileType)
      .sort((a, b) => b.size - a.size);
    return { roots: ["/Users/demo"], files };
  },
  recent_changes: () => {
    if (is("changes", "none")) return { since: nowSecs() - 60, events: [] };
    const event = (days: number, kind: string, name: string, extra: Record<string, unknown> = {}) => ({ time: nowSecs() - days * DAY - 60, kind, name, from: null, to: null, bytes: 0, ...extra });
    return {
      since: nowSecs() - 24 * DAY,
      events: [
        event(0, "grew", "Xcode", { bytes: 15.2e9 }),
        event(0, "startsItself", "Spotify"),
        event(1, "updated", "Slack", { from: "4.41.105", to: "4.42.117" }),
        event(1, "installed", "Blender", { to: "4.2.1", bytes: 1.1e9 }),
        event(4, "removed", "Old Editor", { bytes: 860e6 }),
        event(12, "updated", "OBS Studio", { from: "30.2", to: "31.0" }),
      ],
    };
  },
  screenshots: async (args) => {
    await beginOperation()(250);
    const shot = (path: string, size: number, days: number) => ({ path, size, mtime: nowSecs() - days * DAY, lastUsed: nowSecs() - days * DAY, fileType: "image" });
    const files = [
      shot("/Users/demo/Desktop/Screenshot 2025-03-04 at 10.12.05.png", 4.1e6, 660),
      shot("/Users/demo/Pictures/Screenshots/Screenshot 2025-11-18.png", 2.8e6, 401),
      shot("/Users/demo/Desktop/Screenshot 2026-07-02 at 18.40.11.png", 3.4e6, 175),
      shot("/Users/demo/Downloads/screenshot-map.png", 1.2e6, 64),
    ].filter((f) => f.mtime < nowSecs() - (args.days as number) * DAY && !cleanedPaths.has(f.path));
    return { roots: ["/Users/demo/Desktop", "/Users/demo/Pictures", "/Users/demo/Downloads"], files };
  },
  old_files: async () => {
    await beginOperation()(300);
    return { roots: ["/Users/demo/Downloads", "/Users/demo/Desktop"], files: [
      { path: "/Users/demo/Downloads/Xcode_15.xip", size: 7.1e9, mtime: 1_690_000_000, lastUsed: 1_690_000_000, fileType: "installer" },
      { path: "/Users/demo/Downloads/old-installer.dmg", size: 320e6, mtime: 1_700_000_000, lastUsed: 1_700_100_000, fileType: "disk-image" },
      { path: "/Users/demo/Downloads/PrinterDriver.SYS", size: 12e6, mtime: 1_690_000_000, lastUsed: 1_690_000_000, fileType: "other" },
    ] };
  },
  duplicates: async (args) => {
    const channel = args.onProgress as { onmessage?: (p: unknown) => void } | undefined;
    const work = beginOperation();
    for (const phase of ["scan", "partial", "full"]) {
      await work(250);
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
    const work = beginOperation();
    for (let step = 0; step < 5; step++) {
      await work(120);
      channel?.onmessage?.({ step: step === 0 ? "Searching your projects" : "App caches", done: step, total: 5, folders: step === 0 ? 12_345 : 0 });
    }
    return mockAnalysis();
  },
};

// eslint-disable-next-line @typescript-eslint/no-explicit-any
const history: any[] = [
  { id: "mock-cut", restorable: 1, unfinished: true, version: 1, source: "app", mode: "trash", startedAt: nowSecs() - 3 * DAY, durationMs: 0, freedBytes: 640e6, cleaned: 1, skipped: 0, failed: 1,
    results: [
      { label: "/Users/demo/Projects/shop/node_modules", path: "/Users/demo/Projects/shop/node_modules", size: 640e6, ruleId: "common.node-modules", partlyFreed: 0, restored: false, outcome: { status: "trashed" } },
      { label: "/Users/demo/Projects/blog/node_modules", path: "/Users/demo/Projects/blog/node_modules", size: 310e6, ruleId: "common.node-modules", partlyFreed: 0, restored: false, outcome: { status: "failed", error: "the clean was interrupted during this item" } },
    ] },
  { id: "mock-old", restorable: 0, version: 1, source: "cli", mode: "permanent", startedAt: nowSecs() - 40 * DAY, durationMs: 700, freedBytes: 2.4e9, cleaned: 1, skipped: 0, failed: 0,
    results: [{ label: "/Users/demo/Projects/old/target", path: "/Users/demo/Projects/old/target", size: 2.4e9, ruleId: "common.rust-target", partlyFreed: 0, restored: false, outcome: { status: "deleted" } }] },
];
let cleanCount = 0;
let lastPlan = { entries: [] as Array<ReturnType<typeof item> & { index: number; forced: boolean }> };
function mockPlan(items: ReturnType<typeof item>[], refused: unknown[], trashOnly = false) {
  const entries = items.map((it, index) => ({ ...it, index, forced: false }));
  lastPlan = { entries };
  const total = items.reduce((s, i) => s + i.size, 0);
  const permanent = items.filter((i) => i.permanent).reduce((s, i) => s + i.size, 0);
  return { planId: Date.now(), entries, refused, totalBytes: total, trashBytes: total - permanent, permanentBytes: permanent, trashOnly };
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
  return { analysisId: 1, findings, total: findings.reduce((s, f) => s + f.size, 0), durationMs: 2900, warnings: [] };
}

mockIPC(async (cmd, args) => {
  const handler = handlers[cmd];
  if (!handler) throw new Error(`mock: no handler for ${cmd}`);
  return handler((args ?? {}) as Args);
});

console.info("Spacerise is running with the mock backend (no real files are touched).");
