//! `ES-DE\collections\custom-<name>.cfg`: the user's own collections, one game per line.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use super::read_text;
use crate::paths::{key, normalize, strip_prefix_ci};
use crate::scan::SysEntry;

/// Collection name -> the paths in it, as [`key`]s with `%ROMPATH%` filled in.
pub fn read(dir: &Path, rom_dir: &Path) -> BTreeMap<String, Vec<String>> {
    let Ok(rd) = std::fs::read_dir(dir) else { return BTreeMap::new() };
    rd.flatten()
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().into_owned();
            let name = file.strip_prefix("custom-")?.strip_suffix(".cfg").filter(|n| !n.is_empty())?.to_string();
            let games = read_text(&e.path())
                .ok()?
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(|l| key(&normalize(Path::new(&l.replace("%ROMPATH%", &rom_dir.to_string_lossy())))))
                .collect();
            Some((name, games))
        })
        .collect()
}

/// Notes on every game which collections it is in.
pub fn describe(collections: &BTreeMap<String, Vec<String>>, systems: &mut [SysEntry]) {
    if collections.is_empty() {
        return;
    }
    for s in systems {
        let Some(list) = s.games.as_mut() else { continue };
        // top-level entry of the ROM folder -> its game
        let mut owner: HashMap<String, usize> = HashMap::new();
        for (i, g) in list.games.iter().enumerate() {
            owner.extend(g.paths.iter().map(|p| (key(p), i)));
        }
        for (name, paths) in collections {
            for p in paths {
                let Some(rel) = strip_prefix_ci(Path::new(p), &s.rom_dir) else { continue };
                // the game's own entry, or the folder it is in
                let hit = rel.ancestors().find_map(|a| owner.get(&key(a)));
                if let Some(&i) = hit {
                    list.games[i].meta.collections.insert(name.clone());
                }
            }
        }
    }
}
