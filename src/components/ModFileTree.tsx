import { useMemo, useState, type ReactNode } from "react";
import { ChevronRight, Folder, FolderOpen, Pencil } from "lucide-react";
import { Badge, Checkbox, IconButton, formatBytes, kindLabel } from "./ui";
import { t } from "../i18n";
import type { ModDetails } from "../types";

type FileEntry = ModDetails["files"][number];

/** One directory in the logical-path trie. Aggregates are filled in after building. */
interface DirNode<F> {
  name: string;
  /** Normalized path used as the expansion-state key; empty for the synthetic root. */
  path: string;
  children: Map<string, DirNode<F>>;
  files: F[];
  sortedDirs: DirNode<F>[];
  sortedFiles: F[];
  total: number;
  excludedCount: number;
  size: number;
  /** Logical paths of this folder and every descendant, used for folder toggles. */
  logicals: string[];
}

function createDir<F>(name: string, path: string): DirNode<F> {
  return {
    name,
    path,
    children: new Map(),
    files: [],
    sortedDirs: [],
    sortedFiles: [],
    total: 0,
    excludedCount: 0,
    size: 0,
    logicals: [],
  };
}

/** Splits on both separators, dropping empty segments and "." components. */
function splitPath(value: string): string[] {
  return value.split(/[\\/]+/).filter((part) => part.length > 0 && part !== ".");
}

function compareNames(a: string, b: string): number {
  return a.localeCompare(b, undefined, { numeric: true, sensitivity: "base" });
}

function baseName(value: string): string {
  const parts = splitPath(value);
  return parts.length > 0 ? parts[parts.length - 1] : value;
}

function buildTree<F>(
  items: F[],
  getPath: (item: F) => string,
  getExcluded: (item: F) => boolean,
  getSize: (item: F) => number,
): DirNode<F> {
  const root = createDir<F>("", "");

  for (const item of items) {
    const parts = splitPath(getPath(item));
    if (parts.length === 0) continue;

    let dir = root;
    for (let i = 0; i < parts.length - 1; i++) {
      const part = parts[i];
      let child = dir.children.get(part);
      if (!child) {
        child = createDir<F>(part, dir.path ? `${dir.path}/${part}` : part);
        dir.children.set(part, child);
      }
      dir = child;
    }
    dir.files.push(item);
  }

  aggregate(root, getPath, getExcluded, getSize);
  return root;
}

/** Post-order pass that sums file counts/sizes and pre-sorts children and files. */
function aggregate<F>(
  dir: DirNode<F>,
  getPath: (item: F) => string,
  getExcluded: (item: F) => boolean,
  getSize: (item: F) => number,
): void {
  let total = 0;
  let excludedCount = 0;
  let size = 0;
  const logicals: string[] = [];

  for (const file of dir.files) {
    total += 1;
    if (getExcluded(file)) excludedCount += 1;
    size += getSize(file);
    logicals.push(getPath(file));
  }

  for (const child of dir.children.values()) {
    aggregate(child, getPath, getExcluded, getSize);
    total += child.total;
    excludedCount += child.excludedCount;
    size += child.size;
    for (const logical of child.logicals) logicals.push(logical);
  }

  dir.total = total;
  dir.excludedCount = excludedCount;
  dir.size = size;
  dir.logicals = logicals;
  dir.sortedDirs = [...dir.children.values()].sort((a, b) => compareNames(a.name, b.name));
  dir.sortedFiles = [...dir.files].sort((a, b) => compareNames(baseName(getPath(a)), baseName(getPath(b))));
}

/**
 * Collapses chains of single-child directories without files into one visual row.
 * The returned node is the deepest one, so expansion state is keyed by its path.
 */
function compact<F>(node: DirNode<F>): { node: DirNode<F>; label: string } {
  const labels = [node.name];
  let current = node;
  while (current.files.length === 0 && current.sortedDirs.length === 1) {
    current = current.sortedDirs[0];
    labels.push(current.name);
  }
  return { node: current, label: labels.join("/") };
}

/**
 * Renders a compacted folder chain. Long chains become `head/…/tail`, which
 * keeps the distinguishing outer parts visible in the narrow details panel.
 */
function FolderLabel({ label, strong = false }: { label: string; strong?: boolean }) {
  const segments = label.split("/").filter(Boolean);
  const weight = strong ? "type-ui-label-strong" : "type-ui-body";
  if (segments.length <= 2) {
    return <span className={`min-w-0 flex-1 truncate ${weight}`}>{label}</span>;
  }
  return (
    <>
      <span className="max-w-[35%] shrink-0 truncate type-ui-caption text-text-tertiary" title={label}>
        {segments[0]}
      </span>
      <span className="shrink-0 type-ui-caption text-text-tertiary">/…/</span>
      <span className={`min-w-0 flex-1 truncate ${weight}`}>{segments[segments.length - 1]}</span>
    </>
  );
}

function useCollapsedPaths() {
  const [collapsed, setCollapsed] = useState<Set<string>>(() => new Set());

  const toggle = (path: string) => {
    setCollapsed((previous) => {
      const next = new Set(previous);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  return { collapsed, toggle };
}

export interface ModFileTreeProps {
  files: ModDetails["files"];
  onToggleFile: (logical: string, excluded: boolean) => void;
  onToggleFiles: (logicals: string[], excluded: boolean) => void;
  renderFileExtra?: (file: ModDetails["files"][number]) => ReactNode;
}

export function ModFileTree({ files, onToggleFile, onToggleFiles, renderFileExtra }: ModFileTreeProps) {
  const { collapsed, toggle } = useCollapsedPaths();

  const tree = useMemo(
    () =>
      buildTree(
        files,
        (file) => file.logical,
        (file) => file.excluded,
        (file) => file.size,
      ),
    [files],
  );

  const primaryKind = useMemo(() => {
    const counts = new Map<FileEntry["kind"], number>();
    for (const file of files) counts.set(file.kind, (counts.get(file.kind) ?? 0) + 1);
    let best: FileEntry["kind"] | null = null;
    let max = 0;
    for (const [kind, count] of counts) {
      if (count > max) {
        best = kind;
        max = count;
      }
    }
    return best;
  }, [files]);

  const renderFile = (file: FileEntry, depth: number): ReactNode => {
    const name = baseName(file.logical);
    const kind = t(kindLabel[file.kind].label);
    const showKind = file.kind !== primaryKind;
    return (
      <div key={`file:${file.logical}`}>
        <div
          className={`flex items-center gap-2 rounded-sm px-1 py-0.5 hover:bg-control ${file.excluded ? "opacity-60" : ""}`}
          style={{ paddingLeft: depth * 12 + 22 }}
          title={`${kind}\n${file.target}\n${file.logical}`}
        >
          <Checkbox checked={!file.excluded} onChange={(next) => onToggleFile(file.logical, !next)} label={name} />
          <span className={`min-w-0 flex-1 truncate type-ui-body ${file.excluded ? "line-through" : ""}`}>{name}</span>
          {showKind && <Badge>{kind}</Badge>}
          <span className="shrink-0 type-mono-keycap-metadata text-text-tertiary">{formatBytes(file.size)}</span>
        </div>
        {renderFileExtra && <div style={{ paddingLeft: depth * 12 + 44 }}>{renderFileExtra(file)}</div>}
      </div>
    );
  };

  const renderDir = (node: DirNode<FileEntry>, depth: number): ReactNode => {
    const { node: deepest, label } = compact(node);
    const isCollapsed = collapsed.has(deepest.path);
    const checked = deepest.excludedCount === 0;
    const indeterminate = deepest.excludedCount > 0 && deepest.excludedCount < deepest.total;
    const showCount = deepest.files.length > 0 || isCollapsed;

    return (
      <div key={deepest.path}>
        <div className="flex items-center gap-1 rounded-sm px-1 py-0.5 hover:bg-control" style={{ paddingLeft: depth * 12 + 4 }}>
          <Checkbox
            checked={checked}
            indeterminate={indeterminate}
            onChange={(next) => onToggleFiles(deepest.logicals, !next)}
            label={label}
          />
          <button
            type="button"
            aria-expanded={!isCollapsed}
            onClick={() => toggle(deepest.path)}
            title={deepest.path}
            className="flex min-w-0 flex-1 items-center gap-1.5 rounded-sm text-left"
          >
            <ChevronRight size={14} className={`shrink-0 text-text-secondary transition-transform ${isCollapsed ? "" : "rotate-90"}`} />
            {isCollapsed ? (
              <Folder size={15} className="shrink-0 text-text-secondary" />
            ) : (
              <FolderOpen size={15} className="shrink-0 text-text-secondary" />
            )}
            <FolderLabel label={label} strong />
            {showCount && (
              <span className="ml-auto shrink-0 pl-3 type-mono-keycap-metadata text-text-tertiary">
                {deepest.total} · {formatBytes(deepest.size)}
              </span>
            )}
          </button>
        </div>
        {!isCollapsed && (
          <>
            {deepest.sortedDirs.map((child) => renderDir(child, depth + 1))}
            {deepest.sortedFiles.map((file) => renderFile(file, depth + 1))}
          </>
        )}
      </div>
    );
  };

  return (
    <div className="text-text-primary">
      {tree.sortedDirs.map((dir) => renderDir(dir, 0))}
      {tree.sortedFiles.map((file) => renderFile(file, 0))}
    </div>
  );
}

export interface UnmappedFile {
  logical: string;
  target: string;
  forced: boolean;
}

export interface UnmappedDir {
  logical: string;
  target: string;
  forced: boolean;
  /** The target folder already exists in the game folder. */
  exists?: boolean;
}

/**
 * One directory in the unmapped tree. Folder rows come from the backend, so a
 * node may exist only because a file lives below it (`dir === null`).
 */
interface UnmappedNode {
  name: string;
  /** Normalized path; empty for the synthetic root. */
  path: string;
  dir: UnmappedDir | null;
  children: Map<string, UnmappedNode>;
  files: UnmappedFile[];
  sortedDirs: UnmappedNode[];
  sortedFiles: UnmappedFile[];
  /** Number of files in this folder and all descendants. */
  fileCount: number;
  /** Selected files and folders below this node, excluding this node's own folder row. */
  selectedDescendants: number;
}

function createUnmappedNode(name: string, path: string): UnmappedNode {
  return {
    name,
    path,
    dir: null,
    children: new Map(),
    files: [],
    sortedDirs: [],
    sortedFiles: [],
    fileCount: 0,
    selectedDescendants: 0,
  };
}

function ensureUnmappedNode(root: UnmappedNode, parts: string[]): UnmappedNode {
  let node = root;
  for (const part of parts) {
    let child = node.children.get(part);
    if (!child) {
      child = createUnmappedNode(part, node.path ? `${node.path}/${part}` : part);
      node.children.set(part, child);
    }
    node = child;
  }
  return node;
}

function buildUnmappedTree(dirs: UnmappedDir[], files: UnmappedFile[]): UnmappedNode {
  const root = createUnmappedNode("", "");

  for (const dir of dirs) {
    const parts = splitPath(dir.logical);
    if (parts.length === 0) continue;
    ensureUnmappedNode(root, parts).dir = dir;
  }

  for (const file of files) {
    const parts = splitPath(file.logical);
    if (parts.length === 0) continue;
    ensureUnmappedNode(root, parts.slice(0, -1)).files.push(file);
  }

  aggregateUnmapped(root);
  return root;
}

function aggregateUnmapped(node: UnmappedNode): void {
  let fileCount = node.files.length;
  let selected = node.files.reduce((count, file) => count + (file.forced ? 1 : 0), 0);

  for (const child of node.children.values()) {
    aggregateUnmapped(child);
    fileCount += child.fileCount;
    selected += child.selectedDescendants + (child.dir?.forced ? 1 : 0);
  }

  node.fileCount = fileCount;
  node.selectedDescendants = selected;
  node.sortedDirs = [...node.children.values()].sort((a, b) => compareNames(a.name, b.name));
  node.sortedFiles = [...node.files].sort((a, b) => compareNames(baseName(a.logical), baseName(b.logical)));
}

/**
 * Collapses chains of synthetic directories (no backend folder row, no files,
 * one child) into one visual row so deep archives stay readable. Nodes with a
 * folder row are never collapsed, because their checkbox/target would vanish.
 */
function compactUnmapped(node: UnmappedNode): { node: UnmappedNode; label: string } {
  const labels = [node.name];
  let current = node;
  while (current.dir === null && current.files.length === 0 && current.sortedDirs.length === 1) {
    current = current.sortedDirs[0];
    labels.push(current.name);
  }
  return { node: current, label: labels.join("/") };
}

export function UnmappedTree({
  files,
  dirs,
  onToggleFile,
  onToggleDir,
  onEditFile,
  onEditDir,
}: {
  files: UnmappedFile[];
  dirs: UnmappedDir[];
  onToggleFile: (logical: string, selected: boolean) => void;
  onToggleDir: (logical: string, selected: boolean) => void;
  onEditFile: (file: UnmappedFile) => void;
  onEditDir: (dir: UnmappedDir) => void;
}) {
  const { collapsed, toggle } = useCollapsedPaths();

  const tree = useMemo(() => buildUnmappedTree(dirs, files), [dirs, files]);

  const renderFile = (file: UnmappedFile, depth: number): ReactNode => {
    const name = baseName(file.logical);
    return (
      <div key={`file:${file.logical}`} className="rounded-sm px-1 py-0.5 hover:bg-control">
        <div className="flex items-center gap-2" style={{ paddingLeft: depth * 12 + 22 }} title={file.logical}>
          <Checkbox checked={file.forced} onChange={(next) => onToggleFile(file.logical, next)} label={name} />
          <span className={`min-w-0 flex-1 truncate type-ui-body ${file.forced ? "text-text-primary" : "text-text-secondary"}`}>
            {name}
          </span>
          {file.forced && <Badge tone="accent">{t("common.state.willInstall")}</Badge>}
        </div>
        <div className="flex items-center gap-1.5" style={{ paddingLeft: depth * 12 + 44 }}>
          <span className="min-w-0 flex-1 truncate type-mono-code-path text-text-tertiary" title={file.target}>
            → {file.target}
          </span>
          <IconButton label={t("common.action.changePath")} onClick={() => onEditFile(file)}>
            <Pencil size={12} />
          </IconButton>
        </div>
      </div>
    );
  };

  const renderDir = (node: UnmappedNode, depth: number): ReactNode => {
    const { node: deepest, label } = compactUnmapped(node);
    const isCollapsed = collapsed.has(deepest.path);
    const dir = deepest.dir;
    const createOnly = dir?.forced === true && deepest.selectedDescendants === 0 && !dir.exists;
    const alreadyExists = dir?.forced === true && dir.exists === true;

    return (
      <div key={`dir:${deepest.path}`}>
        <div className="rounded-sm px-1 py-0.5 hover:bg-control">
          <div className="flex items-center gap-1" style={{ paddingLeft: depth * 12 + 4 }}>
            <Checkbox
              checked={dir?.forced ?? false}
              disabled={!dir}
              onChange={(next) => dir && onToggleDir(dir.logical, next)}
              label={label}
            />
            <button
              type="button"
              aria-expanded={!isCollapsed}
              onClick={() => toggle(deepest.path)}
              title={deepest.path}
              className="flex min-w-0 flex-1 items-center gap-1.5 rounded-sm text-left"
            >
              <ChevronRight size={14} className={`shrink-0 text-text-secondary transition-transform ${isCollapsed ? "" : "rotate-90"}`} />
              {isCollapsed ? (
                <Folder size={15} className="shrink-0 text-text-secondary" />
              ) : (
                <FolderOpen size={15} className="shrink-0 text-text-secondary" />
              )}
              <FolderLabel label={label} strong={dir?.forced} />
              {deepest.fileCount > 0 && (
                <span className="ml-auto shrink-0 pl-3 type-mono-keycap-metadata text-text-tertiary">{deepest.fileCount}</span>
              )}
            </button>
            {createOnly && (
              <span className="shrink-0">
                <Badge tone="accent">{t("common.state.folderWillBeCreated")}</Badge>
              </span>
            )}
            {alreadyExists && (
              <span className="shrink-0">
                <Badge tone="ok">{t("common.state.folderExists")}</Badge>
              </span>
            )}
          </div>
          {dir && (
            <div className={`flex items-center gap-1.5 ${dir.forced ? "" : "opacity-60"}`} style={{ paddingLeft: depth * 12 + 22 }}>
              <span className="min-w-0 flex-1 truncate type-mono-code-path text-text-tertiary" title={dir.target}>
                → {dir.target}
              </span>
              <IconButton label={t("common.action.changeTarget")} onClick={() => onEditDir(dir)}>
                <Pencil size={12} />
              </IconButton>
            </div>
          )}
        </div>
        {!isCollapsed && (
          <>
            {deepest.sortedDirs.map((child) => renderDir(child, depth + 1))}
            {deepest.sortedFiles.map((file) => renderFile(file, depth + 1))}
          </>
        )}
      </div>
    );
  };

  return (
    <div className="text-text-primary">
      {tree.sortedDirs.map((dir) => renderDir(dir, 0))}
      {tree.sortedFiles.map((file) => renderFile(file, 0))}
    </div>
  );
}
