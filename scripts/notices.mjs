// Builds THIRD-PARTY-NOTICES.txt, the licence notices that ship inside the app.
//
//   node scripts/notices.mjs          write src-tauri/resources/THIRD-PARTY-NOTICES.txt
//   node scripts/notices.mjs --check  fail if the committed file is out of date
//
// Parts: the icons (src/ui/icons-LICENSE.txt), the Geist fonts (OFL.txt), the npm
// packages that end up in the build (runtime `dependencies` and what they need, read
// from node_modules) and the Rust crates (`cargo about`, config in src-tauri/about.toml).
// Needs `npm ci` and cargo-about 0.9.3 (`cargo install cargo-about --locked --version
// 0.9.3 --features cli`). See the README, "Licence notices".
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const OUT = join(root, "src-tauri/resources/THIRD-PARTY-NOTICES.txt");
const BAR = "=".repeat(80);

const read = (p) => readFileSync(join(root, p), "utf8").replace(/\r\n/g, "\n").trim();

function npmPackages() {
  const rootPkg = JSON.parse(read("package.json"));
  const seen = new Map();
  const todo = Object.keys(rootPkg.dependencies ?? {}).map((n) => [n, root]);
  while (todo.length) {
    const [name, from] = todo.pop();
    // Node's own lookup: node_modules of the requiring package, then upwards.
    let dir = from;
    let pkgDir = null;
    for (;;) {
      const candidate = join(dir, "node_modules", name);
      if (existsSync(join(candidate, "package.json"))) {
        pkgDir = candidate;
        break;
      }
      const up = dirname(dir);
      if (up === dir) break;
      dir = up;
    }
    if (!pkgDir) {
      // Optional dependencies (e.g. platform builds) may be missing on this machine.
      if (from === root) throw new Error(`${name} is not installed: run npm ci`);
      continue;
    }
    const pkg = JSON.parse(readFileSync(join(pkgDir, "package.json"), "utf8"));
    const key = `${pkg.name}@${pkg.version}`;
    if (seen.has(key)) continue;
    const files = readdirSync(pkgDir).filter((f) => /^(licen[cs]e|copying|notice)/i.test(f));
    const text = files.map((f) => readFileSync(join(pkgDir, f), "utf8").replace(/\r\n/g, "\n").trim());
    const licence = typeof pkg.license === "string" ? pkg.license : pkg.license?.type;
    if (!licence) throw new Error(`${key} declares no licence`);
    if (!text.length) throw new Error(`${key} ships no licence file`);
    seen.set(key, { key, licence, text: text.join("\n\n") });
    const next = { ...pkg.dependencies, ...pkg.optionalDependencies };
    for (const dep of Object.keys(next)) todo.push([dep, pkgDir]);
  }
  return [...seen.values()].sort((a, b) => a.key.localeCompare(b.key));
}

function rustNotices() {
  const out = execFileSync("cargo", ["about", "generate", "about.hbs"], {
    cwd: join(root, "src-tauri"),
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
  return out.replace(/\r\n/g, "\n").trim();
}

function build() {
  const npm = npmPackages();
  const parts = [
    "ClueDiff bundles the third-party software below. Each part lists what it covers.",
    `${BAR}\nICONS (Lucide and Feather)\n${BAR}\n\n${read("src/ui/icons-LICENSE.txt")}`,
    `${BAR}\nFONTS (Geist and Geist Mono)\n${BAR}\n\n${read("src/assets/fonts/OFL.txt")}`,
    `${BAR}\nNPM PACKAGES (${npm.length})\n${BAR}`,
    ...npm.map((p) => `${p.key} (${p.licence})\n${"-".repeat(40)}\n${p.text}`),
    `${BAR}\nRUST CRATES\n${BAR}\n\n${rustNotices()}`,
  ];
  return parts.join("\n\n") + "\n";
}

const text = build();
if (process.argv.includes("--check")) {
  const current = existsSync(OUT) ? readFileSync(OUT, "utf8") : "";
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
