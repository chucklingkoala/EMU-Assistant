//! Selection logic shared by the window and headless mode: default selections, which
//! emulators go along, how much space a selection needs and whether it fits.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::config::Config;
use crate::drives::DriveInfo;
use crate::extras::DriveEmu;
use crate::fill::{self, Emus, FillResult, FillRules};
use crate::fsutil::human_bytes;
use crate::games::GameList;
use crate::plan::{Plan, Selection};
use crate::scan::{Catalog, EmuEntry, SysEntry};
use crate::sync::Report;

/// The Export selection remembered in the config, limited to what the catalog has.
pub fn export_selection(cat: &Catalog, cfg: &Config) -> Selection {
    let all_globals: BTreeSet<String> = cat.globals.iter().map(|g| g.id.clone()).collect();
    Selection {
        systems: cat.systems.iter().map(|s| s.name.clone()).filter(|s| cfg.systems.contains(s)).collect(),
        emulators: BTreeSet::new(),
        globals: match &cfg.globals {
            Some(g) => g.intersection(&all_globals).cloned().collect(),
            None => all_globals,
        },
        media: cfg.media.unwrap_or(true),
        gamelists: cfg.gamelists.unwrap_or(true),
        exclude_cheats: cfg.exclude_cheats.unwrap_or(true),
        exclude_thumbnails: cfg.exclude_thumbnails.unwrap_or(true),
        games: cfg.games.clone(),
        no_console: cfg.no_console.clone(),
        no_art: cfg.no_art.clone(),
    }
}

/// Deploy without a profile: everything on the drive.
pub fn deploy_selection(cat: &Catalog, cfg: &Config) -> Selection {
    Selection {
        systems: cat.systems.iter().map(|s| s.name.clone()).collect(),
        emulators: BTreeSet::new(),
        globals: cat.globals.iter().map(|g| g.id.clone()).collect(),
        media: true,
        gamelists: true,
        exclude_cheats: cfg.exclude_cheats.unwrap_or(true),
        exclude_thumbnails: cfg.exclude_thumbnails.unwrap_or(true),
        ..Default::default()
    }
}

/// Deploy with a profile recorded on the drive: what was exported for that device,
/// limited to what the drive has. Returns the selection and the emulator overrides that
/// tick exactly the profile's emulators.
pub fn deploy_profile_selection(cat: &Catalog, cfg: &Config, p: &Selection) -> (Selection, BTreeMap<String, bool>) {
    let systems: BTreeSet<String> = cat.systems.iter().map(|s| s.name.clone()).filter(|s| p.systems.contains(s)).collect();
    let sel = Selection {
        games: p.games.iter().filter(|(s, _)| systems.contains(*s)).map(|(s, g)| (s.clone(), g.clone())).collect(),
        systems,
        emulators: BTreeSet::new(),
        globals: cat.globals.iter().map(|g| g.id.clone()).filter(|g| p.globals.contains(g)).collect(),
        media: p.media,
        gamelists: p.gamelists,
        exclude_cheats: cfg.exclude_cheats.unwrap_or(true),
        exclude_thumbnails: cfg.exclude_thumbnails.unwrap_or(true),
        ..Default::default()
    };
    let overrides = cat.emulators.keys().map(|id| (id.clone(), p.emulators.contains(id))).collect();
    (sel, overrides)
}

/// How much of a console is taken.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Pick {
    Off,
    All,
    Games(BTreeSet<String>),
}

fn pick_of(sel: &Selection, system: &str) -> Pick {
    match (sel.systems.contains(system), sel.games.get(system)) {
        (false, _) => Pick::Off,
        (true, None) => Pick::All,
        (true, Some(g)) => Pick::Games(g.clone()),
    }
}

/// What the user of a device changed in what a drive offers it. Only the differences: what
/// the drive gets later comes along like before.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Choice {
    /// The profile these are changes to.
    pub profile: Option<String>,
    consoles: BTreeMap<String, Pick>,
    media: Option<bool>,
    gamelists: Option<bool>,
    globals: BTreeMap<String, bool>,
    emulators: BTreeMap<String, bool>,
}

impl Choice {
    /// The changes that make `now` of `offer` (selection and emulator overrides).
    pub fn between(cat: &Catalog, offer: (&Selection, &BTreeMap<String, bool>), now: (&Selection, &BTreeMap<String, bool>)) -> Self {
        let ((a, a_emus), (b, b_emus)) = (offer, now);
        Choice {
            profile: None,
            consoles: cat.systems.iter().map(|s| (s.name.clone(), pick_of(b, &s.name))).filter(|(n, p)| *p != pick_of(a, n)).collect(),
            media: (a.media != b.media).then_some(b.media),
            gamelists: (a.gamelists != b.gamelists).then_some(b.gamelists),
            globals: cat
                .globals
                .iter()
                .map(|g| (g.id.clone(), b.globals.contains(&g.id)))
                .filter(|(id, on)| a.globals.contains(id) != *on)
                .collect(),
            emulators: b_emus.iter().filter(|(id, on)| a_emus.get(*id) != Some(*on)).map(|(id, on)| (id.clone(), *on)).collect(),
        }
    }

    pub fn apply(&self, cat: &Catalog, sel: &mut Selection, emus: &mut BTreeMap<String, bool>) {
        for (name, pick) in self.consoles.iter().filter(|(n, _)| cat.systems.iter().any(|s| s.name == **n)) {
            sel.games.remove(name);
            match pick {
                Pick::Off => {
                    sel.systems.remove(name);
                }
                Pick::All => {
                    sel.systems.insert(name.clone());
                }
                Pick::Games(g) => {
                    sel.systems.insert(name.clone());
                    sel.games.insert(name.clone(), g.clone());
                }
            }
        }
        sel.media = self.media.unwrap_or(sel.media);
        sel.gamelists = self.gamelists.unwrap_or(sel.gamelists);
        for (id, on) in self.globals.iter().filter(|(id, _)| cat.globals.iter().any(|g| g.id == **id)) {
            if *on {
                sel.globals.insert(id.clone());
            } else {
                sel.globals.remove(id);
            }
        }
        emus.extend(self.emulators.iter().map(|(id, on)| (id.clone(), *on)));
    }

    pub fn is_empty(&self) -> bool {
        *self == Choice { profile: self.profile.clone(), ..Default::default() }
    }
}

/// Emulators referenced by the selected systems: id -> (used by default/override, system names).
pub fn relevant_emus(cat: &Catalog, sel: &Selection) -> BTreeMap<String, (bool, Vec<String>)> {
    let mut m: BTreeMap<String, (bool, Vec<String>)> = BTreeMap::new();
    for s in cat.systems.iter().filter(|s| sel.systems.contains(&s.name)) {
        for id in &s.emus_in_use {
            let e = m.entry(id.clone()).or_default();
            e.0 = true;
            e.1.push(s.fullname.clone());
        }
        for id in &s.emus_alt {
            m.entry(id.clone()).or_default().1.push(s.fullname.clone());
        }
    }
    m
}

/// The catalog's emulators that no selected system uses, which can be ticked by hand.
pub fn other_emus(cat: &Catalog, sel: &Selection) -> Vec<String> {
    let relevant = relevant_emus(cat, sel);
    cat.emulators.values().filter(|e| e.copyable && !relevant.contains_key(&e.id)).map(|e| e.id.clone()).collect()
}

/// The emulators to add to a drive another machine set up: only ones ticked by hand, from
/// the `Emulators` folder, that the drive lacks.
pub fn added_emus(cat: &Catalog, overrides: &BTreeMap<String, bool>, drive: &BTreeMap<String, DriveEmu>) -> BTreeSet<String> {
    drive
        .iter()
        .filter(|(id, st)| st.missing() && overrides.get(*id) == Some(&true) && cat.emulators.get(*id).is_some_and(|e| e.copyable))
        .map(|(id, _)| id.clone())
        .collect()
}

/// The emulators that go along: ticked automatically when in use, unless overridden, and
/// the others that were ticked by hand.
pub fn effective_emus(cat: &Catalog, sel: &Selection, overrides: &BTreeMap<String, bool>) -> BTreeSet<String> {
    let others = other_emus(cat, sel).into_iter().filter(|id| overrides.get(id) == Some(&true));
    relevant_emus(cat, sel)
        .into_iter()
        .filter(|(id, (in_use, _))| {
            cat.emulators
                .get(id)
                .is_some_and(|e| e.copyable && overrides.get(id).copied().unwrap_or(*in_use && e.auto))
        })
        .map(|(id, _)| id)
        .chain(others)
        .collect()
}

/// Emulator size with skipped optional folders (cheats / thumbnails) left out.
pub fn emu_bytes(e: &EmuEntry, sel: &Selection) -> u64 {
    let skipped: u64 = e.optional_dirs.iter().filter(|o| sel.excludes_kind(&o.kind)).map(|o| o.bytes).sum();
    e.bytes.saturating_sub(skipped)
}

/// The game list and picked games of a system whose games are picked one by one.
pub fn picked_games<'a>(s: &'a SysEntry, sel: &'a Selection) -> Option<(&'a GameList, &'a BTreeSet<String>)> {
    Some((s.games.as_ref()?, sel.games.get(&s.name)?))
}

/// ROM bytes of the picked games, and their share of the system's games (for media).
pub fn rom_bytes(s: &SysEntry, sel: &Selection) -> (u64, f64) {
    match picked_games(s, sel) {
        Some((list, picked)) => {
            let share = list.picked_count(picked) as f64 / list.games.len().max(1) as f64;
            (list.picked(picked).1, share)
        }
        None => (s.rom_bytes, 1.0),
    }
}

/// Space one system needs with the current media / gamelist options.
pub fn system_bytes(s: &SysEntry, sel: &Selection) -> u64 {
    let (roms, share) = rom_bytes(s, sel);
    roms + if sel.media { (s.media_bytes as f64 * share) as u64 } else { 0 } + if sel.gamelists { s.gamelist_bytes } else { 0 }
}

pub fn selected_bytes(cat: &Catalog, sel: &Selection) -> u64 {
    let sys: u64 = cat.systems.iter().filter(|s| sel.systems.contains(&s.name)).map(|s| system_bytes(s, sel)).sum();
    let emu: u64 = sel.emulators.iter().filter_map(|id| cat.emulators.get(id)).map(|e| emu_bytes(e, sel)).sum();
    let glob: u64 = cat.globals.iter().filter(|g| sel.globals.contains(&g.id)).map(|g| g.bytes).sum();
    sys + emu + glob
}

/// Applies a game pick: every game means no filter (new games are copied too), none
/// unticks the system.
pub fn set_games(sel: &mut Selection, system: &str, picked: BTreeSet<String>, total: usize) {
    if picked.is_empty() {
        sel.games.remove(system);
        sel.systems.remove(system);
    } else {
        if picked.len() >= total {
            sel.games.remove(system);
        } else {
            sel.games.insert(system.to_string(), picked);
        }
        sel.systems.insert(system.to_string());
    }
}

/// Chooses the consoles and games of `sel` by `rules`; unchanged when what always comes
/// along doesn't fit. `fixed_emus`: the emulators that go to another PC's drive, where
/// nothing else but ROMs and media is sent.
pub fn fill_selection(
    cat: &Catalog,
    sel: &mut Selection,
    overrides: &BTreeMap<String, bool>,
    fixed_emus: Option<&BTreeSet<String>>,
    rules: &FillRules,
) -> FillResult {
    let mut opts = sel.clone();
    if fixed_emus.is_some() {
        opts.globals.clear();
        opts.gamelists = false;
    }
    let emus = fixed_emus.map_or(Emus::Auto(overrides), Emus::Fixed);
    let r = fill::fill(cat, &opts, &emus, rules, crate::update::version::now_unix());
    if r.short.is_none() {
        r.apply(cat, sel);
    }
    r
}

/// Volumes without room for what the plan copies there. `free` gives a volume's free bytes.
pub fn space_problems(plan: &Plan, free: impl Fn(&str) -> Option<u64>) -> Vec<String> {
    plan.bytes_by_volume
        .iter()
        .filter_map(|(vol, need)| {
            let free = free(vol)?;
            (free < *need)
                .then(|| format!("Not enough space on {vol}: needs {}, only {} free", human_bytes(*need), human_bytes(free)))
        })
        .collect()
}

/// FAT32 can't hold files of 4 GiB or more.
pub fn fat32_problems(plan: &Plan, drives: &[DriveInfo]) -> Vec<String> {
    const FAT32_MAX: u64 = u32::MAX as u64;
    let mut out = Vec::new();
    for (vol, largest) in &plan.largest_file_by_volume {
        if *largest <= FAT32_MAX {
            continue;
        }
        let fat32 = drives.iter().any(|d| d.root.eq_ignore_ascii_case(vol) && d.fs.eq_ignore_ascii_case("FAT32"));
        if fat32 {
            out.push(format!(
                "{vol} is formatted as FAT32, which can't hold files of 4 GB or more (the largest file here is {}). Format the drive as exFAT or NTFS.",
                human_bytes(*largest)
            ));
        }
    }
    out
}

pub fn fmt_secs(s: f64) -> String {
    let s = s.max(0.0) as u64;
    match s {
        s if s >= 3600 => format!("{}h {:02}m", s / 3600, (s % 3600) / 60),
        s if s >= 60 => format!("{}m {:02}s", s / 60, s % 60),
        s => format!("{s}s"),
    }
}

pub fn report_summary(r: &Report) -> String {
    let mut s = format!(
        "{} {} files ({}) in {}",
        if r.cancelled { "Cancelled after copying" } else { "Last run: copied" },
        r.copied,
        human_bytes(r.copied_bytes),
        fmt_secs(r.elapsed.as_secs_f64())
    );
    if r.pruned > 0 {
        s += &format!(", deleted {}", r.pruned);
    }
    if !r.failed.is_empty() {
        s += &format!(", {} errors (see log)", r.failed.len());
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::{scan, tests::fake_install};
    use std::sync::atomic::AtomicBool;

    fn cat() -> (tempfile::TempDir, Catalog) {
        let tmp = tempfile::tempdir().unwrap();
        let (es, _) = fake_install(tmp.path());
        let cat = scan(&es, &AtomicBool::new(false), &mut |_| {}).unwrap();
        (tmp, cat)
    }

    #[test]
    fn export_selection_follows_the_config() {
        let (_tmp, cat) = cat();
        let cfg = Config {
            systems: ["snes".to_string(), "gone".to_string()].into(),
            globals: Some(["themes".to_string()].into()),
            media: Some(false),
            ..Default::default()
        };
        let sel = export_selection(&cat, &cfg);
        assert_eq!(sel.systems, ["snes".to_string()].into());
        assert!(sel.globals.iter().all(|g| g == "themes"));
        assert!(!sel.media && sel.gamelists && sel.exclude_cheats);

        let all = deploy_selection(&cat, &cfg);
        assert_eq!(all.systems.len(), cat.systems.len());
        assert_eq!(all.globals.len(), cat.globals.len());
    }

    #[test]
    fn deploy_profile_ticks_that_devices_part() {
        let (_tmp, cat) = cat();
        let profile = Selection {
            systems: ["snes".to_string(), "not_on_drive".to_string()].into(),
            emulators: ["BSNES".to_string()].into(),
            globals: ["themes".to_string()].into(),
            media: false,
            gamelists: true,
            games: [("snes".to_string(), ["a.sfc".to_string()].into()), ("not_on_drive".to_string(), BTreeSet::new())].into(),
            ..Default::default()
        };
        let (sel, ov) = deploy_profile_selection(&cat, &Config::default(), &profile);
        assert_eq!(sel.systems, ["snes".to_string()].into());
        assert_eq!(sel.games.keys().collect::<Vec<_>>(), ["snes"]);
        assert!(!sel.media && sel.gamelists);
        assert!(sel.globals.iter().all(|g| g == "themes"));
        // only the profile's emulators go along, even though RetroArch is in use for snes
        let emus = effective_emus(&cat, &sel, &ov);
        assert_eq!(emus, ["BSNES".to_string()].into());
    }

    #[test]
    fn emulators_follow_systems_and_overrides() {
        let (_tmp, cat) = cat();
        let mut sel = Selection::default();
        sel.systems.insert("snes".into());
        let auto = effective_emus(&cat, &sel, &BTreeMap::new());
        assert!(auto.contains("RETROARCH"), "{auto:?}");
        let off = effective_emus(&cat, &sel, &[("RETROARCH".to_string(), false)].into());
        assert!(!off.contains("RETROARCH"));
        assert!(effective_emus(&cat, &Selection::default(), &BTreeMap::new()).is_empty());
    }

    #[test]
    fn sizes_add_up() {
        let (_tmp, cat) = cat();
        let mut sel = Selection { media: true, gamelists: true, ..Default::default() };
        sel.systems.insert("snes".into());
        let snes = cat.systems.iter().find(|s| s.name == "snes").unwrap();
        assert_eq!(system_bytes(snes, &sel), snes.rom_bytes + snes.media_bytes + snes.gamelist_bytes);
        sel.media = false;
        assert_eq!(system_bytes(snes, &sel), snes.rom_bytes + snes.gamelist_bytes);
        sel.emulators = effective_emus(&cat, &sel, &BTreeMap::new());
        assert!(selected_bytes(&cat, &sel) > system_bytes(snes, &sel));
    }

    #[test]
    fn a_choice_keeps_only_the_changes() {
        let (_tmp, cat) = cat();
        let cfg = Config::default();
        let (offer, none) = (deploy_selection(&cat, &cfg), BTreeMap::new());
        assert!(Choice::between(&cat, (&offer, &none), (&offer, &none)).is_empty());

        let mut now = offer.clone();
        now.games.insert("snes".into(), ["a.sfc".to_string()].into());
        now.media = false;
        let emus: BTreeMap<String, bool> = [("RETROARCH".to_string(), false)].into();
        let c = Choice::between(&cat, (&offer, &none), (&now, &emus));
        assert!(!c.is_empty());
        let (mut sel, mut got) = (offer.clone(), BTreeMap::new());
        c.apply(&cat, &mut sel, &mut got);
        assert_eq!((&sel, &got), (&now, &emus));
        // survives the config file, and consoles that left the drive
        let c: Choice = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        let mut sel = Selection::default();
        c.apply(&Catalog::default(), &mut sel, &mut BTreeMap::new());
        assert!(sel.systems.is_empty());

        // an unticked console stays off while a new one comes along
        let mut off = offer.clone();
        off.systems.remove("snes");
        let c = Choice::between(&cat, (&offer, &none), (&off, &none));
        let mut later = offer.clone();
        later.systems.insert("new".into());
        c.apply(&cat, &mut later, &mut BTreeMap::new());
        assert!(later.systems.contains("new") && !later.systems.contains("snes"));
    }

    #[test]
    fn game_picks() {
        let mut sel = Selection::default();
        set_games(&mut sel, "switch", ["a".to_string()].into(), 3);
        assert!(sel.systems.contains("switch") && sel.games["switch"].len() == 1);
        set_games(&mut sel, "switch", ["a", "b", "c"].map(String::from).into(), 3);
        assert!(sel.systems.contains("switch") && !sel.games.contains_key("switch"));
        set_games(&mut sel, "switch", BTreeSet::new(), 3);
        assert!(!sel.systems.contains("switch"));
    }

    #[test]
    fn space_and_fat32() {
        let mut plan = Plan::default();
        plan.bytes_by_volume.insert(r"E:\".into(), 100);
        plan.largest_file_by_volume.insert(r"E:\".into(), 5 << 30);
        assert_eq!(space_problems(&plan, |_| Some(50)).len(), 1);
        assert!(space_problems(&plan, |_| Some(500)).is_empty());
        let drive = |fs: &str| DriveInfo { root: r"E:\".into(), label: String::new(), fs: fs.into(), ..Default::default() };
        assert_eq!(fat32_problems(&plan, &[drive("FAT32")]).len(), 1);
        assert!(fat32_problems(&plan, &[drive("exFAT")]).is_empty());
    }

    #[test]
    fn durations() {
        assert_eq!(fmt_secs(5.0), "5s");
        assert_eq!(fmt_secs(125.0), "2m 05s");
        assert_eq!(fmt_secs(3700.0), "1h 01m");
    }
}
