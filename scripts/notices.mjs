// Builds THIRD-PARTY-NOTICES.txt, the licence notices that ship inside the app.
//
//   node scripts/notices.mjs          write src-tauri/resources/THIRD-PARTY-NOTICES.txt
//   node scripts/notices.mjs --check  fail if the committed file is out of date
//
// Parts: the icons (src/ui/icons-LICENSE.txt), the Geist fonts (OFL.txt), the npm
// packages that end up in the build (listed by a Vite production build with source maps,
// plus the helpers Vite and Rolldown write into it), scripts/extra-notices.txt and the
// Rust crates (`cargo about`, config in src-tauri/about.toml).
// Needs `npm ci` and cargo-about 0.9.3 (`cargo install cargo-about --locked --version
// 0.9.3 --features cli`). See docs/build.md, "Licence notices".
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const OUT = join(root, "src-tauri/resources/THIRD-PARTY-NOTICES.txt");
const BAR = "=".repeat(80);

const normalise = (t) => t.replace(/\r\n/g, "\n").trim();
const read = (p) => normalise(readFileSync(join(root, p), "utf8"));

// The npm packages in the production bundle: a Vite build with source maps lists every
// module it bundled, so only what ships is named (not dev tools, not unused imports).
function npmPackages() {
  const tmp = mkdtempSync(join(tmpdir(), "cluediff-notices-"));
  const dirs = new Set();
  try {
    execFileSync(
      process.execPath,
      [join(root, "node_modules/vite/bin/vite.js"), "build", "--sourcemap", "--outDir", tmp, "--logLevel", "silent"],
      { cwd: root, stdio: ["ignore", "ignore", "inherit"] },
    );
    const assets = join(tmp, "assets");
    for (const f of readdirSync(assets).filter((n) => n.endsWith(".map"))) {
      const mapFile = join(assets, f);
      const map = JSON.parse(readFileSync(mapFile, "utf8"));
      for (const src of map.sources) {
        // Sources are relative to the map's folder (and its sourceRoot, if any).
        const full = resolve(dirname(mapFile), map.sourceRoot ?? "", src).replace(/\\/g, "/");
        const at = full.lastIndexOf("/node_modules/");
        if (at < 0) continue;
        const rest = full.slice(at + "/node_modules/".length).split("/");
        const name = rest[0].startsWith("@") ? `${rest[0]}/${rest[1]}` : rest[0];
        const dir = `${full.slice(0, at)}/node_modules/${name}`;
        if (!existsSync(join(dir, "package.json"))) {
          throw new Error(`the build bundled ${src}, but ${dir} has no package.json`);
        }
        dirs.add(dir);
      }
    }
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
  if (!dirs.size) throw new Error("the production build lists no npm package");
  const seen = new Map();
  for (const dir of dirs) {
    const pkg = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
    const key = `${pkg.name}@${pkg.version}`;
    if (seen.has(key)) continue;
    const files = readdirSync(dir)
      .filter((f) => /^(licen[cs]e|copying|notice)/i.test(f))
      .sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
    const text = files.map((f) => normalise(readFileSync(join(dir, f), "utf8")));
    const licence = typeof pkg.license === "string" ? pkg.license : pkg.license?.type;
    if (!licence) throw new Error(`${key} declares no licence`);
    if (!text.length) throw new Error(`${key} ships no licence file`);
    seen.set(key, { key, licence, text: text.join("\n\n") });
  }
  return [...seen.values()].sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0));
}

// Code that Vite and Rolldown write into the bundle themselves (the preload helper, the
// modulepreload polyfill, the runtime): they have no module of their own in the map.
function bundlerNotices() {
  const vite = readFileSync(join(root, "node_modules/vite/LICENSE.md"), "utf8");
  const viteCore = normalise(vite.slice(0, vite.indexOf("# Licenses of bundled dependencies")));
  const rolldown = normalise(readFileSync(join(root, "node_modules/rolldown/LICENSE"), "utf8"));
  // Rolldown's runtime helpers come from esbuild: its own file carries that MIT notice.
  const credits = normalise(readFileSync(join(root, "node_modules/rolldown/THIRD-PARTY-LICENSE"), "utf8"));
  const esbuild = credits.split(/\n---\n/).map((b) => b.trim()).find((b) => b.includes("Copyright (c) 2020 Evan Wallace"));
  if (!esbuild) throw new Error("rolldown's THIRD-PARTY-LICENSE has no esbuild notice any more");
  const v = JSON.parse(readFileSync(join(root, "node_modules/vite/package.json"), "utf8")).version;
  const r = JSON.parse(readFileSync(join(root, "node_modules/rolldown/package.json"), "utf8")).version;
  return [
    `vite@${v} (MIT): preload helper and modulepreload polyfill\n${"-".repeat(40)}\n${viteCore}`,
    `rolldown@${r} (MIT): bundle runtime\n${"-".repeat(40)}\n${rolldown}`,
    `esbuild (MIT), code in rolldown@${r}'s runtime helpers\n${"-".repeat(40)}\n${esbuild}`,
  ];
}

const CARGO_ABOUT = "0.9.3";

function rustNotices() {
  const version = execFileSync("cargo", ["about", "--version"], { encoding: "utf8" }).trim();
  if (version !== `cargo-about ${CARGO_ABOUT}`) {
    throw new Error(`cargo-about ${CARGO_ABOUT} is needed, found: ${version}`);
  }
  const tmp = mkdtempSync(join(tmpdir(), "cluediff-about-"));
  try {
    // --output-file, not stdout: cargo-about refuses stdout when run from PowerShell.
    // --fail: stop on a crate whose licence can't be determined, not leave it out.
    // --locked: don't let cargo change Cargo.lock.
    const file = join(tmp, "rust.txt");
    execFileSync(
      "cargo",
      ["about", "generate", "--fail", "--locked", "--output-file", file, "about.hbs"],
      { cwd: join(root, "src-tauri"), stdio: ["ignore", "ignore", "inherit"] },
    );
    return normalise(readFileSync(file, "utf8"));
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
}

function build() {
  const npm = npmPackages();
  const parts = [
    "ClueDiff bundles the third-party software below. Each part lists what it covers.",
    `${BAR}\nICONS (Lucide and Feather)\n${BAR}\n\n${read("src/ui/icons-LICENSE.txt")}`,
    `${BAR}\nFONTS (Geist and Geist Mono)\n${BAR}\n\n${read("src/assets/fonts/OFL.txt")}`,
    `${BAR}\nNPM PACKAGES (${npm.length + 3})\n${BAR}`,
    ...bundlerNotices(),
    ...npm.map((p) => `${p.key} (${p.licence})\n${"-".repeat(40)}\n${p.text}`),
    `${BAR}\nADDITIONAL NOTICES\n${BAR}\n\n${read("scripts/extra-notices.txt")}`,
    `${BAR}\nRUST CRATES\n${BAR}\n\n${rustNotices()}`,
  ];
  return parts.join("\n\n") + "\n";
}

const text = build();
if (process.argv.includes("--check")) {
  const current = existsSync(OUT) ? readFileSync(OUT, "utf8").replace(/\r\n/g, "\n") : "";
  if (current !== text) {
    console.error("THIRD-PARTY-NOTICES.txt is out of date: run `npm run notices`.");
    process.exit(1);
  }
  console.log("THIRD-PARTY-NOTICES.txt is up to date.");
} else {
  mkdirSync(dirname(OUT), { recursive: true });
  writeFileSync(OUT, text);
  console.log(`Wrote ${OUT} (${text.length} bytes).`);
}
