//! Shared fixed root mapping between virtual game-relative paths and physical root paths.
//!
//! Physical consumers:
//! - root-layout mod library: `mods/<id>/files/<root>/<rel>`
//! - Overwrite and VFS upper storage (later task): `<data>/overwrite/<root>/<rel>`
//!
//! Virtual logical paths stay game-relative (for example
//! `Stalker2/Content/Paks/~mods/Foo.pak`).

use anyhow::{bail, Result};

/// Root folder name -> virtual game-relative prefix. `GameRoot` uses the empty
/// prefix and therefore matches everything not owned by a longer prefix.
pub const ROOT_TABLE: [(&str, &str); 3] = [
    ("~mods", "Stalker2/Content/Paks/~mods"),
    ("Win64", "Stalker2/Binaries/Win64"),
    ("GameRoot", ""),
];

fn validate_relative(path: &str) -> Result<Vec<String>> {
    if path.is_empty() {
        bail!("Path must not be empty");
    }
    let normalized = path.replace('\\', "/");
    if normalized.starts_with('/') {
        bail!("Path must be relative: {path}");
    }
    if normalized.contains('\0') {
        bail!("Path contains an invalid NUL character");
    }
    let mut parts = Vec::new();
    for part in normalized.split('/') {
        if part.is_empty() {
            bail!("Path contains an empty component: {path}");
        }
        if part == "." || part == ".." {
            bail!("Path contains an invalid component: {path}");
        }
        if part.contains(':') {
            bail!("Path contains a drive prefix: {path}");
        }
        if part.to_ascii_lowercase().starts_with(".s2mm-") {
            bail!("Path contains a reserved internal component: {path}");
        }
        parts.push(part.to_string());
    }
    Ok(parts)
}

/// Converts a full game-relative virtual path to `<root>/<rel>` using the
/// longest matching virtual prefix. Prefix comparison is case-insensitive while
/// the relative path keeps its original casing.
pub fn virtual_to_root_path(virtual_rel: &str) -> Result<String> {
    let parts = validate_relative(virtual_rel)?;
    let mut best: Option<(usize, &str)> = None;
    for (root, prefix) in ROOT_TABLE {
        if prefix.is_empty() {
            continue;
        }
        let prefix_parts: Vec<&str> = prefix.split('/').collect();
        let matches = parts.len() >= prefix_parts.len()
            && parts
                .iter()
                .zip(prefix_parts.iter())
                .all(|(left, right)| left.eq_ignore_ascii_case(right));
        if !matches {
            continue;
        }
        if parts.len() == prefix_parts.len() {
            bail!("Virtual path points at root {root} without a relative path: {virtual_rel}");
        }
        if best
            .map(|(len, _)| prefix_parts.len() > len)
            .unwrap_or(true)
        {
            best = Some((prefix_parts.len(), root));
        }
    }
    if let Some((len, root)) = best {
        return Ok(format!("{root}/{}", parts[len..].join("/")));
    }
    let game_root = ROOT_TABLE
        .iter()
        .find(|(_, prefix)| prefix.is_empty())
        .map(|(root, _)| *root)
        .ok_or_else(|| anyhow::anyhow!("Missing GameRoot mapping"))?;
    Ok(format!("{game_root}/{}", parts.join("/")))
}

/// Inverse of [`virtual_to_root_path`]: validates the root folder and maps
/// `<root>/<rel>` back to a full game-relative virtual path.
pub fn root_path_to_virtual(root_rel: &str) -> Result<String> {
    let parts = validate_relative(root_rel)?;
    let root_part = &parts[0];
    let Some((_, prefix)) = ROOT_TABLE
        .iter()
        .find(|(root, _)| root.eq_ignore_ascii_case(root_part))
    else {
        bail!("Unknown root folder “{root_part}” in {root_rel}");
    };
    if parts.len() < 2 {
        bail!("Root path has no relative path: {root_rel}");
    }
    let rest = parts[1..].join("/");
    if prefix.is_empty() {
        Ok(rest)
    } else {
        Ok(format!("{prefix}/{rest}"))
    }
}

/// Serializes the mapping for the VFS environment (`virtual_prefix=physical_prefix`).
#[allow(dead_code)]
pub fn env_mapping() -> String {
    ROOT_TABLE
        .iter()
        .map(|(root, prefix)| format!("{prefix}={root}"))
        .collect::<Vec<_>>()
        .join("|")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_every_virtual_root_to_physical_root_and_back() {
        for (virtual_path, root_path) in [
            (
                "Stalker2/Content/Paks/~mods/Sub/Mod_P.pak",
                "~mods/Sub/Mod_P.pak",
            ),
            (
                "Stalker2/Content/Paks/~mods/Sub/Mod.utoc",
                "~mods/Sub/Mod.utoc",
            ),
            (
                "Stalker2/Binaries/Win64/ue4ss/Mods/Example/Scripts/main.lua",
                "Win64/ue4ss/Mods/Example/Scripts/main.lua",
            ),
            ("Stalker2/Binaries/Win64/dwmapi.dll", "Win64/dwmapi.dll"),
            (
                "Stalker2/Content/GameLite/GameData.cfg",
                "GameRoot/Stalker2/Content/GameLite/GameData.cfg",
            ),
            ("Custom/Readme.txt", "GameRoot/Custom/Readme.txt"),
        ] {
            assert_eq!(
                virtual_to_root_path(virtual_path).unwrap(),
                root_path,
                "virtual -> root for {virtual_path}"
            );
            assert_eq!(
                root_path_to_virtual(root_path).unwrap(),
                virtual_path,
                "root -> virtual for {root_path}"
            );
        }
        assert_eq!(
            virtual_to_root_path("Stalker2\\Content\\Paks\\~mods\\Sub\\Mod_P.pak").unwrap(),
            "~mods/Sub/Mod_P.pak"
        );
    }

    #[test]
    fn preserves_relative_casing_and_matches_prefix_case_insensitively() {
        assert_eq!(
            virtual_to_root_path("STALKER2/content/PAKS/~MODS/Sub/File.PAK").unwrap(),
            "~mods/Sub/File.PAK"
        );
        assert_eq!(
            virtual_to_root_path("stalker2/BINARIES/win64/Sub/Tool.DLL").unwrap(),
            "Win64/Sub/Tool.DLL"
        );
        assert_eq!(
            root_path_to_virtual("win64/Sub/Tool.DLL").unwrap(),
            "Stalker2/Binaries/Win64/Sub/Tool.DLL"
        );
        assert_eq!(
            root_path_to_virtual("~MODS/Sub/File.PAK").unwrap(),
            "Stalker2/Content/Paks/~mods/Sub/File.PAK"
        );
        assert_eq!(
            root_path_to_virtual("GAMEROOT/Stalker2/Content/GameLite/GameData.cfg").unwrap(),
            "Stalker2/Content/GameLite/GameData.cfg"
        );
    }

    #[test]
    fn non_colliding_prefixes_fall_back_to_game_root() {
        assert_eq!(
            virtual_to_root_path("Stalker2/Content/Paks/~modsExtra/Foo.pak").unwrap(),
            "GameRoot/Stalker2/Content/Paks/~modsExtra/Foo.pak"
        );
        assert_eq!(
            virtual_to_root_path("Stalker2/Binaries/Win64x/Foo.dll").unwrap(),
            "GameRoot/Stalker2/Binaries/Win64x/Foo.dll"
        );
        assert_eq!(
            virtual_to_root_path("Win64/Foo.dll").unwrap(),
            "GameRoot/Win64/Foo.dll"
        );
        assert!(root_path_to_virtual("~modsExtra/Foo.pak").is_err());
        assert!(root_path_to_virtual("Stalker2/Content/Paks/~mods/Foo.pak").is_err());
        assert!(root_path_to_virtual("Unknown/Foo.pak").is_err());
    }

    #[test]
    fn rejects_invalid_paths() {
        for invalid in [
            "",
            "/Stalker2/Foo.pak",
            "C:/Windows/Foo.pak",
            "Stalker2/../escape.pak",
            "Stalker2/Content/Paks/~mods/.s2mm-whiteout/Foo.pak",
            "Stalker2//Foo.pak",
            "Stalker2/Content/Paks/~mods",
            "Stalker2/Content/Paks/~mods/Foo.pak/",
        ] {
            assert!(
                virtual_to_root_path(invalid).is_err(),
                "virtual_to_root_path must reject {invalid:?}"
            );
        }
        for invalid in [
            "",
            "/~mods/Foo.pak",
            "~mods/../escape.pak",
            "~mods/.s2mm-layout",
            "~mods",
            "~mods/",
            "~mods/Foo.pak/",
            "~mods//Foo.pak",
            "~mods/.s2mm-whiteout/Foo.pak",
            "GameRoot",
        ] {
            assert!(
                root_path_to_virtual(invalid).is_err(),
                "root_path_to_virtual must reject {invalid:?}"
            );
        }
    }

    #[test]
    fn serializes_vfs_env_mapping() {
        assert_eq!(
            env_mapping(),
            "Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=Win64|=GameRoot"
        );
    }
}
