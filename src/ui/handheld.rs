//! What the handheld screen does, without drawing it: which screen is shown, which job
//! comes next, how a list is walked through, and what a plan means in games and saves.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use filetime::FileTime;

use crate::bringback::{classify, Class};
use crate::paths::{key, long, volume_root};
use crate::plan::{nanos, Plan, MTIME_TOLERANCE_NS};

/// Which way the games go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Side {
    /// This machine gets games from the drive.
    #[default]
    Device,
    /// This machine's games go to the drive.
    Source,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Task {
    /// Looks at this machine's ES-DE.
    Scan,
    /// Analyze: what would be copied.
    Plan,
    /// Find changes: the saves to bring over.
    Find,
    /// Looks for newer programs.
    CheckUpdates,
    /// Looks up the files of games to remove from the drive.
    FindRemoval,
    /// Looks at the drive for direct play.
    CheckPlay,
    Copy,
    Send,
    Update,
    Restore,
    Remove,
    /// Turns direct play on or off, or downloads for it.
    PlayOn,
    PlayOff,
    PlayDownload,
    /// Updates EMU Assistant.
    App,
}

impl Task {
    /// It only looks, so it can be stopped without asking.
    pub fn looks(self) -> bool {
        self <= Task::CheckPlay
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Screen {
    #[default]
    Home,
    Get,
    Send,
    Working,
    Done,
    /// Asks before direct play is turned off.
    PlayOff,
    // lists
    /// What would be copied.
    Details,
    Saves,
    Consoles,
    Games,
    Options,
    Fill,
    More,
    Profile,
    Drive,
    Folders,
    Settings,
    Updates,
    Backups,
    /// The games that can go from the drive.
    Remove,
    Play,
    Log,
}

impl Screen {
    pub fn is_list(self) -> bool {
        self >= Screen::Details
    }
}

/// How a job ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Good(String),
    Cancelled,
    Bad(Vec<String>),
}

#[derive(Debug, Default)]
pub(super) struct Flow {
    pub screen: Screen,
    /// The screens to go back to.
    below: Vec<Screen>,
    /// The job the user asked for.
    asked: Option<Task>,
    running: Option<Task>,
    /// The checks that were done, and for what: they aren't repeated for the same.
    tried: BTreeMap<Task, String>,
    /// Why a check gave nothing.
    pub problems: BTreeMap<Task, String>,
    pub outcome: Option<(Task, Outcome)>,
    /// Asking whether to stop the copy.
    pub ask_stop: bool,
}

impl Flow {
    pub fn open(&mut self, s: Screen) {
        self.below.push(std::mem::replace(&mut self.screen, s));
        self.ask_stop = false;
    }

    pub fn home(&mut self) {
        *self = Flow { asked: self.asked, running: self.running, tried: std::mem::take(&mut self.tried), problems: std::mem::take(&mut self.problems), ..Default::default() };
    }

    /// Forgets what was checked, so that it is looked at again.
    pub fn forget(&mut self, tasks: &[Task]) {
        for t in tasks {
            self.tried.remove(t);
            self.problems.remove(t);
        }
    }

    /// Whether `t` still has to look at `what`.
    pub fn untried(&self, t: Task, what: &str) -> bool {
        self.tried.get(&t).is_none_or(|w| w != what)
    }

    pub fn running(&self) -> Option<Task> {
        self.running
    }

    /// Something the user asked for that starts as soon as no other job runs.
    pub fn asked(&mut self) -> Option<Task> {
        if self.running.is_none() { self.asked.take() } else { None }
    }

    pub fn waiting(&self) -> bool {
        self.asked.is_some()
    }

    pub fn started(&mut self, t: Task, what: String) {
        self.running = Some(t);
        self.tried.insert(t, what);
    }

    /// The task needed another job first: it gets its turn after that one.
    pub fn again(&mut self) {
        if let Some(t) = self.running.take() {
            self.forget(&[t]);
        }
    }

    /// Asks for a job. What changes something shows its progress; what only looks doesn't
    /// take the screen.
    pub fn ask(&mut self, t: Task) {
        self.asked = Some(t);
        self.problems.remove(&t);
        if !t.looks() {
            self.outcome = None;
            self.below = vec![Screen::Home];
            self.screen = Screen::Working;
            self.ask_stop = false;
        }
    }

    /// A check ended.
    pub fn checked(&mut self, t: Task, problem: Option<String>) {
        self.running = None;
        match problem {
            Some(p) => self.problems.insert(t, p),
            None => self.problems.remove(&t),
        };
    }

    /// A job that changed something ended.
    pub fn finished(&mut self, t: Task, o: Outcome) {
        self.running = None;
        self.tried.remove(&t);
        self.home();
        self.outcome = Some((t, o));
        self.open(Screen::Done);
    }

    /// Stops after the job that runs. A check that is cut short is done later.
    pub fn interrupt(&mut self) {
        self.asked = None;
        self.ask_stop = false;
        if let Some(t) = self.running.filter(|t| t.looks()) {
            self.tried.remove(&t);
        }
    }

    /// The B button. True when the check that runs should be cancelled.
    pub fn back(&mut self) -> bool {
        match self.screen {
            Screen::Home => {
                // stays stopped: what it was for counts as tried
                self.asked = None;
                self.running.is_some()
            }
            // a copy is never stopped by one press
            Screen::Working => {
                self.ask_stop = !self.ask_stop && self.running.is_some();
                false
            }
            _ => {
                let left = self.screen;
                self.screen = self.below.pop().unwrap_or_default();
                // a check that was for the screen that is left
                matches!(
                    (left, self.running),
                    (Screen::Updates, Some(Task::CheckUpdates)) | (Screen::Play, Some(Task::CheckPlay)) | (Screen::Get, Some(Task::FindRemoval))
                )
            }
        }
    }
}

/// A way to go in a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Move {
    Up,
    Down,
    PageUp,
    PageDown,
    Left,
    Right,
}

/// Where the selection is: on a row, or on one of the buttons above the list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Cursor {
    pub row: usize,
    pub tool: Option<usize>,
}

impl Cursor {
    /// Keeps the cursor on something that exists: rows come and go. `head` tells which rows
    /// are only titles.
    pub fn fix(&mut self, rows: usize, tools: usize, head: &dyn Fn(usize) -> bool) {
        self.row = self.row.min(rows.saturating_sub(1));
        match (self.row..rows).find(|&r| !head(r)).or_else(|| (0..self.row).rev().find(|&r| !head(r))) {
            Some(r) => self.row = r,
            None if tools > 0 => self.tool = Some(self.tool.unwrap_or(0)),
            None => self.tool = None,
        }
        self.tool = self.tool.filter(|_| tools > 0).map(|t| t.min(tools - 1));
    }

    /// Goes `m`. False when that is something for the row: left or right on it.
    pub fn go(&mut self, m: Move, rows: usize, tools: usize, page: usize, head: &dyn Fn(usize) -> bool) -> bool {
        let up = |from: usize| (0..from.min(rows)).rev().find(|&r| !head(r));
        let down = |from: usize| (from..rows).find(|&r| !head(r));
        if let Some(t) = self.tool {
            match m {
                Move::Left => self.tool = Some(t.saturating_sub(1)),
                Move::Right => self.tool = Some((t + 1).min(tools.saturating_sub(1))),
                Move::Down | Move::PageDown if down(0).is_some() => self.tool = None,
                _ => {}
            }
            return true;
        }
        let page = page.max(1);
        match m {
            Move::Left | Move::Right => return false,
            Move::Up => match up(self.row) {
                Some(r) => self.row = r,
                None if tools > 0 => self.tool = Some(0),
                None => {}
            },
            Move::Down => self.row = down(self.row + 1).unwrap_or(self.row),
            Move::PageUp => {
                let to = self.row.saturating_sub(page);
                let r = up(to + 1).or_else(|| down(to)).unwrap_or(self.row);
                if r == self.row && tools > 0 {
                    self.tool = Some(0);
                }
                self.row = r;
            }
            Move::PageDown => {
                let to = (self.row + page).min(rows.saturating_sub(1));
                self.row = down(to).or_else(|| up(to)).unwrap_or(self.row);
            }
        }
        true
    }
}

/// The folders of a package on another volume of this machine: the same ones, from `root`
/// on. `C:\` turns `D:\ES-DE` into `C:\ES-DE`.
pub(super) fn on_volume(roots: &crate::scan::Roots, root: &str) -> crate::scan::Roots {
    let to = |p: &Path| {
        let rest = p.components().filter(|c| matches!(c, std::path::Component::Normal(_)));
        rest.fold(PathBuf::from(root), |a, c| a.join(c))
    };
    crate::scan::Roots { es_root: to(&roots.es_root), rom_dir: to(&roots.rom_dir), media_dir: to(&roots.media_dir) }
}

/// The row to jump to from `row` in a list by name: the next or previous other first letter.
pub(super) fn next_letter(rows: usize, row: usize, forward: bool, title: &dyn Fn(usize) -> String) -> usize {
    let first = |r: usize| title(r).chars().next().map(|c| c.to_lowercase().next().unwrap_or(c)).map(|c| if c.is_alphabetic() { c } else { '0' });
    let here = first(row);
    if forward {
        (row + 1..rows).find(|&r| first(r) != here).unwrap_or(rows.saturating_sub(1))
    } else {
        let start = |of: usize| (0..of).rev().take_while(|&r| first(r) == first(of)).last().unwrap_or(of);
        // to the start of this letter first, then of the one before it
        match start(row) {
            s if s < row => s,
            0 => 0,
            s => start(s - 1),
        }
    }
}

/// A save at the destination that copying would replace.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Replaced {
    pub emu: String,
    pub name: String,
    pub dst: PathBuf,
    /// The one there is newer than the one that replaces it.
    pub newer_here: bool,
}

/// What would be copied.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct GetInfo {
    pub games: Vec<String>,
    /// Files that aren't a game's: media, emulators, ES-DE.
    pub other: u64,
    pub bytes: u64,
    pub replaced: Vec<Replaced>,
}

impl GetInfo {
    /// `roms` and `emus`: the ROM folders of the consoles and the emulator folders at the
    /// destination, with their names.
    pub fn of(plan: &Plan, roms: &[(String, PathBuf)], emus: &[(String, PathBuf)]) -> Self {
        let mut out = GetInfo { bytes: plan.copy_bytes, ..Default::default() };
        let mut games = BTreeMap::new();
        for i in &plan.copy {
            let within = |folders: &[(String, PathBuf)]| {
                folders.iter().find_map(|(n, d)| Some((n.clone(), i.dst.strip_prefix(d).ok()?.to_path_buf())))
            };
            if let Some((console, rel)) = within(roms) {
                match crate::games::name_in(&rel) {
                    Some((id, name)) => {
                        games.entry((console.clone(), id)).or_insert_with(|| format!("{console}: {name}"));
                    }
                    None => out.other += 1,
                }
                continue;
            }
            out.other += 1;
            let Some((emu, rel)) = within(emus).filter(|(_, rel)| classify(rel) == Some(Class::Save)) else { continue };
            if let Ok(m) = std::fs::metadata(long(&i.dst)) {
                out.replaced.push(Replaced {
                    emu,
                    name: rel.display().to_string(),
                    dst: i.dst.clone(),
                    newer_here: nanos(FileTime::from_last_modification_time(&m)) > nanos(i.mtime) + MTIME_TOLERANCE_NS,
                });
            }
        }
        out.games = games.into_values().collect();
        out
    }

    /// Empty when there is nothing to copy.
    pub fn summary(&self) -> String {
        let games = match self.games.len() {
            0 => None,
            1 => Some("1 game".to_string()),
            n => Some(format!("{n} games")),
        };
        let files = match self.other {
            0 => None,
            1 => Some("1 other file".to_string()),
            n => Some(format!("{n} other files")),
        };
        let parts: Vec<String> = games.into_iter().chain(files).collect();
        if parts.is_empty() {
            return String::new();
        }
        format!("{}, {}", parts.join(" and "), crate::fsutil::human_bytes(self.bytes))
    }
}

/// `plan` without the files that would replace `saves`.
pub(super) fn without(plan: &Plan, saves: &[Replaced]) -> Plan {
    let keep: HashSet<String> = saves.iter().map(|r| key(&r.dst)).collect();
    let mut out = plan.clone();
    out.copy.retain(|i| {
        let stays = keep.contains(&key(&i.dst));
        if stays {
            out.copy_bytes -= i.size;
            if let Some(b) = out.bytes_by_volume.get_mut(&volume_root(&i.dst).unwrap_or_default()) {
                *b -= i.size;
            }
        }
        !stays
    });
    out
}

/// The zoom at which the screen's large buttons fill a window of this size in pixels-at-100%.
pub(super) fn zoom_for(width: f32, height: f32) -> f32 {
    (width / 760.0).min(height / 480.0).clamp(0.8, 4.0)
}

/// Whether the package in `folder` was deployed to this machine before, and whether it
/// comes from this machine.
pub(super) fn known_here(m: &crate::manifest::Manifest, cfg: &crate::config::Config) -> (bool, bool) {
    let here = std::env::var("COMPUTERNAME").unwrap_or_default();
    (cfg.deploy_targets.contains_key(&key(&m.catalog.roots.es_root)), !here.is_empty() && m.source_machine.eq_ignore_ascii_case(&here))
}

/// A drive with a package, one that was deployed here before if there is one.
pub(super) fn find_package(cfg: &crate::config::Config) -> Option<PathBuf> {
    let mut found: Vec<(bool, PathBuf)> = crate::drives::list()
        .into_iter()
        .filter_map(|d| {
            let root = Path::new(&d.root).to_path_buf();
            let m = crate::manifest::load(&root).ok()??;
            let (known, source) = known_here(&m, cfg);
            Some((known && !source, root))
        })
        .collect();
    found.sort_by_key(|(known, _)| !known);
    found.into_iter().next().map(|(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::PlanItem;

    #[test]
    fn from_the_drive_to_the_games() {
        let mut f = Flow::default();
        assert!(f.untried(Task::Plan, "a"));
        f.started(Task::Plan, "a".into());
        assert!(!f.untried(Task::Plan, "a") && f.untried(Task::Plan, "b"), "another selection is looked at again");
        f.checked(Task::Plan, None);

        f.open(Screen::Get);
        f.ask(Task::Copy);
        assert_eq!((f.screen, f.asked()), (Screen::Working, Some(Task::Copy)));
        f.started(Task::Copy, String::new());
        f.finished(Task::Copy, Outcome::Good("done".into()));
        assert_eq!(f.screen, Screen::Done);
        assert!(!f.back());
        assert_eq!(f.screen, Screen::Home);
        assert!(!f.untried(Task::Plan, "a"));
    }

    #[test]
    fn back_goes_the_way_that_was_taken() {
        let mut f = Flow::default();
        for s in [Screen::Get, Screen::Consoles, Screen::Games] {
            f.open(s);
        }
        let way: Vec<Screen> = (0..4)
            .map(|_| {
                f.back();
                f.screen
            })
            .collect();
        assert_eq!(way, [Screen::Consoles, Screen::Get, Screen::Home, Screen::Home]);
    }

    #[test]
    fn cancelling() {
        let mut f = Flow::default();
        f.started(Task::Plan, "a".into());
        assert!(f.back(), "B stops the check");
        f.checked(Task::Plan, Some("cancelled".into()));
        assert!(!f.untried(Task::Plan, "a"), "and it stays stopped");
        assert!(f.problems.contains_key(&Task::Plan));
        f.forget(&[Task::Plan]);
        assert!(f.problems.is_empty() && f.untried(Task::Plan, "a"));

        // a check that is cut short by choosing games is done later
        f.started(Task::Find, String::new());
        f.interrupt();
        f.checked(Task::Find, Some("cancelled".into()));
        assert!(f.untried(Task::Find, ""));

        f.ask(Task::Copy);
        f.asked();
        f.started(Task::Copy, String::new());
        assert!(!f.back());
        assert!(f.ask_stop, "B asks before it stops a copy");
        f.back();
        assert!(!f.ask_stop);
        assert_eq!(f.running(), Some(Task::Copy));
        f.finished(Task::Copy, Outcome::Cancelled);
        assert_eq!(f.screen, Screen::Done);

        // leaving the screen a check is for ends it
        f.home();
        f.open(Screen::Updates);
        f.ask(Task::CheckUpdates);
        assert_eq!((f.screen, f.asked()), (Screen::Updates, Some(Task::CheckUpdates)));
        f.started(Task::CheckUpdates, String::new());
        assert!(f.back());
    }

    #[test]
    fn a_check_that_needs_another_job_first() {
        let mut f = Flow::default();
        f.started(Task::Plan, "a".into());
        f.again();
        assert!(f.untried(Task::Plan, "a") && f.running().is_none());
    }

    #[test]
    fn walking_through_a_list() {
        // 0 and 3 are titles
        let head = |r: usize| r == 0 || r == 3;
        let mut c = Cursor::default();
        c.fix(6, 2, &head);
        assert_eq!(c, Cursor { row: 1, tool: None });
        let mut go = |m| {
            let moved = c.go(m, 6, 2, 3, &head);
            (moved, c.row, c.tool)
        };
        assert_eq!(go(Move::Down), (true, 2, None));
        assert_eq!(go(Move::Down), (true, 4, None), "over the title");
        assert_eq!(go(Move::Left), (false, 4, None), "that is for the row");
        assert_eq!(go(Move::PageDown), (true, 5, None));
        assert_eq!(go(Move::Down), (true, 5, None));
        assert_eq!(go(Move::PageUp), (true, 2, None));
        assert_eq!(go(Move::PageUp), (true, 1, None));
        assert_eq!(go(Move::Up), (true, 1, Some(0)), "to the buttons above");
        assert_eq!(go(Move::Right), (true, 1, Some(1)));
        assert_eq!(go(Move::Right), (true, 1, Some(1)));
        assert_eq!(go(Move::Down), (true, 1, None));

        // the list got shorter, then empty
        c.row = 5;
        c.fix(4, 2, &head);
        assert_eq!(c.row, 2);
        c.fix(0, 2, &head);
        assert_eq!(c, Cursor { row: 0, tool: Some(0) });
        c.fix(0, 0, &head);
        assert_eq!(c.tool, None);
        assert!(c.go(Move::Down, 0, 0, 3, &head));
    }

    #[test]
    fn letters() {
        let names = ["1942", "3D World", "Aladdin", "aero", "Bomber", "Castle", "Contra"];
        let t = |r: usize| names[r].to_string();
        let on = |r| next_letter(names.len(), r, true, &t);
        let off = |r| next_letter(names.len(), r, false, &t);
        assert_eq!([on(0), on(2), on(4), on(5)], [2, 4, 5, 6]);
        assert_eq!([off(6), off(5), off(4), off(1), off(0)], [5, 4, 2, 0, 0]);
    }

    #[test]
    fn folders_on_another_volume() {
        let r = crate::scan::Roots { es_root: r"D:\ES-DE".into(), rom_dir: r"d:\EMU\_ROMs".into(), media_dir: r"D:\ES-DE\media".into() };
        let c = on_volume(&r, r"C:\");
        assert_eq!((c.es_root, c.rom_dir), (PathBuf::from(r"C:\ES-DE"), PathBuf::from(r"C:\EMU\_ROMs")));
    }

    #[test]
    fn games_and_saves_in_a_plan() {
        let t = tempfile::tempdir().unwrap();
        let (roms, ra) = (t.path().join("ROMs").join("snes"), t.path().join("Emulators").join("RetroArch"));
        std::fs::create_dir_all(ra.join("saves")).unwrap();
        let old = FileTime::from_unix_time(1_600_000_000, 0);
        let item = |dst: PathBuf, size| PlanItem { src: "D:/x".into(), dst, size, mtime: old };
        // one save here is newer than the drive's, one older, one isn't here
        for (name, secs) in [("a.srm", 1_700_000_000), ("b.srm", 1_500_000_000)] {
            std::fs::write(ra.join("saves").join(name), "x").unwrap();
            filetime::set_file_mtime(ra.join("saves").join(name), FileTime::from_unix_time(secs, 0)).unwrap();
        }
        let mut plan = Plan {
            copy: vec![
                item(roms.join("Zelda (USA).sfc"), 100),
                item(roms.join("FF7 (Disc 1).bin"), 10),
                item(roms.join("FF7 (Disc 2).bin"), 10),
                item(roms.join("systeminfo.txt"), 1),
                item(ra.join("retroarch.exe"), 50),
                item(ra.join("saves").join("a.srm"), 3),
                item(ra.join("saves").join("b.srm"), 4),
                item(ra.join("saves").join("c.srm"), 5),
            ],
            ..Default::default()
        };
        plan.copy_bytes = plan.copy.iter().map(|i| i.size).sum();
        plan.bytes_by_volume = [(volume_root(&roms).unwrap_or_default(), plan.copy_bytes)].into();
        let info = GetInfo::of(&plan, &[("SNES".into(), roms)], &[("RETROARCH".into(), ra.clone())]);
        assert_eq!(info.games, ["SNES: FF7 (Disc 1)", "SNES: Zelda (USA)"]);
        assert_eq!(info.other, 5);
        assert!(info.summary().starts_with("2 games and 5 other files"), "{}", info.summary());
        let replaced: Vec<_> = info.replaced.iter().map(|r| (r.dst.clone(), r.newer_here)).collect();
        assert_eq!(replaced, [(ra.join("saves/a.srm"), true), (ra.join("saves/b.srm"), false)]);

        let kept = without(&plan, &info.replaced);
        assert_eq!((kept.copy.len(), kept.copy_bytes), (6, plan.copy_bytes - 7));
        assert_eq!(kept.bytes_by_volume.values().sum::<u64>(), kept.copy_bytes);
        assert_eq!(GetInfo::of(&Plan::default(), &[], &[]).summary(), "");
    }

    #[test]
    fn zoom_fits_the_screens_of_handhelds() {
        assert!((zoom_for(1280.0, 800.0) - 1.667).abs() < 0.01);
        assert!((zoom_for(1280.0, 720.0) - 1.5).abs() < 0.01, "1920 x 1080 at 150%");
        assert_eq!(zoom_for(400.0, 300.0), 0.8);
    }
}
