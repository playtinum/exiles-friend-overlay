// Copies the Siege Planner's logic, page parts and data (spec 0006, "Data and
// vendored code") from a checkout of the Exiles Friend Siege Planner into
// this repository and records the commit they came from.
//
//   npm run sync:siege-planner -- <path to a Siege Planner checkout>
//
// The Siege Planner is where recognition and scoring are developed and
// tested; nothing copied by this script is edited here. What is written here
// and never copied: vendor/siege-planner/platform (how the page loads data,
// receives pictures and stores its state inside the Overlay) and
// src/siege-planner.html with src/siege-planner/ (the window's page).
// If the checkout's own page (src/index.html) changed since the last sync,
// the script says so: src/siege-planner.html may need the same change.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join, relative, resolve } from "node:path";

const CODE = ["core/apply.js", "core/recognize.js", "core/scoring.js", "core/units.js", "ui/app.js", "ui/review.js", "ui/styles.css"];
const DATA = ["units.json", "rules.json", "overrides.json", "digits.json"];
const PAGE = "src/index.html";

const upstream = resolve(process.argv[2] ?? "");
if (!process.argv[2] || !existsSync(join(upstream, "src/core/recognize.js"))) {
  console.error("usage: npm run sync:siege-planner -- <path to a Siege Planner checkout>");
  process.exit(1);
}
const root = resolve(import.meta.dirname, "..");
const vendor = join(root, "vendor", "siege-planner");
const data = join(root, "src", "public", "siege-data");
const manifestPath = join(vendor, "manifest.json");
const old = existsSync(manifestPath) ? JSON.parse(readFileSync(manifestPath, "utf8")) : {};

const git = (...args) => execFileSync("git", ["-C", upstream, ...args], { encoding: "utf8" }).trim();
const commit = git("rev-parse", "HEAD");
const date = git("log", "-1", "--format=%cs");
const dirty = git("status", "--porcelain", "--", "src", "data");
if (dirty) console.warn("warning: the checkout has uncommitted changes in src or data:\n" + dirty);

const hash = (path) => createHash("sha256").update(readFileSync(path)).digest("hex");
const files = {};
const copy = (from, to, key) => {
  mkdirSync(resolve(to, ".."), { recursive: true });
  cpSync(from, to);
  files[key] = hash(to);
};

for (const f of CODE) copy(join(upstream, "src", f), join(vendor, f), `vendor/siege-planner/${f}`);
for (const f of DATA) copy(join(upstream, "data", f), join(data, f), `src/public/siege-data/${f}`);

// Portraits: the folder is replaced as a whole, so removed units leave no image behind.
rmSync(join(data, "portraits"), { recursive: true, force: true });
let portraits = 0;
for (const entry of readdirSync(join(upstream, "data", "portraits"), { recursive: true, withFileTypes: true })) {
  if (!entry.isFile()) continue;
  const path = relative(join(upstream, "data", "portraits"), join(entry.parentPath, entry.name)).replaceAll("\\", "/");
  copy(join(upstream, "data", "portraits", path), join(data, "portraits", path), `src/public/siege-data/portraits/${path}`);
  portraits += 1;
}

const page = hash(join(upstream, PAGE));
if (old.page && old.page !== page) {
  console.warn(`note: ${PAGE} changed in the checkout since the last sync; compare it with src/siege-planner.html.`);
}

writeFileSync(manifestPath, JSON.stringify({ commit, date, page, files }, null, 2) + "\n");
writeFileSync(
  join(vendor, "SOURCE.md"),
  `# Source of the vendored Siege Planner files

Copied by \`scripts/sync-siege-planner.mjs\` from the Exiles Friend Siege Planner (same author as this project).

- Commit: \`${commit}\` (${date})
- Code, unchanged: ${CODE.map((f) => `\`${f}\``).join(", ")} (from the checkout's \`src\`)
- Data, unchanged: ${DATA.map((f) => `\`${f}\``).join(", ")} and ${portraits} portrait images (from the checkout's \`data\`, to \`src/public/siege-data\`)
- Written here, not copied: \`platform/storage.js\`, \`platform/images.js\`

The hash of every copied file is in \`manifest.json\`. Tests for the copied code live in the Siege Planner repository.
`,
);
console.log(`synced ${CODE.length} code files, ${DATA.length} data files and ${portraits} portraits from ${commit.slice(0, 7)}`);
