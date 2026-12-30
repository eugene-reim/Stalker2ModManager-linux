//! Launch external tools through the saved Proton profile or natively.

use crate::game::{self, GameInfo};
use crate::model::{GameProfile, Settings, Tool};
use crate::plan::Plan;
use crate::staging::farm::sanitize_target;
use crate::{launcher, tr};
use anyhow::{anyhow, bail, Result};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

pub(crate) fn extension(path: &Path) -> String {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn expand_path(value: &str) -> PathBuf {
    let value = value.trim();
    if let Some(rest) = value.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(value)
}

pub fn validated_path(value: &str) -> Result<PathBuf> {
    let path = expand_path(value);
    if !path.is_absolute() {
        bail!(tr!(
            "The path must be absolute: {}",
            "Путь должен быть абсолютным: {}",
            path.display()
        ));
    }
    if !path.is_file() {
        bail!(tr!(
            "Program file not found: {}",
            "Файл программы не найден: {}",
            path.display()
        ));
    }
    if !matches!(extension(&path).as_str(), "exe" | "bat" | "cmd" | "sh") {
        bail!(tr!(
            "Only .exe, .bat, .cmd and .sh files are supported.",
            "Поддерживаются только файлы .exe, .bat, .cmd и .sh."
        ));
    }
    Ok(path)
}

/// Validates the optional game working folder. Relative paths are resolved
/// against the game root; empty values mean "use the executable parent".
pub fn validated_game_work_dir(game_root: &Path, value: Option<&str>) -> Result<Option<String>> {
    let Some(raw) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let expanded = expand_path(raw);
    let dir = if expanded.is_absolute() {
        expanded
    } else {
        game_root.join(expanded)
    };
    if !dir.is_dir() {
        return Err(working_dir_not_found(dir.display()));
    }
    Ok(Some(dir.to_string_lossy().into_owned()))
}

/// Splits an argument string into argv without invoking a shell. Single and
/// double quotes group words; backslashes are left untouched so Windows paths
/// such as `C:\Tools\x.exe` survive.
pub fn split_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for ch in input.chars() {
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            } else {
                current.push(ch);
            }
            started = true;
            continue;
        }
        match ch {
            '"' | '\'' => {
                quote = Some(ch);
                started = true;
            }
            c if c.is_whitespace() => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            c => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        args.push(current);
    }
    args
}

pub(crate) fn windows_path(prefix: &Path, path: &Path) -> String {
    let prefix = game::effective_prefix(prefix);
    let prefix = prefix.canonicalize().unwrap_or(prefix);
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let drive_c = prefix.join("drive_c");
    if let Ok(relative) = path.strip_prefix(&drive_c) {
        format!("C:\\{}", relative.to_string_lossy().replace('/', "\\"))
    } else {
        let relative = path.strip_prefix(Path::new("/")).unwrap_or(&path);
        format!("Z:\\{}", relative.to_string_lossy().replace('/', "\\"))
    }
}

fn is_supported(path: &Path) -> bool {
    matches!(extension(path).as_str(), "exe" | "bat" | "cmd" | "sh")
}

fn normalize_absolute(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn path_in_library(mods_root: &Path, path: &Path) -> bool {
    let root = normalize_absolute(mods_root);
    let path = normalize_absolute(path);
    !root.as_os_str().is_empty() && path != root && path.starts_with(&root)
}

fn active_plan_target_for_source(plan: &Plan, source: &Path) -> Option<String> {
    let source = normalize_absolute(source);
    plan.files
        .iter()
        .find(|file| normalize_absolute(&file.src) == source)
        .and_then(|file| sanitize_target(&file.target))
}

fn mapped_virtual_dir_for_library_source(plan: &Plan, directory: &Path) -> Option<String> {
    let directory = normalize_absolute(directory);
    let mut agreed = None;
    let mut matched = false;
    for file in &plan.files {
        let source = normalize_absolute(&file.src);
        let Ok(relative) = source.strip_prefix(&directory) else {
            continue;
        };
        if relative.as_os_str().is_empty() {
            continue;
        }
        matched = true;
        let target = sanitize_target(&file.target)?;
        let target_parts: Vec<&str> = target.split('/').filter(|part| !part.is_empty()).collect();
        let relative_parts: Vec<String> = relative
            .components()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .collect();
        if relative_parts.is_empty() || target_parts.len() < relative_parts.len() {
            return None;
        }
        let suffix = &target_parts[target_parts.len() - relative_parts.len()..];
        if !suffix
            .iter()
            .zip(&relative_parts)
            .all(|(target_part, source_part)| target_part.eq_ignore_ascii_case(source_part))
        {
            return None;
        }
        let prefix = target_parts[..target_parts.len() - relative_parts.len()].join("/");
        match &agreed {
            Some(existing) if *existing != prefix => return None,
            Some(_) => {}
            None => agreed = Some(prefix),
        }
    }
    if matched {
        agreed
    } else {
        None
    }
}

fn game_relative_absolute(path: &Path, game: &GameInfo) -> Option<String> {
    let root = normalize_absolute(&game.root());
    let path = normalize_absolute(path);
    let relative = path.strip_prefix(&root).ok()?;
    let parts: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect();
    let relative = parts.join("/");
    (!relative.is_empty()).then_some(relative)
}

fn relative_game_path(value: &str) -> Result<String> {
    sanitize_target(&value.replace('\\', "/")).ok_or_else(|| {
        anyhow!(tr!(
            "The path must stay inside the game folder: {}",
            "Путь должен оставаться внутри папки игры: {}",
            value
        ))
    })
}

fn find_existing_rel(base: &Path, rel: &str) -> Option<String> {
    let mut current = base.to_path_buf();
    let mut actual = Vec::new();
    for segment in rel.split('/').filter(|segment| !segment.is_empty()) {
        let direct = current.join(segment);
        let name = if direct.exists() {
            segment.to_string()
        } else {
            let mut matched = None;
            for entry in std::fs::read_dir(&current).ok()?.flatten() {
                let file_name = entry.file_name();
                let text = file_name.to_string_lossy();
                if text.eq_ignore_ascii_case(segment) {
                    matched = Some(text.into_owned());
                    break;
                }
            }
            matched?
        };
        current = current.join(&name);
        actual.push(name);
    }
    (!actual.is_empty()).then(|| actual.join("/"))
}

fn overwrite_virtual_match(overwrite: &Path, rel: &str, is_dir: bool) -> Option<String> {
    let storage = if is_dir {
        crate::roots::virtual_dir_root_path(rel).ok()?
    } else {
        crate::roots::overwrite_rel(rel).ok()?
    };
    let actual_storage = find_existing_rel(overwrite, &storage)?;
    let path = overwrite.join(&actual_storage);
    if is_dir {
        if !path.is_dir() {
            return None;
        }
    } else if !path.is_file() {
        return None;
    }
    match crate::roots::root_path_to_virtual(&actual_storage) {
        Ok(virtual_rel) => Some(virtual_rel),
        Err(_) if !actual_storage.contains('/') => crate::roots::ROOT_TABLE
            .iter()
            .find(|(root, _)| root.eq_ignore_ascii_case(&actual_storage))
            .and_then(|(_, prefix)| (!prefix.is_empty()).then(|| (*prefix).to_string())),
        Err(_) => None,
    }
}

fn matching_prefix(target: &str, rel: &str, allow_equal: bool) -> Option<String> {
    let target_parts: Vec<&str> = target.split('/').filter(|part| !part.is_empty()).collect();
    let rel_parts: Vec<&str> = rel.split('/').filter(|part| !part.is_empty()).collect();
    if rel_parts.is_empty() || target_parts.len() < rel_parts.len() {
        return None;
    }
    if !allow_equal && target_parts.len() == rel_parts.len() {
        return None;
    }
    if !target_parts
        .iter()
        .zip(&rel_parts)
        .all(|(left, right)| left.eq_ignore_ascii_case(right))
    {
        return None;
    }
    Some(target_parts[..rel_parts.len()].join("/"))
}

fn whiteouted_under(marker_root: &Path, rel: &str) -> bool {
    let mut current = marker_root.to_path_buf();
    for segment in rel.split('/').filter(|segment| !segment.is_empty()) {
        current.push(segment);
        let Ok(metadata) = std::fs::symlink_metadata(&current) else {
            continue;
        };
        if !metadata.is_dir() {
            return true;
        }
    }
    false
}

fn resolve_virtual_file(
    plan: &Plan,
    overwrite: &Path,
    game: &GameInfo,
    rel: &str,
) -> Option<String> {
    let markers = overwrite.join(".s2mm-whiteout");
    if whiteouted_under(&markers, rel) {
        return None;
    }
    for file in &plan.files {
        if let Some(target) = sanitize_target(&file.target) {
            if target.eq_ignore_ascii_case(rel) && !whiteouted_under(&markers, &target) {
                return Some(target);
            }
        }
    }
    if let Some(actual) = overwrite_virtual_match(overwrite, rel, false) {
        if !whiteouted_under(&markers, &actual) {
            return Some(actual);
        }
    }
    let root = game.root();
    if let Some(actual) = find_existing_rel(&root, rel) {
        if !whiteouted_under(&markers, &actual) && root.join(&actual).is_file() {
            return Some(actual);
        }
    }
    None
}

fn resolve_virtual_dir(
    plan: &Plan,
    overwrite: &Path,
    game: &GameInfo,
    rel: &str,
) -> Option<String> {
    let markers = overwrite.join(".s2mm-whiteout");
    if whiteouted_under(&markers, rel) {
        return None;
    }
    for dir in &plan.dirs {
        if let Some(target) = sanitize_target(&dir.target) {
            if let Some(prefix) = matching_prefix(&target, rel, true) {
                if !whiteouted_under(&markers, &prefix) {
                    return Some(prefix);
                }
            }
        }
    }
    for file in &plan.files {
        if let Some(target) = sanitize_target(&file.target) {
            if let Some(prefix) = matching_prefix(&target, rel, false) {
                if !whiteouted_under(&markers, &prefix) {
                    return Some(prefix);
                }
            }
        }
    }
    if let Some(actual) = overwrite_virtual_match(overwrite, rel, true) {
        if !whiteouted_under(&markers, &actual) {
            return Some(actual);
        }
    }
    let root = game.root();
    if let Some(actual) = find_existing_rel(&root, rel) {
        if !whiteouted_under(&markers, &actual) && root.join(&actual).is_dir() {
            return Some(actual);
        }
    }
    None
}

fn unsupported_extension() -> anyhow::Error {
    anyhow!(tr!(
        "Only .exe, .bat, .cmd and .sh files are supported.",
        "Поддерживаются только файлы .exe, .bat, .cmd и .sh."
    ))
}

fn program_not_found(path: impl std::fmt::Display) -> anyhow::Error {
    anyhow!(tr!(
        "Program file not found: {}",
        "Файл программы не найден: {}",
        path
    ))
}

fn working_dir_not_found(path: impl std::fmt::Display) -> anyhow::Error {
    anyhow!(tr!(
        "Working directory not found: {}",
        "Рабочая папка не найдена: {}",
        path
    ))
}

fn library_program_not_active(path: impl std::fmt::Display) -> anyhow::Error {
    anyhow!(tr!(
        "The tool file is inside the mod library but not active in the current profile: {}",
        "Файл инструмента находится в библиотеке модов, но не активен в текущем профиле: {}",
        path
    ))
}

fn library_work_dir_not_active(path: impl std::fmt::Display) -> anyhow::Error {
    anyhow!(tr!(
        "The working directory is inside the mod library but not active in the current profile: {}",
        "Рабочая папка находится в библиотеке модов, но не активна в текущем профиле: {}",
        path
    ))
}

/// Returns an existing physical directory for the process working directory.
/// Virtual-only directories inside the game root fall back to the nearest
/// existing physical ancestor, stopping at the real game root.
fn physical_work_dir(root: &Path, directory: &Path) -> Result<PathBuf> {
    if directory.is_dir() {
        return Ok(directory.to_path_buf());
    }
    let root = normalize_absolute(root);
    let directory = normalize_absolute(directory);
    if !root.is_dir() || !directory.starts_with(&root) {
        return Err(working_dir_not_found(directory.display()));
    }
    let mut current = directory.as_path();
    while current != root {
        current = current
            .parent()
            .ok_or_else(|| working_dir_not_found(directory.display()))?;
        if current.is_dir() {
            return Ok(current.to_path_buf());
        }
    }
    Ok(root)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToolPaths {
    pub program: PathBuf,
    pub work_dir: Option<PathBuf>,
}

fn resolve_program(
    tool: &Tool,
    game: &GameInfo,
    plan: &Plan,
    overwrite: &Path,
    mods_root: &Path,
) -> Result<PathBuf> {
    let raw = tool.path.trim();
    if raw.is_empty() {
        return Err(program_not_found(raw));
    }
    let expanded = expand_path(raw);
    if expanded.is_absolute() {
        if let Some(rel) = game_relative_absolute(&expanded, game) {
            let rel = relative_game_path(&rel)?;
            if !is_supported(Path::new(&rel)) {
                return Err(unsupported_extension());
            }
            if whiteouted_under(&overwrite.join(".s2mm-whiteout"), &rel) {
                return Err(program_not_found(expanded.display()));
            }
            if expanded.is_file() {
                return Ok(expanded);
            }
            if let Some(actual) = resolve_virtual_file(plan, overwrite, game, &rel) {
                return Ok(crate::util::join_rel(&game.root(), &actual));
            }
            return Err(program_not_found(expanded.display()));
        }
        if path_in_library(mods_root, &expanded) {
            let Some(target) = active_plan_target_for_source(plan, &expanded) else {
                return Err(library_program_not_active(expanded.display()));
            };
            if !is_supported(Path::new(&target)) {
                return Err(unsupported_extension());
            }
            if whiteouted_under(&overwrite.join(".s2mm-whiteout"), &target) {
                return Err(library_program_not_active(expanded.display()));
            }
            return Ok(crate::util::join_rel(&game.root(), &target));
        }
        if expanded.is_file() {
            if !is_supported(&expanded) {
                return Err(unsupported_extension());
            }
            return Ok(expanded);
        }
        return Err(program_not_found(expanded.display()));
    }
    let rel = relative_game_path(raw)?;
    if !is_supported(Path::new(&rel)) {
        return Err(unsupported_extension());
    }
    let Some(actual) = resolve_virtual_file(plan, overwrite, game, &rel) else {
        return Err(program_not_found(raw));
    };
    Ok(crate::util::join_rel(&game.root(), &actual))
}

fn resolve_work_dir(
    tool: &Tool,
    game: &GameInfo,
    plan: &Plan,
    overwrite: &Path,
    mods_root: &Path,
) -> Result<Option<PathBuf>> {
    let Some(raw) = tool
        .work_dir
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Ok(None);
    };
    let expanded = expand_path(raw);
    if expanded.is_absolute() {
        if let Some(rel) = game_relative_absolute(&expanded, game) {
            let rel = relative_game_path(&rel)?;
            if whiteouted_under(&overwrite.join(".s2mm-whiteout"), &rel) {
                return Err(working_dir_not_found(expanded.display()));
            }
            if expanded.is_dir() {
                return Ok(Some(expanded));
            }
            if let Some(actual) = resolve_virtual_dir(plan, overwrite, game, &rel) {
                return Ok(Some(crate::util::join_rel(&game.root(), &actual)));
            }
            return Err(working_dir_not_found(expanded.display()));
        }
        if path_in_library(mods_root, &expanded) {
            let Some(mapped_dir) = mapped_virtual_dir_for_library_source(plan, &expanded) else {
                return Err(library_work_dir_not_active(expanded.display()));
            };
            if whiteouted_under(&overwrite.join(".s2mm-whiteout"), &mapped_dir) {
                return Err(library_work_dir_not_active(expanded.display()));
            }
            return Ok(Some(crate::util::join_rel(&game.root(), &mapped_dir)));
        }
        if expanded.is_dir() {
            return Ok(Some(expanded));
        }
        return Err(working_dir_not_found(expanded.display()));
    }
    let rel = relative_game_path(raw)?;
    let Some(actual) = resolve_virtual_dir(plan, overwrite, game, &rel) else {
        return Err(working_dir_not_found(raw));
    };
    Ok(Some(crate::util::join_rel(&game.root(), &actual)))
}

pub(crate) fn resolve_paths(
    tool: &Tool,
    game: &GameInfo,
    plan: &Plan,
    overwrite: &Path,
    mods_root: &Path,
) -> Result<ToolPaths> {
    Ok(ToolPaths {
        program: resolve_program(tool, game, plan, overwrite, mods_root)?,
        work_dir: resolve_work_dir(tool, game, plan, overwrite, mods_root)?,
    })
}

pub fn command(
    tool: &Tool,
    game: &GameInfo,
    settings: &Settings,
    data: &Path,
    overwrite: &Path,
    plan: &Plan,
    mods_root: &Path,
) -> Result<Command> {
    command_with_umu(
        tool,
        game,
        settings,
        data,
        overwrite,
        plan,
        mods_root,
        launcher::proton_umu,
    )
}

fn command_with_umu(
    tool: &Tool,
    game: &GameInfo,
    settings: &Settings,
    data: &Path,
    overwrite: &Path,
    plan: &Plan,
    mods_root: &Path,
    resolve_umu: impl FnOnce(&GameProfile) -> Result<PathBuf>,
) -> Result<Command> {
    let resolved = resolve_paths(tool, game, plan, overwrite, mods_root)?;
    let root = game.root();
    let work_dir = match resolved.work_dir.as_deref() {
        Some(dir) => dir.to_path_buf(),
        None => resolved.program.parent().unwrap_or(&root).to_path_buf(),
    };
    let work_dir = physical_work_dir(&root, &work_dir)?;
    let profile = launcher::saved_profile(game, settings)?;
    let umu = if extension(&resolved.program) == "sh" {
        None
    } else {
        Some(resolve_umu(profile)?)
    };
    let merged = crate::staging::farm::layers_root(data).join("merged");
    let spec = launcher::tool_launch_spec(
        umu.as_deref(),
        profile,
        game.platform,
        &resolved.program,
        &tool.args,
        Some(&work_dir),
        launcher::VfsPaths {
            data,
            upper: overwrite,
            layer: &merged,
        },
    )?;
    Ok(spec.command())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::TargetKind;
    use crate::model::Platform;
    use crate::plan::{Plan, PlannedFile};
    use std::collections::BTreeMap;
    use std::os::unix::fs::PermissionsExt;

    fn plan_file(target: &str, src: &Path) -> Plan {
        Plan {
            files: vec![PlannedFile {
                mod_id: "mod".into(),
                src: src.to_path_buf(),
                logical: target.rsplit('/').next().unwrap_or(target).into(),
                target: target.into(),
                kind: TargetKind::GameFile,
                size: 0,
                mtime: 0,
            }],
            ..Plan::default()
        }
    }

    struct ToolFixture {
        base: PathBuf,
        game: GameInfo,
        game_root: PathBuf,
        prefix: PathBuf,
        runner: PathBuf,
        data: PathBuf,
        overwrite: PathBuf,
        work: PathBuf,
        mods_root: PathBuf,
        settings: Settings,
    }

    fn fixture(label: &str) -> ToolFixture {
        let base =
            std::env::temp_dir().join(format!("s2mm-tools-{label}-{}", uuid::Uuid::new_v4()));
        let game_root = base.join("game");
        std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
        let exe = game_root.join("Stalker2.exe");
        std::fs::write(&exe, b"").unwrap();
        let prefix = base.join("prefix");
        std::fs::create_dir_all(prefix.join("drive_c")).unwrap();
        let runner = base.join("GE-Proton11-12");
        std::fs::create_dir_all(&runner).unwrap();
        let proton = runner.join("proton");
        std::fs::write(&proton, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&proton, std::fs::Permissions::from_mode(0o755)).unwrap();
        let data = base.join("data");
        let overwrite = data.join("overwrite");
        std::fs::create_dir_all(&overwrite).unwrap();
        let work = base.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let mods_root = base.join("mods");
        std::fs::create_dir_all(&mods_root).unwrap();
        let profile = GameProfile {
            root: game_root.to_string_lossy().into_owned(),
            exe: exe.to_string_lossy().into_owned(),
            prefix: prefix.to_string_lossy().into_owned(),
            runner: runner.to_string_lossy().into_owned(),
            env: BTreeMap::from([("TOOL_FLAG".into(), "on".into())]),
            overrides: BTreeMap::from([("dwmapi".into(), "n,b".into())]),
            ..GameProfile::default()
        };
        let settings = Settings {
            platform: Platform::Gog,
            game_profile: Some(profile.clone()),
            ..Settings::default()
        };
        let game = GameInfo {
            path: game_root.to_string_lossy().into_owned(),
            platform: Platform::Gog,
            valid: true,
            binaries_dir: "Stalker2/Binaries/Win64".into(),
            mods_dir: "Stalker2/Content/Paks/~mods".into(),
            ue4ss_mods_dir: "Stalker2/Binaries/Win64/ue4ss/Mods".into(),
            ue4ss_installed: false,
            exe: None,
            config_dir: None,
            build: None,
        };
        ToolFixture {
            base,
            game,
            game_root,
            prefix,
            runner,
            data,
            overwrite,
            work,
            mods_root,
            settings,
        }
    }

    struct LibraryFixture {
        files_dir: PathBuf,
        program: PathBuf,
        target: String,
        plan: Plan,
    }

    fn library_fixture(f: &ToolFixture, mod_id: &str) -> LibraryFixture {
        let files_dir = f.mods_root.join(mod_id);
        let program = files_dir.join("sub/tool.exe");
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, b"MZ").unwrap();
        let target = format!("Stalker2/Content/Paks/~mods/{mod_id}/sub/tool.exe");
        let plan = plan_file(&target, &program);
        LibraryFixture {
            files_dir,
            program,
            target,
            plan,
        }
    }

    fn command_env(command: &Command) -> BTreeMap<String, String> {
        command
            .get_envs()
            .filter_map(|(key, value)| {
                Some((
                    key.to_string_lossy().into_owned(),
                    value?.to_string_lossy().into_owned(),
                ))
            })
            .collect()
    }

    #[test]
    fn command_runs_sh_tool_natively_without_proton_runtime_and_uses_vfs_layout() {
        let f = fixture("sh-command");
        let mut settings = f.settings.clone();
        settings.game_profile.as_mut().unwrap().runner =
            f.base.join("missing-proton").to_string_lossy().into_owned();
        let script = f.base.join("host tools/run.sh");
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        let tool = Tool {
            id: "t1".into(),
            name: "Run".into(),
            path: script.to_string_lossy().into_owned(),
            args: r#"--flag "two words""#.into(),
            work_dir: Some(f.work.to_string_lossy().into_owned()),
            hidden: false,
        };
        let command = command(
            &tool,
            &f.game,
            &settings,
            &f.data,
            &f.overwrite,
            &Plan::default(),
            &f.mods_root,
        )
        .unwrap();
        assert_eq!(command.get_program(), "sh");
        let args = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(
            args,
            [
                script.to_string_lossy().into_owned(),
                "--flag".into(),
                "two words".into()
            ]
        );
        assert_eq!(command.get_current_dir(), Some(f.work.as_path()));
        let env = command_env(&command);
        assert_eq!(env["TOOL_FLAG"], "on");
        assert_eq!(env["WINEDLLOVERRIDES"], "dwmapi=n,b");
        assert_eq!(env["WINEPREFIX"], f.prefix.to_string_lossy());
        assert_eq!(
            env["PROTONPATH"],
            settings.game_profile.as_ref().unwrap().runner
        );
        assert_eq!(env["PROTON_VERB"], "waitforexitandrun");
        assert_eq!(
            env["LD_PRELOAD"],
            format!(
                "{}/vfs/s2mm-vfs.so:{}/vfs/s2mm-vfs32.so",
                f.data.display(),
                f.data.display()
            )
        );
        assert_eq!(env["S2MM_VFS_ROOT"], f.game_root.to_string_lossy());
        assert_eq!(env["S2MM_VFS_UPPER"], f.overwrite.to_string_lossy());
        assert_eq!(
            env["S2MM_VFS_UPPER_ROOTS"],
            "Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=Win64|=GameRoot"
        );
        assert_eq!(
            env["S2MM_VFS_LAYER"],
            f.data.join("vfs/layers/merged").to_string_lossy()
        );
        assert!(!env.contains_key("GAMEID"));
        let shared = env["PRESSURE_VESSEL_FILESYSTEMS_RW"]
            .split(':')
            .map(str::to_string)
            .collect::<Vec<_>>();
        for expected in [
            f.data.to_string_lossy().into_owned(),
            f.game_root.to_string_lossy().into_owned(),
            script.parent().unwrap().to_string_lossy().into_owned(),
            f.work.to_string_lossy().into_owned(),
        ] {
            assert!(
                shared.contains(&expected),
                "missing {expected} in {shared:?}"
            );
        }
        let command = command_with_umu(
            &tool,
            &f.game,
            &settings,
            &f.data,
            &f.overwrite,
            &Plan::default(),
            &f.mods_root,
            |_| panic!("umu resolution must not run for .sh tools"),
        )
        .unwrap();
        assert_eq!(command.get_program(), "sh");
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn command_dispatches_windows_tools_through_proton_with_fake_umu() {
        let f = fixture("proton-command");
        let fake_umu = f.base.join("bin/umu-run");
        std::fs::create_dir_all(fake_umu.parent().unwrap()).unwrap();
        std::fs::write(&fake_umu, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&fake_umu, std::fs::Permissions::from_mode(0o755)).unwrap();
        let proton_dir = f.game_root.join("Tools");
        std::fs::create_dir_all(&proton_dir).unwrap();
        let exe_tool = proton_dir.join("tool.exe");
        std::fs::write(&exe_tool, b"MZ").unwrap();
        let command = command_with_umu(
            &Tool {
                id: "exe".into(),
                name: "Exe".into(),
                path: exe_tool.to_string_lossy().into_owned(),
                args: "--x".into(),
                work_dir: None,
                hidden: false,
            },
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &Plan::default(),
            &f.mods_root,
            |_| Ok(fake_umu.clone()),
        )
        .unwrap();
        assert_eq!(command.get_program(), fake_umu.as_os_str());
        let args = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(
            args,
            [exe_tool.to_string_lossy().into_owned(), "--x".into()]
        );
        assert_eq!(command.get_current_dir(), Some(proton_dir.as_path()));
        let env = command_env(&command);
        assert_eq!(env["TOOL_FLAG"], "on");
        assert_eq!(env["WINEDLLOVERRIDES"], "dwmapi=n,b");
        assert_eq!(env["PROTONPATH"], f.runner.to_string_lossy());
        assert_eq!(
            env["S2MM_VFS_LAYER"],
            f.data.join("vfs/layers/merged").to_string_lossy()
        );
        let shared = env["PRESSURE_VESSEL_FILESYSTEMS_RW"]
            .split(':')
            .map(str::to_string)
            .collect::<Vec<_>>();
        assert!(
            shared.contains(&proton_dir.to_string_lossy().into_owned()),
            "missing program directory in {shared:?}"
        );

        for ext in ["bat", "cmd"] {
            let tool_file = proton_dir.join(format!("tool.{ext}"));
            std::fs::write(&tool_file, b"@echo off\n").unwrap();
            let win_work = f.base.join("windows work");
            std::fs::create_dir_all(&win_work).unwrap();
            let command = command_with_umu(
                &Tool {
                    id: ext.into(),
                    name: ext.into(),
                    path: tool_file.to_string_lossy().into_owned(),
                    args: "--x".into(),
                    work_dir: Some(win_work.to_string_lossy().into_owned()),
                    hidden: false,
                },
                &f.game,
                &f.settings,
                &f.data,
                &f.overwrite,
                &Plan::default(),
                &f.mods_root,
                |_| Ok(fake_umu.clone()),
            )
            .unwrap();
            assert_eq!(command.get_program(), fake_umu.as_os_str());
            let args = command
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            assert_eq!(
                args,
                [
                    "cmd".to_string(),
                    "/c".to_string(),
                    windows_path(&f.prefix, &tool_file),
                    "--x".to_string()
                ]
            );
            assert_eq!(command.get_current_dir(), Some(win_work.as_path()));
            let env = command_env(&command);
            assert_eq!(env["WINEDLLOVERRIDES"], "dwmapi=n,b");
            let shared = env["PRESSURE_VESSEL_FILESYSTEMS_RW"]
                .split(':')
                .map(str::to_string)
                .collect::<Vec<_>>();
            assert!(
                shared.contains(&win_work.to_string_lossy().into_owned()),
                "missing work directory in {shared:?}"
            );
        }
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn command_validates_host_program_and_work_dir_paths() {
        let f = fixture("validate-command");
        let fake_umu = f.base.join("bin/umu-run");
        let tool = |path: String, work_dir: Option<String>| Tool {
            id: "t".into(),
            name: "T".into(),
            path,
            args: String::new(),
            work_dir,
            hidden: false,
        };
        let relative = command(
            &tool("relative/tool.sh".into(), None),
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &Plan::default(),
            &f.mods_root,
        )
        .err()
        .expect("missing relative program path must be rejected");
        assert!(
            relative.to_string().contains("Program file not found"),
            "relative program error: {relative:#}"
        );
        let missing = f.base.join("missing.sh");
        let error = command(
            &tool(missing.to_string_lossy().into_owned(), None),
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &Plan::default(),
            &f.mods_root,
        )
        .err()
        .expect("missing program file must be rejected");
        assert!(
            error.to_string().contains("Program file not found"),
            "missing program error: {error:#}"
        );
        let txt = f.base.join("tool.txt");
        std::fs::write(&txt, b"x").unwrap();
        let error = command(
            &tool(txt.to_string_lossy().into_owned(), None),
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &Plan::default(),
            &f.mods_root,
        )
        .err()
        .expect("unsupported tool extension must be rejected");
        assert!(
            error
                .to_string()
                .contains("Only .exe, .bat, .cmd and .sh files are supported."),
            "unsupported extension error: {error:#}"
        );
        let escaping = command(
            &tool("../escape.sh".into(), None),
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &Plan::default(),
            &f.mods_root,
        )
        .err()
        .expect("escaping relative program path must be rejected");
        assert!(
            escaping.to_string().contains("stay inside the game folder"),
            "escaping program error: {escaping:#}"
        );
        let script = f.base.join("run.sh");
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        let missing_work = f.base.join("missing-work-dir");
        let error = command(
            &tool(
                script.to_string_lossy().into_owned(),
                Some(missing_work.to_string_lossy().into_owned()),
            ),
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &Plan::default(),
            &f.mods_root,
        )
        .err()
        .expect("missing working directory must be rejected");
        assert!(
            error.to_string().contains("Working directory not found"),
            "missing work dir error: {error:#}"
        );
        let relative_work = command(
            &tool(
                script.to_string_lossy().into_owned(),
                Some("relative/work".into()),
            ),
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &Plan::default(),
            &f.mods_root,
        )
        .err()
        .expect("missing relative working directory must be rejected");
        assert!(
            relative_work
                .to_string()
                .contains("Working directory not found"),
            "relative work dir error: {relative_work:#}"
        );
        let escaping_work = command(
            &tool(
                script.to_string_lossy().into_owned(),
                Some("../outside".into()),
            ),
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &Plan::default(),
            &f.mods_root,
        )
        .err()
        .expect("escaping working directory must be rejected");
        assert!(
            escaping_work
                .to_string()
                .contains("stay inside the game folder"),
            "escaping work dir error: {escaping_work:#}"
        );
        let virtual_txt = plan_file("Stalker2/Tools/tool.txt", &txt);
        let error = command(
            &tool("Stalker2/Tools/tool.txt".into(), None),
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &virtual_txt,
            &f.mods_root,
        )
        .err()
        .expect("unsupported virtual extension must be rejected");
        assert!(
            error
                .to_string()
                .contains("Only .exe, .bat, .cmd and .sh files are supported."),
            "unsupported virtual extension error: {error:#}"
        );
        // The fake umu path is only used as a resolver result by seam tests.
        assert_eq!(
            command_with_umu(
                &tool(script.to_string_lossy().into_owned(), None),
                &f.game,
                &f.settings,
                &f.data,
                &f.overwrite,
                &Plan::default(),
                &f.mods_root,
                |_| Ok(fake_umu.clone()),
            )
            .unwrap()
            .get_program(),
            "sh"
        );
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn command_rejects_whiteouted_virtual_program_and_work_dir() {
        let f = fixture("whiteout");
        let whiteout = f.overwrite.join(".s2mm-whiteout");
        let mark = |rel: &str| {
            let marker = whiteout.join(rel);
            std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
            std::fs::write(marker, b"").unwrap();
        };

        let real_dir = f.game_root.join("Stalker2/Real Tools");
        std::fs::create_dir_all(&real_dir).unwrap();
        let real_program = real_dir.join("real.sh");
        std::fs::write(&real_program, "#!/bin/sh\nexit 0\n").unwrap();
        mark("Stalker2/Real Tools/real.sh");

        let hidden_dir = f.game_root.join("Stalker2/Hidden Tool");
        std::fs::create_dir_all(&hidden_dir).unwrap();
        std::fs::write(hidden_dir.join("run.sh"), "#!/bin/sh\nexit 0\n").unwrap();
        mark("Stalker2/Hidden Tool");

        let plan_target = "Stalker2/Tools/plan.sh";
        let plan_source = f.base.join("mods/plan/plan.sh");
        std::fs::create_dir_all(plan_source.parent().unwrap()).unwrap();
        std::fs::write(&plan_source, "#!/bin/sh\nexit 0\n").unwrap();
        mark(plan_target);
        let plan = plan_file(plan_target, &plan_source);

        let overlay_target = "Stalker2/Tools/overlay.sh";
        let overlay_path = crate::roots::overwrite_path(&f.overwrite, overlay_target).unwrap();
        std::fs::create_dir_all(overlay_path.parent().unwrap()).unwrap();
        std::fs::write(&overlay_path, "#!/bin/sh\nexit 0\n").unwrap();
        mark(overlay_target);

        let tool = |path: &str, work_dir: Option<&str>| Tool {
            id: "whiteout".into(),
            name: "Whiteout".into(),
            path: path.into(),
            args: String::new(),
            work_dir: work_dir.map(str::to_string),
            hidden: false,
        };

        for (label, configured) in [
            ("relative", "Stalker2/Real Tools/real.sh".to_string()),
            ("absolute", real_program.to_string_lossy().into_owned()),
        ] {
            let error = command(
                &tool(&configured, None),
                &f.game,
                &f.settings,
                &f.data,
                &f.overwrite,
                &Plan::default(),
                &f.mods_root,
            )
            .err()
            .unwrap_or_else(|| panic!("{label} whiteouted program must be rejected"));
            assert!(
                error.to_string().contains("Program file not found"),
                "{label} whiteouted program error: {error:#}"
            );
        }

        let error = command(
            &tool("Stalker2/Hidden Tool/run.sh", Some("Stalker2/Hidden Tool")),
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &Plan::default(),
            &f.mods_root,
        )
        .err()
        .expect("ancestor whiteout must reject a program inside the hidden directory");
        assert!(
            error.to_string().contains("Program file not found"),
            "ancestor whiteout program error: {error:#}"
        );

        let plain = f.base.join("run.sh");
        std::fs::write(&plain, "#!/bin/sh\nexit 0\n").unwrap();
        let error = command(
            &tool(&plain.to_string_lossy(), Some("Stalker2/Hidden Tool")),
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &Plan::default(),
            &f.mods_root,
        )
        .err()
        .expect("whiteouted working directory must be rejected");
        assert!(
            error.to_string().contains("Working directory not found"),
            "whiteouted working directory error: {error:#}"
        );

        for (label, configured) in [
            ("plan", "Stalker2/Tools/plan.sh".to_string()),
            ("overwrite", "Stalker2/Tools/overlay.sh".to_string()),
        ] {
            let error = command(
                &tool(&configured, None),
                &f.game,
                &f.settings,
                &f.data,
                &f.overwrite,
                &plan,
                &f.mods_root,
            )
            .err()
            .unwrap_or_else(|| panic!("{label} whiteouted program must be rejected"));
            assert!(
                error.to_string().contains("Program file not found"),
                "{label} whiteouted program error: {error:#}"
            );
        }

        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn resolve_paths_finds_overwrite_work_dirs_at_root_mappings() {
        let f = fixture("overwrite-root-workdir");
        let program_rel = "Stalker2/Tools/run.sh";
        let program = f.game_root.join(program_rel);
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, "#!/bin/sh\nexit 0\n").unwrap();
        for (storage, virtual_dir) in [
            ("~mods", "Stalker2/Content/Paks/~mods"),
            ("Win64/Tools", "Stalker2/Binaries/Win64/Tools"),
            ("GameRoot/Stalker2/Tools/Work", "Stalker2/Tools/Work"),
        ] {
            std::fs::create_dir_all(f.overwrite.join(storage)).unwrap();
            let tool = Tool {
                id: storage.into(),
                name: storage.into(),
                path: program_rel.into(),
                args: String::new(),
                work_dir: Some(virtual_dir.into()),
                hidden: false,
            };
            let resolved =
                resolve_paths(&tool, &f.game, &Plan::default(), &f.overwrite, &f.mods_root)
                    .unwrap();
            assert_eq!(
                resolved.work_dir,
                Some(f.game_root.join(virtual_dir)),
                "{storage}"
            );
        }
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn command_resolves_overwrite_programs_from_all_three_roots() {
        let f = fixture("overwrite-roots");
        for (storage, virtual_rel) in [
            (
                "~mods/Tools/rootmod.sh",
                "Stalker2/Content/Paks/~mods/Tools/rootmod.sh",
            ),
            (
                "Win64/Tools/win64.sh",
                "Stalker2/Binaries/Win64/Tools/win64.sh",
            ),
            ("GameRoot/Stalker2/Tools/game.sh", "Stalker2/Tools/game.sh"),
        ] {
            let path = f.overwrite.join(storage);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "#!/bin/sh\nexit 0\n").unwrap();
            let launched = command(
                &Tool {
                    id: storage.into(),
                    name: storage.into(),
                    path: virtual_rel.into(),
                    args: String::new(),
                    work_dir: None,
                    hidden: false,
                },
                &f.game,
                &f.settings,
                &f.data,
                &f.overwrite,
                &Plan::default(),
                &f.mods_root,
            )
            .unwrap();
            let args = launched
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            assert_eq!(
                args,
                [f.game_root.join(virtual_rel).to_string_lossy().into_owned()],
                "{storage}"
            );
        }
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn command_resolves_virtual_paths_from_plan_overwrite_and_game_folder() {
        let f = fixture("virtual-paths");
        let fake_umu = f.base.join("bin/umu-run");
        std::fs::create_dir_all(fake_umu.parent().unwrap()).unwrap();
        std::fs::write(&fake_umu, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&fake_umu, std::fs::Permissions::from_mode(0o755)).unwrap();

        let target = "Stalker2/Improving Stashes Loot/ISL Configurator.exe";
        let source = f.base.join("mods/isl/ISL Configurator.exe");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, b"MZ").unwrap();
        let plan = plan_file(target, &source);
        let virtual_program = f.game_root.join(target);
        assert!(!virtual_program.exists());
        let old_configured = f
            .game_root
            .join("STALKER2/Improving Stashes Loot/ISL Configurator.exe");
        let tool = Tool {
            id: "isl".into(),
            name: "ISL Configurator".into(),
            path: old_configured.to_string_lossy().into_owned(),
            args: "--x".into(),
            work_dir: Some("stalker2/improving stashes loot".into()),
            hidden: false,
        };
        let launched = command_with_umu(
            &tool,
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &plan,
            &f.mods_root,
            |_| Ok(fake_umu.clone()),
        )
        .unwrap();
        assert_eq!(launched.get_program(), fake_umu.as_os_str());
        let args = launched
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(
            args,
            [virtual_program.to_string_lossy().into_owned(), "--x".into()]
        );
        assert_eq!(
            launched.get_current_dir(),
            Some(f.game_root.join("Stalker2").as_path())
        );
        assert!(launched.get_current_dir().unwrap().is_dir());

        let default_cwd = command_with_umu(
            &Tool {
                work_dir: None,
                ..tool.clone()
            },
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &plan,
            &f.mods_root,
            |_| Ok(fake_umu.clone()),
        )
        .unwrap();
        assert_eq!(
            default_cwd.get_current_dir(),
            Some(f.game_root.join("Stalker2").as_path())
        );

        let overlay_relative = "Stalker2/Tools/Overwrite Tool/run.sh";
        let overlay_path = crate::roots::overwrite_path(&f.overwrite, overlay_relative).unwrap();
        std::fs::create_dir_all(overlay_path.parent().unwrap()).unwrap();
        std::fs::write(&overlay_path, "#!/bin/sh\nexit 0\n").unwrap();
        let overlay_program = f.game_root.join(overlay_relative);
        for configured in [
            overlay_relative.to_string(),
            overlay_program.to_string_lossy().into_owned(),
        ] {
            let launched = command(
                &Tool {
                    id: "overlay".into(),
                    name: "Overlay Tool".into(),
                    path: configured,
                    args: String::new(),
                    work_dir: None,
                    hidden: false,
                },
                &f.game,
                &f.settings,
                &f.data,
                &f.overwrite,
                &Plan::default(),
                &f.mods_root,
            )
            .unwrap();
            assert_eq!(launched.get_program(), "sh");
            let args = launched
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            assert_eq!(args, [overlay_program.to_string_lossy().into_owned()]);
            assert_eq!(
                launched.get_current_dir(),
                Some(f.game_root.join("Stalker2").as_path())
            );
            assert!(launched.get_current_dir().unwrap().is_dir());
        }

        let game_relative = "Stalker2/Real Tools/real.sh";
        let real = f.game_root.join(game_relative);
        std::fs::create_dir_all(real.parent().unwrap()).unwrap();
        std::fs::write(&real, "#!/bin/sh\nexit 0\n").unwrap();
        let launched = command(
            &Tool {
                id: "real".into(),
                name: "Real".into(),
                path: game_relative.into(),
                args: String::new(),
                work_dir: Some("Stalker2/Real Tools".into()),
                hidden: false,
            },
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &Plan::default(),
            &f.mods_root,
        )
        .unwrap();
        assert_eq!(
            launched.get_current_dir(),
            Some(f.game_root.join("Stalker2/Real Tools").as_path())
        );
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn command_falls_back_to_game_root_for_virtual_only_work_dir() {
        let f = fixture("virtual-only-cwd");
        let fake_umu = f.base.join("bin/umu-run");
        std::fs::create_dir_all(fake_umu.parent().unwrap()).unwrap();
        std::fs::write(&fake_umu, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&fake_umu, std::fs::Permissions::from_mode(0o755)).unwrap();

        let target = "Improving Stashes Loot/Tools/ISL Configurator.exe";
        let source = f.base.join("mods/isl/ISL Configurator.exe");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, b"MZ").unwrap();
        let plan = plan_file(target, &source);
        let virtual_program = f.game_root.join(target);
        let virtual_work_dir = f.game_root.join("Improving Stashes Loot");
        assert!(!virtual_program.exists());
        assert!(!virtual_work_dir.exists());
        let tool = Tool {
            id: "isl".into(),
            name: "ISL Configurator".into(),
            path: target.into(),
            args: "--x".into(),
            work_dir: Some("Improving Stashes Loot".into()),
            hidden: false,
        };
        let launched = command_with_umu(
            &tool,
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &plan,
            &f.mods_root,
            |_| Ok(fake_umu.clone()),
        )
        .unwrap();
        assert_eq!(
            launched
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            [virtual_program.to_string_lossy().into_owned(), "--x".into()]
        );
        assert_eq!(launched.get_current_dir(), Some(f.game_root.as_path()));
        assert!(launched.get_current_dir().unwrap().is_dir());

        let default_cwd = command_with_umu(
            &Tool {
                work_dir: None,
                ..tool.clone()
            },
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &plan,
            &f.mods_root,
            |_| Ok(fake_umu.clone()),
        )
        .unwrap();
        assert_eq!(default_cwd.get_current_dir(), Some(f.game_root.as_path()));
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn splits_quoted_arguments() {
        assert_eq!(
            split_args(r#"-foo "C:\My Tools\x.exe" 'bar baz'"#),
            vec!["-foo", r"C:\My Tools\x.exe", "bar baz"]
        );
        assert_eq!(split_args(""), Vec::<String>::new());
        assert_eq!(split_args(r#""quoted only""#), vec!["quoted only"]);
    }

    #[test]
    fn converts_paths_to_wine_names() {
        assert_eq!(
            windows_path(
                Path::new("/prefix"),
                Path::new("/prefix/drive_c/Games/My Tool/tool.bat")
            ),
            r"C:\Games\My Tool\tool.bat"
        );
        assert_eq!(
            windows_path(Path::new("/prefix"), Path::new("/opt/tool.exe")),
            r"Z:\opt\tool.exe"
        );
    }

    #[test]
    fn converts_paths_inside_compatdata_prefix_drive_c() {
        let base = std::env::temp_dir().join(format!("s2mm-tools-prefix-{}", uuid::Uuid::new_v4()));
        let compat = base.join("steamapps/compatdata/1643320");
        let tool = compat.join("pfx/drive_c/Games/My Tool/tool.bat");
        std::fs::create_dir_all(tool.parent().unwrap()).unwrap();
        std::fs::write(&tool, b"@echo off\n").unwrap();
        assert_eq!(windows_path(&compat, &tool), r"C:\Games\My Tool\tool.bat");
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn validates_existing_supported_files() {
        let dir = std::env::temp_dir().join(format!("s2mm-tools-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("tool.exe");
        let txt = dir.join("tool.txt");
        std::fs::write(&exe, b"x").unwrap();
        std::fs::write(&txt, b"x").unwrap();
        assert_eq!(validated_path(exe.to_str().unwrap()).unwrap(), exe);
        assert!(validated_path(txt.to_str().unwrap()).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn command_accepts_game_relative_program_and_defaults_cwd_to_its_folder() {
        let f = fixture("relative-virtual");
        let script_rel = "Stalker2/Tools/Run Tool/run.sh";
        let script = f.game_root.join(script_rel);
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        let tool = Tool {
            id: "rel".into(),
            name: "Relative".into(),
            path: script_rel.into(),
            args: String::new(),
            work_dir: None,
            hidden: false,
        };
        let command = command(
            &tool,
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &Plan::default(),
            &f.mods_root,
        )
        .unwrap();
        assert_eq!(command.get_current_dir(), Some(script.parent().unwrap()));
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn command_maps_mod_library_program_and_work_dir_to_virtual_plan_targets() {
        let f = fixture("library-map");
        let library = library_fixture(&f, "ISL");
        let fake_umu = f.base.join("bin/umu-run");
        std::fs::create_dir_all(fake_umu.parent().unwrap()).unwrap();
        std::fs::write(&fake_umu, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&fake_umu, std::fs::Permissions::from_mode(0o755)).unwrap();
        let virtual_program = f
            .game_root
            .join("Stalker2/Content/Paks/~mods/ISL/sub/tool.exe");
        assert!(!virtual_program.exists());
        let tool = Tool {
            id: "isl".into(),
            name: "ISL Configurator".into(),
            path: library.program.to_string_lossy().into_owned(),
            args: "--x".into(),
            work_dir: Some(library.files_dir.to_string_lossy().into_owned()),
            hidden: false,
        };
        for platform in [Platform::Gog, Platform::Steam] {
            let mut settings = f.settings.clone();
            settings.platform = platform;
            let mut game = f.game.clone();
            game.platform = platform;
            let launched = command_with_umu(
                &tool,
                &game,
                &settings,
                &f.data,
                &f.overwrite,
                &library.plan,
                &f.mods_root,
                |_| Ok(fake_umu.clone()),
            )
            .unwrap();
            assert_eq!(launched.get_program(), fake_umu.as_os_str());
            let args = launched
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            assert_eq!(
                args,
                [virtual_program.to_string_lossy().into_owned(), "--x".into()],
                "{platform:?} must launch the mapped virtual program, not {}",
                library.program.display()
            );
            assert_ne!(
                args[0],
                library.program.to_string_lossy(),
                "{platform:?} must never launch the physical library file"
            );
            assert_eq!(
                launched.get_current_dir(),
                Some(f.game_root.join("Stalker2/Content/Paks").as_path()),
                "{platform:?} workdir must fall back to the nearest existing physical game ancestor"
            );
            let env = command_env(&launched);
            assert_eq!(env["S2MM_VFS_ROOT"], f.game_root.to_string_lossy());
            assert_eq!(env["S2MM_VFS_UPPER"], f.overwrite.to_string_lossy());
            assert_eq!(
                env["S2MM_VFS_UPPER_ROOTS"],
                "Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=Win64|=GameRoot"
            );
            assert_eq!(
                env["S2MM_VFS_LAYER"],
                f.data.join("vfs/layers/merged").to_string_lossy()
            );
            assert!(
                env["LD_PRELOAD"].contains("s2mm-vfs.so"),
                "{platform:?} VFS shim preload must stay set: {:?}",
                env.get("LD_PRELOAD")
            );
        }
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn command_rejects_mod_library_program_absent_from_active_plan() {
        let f = fixture("library-inactive-program");
        let source = f.mods_root.join("Disabled/tool.exe");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, b"MZ").unwrap();
        let winner = f.mods_root.join("Winner/tool.exe");
        std::fs::create_dir_all(winner.parent().unwrap()).unwrap();
        std::fs::write(&winner, b"MZ").unwrap();
        let covered = plan_file("Stalker2/Content/Paks/~mods/Disabled/sub/tool.exe", &winner);
        let tool = Tool {
            id: "disabled".into(),
            name: "Disabled".into(),
            path: source.to_string_lossy().into_owned(),
            args: String::new(),
            work_dir: None,
            hidden: false,
        };
        for (label, plan) in [("unmapped", Plan::default()), ("covered", covered)] {
            let error = command_with_umu(
                &tool,
                &f.game,
                &f.settings,
                &f.data,
                &f.overwrite,
                &plan,
                &f.mods_root,
                |_| Ok(PathBuf::from("/nonexistent/umu-run")),
            )
            .err()
            .unwrap_or_else(|| panic!("{label} library program must produce no command"));
            let text = error.to_string();
            assert!(
                text.contains("The tool file is inside the mod library but not active in the current profile:"),
                "{label} error: {text:#}"
            );
            assert!(
                text.contains(&source.to_string_lossy().to_string()),
                "{label} error must name the physical source: {text:#}"
            );
        }
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn command_rejects_whiteouted_mapped_mod_library_program() {
        let f = fixture("library-whiteout");
        let library = library_fixture(&f, "ISL");
        let marker = f.overwrite.join(".s2mm-whiteout").join(&library.target);
        std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
        std::fs::write(&marker, b"").unwrap();
        let tool = Tool {
            id: "isl".into(),
            name: "ISL".into(),
            path: library.program.to_string_lossy().into_owned(),
            args: String::new(),
            work_dir: None,
            hidden: false,
        };
        let error = command_with_umu(
            &tool,
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &library.plan,
            &f.mods_root,
            |_| Ok(PathBuf::from("/nonexistent/umu-run")),
        )
        .err()
        .expect("whiteouted mapped library program must produce no command");
        let text = error.to_string();
        assert!(
            text.contains(
                "The tool file is inside the mod library but not active in the current profile:"
            ),
            "whiteouted library program error: {text:#}"
        );
        assert!(
            text.contains(&library.program.to_string_lossy().to_string()),
            "whiteouted library program error must name the physical source: {text:#}"
        );
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn command_rejects_whiteouted_mapped_mod_library_work_dir() {
        let f = fixture("library-workdir-whiteout");
        let library = library_fixture(&f, "ISL");
        let mapped_prefix = "Stalker2/Content/Paks/~mods/ISL";
        let marker = f.overwrite.join(".s2mm-whiteout").join(mapped_prefix);
        std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
        std::fs::write(&marker, b"").unwrap();
        let script = f.base.join("run.sh");
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        let tool = Tool {
            id: "isl".into(),
            name: "ISL".into(),
            path: script.to_string_lossy().into_owned(),
            args: String::new(),
            work_dir: Some(library.files_dir.to_string_lossy().into_owned()),
            hidden: false,
        };
        let error = command(
            &tool,
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &library.plan,
            &f.mods_root,
        )
        .err()
        .expect("whiteouted mapped library workdir must produce no command");
        let text = error.to_string();
        assert!(
            text.contains("The working directory is inside the mod library but not active in the current profile:"),
            "whiteouted library workdir error: {text:#}"
        );
        assert!(
            text.contains(&library.files_dir.to_string_lossy().to_string()),
            "whiteouted library workdir error must name the physical directory: {text:#}"
        );
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn mapped_virtual_dir_matches_ascii_case_insensitive_suffix_and_allows_game_root_prefix() {
        let f = fixture("library-workdir-mapping");
        let files_dir = f.mods_root.join("isl");
        let source = files_dir.join("Sub/Tool.exe");
        std::fs::create_dir_all(source.parent().unwrap()).unwrap();
        std::fs::write(&source, b"MZ").unwrap();
        let plan = plan_file("Stalker2/Content/Paks/~mods/ISL/sub/tool.exe", &source);
        assert_eq!(
            mapped_virtual_dir_for_library_source(&plan, &files_dir).as_deref(),
            Some("Stalker2/Content/Paks/~mods/ISL"),
            "suffix matching must be ASCII case-insensitive and preserve target prefix casing"
        );

        let root_files = f.mods_root.join("root");
        let root_source = root_files.join("Sub/Tool.exe");
        std::fs::create_dir_all(root_source.parent().unwrap()).unwrap();
        std::fs::write(&root_source, b"MZ").unwrap();
        let root_plan = plan_file("sub/tool.exe", &root_source);
        assert_eq!(
            mapped_virtual_dir_for_library_source(&root_plan, &root_files).as_deref(),
            Some(""),
            "a target equal to the relative source suffix maps the workdir to the game root"
        );

        let script = f.base.join("run.sh");
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        let launched = command(
            &Tool {
                id: "root".into(),
                name: "Root".into(),
                path: script.to_string_lossy().into_owned(),
                args: String::new(),
                work_dir: Some(root_files.to_string_lossy().into_owned()),
                hidden: false,
            },
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &root_plan,
            &f.mods_root,
        )
        .unwrap();
        assert_eq!(launched.get_current_dir(), Some(f.game_root.as_path()));
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn command_rejects_mod_library_work_dir_absent_or_ambiguous_in_plan() {
        let f = fixture("library-inactive-workdir");
        let script = f.base.join("run.sh");
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        let tool_for = |work_dir: &Path| Tool {
            id: "work".into(),
            name: "Work".into(),
            path: script.to_string_lossy().into_owned(),
            args: String::new(),
            work_dir: Some(work_dir.to_string_lossy().into_owned()),
            hidden: false,
        };

        let empty_dir = f.mods_root.join("Empty");
        std::fs::create_dir_all(&empty_dir).unwrap();

        let ambiguous = f.mods_root.join("Ambiguous");
        let first = ambiguous.join("one/one.exe");
        let second = ambiguous.join("two/two.exe");
        for file in [&first, &second] {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, b"MZ").unwrap();
        }
        let mut ambiguous_plan = plan_file("Stalker2/Content/Paks/~mods/One/one/one.exe", &first);
        ambiguous_plan.files.push(PlannedFile {
            mod_id: "two".into(),
            src: second,
            logical: "two/two.exe".into(),
            target: "Stalker2/Other/two/two.exe".into(),
            kind: TargetKind::GameFile,
            size: 0,
            mtime: 0,
        });

        let mismatched = f.mods_root.join("Mismatched");
        let mismatched_file = mismatched.join("sub/tool.exe");
        std::fs::create_dir_all(mismatched_file.parent().unwrap()).unwrap();
        std::fs::write(&mismatched_file, b"MZ").unwrap();
        let mismatched_plan = plan_file(
            "Stalker2/Content/Paks/~mods/Mismatched/other.exe",
            &mismatched_file,
        );

        for (label, plan, work_dir) in [
            ("no planned files", Plan::default(), empty_dir),
            ("conflicting prefixes", ambiguous_plan, ambiguous),
            ("conflicting suffixes", mismatched_plan, mismatched),
        ] {
            let error = command(
                &tool_for(&work_dir),
                &f.game,
                &f.settings,
                &f.data,
                &f.overwrite,
                &plan,
                &f.mods_root,
            )
            .err()
            .unwrap_or_else(|| panic!("{label} library workdir must produce no command"));
            let text = error.to_string();
            assert!(
                text.contains("The working directory is inside the mod library but not active in the current profile:"),
                "{label} error: {text:#}"
            );
            assert!(
                text.contains(&work_dir.to_string_lossy().to_string()),
                "{label} error must name the physical directory: {text:#}"
            );
        }
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn command_keeps_external_host_paths_physical() {
        let f = fixture("external-host-paths");
        let host_dir = f.base.join("host tools");
        std::fs::create_dir_all(&host_dir).unwrap();
        let program = host_dir.join("run.sh");
        std::fs::write(&program, "#!/bin/sh\nexit 0\n").unwrap();
        let work_dir = f.base.join("host work");
        std::fs::create_dir_all(&work_dir).unwrap();
        let tool = Tool {
            id: "host".into(),
            name: "Host".into(),
            path: program.to_string_lossy().into_owned(),
            args: String::new(),
            work_dir: Some(work_dir.to_string_lossy().into_owned()),
            hidden: false,
        };
        let launched = command(
            &tool,
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            &Plan::default(),
            &f.mods_root,
        )
        .unwrap();
        assert_eq!(launched.get_program(), "sh");
        let args = launched
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(args, [program.to_string_lossy().into_owned()]);
        assert_eq!(launched.get_current_dir(), Some(work_dir.as_path()));
        std::fs::remove_dir_all(&f.base).unwrap();
    }
}
