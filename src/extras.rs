//! Emulators from the ES-DE folder's `Emulators` that a drive doesn't have yet: what the
//! drive has, and making the drive's ES-DE know the ones that are added.
//!
//! ES-DE starts an emulator only when a find rule leads to it and a system's launch
//! command uses it. For emulators ES-DE ships no rules for, both live in the custom files
//! of this PC's ES-DE; [`register`] adds them to the drive's. It only ever adds: entries
//! already on the drive stay as they are.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use anyhow::{bail, ensure, Context, Result};
use quick_xml::escape::{escape, partial_escape};

use crate::esde::find_rules::{self, Rule, Rules};
use crate::esde::systems::{self, Command, SystemDef};
use crate::esde::read_text;
use crate::manifest::{AddedCommand, Manifest};
use crate::paths::{is_under, mirror, normalize, strip_prefix_ci};
use crate::scan::{Catalog, EmuEntry, OptionalDir};

/// What the drive knows about one of this PC's emulators.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DriveEmu {
    /// Its folder is on the drive.
    pub present: bool,
    /// Copying it was started and didn't finish.
    pub unfinished: bool,
    /// On the drive, but the drive's ES-DE can't start it and [`register`] can fix that.
    pub register: bool,
    /// The drive's ES-DE can start it, or could once it is added.
    pub launchable: bool,
}

impl DriveEmu {
    pub fn missing(&self) -> bool {
        !self.present || self.unfinished
    }
}

/// The folder in `<ES-DE>\Emulators` that `dir` is or lies in.
pub fn folder_of(es_root: &Path, dir: &Path) -> Option<String> {
    let rel = strip_prefix_ci(dir, &es_root.join("Emulators"))?;
    match rel.components().next()? {
        Component::Normal(n) => Some(n.to_string_lossy().into_owned()),
        _ => None,
    }
}

fn has_files(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|mut d| d.next().is_some())
}

/// The same file in the drive's ES-DE folder.
fn on_drive(drive_es: &Path, es_root: &Path, p: &Path) -> Option<PathBuf> {
    strip_prefix_ci(p, es_root).map(|r| drive_es.join(r))
}

/// An ES-DE folder's rules and systems, bundled and custom.
pub(crate) struct Side {
    es: PathBuf,
    bundled: Rules,
    pub custom: Rules,
    rules: Rules,
    bundled_systems: Vec<SystemDef>,
    custom_systems: Vec<SystemDef>,
    pub systems: Vec<SystemDef>,
}

fn uses(c: &Command, id: &str) -> bool {
    systems::emulator_ids(&c.text).iter().any(|i| i == id)
}

impl Side {
    pub fn load(es: &Path) -> Result<Side> {
        let custom_rules = es.join(find_rules::CUSTOM_REL);
        let custom_systems = es.join(systems::CUSTOM_REL);
        Ok(Side {
            es: es.to_path_buf(),
            bundled: find_rules::bundled(es)?,
            custom: if custom_rules.is_file() { find_rules::parse(&read_text(&custom_rules)?)? } else { Rules::new() },
            rules: find_rules::load(es)?,
            bundled_systems: systems::parse(&read_text(&es.join(systems::BUNDLED_REL))?)?,
            custom_systems: if custom_systems.is_file() { systems::parse(&read_text(&custom_systems)?)? } else { Vec::new() },
            systems: systems::load(es)?,
        })
    }

    /// The ES-DE folder `es` of the drive `pkg`, with its own find rules only: what direct
    /// play added to them isn't deployed and goes when it is turned off.
    pub fn load_own(pkg: &Path, es: &Path, m: &Manifest) -> Result<Side> {
        let mut s = Side::load(es)?;
        s.custom = match crate::play::own_text(pkg, m, &es.join(find_rules::CUSTOM_REL))? {
            Some(t) => find_rules::parse(&t)?,
            None => Rules::new(),
        };
        s.rules = s.bundled.clone();
        s.rules.extend(s.custom.clone());
        Ok(s)
    }

    /// The system has a launch command for the emulator `c` starts.
    pub fn uses_in(&self, system: &str, c: &Command) -> bool {
        let ids = systems::emulator_ids(&c.text);
        self.systems.iter().any(|s| s.name == system && s.commands.iter().any(|x| ids.iter().any(|id| uses(x, id))))
    }

    /// A launch command uses it.
    fn starts(&self, id: &str) -> bool {
        self.systems.iter().any(|s| s.commands.iter().any(|c| uses(c, id)))
    }

    /// A find rule leads to it inside this ES-DE folder.
    pub fn finds(&self, id: &str) -> bool {
        find_rules::resolve_static(id, &self.rules, &self.es).is_some_and(|f| is_under(&f.exe, &self.es))
    }

    /// This PC's own launch commands for `id` (not ES-DE's bundled ones) that the same
    /// system on the drive lacks.
    fn commands_for(&self, drive: &Side, id: &str) -> Vec<(String, Command)> {
        let has = |list: &[SystemDef], name: &str| list.iter().any(|s| s.name == name && s.commands.iter().any(|c| uses(c, id)));
        self.custom_systems
            .iter()
            .filter(|s| !has(&self.bundled_systems, &s.name) && !has(&drive.systems, &s.name))
            .filter(|s| drive.systems.iter().any(|d| d.name == s.name))
            .flat_map(|s| s.commands.iter().filter(|c| uses(c, id)).map(|c| (s.name.clone(), c.clone())))
            .collect()
    }

    /// The find rules the drive needs to find `id`, which has its `exe` in the same place
    /// as here. `None`: it finds one already, or has a custom rule of its own for it.
    fn rule_for(&self, drive: &Side, id: &str, exe: &Path) -> Option<Vec<Rule>> {
        if drive.finds(id) || drive.custom.contains_key(id) {
            return None;
        }
        let entry = format!(r"%ESPATH%\{}", strip_prefix_ci(exe, &self.es)?.display());
        let mut rules = vec![Rule { kind: "staticpath".into(), entries: vec![entry.clone()] }];
        // what it had before stays after ours
        for r in self.custom.get(id).or_else(|| drive.bundled.get(id)).into_iter().flatten() {
            let entries: Vec<String> = r.entries.iter().filter(|e| !e.eq_ignore_ascii_case(&entry)).cloned().collect();
            if !entries.is_empty() {
                rules.push(Rule { kind: r.kind.clone(), entries });
            }
        }
        Some(rules)
    }
}

/// Compares this PC's emulators (`cat`, those in its `Emulators` folder) with the ES-DE
/// folder `drive_es` on a drive. `adding`: ids whose copy didn't finish.
pub fn drive_state(cat: &Catalog, drive_es: &Path, adding: &BTreeSet<String>) -> BTreeMap<String, DriveEmu> {
    let es = &cat.roots.es_root;
    let pc = Side::load(es).ok();
    let drive = crate::scan::is_es_root(drive_es).then(|| Side::load(drive_es).ok()).flatten();
    let mut out = BTreeMap::new();
    for e in cat.emulators.values().filter(|e| e.copyable) {
        let (Some(dir), Some(exe)) = (&e.dir, &e.exe) else { continue };
        let Some(folder) = folder_of(es, dir) else { continue };
        let mut st = DriveEmu {
            // the drive's ES-DE may have it under another folder name
            present: has_files(&drive_es.join("Emulators").join(&folder)) || drive.as_ref().is_some_and(|d| d.finds(&e.id)),
            unfinished: adding.contains(&e.id),
            launchable: pc.as_ref().is_some_and(|p| p.starts(&e.id)),
            register: false,
        };
        if let (Some(pc), Some(d)) = (&pc, &drive) {
            let carried = !pc.commands_for(d, &e.id).is_empty();
            st.launchable = d.starts(&e.id) || carried;
            let in_place = on_drive(drive_es, es, exe).is_some_and(|x| x.is_file());
            st.register = in_place && !st.unfinished && st.launchable && (carried || pc.rule_for(d, &e.id, exe).is_some());
        }
        out.insert(e.id.clone(), st);
    }
    out
}

/// Records an emulator that was added to the drive in its manifest, under the drive
/// owner's folders, so Deploy and Bring back know it.
pub fn record(m: &mut Manifest, cat: &Catalog, e: &EmuEntry) {
    let owner = m.catalog.roots.es_root.clone();
    let moved = |p: &Path| on_drive(&owner, &cat.roots.es_root, p);
    let (Some(dir), Some(exe)) = (e.dir.as_deref().and_then(moved), e.exe.as_deref().and_then(moved)) else { return };
    if m.catalog.emulators.get(&e.id).is_some_and(|o| o.copyable) {
        return;
    }
    let optional_dirs = e.optional_dirs.iter().filter_map(|o| Some(OptionalDir { path: moved(&o.path)?, ..o.clone() })).collect();
    m.catalog.emulators.insert(e.id.clone(), EmuEntry { dir: Some(dir), exe: Some(exe), optional_dirs, ..e.clone() });
}

/// Makes the drive's ES-DE know the emulators `ids` that are on the drive, with this PC's
/// custom entries. Returns the log lines. The caller saves the manifest.
pub fn register(pkg: &Path, m: &mut Manifest, cat: &Catalog, ids: &BTreeSet<String>) -> Vec<String> {
    let pkg = normalize(pkg);
    let drive_es = mirror(&pkg, &m.catalog.roots.es_root);
    if !crate::scan::is_es_root(&drive_es) {
        return Vec::new();
    }
    let mut log = Vec::new();
    for id in ids {
        let Some(e) = cat.emulators.get(id).filter(|e| e.copyable) else { continue };
        match register_one(&pkg, &drive_es, m, cat, e) {
            Ok(lines) => log.extend(lines),
            Err(err) => log.push(format!("Could not register {id} with the drive's ES-DE: {err:#}")),
        }
    }
    if !log.is_empty() {
        // direct play's own section goes back into the find rules
        log.extend(crate::play::reapply(&pkg, m));
    }
    log
}

fn register_one(pkg: &Path, drive_es: &Path, m: &mut Manifest, cat: &Catalog, e: &EmuEntry) -> Result<Vec<String>> {
    let (Some(dir), Some(exe)) = (&e.dir, &e.exe) else { return Ok(Vec::new()) };
    let es = &cat.roots.es_root;
    if folder_of(es, dir).is_none() || !on_drive(drive_es, es, exe).is_some_and(|x| x.is_file()) {
        return Ok(Vec::new());
    }
    let (pc, drive) = (Side::load(es)?, Side::load(drive_es)?);
    let commands = pc.commands_for(&drive, &e.id);
    if commands.is_empty() && !drive.starts(&e.id) {
        return Ok(vec![format!(
            "{}: on the drive, but ES-DE has no launch command for it (here neither), so ES-DE can't start it yet; see the README, Tips & troubleshooting",
            e.id
        )]);
    }
    let mut log = add_rule(pkg, drive_es, m, cat, &e.id)?;
    let bundled = read_text(&drive_es.join(systems::BUNDLED_REL))?;
    let foreign = crate::play::merge_owner(m, es).is_some();
    for (system, c) in &commands {
        let edit = |t: Option<&str>| add_command(t, &bundled, system, c);
        if crate::play::edit_original(pkg, m, &drive_es.join(systems::CUSTOM_REL), edit)? {
            log.push(format!("{}: added to the drive's ES-DE as \"{}\" for {system}; pick it there under Alternative emulators", e.id, c.label));
        }
        if foreign {
            m.added_commands.push(AddedCommand { system: system.clone(), command: c.clone() });
        }
    }
    record(m, cat, e);
    let has_it = |s: &&SystemDef| s.commands.iter().any(|c| uses(c, &e.id));
    let users: BTreeSet<&str> =
        drive.systems.iter().filter(has_it).map(|s| s.name.as_str()).chain(commands.iter().map(|(s, _)| s.as_str())).collect();
    for s in m.catalog.systems.iter_mut().filter(|s| users.contains(s.name.as_str())) {
        if !s.emus_in_use.contains(&e.id) && !s.emus_alt.contains(&e.id) {
            s.emus_alt.push(e.id.clone());
        }
    }
    Ok(log)
}

/// Makes the drive's ES-DE find the emulator `id`, when it is on the drive and the drive has
/// no rule that leads to it. Returns the log lines.
pub(crate) fn add_rule(pkg: &Path, drive_es: &Path, m: &mut Manifest, cat: &Catalog, id: &str) -> Result<Vec<String>> {
    let es = &cat.roots.es_root;
    let Some((dir, exe)) = cat.emulators.get(id).filter(|e| e.copyable).and_then(|e| Some((e.dir.as_ref()?, e.exe.as_ref()?))) else {
        return Ok(Vec::new());
    };
    let Some(folder) = folder_of(es, dir).filter(|_| on_drive(drive_es, es, exe).is_some_and(|x| x.is_file())) else { return Ok(Vec::new()) };
    let (pc, drive) = (Side::load(es)?, Side::load_own(pkg, drive_es, m)?);
    let Some(rules) = pc.rule_for(&drive, id, exe) else {
        return Ok(if drive.finds(id) {
            Vec::new()
        } else {
            vec![format!("{id}: the drive has its own custom find rule for it that doesn't lead to Emulators\\{folder}; it was left as it is")]
        });
    };
    let block = find_rules::to_xml(id, &rules);
    let edit = |t: Option<&str>| {
        let new = insert_before_end(t, "ruleList", &block)?;
        ensure!(find_rules::parse(&new)?.contains_key(id), "the new rule didn't read back");
        Ok(new)
    };
    let changed = crate::play::edit_original(pkg, m, &drive_es.join(find_rules::CUSTOM_REL), edit)?;
    if crate::play::merge_owner(m, es).is_some() {
        m.added_rules.insert(id.to_string(), block);
    }
    Ok(if changed { vec![format!("{id}: the drive's ES-DE now finds it in Emulators\\{folder}")] } else { Vec::new() })
}

/// `text` with `block` as the last thing in its root element; a new file when there is none.
pub(crate) fn insert_before_end(text: Option<&str>, root: &str, block: &str) -> Result<String> {
    match text {
        None => Ok(format!("<?xml version=\"1.0\"?>\n<{root}>\n{block}</{root}>\n")),
        Some(t) => {
            let at = t.rfind(&format!("</{root}>")).with_context(|| format!("the file has no </{root}>"))?;
            let nl = if t[..at].ends_with('\n') { "" } else { "\n" };
            Ok(format!("{}{nl}{block}{}", &t[..at], &t[at..]))
        }
    }
}

/// The custom es_systems.xml `custom` with the launch command `c` added to `system`, after
/// its other commands so its default stays. A system that is only in ES-DE's `bundled`
/// file is copied from there first, because a custom entry replaces the bundled one.
pub(crate) fn add_command(custom: Option<&str>, bundled: &str, system: &str, c: &Command) -> Result<String> {
    let own = custom.and_then(|t| systems::system_span(t, system));
    let block = match (&own, custom) {
        (Some(s), Some(t)) => &t[s.clone()],
        _ => &bundled[systems::system_span(bundled, system).with_context(|| format!("the drive's ES-DE has no system {system}"))?],
    };
    let at = block.rfind("</command>").with_context(|| format!("{system} has no launch command"))? + "</command>".len();
    let first = block[..at].rfind("<command").unwrap_or(0);
    let line_start = block[..first].rfind('\n').map_or(first, |i| i + 1);
    let indent = if block[line_start..first].trim().is_empty() { &block[line_start..first] } else { "" };
    let line = format!("\n{indent}<command label=\"{}\">{}</command>", escape(c.label.as_str()), partial_escape(c.text.as_str()));
    let new_block = format!("{}{line}{}", &block[..at], &block[at..]);
    let new = match (&own, custom) {
        (Some(s), Some(t)) => format!("{}{new_block}{}", &t[..s.start], &t[s.end..]),
        _ => insert_before_end(custom, "systemList", &format!("    {new_block}\n"))?,
    };
    // nothing that was there may get lost
    let before = custom.map(systems::parse).transpose()?.unwrap_or_default();
    let after = systems::parse(&new)?;
    let same = |x: &Command, y: &Command| x.label == y.label && x.text == y.text;
    for b in &before {
        if !after.iter().any(|a| a.name == b.name && b.commands.iter().all(|x| a.commands.iter().any(|y| same(x, y)))) {
            bail!("adding the launch command would change {}", b.name);
        }
    }
    ensure!(after.iter().any(|a| a.name == system && a.commands.iter().any(|x| same(x, c))), "the new launch command didn't read back");
    Ok(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUNDLED: &str = r#"<systemList>
    <!-- <system> in a comment -->
    <system>
        <name>snes</name>
        <command label="A">%EMULATOR_A% %ROM%</command>
    </system>
    <system>
        <name>switch</name>
        <path>%ROMPATH%\switch</path>
        <command label="Eden">%EMULATOR_EDEN% -g %ROM%</command>
        <command label="Ryu">%EMULATOR_RYUJINX% %ROM%</command>
        <theme>switch</theme>
    </system>
</systemList>
"#;

    fn egl() -> Command {
        Command { label: "Eglantine & co".into(), text: "%EMULATOR_EGLANTINE% -f \"-g\" %ROM%".into() }
    }

    fn labels(s: &SystemDef) -> Vec<&str> {
        s.commands.iter().map(|c| c.label.as_str()).collect()
    }

    #[test]
    fn adds_a_command_to_a_copy_of_the_bundled_system() {
        let new = add_command(None, BUNDLED, "switch", &egl()).unwrap();
        let s = systems::parse(&new).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(labels(&s[0]), ["Eden", "Ryu", "Eglantine & co"], "the default stays first");
        assert_eq!(s[0].commands[2].text, egl().text);
        assert!(new.contains("<theme>switch</theme>") && new.contains("\n        <command label=\"Eglantine"), "{new}");
    }

    #[test]
    fn adds_a_command_to_the_users_own_file() {
        let custom = r#"<?xml version="1.0"?>
<systemList>
  <system><name>mine</name><command label="M">m.exe</command></system>
  <system><name>switch</name><command label="Ryu">r</command></system>
</systemList>
"#;
        let new = add_command(Some(custom), BUNDLED, "switch", &egl()).unwrap();
        let s = systems::parse(&new).unwrap();
        assert_eq!(s.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["mine", "switch"]);
        assert_eq!(labels(&s[1]), ["Ryu", "Eglantine & co"]);
        let new = add_command(Some(custom), BUNDLED, "snes", &egl()).unwrap();
        assert_eq!(systems::parse(&new).unwrap().len(), 3);
        assert!(add_command(None, BUNDLED, "nope", &egl()).is_err());
        assert!(add_command(Some("<systemList/>"), BUNDLED, "switch", &egl()).is_err(), "an odd file is left alone");
    }

    #[test]
    fn finds_the_emulators_folder() {
        let es = Path::new(r"D:\ES-DE");
        assert_eq!(folder_of(es, Path::new(r"d:\es-de\emulators\Eglantine")).as_deref(), Some("Eglantine"));
        assert_eq!(folder_of(es, Path::new(r"D:\ES-DE\Emulators\x\bin")).as_deref(), Some("x"));
        assert_eq!(folder_of(es, Path::new(r"D:\ES-DE\Emulators")), None);
        assert_eq!(folder_of(es, Path::new(r"D:\Apps\x")), None);
    }
}
