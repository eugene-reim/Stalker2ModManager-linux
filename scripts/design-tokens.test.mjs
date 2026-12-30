import test from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";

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

function snapshotTokens() {
  return [
    ...tokens.color.primitives,
    ...tokens.size.spacing,
    ...tokens.size.heights,
    ...tokens.size.radius,
    ...tokens.size.border,
    ...tokens.typography.families,
    ...tokens.typography.weights,
    ...tokens.typography.fontSize,
    ...tokens.typography.lineHeight,
    ...tokens.typography.letterSpacing,
  ];
}

test("styles.css @theme matches every token in design/tokens.json", () => {
  const all = snapshotTokens();
  assert.equal(all.length, 70, "design/tokens.json must contain the 70 Doop tokens");
  const declared = customProperties(themeBlock(styles));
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
  for (const role of tokens.typography.roles) {
    const className = roleClass(role.name);
    const props = declarations(classBlock(styles, className));
    const fontFamily = props.get("font-family") ?? "";
    assert.ok(
      fontFamily.includes(`var(${role.fontFamilyToken})`),
      `.${className} font-family must use var(${role.fontFamilyToken})`,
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
  assert.ok(
    (uiFont.get("font-family") ?? "").includes("var(--font-ui)"),
    ".font-ui must use var(--font-ui)",
  );
  const monoFont = declarations(classBlock(styles, "font-mono"));
  const monoFamily = monoFont.get("font-family") ?? "";
  assert.ok(monoFamily.includes("var(--font-mono)"), ".font-mono must use var(--font-mono)");
  assert.ok(
    monoFamily.includes("JetBrains Mono Variable"),
    ".font-mono must load the bundled JetBrains Mono Variable font",
  );
});

test("offline Inter and JetBrains Mono variable fonts are installed with Latin and Cyrillic subsets", () => {
  const deps = { ...pkg.dependencies, ...pkg.devDependencies };
  const fonts = [
    {
      name: "@fontsource-variable/inter",
      files: ["inter-latin-wght-normal.woff2", "inter-cyrillic-wght-normal.woff2"],
    },
    {
      name: "@fontsource-variable/jetbrains-mono",
      files: ["jetbrains-mono-latin-wght-normal.woff2", "jetbrains-mono-cyrillic-wght-normal.woff2"],
    },
  ];
  const lock = readFileSync("package-lock.json", "utf8");
  for (const font of fonts) {
    assert.ok(deps[font.name], `package.json must depend on ${font.name}`);
    const escaped = font.name.replace("/", "\\/");
    assert.match(
      main,
      new RegExp(`import\\s+["']${escaped}(?:\\/index\\.css)?["']`),
      `src/main.tsx must import ${font.name}`,
    );
    const cssPath = `node_modules/${font.name}/index.css`;
    assert.ok(existsSync(cssPath), `${font.name} CSS must be installed at ${cssPath}`);
    assert.ok(lock.includes(`node_modules/${font.name}`), `package-lock.json must include ${font.name}`);
    const fontCss = readFileSync(cssPath, "utf8");
    for (const file of font.files) {
      assert.ok(fontCss.includes(file), `${font.name} CSS must reference ${file}`);
      const fontFile = `node_modules/${font.name}/files/${file}`;
      assert.ok(existsSync(fontFile), `${font.name} must bundle ${file}`);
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
