// Local release build: .deb + AppImage, without local paths embedded in the binary.
//   npm run release
// Output goes to ./release/.
import { execSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join, resolve } from "node:path";
import { findBundle } from "./release-files.mjs";

const root = resolve(import.meta.dirname, "..");
const version = JSON.parse(readFileSync(join(root, "src-tauri/tauri.conf.json"), "utf8")).version;

// Rust embeds source paths (e.g. ~/.cargo/registry/...) for panic messages; map them away.
const remaps = [
  `--remap-path-prefix=${homedir()}=~`,
  `--remap-path-prefix=${root}=s2mm`,
];
// Native compression libraries also embed __FILE__ in debug assertions. Rust's
// path remapping does not cover C/C++; use normal release-mode assertions there.
const env = {
  ...process.env,
  RUSTFLAGS: [process.env.RUSTFLAGS, ...remaps].filter(Boolean).join(" "),
  CFLAGS: [process.env.CFLAGS, "-DNDEBUG"].filter(Boolean).join(" "),
  CXXFLAGS: [process.env.CXXFLAGS, "-DNDEBUG"].filter(Boolean).join(" "),
};

const run = (cmd) => execSync(cmd, { cwd: root, stdio: "inherit", env });

run("node scripts/third-party-notices.mjs");
run("npx tauri build --bundles deb,appimage");

const out = join(root, "release");
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
const bundle = join(root, "src-tauri/target/release/bundle");

copyFileSync(findBundle(join(bundle, "deb"), version, ".deb"), join(out, `S2MM_${version}_amd64.deb`));
copyFileSync(findBundle(join(bundle, "appimage"), version, ".AppImage"), join(out, `S2MM_${version}_amd64.AppImage`));

const sums = readdirSync(out)
  .sort()
  .map((name) => {
    const digest = createHash("sha256").update(readFileSync(join(out, name))).digest("hex");
    return `${digest}  ${name}`;
  })
  .join("\n");
writeFileSync(join(out, "SHA256SUMS.txt"), `${sums}\n`);

console.log(`\nPackages in ${out}`);
