import { existsSync, readdirSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const WINDOWS_CHROME_PATHS = [
  "C:/Program Files/Google/Chrome/Application/chrome.exe",
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
];
const SYSTEM_CHROME_PATHS = [
  "/usr/bin/google-chrome",
  "/usr/bin/google-chrome-stable",
  "/usr/bin/chromium",
  "/usr/bin/chromium-browser",
  "/snap/bin/chromium",
];
const SYSTEM_FIREFOX_PATHS = ["/usr/bin/firefox", "/usr/bin/firefox-esr", "/snap/bin/firefox"];
const CACHE_ARCH_DIRS = ["chrome-linux64", "chrome-linux"];

export function findBrowser(options = {}) {
  const {
    env = process.env,
    home = homedir(),
    platform = process.platform,
    exists = existsSync,
    readDir = readdirSync,
  } = options;

  if (env.CHROME_PATH) {
    return { browser: "chrome", executablePath: env.CHROME_PATH };
  }

  const chromeCandidates =
    platform === "win32" ? [...WINDOWS_CHROME_PATHS, ...SYSTEM_CHROME_PATHS] : SYSTEM_CHROME_PATHS;
  const chrome = chromeCandidates.find((candidate) => exists(candidate));
  if (chrome) return { browser: "chrome", executablePath: chrome };

  const firefox = SYSTEM_FIREFOX_PATHS.find((candidate) => exists(candidate));
  if (firefox) return { browser: "firefox", executablePath: firefox };

  const puppeteerChrome = findCachedChrome(join(home, ".cache", "puppeteer", "chrome"), exists, readDir);
  if (puppeteerChrome) return { browser: "chrome", executablePath: puppeteerChrome };

  const playwrightChrome = findCachedChrome(
    join(home, ".cache", "ms-playwright"),
    exists,
    readDir,
    (name) => name.startsWith("chromium-"),
  );
  if (playwrightChrome) return { browser: "chrome", executablePath: playwrightChrome };

  return undefined;
}

function findCachedChrome(base, exists, readDir, include = () => true) {
  const versions = listEntries(base, readDir).filter(include).sort(newestFirst);
  for (const version of versions) {
    for (const arch of CACHE_ARCH_DIRS) {
      const candidate = join(base, version, arch, "chrome");
      if (exists(candidate)) return candidate;
    }
  }
  return undefined;
}

function listEntries(dir, readDir) {
  try {
    return readDir(dir);
  } catch {
    return [];
  }
}

function newestFirst(a, b) {
  const ordered = naturalCompare(b, a);
  if (ordered !== 0) return ordered;
  return a < b ? 1 : a > b ? -1 : 0;
}

function naturalCompare(a, b) {
  const left = a.match(/\d+|\D+/g) ?? [];
  const right = b.match(/\d+|\D+/g) ?? [];
  const length = Math.max(left.length, right.length);
  for (let i = 0; i < length; i++) {
    const x = left[i];
    const y = right[i];
    if (x === undefined) return -1;
    if (y === undefined) return 1;
    if (/^\d+$/.test(x) && /^\d+$/.test(y)) {
      const lhs = x.replace(/^0+(?=\d)/, "");
      const rhs = y.replace(/^0+(?=\d)/, "");
      if (lhs.length !== rhs.length) return lhs.length - rhs.length;
      if (lhs !== rhs) return lhs < rhs ? -1 : 1;
    } else if (x !== y) {
      return x < y ? -1 : 1;
    }
  }
  return 0;
}
