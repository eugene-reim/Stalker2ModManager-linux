import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
const locales = Object.fromEntries(
  ["en", "ru"].map((lang) => [lang, JSON.parse(read(`src/locales/${lang}.json`))]),
);
const removedLaunchMethodLocaleKeys = [
  "settings.launch.method",
  "settings.launch.methodHint",
  "settings.launch.proton",
];

test("locale hints describe VFS write routing and accepted prefix shapes", () => {
  for (const [lang, dict] of Object.entries(locales)) {
    for (const [key, value] of Object.entries(dict)) {
      if (!key.startsWith("settings.launch.") && key !== "overwrite.page.precedence") continue;
      assert.doesNotMatch(
        value,
        /logs (?:still )?go to the game folder|логи остаются в папке игры/i,
        `${lang} ${key} still sends VFS logs to the real game folder: ${value}`,
      );
    }
    for (const shape of ["drive_c", "pfx/drive_c"]) {
      assert.ok(
        dict["settings.launch.profilePrefixHint"].includes(shape),
        `${lang} profilePrefixHint must mention ${shape}`,
      );
    }
    assert.match(dict["overwrite.page.precedence"], /Overwrite/, `${lang} precedence`);
    assert.match(
      dict["overwrite.page.precedence"],
      lang === "ru" ? /исходник победившего мода/i : /winning mod source/i,
      `${lang} precedence active mod writes`,
    );
    assert.match(
      dict["overwrite.page.precedence"],
      lang === "ru" ? /базовой игры/i : /base-game-only/i,
      `${lang} precedence base copy-up`,
    );
    assert.match(
      dict["overwrite.page.precedence"],
      lang === "ru" ? /логи, дампы и кэш/i : /logs, dumps and shader cache/i,
      `${lang} precedence runtime output`,
    );
  }
});

test("VFS debug and done instructions no longer describe passthrough or copy-up-all writes", () => {
  const debug = read(".opencode/skills/s2mm-vfs-debug/SKILL.md");
  assert.doesNotMatch(debug, /Writes copy up into Overwrite/i);
  assert.doesNotMatch(debug, /passthrough patterns must include/i);
  assert.doesNotMatch(debug, /matched a passthrough pattern/i);
  assert.doesNotMatch(debug, /`\*\.log` and `\*\.dmp` bypass/i);
  assert.match(debug, /winning mod source/i);
  assert.match(debug, /base-game-only/i);
  assert.match(debug, /S2MM_VFS_PASSTHROUGH` is removed/i);

  const done = read(".opencode/skills/s2mm-done/SKILL.md");
  assert.doesNotMatch(done, /except passthrough logs/i);
  assert.match(done, /real game folder unchanged/i);
  assert.match(done, /captured\s+in Overwrite/i);
});

test("decision-17 records the #69 amendment without rewriting history", () => {
  const decision = read("docs/decisions/decision-17 - Steam-first launcher direction.md");
  assert.match(decision, /Preserve existing GOG\/Lutris compatibility and the current Steam fallback/);
  assert.match(decision, /#69/);
  assert.match(decision, /decision-7/);
});

test("BEHAVIOR and decisions record VFS tools, the 32-bit shim and s2mm vfs run", () => {
  const behavior = read("docs/BEHAVIOR.md");
  assert.match(behavior, /s2mm vfs run \[--dry-run\] -- <program> \[args\.\.\.\]/);
  assert.match(behavior, /Tool runs\s+use the full VFS lifecycle/);
  assert.doesNotMatch(behavior, /Steam Proton tool launching is not implemented yet/);
  assert.doesNotMatch(behavior, /mode off, and external tools/);

  const decision7 = read(
    "docs/decisions/decision-7 - VFS-per-process-LD_PRELOAD-over-Overwrite-merged-farm-real-folder.md",
  );
  assert.match(decision7, /Amendment #59/);
  assert.match(decision7, /s2mm-vfs32\.so/);
  assert.match(decision7, /farm\|launch\|run\|session\|finish/);
  assert.match(
    decision7,
    /\.sh` external tools preload both paths/,
    "decision-7 must distinguish .sh tool preload from s2mm vfs run",
  );
  assert.doesNotMatch(decision7, /native host commands preload only/);
  assert.match(decision7, /Amendment #105/);
  assert.match(decision7, /VFS is the only launch mode/);
  assert.match(
    decision7,
    /supersedes[^\n]*#81 `vfsStaging` setting clause/,
    "decision-7 Amendment #105 must supersede the #81 vfsStaging clause",
  );
  assert.match(
    behavior,
    /recover -> launch -> watch -> finish/,
    "BEHAVIOR must document the VFS-only lifecycle",
  );
  assert.doesNotMatch(behavior, /vfsStaging/, "BEHAVIOR must not mention the removed VFS mode setting");
  assert.doesNotMatch(
    behavior,
    /recover -> apply|deployment\.json|deploys into the game folder/,
    "BEHAVIOR must not keep the legacy non-VFS apply path",
  );
  assert.match(
    behavior,
    /s2mm vfs\s+finish` recovers a pending run or stale staging lock/,
    "BEHAVIOR must document vfs finish recovery",
  );
  assert.match(
    behavior,
    /s2mm staging` were\s+removed/,
    "BEHAVIOR must document the removed legacy CLI commands",
  );
  assert.match(
    behavior,
    /virtual working directory inside the game folder/,
    "BEHAVIOR must qualify the working-directory fallback",
  );

  const decision14 = read("docs/decisions/decision-14 - Launch-from-an-S2MM-profile-through-umu.md");
  assert.match(decision14, /#59/);
  assert.match(decision14, /s2mm vfs run/);
  assert.doesNotMatch(decision14, /Launch and Apply/, "decision-14 must describe Launch only");

  const changelog = read("CHANGELOG.md");
  assert.match(changelog, /s2mm vfs run/);
  assert.match(changelog, /VFS is the only launch mode/);
});

test("public docs and game-test skill describe VFS-only launch without legacy deploy wording", () => {
  for (const path of [
    "README.md",
    "docs/nexus-description.bbcode",
    "docs/nexus-description-v2.bbcode",
    ".opencode/skills/s2mm-game-test/SKILL.md",
  ]) {
    const text = read(path);
    assert.doesNotMatch(text, /vfsStaging/, `${path} must not mention the removed VFS mode setting`);
    assert.match(
      text,
      /VFS is the only launch mode|mandatory VFS/i,
      `${path} must describe VFS as the only or mandatory launch mode`,
    );
    assert.doesNotMatch(
      text,
      /legacy non-VFS|non-VFS staged runs|\bdeploys?\b|restores?\s+originals?|warns after game updates/i,
      `${path} must not describe legacy deploy, restore or update-warning behavior`,
    );
  }
  const agents = read("AGENTS.md");
  assert.equal(
    agents.includes("Preserve legacy launch"),
    false,
    "AGENTS must not preserve the removed legacy launch",
  );
  const game = read(".opencode/skills/s2mm-game-test/SKILL.md");
  assert.match(game, /Steam fallback/);
  assert.match(game, /Lutris VFS acceptance path/);
});

test("launch method setting is removed from types, settings UI, devMock and locales", () => {
  const types = read("src/types.ts");
  assert.equal(types.includes("LaunchMethod"), false, "types must not define LaunchMethod");
  assert.equal(types.includes("launchMethod"), false, "Settings must not define launchMethod");
  const page = read("src/pages/SettingsPage.tsx");
  assert.equal(page.includes("launchMethod"), false, "Settings UI must not read or save launchMethod");
  assert.equal(page.includes("settings.launch.method"), false, "Settings UI must not render the launch method row");
  assert.equal(page.includes("settings.launch.proton"), false, "Settings UI must not render the Proton method option");
  assert.equal(page.includes("settings.launch.steam"), false, "Steam launch label must be removed");
  assert.equal(page.includes('value: "steam"'), false, "Steam launch option must be removed");
  assert.equal(page.includes("useSteam"), false, "Steam launch dispatch branch must be removed");
  const mock = read("src/devMock.ts");
  assert.equal(mock.includes("launchMethod"), false, "devMock must not set or read launchMethod");
  for (const [lang, dict] of Object.entries(locales)) {
    for (const key of removedLaunchMethodLocaleKeys) {
      assert.equal(key in dict, false, `${lang} still has ${key}`);
    }
  }
});

test("vfsStaging and the VFS mode toggle are removed from settings, types and locales", () => {
  const types = read("src/types.ts");
  assert.equal(types.includes("vfsStaging"), false, "Settings type must not define vfsStaging");
  const mock = read("src/devMock.ts");
  assert.equal(mock.includes("vfsStaging"), false, "devMock must not set vfsStaging");
  const page = read("src/pages/SettingsPage.tsx");
  assert.equal(page.includes("vfsStaging"), false, "Settings UI must not reference vfsStaging");
  assert.equal(page.includes("settings.launch.vfs"), false, "Settings UI must not render the VFS mode row");
  assert.equal(page.includes("steamPlatform"), false, "Settings UI must not keep the dead steamPlatform variable");
  for (const [lang, dict] of Object.entries(locales)) {
    assert.equal("settings.launch.vfs" in dict, false, `${lang} still has settings.launch.vfs`);
    assert.equal("settings.launch.vfsHint" in dict, false, `${lang} still has settings.launch.vfsHint`);
    for (const key of removedLaunchMethodLocaleKeys) {
      assert.equal(key in dict, false, `${lang} still has ${key}`);
    }
    for (const key of [
      "settings.launch.profileExe",
      "settings.launch.profilePrefix",
      "settings.launch.profileRunner",
      "settings.launch.lutrisGame",
      "settings.launch.args",
    ]) {
      assert.equal(typeof dict[key], "string", `${lang} must keep ${key}`);
    }
  }
});

test("legacy deployment settings and Apply-era state are removed from types, API and mock data", () => {
  const types = read("src/types.ts");
  for (const field of ["useHardlinks", "pending", "appliedAt", "deployedFiles", "gameUpdated"]) {
    assert.equal(types.includes(field), false, `Settings/AppState must not define ${field}`);
  }
  const api = read("src/api.ts");
  assert.equal(api.includes('invoke<AppState>("purge")'), false, "api must not expose purge");
  const mock = read("src/devMock.ts");
  assert.equal(mock.includes("useHardlinks"), false, "devMock must not set useHardlinks");
  assert.equal(mock.includes('case "apply"'), false, "devMock must not handle apply");
  for (const field of ["pending:", "appliedAt:", "deployedFiles:", "gameUpdated:"]) {
    assert.equal(mock.includes(field), false, `devMock must not set ${field}`);
  }
  const settings = read("src/pages/SettingsPage.tsx");
  assert.equal(settings.includes("settings.install.hardlinks"), false, "Settings must not render the hardlinks toggle");
  assert.equal(settings.includes("useHardlinks"), false, "Settings must not read useHardlinks");
  const mods = read("src/pages/ModsPage.tsx");
  assert.equal(mods.includes("state.gameUpdated"), false, "ModsPage must not render the gameUpdated banner");
  assert.equal(mods.includes("mods.banner.gameUpdated"), false, "ModsPage must not reference gameUpdated copy");
  const detail = read("src/pages/ModDetail.tsx");
  assert.equal(detail.includes("savedApply"), false, "ModDetail must not use savedApply copy");
  assert.equal(detail.includes("s.pending"), false, "ModDetail must not branch on pending");
  const shell = read("src/components/Shell.tsx");
  assert.equal(shell.includes("shell.topbar.applyAnyway"), false, "Shell must not use the Apply-era conflict label");
  assert.ok(
    shell.includes("shell.topbar.dllConflictContinue"),
    "Shell must use the renamed DLL conflict confirmation label",
  );
  for (const [lang, dict] of Object.entries(locales)) {
    for (const key of [
      "settings.install.hardlinks",
      "settings.install.hardlinksHint",
      "mods.config.savedApply",
      "mods.banner.gameUpdated",
      "shell.topbar.applyAnyway",
    ]) {
      assert.equal(key in dict, false, `${lang} still has ${key}`);
    }
    assert.equal(typeof dict["shell.topbar.dllConflictContinue"], "string", `${lang} missing dllConflictContinue`);
    for (const [key, value] of Object.entries(dict)) {
      assert.doesNotMatch(
        value,
        /click\s*[“"]?apply|нажмите\s+«применить»/i,
        `${lang} ${key} still tells the user to click Apply: ${value}`,
      );
      assert.doesNotMatch(
        value,
        /applied to the game|применяются к игре|применения в игре/i,
        `${lang} ${key} still describes a physical apply: ${value}`,
      );
    }
    assert.match(dict["shell.topbar.stopConfirm"], /VFS|Overwrite/i, `${lang} stopConfirm must describe VFS finish`);
    assert.doesNotMatch(
      dict["shell.topbar.stopConfirm"],
      /restore the game folder|восстановит папку игры/i,
      `${lang} stopConfirm must not claim to restore the game folder`,
    );
    assert.doesNotMatch(
      dict["mods.banner.duplicate"],
      /deployed to ~mods|развёртыв/i,
      `${lang} duplicate banner must not claim physical deployment`,
    );
    assert.doesNotMatch(
      dict["settings.data.libraryHint"],
      /backups|резервн/i,
      `${lang} libraryHint must not mention legacy backups`,
    );
  }
});

test("launch locales do not expose or describe Steam-client dispatch", () => {
  for (const [lang, dict] of Object.entries(locales)) {
    assert.equal("settings.launch.steam" in dict, false, `${lang} still has settings.launch.steam`);
    for (const [key, value] of Object.entries(dict)) {
      if (!key.startsWith("settings.launch.") || typeof value !== "string") continue;
      assert.doesNotMatch(
        value,
        /(?:via|through|через)\s+Steam\b|uses Steam\b|launches? Steam\b|outside Steam\b|вне Steam\b/i,
        `${lang} ${key} still implies Steam-client launch: ${value}`,
      );
    }
  }
});

test("tool Stop confirmation uses VFS-only wording without game-folder restore claims", () => {
  const shell = read("src/components/Shell.tsx");
  assert.match(
    shell,
    /runState\.kind === "owned" && runState\.runKind === "tool"/,
    "Shell Stop confirmation must branch for tool runs",
  );
  assert.ok(
    shell.includes("shell.topbar.stopConfirmTool"),
    "Shell must use the tool-specific Stop confirmation",
  );
  assert.ok(
    shell.includes("shell.topbar.stopWarningTool"),
    "Shell must use the tool-specific Stop warning",
  );
  for (const [lang, dict] of Object.entries(locales)) {
    const confirm = dict["shell.topbar.stopConfirmTool"];
    const warning = dict["shell.topbar.stopWarningTool"];
    assert.equal(typeof confirm, "string", `${lang} missing stopConfirmTool`);
    assert.equal(typeof warning, "string", `${lang} missing stopWarningTool`);
    assert.match(confirm, /\{label\}/, `${lang} stopConfirmTool must keep the label placeholder`);
    assert.doesNotMatch(
      confirm,
      /restore the game folder|восстановит папку игры/i,
      `${lang} tool Stop confirmation must not claim to restore the game folder: ${confirm}`,
    );
    assert.doesNotMatch(
      warning,
      /ask on the next start whether to load mods|спросит, загружать ли моды/i,
      `${lang} tool Stop warning must not claim the game will ask about mods: ${warning}`,
    );
  }
});

test("VFS debug skill documents both shims and the dual-preload wrong-ELF warning", () => {
  const debug = read(".opencode/skills/s2mm-vfs-debug/SKILL.md");
  assert.ok(debug.includes("<data>/vfs/s2mm-vfs.so"), "debug skill must list the 64-bit shim");
  assert.ok(debug.includes("<data>/vfs/s2mm-vfs32.so"), "debug skill must list the 32-bit shim");
  assert.match(
    debug,
    /both[^\n]*(?:preload|s2mm-vfs32\.so)[^\n]*(?:shim|class)|preload both/i,
    "debug skill must explain the intentional dual preload",
  );
  assert.match(
    debug,
    /`s2mm vfs run`\s+preloads only the 64-bit\s+host shim/i,
    "debug skill must note the s2mm vfs run host-shim exception",
  );
  assert.match(
    debug,
    /`wrong ELF class`[^\n]*(?:harmless|expected)[^\n]*|`wrong ELF class`[\s\S]{0,120}harmless/,
    "debug skill must describe wrong ELF class as harmless for dual preload",
  );
});

test("docs and skills describe the shared root layout, migration and logical paths", () => {
  const decision7 = read(
    "docs/decisions/decision-7 - VFS-per-process-LD_PRELOAD-over-Overwrite-merged-farm-real-folder.md",
  );
  assert.match(decision7, /Amendment #115/);
  assert.match(decision7, /S2MM_VFS_UPPER_ROOTS/);
  assert.match(decision7, /\.s2mm-layout/);
  assert.match(decision7, /GameRoot/);
  assert.match(decision7, /\.s2mm-whiteout/);
  assert.match(decision7, /root-layout/i);
  assert.match(decision7, /migrat/i);
  assert.match(decision7, /relative to the mod's `files\/` directory/);
  assert.match(decision7, /root-prefixed for root-layout mods/);

  const behavior = read("docs/BEHAVIOR.md");
  assert.match(behavior, /S2MM_VFS_UPPER_ROOTS/);
  assert.match(behavior, /<overwrite>\/<root>\/<rel>/);
  assert.match(behavior, /\.s2mm-layout/);
  assert.match(behavior, /\.s2mm-whiteout[\s\S]{0,80}game-relative/);
  assert.match(behavior, /s2mm overwrite list/);
  assert.match(behavior, /s2mm overwrite sync/);
  assert.match(behavior, /s2mm overwrite create-mod/);
  assert.match(behavior, /rootLayout/);
  assert.match(behavior, /migrat/i);
  assert.match(behavior, /\{modId, source\}/);
  assert.match(behavior, /root-prefixed for root-layout mods/);
  assert.doesNotMatch(behavior, /UI, plan and CLI paths remain/);
  assert.doesNotMatch(behavior, /<data>\/overwrite\/Stalker2\//);
  assert.doesNotMatch(behavior, /vfsStaging/);

  const debug = read(".opencode/skills/s2mm-vfs-debug/SKILL.md");
  assert.match(debug, /S2MM_VFS_UPPER_ROOTS/);
  assert.match(debug, /\.s2mm-layout/);
  assert.match(debug, /\.s2mm-whiteout\/<full game-relative path>/);
  assert.match(debug, /s2mm overwrite sync/);
  assert.match(debug, /rootLayout/);
  assert.match(debug, /migrat/i);
  assert.match(debug, /origins/);
  assert.match(debug, /\{modId, source\}/);
  assert.match(debug, /absolute Overwrite root path/);
  assert.match(debug, /upperBefore/);
  assert.match(debug, /root-prefixed/);

  const game = read(".opencode/skills/s2mm-game-test/SKILL.md");
  assert.match(game, /\.s2mm-layout/);
  assert.match(game, /Win64\/UE4SS\.log/);
  assert.match(game, /Win64\/vkd3d-proton\.cache\.write/);
  assert.match(game, /root-keyed/);
  assert.match(game, /absolute Overwrite root path/);
  assert.match(game, /\{modId, source\}/);
  assert.match(game, /upperBefore/);
  assert.doesNotMatch(game, /VFS session fields use logical/);
  assert.doesNotMatch(game, /<data>\/overwrite\/Stalker2\//);

  const done = read(".opencode/skills/s2mm-done/SKILL.md");
  assert.match(done, /S2MM_VFS_UPPER_ROOTS/);
  assert.match(done, /\.s2mm-layout/);
  assert.match(done, /root-layout/i);
  assert.match(done, /overwrite\/<root>\/<rel>/);
  assert.match(done, /root-prefixed/);
  assert.doesNotMatch(done, /UI\/CLI\/plan\s+display logical paths/);

  const readme = read("README.md");
  assert.match(readme, /root folders \(`~mods`, `Win64`, `GameRoot`\)/);
  assert.match(readme, /root-prefixed/);
  const changelog = read("CHANGELOG.md");
  assert.match(changelog, /#115/);
  assert.match(changelog, /S2MM_VFS_UPPER_ROOTS/);
  assert.match(changelog, /root-prefixed/);
});
