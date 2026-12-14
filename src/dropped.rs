//! Games on the drive that are no longer selected. Unticking a game never deletes it, so a
//! drive that is filled by rules would keep every game it ever had. [`find`] lists them
//! after Analyze; [`removal`] works out which files can go, for the user to confirm.
//!
//! Only files this PC still has, unchanged, are ever deleted: a save written next to a ROM,
//! or a game another PC added, stays.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::Metadata;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{bail, Result};
use filetime::FileTime;

use crate::fsutil::walk;
use crate::games::{media_stem, Game};
use crate::manifest::Manifest;
use crate::paths::{eq_ci, long, mirror};
use crate::plan::{nanos, Plan, Selection, MTIME_TOLERANCE_NS};
use crate::scan::{Catalog, SysEntry};

#[derive(Clone, Debug)]
pub struct DroppedGame {
    /// Name of the system, and its full name.
    pub system: String,
    pub console: String,
    pub key: String,
    pub title: String,
    /// Its size on this PC.
    pub bytes: u64,
}

#[derive(Debug, Default)]
pub struct Removal {
    pub games: Vec<DroppedGame>,
    pub files: Vec<PathBuf>,
    /// The ROM and media folders the files are in.
    roots: Vec<PathBuf>,
    pub bytes: u64,
    /// Files of these games that differ from this PC's and stay.
    pub kept: u64,
}

impl Removal {
    pub fn plan(&self) -> Plan {
        Plan { prune: self.files.clone(), prune_roots: self.roots.clone(), ..Default::default() }
    }
}

fn selects(sel: &Selection, s: &SysEntry, g: &Game) -> bool {
    sel.systems.contains(&s.name) && sel.games.get(&s.name).is_none_or(|p| p.contains(&g.key))
}

/// Whether a drive with manifest `m` was filled from this ES-DE folder, so that this PC
/// decides what is on it.
fn ours(m: &Manifest, cat: &Catalog) -> bool {
    eq_ci(&m.catalog.roots.es_root, &cat.roots.es_root)
}

/// The games of this PC that are on the drive `dest` but not in `sel`, nor in the selection
/// of another profile exported to it.
pub fn find(cat: &Catalog, sel: &Selection, profile: Option<&str>, dest: &Path, m: &Manifest) -> Vec<DroppedGame> {
    let mut out = Vec::new();
    if !ours(m, cat) {
        return out;
    }
    let others: Vec<&Selection> = m.profiles.iter().filter(|(n, _)| Some(n.as_str()) != profile).map(|(_, p)| p).collect();
    for s in &cat.systems {
        let Some(list) = &s.games else { continue };
        let dir = mirror(dest, &s.rom_dir);
        // one listing instead of a lookup per game
        let Ok(rd) = std::fs::read_dir(long(&dir)) else { continue };
        let there: HashSet<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_lowercase()).collect();
        for g in &list.games {
            let on_drive = if g.key.contains('\\') { dir.join(&g.key).exists() } else { there.contains(&g.key.to_lowercase()) };
            if on_drive && !selects(sel, s, g) && !others.iter().any(|p| selects(p, s, g)) {
                out.push(DroppedGame { system: s.name.clone(), console: s.fullname.clone(), key: g.key.clone(), title: g.title().to_string(), bytes: g.bytes });
            }
        }
    }
    out
}

/// The files of `games` and their media on the drive `dest` that are the same as here.
pub fn removal(cat: &Catalog, games: Vec<DroppedGame>, dest: &Path, cancel: &AtomicBool, status: &mut dyn FnMut(String)) -> Result<Removal> {
    let mut r = Removal::default();
    let mut by_system: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for g in &games {
        by_system.entry(&g.system).or_default().insert(&g.key);
    }
    for (name, keys) in by_system {
        if cancel.load(Ordering::Relaxed) {
            bail!("cancelled");
        }
        let Some((s, list)) = cat.systems.iter().find(|s| s.name == name).and_then(|s| Some((s, s.games.as_ref()?))) else { continue };
        status(format!("Comparing {}…", s.fullname));
        let mut check = |src: &Path, meta: &Metadata| {
            let dst = mirror(dest, src);
            let Ok(d) = std::fs::metadata(long(&dst)) else { return };
            let diff = nanos(FileTime::from_last_modification_time(&d)) - nanos(FileTime::from_last_modification_time(meta));
            if d.is_file() && d.len() == meta.len() && diff.abs() <= MTIME_TOLERANCE_NS {
                r.bytes += d.len();
                r.files.push(dst);
            } else {
                r.kept += 1;
            }
        };
        let mut errors = Vec::new();
        for p in list.games.iter().filter(|g| keys.contains(g.key.as_str())).flat_map(|g| &g.paths) {
            let src = s.rom_dir.join(p);
            match std::fs::metadata(long(&src)) {
                Ok(m) if m.is_file() => check(&src, &m),
                Ok(_) => walk(&src, &[], true, &mut errors, |p, m| {
                    if m.is_file() {
                        check(p, m);
                    }
                }),
                Err(_) => {}
            }
        }
        // art of these games only; a name another game shares keeps its art
        let rest: BTreeSet<String> = list.games.iter().filter(|g| !keys.contains(g.key.as_str())).map(|g| g.key.clone()).collect();
        let (_, stems) = list.left_out(&rest);
        if let Some(d) = &s.media_dir {
            walk(d, &[], true, &mut errors, |p, m| {
                if m.is_file() && p.file_name().is_some_and(|n| stems.contains(&media_stem(&n.to_string_lossy()))) {
                    check(p, m);
                }
            });
            r.roots.push(mirror(dest, d));
        }
        r.roots.push(mirror(dest, &s.rom_dir));
    }
    r.files.sort();
    r.games = games;
    Ok(r)
}

/// After the files are gone: the manifest's record of these systems. One without games left
/// isn't offered by Deploy any more.
pub fn update_manifest(m: &mut Manifest, dest: &Path, systems: &BTreeSet<String>) {
    for s in m.catalog.systems.iter_mut().filter(|s| systems.contains(&s.name)) {
        let list = crate::games::list(&mirror(dest, &s.rom_dir));
        (s.rom_files, s.rom_bytes) = (list.files, list.bytes);
    }
    m.catalog.systems.retain(|s| s.rom_files > 0 || !systems.contains(&s.name));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Profile};
    use crate::scan::{scan, tests::fake_install};
    use std::fs;

    #[test]
    fn removes_only_unselected_games_this_pc_still_has() {
        let tmp = tempfile::tempdir().unwrap();
        let (es, roms) = fake_install(&tmp.path().join("main"));
        let w = |p: PathBuf, s: &str| {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, s).unwrap();
        };
        for f in [r"snes\b.sfc", r"snes\c.sfc", r"snes\Folder\disc.bin", r"snes\d.sfc"] {
            w(roms.join(f), f);
        }
        let media = es.join(r"ES-DE\downloaded_media\snes\covers");
        for f in ["a.png", "b.png", "folder.png"] {
            w(media.join(f), f);
        }
        let drive = tmp.path().join("drive");
        fs::create_dir_all(&drive).unwrap();
        let pick = |keys: &[&str]| [("snes".to_string(), keys.iter().map(|k| k.to_string()).collect())].into();
        let mut cfg = Config { es_root: Some(es.clone()), dest: Some(drive.clone()), copy_exe: Some(false), systems: ["snes".to_string(), "psx".to_string()].into(), ..Default::default() };
        // another device's profile wants d.sfc
        cfg.profiles.insert("Deck".into(), Profile { dest: Some(drive.clone()), systems: ["snes".to_string()].into(), games: pick(&["d.sfc"]), ..Default::default() });
        for p in [None, Some("Deck".to_string())] {
            crate::export::headless(&crate::export::Headless { profile: p, ..Default::default() }, cfg.clone(), &|_| {}).unwrap();
        }
        // on the drive: a save next to a game, a newer file in a folder, another PC's game
        let there = |f: &str| mirror(&drive, &roms.join(f));
        w(there(r"snes\b.srm"), "save");
        w(there(r"snes\Folder\save.dat"), "save");
        w(there(r"snes\theirs.sfc"), "x");
        w(there(r"snes\c.sfc"), "changed on the drive");

        let cat = scan(&es, &AtomicBool::new(false), &mut |_| {}).unwrap();
        let mut sel = Selection { systems: ["snes".to_string()].into(), games: pick(&["a.sfc"]), ..Default::default() };
        let mut m = crate::manifest::load(&drive).unwrap().unwrap();
        let found = find(&cat, &sel, None, &drive, &m);
        assert_eq!(found.iter().map(|g| g.key.as_str()).collect::<Vec<_>>(), ["b.chd", "b.sfc", "c.sfc", "Folder"], "not a (selected), d (Deck) or theirs");

        let no = AtomicBool::new(false);
        let r = removal(&cat, found, &drive, &no, &mut |_| {}).unwrap();
        assert_eq!((r.files.len(), r.kept), (5, 1), "{:?}", r.files);
        let (tx, _rx) = crossbeam_channel::unbounded();
        let rep = crate::sync::execute(&r.plan(), false, &no, &tx);
        assert_eq!((rep.pruned, rep.failed.len()), (5, 0), "{rep:?}");
        for left in [r"snes\a.sfc", r"snes\d.sfc", r"snes\b.srm", r"snes\Folder\save.dat", r"snes\theirs.sfc", r"snes\c.sfc"] {
            assert!(there(left).is_file(), "{left}");
        }
        assert!(!there(r"snes\b.sfc").exists() && !there(r"snes\Folder\disc.bin").exists() && !there(r"psx\b.chd").exists());
        assert!(mirror(&drive, &media.join("a.png")).is_file() && !mirror(&drive, &media.join("b.png")).exists());
        assert!(roms.join(r"snes\b.sfc").is_file() && media.join("b.png").is_file(), "this PC keeps everything");

        update_manifest(&mut m, &drive, &r.games.iter().map(|g| g.system.clone()).collect());
        assert_eq!(m.catalog.systems.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["snes"]);

        // a drive filled from somewhere else is never offered
        m.catalog.roots.es_root = "Z:\\Other".into();
        sel.games.clear();
        assert!(find(&cat, &Selection::default(), None, &drive, &m).is_empty());
    }
}
