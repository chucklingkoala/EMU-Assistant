//! What of a package is already at the destination, looked up once so that choosing games
//! can tell right away how much space a selection still needs. Analyze gives the exact
//! number afterwards.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use crate::fsutil::walk;
use crate::games::Game;
use crate::paths::long;
use crate::plan::Selection;
use crate::scan::{Catalog, SysEntry};
use crate::select::{emu_bytes, picked_games};

/// A console's ROM folder at the destination.
#[derive(Debug, Default)]
struct Folder {
    /// Files and folders in it, relative and lowercase.
    entries: HashSet<String>,
    bytes: u64,
}

#[derive(Debug, Default)]
pub struct Here {
    roms: BTreeMap<String, Folder>,
    emulators: BTreeSet<String>,
    globals: BTreeSet<String>,
}

fn name(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").to_lowercase()
}

impl Here {
    /// Looks at the destination; `dst` gives the place of a source path there.
    pub fn look(cat: &Catalog, dst: &dyn Fn(&Path) -> PathBuf) -> Here {
        let mut out = Here::default();
        for s in &cat.systems {
            let dir = dst(&s.rom_dir);
            let mut f = Folder::default();
            walk(&dir, &[], true, &mut Vec::new(), |p, meta| {
                let Ok(rel) = p.strip_prefix(&dir) else { return };
                if meta.is_file() {
                    f.bytes += meta.len();
                }
                // a game can be a folder
                for a in rel.ancestors().filter(|a| !a.as_os_str().is_empty()) {
                    if !f.entries.insert(name(a)) {
                        break;
                    }
                }
            });
            out.roms.insert(s.name.clone(), f);
        }
        let filled = |d: &Path| std::fs::read_dir(long(d)).is_ok_and(|mut r| r.next().is_some());
        out.emulators = cat.emulators.values().filter(|e| e.dir.as_ref().is_some_and(|d| filled(&dst(d)))).map(|e| e.id.clone()).collect();
        out.globals = cat
            .globals
            .iter()
            .filter(|g| {
                let d = dst(&g.src);
                filled(&d) || long(&d).is_file()
            })
            .map(|g| g.id.clone())
            .collect();
        out
    }

    pub fn has_game(&self, system: &str, g: &Game) -> bool {
        self.roms.get(system).is_some_and(|f| !g.paths.is_empty() && g.paths.iter().all(|p| f.entries.contains(&name(p))))
    }

    /// Bytes of the console's selected games, and their media, that aren't there yet.
    pub fn missing_system(&self, s: &SysEntry, sel: &Selection) -> u64 {
        let there = self.roms.get(&s.name);
        let empty = there.is_none_or(|f| f.entries.is_empty());
        let (roms, share) = match &s.games {
            Some(list) => {
                let picked = picked_games(s, sel).map(|(_, p)| p);
                let (n, bytes) = list
                    .games
                    .iter()
                    .filter(|g| picked.is_none_or(|p| p.contains(&g.key)) && !self.has_game(&s.name, g))
                    .fold((0u64, 0u64), |(n, b), g| (n + 1, b + g.bytes));
                (bytes + if empty { list.shared_bytes } else { 0 }, n as f64 / list.games.len().max(1) as f64)
            }
            None => {
                let missing = s.rom_bytes.saturating_sub(there.map_or(0, |f| f.bytes));
                (missing, missing as f64 / s.rom_bytes.max(1) as f64)
            }
        };
        roms + if sel.media { (s.media_bytes as f64 * share) as u64 } else { 0 } + if sel.gamelists && empty { s.gamelist_bytes } else { 0 }
    }

    /// Bytes of the emulators and ES-DE parts that aren't there yet.
    pub fn missing_rest(&self, cat: &Catalog, sel: &Selection) -> u64 {
        let emus = sel.emulators.iter().filter(|id| !self.emulators.contains(*id)).filter_map(|id| cat.emulators.get(id)).map(|e| emu_bytes(e, sel));
        let globals = cat.globals.iter().filter(|g| sel.globals.contains(&g.id) && !self.globals.contains(&g.id)).map(|g| g.bytes);
        emus.chain(globals).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games;

    #[test]
    fn counts_only_what_is_missing() {
        let t = tempfile::tempdir().unwrap();
        let (src, dst) = (t.path().join("src"), t.path().join("dst"));
        for (p, n) in [("snes/Zelda.sfc", 100), ("snes/Mario.sfc", 50), ("snes/Doom/doom.wad", 30)] {
            let p = p.split('/').fold(src.clone(), |a, b| a.join(b));
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, vec![0; n]).unwrap();
        }
        std::fs::create_dir_all(dst.join("snes").join("Doom")).unwrap();
        std::fs::write(dst.join("snes").join("ZELDA.sfc"), vec![0; 100]).unwrap();
        std::fs::write(dst.join("snes").join("Doom").join("doom.wad"), vec![0; 30]).unwrap();

        let mut s = SysEntry {
            name: "snes".into(),
            fullname: "SNES".into(),
            rom_dir: src.join("snes"),
            rom_files: 3,
            rom_bytes: 180,
            gamelist_dir: None,
            gamelist_bytes: 0,
            media_dir: None,
            media_bytes: 300,
            emus_in_use: vec![],
            emus_alt: vec![],
            noload: false,
            games: None,
        };
        let cat = Catalog { systems: vec![s.clone()], ..Default::default() };
        let here = Here::look(&cat, &|p| dst.join(p.strip_prefix(&src).unwrap()));
        let mut sel = Selection { systems: ["snes".to_string()].into(), ..Default::default() };
        assert_eq!(here.missing_system(&s, &sel), 50, "without a game list: by size");

        let list = games::list(&s.rom_dir);
        let there: Vec<bool> = list.games.iter().map(|g| here.has_game("snes", g)).collect();
        assert_eq!(there.iter().filter(|b| **b).count(), list.games.len() - 1);
        let mario = list.games.iter().find(|g| g.key.contains("Mario")).unwrap().key.clone();
        let zelda = list.games.iter().find(|g| g.key.contains("Zelda")).unwrap().key.clone();
        let n = list.games.len() as u64;
        s.games = Some(list);
        assert_eq!(here.missing_system(&s, &sel), 50);
        sel.media = true;
        assert_eq!(here.missing_system(&s, &sel), 50 + 300 / n, "media of the missing game");
        sel.media = false;
        sel.games.insert("snes".into(), [zelda].into());
        assert_eq!(here.missing_system(&s, &sel), 0);
        sel.games.insert("snes".into(), [mario].into());
        assert_eq!(here.missing_system(&s, &sel), 50);
    }
}
