// Downloads the icons of the Crafting Module once (spec 0005, "Data and
// vendored code", decision 11) and writes them into src/crafting/icons with
// an index. Run by a developer, never by the app and never by the build:
//
//   npm run icons:crafting
//
// Names and image paths come from the vendored mod data (`icons`) and from
// the engine's fixed methods (`CURRENCIES` in currency.ts, loaded through
// Vite, not parsed from source). Each image is fetched once from the game's
// official image host, one request at a time, without cookies. A second run
// fetches only what is missing or whose source path changed, and removes
// files no name uses any more. A failed download leaves that name without an
// icon and is reported; it does not fail the run.
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { createServer } from "vite";

const root = resolve(import.meta.dirname, "..");
const dir = join(root, "src", "crafting", "icons");
const indexPath = join(dir, "index.json");
const MAX_BYTES = 1_000_000;
const PNG = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);

const server = await createServer({ root, configFile: false, appType: "custom", logLevel: "error", server: { middlewareMode: true } });
let CDN, sources;
try {
  const currency = await server.ssrLoadModule("/vendor/lazypoe2/src/item/currency.ts");
  const { modData } = await server.ssrLoadModule("/vendor/lazypoe2/src/mod-data.ts");
  CDN = currency.CDN;
  // name -> image path below the host's image folder
  sources = new Map(Object.entries(modData.icons));
  for (const c of currency.CURRENCIES) {
    if (typeof c.icon === "string" && c.icon.startsWith(CDN) && c.icon.length > CDN.length && !sources.has(c.name)) {
      const path = c.icon.slice(CDN.length);
      // A method whose icon is another name's image (a family's stand-in) gets no icon of its own.
      if (![...sources.values()].includes(path)) sources.set(c.name, path);
    }
  }
} finally {
  await server.close();
}
if (CDN !== "https://web.poecdn.com/gen/image/") throw new Error(`unexpected image host: ${CDN}`);

const sha256 = (bytes) => createHash("sha256").update(bytes).digest("hex");
const old = existsSync(indexPath) ? JSON.parse(readFileSync(indexPath, "utf8")) : {};
mkdirSync(dir, { recursive: true });

// A file name per image path: the image's own name, with its folder's id when two paths share a name.
const fileOf = new Map();
const taken = new Map();
for (const path of new Set(sources.values())) {
  const parts = path.split("/");
  const base = parts.at(-1).replace(/[^A-Za-z0-9._-]/g, "_");
  if (!base.toLowerCase().endsWith(".png") || parts.some((p) => p === ".." || p === "")) throw new Error(`unexpected image path: ${path}`);
  let file = base;
  if (taken.has(file.toLowerCase())) file = `${parts.at(-2).replace(/[^A-Za-z0-9]/g, "")}-${base}`;
  if (taken.has(file.toLowerCase())) throw new Error(`two images would get the file name ${file}`);
  taken.set(file.toLowerCase(), path);
  fileOf.set(path, file);
}

const index = {};
const report = { kept: 0, fetched: 0, failed: [] };
const done = new Map(); // image path -> sha256, within this run
for (const [name, source] of [...sources].sort(([a], [b]) => a.localeCompare(b))) {
  const file = fileOf.get(source);
  const target = join(dir, file);
  const before = old[name];
  if (done.has(source)) {
    if (done.get(source)) index[name] = { file, source, sha256: done.get(source) };
    continue;
  }
  if (before && before.source === source && before.file === file && existsSync(target) && sha256(readFileSync(target)) === before.sha256) {
    index[name] = before;
    done.set(source, before.sha256);
    report.kept++;
    continue;
  }
  try {
    const response = await fetch(CDN + source, { headers: { "User-Agent": "exiles-friend-icon-script" }, redirect: "error" });
    if (!response.ok) throw new Error(`answer ${response.status}`);
    const bytes = Buffer.from(await response.arrayBuffer());
    if (bytes.length > MAX_BYTES || !bytes.subarray(0, 8).equals(PNG)) throw new Error("not a PNG image of a sensible size");
    writeFileSync(target, bytes);
    const hash = sha256(bytes);
    index[name] = { file, source, sha256: hash };
    done.set(source, hash);
    report.fetched++;
  } catch (e) {
    done.set(source, null);
    report.failed.push(`${name}: ${e.message}`);
  }
  await new Promise((r) => setTimeout(r, 150));
}

const listed = new Set(Object.values(index).map((i) => i.file));
const removed = readdirSync(dir).filter((f) => f !== "index.json" && !listed.has(f));
for (const f of removed) rmSync(join(dir, f));
writeFileSync(indexPath, JSON.stringify(index, null, 2) + "\n");

console.log(`${Object.keys(index).length} names with an icon (${listed.size} images): ${report.fetched} fetched, ${report.kept} kept, ${removed.length} removed, ${report.failed.length} failed`);
for (const f of report.failed) console.log(`  failed  ${f}`);
