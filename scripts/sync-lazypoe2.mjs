// Copies the vendored LazyPoe2 files (ADR 0005; spec 0004 and spec 0005, "Data
// and vendored code") from a LazyPoe2 checkout into vendor/lazypoe2 and records the
// upstream commit.
//
//   npm run sync:lazypoe2 -- <path to a LazyPoe2 checkout>
//
// Data files are always replaced. A code file is replaced only while the
// local copy is still the one that was vendored (same hash as in
// manifest.json); a file changed here is left alone and reported, so local
// changes are never lost. Run `npm test` and `npm run typecheck` afterwards:
// upstream code may have started importing files that are not vendored.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";

const DATA = [
  "mod-data.json", "trade-data.json", "instilling.json", "kalguuran-skills.json", "granted-skills-fr.json",
  // Crafting (spec 0005)
  "crafting-catalogue.json", "utility-crafting.json", "runeforging.json",
].map((f) => `src/data/${f}`);
const CODE = [
  "parser", "weapon", "possible-mods", "french", "instilling", "gem-trade", "trade",
  "trade-listing", "listing-item", "listing-currency-filter", "listing-sale-type", "latest-search",
  // Crafting (spec 0005); the last three only for the types craft-simulation.ts imports
  "currency", "craft-catalogue", "craft-simulation", "utility-crafting", "specialised-crafting", "quality", "chances",
  "item-work", "crafting-cost", "saved-work", "advanced-trade", "market",
].map((f) => `src/item/${f}.ts`);
const TESTS = [
  "parser", "weapon", "possible-mods", "trade", "listing-item", "listing-currency-filter", "listing-sale-type", "latest-search",
  // Crafting (spec 0005)
  "currency", "craft-catalogue", "craft-simulation", "crafting-errors", "utility-crafting", "specialised-crafting",
  "runeforging-flux", "gem-infuser", "quality-and-flux", "chances", "item-work", "instilling", "saved-work",
].map((f) => `src/item/${f}.test.ts`);
// Fixtures that are not Item Text (all `*.txt` fixtures are taken anyway).
const JSON_FIXTURES = ["src/item/fixtures/saved-craft-0.3.33.json"];
// Files at an upstream path that are written here and never copied.
const LOCAL = {
  "src/settings.ts": "only the `SaleType` type that trade.ts imports; upstream's file is the app's whole settings store",
  "src/mod-data.ts": "only `modData` (the bundled data, one object) and `readItem`, which currency.ts and two tests import; upstream's file is the mod data store with Vue, Tauri events and a daily download",
};

const upstream = resolve(process.argv[2] ?? "");
if (!process.argv[2] || !existsSync(join(upstream, "src/item/parser.ts"))) {
  console.error("usage: npm run sync:lazypoe2 -- <path to a LazyPoe2 checkout>");
  process.exit(1);
}
const root = resolve(import.meta.dirname, "..", "vendor", "lazypoe2");
const manifestPath = join(root, "manifest.json");
const old = existsSync(manifestPath) ? JSON.parse(readFileSync(manifestPath, "utf8")) : { files: {} };

const git = (...args) => execFileSync("git", ["-C", upstream, ...args], { encoding: "utf8" }).trim();
const commit = git("rev-parse", "HEAD");
const date = git("log", "-1", "--format=%cs");
const dirty = git("status", "--porcelain", "--", "src/item", "src/data");
if (dirty) console.warn("warning: the checkout has uncommitted changes in src/item or src/data:\n" + dirty);

const hash = (path) => createHash("sha256").update(readFileSync(path)).digest("hex");
const fixtures = readdirSync(join(upstream, "src/item/fixtures")).filter((f) => f.endsWith(".txt")).map((f) => `src/item/fixtures/${f}`);

const files = {};
const report = { copied: [], unchanged: [], kept: [] };
for (const rel of [...DATA, ...CODE, ...TESTS, ...fixtures, ...JSON_FIXTURES]) {
  const from = join(upstream, rel);
  const to = join(root, rel);
  if (!existsSync(from)) {
    console.error(`missing upstream: ${rel}`);
    process.exit(1);
  }
  const theirs = hash(from);
  const ours = existsSync(to) ? hash(to) : null;
  const vendored = old.files[rel];
  const isData = DATA.includes(rel);
  if (ours && !isData && vendored && ours !== vendored) {
    // Changed here since it was vendored: keep it, and keep its old record.
    files[rel] = vendored;
    report.kept.push(`${rel}${theirs === vendored ? "" : " (upstream changed too: merge by hand)"}`);
    continue;
  }
  if (ours === theirs) report.unchanged.push(rel);
  else {
    mkdirSync(dirname(to), { recursive: true });
    copyFileSync(from, to);
    report.copied.push(rel);
  }
  files[rel] = theirs;
}

writeFileSync(manifestPath, JSON.stringify({ upstream: "https://github.com/andyanthoine/LazyPoe2", commit, date, files }, null, 2) + "\n");

const modData = JSON.parse(readFileSync(join(root, "src/data/mod-data.json"), "utf8"));
const list = (items) => items.map((f) => `- \`${f}\``).join("\n");
writeFileSync(
  join(root, "SOURCE.md"),
  `# Vendored from LazyPoe2

Written by \`scripts/sync-lazypoe2.mjs\`; do not edit by hand.

- Upstream: https://github.com/andyanthoine/LazyPoe2 (GPL-3.0, see \`LICENSE\` in this folder)
- Commit: \`${commit}\` (${date})
- Mod data: version ${modData.version}, generated ${modData.generatedAt}

The files keep their upstream paths so that they can be copied unchanged.

## Data (always replaced by a sync)

${list(DATA)}

## Code, tests and fixtures (unchanged copies unless listed below)

${list([...CODE, ...TESTS])}
- \`src/item/fixtures/*.txt\` (${fixtures.length} files)
${list(JSON_FIXTURES)}

## Changed here (GPL-3.0 section 5a)

${report.kept.length ? list(report.kept) : "None."}

## Written here, at an upstream path

${Object.entries(LOCAL).map(([f, why]) => `- \`${f}\`: ${why}`).join("\n")}
`,
);

console.log(`LazyPoe2 ${commit.slice(0, 7)} (${date}): ${report.copied.length} copied, ${report.unchanged.length} unchanged, ${report.kept.length} kept as changed here`);
for (const f of report.copied) console.log(`  copied  ${f}`);
for (const f of report.kept) console.log(`  kept    ${f}`);
