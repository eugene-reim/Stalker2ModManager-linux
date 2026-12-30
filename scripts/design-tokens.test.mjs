import test from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";

const tokens = JSON.parse(readFileSync("design/tokens.json", "utf8"));
const styles = readFileSync("src/styles.css", "utf8");
const pkg = JSON.parse(readFileSync("package.json", "utf8"));
const main = readFileSync("src/main.tsx", "utf8");

function themeBlock(css) {
  const match = css.match(/@theme(?:\s+[a-z]+)?\s*\{([\s\S]*?)\n\}/);
  assert.ok(match, "src/styles.css must define an @theme block");
  return match[1];
}

function customProperties(block) {
  const result = new Map();
  for (const match of block.matchAll(/(--[a-z0-9-]+)\s*:\s*([^;]+);/gi)) {
    const name = match[1];
    const value = match[2].trim();
    assert.ok(!result.has(name), `duplicate token declaration ${name}`);
    result.set(name, value);
  }
  return result;
}

function declarations(block) {
  const result = new Map();
  for (const match of block.matchAll(/([a-z-]+)\s*:\s*([^;]+);/gi)) {
    result.set(match[1].toLowerCase(), match[2].trim());
  }
  return result;
}

function classBlock(css, className) {
  const match = css.match(new RegExp(`\\.${className}\\s*\\{([^}]*)\\}`));
  assert.ok(match, `src/styles.css must define .${className}`);
  return match[1];
}

function layerBlock(css, layerName) {
  const start = css.indexOf(`@layer ${layerName} {`);
  assert.ok(start !== -1, `src/styles.css must define @layer ${layerName}`);
  const open = css.indexOf("{", start);
  let depth = 0;
  for (let index = open; index < css.length; index += 1) {
    if (css[index] === "{") depth += 1;
    else if (css[index] === "}") {
      depth -= 1;
      if (depth === 0) return css.slice(open + 1, index);
    }
  }
  assert.fail(`@layer ${layerName} block must be closed`);
}

function bodyBlock(css) {
  const match = css.match(/(?:^|\n)body\s*\{([^}]*)\}/);
  assert.ok(match, "src/styles.css must define a body rule");
  return match[1];
}

function roleClass(roleName) {
  const slug = roleName
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return `type-${slug}`;
}

function snapshotTokenArrays() {
  return [
    tokens.color.primitives,
    tokens.size.spacing,
    tokens.size.heights,
    tokens.size.radius,
    tokens.size.border,
    tokens.typography.families,
    tokens.typography.weights,
    tokens.typography.fontSize,
    tokens.typography.lineHeight,
    tokens.typography.letterSpacing,
  ];
}

function snapshotTokens() {
  return snapshotTokenArrays().flat();
}

function collectTokenEntries(node, entries = []) {
  if (Array.isArray(node)) {
    for (const item of node) collectTokenEntries(item, entries);
  } else if (node && typeof node === "object") {
    if (typeof node.name === "string" && Object.prototype.hasOwnProperty.call(node, "value")) {
      entries.push({ name: node.name, value: node.value });
    }
    for (const child of Object.values(node)) collectTokenEntries(child, entries);
  }
  return entries;
}

function unicodeRangeCovers(range, codepoint) {
  for (const part of range.split(",")) {
    const cleaned = part.trim().replace(/^U\+/i, "");
    if (!cleaned) continue;
    const [startHex, endHex] = cleaned.split("-");
    const start = Number.parseInt(startHex, 16);
    if (Number.isNaN(start)) continue;
    const end = endHex ? Number.parseInt(endHex, 16) : start;
    if (Number.isNaN(end)) continue;
    if (codepoint >= start && codepoint <= end) return true;
  }
  return false;
}

const BUNDLED_FAMILIES = {
  "--font-ui": "Inter Variable",
  "--font-mono": "JetBrains Mono Variable",
};

test("styles.css @theme matches every token in design/tokens.json", () => {
  const all = snapshotTokens();
  const byName = (first, second) => first.name.localeCompare(second.name);
  assert.deepEqual(
    all
      .map(({ name, value }) => ({ name, value }))
      .sort(byName),
    collectTokenEntries(tokens).sort(byName),
    "snapshot token arrays must cover every exported token group in design/tokens.json",
  );
  assert.equal(
    new Set(all.map((token) => token.name)).size,
    all.length,
    "design/tokens.json token names must be unique",
  );
  const declared = customProperties(themeBlock(styles));
  assert.deepEqual(
    [...declared.keys()].sort(),
    all.map((token) => token.name).sort(),
    "src/styles.css @theme must declare exactly the snapshot token names",
  );
  for (const token of all) {
    assert.ok(declared.has(token.name), `src/styles.css @theme must define ${token.name}`);
    assert.equal(
      declared.get(token.name),
      token.value,
      `${token.name} must match design/tokens.json verbatim`,
    );
  }
  for (const [group, roles] of Object.entries(tokens.color.semantic)) {
    for (const [role, tokenName] of Object.entries(roles)) {
      assert.ok(declared.has(tokenName), `color.semantic.${group}.${role} must resolve to ${tokenName}`);
    }
  }
});

test("typography role classes match design/tokens.json roles", () => {
  const components = layerBlock(styles, "components");
  for (const role of tokens.typography.roles) {
    const className = roleClass(role.name);
    assert.equal(
      (styles.match(new RegExp(`\\.${className}(?![\\w-])`, "g")) ?? []).length,
      1,
      `.${className} must be defined once inside @layer components`,
    );
    const props = declarations(classBlock(components, className));
    const fontFamily = props.get("font-family") ?? "";
    assert.ok(
      fontFamily.includes(`var(${role.fontFamilyToken})`),
      `.${className} font-family must use var(${role.fontFamilyToken})`,
    );
    const bundledFamily = BUNDLED_FAMILIES[role.fontFamilyToken];
    assert.ok(bundledFamily, `${role.name} must map to a bundled font family`);
    assert.ok(
      fontFamily.includes(`"${bundledFamily}"`) || fontFamily.includes(`'${bundledFamily}'`),
      `.${className} font-family must load the bundled family ${bundledFamily}`,
    );
    assert.equal(
      props.get("font-weight"),
      `var(${role.fontWeightToken})`,
      `.${className} font-weight must use var(${role.fontWeightToken})`,
    );
    assert.equal(
      props.get("font-size"),
      `var(${role.fontSizeToken})`,
      `.${className} font-size must use var(${role.fontSizeToken})`,
    );
    assert.equal(
      props.get("line-height"),
      `var(${role.lineHeightToken})`,
      `.${className} line-height must use var(${role.lineHeightToken})`,
    );
    if (role.letterSpacingToken) {
      assert.equal(
        props.get("letter-spacing"),
        `var(${role.letterSpacingToken})`,
        `.${className} letter-spacing must use var(${role.letterSpacingToken})`,
      );
    } else {
      assert.equal(props.get("letter-spacing"), "0", `.${className} letter-spacing must be 0`);
    }
  }
});

test("base typography uses the bundled Inter and JetBrains Mono stacks", () => {
  const body = declarations(bodyBlock(styles));
  assert.ok(
    (body.get("font-family") ?? "").includes("var(--font-ui)"),
    "body font-family must use var(--font-ui)",
  );
  assert.ok(
    (body.get("font-family") ?? "").includes("Inter Variable"),
    "body font-family must load the bundled Inter Variable font",
  );
  const uiFont = declarations(classBlock(styles, "font-ui"));
  const uiFamily = uiFont.get("font-family") ?? "";
  assert.ok(uiFamily.includes("var(--font-ui)"), ".font-ui must use var(--font-ui)");
  assert.ok(
    uiFamily.includes("Inter Variable"),
    ".font-ui must load the bundled Inter Variable font",
  );
  const monoFont = declarations(classBlock(styles, "font-mono"));
  const monoFamily = monoFont.get("font-family") ?? "";
  assert.ok(monoFamily.includes("var(--font-mono)"), ".font-mono must use var(--font-mono)");
  assert.ok(
    monoFamily.includes("JetBrains Mono Variable"),
    ".font-mono must load the bundled JetBrains Mono Variable font",
  );
});

const requireFromTest = createRequire(import.meta.url);

test("offline Inter and JetBrains Mono variable fonts are installed with Latin and Cyrillic subsets", () => {
  const deps = { ...pkg.dependencies, ...pkg.devDependencies };
  const fonts = [
    { name: "@fontsource-variable/inter", family: "Inter Variable" },
    { name: "@fontsource-variable/jetbrains-mono", family: "JetBrains Mono Variable" },
  ];
  const lock = readFileSync("package-lock.json", "utf8");
  for (const font of fonts) {
    assert.ok(deps[font.name], `package.json must depend on ${font.name}`);
    const packageJsonPath = requireFromTest.resolve(`${font.name}/package.json`);
    const packageDir = dirname(packageJsonPath);
    const fontPackage = JSON.parse(readFileSync(packageJsonPath, "utf8"));
    const entry = (fontPackage.main ?? "index.css").replace(/^\.\//, "");
    const escapedName = font.name.replace("/", "\\/");
    const escapedEntry = entry.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    assert.match(
      main,
      new RegExp(`import\\s+["']${escapedName}(?:\\/${escapedEntry})?["']`),
      `src/main.tsx must import ${font.name}`,
    );
    assert.ok(lock.includes(`node_modules/${font.name}`), `package-lock.json must include ${font.name}`);
    const cssPath = join(packageDir, entry);
    assert.ok(existsSync(cssPath), `${font.name} CSS entry must be installed at ${cssPath}`);
    const fontCss = readFileSync(cssPath, "utf8");
    const faces = [...fontCss.matchAll(/@font-face\s*\{([^}]*)\}/g)].map((match) => match[1]);
    assert.ok(faces.length > 0, `${font.name} CSS must declare @font-face rules`);
    const covers = (face, codepoint) => {
      const range = face.match(/unicode-range\s*:\s*([^;]+);/i)?.[1] ?? "";
      return unicodeRangeCovers(range, codepoint);
    };
    assert.ok(
      faces.some((face) => covers(face, 0x41)),
      `${font.name} must include a Latin @font-face subset`,
    );
    assert.ok(
      faces.some((face) => covers(face, 0x410)),
      `${font.name} must include a Cyrillic @font-face subset`,
    );
    for (const face of faces) {
      const family = (face.match(/font-family\s*:\s*([^;]+);/i)?.[1] ?? "")
        .replace(/['"]/g, "")
        .trim();
      assert.equal(family, font.family, `${font.name} @font-face font-family must be ${font.family}`);
      for (const urlMatch of face.matchAll(/url\(\s*["']?([^"')]+)["']?\s*\)/g)) {
        const asset = resolve(dirname(cssPath), urlMatch[1]);
        assert.ok(existsSync(asset), `${font.name} must bundle ${urlMatch[1]}`);
      }
    }
  }
  for (const removed of [
    "@fontsource/barlow-condensed",
    "@fontsource/roboto-condensed",
    "@fontsource/ibm-plex-mono",
  ]) {
    assert.ok(!(removed in deps), `package.json must not depend on ${removed}`);
    assert.ok(!lock.includes(`node_modules/${removed}`), `package-lock.json must not include ${removed}`);
  }
  assert.doesNotMatch(
    main,
    /@fontsource\/(?:barlow-condensed|roboto-condensed|ibm-plex-mono)/,
    "src/main.tsx must not import legacy font packages",
  );
});
