//! Consoles the user added to ES-DE (`custom_systems\es_systems.xml`), on a drive another
//! PC set up: the games are copied like any others, but the drive's ES-DE only shows them
//! when it has the console too. [`add`] puts this PC's entry there, with the find rules of
//! its emulators; its theme art goes along as a copy group ([`art_groups`]).
//!
//! Everything here only adds to the drive. What was added is noted in the manifest, and
//! [`restore`] puts it back when an export from the drive's own PC replaces the files.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use anyhow::{ensure, Result};

use crate::esde::systems::{self, Command};
use crate::esde::{find_rules, read_text};
use crate::extras::{self, DriveEmu, Side};
use crate::manifest::{AddedSystem, Manifest};
use crate::paths::{mirror, normalize};
use crate::plan::{Group, Selection};
use crate::scan::Catalog;

const THEMES_REL: &str = r"ES-DE\themes";

/// An entry of this PC's custom `es_systems.xml`.
#[derive(Clone, Debug, Default)]
pub struct CustomSystem {
    pub name: String,
    /// The whole `<system>` element, as it is in the file.
    pub block: String,
    pub path: String,
    pub commands: Vec<Command>,
    /// Its files in the installed themes, relative to `ES-DE\themes`. Only looked up for
    /// consoles ES-DE doesn't ship itself.
    pub art: Vec<PathBuf>,
}

/// The entries of the custom `es_systems.xml` for the systems `names`.
pub fn scan_custom(es_root: &Path, names: &BTreeSet<String>) -> Result<Vec<CustomSystem>> {
    let file = es_root.join(systems::CUSTOM_REL);
    if !file.is_file() {
        return Ok(Vec::new());
    }
    let text = read_text(&file)?;
    let bundled = systems::parse(&read_text(&es_root.join(systems::BUNDLED_REL))?)?;
    let mut out = Vec::new();
    // theme folder name (lowercase) -> index in `out`
    let mut wanted: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for s in systems::parse(&text)?.into_iter().filter(|s| names.contains(&s.name)) {
        let Some(span) = systems::system_span(&text, &s.name) else { continue };
        if !bundled.iter().any(|b| b.name == s.name) {
            // like ES-DE: without <theme>, the system's name
            let theme = if s.theme.trim().is_empty() { &s.name } else { s.theme.trim() };
            wanted.entry(theme.to_lowercase()).or_default().push(out.len());
        }
        out.push(CustomSystem { name: s.name, block: text[span].to_string(), path: s.path, commands: s.commands, art: Vec::new() });
    }
    if !wanted.is_empty() {
        for (theme, file) in art_files(&es_root.join(THEMES_REL), &wanted.keys().map(String::as_str).collect()) {
            for &i in &wanted[&theme] {
                out[i].art.push(file.clone());
            }
        }
    }
    Ok(out)
}

/// The files in the themes below `themes` that belong to the systems called `names`
/// (lowercase): in a folder with that name, or named after it. `(name, path below themes)`.
fn art_files(themes: &Path, names: &BTreeSet<&str>) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let it = walkdir::WalkDir::new(themes).min_depth(2).into_iter().filter_entry(|e| e.file_name() != ".git");
    for e in it.flatten().filter(|e| e.file_type().is_file()) {
        let Ok(rel) = e.path().strip_prefix(themes) else { continue };
        let low = |s: &std::ffi::OsStr| s.to_string_lossy().to_lowercase();
        let stem = rel.file_stem().map(low).unwrap_or_default();
        // the first component is the theme's own folder
        let folders = rel.parent().into_iter().flat_map(|p| p.components().skip(1)).map(|c| low(c.as_os_str()));
        if let Some(n) = folders.chain([stem]).find(|n| names.contains(n.as_str())) {
            out.push((n, rel.to_path_buf()));
        }
    }
    out.sort();
    out
}

/// One of this PC's consoles that the drive's ES-DE doesn't have.
#[derive(Clone, Debug, Default)]
pub struct NewConsole {
    pub name: String,
    pub fullname: String,
    /// The drive has its entry from an earlier export; only theme art is missing.
    pub added: bool,
    /// Why its entry can't be added.
    pub refused: Option<String>,
    pub commands: Vec<Command>,
    /// The emulators its commands use that can be copied from this PC.
    pub emulators: Vec<String>,
    /// The drive can start one of its emulators already.
    pub ready: bool,
    /// Theme files the drive lacks, relative to `ES-DE\themes`, in themes it has.
    pub art: Vec<PathBuf>,
    pub art_bytes: u64,
    block: String,
}

impl NewConsole {
    /// Its entry goes to the drive with this selection.
    pub fn adds_entry(&self, sel: &Selection) -> bool {
        !self.added && self.refused.is_none() && sel.systems.contains(&self.name) && !sel.no_console.contains(&self.name)
    }

    /// Its theme art goes to the drive with this selection.
    pub fn adds_art(&self, sel: &Selection) -> bool {
        !self.art.is_empty() && !sel.no_art.contains(&self.name) && (self.adds_entry(sel) || (self.added && sel.systems.contains(&self.name)))
    }

    /// The themes its art is for, with the number of files.
    pub fn themes(&self) -> BTreeMap<String, usize> {
        let mut m = BTreeMap::new();
        for t in self.art.iter().filter_map(|p| p.components().next()) {
            *m.entry(t.as_os_str().to_string_lossy().into_owned()).or_default() += 1;
        }
        m
    }
}

/// Why an entry can't go to another machine as it is. `None`: it can.
fn refusal(c: &CustomSystem) -> Option<String> {
    let below = c.path.trim().replace('/', "\\");
    let below = below.strip_prefix(r"%ROMPATH%\").map(|r| Path::new(r).components().all(|c| matches!(c, Component::Normal(_))));
    if below != Some(true) {
        return Some(format!("its <path> ({}) isn't a folder in the ROM folder (%ROMPATH%\\…)", c.path.trim()));
    }
    for cmd in &c.commands {
        let names_program = systems::tokens(&cmd.text).iter().any(|t| {
            let l = t.to_lowercase().replace('/', "\\");
            l.contains(":\\") || l.starts_with(r"\\") || [".exe", ".bat", ".cmd", ".com", ".ps1", ".vbs"].iter().any(|e| l.ends_with(e))
        });
        if names_program || systems::emulator_ids(&cmd.text).is_empty() {
            return Some(format!("its launch command \"{}\" starts a program by its path on this PC, not through %EMULATOR_…%", cmd.label));
        }
    }
    c.commands.is_empty().then(|| "it has no launch command".into())
}

/// The consoles of this PC that the ES-DE folder `drive_es` on a drive doesn't have, and
/// the ones `m` says were added to it whose theme art isn't complete. `emus`: what the
/// drive has of this PC's emulators.
pub fn new_consoles(cat: &Catalog, drive_es: &Path, m: &Manifest, emus: &BTreeMap<String, DriveEmu>) -> Vec<NewConsole> {
    if !crate::scan::is_es_root(drive_es) {
        return Vec::new();
    }
    let Ok(drive) = Side::load(drive_es) else { return Vec::new() };
    let themes = (cat.roots.es_root.join(THEMES_REL), drive_es.join(THEMES_REL));
    let mut out = Vec::new();
    for s in &cat.systems {
        let added = m.added_systems.contains_key(&s.name);
        if drive.systems.iter().any(|d| d.name == s.name) && !added {
            continue;
        }
        let mut c = NewConsole { name: s.name.clone(), fullname: s.fullname.clone(), added, ..Default::default() };
        match cat.custom_systems.iter().find(|x| x.name == s.name) {
            None => c.refused = Some("ES-DE on this PC has it built in, but the drive's older ES-DE doesn't; update ES-DE on the drive".into()),
            Some(x) => {
                c.refused = refusal(x);
                c.commands = x.commands.clone();
                c.block = x.block.clone();
                for p in &x.art {
                    // a theme the drive doesn't have isn't added; files it has are kept
                    let theme = p.components().next().map(|t| themes.1.join(t));
                    if theme.is_some_and(|t| t.is_dir()) && !themes.1.join(p).exists() {
                        c.art_bytes += std::fs::metadata(themes.0.join(p)).map_or(0, |m| m.len());
                        c.art.push(p.clone());
                    }
                }
            }
        }
        let ids: BTreeSet<String> = c.commands.iter().flat_map(|c| systems::emulator_ids(&c.text)).collect();
        let on_drive = |id: &String| emus.get(id).is_some_and(|e| !e.missing()) || drive.finds(id);
        // e.g. %EMULATOR_OS-SHELL%: part of Windows on every PC
        let windows = |id: &String| cat.emulators.get(id).is_some_and(|e| !e.copyable && e.exe.is_some());
        c.ready = ids.iter().any(|id| on_drive(id) || windows(id));
        c.emulators = ids.into_iter().filter(|id| cat.emulators.get(id).is_some_and(|e| e.copyable)).collect();
        if !(added && c.art.is_empty()) {
            out.push(c);
        }
    }
    out
}

/// What stands between the ticked consoles and playing them from the drive.
pub fn warnings(consoles: &[NewConsole], sel: &Selection) -> Vec<String> {
    let mut out = Vec::new();
    for c in consoles.iter().filter(|c| sel.systems.contains(&c.name) && !c.added) {
        if let Some(why) = &c.refused {
            out.push(format!("{}: ES-DE on the drive won't show these games, and the console can't be added: {why}", c.fullname));
        } else if sel.no_console.contains(&c.name) {
            out.push(format!("{}: ES-DE on the drive won't show these games, because it doesn't have this console", c.fullname));
        } else if !c.ready && !c.emulators.iter().any(|id| sel.emulators.contains(id)) {
            let names = if c.emulators.is_empty() { "its emulator".to_string() } else { c.emulators.join(" or ") };
            out.push(format!("{}: ES-DE on the drive can't start these games until {names} is on the drive too", c.fullname));
        }
    }
    out
}

/// The theme art that goes along, one group per console, for [`crate::plan::build`].
pub fn art_groups(cat: &Catalog, consoles: &[NewConsole], sel: &Selection) -> Vec<Group> {
    consoles
        .iter()
        .filter(|c| c.adds_art(sel))
        .map(|c| Group {
            label: format!("Theme art: {}", c.fullname),
            src: cat.roots.es_root.join(THEMES_REL),
            only: c.art.clone(),
            recursive: true,
            system: Some(c.name.clone()),
            ..Default::default()
        })
        .collect()
}

/// The custom `es_systems.xml` with `block`, the entry of the system `name`, at the end.
fn add_block(text: Option<&str>, name: &str, block: &str) -> Result<String> {
    let before = text.map(systems::parse).transpose()?.unwrap_or_default();
    let new = extras::insert_before_end(text, "systemList", &format!("    {block}\n"))?;
    let after = systems::parse(&new)?;
    ensure!(
        after.len() == before.len() + 1 && after.last().is_some_and(|s| s.name == name) && !before.iter().any(|s| s.name == name),
        "the new entry for {name} didn't read back"
    );
    Ok(new)
}

/// Puts the ticked consoles the drive's ES-DE lacks into its custom systems, with the find
/// rules of their emulators that are on the drive. Returns the log lines. The caller saves
/// the manifest.
pub fn add(pkg: &Path, m: &mut Manifest, cat: &Catalog, sel: &Selection) -> Vec<String> {
    let pkg = normalize(pkg);
    let drive_es = mirror(&pkg, &m.catalog.roots.es_root);
    let emus = extras::drive_state(cat, &drive_es, &m.adding);
    let consoles = new_consoles(cat, &drive_es, m, &emus);
    let mut log = Vec::new();
    for c in consoles.iter().filter(|c| c.adds_entry(sel)) {
        match add_one(&pkg, &drive_es, m, cat, c) {
            Ok(lines) => log.extend(lines),
            Err(e) => log.push(format!("Could not add {} to the drive's ES-DE: {e:#}", c.fullname)),
        }
    }
    if !log.is_empty() {
        // direct play's own section goes back into the find rules
        log.extend(crate::play::reapply(&pkg, m));
    }
    log
}

fn add_one(pkg: &Path, drive_es: &Path, m: &mut Manifest, cat: &Catalog, c: &NewConsole) -> Result<Vec<String>> {
    let mut log = Vec::new();
    if crate::play::edit_original(pkg, m, &drive_es.join(systems::CUSTOM_REL), |t| add_block(t, &c.name, &c.block))? {
        let labels: Vec<&str> = c.commands.iter().map(|c| c.label.as_str()).collect();
        log.push(format!("{}: added to the drive's ES-DE, started with {}", c.fullname, labels.join(", ")));
    }
    let machine = std::env::var("COMPUTERNAME").unwrap_or_default();
    m.added_systems.insert(c.name.clone(), AddedSystem { machine, block: c.block.clone() });
    for id in &c.emulators {
        log.extend(extras::add_rule(pkg, drive_es, m, cat, id)?);
    }
    for theme in c.themes().keys() {
        let file = |es: &Path| std::fs::read(es.join(THEMES_REL).join(theme).join("capabilities.xml")).ok();
        if file(&cat.roots.es_root) != file(drive_es) {
            log.push(format!("{}: the theme {theme} is another version on the drive; its art may look different there", c.fullname));
        }
    }
    Ok(log)
}

/// After an export from the drive's own PC: puts back the consoles, find rules and launch
/// commands other PCs had added, where that export replaced the files they are in. What
/// the owner (`owner_es`, the ES-DE folder there) has by now under the same name wins.
pub fn restore(pkg: &Path, m: &mut Manifest, owner_es: &Path) -> Vec<String> {
    if m.added_systems.is_empty() && m.added_rules.is_empty() && m.added_commands.is_empty() {
        return Vec::new();
    }
    let pkg = normalize(pkg);
    let drive_es = mirror(&pkg, &m.catalog.roots.es_root);
    let (Ok(owner), Ok(drive)) = (Side::load(owner_es), Side::load_own(&pkg, &drive_es, m)) else { return Vec::new() };
    let mut log = Vec::new();
    let mut note = |what: &str, r: Result<bool>| match r {
        Ok(true) => log.push(format!("{what}: kept in the drive's ES-DE")),
        Ok(false) => {}
        Err(e) => log.push(format!("Could not put {what} back into the drive's ES-DE: {e:#}")),
    };
    let (systems_file, rules_file) = (drive_es.join(systems::CUSTOM_REL), drive_es.join(find_rules::CUSTOM_REL));

    m.added_systems.retain(|n, _| !owner.systems.iter().any(|s| &s.name == n));
    for (name, a) in m.added_systems.clone() {
        if !drive.systems.iter().any(|s| s.name == name) {
            note(&name, crate::play::edit_original(&pkg, m, &systems_file, |t| add_block(t, &name, &a.block)));
        }
    }
    m.added_rules.retain(|id, _| !owner.custom.contains_key(id));
    for (id, xml) in m.added_rules.clone() {
        if !drive.custom.contains_key(&id) && !drive.finds(&id) {
            note(&id, crate::play::edit_original(&pkg, m, &rules_file, |t| extras::insert_before_end(t, "ruleList", &xml)));
        }
    }
    m.added_commands.retain(|a| !owner.uses_in(&a.system, &a.command));
    if let Ok(bundled) = read_text(&drive_es.join(systems::BUNDLED_REL)) {
        for a in m.added_commands.clone() {
            if drive.systems.iter().any(|s| s.name == a.system) && !drive.uses_in(&a.system, &a.command) {
                let what = format!("\"{}\" for {}", a.command.label, a.system);
                note(&what, crate::play::edit_original(&pkg, m, &systems_file, |t| extras::add_command(t, &bundled, &a.system, &a.command)));
            }
        }
    }
    if !log.is_empty() {
        log.extend(crate::play::reapply(&pkg, m));
    }
    log
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::play::tests::{enable_now, setup, snapshot, w, Setup};
    use crate::scan::{scan, tests::fake_install};
    use filetime::FileTime;
    use std::fs;
    use std::sync::atomic::AtomicBool;

    const BLOCK: &str = r#"<system>
        <!-- not in ES-DE 3.5 -->
        <name>switch2</name>
        <fullname>Nintendo Switch 2</fullname>
        <systemsortname>Nintendo - 2025</systemsortname>
        <path>%ROMPATH%\switch2</path>
        <extension>.nup .NUP</extension>
        <command label="Eglantine &amp; co">%EMULATOR_EGLANTINE% -f -g %ROM%</command>
        <platform>switch</platform>
        <theme>switch2</theme>
    </system>"#;

    /// A second PC with a console of its own, its emulator, and art for it in two themes.
    fn pc(s: &Setup, block: &str) -> PathBuf {
        let (es, roms) = fake_install(&s.root.join("pc2"));
        w(&es.join(systems::CUSTOM_REL), &format!("<?xml version=\"1.0\"?>\n<systemList>\n    {block}\n</systemList>\n"));
        w(
            &es.join(find_rules::CUSTOM_REL),
            "<ruleList><emulator name=\"EGLANTINE\"><rule type=\"staticpath\"><entry>%ESPATH%\\Emulators\\eglantine\\eglantine.exe</entry></rule></emulator></ruleList>",
        );
        w(&es.join(r"Emulators\eglantine\eglantine.exe"), "eglantine");
        w(&roms.join(r"switch2\Kart.nup"), "kart");
        for f in [
            r"t\switch2\theme.xml", r"t\switch2\images\logo.svg", r"t\_inc\logos\switch2.webp", r"t\_inc\logos\SWITCH2.svg", r"t\_inc\logos\switch.webp",
            r"t\_inc\switch2-overlay.webp", r"t\.git\switch2\x", r"only-here\switch2.webp",
        ] {
            w(&es.join(THEMES_REL).join(f), f);
        }
        es
    }

    /// Exports from `es` like `--export` does, after `change`.
    fn export(es: &Path, drive: &Path, systems: &[&str], change: impl FnOnce(&mut Config)) -> (crate::sync::Report, Vec<String>) {
        let mut cfg = Config {
            es_root: Some(es.to_path_buf()),
            dest: Some(drive.to_path_buf()),
            copy_exe: Some(false),
            systems: systems.iter().map(|s| s.to_string()).collect(),
            emu_override: [("EGLANTINE".to_string(), true)].into(),
            ..Default::default()
        };
        change(&mut cfg);
        let lines = std::sync::Mutex::new(Vec::new());
        let r = crate::export::headless(&Default::default(), cfg, &|l| lines.lock().unwrap().push(l)).unwrap();
        assert!(r.failed.is_empty(), "{r:?}");
        (r, lines.into_inner().unwrap())
    }

    /// A direct-play drive and the ES-DE folder on it.
    fn drive() -> (Setup, PathBuf) {
        let s = setup();
        enable_now(&s.drive, &[]);
        let es = mirror(&s.drive, &s.cat.roots.es_root);
        (s, es)
    }

    fn shown(es: &Path) -> Vec<String> {
        scan(es, &AtomicBool::new(false), &mut |_| {}).unwrap().systems.into_iter().map(|s| s.name).collect()
    }

    fn manifest(s: &Setup) -> Manifest {
        crate::manifest::load(&s.drive).unwrap().unwrap()
    }

    #[test]
    fn a_console_of_another_pc_comes_along() {
        let (s, es) = drive();
        let own = r#"<?xml version="1.0"?>
<systemList>
  <!-- mine -->
  <system><name>homebrew</name><fullname>Homebrew</fullname><path>%ROMPATH%\homebrew</path><command label="H">%EMULATOR_H% %ROM%</command></system>
</systemList>
"#;
        w(&es.join(systems::CUSTOM_REL), own);
        w(&es.join(THEMES_REL).join(r"t\_inc\logos\switch2.webp"), "the drive's own");
        let es_b = pc(&s, BLOCK);

        // without the console, the games are on the drive but ES-DE doesn't show them
        let (_, log) = export(&es_b, &s.drive, &["switch2"], |c| c.no_console = ["switch2".to_string()].into());
        assert!(mirror(&s.drive, &s.cat.roots.rom_dir).join(r"switch2\Kart.nup").is_file());
        assert!(!shown(&es).contains(&"switch2".to_string()));
        assert!(log.iter().any(|l| l.starts_with("Warning: Nintendo Switch 2") && l.contains("won't show")), "{log:?}");
        assert!(!es.join(THEMES_REL).join(r"t\switch2").exists(), "no art without the console");

        // by default it is added, also when the games were there already
        let (_, log) = export(&es_b, &s.drive, &["switch2"], |_| {});
        assert!(log.iter().any(|l| l.starts_with("Nintendo Switch 2: added to the drive's ES-DE")), "{log:?}");
        assert!(shown(&es).contains(&"switch2".to_string()));
        let text = fs::read_to_string(es.join(systems::CUSTOM_REL)).unwrap();
        assert!(text.contains(BLOCK) && text.starts_with(own.trim_end().trim_end_matches("</systemList>")), "{text}");
        let side = Side::load(&es).unwrap();
        assert!(side.finds("EGLANTINE") && side.uses_in("switch2", &side.systems.iter().find(|x| x.name == "switch2").unwrap().commands[0]));
        assert!(manifest(&s).catalog.systems.iter().any(|x| x.name == "switch2"), "Deploy hands it out");

        // its art, in the theme the drive has; what is there stays
        let art = |p: &str| fs::read_to_string(es.join(THEMES_REL).join(p)).ok();
        assert_eq!(art(r"t\_inc\logos\switch2.webp").as_deref(), Some("the drive's own"));
        assert!(art(r"t\switch2\theme.xml").is_some() && art(r"t\switch2\images\logo.svg").is_some() && art(r"t\_inc\logos\SWITCH2.svg").is_some());
        assert!(art(r"t\_inc\logos\switch.webp").is_none() && art(r"t\_inc\switch2-overlay.webp").is_none());
        assert!(!es.join(THEMES_REL).join("only-here").exists() && !es.join(THEMES_REL).join(r"t\.git").exists());

        // again: nothing changes
        let before = snapshot(&s.drive);
        let (r, log) = export(&es_b, &s.drive, &["switch2"], |_| {});
        assert_eq!((r.copied, snapshot(&s.drive)), (0, before));
        assert!(!log.iter().any(|l| l.contains("Switch 2")), "{log:?}");

        // turning direct play off keeps it
        let mut m = manifest(&s);
        crate::play::disable(&s.drive, &mut m, true);
        let side = Side::load(&es).unwrap();
        assert!(side.systems.iter().any(|x| x.name == "switch2") && side.finds("EGLANTINE"));
    }

    #[test]
    fn the_owners_exports_keep_it() {
        let (s, es) = drive();
        let owner = s.cat.roots.es_root.clone();
        let es_b = pc(&s, BLOCK);
        // and a launch command for a console the drive has
        let more = fs::read_to_string(es_b.join(systems::CUSTOM_REL)).unwrap().replace(
            "</systemList>",
            "<system><name>psx</name><path>%ROMPATH%\\psx</path><command label=\"Egl PSX\">%EMULATOR_EGLANTINE% %ROM%</command></system>\n</systemList>",
        );
        w(&es_b.join(systems::CUSTOM_REL), &more);
        export(&es_b, &s.drive, &["switch2", "psx"], |_| {});
        let all_there = || {
            let side = Side::load(&es).unwrap();
            let psx = side.systems.iter().find(|x| x.name == "psx").unwrap();
            assert!(side.systems.iter().any(|x| x.name == "switch2") && side.finds("EGLANTINE"));
            assert_eq!(psx.commands.iter().map(|c| c.label.as_str()).collect::<Vec<_>>(), ["DuckStation", "Egl PSX"]);
        };
        all_there();
        assert!(!owner.join(systems::CUSTOM_REL).exists());

        // nothing changed at home: the console stays and nothing is copied over and over
        export(&owner, &s.drive, &["snes", "psx"], |_| {});
        all_there();

        // the owner starts a custom file of their own, then changes both files later
        let later = |p: &Path, plus: i64| filetime::set_file_mtime(p, FileTime::from_unix_time(FileTime::now().unix_seconds() + plus, 0)).unwrap();
        let file = owner.join(systems::CUSTOM_REL);
        let mine = |label: &str| format!("<systemList>\n<system><name>homebrew</name><path>%ROMPATH%\\h</path><command label=\"{label}\">%EMULATOR_H% %ROM%</command></system>\n</systemList>\n");
        w(&file, &mine("One"));
        export(&owner, &s.drive, &["snes"], |_| {});
        all_there();
        assert!(fs::read_to_string(es.join(systems::CUSTOM_REL)).unwrap().contains("\"One\""));
        w(&file, &mine("Two"));
        later(&file, 600);
        let rules = owner.join(find_rules::CUSTOM_REL);
        w(&rules, &fs::read_to_string(&rules).unwrap().replace("C:\\mine.exe", "C:\\mine2.exe"));
        later(&rules, 600);
        let (_, log) = export(&owner, &s.drive, &["snes"], |_| {});
        all_there();
        assert!(log.iter().any(|l| l == "switch2: kept in the drive's ES-DE"), "{log:?}");
        let text = fs::read_to_string(es.join(systems::CUSTOM_REL)).unwrap();
        assert!(text.contains("\"Two\"") && !text.contains("\"One\""), "{text}");
        assert!(fs::read_to_string(es.join(find_rules::CUSTOM_REL)).unwrap().contains("mine2.exe"));

        // the owner adds a console with the same name: theirs wins, and the note goes
        w(&file, &mine("Two").replace("homebrew", "switch2"));
        later(&file, 1200);
        export(&owner, &s.drive, &["snes"], |_| {});
        let text = fs::read_to_string(es.join(systems::CUSTOM_REL)).unwrap();
        assert!(text.contains("\"Two\"") && !text.contains("Nintendo - 2025"), "{text}");
        assert!(!manifest(&s).added_systems.contains_key("switch2"));
    }

    #[test]
    fn a_console_the_drive_has_is_left_alone() {
        let (s, es) = drive();
        let own = "<systemList><system><name>switch2</name><path>%ROMPATH%\\switch2</path><command label=\"Own\">%EMULATOR_X% %ROM%</command></system></systemList>";
        w(&es.join(systems::CUSTOM_REL), own);
        let es_b = pc(&s, BLOCK);
        let cat = scan(&es_b, &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert!(new_consoles(&cat, &es, &manifest(&s), &BTreeMap::new()).is_empty());
        let sel = Selection { systems: ["switch2".to_string()].into(), ..Default::default() };
        assert!(add(&s.drive, &mut manifest(&s), &cat, &sel).is_empty());
        assert_eq!(fs::read_to_string(es.join(systems::CUSTOM_REL)).unwrap(), own);
    }

    #[test]
    fn refuses_what_only_works_on_this_pc() {
        let (s, es) = drive();
        let why = |block: &str| {
            let es_b = pc(&s, block);
            let cat = scan(&es_b, &AtomicBool::new(false), &mut |_| {}).unwrap();
            let c = new_consoles(&cat, &es, &manifest(&s), &BTreeMap::new()).into_iter().find(|c| c.name == "switch2").unwrap();
            let sel = Selection { systems: ["switch2".to_string()].into(), ..Default::default() };
            assert_eq!(c.refused.is_some(), warnings(std::slice::from_ref(&c), &sel)[0].contains("can't be added"));
            assert!(c.refused.is_none() || (!c.adds_entry(&sel) && !c.adds_art(&sel)));
            c.refused
        };
        assert_eq!(why(BLOCK), None);
        let roms = s.root.join(r"pc2\Games\ROMs\switch2");
        assert!(why(&BLOCK.replace(r"%ROMPATH%\switch2", &roms.display().to_string())).unwrap().contains("<path>"));
        assert!(why(&BLOCK.replace("%EMULATOR_EGLANTINE%", r#""C:\My Emus\egl.exe""#)).unwrap().contains("launch command"));
        assert!(why(&BLOCK.replace("-f -g", r"-c D:\cfg -g")).is_some());
        assert_eq!(why(&BLOCK.replace("-f -g", "-L %CORE_RETROARCH%/x_libretro.dll")), None);

        // the emulator isn't on the drive and isn't ticked: say so
        let es_b = pc(&s, BLOCK);
        let (_, log) = export(&es_b, &s.drive, &["switch2"], |c| c.emu_override.clear());
        assert!(log.iter().any(|l| l.contains("until EGLANTINE is on the drive")), "{log:?}");
    }
}
