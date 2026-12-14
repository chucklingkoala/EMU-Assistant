//! Choosing games by rules instead of by hand: what always comes along (favourites, games
//! played lately, collections), then the best of the rest until the space is used up.
//! The result is an ordinary [`Selection`].

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::fsutil::human_bytes;
use crate::games::Game;
use crate::plan::Selection;
use crate::scan::{Catalog, SysEntry};
use crate::select;

/// What fills the space that is left.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Order {
    /// Nothing: only what always comes along.
    Nothing,
    #[default]
    Rating,
    PlayTime,
    LastPlayed,
    /// As many games as possible.
    Smallest,
}

impl Order {
    pub const ALL: [Order; 5] = [Order::Rating, Order::PlayTime, Order::LastPlayed, Order::Smallest, Order::Nothing];

    pub fn label(self) -> &'static str {
        match self {
            Order::Nothing => "nothing else",
            Order::Rating => "the best rated games",
            Order::PlayTime => "the games you played longest",
            Order::LastPlayed => "the games you played last",
            Order::Smallest => "the smallest games",
        }
    }

    /// Why a game can't be ranked by this order, for "84 games …".
    fn unranked(self) -> &'static str {
        match self {
            Order::Rating => "have no rating",
            Order::PlayTime | Order::LastPlayed => "were never played",
            Order::Nothing | Order::Smallest => "",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct FillRules {
    /// Bytes the whole selection may take, emulators and ES-DE included.
    pub budget: u64,
    pub favorites: bool,
    /// Games played in the last so many days.
    pub played_days: Option<u32>,
    pub collections: BTreeSet<String>,
    pub order: Order,
    pub per_console: Option<u32>,
    pub skip_completed: bool,
    pub skip_hidden: bool,
    /// Leave out games larger than this.
    pub max_bytes: Option<u64>,
    /// Only these consoles; `None`: all of them.
    pub consoles: Option<BTreeSet<String>>,
}

impl FillRules {
    /// What to start from when there are no rules yet.
    pub fn suggested(budget: u64) -> Self {
        FillRules { budget, favorites: true, skip_completed: true, skip_hidden: true, ..Default::default() }
    }

    /// One line, for the window and the log.
    pub fn describe(&self) -> String {
        let mut always = Vec::new();
        if self.favorites {
            always.push("favourites".to_string());
        }
        if let Some(d) = self.played_days {
            always.push(format!("games played in the last {d} days"));
        }
        always.extend(self.collections.iter().map(|c| format!("the collection {c}")));
        let parts: Vec<String> = always.into_iter().chain((self.order != Order::Nothing).then(|| self.order.label().to_string())).collect();
        format!("{}, up to {}", if parts.is_empty() { "nothing".into() } else { parts.join(", ") }, human_bytes(self.budget))
    }
}

/// Which emulators a console brings along.
pub enum Emus<'a> {
    /// The ones it uses, with these ticks by hand (a normal export).
    Auto(&'a BTreeMap<String, bool>),
    /// These and no others (adding to another PC's drive).
    Fixed(&'a BTreeSet<String>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct FillResult {
    pub games: BTreeMap<String, BTreeSet<String>>,
    /// Space for the games with everything that comes along, rounded up.
    pub bytes: u64,
    pub picked: usize,
    /// Games among them that always come along.
    pub always: usize,
    /// Games the order can't rank, and why.
    pub unranked: usize,
    pub unranked_why: &'static str,
    /// Ranked games that were left out because there was no room.
    pub no_room: usize,
    /// What always comes along doesn't fit: so much is missing. Nothing is picked then.
    pub short: Option<u64>,
}

impl FillResult {
    pub fn summary(&self) -> String {
        if let Some(b) = self.short {
            return format!("What you always take needs {} more than the space you gave", human_bytes(b));
        }
        let mut s = format!("{} games of {} consoles, {}", self.picked, self.games.len(), human_bytes(self.bytes));
        if self.always > 0 && self.always < self.picked {
            s += &format!(" ({} always taken)", self.always);
        }
        if self.unranked > 0 {
            s += &format!(". {} games {} and weren't considered", self.unranked, self.unranked_why);
        }
        s
    }

    /// Makes this the selection's consoles and games.
    pub fn apply(&self, cat: &Catalog, sel: &mut Selection) {
        sel.systems.clear();
        sel.games.clear();
        for (name, picked) in &self.games {
            let total = cat.systems.iter().find(|s| &s.name == name).and_then(|s| s.games.as_ref()).map_or(0, |l| l.games.len());
            select::set_games(sel, name, picked.clone(), total);
        }
    }
}

/// Adds games one by one, with what each brings along for the first time.
struct Cart<'a> {
    cat: &'a Catalog,
    opts: &'a Selection,
    emus: &'a Emus<'a>,
    have_emus: BTreeSet<String>,
    out: FillResult,
}

impl Cart<'_> {
    /// Bytes `g` adds, and the emulators that come with it.
    fn cost(&self, s: &SysEntry, g: &Game) -> (u64, Vec<String>) {
        let list = s.games.as_ref();
        let mut bytes = g.bytes;
        if self.opts.media {
            bytes += s.media_bytes.div_ceil(list.map_or(1, |l| l.games.len().max(1)) as u64);
        }
        let mut emus = Vec::new();
        if !self.out.games.contains_key(&s.name) {
            bytes += list.map_or(0, |l| l.shared_bytes);
            if self.opts.gamelists {
                bytes += s.gamelist_bytes;
            }
            if let Emus::Auto(overrides) = self.emus {
                for (id, in_use) in s.emus_in_use.iter().map(|e| (e, true)).chain(s.emus_alt.iter().map(|e| (e, false))) {
                    let Some(e) = self.cat.emulators.get(id).filter(|e| e.copyable) else { continue };
                    if overrides.get(id).copied().unwrap_or(in_use && e.auto) && !self.have_emus.contains(id) {
                        bytes += select::emu_bytes(e, self.opts);
                        emus.push(id.clone());
                    }
                }
            }
        }
        (bytes, emus)
    }

    /// Puts `g` in when it fits (or always, without a limit). False: no room.
    fn add(&mut self, s: &SysEntry, g: &Game, limit: Option<u64>) -> bool {
        let (bytes, emus) = self.cost(s, g);
        if limit.is_some_and(|l| self.out.bytes + bytes > l) {
            return false;
        }
        self.out.bytes += bytes;
        self.out.picked += 1;
        self.have_emus.extend(emus);
        self.out.games.entry(s.name.clone()).or_default().insert(g.key.clone());
        true
    }
}

/// Picks games of `cat` by `rules`. `opts`: the media, gamelist and ES-DE choices the
/// space depends on (its consoles and games don't matter). `now`: unix time.
pub fn fill(cat: &Catalog, opts: &Selection, emus: &Emus, rules: &FillRules, now: i64) -> FillResult {
    // the ES-DE parts and emulators ticked by hand take space before the first game
    let mut base = Selection { systems: BTreeSet::new(), games: BTreeMap::new(), ..opts.clone() };
    base.emulators = match emus {
        Emus::Auto(overrides) => select::effective_emus(cat, &base, overrides),
        Emus::Fixed(ids) => (*ids).clone(),
    };
    let bytes = select::selected_bytes(cat, &base);
    let mut cart = Cart { cat, opts, emus, have_emus: base.emulators, out: FillResult { bytes, unranked_why: rules.order.unranked(), ..Default::default() } };

    let since = rules.played_days.map(|d| now - i64::from(d) * 86400);
    let mut rest: Vec<(&SysEntry, &Game)> = Vec::new();
    // ES-DE doesn't show a console with noload.txt; an add-on without its game isn't one
    for s in cat.systems.iter().filter(|s| !s.noload && rules.consoles.as_ref().is_none_or(|c| c.contains(&s.name))) {
        for g in s.games.iter().flat_map(|l| &l.games).filter(|g| !g.key.contains('\\')) {
            let m = &g.meta;
            let chosen = (rules.favorites && m.favorite) || !m.collections.is_disjoint(&rules.collections);
            let left_out = (rules.skip_completed && m.completed) || (rules.skip_hidden && m.hidden) || rules.max_bytes.is_some_and(|b| g.bytes > b);
            let recent = since.is_some_and(|t| m.last_played.is_some_and(|l| l >= t));
            // marking a game yourself counts for more than the rules that leave games out
            if chosen || (recent && !left_out) {
                cart.add(s, g, None);
            } else if !left_out {
                rest.push((s, g));
            }
        }
    }
    cart.out.always = cart.out.picked;
    if cart.out.bytes > rules.budget {
        let short = cart.out.bytes - rules.budget;
        return FillResult { short: Some(short), ..Default::default() };
    }
    if rules.order == Order::Nothing {
        return cart.out;
    }

    // highest first; the same order on every run
    let rank = |g: &Game| -> Option<i64> {
        match rules.order {
            Order::Rating => g.meta.rating.map(|r| (r * 1000.0).round() as i64),
            Order::PlayTime => Some(g.meta.play_time as i64).filter(|t| *t > 0),
            Order::LastPlayed => g.meta.last_played,
            Order::Smallest | Order::Nothing => Some(-(g.bytes as i64)),
        }
    };
    let total = rest.len();
    let mut ranked: Vec<(i64, &SysEntry, &Game)> = rest.into_iter().filter_map(|(s, g)| Some((rank(g)?, s, g))).collect();
    cart.out.unranked = total - ranked.len();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.title().to_lowercase().cmp(&b.2.title().to_lowercase())).then_with(|| (&a.1.name, &a.2.key).cmp(&(&b.1.name, &b.2.key))));
    for (_, s, g) in ranked {
        let have = cart.out.games.get(&s.name).map_or(0, BTreeSet::len);
        if rules.per_console.is_some_and(|m| have >= m as usize) {
            continue;
        }
        if !cart.add(s, g, Some(rules.budget)) {
            cart.out.no_room += 1;
        }
    }
    cart.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::esde::gamelist::Meta;
    use crate::games::GameList;
    use crate::scan::{EmuEntry, GlobalEntry};

    const NOW: i64 = 1_800_000_000;

    fn game(name: &str, bytes: u64, meta: Meta) -> Game {
        Game { key: format!("{name}.zip"), paths: vec![format!("{name}.zip").into()], bytes, files: 1, meta: Meta { name: Some(name.into()), ..meta }, ..Default::default() }
    }

    fn rated(r: f32) -> Meta {
        Meta { rating: Some(r), ..Default::default() }
    }

    fn sys(name: &str, emu: &str, games: Vec<Game>) -> SysEntry {
        let bytes = games.iter().map(|g| g.bytes).sum::<u64>() + 5;
        SysEntry {
            name: name.into(),
            fullname: name.into(),
            rom_dir: format!(r"D:\ROMs\{name}").into(),
            rom_files: games.len() as u64,
            rom_bytes: bytes,
            gamelist_dir: None,
            gamelist_bytes: 3,
            media_dir: None,
            media_bytes: games.len() as u64 * 10 - 1,
            emus_in_use: vec![emu.into()],
            emus_alt: vec!["ALT".into()],
            noload: false,
            games: Some(GameList { files: games.len() as u64, bytes, shared_bytes: 5, shared_files: 1, games, ..Default::default() }),
        }
    }

    fn cat() -> Catalog {
        let emu = |id: &str, bytes| EmuEntry { id: id.into(), exe: None, dir: None, bytes, copyable: true, auto: true, note: None, optional_dirs: vec![] };
        let fav = Meta { favorite: true, completed: true, ..rated(0.1) };
        let recent = Meta { last_played: Some(NOW - 10 * 86400), play_time: 500, ..rated(0.3) };
        let old = Meta { last_played: Some(NOW - 900 * 86400), play_time: 9000, ..rated(0.4) };
        let picks = Meta { collections: ["Picks".to_string()].into(), hidden: true, ..Default::default() };
        Catalog {
            systems: vec![
                sys("a", "RA", vec![game("Fav", 100, fav), game("Best", 400, rated(0.9)), game("Good", 100, rated(0.8)), game("Unrated", 10, Meta::default())]),
                sys("b", "RA", vec![game("Recent", 50, recent), game("Old", 50, old), game("Pick", 20, picks), game("Good", 60, rated(0.8))]),
                sys("c", "BIG", vec![game("Alone", 10, rated(1.0))]),
            ],
            emulators: [("RA".into(), emu("RA", 200)), ("BIG".into(), emu("BIG", 5000)), ("ALT".into(), emu("ALT", 7000))].into(),
            globals: vec![GlobalEntry { id: "themes".into(), label: String::new(), src: "x".into(), excludes: vec![], recursive: true, bytes: 30 }],
            ..Default::default()
        }
    }

    fn opts() -> Selection {
        Selection { media: true, gamelists: true, globals: ["themes".to_string()].into(), ..Default::default() }
    }

    fn run(rules: &FillRules) -> FillResult {
        let (cat, opts, none) = (cat(), opts(), BTreeMap::new());
        let r = fill(&cat, &opts, &Emus::Auto(&none), rules, NOW);
        assert_eq!(r, fill(&cat, &opts, &Emus::Auto(&none), rules, NOW), "the same every time");
        // the real size of the selection never passes the budget
        let mut sel = opts.clone();
        r.apply(&cat, &mut sel);
        sel.emulators = select::effective_emus(&cat, &sel, &none);
        if r.short.is_none() {
            let real = select::selected_bytes(&cat, &sel);
            assert!(real <= r.bytes && r.bytes - real <= 8 && r.bytes <= rules.budget, "{real} {r:?}");
        }
        r
    }

    fn names(r: &FillResult, s: &str) -> Vec<String> {
        r.games.get(s).map(|g| g.iter().map(|k| k.trim_end_matches(".zip").to_string()).collect()).unwrap_or_default()
    }

    #[test]
    fn always_takes_marked_games_and_fills_with_the_best() {
        let rules = FillRules {
            budget: 800,
            played_days: Some(60),
            collections: ["Picks".to_string()].into(),
            ..FillRules::suggested(1000)
        };
        let r = run(&rules);
        // the favourite although completed, the collection's game although hidden
        assert!(names(&r, "a").contains(&"Fav".to_string()) && names(&r, "b").contains(&"Pick".to_string()));
        assert!(names(&r, "b").contains(&"Recent".to_string()));
        assert_eq!(r.always, 3);
        // the best rated game brings a huge emulator, and Best is too big for what is left
        assert!(!r.games.contains_key("c") && !names(&r, "a").contains(&"Best".to_string()));
        assert!(names(&r, "a").contains(&"Good".to_string()) && names(&r, "b").contains(&"Good".to_string()) && names(&r, "b").contains(&"Old".to_string()));
        assert_eq!((r.no_room, r.unranked), (2, 1));
        assert!(r.summary().contains("1 games have no rating"), "{}", r.summary());
    }

    #[test]
    fn says_so_when_favourites_do_not_fit() {
        let r = run(&FillRules::suggested(300));
        // 30 themes + 100 game + 10 media + 5 shared + 3 gamelist + 200 emulator
        assert_eq!((r.short, r.picked, r.games.len()), (Some(48), 0, 0));
    }

    #[test]
    fn limits_and_orders() {
        let all = FillRules { budget: 100_000, ..Default::default() };
        let r = run(&all);
        assert_eq!((r.picked, r.unranked, r.no_room), (7, 2, 0));
        let r = run(&FillRules { per_console: Some(1), ..all.clone() });
        assert_eq!((names(&r, "a"), names(&r, "b"), names(&r, "c")), (vec!["Best".into()], vec!["Good".into()], vec!["Alone".into()]));
        let r = run(&FillRules { order: Order::PlayTime, ..all.clone() });
        assert_eq!((r.picked, r.unranked), (2, 7));
        let r = run(&FillRules { order: Order::Smallest, max_bytes: Some(60), consoles: Some(["b".to_string()].into()), ..all.clone() });
        assert_eq!((r.picked, r.games.len()), (4, 1));
        let r = run(&FillRules { order: Order::Nothing, ..all });
        assert_eq!((r.picked, r.bytes), (0, 30));
    }

    #[test]
    fn emulators_on_another_pcs_drive_are_not_counted_per_console() {
        let fixed = BTreeSet::new();
        let opts = Selection { media: true, ..Default::default() };
        let r = fill(&cat(), &opts, &Emus::Fixed(&fixed), &FillRules { budget: 1000, ..Default::default() }, NOW);
        assert!(r.games.contains_key("c"), "the drive's own emulator costs nothing");
    }

    #[test]
    fn old_rules_still_load() {
        let r: FillRules = serde_json::from_str(r#"{"budget":5,"favorites":true}"#).unwrap();
        assert!(r.favorites && r.order == Order::Rating && r.consoles.is_none());
        assert_eq!(FillRules { collections: ["RPGs".into()].into(), ..FillRules::suggested(1 << 30) }.describe(), "favourites, the collection RPGs, the best rated games, up to 1.0 GB");
    }
}
