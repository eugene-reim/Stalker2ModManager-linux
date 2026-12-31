//! Classifies extracted archive trees into root-keyed install routes.

use crate::archive::PAK_EXTS;
use crate::layout::{is_checksum_metadata, is_junk, DOC_EXTS, STRUCTURAL};
use crate::roots::{root_path_to_virtual, validate_relative, virtual_to_root_path};
use crate::util::ext_lower;
use std::collections::HashSet;

const ROOT_BINARY_EXTS: [&str; 7] = ["dll", "asi", "ini", "json", "toml", "cfg", "yaml"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutedFile {
    pub src: String,
    pub dest: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejectReason {
    RootBinary,
    RootScript,
    Fomod,
    MixedRoots,
    UnknownPackaging,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallRoute {
    Rooted(Vec<RoutedFile>),
    Rejected(RejectReason),
}

fn detect_wrapper(paths: &[String]) -> Option<String> {
    let mut wrapper: Option<&str> = None;
    for path in paths {
        let mut parts = path.split('/');
        let first = parts.next()?;
        if parts.next().is_none() {
            return None;
        }
        match wrapper {
            None => wrapper = Some(first),
            Some(existing) if existing == first => {}
            Some(_) => return None,
        }
    }
    let wrapper = wrapper?;
    if wrapper.eq_ignore_ascii_case("stalker2") {
        return None;
    }
    Some(wrapper.to_string())
}

fn all_under_stalker2(paths: &[String]) -> bool {
    paths.iter().all(|path| {
        path.split('/')
            .next()
            .is_some_and(|first| first.eq_ignore_ascii_case("stalker2"))
    })
}

fn is_scripts_main(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    parts.len() == 2
        && parts[0].eq_ignore_ascii_case("scripts")
        && parts[1].eq_ignore_ascii_case("main.lua")
}

fn is_structural_top(rel: &str) -> bool {
    rel.split_once('/').is_some_and(|(top, _)| {
        STRUCTURAL
            .iter()
            .any(|structural| structural.eq_ignore_ascii_case(top))
    })
}

fn is_root_binary(rel: &str) -> bool {
    !rel.contains('/') && ROOT_BINARY_EXTS.contains(&ext_lower(rel).as_str())
}

fn finish(mut routed: Vec<RoutedFile>) -> InstallRoute {
    routed.sort_by(|left, right| left.src.cmp(&right.src));
    let mut seen = HashSet::new();
    for file in &routed {
        if !seen.insert(file.dest.clone()) || root_path_to_virtual(&file.dest).is_err() {
            return InstallRoute::Rejected(RejectReason::UnknownPackaging);
        }
    }
    InstallRoute::Rooted(routed)
}

pub fn classify(files: &[String]) -> InstallRoute {
    let mut paths = Vec::new();
    for raw in files {
        let normalized = raw.replace('\\', "/");
        if normalized.eq_ignore_ascii_case("meta.ini") {
            continue;
        }
        if normalized.split('/').any(is_junk) {
            continue;
        }
        if validate_relative(&normalized).is_err() {
            return InstallRoute::Rejected(RejectReason::UnknownPackaging);
        }
        paths.push(normalized);
    }
    if paths.is_empty() {
        return InstallRoute::Rejected(RejectReason::UnknownPackaging);
    }
    if paths.iter().any(|path| {
        path.split('/')
            .any(|part| part.eq_ignore_ascii_case("fomod"))
    }) {
        return InstallRoute::Rejected(RejectReason::Fomod);
    }
    if paths.iter().any(|path| is_scripts_main(path)) {
        return InstallRoute::Rejected(RejectReason::RootScript);
    }

    let wrapper = detect_wrapper(&paths);
    if wrapper.is_none() && all_under_stalker2(&paths) {
        let mut routed = Vec::with_capacity(paths.len());
        for src in &paths {
            match virtual_to_root_path(src) {
                Ok(dest) => routed.push(RoutedFile {
                    src: src.clone(),
                    dest,
                }),
                Err(_) => return InstallRoute::Rejected(RejectReason::UnknownPackaging),
            }
        }
        return finish(routed);
    }

    if let Some(wrapper) = wrapper {
        let inner: Vec<(String, String)> = paths
            .iter()
            .map(|src| {
                let rest = src[wrapper.len() + 1..].to_string();
                (src.clone(), rest)
            })
            .collect();
        for (_, rest) in &inner {
            let top = rest.split('/').next().unwrap_or_default();
            if top.eq_ignore_ascii_case("stalker2") {
                return InstallRoute::Rejected(RejectReason::UnknownPackaging);
            }
            if STRUCTURAL
                .iter()
                .any(|structural| structural.eq_ignore_ascii_case(top))
            {
                return InstallRoute::Rejected(RejectReason::MixedRoots);
            }
        }
        if inner.iter().any(|(_, rest)| is_scripts_main(rest)) {
            return InstallRoute::Rejected(RejectReason::RootScript);
        }
        if inner
            .iter()
            .any(|(_, rest)| PAK_EXTS.contains(&ext_lower(rest).as_str()))
        {
            let routed = inner
                .into_iter()
                .map(|(src, rest)| RoutedFile {
                    dest: format!("~mods/{wrapper}/{rest}"),
                    src,
                })
                .collect();
            return finish(routed);
        }
        if inner.iter().any(|(_, rest)| is_root_binary(rest)) {
            return InstallRoute::Rejected(RejectReason::RootBinary);
        }
        return InstallRoute::Rejected(RejectReason::UnknownPackaging);
    }

    let has_root_pak = paths
        .iter()
        .any(|path| !path.contains('/') && PAK_EXTS.contains(&ext_lower(path).as_str()));
    let all_flat_allowed = paths.iter().all(|path| {
        if path.contains('/') {
            return false;
        }
        let ext = ext_lower(path);
        PAK_EXTS.contains(&ext.as_str())
            || DOC_EXTS.contains(&ext.as_str())
            || is_checksum_metadata(path)
    });
    if has_root_pak && all_flat_allowed {
        let routed = paths
            .iter()
            .map(|src| RoutedFile {
                src: src.clone(),
                dest: format!("~mods/{src}"),
            })
            .collect();
        return finish(routed);
    }
    if paths.iter().any(|path| is_root_binary(path)) {
        return InstallRoute::Rejected(RejectReason::RootBinary);
    }
    if paths.iter().any(|path| is_scripts_main(path)) {
        return InstallRoute::Rejected(RejectReason::RootScript);
    }
    if paths.iter().any(|path| is_structural_top(path)) {
        return InstallRoute::Rejected(RejectReason::MixedRoots);
    }
    InstallRoute::Rejected(RejectReason::UnknownPackaging)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(files: &[&str]) -> InstallRoute {
        classify(&files.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    fn assert_rooted(files: &[&str], mut expected: Vec<(&str, &str)>) {
        expected.sort_by(|a, b| a.0.cmp(b.0));
        let expected: Vec<RoutedFile> = expected
            .into_iter()
            .map(|(src, dest)| RoutedFile {
                src: src.to_string(),
                dest: dest.to_string(),
            })
            .collect();
        assert_eq!(route(files), InstallRoute::Rooted(expected));
    }

    #[test]
    fn wrapper_with_pak_routes_all_files_and_companions() {
        assert_rooted(
            &[
                "Improving Stashes Loot/isl.pak",
                "Improving Stashes Loot/isl.exe",
                "Improving Stashes Loot/readme.txt",
            ],
            vec![
                (
                    "Improving Stashes Loot/isl.pak",
                    "~mods/Improving Stashes Loot/isl.pak",
                ),
                (
                    "Improving Stashes Loot/isl.exe",
                    "~mods/Improving Stashes Loot/isl.exe",
                ),
                (
                    "Improving Stashes Loot/readme.txt",
                    "~mods/Improving Stashes Loot/readme.txt",
                ),
            ],
        );
    }

    #[test]
    fn flat_pak_archive_routes_under_mods() {
        assert_rooted(
            &["a.pak", "a.ucas", "readme.txt", "checksum.sha512"],
            vec![
                ("a.pak", "~mods/a.pak"),
                ("a.ucas", "~mods/a.ucas"),
                ("readme.txt", "~mods/readme.txt"),
                ("checksum.sha512", "~mods/checksum.sha512"),
            ],
        );
    }

    #[test]
    fn explicit_stalker2_tree_routes_by_roots() {
        assert_rooted(
            &[
                "Stalker2/Content/Paks/~mods/X/a.pak",
                "Stalker2/Binaries/Win64/winmm.dll",
                "Stalker2/Engine.ini",
            ],
            vec![
                ("Stalker2/Content/Paks/~mods/X/a.pak", "~mods/X/a.pak"),
                ("Stalker2/Binaries/Win64/winmm.dll", "Win64/winmm.dll"),
                ("Stalker2/Engine.ini", "GameRoot/Stalker2/Engine.ini"),
            ],
        );
    }

    #[test]
    fn wrapper_around_explicit_stalker2_is_unknown_packaging() {
        assert_eq!(
            route(&[
                "Wrapper/Stalker2/Content/Paks/~mods/X/a.pak",
                "Wrapper/Stalker2/Engine.ini",
            ]),
            InstallRoute::Rejected(RejectReason::UnknownPackaging)
        );
        assert_eq!(
            route(&["Wrapper/stalker2/Engine.ini"]),
            InstallRoute::Rejected(RejectReason::UnknownPackaging)
        );
    }

    #[test]
    fn root_binary_and_config_archives_are_rejected() {
        assert_eq!(
            route(&["foo.dll"]),
            InstallRoute::Rejected(RejectReason::RootBinary)
        );
        assert_eq!(
            route(&["plugin.asi"]),
            InstallRoute::Rejected(RejectReason::RootBinary)
        );
        assert_eq!(
            route(&["settings.ini"]),
            InstallRoute::Rejected(RejectReason::RootBinary)
        );
        assert_eq!(
            route(&["a.pak", "foo.dll"]),
            InstallRoute::Rejected(RejectReason::RootBinary)
        );
        assert_eq!(
            route(&["a.pak", "plugin.asi"]),
            InstallRoute::Rejected(RejectReason::RootBinary)
        );
        assert_eq!(
            route(&["a.pak", "config.yaml"]),
            InstallRoute::Rejected(RejectReason::RootBinary)
        );
        assert_eq!(
            route(&["Mod/foo.dll"]),
            InstallRoute::Rejected(RejectReason::RootBinary)
        );
        assert_eq!(
            route(&["Mod/config.json"]),
            InstallRoute::Rejected(RejectReason::RootBinary)
        );
    }

    #[test]
    fn root_scripts_are_rejected() {
        assert_eq!(
            route(&["Scripts/main.lua"]),
            InstallRoute::Rejected(RejectReason::RootScript)
        );
        assert_eq!(
            route(&["scripts/MAIN.LUA"]),
            InstallRoute::Rejected(RejectReason::RootScript)
        );
        assert_eq!(
            route(&["a.pak", "Scripts/main.lua"]),
            InstallRoute::Rejected(RejectReason::RootScript)
        );
        assert_eq!(
            route(&["Mod/Scripts/main.lua"]),
            InstallRoute::Rejected(RejectReason::RootScript)
        );
        assert_eq!(
            route(&["Scripts/a.pak", "Scripts/main.lua"]),
            InstallRoute::Rejected(RejectReason::RootScript)
        );
    }

    #[test]
    fn scripts_wrapper_with_pak_routes_under_mods() {
        assert_rooted(
            &["Scripts/a.pak", "Scripts/a.ucas", "Scripts/readme.txt"],
            vec![
                ("Scripts/a.pak", "~mods/Scripts/a.pak"),
                ("Scripts/a.ucas", "~mods/Scripts/a.ucas"),
                ("Scripts/readme.txt", "~mods/Scripts/readme.txt"),
            ],
        );
    }

    #[test]
    fn fomod_component_is_rejected_first() {
        assert_eq!(
            route(&["fomod/ModuleConfig.xml", "a.pak"]),
            InstallRoute::Rejected(RejectReason::Fomod)
        );
        assert_eq!(
            route(&["Mod/FOMOD/ModuleConfig.xml"]),
            InstallRoute::Rejected(RejectReason::Fomod)
        );
    }

    #[test]
    fn mixed_roots_are_rejected() {
        assert_eq!(
            route(&["Stalker2/Content/Paks/~mods/a.pak", "Content/Paks/b.pak"]),
            InstallRoute::Rejected(RejectReason::MixedRoots)
        );
        assert_eq!(
            route(&["a.pak", "Content/foo.txt"]),
            InstallRoute::Rejected(RejectReason::MixedRoots)
        );
        assert_eq!(
            route(&["Wrapper/Content/Paks/a.pak"]),
            InstallRoute::Rejected(RejectReason::MixedRoots)
        );
        assert_eq!(
            route(&["Wrapper/Binaries/Win64/foo.dll"]),
            InstallRoute::Rejected(RejectReason::MixedRoots)
        );
    }

    #[test]
    fn docs_only_and_empty_inputs_are_unknown_packaging() {
        assert_eq!(
            route(&["readme.txt", "guide.md", "checksum.sha512"]),
            InstallRoute::Rejected(RejectReason::UnknownPackaging)
        );
        assert_eq!(
            route(&["Mod/readme.txt"]),
            InstallRoute::Rejected(RejectReason::UnknownPackaging)
        );
        assert_eq!(
            route(&[]),
            InstallRoute::Rejected(RejectReason::UnknownPackaging)
        );
    }

    #[test]
    fn non_pak_nested_flat_content_is_unknown_packaging() {
        assert_eq!(
            route(&["Mod/sub/foo.dll"]),
            InstallRoute::Rejected(RejectReason::UnknownPackaging)
        );
        assert_eq!(
            route(&["a.pak", "docs/readme.txt"]),
            InstallRoute::Rejected(RejectReason::UnknownPackaging)
        );
        assert_eq!(
            route(&["a.pak", "Scripts/other.lua"]),
            InstallRoute::Rejected(RejectReason::UnknownPackaging)
        );
    }

    #[test]
    fn case_insensitive_stalker2_and_backslash_paths_route() {
        assert_rooted(
            &[
                "stalker2\\Content\\Paks\\~mods\\X\\a.pak",
                "STALKER2/Binaries/Win64/winmm.dll",
                "StAlKeR2/Engine.ini",
            ],
            vec![
                ("stalker2/Content/Paks/~mods/X/a.pak", "~mods/X/a.pak"),
                ("STALKER2/Binaries/Win64/winmm.dll", "Win64/winmm.dll"),
                ("StAlKeR2/Engine.ini", "GameRoot/StAlKeR2/Engine.ini"),
            ],
        );
        assert_rooted(
            &[
                "Improving Stashes Loot\\isl.pak",
                "Improving Stashes Loot\\readme.txt",
            ],
            vec![
                (
                    "Improving Stashes Loot/isl.pak",
                    "~mods/Improving Stashes Loot/isl.pak",
                ),
                (
                    "Improving Stashes Loot/readme.txt",
                    "~mods/Improving Stashes Loot/readme.txt",
                ),
            ],
        );
    }

    #[test]
    fn invalid_or_escaping_paths_are_rejected_without_escaping_dests() {
        let cases: Vec<&[&str]> = vec![
            &["../evil.pak"],
            &["a.pak", "../evil.pak"],
            &["/abs/a.pak"],
            &["Stalker2/../../evil.pak"],
            &[".s2mm-x/a.pak"],
            &["C:/evil.pak"],
            &["a/./b.pak"],
            &["a//b.pak"],
            &["Stalker2/Content/Paks/~mods"],
        ];
        for files in cases {
            let route = route(files);
            assert!(
                matches!(
                    route,
                    InstallRoute::Rejected(RejectReason::UnknownPackaging)
                ),
                "expected UnknownPackaging for {files:?}, got {route:?}"
            );
        }
    }

    #[test]
    fn root_meta_ini_and_junk_components_are_ignored() {
        assert_rooted(
            &[
                "meta.ini",
                "a.pak",
                "__MACOSX/a.pak",
                ".DS_Store",
                "Thumbs.db",
            ],
            vec![("a.pak", "~mods/a.pak")],
        );
        assert_rooted(
            &["Mod/meta.ini", "Mod/a.pak"],
            vec![
                ("Mod/meta.ini", "~mods/Mod/meta.ini"),
                ("Mod/a.pak", "~mods/Mod/a.pak"),
            ],
        );
        assert_eq!(
            route(&["meta.ini", "__MACOSX/foo.pak", ".ds_store", "thumbs.db"]),
            InstallRoute::Rejected(RejectReason::UnknownPackaging)
        );
    }

    #[test]
    fn duplicate_dests_are_rejected() {
        assert_eq!(
            route(&["a.pak", "a.pak"]),
            InstallRoute::Rejected(RejectReason::UnknownPackaging)
        );
        assert_eq!(
            route(&[
                "Stalker2/Content/Paks/~mods/X/a.pak",
                "Stalker2/content/paks/~mods/X/a.pak",
            ]),
            InstallRoute::Rejected(RejectReason::UnknownPackaging)
        );
    }

    #[test]
    fn wrapper_allows_nested_pak_archives() {
        assert_rooted(
            &["Mod/sub/a.pak", "Mod/sub/readme.txt"],
            vec![
                ("Mod/sub/a.pak", "~mods/Mod/sub/a.pak"),
                ("Mod/sub/readme.txt", "~mods/Mod/sub/readme.txt"),
            ],
        );
    }

    #[test]
    fn flat_root_accepts_uppercase_pak_and_docs() {
        assert_rooted(
            &["A.PAK", "README.MD", "CHECKSUM.SHA512"],
            vec![
                ("A.PAK", "~mods/A.PAK"),
                ("README.MD", "~mods/README.MD"),
                ("CHECKSUM.SHA512", "~mods/CHECKSUM.SHA512"),
            ],
        );
    }
}
