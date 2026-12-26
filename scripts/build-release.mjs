// Local release build: RPM + AppImage on Fedora, .deb + AppImage elsewhere,
// without local paths embedded in the binary.
//   npm run release
// Output goes to ./release/.
import { execSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join, resolve } from "node:path";
import { findBundle, releaseTargets } from "./release-files.mjs";

const root = resolve(import.meta.dirname, "..");
const version = JSON.parse(readFileSync(join(root, "src-tauri/tauri.conf.json"), "utf8")).version;

function osReleaseId() {
  try {
    const match = /^ID=(.*)$/m.exec(readFileSync("/etc/os-release", "utf8"));
    return match ? match[1].trim().replace(/^"|"$/g, "") : "";
  } catch {
    return "";
  }
}

const targets = releaseTargets(osReleaseId());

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
run(`npx tauri build --bundles ${targets.join(",")}`);

const out = join(root, "release");
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });
const bundle = join(root, "src-tauri/target/release/bundle");

if (targets.includes("deb")) {
  copyFileSync(findBundle(join(bundle, "deb"), version, ".deb"), join(out, `S2MM_${version}_amd64.deb`));
}
if (targets.includes("rpm")) {
  copyFileSync(findBundle(join(bundle, "rpm"), version, ".rpm"), join(out, `S2MM_${version}_x86_64.rpm`));
}
if (targets.includes("appimage")) {
  copyFileSync(findBundle(join(bundle, "appimage"), version, ".AppImage"), join(out, `S2MM_${version}_amd64.AppImage`));
}

const sums = readdirSync(out)
  .sort()
  .map((name) => {
    const digest = createHash("sha256").update(readFileSync(join(out, name))).digest("hex");
    return `${digest}  ${name}`;
  })
  .join("\n");
writeFileSync(join(out, "SHA256SUMS.txt"), `${sums}\n`);

console.log(`\nPackages in ${out}`);
