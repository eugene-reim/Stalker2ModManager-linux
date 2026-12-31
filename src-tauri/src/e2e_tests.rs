//! End-to-end test against a fake game folder: stage archives, plan, detect conflicts
//! and change options without touching the game folder.

use crate::game;
use crate::install::{stage, InstallMeta};
use crate::model::{Db, Platform, Settings};
use crate::profiles::{ProfileData, ProfileEntry};
use crate::plan::{self, PakCache};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Writes a minimal pak v11 whose full directory index lists `assets`.
fn fake_pak(assets: &[&str]) -> Vec<u8> {
    fn fstring(out: &mut Vec<u8>, s: &str) {
        out.extend(((s.len() + 1) as i32).to_le_bytes());
        out.extend(s.as_bytes());
        out.push(0);
    }
    let mut by_dir: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for a in assets {
        let (d, f) = a.rsplit_once('/').unwrap();
        by_dir.entry(format!("{d}/")).or_default().push(f.to_string());
    }
    let mut fdi = Vec::new();
    fdi.extend((by_dir.len() as u32).to_le_bytes());
    for (d, files) in &by_dir {
        fstring(&mut fdi, d);
        fdi.extend((files.len() as u32).to_le_bytes());
        for f in files {
            fstring(&mut fdi, f);
            fdi.extend(0u32.to_le_bytes());
        }
    }
    let mut out = vec![0u8; 16]; // pretend data
    let fdi_offset = out.len() as u64;
    out.extend(&fdi);
    let index_offset = out.len() as u64;
    let mut index = Vec::new();
    fstring(&mut index, "../../../");
    index.extend((assets.len() as u32).to_le_bytes());
    index.extend(0u64.to_le_bytes());
    index.extend(0u32.to_le_bytes()); // no path hash index
    index.extend(1u32.to_le_bytes()); // full directory index
    index.extend(fdi_offset.to_le_bytes());
    index.extend((fdi.len() as u64).to_le_bytes());
    index.extend([0u8; 20]);
    index.extend(0u32.to_le_bytes());
    out.extend(&index);
    out.extend([0u8; 16]);
    out.push(0);
    out.extend(0x5A6F_12E1u32.to_le_bytes());
    out.extend(11u32.to_le_bytes());
    out.extend(index_offset.to_le_bytes());
    out.extend((index.len() as u64).to_le_bytes());
    out.extend([0u8; 20]);
    out.extend([0u8; 160]);
    out
}

fn make_zip(path: &Path, files: &[(&str, Vec<u8>)]) {
    let f = std::fs::File::create(path).unwrap();
    let mut z = zip::ZipWriter::new(f);
    for (name, data) in files {
        z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap();
}

/// Builds a legacy logical-layout mod fixture directly in the library, as an
/// already-installed mod created before automatic rooted installs.
fn install_legacy_logical(
    mods_root: &Path,
    archive: &Path,
    id: &str,
    name: &str,
) -> crate::model::ModEntry {
    let dir = mods_root.join(id);
    let _ = std::fs::remove_dir_all(&dir);
    crate::archive::unpack(archive, &dir).unwrap();
    crate::install::ensure_ue4ss_enabled_for_test(&dir);
    let analysis = crate::layout::analyze(&dir);
    let needs_setup = !analysis.layout.groups.is_empty();
    let entry = crate::model::ModEntry {
        id: id.into(),
        name: name.into(),
        version: analysis.version,
        author: analysis.author,
        summary: None,
        category: None,
        notes: String::new(),
        installed_at: 0,
        updated_at: 0,
        archive_name: Some(
            archive
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        ),
        nexus: None,
        picture_url: None,
        layout: analysis.layout,
        root_layout: false,
        selection: Default::default(),
        excluded_files: Default::default(),
        dll_targets: Default::default(),
        forced_files: Default::default(),
        forced_dirs: Default::default(),
        generated_from: None,
        fixed_targets: Default::default(),
        needs_setup,
        update: None,
    };
    crate::library::write_meta(&dir.join("meta.ini"), &entry).unwrap();
    entry
}

fn app_core_with_downloads(
    data: &Path,
    game_root: &Path,
    downloads: Vec<crate::Download>,
) -> crate::AppCore {
    let mut core = core_for(data, game_root);
    let shared = std::sync::Arc::new(std::sync::Mutex::new(downloads));
    core.downloads = shared.clone();
    crate::AppCore {
        paths: core.paths.clone(),
        core: std::sync::Arc::new(std::sync::Mutex::new(core)),
        downloads: shared,
        staging_watch: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        staging_process: Default::default(),
    }
}

const CFG: &str = "Stalker2/Content/GameLite/GameData";

#[test]
fn full_cycle() {
    let tmp: PathBuf = std::env::temp_dir().join(format!("s2mm-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = tmp.join("game");
    std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
    std::fs::create_dir_all(game_root.join("Stalker2/Binaries/Win64/ue4ss/Mods")).unwrap();
    std::fs::write(game_root.join("Stalker2/Binaries/Win64/dwmapi.dll"), b"ORIGINAL").unwrap();
    let mods_root = tmp.join("data/mods");
    std::fs::create_dir_all(&mods_root).unwrap();
    let src = tmp.join("src");
    std::fs::create_dir_all(&src).unwrap();

    // A: plain pak with Nexus-style file name
    let a = src.join("Better Stamina-123-1-0-1732400000.zip");
    make_zip(&a, &[
        ("BetterStamina_P.pak", fake_pak(&[&format!("{CFG}/Stamina.cfg"), &format!("{CFG}/ObjPrototypes.cfg")])),
        ("readme.txt", b"hi".to_vec()),
    ]);
    // B: variants x2/x5 inside a wrapper folder
    let b = src.join("Weight Mod.zip");
    let wpak = fake_pak(&[&format!("{CFG}/ObjPrototypes.cfg"), &format!("{CFG}/Weight.cfg")]);
    make_zip(&b, &[
        ("Weight Mod/x2/WeightMod.pak", wpak.clone()),
        ("Weight Mod/x5/WeightMod.pak", wpak),
        ("Weight Mod/README.md", b"choose one".to_vec()),
    ]);
    // C: FOMOD with two groups and a flag-based conditional
    let c = src.join("Fomod Mod.zip");
    let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<config><moduleName>Fancy Fomod</moduleName>
<requiredInstallFiles><file source="core\Core_P.pak" destination="" /></requiredInstallFiles>
<installSteps order="Explicit"><installStep name="Main">
<optionalFileGroups order="Explicit">
 <group name="HUD" type="SelectExactlyOne"><plugins order="Explicit">
  <plugin name="Minimal"><description>Less HUD</description><image path="img\min.png"/><conditionFlags><flag name="hud">min</flag></conditionFlags>
   <files><folder source="hud_min" destination="" /></files><typeDescriptor><type name="Optional"/></typeDescriptor></plugin>
  <plugin name="Full"><description>All HUD</description><files><folder source="hud_full" destination="" /></files><typeDescriptor><type name="Recommended"/></typeDescriptor></plugin>
 </plugins></group>
</optionalFileGroups></installStep></installSteps>
<conditionalFileInstalls><patterns><pattern><dependencies operator="And"><flagDependency flag="hud" value="min"/></dependencies>
 <files><file source="extra\Extra_P.pak" destination="" /></files></pattern></patterns></conditionalFileInstalls>
</config>"#;
    make_zip(&c, &[
        ("FancyFomod/fomod/ModuleConfig.xml", xml.as_bytes().to_vec()),
        ("FancyFomod/core/Core_P.pak", fake_pak(&["Stalker2/Content/UI/core.uasset"])),
        ("FancyFomod/hud_min/Hud_P.pak", fake_pak(&["Stalker2/Content/UI/hud.uasset"])),
        ("FancyFomod/hud_full/Hud_P.pak", fake_pak(&["Stalker2/Content/UI/hud.uasset"])),
        ("FancyFomod/extra/Extra_P.pak", fake_pak(&["Stalker2/Content/UI/extra.uasset"])),
        ("FancyFomod/img/min.png", vec![0u8; 4]),
    ]);
    // D: UE4SS Lua mod + a proxy dll that replaces a game file
    let d = src.join("Lua Tweaks.zip");
    make_zip(&d, &[
        ("LuaTweaks/Scripts/main.lua", b"print('hi')".to_vec()),
        ("LuaTweaks/config.lua", b"return { speed = 2 }".to_vec()),
        ("dwmapi.dll", b"PROXY".to_vec()),
    ]);

    let mut db = Db { settings: Settings { game_path: Some(game_root.to_string_lossy().into()), platform: Platform::Steam, ..Settings::default() }, ..Db::default() };
    let mut profile = ProfileData::default();
    let ea = stage(&mods_root, &a, InstallMeta::default(), None).unwrap();
    let eb = stage(&mods_root, &b, InstallMeta::default(), None).unwrap();
    // C and D are already-installed logical-layout mods: new installs reject
    // FOMOD and root-binary archives, while existing logical mods keep working.
    let mc = install_legacy_logical(&mods_root, &c, "Fancy Fomod", "Fancy Fomod");
    let md = install_legacy_logical(&mods_root, &d, "Lua Tweaks", "Lua Tweaks");
    for e in [ea, eb, mc.clone(), md.clone()] {
        profile.entries.push(ProfileEntry::Mod { id: e.id.clone(), enabled: true });
        db.mods.push(e);
    }
    let (ma, mb) = (db.mods[0].clone(), db.mods[1].clone());

    // Analysis
    assert_eq!(ma.name, "Better Stamina");
    assert_eq!(ma.version.as_deref(), Some("1.0"));
    assert_eq!(ma.nexus.as_ref().unwrap().mod_id, 123);
    assert!(ma.root_layout);
    assert!(ma.layout.groups.is_empty());
    assert!(mb.root_layout);
    assert!(mb.layout.groups.is_empty());
    assert!(!mb.needs_setup);
    assert_eq!(mc.name, "Fancy Fomod");
    assert!(mc.layout.fomod);
    assert_eq!(mc.layout.groups[0].options.len(), 2);
    assert_eq!(mc.layout.groups[0].options[0].image.as_deref(), Some("fomod/img/min.png"));

    let g = game::inspect(&game_root, &db.settings);
    assert!(g.valid);
    let p = plan::build(&db, &profile, &g, &mods_root);
    let targets: Vec<&str> = p.files.iter().map(|f| f.target.as_str()).collect();
    assert!(targets.contains(&"Stalker2/Content/Paks/~mods/BetterStamina_P.pak"), "{targets:?}");
    assert!(targets.contains(&"Stalker2/Content/Paks/~mods/Weight Mod/x2/WeightMod.pak"), "{targets:?}");
    assert!(targets.contains(&"Stalker2/Content/Paks/~mods/Weight Mod/x5/WeightMod.pak"), "{targets:?}");
    // FOMOD default = "Full" (Recommended) → no conditional Extra pak.
    assert!(targets.iter().any(|t| t.ends_with("FancyFomod/Hud_P.pak")));
    assert!(!targets.iter().any(|t| t.contains("Extra_P")));
    assert!(targets.contains(&"Stalker2/Binaries/Win64/ue4ss/Mods/LuaTweaks/Scripts/main.lua"), "{targets:?}");
    assert!(targets.contains(&"Stalker2/Binaries/Win64/ue4ss/Mods/LuaTweaks/enabled.txt"), "{targets:?}");
    assert!(targets.contains(&"Stalker2/Binaries/Win64/dwmapi.dll"));

    // A user-chosen injection name moves only root DLLs; unknown names are ignored.
    let d_id = db.mods[3].id.clone();
    db.find_mod_mut(&d_id).unwrap().dll_targets.insert("dwmapi.dll".into(), "version.dll".into());
    let renamed = plan::build(&db, &profile, &g, &mods_root);
    assert!(renamed.files.iter().any(|f| f.target == "Stalker2/Binaries/Win64/version.dll"), "{:?}", renamed.files.iter().map(|f| &f.target).collect::<Vec<_>>());
    assert!(!renamed.files.iter().any(|f| f.target == "Stalker2/Binaries/Win64/dwmapi.dll"));
    let desired = crate::desired_dll_overrides(&g, &renamed);
    assert_eq!(desired.get("version").map(String::as_str), Some("n,b"));
    assert!(!desired.contains_key("dwmapi"));
    db.find_mod_mut(&d_id).unwrap().dll_targets.insert("dwmapi.dll".into(), "../evil.dll".into());
    let ignored = plan::build(&db, &profile, &g, &mods_root);
    assert!(ignored.files.iter().any(|f| f.target == "Stalker2/Binaries/Win64/dwmapi.dll"));
    db.find_mod_mut(&d_id).unwrap().dll_targets.clear();

    // Conflicts: ObjPrototypes.cfg in A and B → B (later) wins.
    let report = plan::conflicts(&p, &mut PakCache::default());
    assert_eq!(report.pairs.len(), 1, "{:?}", report.pairs);
    assert_eq!(report.pairs[0].winner, mb.id);
    assert_eq!(report.pairs[0].loser, ma.id);
    assert_eq!(report.pairs[0].items, vec![format!("{CFG}/ObjPrototypes.cfg")]);

    // Switch FOMOD to "Minimal" -> conditional Extra pak appears; disable D -> dll and Lua files leave the plan.
    let gid = mc.layout.groups[0].id.clone();
    let min = mc.layout.groups[0].options[0].id.clone();
    db.find_mod_mut(&mc.id).unwrap().selection.insert(gid, vec![min]);
    if let ProfileEntry::Mod { enabled, .. } = &mut profile.entries[3] {
        *enabled = false;
    }
    let p2 = plan::build(&db, &profile, &g, &mods_root);
    assert!(p2.files.iter().any(|f| f.target.contains("Extra_P")));
    assert!(!p2.files.iter().any(|f| f.target == "Stalker2/Binaries/Win64/dwmapi.dll"));
    assert!(!p2.files.iter().any(|f| f.target.contains("LuaTweaks")));
    assert_eq!(std::fs::read(game_root.join("Stalker2/Binaries/Win64/dwmapi.dll")).unwrap(), b"ORIGINAL");

    // Physical files under ~mods are reported as unmanaged; the plan never writes there.
    std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks/~mods")).unwrap();
    std::fs::write(game_root.join("Stalker2/Content/Paks/~mods/Manual_P.pak"), fake_pak(&["x/y.cfg"])).unwrap();
    assert_eq!(
        crate::unmanaged_files(&g),
        vec!["Stalker2/Content/Paks/~mods/Manual_P.pak".to_string()]
    );

    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
#[ignore = "diagnostic: set S2MM_TEST_DATA to the app data folder"]
fn dump_real_plan() {
    let Some(data) = std::env::var_os("S2MM_TEST_DATA").map(PathBuf::from) else { return };
    let (db, warnings) = crate::persistence::load(&data, &data.join("mods")).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
    let Some(game_path) = db.settings.game_path.clone() else { return };
    let g = game::inspect(Path::new(&game_path), &db.settings);
    let known: std::collections::BTreeSet<String> = db.mods.iter().map(|m| m.id.clone()).collect();
    let profile = crate::profiles::load_profile(
        &crate::profiles::profiles_root(&data),
        &db.active_profile,
        &known,
    )
    .unwrap_or_default();
    let p = plan::build(&db, &profile, &g, &data.join("mods"));
    for f in &p.files {
        println!("TARGET {} <- {}", f.target, f.mod_id);
    }
    for entry in &profile.entries {
        let ProfileEntry::Mod { id, .. } = entry else { continue };
        let name = db.find_mod(id).map(|e| e.name.clone()).unwrap_or_default();
        if let Some(info) = p.per_mod.get(id) {
            println!("MOD {name}: files={} covered={} obsolete={}", info.files, info.covered, info.fully_overwritten);
        }
    }
}

#[test]
fn overwrite_paths_map_to_mod_logical_paths() {
    assert_eq!(
        crate::overwrite_mod_logical("Stalker2/Content/Paks/~mods/Foo.pak"),
        "Foo.pak"
    );
    assert_eq!(
        crate::overwrite_mod_logical("Stalker2/Content/Paks/~mods/S2MM/Foo.pak"),
        "S2MM/Foo.pak"
    );
    assert_eq!(
        crate::overwrite_mod_logical("Stalker2/Binaries/Win64/Foo.dll"),
        "Foo.dll"
    );
    assert_eq!(crate::overwrite_mod_logical("~mods/Foo.pak"), "Foo.pak");
    assert_eq!(
        crate::overwrite_mod_logical("Stalker2/Content/Paks/~mods/Improving_Stashes_Loot_P.pak"),
        "Improving_Stashes_Loot_P.pak"
    );
}

fn core_for(data: &Path, game_root: &Path) -> crate::Core {
    let mut core = crate::Core {
        paths: std::sync::Arc::new(crate::Paths::new(data.to_path_buf())),
        db: Db::default(),
        profile: ProfileData::default(),
        cache: PakCache::default(),
        nexus_user: None,
        recovery_warnings: Vec::new(),
        downloads: Default::default(),
    };
    core.db.settings.game_path = Some(game_root.to_string_lossy().into_owned());
    core.db.settings.platform = Platform::Steam;
    core
}

#[test]
fn overwrite_create_mod_preserves_root_layout_files() {
    let tmp = std::env::temp_dir().join(format!(
        "s2mm-overwrite-create-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = tmp.join("game");
    std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
    std::fs::create_dir_all(game_root.join("Stalker2/Binaries/Win64")).unwrap();
    let data = tmp.join("data");
    let overwrite = data.join("overwrite");
    let fixtures: [(&str, &[u8]); 4] = [
        ("~mods/Wrapper Folder/Weird Name_P.pak", b"pak"),
        ("Win64/ue4ss/Mods/Lua Mod/Scripts/main.lua", b"lua"),
        ("Win64/Nonstandard Name.dll", b"dll"),
        (
            "GameRoot/Stalker2/Content/GameLite/GameData/Weird Config.cfg",
            b"cfg",
        ),
    ];
    for (rel, bytes) in fixtures {
        let path = overwrite.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
    }
    std::fs::write(overwrite.join(".s2mm-layout"), b"v2\n").unwrap();
    let whiteout = overwrite.join(".s2mm-whiteout/Stalker2/Content/GameLite/GameData.cfg");
    std::fs::create_dir_all(whiteout.parent().unwrap()).unwrap();
    std::fs::write(&whiteout, b"").unwrap();

    let mut core = core_for(&data, &game_root);
    let id = crate::overwrite_create_mod_impl(&mut core, "From Overwrite").unwrap();
    let entry = core.db.find_mod(&id).expect("created mod must be in db");
    assert_eq!(entry.name, "From Overwrite");
    assert!(entry.root_layout);
    assert!(entry.layout.base.is_empty());
    assert!(core.profile.entries.iter().any(|entry| {
        matches!(entry, ProfileEntry::Mod { id: enabled_id, enabled: true } if enabled_id == &id)
    }));

    let files = data.join("mods").join(&id);
    for (rel, bytes) in [
        ("~mods/Wrapper Folder/Weird Name_P.pak", b"pak".as_slice()),
        (
            "Win64/ue4ss/Mods/Lua Mod/Scripts/main.lua",
            b"lua".as_slice(),
        ),
        ("Win64/Nonstandard Name.dll", b"dll".as_slice()),
        (
            "GameRoot/Stalker2/Content/GameLite/GameData/Weird Config.cfg",
            b"cfg".as_slice(),
        ),
    ] {
        let path = files.join(rel);
        assert!(
            path.is_file(),
            "missing root-mapped file {}",
            path.display()
        );
        assert_eq!(std::fs::read(&path).unwrap(), bytes, "content of {rel}");
    }
    assert!(
        !files.join("files").exists(),
        "mod content root must not use a files/ container"
    );
    assert!(
        !files.join("Stalker2").exists(),
        "root-mapped files must not be stored as Stalker2/..."
    );
    assert!(
        core.overwrite_files().is_empty(),
        "Overwrite must be cleared"
    );
    assert!(
        overwrite.join(".s2mm-layout").is_file(),
        "Overwrite layout marker must survive clearing"
    );
    assert!(
        !overwrite.join("~mods").exists()
            && !overwrite.join("Win64").exists()
            && !overwrite.join("GameRoot").exists(),
        "root data folders must be cleared after create-mod"
    );

    let g = game::inspect(&game_root, &core.db.settings);
    let plan = plan::build_with_overwrite(&core.db, &core.profile, &g, &data.join("mods"), Some(&overwrite));
    let targets: std::collections::BTreeSet<&str> =
        plan.files.iter().map(|f| f.target.as_str()).collect();
    for expected in [
        "Stalker2/Content/Paks/~mods/Wrapper Folder/Weird Name_P.pak",
        "Stalker2/Binaries/Win64/ue4ss/Mods/Lua Mod/Scripts/main.lua",
        "Stalker2/Binaries/Win64/Nonstandard Name.dll",
        "Stalker2/Content/GameLite/GameData/Weird Config.cfg",
    ] {
        assert!(
            targets.contains(expected),
            "missing target {expected}: {targets:?}"
        );
    }
    assert_eq!(plan.files.len(), 4);
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn overwrite_create_mod_invalid_path_leaves_overwrite_intact() {
    let tmp = std::env::temp_dir().join(format!(
        "s2mm-overwrite-create-invalid-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = tmp.join("game");
    std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
    std::fs::create_dir_all(game_root.join("Stalker2/Binaries/Win64")).unwrap();
    let data = tmp.join("data");
    let overwrite = data.join("overwrite");
    let valid = overwrite.join("~mods/Valid.pak");
    let invalid = overwrite.join("Win64/bad:name.dll");
    for (path, bytes) in [(&valid, b"valid".as_slice()), (&invalid, b"bad".as_slice())] {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    let mut core = core_for(&data, &game_root);
    let error = crate::overwrite_create_mod_impl(&mut core, "Broken").unwrap_err();
    assert!(
        format!("{error:#}").contains("Unsupported Overwrite path"),
        "{error:#}"
    );
    assert_eq!(std::fs::read(&valid).unwrap(), b"valid");
    assert_eq!(std::fs::read(&invalid).unwrap(), b"bad");
    assert_eq!(core.overwrite_files().len(), 2);
    assert!(core.db.mods.is_empty());
    let mods = data.join("mods");
    assert!(
        !mods.exists() || std::fs::read_dir(&mods).unwrap().next().is_none(),
        "failed create-mod must not leave a mod folder"
    );
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn collect_keybinds_scans_root_layout_mod_files() {
    let tmp = std::env::temp_dir().join(format!(
        "s2mm-root-layout-keybinds-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = tmp.join("game");
    std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
    std::fs::create_dir_all(game_root.join("Stalker2/Binaries/Win64")).unwrap();
    let data = tmp.join("data");
    let files = data.join("mods/rooted/GameRoot/Stalker2/Keybinds");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(files.join("config.ini"), "ToggleKey=F5\n").unwrap();
    let entry: crate::model::ModEntry = serde_json::from_value(serde_json::json!({
        "id": "rooted",
        "name": "rooted",
        "installedAt": 0,
        "updatedAt": 0,
        "rootLayout": true,
        "layout": { "root": "", "fomod": false, "base": [], "groups": [] }
    }))
    .unwrap();
    let mut core = core_for(&data, &game_root);
    core.db.mods.push(entry);
    core.profile
        .entries
        .push(ProfileEntry::Mod { id: "rooted".into(), enabled: true });

    let bindings = crate::collect_keybinds(&core).unwrap();
    let found: Vec<_> = bindings
        .into_iter()
        .filter(|b| b.mod_id.as_deref() == Some("rooted"))
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].action, "ToggleKey");
    assert_eq!(found[0].key, "F5");
    assert_eq!(
        found[0].file.as_deref(),
        Some("GameRoot/Stalker2/Keybinds/config.ini")
    );
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn overwrite_sync_into_root_layout_mod_uses_root_mapping() {
    let tmp = std::env::temp_dir().join(format!(
        "s2mm-overwrite-sync-root-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = tmp.join("game");
    std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
    std::fs::create_dir_all(game_root.join("Stalker2/Binaries/Win64")).unwrap();
    let data = tmp.join("data");
    let mods = data.join("mods");
    let files = mods.join("rooted");
    for (rel, bytes) in [
        ("~mods/Foo.pak", b"old".as_slice()),
        ("Win64/ue4ss/Mods/Lua/Scripts/main.lua", b"oldlua"),
        ("GameRoot/Stalker2/Content/GameLite/Settings.cfg", b"oldcfg"),
    ] {
        let path = files.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
    }
    let entry: crate::model::ModEntry = serde_json::from_value(serde_json::json!({
        "id": "rooted",
        "name": "rooted",
        "installedAt": 0,
        "updatedAt": 0,
        "rootLayout": true,
        "layout": { "root": "", "fomod": false, "base": [], "groups": [] }
    }))
    .unwrap();
    let mut core = core_for(&data, &game_root);
    core.db.mods.push(entry);
    core.profile.entries.push(ProfileEntry::Mod {
        id: "rooted".into(),
        enabled: true,
    });

    let overwrite = data.join("overwrite");
    for (rel, bytes) in [
        ("~mods/Foo.pak", b"new".as_slice()),
        ("Win64/ue4ss/Mods/Lua/Scripts/main.lua", b"newlua"),
        (
            "GameRoot/Stalker2/Content/GameLite/Settings.cfg",
            b"newcfg",
        ),
    ] {
        let path = overwrite.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
    }
    assert_eq!(
        crate::overwrite_sync_impl(&mut core, "rooted", None).unwrap(),
        3
    );
    for (rel, bytes) in [
        ("~mods/Foo.pak", b"new".as_slice()),
        ("Win64/ue4ss/Mods/Lua/Scripts/main.lua", b"newlua"),
        ("GameRoot/Stalker2/Content/GameLite/Settings.cfg", b"newcfg"),
    ] {
        assert_eq!(
            std::fs::read(files.join(rel)).unwrap(),
            bytes,
            "synced {rel}"
        );
    }
    assert!(core.overwrite_files().is_empty());
    assert!(core.db.find_mod("rooted").unwrap().updated_at > 0);

    // --path matches the displayed logical game-relative path.
    let foo = overwrite.join("~mods/Foo.pak");
    let lua = overwrite.join("Win64/ue4ss/Mods/Lua/Scripts/main.lua");
    std::fs::create_dir_all(foo.parent().unwrap()).unwrap();
    std::fs::create_dir_all(lua.parent().unwrap()).unwrap();
    std::fs::write(&foo, b"new2").unwrap();
    std::fs::write(&lua, b"extra").unwrap();
    assert_eq!(
        crate::overwrite_sync_impl(
            &mut core,
            "rooted",
            Some("Stalker2/Content/Paks/~mods/Foo.pak")
        )
        .unwrap(),
        1
    );
    assert_eq!(std::fs::read(files.join("~mods/Foo.pak")).unwrap(), b"new2");
    assert_eq!(
        std::fs::read(files.join("Win64/ue4ss/Mods/Lua/Scripts/main.lua")).unwrap(),
        b"newlua"
    );
    assert!(lua.is_file(), "unmatched Overwrite file must remain");
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn overwrite_sync_into_logical_layout_mod_keeps_classifier_path() {
    let tmp = std::env::temp_dir().join(format!(
        "s2mm-overwrite-sync-logical-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = tmp.join("game");
    std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
    std::fs::create_dir_all(game_root.join("Stalker2/Binaries/Win64")).unwrap();
    let data = tmp.join("data");
    let files = data.join("mods/logical");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(files.join("a.pak"), b"old").unwrap();
    let entry: crate::model::ModEntry = serde_json::from_value(serde_json::json!({
        "id": "logical",
        "name": "logical",
        "installedAt": 0,
        "updatedAt": 0,
        "layout": {
            "root": "",
            "fomod": false,
            "base": [{ "src": "a.pak", "dest": "a.pak", "priority": 0 }],
            "groups": []
        }
    }))
    .unwrap();
    let mut core = core_for(&data, &game_root);
    core.db.mods.push(entry);
    core.profile.entries.push(ProfileEntry::Mod {
        id: "logical".into(),
        enabled: true,
    });

    let overwrite_file = data.join("overwrite/~mods/a.pak");
    std::fs::create_dir_all(overwrite_file.parent().unwrap()).unwrap();
    std::fs::write(&overwrite_file, b"new").unwrap();
    assert_eq!(
        crate::overwrite_sync_impl(
            &mut core,
            "logical",
            Some("Stalker2/Content/Paks/~mods/a.pak")
        )
        .unwrap(),
        1
    );
    assert_eq!(std::fs::read(files.join("a.pak")).unwrap(), b"new");
    assert!(!files.join("~mods").exists());
    assert!(core.overwrite_files().is_empty());
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn overwrite_files_and_clear_use_root_layout_and_keep_internal_metadata() {
    let tmp = std::env::temp_dir().join(format!(
        "s2mm-overwrite-list-clear-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = tmp.join("game");
    let data = tmp.join("data");
    let overwrite = data.join("overwrite");
    for (rel, bytes) in [
        ("~mods/Foo.pak", b"pak".as_slice()),
        ("Win64/ue4ss/Mods/X/main.lua", b"lua".as_slice()),
        ("GameRoot/Stalker2/Config/engine.ini", b"cfg".as_slice()),
        ("UnknownRoot/stray.txt", b"stray".as_slice()),
        (".s2mm-layout", b"v2\n".as_slice()),
        (".s2mm-whiteout/Stalker2/Config/engine.ini", b"".as_slice()),
        (".s2mm-state", b"keep".as_slice()),
    ] {
        let path = overwrite.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
    }
    let core = core_for(&data, &game_root);
    assert_eq!(
        core.overwrite_files(),
        vec![
            "Stalker2/Binaries/Win64/ue4ss/Mods/X/main.lua".to_string(),
            "Stalker2/Config/engine.ini".to_string(),
            "Stalker2/Content/Paks/~mods/Foo.pak".to_string(),
        ]
    );
    core.clear_overwrite().unwrap();
    assert!(overwrite.join(".s2mm-layout").is_file());
    assert!(overwrite.join(".s2mm-state").is_file());
    assert!(!overwrite.join(".s2mm-whiteout").exists());
    assert!(!overwrite.join("~mods").exists());
    assert!(!overwrite.join("Win64").exists());
    assert!(!overwrite.join("GameRoot").exists());
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn overwrite_files_skips_root_named_top_level_files() {
    let tmp = std::env::temp_dir().join(format!(
        "s2mm-overwrite-root-files-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = tmp.join("game");
    let data = tmp.join("data");
    let overwrite = data.join("overwrite");
    std::fs::create_dir_all(&overwrite).unwrap();
    for name in ["~mods", "Win64", "GameRoot"] {
        std::fs::write(overwrite.join(name), b"not a folder").unwrap();
    }
    let mut core = core_for(&data, &game_root);
    assert!(
        core.overwrite_files().is_empty(),
        "root folder names must not surface as blank or directory file entries"
    );
    let error = crate::overwrite_create_mod_impl(&mut core, "Broken").unwrap_err();
    let text = format!("{error:#}");
    assert!(text.contains("Overwrite is empty"), "{text}");
    assert!(!text.contains("Unsupported Overwrite path:"), "{text}");
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn overwrite_import_accepts_logical_paths_and_writes_root_storage() {
    let tmp = std::env::temp_dir().join(format!(
        "s2mm-overwrite-import-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = tmp.join("game");
    let data = tmp.join("data");
    let mut core = core_for(&data, &game_root);
    core.db.settings.game_path = Some(game_root.to_string_lossy().into_owned());
    let overwrite = data.join("overwrite");
    for (virtual_rel, bytes) in [
        ("Stalker2/Content/Paks/~mods/Foo.pak", b"pak".as_slice()),
        ("Stalker2/Binaries/Win64/X.dll", b"dll".as_slice()),
        ("Stalker2/Config/engine.ini", b"cfg".as_slice()),
    ] {
        let src = game_root.join(virtual_rel);
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::fs::write(&src, bytes).unwrap();
    }
    assert_eq!(
        crate::overwrite_import_impl(
            &mut core,
            &[
                "Stalker2/Content/Paks/~mods/Foo.pak".into(),
                "Stalker2/Binaries/Win64/X.dll".into(),
                "Stalker2/Config/engine.ini".into(),
            ]
        )
        .unwrap(),
        3
    );
    for (storage, bytes) in [
        ("~mods/Foo.pak", b"pak".as_slice()),
        ("Win64/X.dll", b"dll".as_slice()),
        ("GameRoot/Stalker2/Config/engine.ini", b"cfg".as_slice()),
    ] {
        assert_eq!(std::fs::read(overwrite.join(storage)).unwrap(), bytes);
    }
    assert_eq!(
        core.overwrite_files(),
        vec![
            "Stalker2/Binaries/Win64/X.dll".to_string(),
            "Stalker2/Config/engine.ini".to_string(),
            "Stalker2/Content/Paks/~mods/Foo.pak".to_string(),
        ]
    );
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn generated_patch_uses_base_target() {
    let tmp = std::env::temp_dir().join(format!("s2mm-generated-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = tmp.join("game");
    std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
    std::fs::create_dir_all(game_root.join("Stalker2/Binaries/Win64")).unwrap();
    let mods_root = tmp.join("mods");
    std::fs::create_dir_all(&mods_root).unwrap();

    let a = tmp.join("A.zip");
    make_zip(&a, &[("Same_P.pak", fake_pak(&["x/a.cfg"]))]);
    let b = tmp.join("B.zip");
    make_zip(&b, &[("B/Same_P.pak", fake_pak(&["x/b.cfg"]))]);
    let ea = stage(&mods_root, &a, InstallMeta::default(), None).unwrap();
    let eb = stage(&mods_root, &b, InstallMeta::default(), None).unwrap();
    assert!(ea.root_layout && eb.root_layout);

    let mut db = Db { settings: Settings { game_path: Some(game_root.to_string_lossy().into()), platform: Platform::Steam, ..Settings::default() }, ..Db::default() };
    let mut profile = ProfileData::default();
    for e in [ea.clone(), eb.clone()] {
        profile.entries.push(ProfileEntry::Mod { id: e.id.clone(), enabled: true });
        db.mods.push(e);
    }
    let g = game::inspect(&game_root, &db.settings);
    let before = plan::build(&db, &profile, &g, &mods_root);
    assert_eq!(before.files.len(), 2, "different folders must not collide yet");
    let base_target = before.files.iter().find(|f| f.mod_id == ea.id).unwrap().target.clone();

    {
        let generated = db.find_mod_mut(&eb.id).unwrap();
        generated.generated_from = Some(ea.id.clone());
        generated.fixed_targets.insert("Stalker2/Content/Paks/~mods/B/Same_P.pak".into(), base_target.clone());
    }
    let after = plan::build(&db, &profile, &g, &mods_root);
    assert_eq!(after.files.len(), 1, "{:?}", after.files.iter().map(|f| &f.target).collect::<Vec<_>>());
    assert_eq!(after.files[0].mod_id, eb.id);
    assert_eq!(after.files[0].target, base_target);
    assert!(after.per_mod[&ea.id].fully_overwritten);
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
#[ignore = "diagnostic: set S2MM_TEST_DATA to the app data folder"]
fn dump_generated_targets() {
    let Some(data) = std::env::var_os("S2MM_TEST_DATA").map(PathBuf::from) else { return };
    let (db, _) = crate::persistence::load(&data, &data.join("mods")).unwrap();
    let Some(game_path) = db.settings.game_path.clone() else { return };
    let g = game::inspect(Path::new(&game_path), &db.settings);
    let known: std::collections::BTreeSet<String> = db.mods.iter().map(|m| m.id.clone()).collect();
    let profile = crate::profiles::load_profile(
        &crate::profiles::profiles_root(&data),
        &db.active_profile,
        &known,
    )
    .unwrap_or_default();
    let fixed = crate::fixed_targets_for_generated(
        &db,
        &profile,
        &g,
        &data.join("mods"),
        "f3d26dc57ff84d5a99651f21b9af1b13",
        "4afd3e24c2bd47078918ab8912292b9b",
    )
    .unwrap();
    for (logical, target) in fixed {
        println!("FIXED {logical} -> {target}");
    }
}

#[test]
fn fully_overwritten_mod_is_obsolete() {
    let tmp = std::env::temp_dir().join(format!("s2mm-obsolete-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = tmp.join("game");
    std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
    std::fs::create_dir_all(game_root.join("Stalker2/Binaries/Win64")).unwrap();
    let mods_root = tmp.join("mods");
    std::fs::create_dir_all(&mods_root).unwrap();

    let a = tmp.join("A.zip");
    make_zip(&a, &[("Same_P.pak", fake_pak(&["x/a.cfg"]))]);
    let b = tmp.join("B.zip");
    make_zip(&b, &[("Same_P.pak", fake_pak(&["x/b.cfg"]))]);
    let ea = stage(&mods_root, &a, InstallMeta::default(), None).unwrap();
    let eb = stage(&mods_root, &b, InstallMeta::default(), None).unwrap();
    assert!(ea.root_layout && eb.root_layout);

    let mut db = Db { settings: Settings { game_path: Some(game_root.to_string_lossy().into()), platform: Platform::Steam, ..Settings::default() }, ..Db::default() };
    let mut profile = ProfileData::default();
    for e in [ea.clone(), eb.clone()] {
        profile.entries.push(ProfileEntry::Mod { id: e.id.clone(), enabled: true });
        db.mods.push(e);
    }
    let g = game::inspect(&game_root, &db.settings);
    let p = plan::build(&db, &profile, &g, &mods_root);
    assert_eq!(p.files.len(), 1);
    assert_eq!(p.files[0].mod_id, eb.id, "last mod must win the same target path");
    assert!(p.per_mod[&ea.id].fully_overwritten);
    assert_eq!(p.per_mod[&ea.id].covered, 1);
    assert!(!p.per_mod[&eb.id].fully_overwritten);
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn stages_real_mcm_archive() {
    // Point S2MM_TEST_MCM_ARCHIVE at a downloaded "Mod Configuration Menu" archive to run this.
    let Some(archive) = std::env::var_os("S2MM_TEST_MCM_ARCHIVE").map(PathBuf::from) else {
        return;
    };
    let archive = archive.as_path();
    let tmp = std::env::temp_dir().join(format!("s2mm-mcm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("game/Stalker2/Content/Paks")).unwrap();
    let mods_root = tmp.join("mods");
    std::fs::create_dir_all(&mods_root).unwrap();
    let e = stage(&mods_root, archive, InstallMeta::default(), None).unwrap();
    assert!(e.layout.groups.is_empty(), "{:?}", e.layout.groups);
    let mut db = Db::default();
    let mut profile = ProfileData::default();
    profile.entries.push(ProfileEntry::Mod { id: e.id.clone(), enabled: true });
    db.mods.push(e);
    let g = game::inspect(&tmp.join("game"), &Settings::default());
    let p = plan::build(&db, &profile, &g, &mods_root);
    let targets: Vec<&str> = p.files.iter().map(|f| f.target.as_str()).collect();
    assert_eq!(p.files.len(), 6, "{targets:?}");
    assert!(
        targets
            .iter()
            .all(|t| t.starts_with("Stalker2/Content/Paks/~mods/ModConfigurationMenu/")),
        "{targets:?}"
    );
    let report = plan::conflicts(&p, &mut PakCache::default());
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn db_with_staged_mods_serializes() {
    let tmp = std::env::temp_dir().join(format!("s2mm-ser-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let a = tmp.join("Some Mod-123-1-0-1732400000.zip");
    make_zip(&a, &[("Mod/x/A_P.pak", fake_pak(&["a/b.cfg"])), ("Mod/y/A_P.pak", fake_pak(&["a/b.cfg"]))]);
    let mut db = Db::default();
    let e = stage(&tmp.join("mods"), &a, InstallMeta::default(), None).unwrap();
    let metadata = tmp.join("mods").join(&e.id).join("meta.ini");
    assert!(metadata.is_file(), "staged mods need metadata even if state saving fails");
    db.mods.push(e);
    db.normalize();
    let path = tmp.join("state.json");
    crate::util::write_json(&path, &db).expect("state.json must be writable");
    let back: Db = crate::util::read_json(&path).unwrap();
    assert_eq!(back.mods.len(), 1);
    std::fs::remove_dir_all(&tmp).unwrap();
}

/// Re-stages every mod of a real library (S2MM_TEST_LIBRARY=<data>/mods) into a temp folder
/// and saves the resulting database – catches data that cannot be serialized.
#[test]
#[ignore = "needs a real mod library"]
fn real_library_serializes() {
    let Some(lib) = std::env::var_os("S2MM_TEST_LIBRARY").map(PathBuf::from) else { return };
    let tmp = std::env::temp_dir().join(format!("s2mm-lib-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let mut db = Db::default();
    for e in std::fs::read_dir(&lib).unwrap().flatten() {
        let content = e.path();
        if !content.is_dir() {
            continue;
        }
        for top in std::fs::read_dir(&content).unwrap().flatten() {
            match stage(&tmp.join("mods"), &top.path(), InstallMeta::default(), None) {
                Ok(m) => {
                    println!("staged {} ({} groups)", m.name, m.layout.groups.len());
                    if let Err(err) = serde_json::to_vec(&m) {
                        println!("  !! cannot serialize {}: {err}", m.name);
                    }
                    db.mods.push(m);
                }
                Err(err) => println!("stage {:?}: {err:#}", top.path()),
            }
        }
    }
    db.normalize();
    crate::util::write_json(&tmp.join("state.json"), &db).expect("save failed");
    println!("saved {} mods", db.mods.len());
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn rename_and_remove_mod_update_profiles_links_and_guard_active_run() {
    let tmp = std::env::temp_dir().join(format!(
        "s2mm-rename-remove-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = tmp.join("game");
    std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
    let data = tmp.join("data");
    let mods = data.join("mods");
    std::fs::create_dir_all(mods.join("Old")).unwrap();
    std::fs::write(mods.join("Old/Old_P.pak"), b"old").unwrap();
    std::fs::create_dir_all(mods.join("Base")).unwrap();
    std::fs::write(mods.join("Base/Base_P.pak"), b"base").unwrap();
    let mut core = core_for(&data, &game_root);
    let old_entry: crate::model::ModEntry = serde_json::from_value(serde_json::json!({
        "id": "Old",
        "name": "Old",
        "installedAt": 0,
        "updatedAt": 0,
        "layout": {
            "root": "",
            "fomod": false,
            "base": [{ "src": "Old_P.pak", "dest": "Old_P.pak", "priority": 0 }],
            "groups": []
        }
    }))
    .unwrap();
    let mut base_entry: crate::model::ModEntry = serde_json::from_value(serde_json::json!({
        "id": "Base",
        "name": "Base",
        "installedAt": 0,
        "updatedAt": 0,
        "layout": {
            "root": "",
            "fomod": false,
            "base": [{ "src": "Base_P.pak", "dest": "Base_P.pak", "priority": 0 }],
            "groups": []
        }
    }))
    .unwrap();
    base_entry.generated_from = Some("Old".into());
    core.db.mods.push(old_entry);
    core.db.mods.push(base_entry);
    let profiles_root = crate::profiles::profiles_root(&data);
    crate::profiles::create_profile(&profiles_root, "Default", Vec::new(), None).unwrap();
    crate::profiles::save_profile(
        &profiles_root,
        "Default",
        &ProfileData {
            entries: vec![
                ProfileEntry::Mod { id: "Old".into(), enabled: true },
                ProfileEntry::Mod { id: "Base".into(), enabled: true },
            ],
            collapsed: Default::default(),
        },
    )
    .unwrap();
    let known = core.known_folders();
    core.profile = crate::profiles::load_profile(&profiles_root, "Default", &known).unwrap();
    crate::write_json(
        &data.join("downloads.json"),
        &serde_json::json!([
            { "id": "d", "fileName": "x.zip", "modId": 0, "fileId": 0,
              "modName": null, "version": null, "received": 0, "total": null,
              "state": "done", "error": null, "path": "x", "startedAt": 0,
              "meta": null, "replace": "Old" }
        ]),
    )
    .unwrap();
    // An S2MM-owned run blocks path-changing operations.
    let staging = crate::staging::state::Staging::new(&data, &data.join("overwrite"));
    staging.begin_vfs(&game_root).unwrap();
    assert!(crate::rename_mod_core(&mut core, "Old", "New Name").is_err());
    assert!(crate::remove_mods_impl(&mut core, &["Old".into()]).is_err());
    let _ = std::fs::remove_file(&staging.paths.run);
    let _ = std::fs::remove_file(&staging.paths.lock);

    let new_id = crate::rename_mod_core(&mut core, "Old", "New Name").unwrap();
    assert_eq!(new_id, "New Name");
    assert!(mods.join("New Name/Old_P.pak").is_file());
    assert!(!mods.join("Old").exists());
    let renamed = core.db.find_mod("New Name").unwrap();
    assert_eq!(renamed.name, "New Name");
    assert_eq!(
        core.db.find_mod("Base").unwrap().generated_from.as_deref(),
        Some("New Name")
    );
    let known = core.known_folders();
    let profile = crate::profiles::load_profile(&profiles_root, "Default", &known).unwrap();
    assert_eq!(
        profile.entries,
        vec![
            ProfileEntry::Mod { id: "New Name".into(), enabled: true },
            ProfileEntry::Mod { id: "Base".into(), enabled: true },
        ]
    );
    let downloads: serde_json::Value =
        serde_json::from_slice(&std::fs::read(data.join("downloads.json")).unwrap()).unwrap();
    assert_eq!(downloads[0]["replace"], "New Name");

    crate::remove_mods_impl(&mut core, &["New Name".into()]).unwrap();
    assert!(!mods.join("New Name").exists());
    assert!(core.db.find_mod("New Name").is_none());
    assert_eq!(core.db.find_mod("Base").unwrap().generated_from, None);
    let known = core.known_folders();
    let profile = crate::profiles::load_profile(&profiles_root, "Default", &known).unwrap();
    assert_eq!(
        profile.entries,
        vec![ProfileEntry::Mod { id: "Base".into(), enabled: true }]
    );
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn known_folders_ignores_stray_files_and_profile_normalization_does_not_use_them() {
    let tmp = std::env::temp_dir().join(format!(
        "s2mm-known-folders-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = tmp.join("game");
    std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
    let data = tmp.join("data");
    let mods = data.join("mods");
    std::fs::create_dir_all(mods.join("Real")).unwrap();
    std::fs::write(mods.join("readme.txt"), b"stray file").unwrap();
    let core = core_for(&data, &game_root);
    let known = core.known_folders();
    assert!(!known.contains("readme.txt"), "{known:?}");
    assert!(known.contains("Real"), "{known:?}");
    let profiles_root = crate::profiles::profiles_root(&data);
    crate::profiles::create_profile(&profiles_root, "Default", Vec::new(), None).unwrap();
    let profile = crate::profiles::load_profile(&profiles_root, "Default", &known).unwrap();
    assert_eq!(
        profile.entries,
        vec![ProfileEntry::Mod {
            id: "Real".into(),
            enabled: false
        }]
    );
    assert!(profile
        .entries
        .iter()
        .all(|entry| !matches!(entry, ProfileEntry::Mod { id, .. } if id == "readme.txt")));
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn set_mod_library_is_blocked_while_an_owned_run_is_active() {
    let tmp = std::env::temp_dir().join(format!(
        "s2mm-set-library-run-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = tmp.join("game");
    std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
    let data = tmp.join("data");
    let mods = data.join("mods");
    std::fs::create_dir_all(mods.join("Mod")).unwrap();
    std::fs::write(mods.join("Mod/file.txt"), b"old").unwrap();
    let custom = tmp.join("custom-library");
    let mut core = core_for(&data, &game_root);
    let staging = crate::staging::state::Staging::new(&data, &data.join("overwrite"));
    staging.begin_vfs(&game_root).unwrap();
    let error = crate::set_mod_library_impl(
        &mut core,
        Some(custom.to_string_lossy().into_owned()),
    )
    .unwrap_err();
    assert!(
        format!("{error:#}").contains("Stop the running game or tool"),
        "{error:#}"
    );
    assert!(mods.join("Mod/file.txt").is_file());
    assert!(!custom.exists());
    assert_eq!(core.db.settings.library_dir, None);
    let _ = std::fs::remove_file(&staging.paths.run);
    let _ = std::fs::remove_file(&staging.paths.lock);
    let target = crate::set_mod_library_impl(
        &mut core,
        Some(custom.to_string_lossy().into_owned()),
    )
    .unwrap();
    assert_eq!(target, custom);
    assert!(custom.join("Mod/file.txt").is_file());
    assert!(!mods.join("Mod").exists());
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn update_mod_validates_injection_targets_before_renaming_folder() {
    let tmp = std::env::temp_dir().join(format!(
        "s2mm-update-mod-atomic-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = tmp.join("game");
    std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
    let data = tmp.join("data");
    let mods = data.join("mods");
    std::fs::create_dir_all(mods.join("Old")).unwrap();
    std::fs::write(mods.join("Old/Old_P.pak"), b"pak").unwrap();
    let mut core = core_for(&data, &game_root);
    let entry: crate::model::ModEntry = serde_json::from_value(serde_json::json!({
        "id": "Old",
        "name": "Old",
        "version": "1.0",
        "installedAt": 0,
        "updatedAt": 0,
        "layout": {
            "root": "",
            "fomod": false,
            "base": [{ "src": "Old_P.pak", "dest": "Old_P.pak", "priority": 0 }],
            "groups": []
        }
    }))
    .unwrap();
    core.db.mods.push(entry);
    let profiles_root = crate::profiles::profiles_root(&data);
    crate::profiles::create_profile(&profiles_root, "Default", Vec::new(), None).unwrap();
    crate::profiles::save_profile(
        &profiles_root,
        "Default",
        &ProfileData {
            entries: vec![ProfileEntry::Mod {
                id: "Old".into(),
                enabled: true,
            }],
            collapsed: Default::default(),
        },
    )
    .unwrap();
    let known = core.known_folders();
    core.profile = crate::profiles::load_profile(&profiles_root, "Default", &known).unwrap();

    let invalid = crate::ModPatch {
        name: Some("Renamed".into()),
        version: None,
        notes: None,
        category: None,
        nexus_mod_id: None,
        excluded_files: None,
        dll_targets: Some(std::collections::BTreeMap::from([(
            "bad.txt".to_string(),
            "version.dll".to_string(),
        )])),
        forced_files: None,
        forced_dirs: None,
    };
    let error = match crate::update_mod_impl(&mut core, "Old", invalid) {
        Err(error) => error,
        Ok(_) => panic!("invalid DLL injection must be rejected"),
    };
    assert!(format!("{error:#}").contains("Only DLL files"), "{error:#}");
    assert!(mods.join("Old/Old_P.pak").is_file());
    assert!(!mods.join("Renamed").exists());
    assert!(core.db.find_mod("Old").is_some());
    assert!(core.db.find_mod("Renamed").is_none());
    let profile = crate::profiles::load_profile(&profiles_root, "Default", &known).unwrap();
    assert_eq!(
        profile.entries,
        vec![ProfileEntry::Mod {
            id: "Old".into(),
            enabled: true
        }]
    );

    let valid = crate::ModPatch {
        name: Some("New Name".into()),
        version: Some("2.0".into()),
        notes: Some("Updated notes".into()),
        category: None,
        nexus_mod_id: None,
        excluded_files: None,
        dll_targets: None,
        forced_files: None,
        forced_dirs: None,
    };
    let (_, target_id) = crate::update_mod_impl(&mut core, "Old", valid).unwrap();
    assert_eq!(target_id, "New Name");
    assert!(mods.join("New Name/Old_P.pak").is_file());
    assert!(!mods.join("Old").exists());
    let renamed = core.db.find_mod("New Name").unwrap();
    assert_eq!(renamed.version.as_deref(), Some("2.0"));
    assert_eq!(renamed.notes, "Updated notes");
    let meta = std::fs::read_to_string(mods.join("New Name/meta.ini")).unwrap();
    assert!(meta.contains("version=2.0"), "{meta}");
    assert!(meta.contains("notes=Updated notes"), "{meta}");
    let known = core.known_folders();
    let profile = crate::profiles::load_profile(&profiles_root, "Default", &known).unwrap();
    assert_eq!(
        profile.entries,
        vec![ProfileEntry::Mod {
            id: "New Name".into(),
            enabled: true
        }]
    );
    std::fs::remove_dir_all(&tmp).unwrap();
}

fn stub_game_root(tmp: &Path) -> PathBuf {
    let game_root = tmp.join("game");
    std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
    std::fs::create_dir_all(game_root.join("Stalker2/Binaries/Win64")).unwrap();
    game_root
}

#[test]
fn explicit_stalker2_archive_maps_all_roots_in_plan() {
    let tmp =
        std::env::temp_dir().join(format!("s2mm-root-plan-{}", uuid::Uuid::new_v4().simple()));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = stub_game_root(&tmp);
    let mods_root = tmp.join("mods");
    std::fs::create_dir_all(&mods_root).unwrap();
    let archive = tmp.join("Explicit.zip");
    make_zip(
        &archive,
        &[
            (
                "Stalker2/Content/Paks/~mods/X/a.pak",
                fake_pak(&["Stalker2/Config/a.cfg"]),
            ),
            ("Stalker2/Binaries/Win64/winmm.dll", b"dll".to_vec()),
            ("Stalker2/Engine.ini", b"ini".to_vec()),
        ],
    );
    let entry = stage(&mods_root, &archive, InstallMeta::default(), None).unwrap();
    assert!(entry.root_layout);
    let files_dir = mods_root.join(&entry.id);
    let resolved: Vec<String> = plan::resolve_mod_files(&files_dir, &entry, false)
        .into_iter()
        .map(|file| file.logical)
        .collect();
    let expected = [
        "Stalker2/Content/Paks/~mods/X/a.pak",
        "Stalker2/Binaries/Win64/winmm.dll",
        "Stalker2/Engine.ini",
    ];
    assert_eq!(resolved.len(), 3, "{resolved:?}");
    for logical in expected {
        assert!(resolved.iter().any(|item| item == logical), "{resolved:?}");
    }

    let mut db = Db {
        settings: Settings {
            game_path: Some(game_root.to_string_lossy().into()),
            platform: Platform::Steam,
            ..Settings::default()
        },
        ..Db::default()
    };
    db.mods.push(entry.clone());
    let g = game::inspect(&game_root, &db.settings);
    let (files, _, info) = plan::plan_mod_full(&db, &g, &mods_root, &entry.id, 0, false);
    let targets: Vec<&str> = files.iter().map(|file| file.target.as_str()).collect();
    assert_eq!(files.len(), 3, "{targets:?}");
    assert_eq!(info.files, 3);
    assert!(info.unmapped.is_empty(), "{:?}", info.unmapped);
    for target in expected {
        assert!(targets.iter().any(|item| *item == target), "{targets:?}");
    }
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn add_mods_reports_rejected_archive_without_errors() {
    let tmp = std::env::temp_dir().join(format!(
        "s2mm-add-rejected-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = stub_game_root(&tmp);
    let data = tmp.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let archive = tmp.join("Ambiguous.zip");
    make_zip(&archive, &[("plugin.dll", b"dll".to_vec())]);
    let app = app_core_with_downloads(&data, &game_root, Vec::new());
    let result = crate::add_mods_blocking(&app, vec![archive.to_string_lossy().into_owned()]);
    assert!(result.added.is_empty(), "{:?}", result.added);
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    assert_eq!(result.rejected.len(), 1, "{:?}", result.rejected);
    assert_eq!(result.rejected[0].file, "Ambiguous.zip");
    assert_eq!(
        result.rejected[0].reason,
        crate::install::reject_message(crate::install_layout::RejectReason::RootBinary)
    );
    let mods = data.join("mods");
    let entries: Vec<_> = std::fs::read_dir(&mods)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(entries.is_empty(), "unexpected mod entries: {entries:?}");
    std::fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn rejected_download_keeps_row_and_persists_localized_error() {
    let tmp = std::env::temp_dir().join(format!(
        "s2mm-download-rejected-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let game_root = stub_game_root(&tmp);
    let data = tmp.join("data");
    let downloads_dir = data.join("downloads");
    std::fs::create_dir_all(&downloads_dir).unwrap();
    let archive = downloads_dir.join("Fomod.zip");
    make_zip(
        &archive,
        &[
            ("fomod/ModuleConfig.xml", b"<config/>".to_vec()),
            ("a.pak", fake_pak(&["x/y.cfg"])),
        ],
    );
    let download = crate::Download {
        id: "d1".into(),
        file_name: "Fomod.zip".into(),
        mod_id: 1,
        file_id: 2,
        mod_name: None,
        version: None,
        received: 0,
        total: None,
        state: "done".into(),
        error: None,
        path: archive.to_string_lossy().into_owned(),
        started_at: 0,
        meta: None,
        replace: None,
    };
    let app = app_core_with_downloads(&data, &game_root, vec![download]);
    let err = tauri::async_runtime::block_on(crate::install_download_apply(&app, "d1"))
        .expect_err("rejected archive must fail install_download");
    assert_eq!(
        crate::install::reason(&err),
        Some(crate::install_layout::RejectReason::Fomod)
    );
    let expected = crate::install::reject_message(crate::install_layout::RejectReason::Fomod);
    assert_eq!(format!("{err:#}"), expected);
    let rows = app.downloads.lock().unwrap().clone();
    assert_eq!(rows.len(), 1, "download row must be kept");
    assert_eq!(rows[0].state, "failed");
    assert_eq!(rows[0].error.as_deref(), Some(expected.as_str()));
    let persisted: serde_json::Value =
        serde_json::from_slice(&std::fs::read(data.join("downloads.json")).unwrap()).unwrap();
    assert_eq!(persisted.as_array().map(Vec::len), Some(1));
    assert_eq!(persisted[0]["error"], serde_json::Value::String(expected));
    let mods = data.join("mods");
    let entries: Vec<_> = std::fs::read_dir(&mods)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(entries.is_empty(), "unexpected mod entries: {entries:?}");
    std::fs::remove_dir_all(&tmp).unwrap();
}
