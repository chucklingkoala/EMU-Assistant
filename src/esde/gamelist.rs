//! `ES-DE\gamelists\<system>\gamelist.xml`: the alternative emulator choices, and what
//! ES-DE knows about each game (title, rating, favourite, play time, …).

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use quick_xml::events::Event;
use quick_xml::Reader;

use super::{read_text, tag_name, text};
use crate::games::{Game, GameList};

/// What a gamelist says about one game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    pub name: Option<String>,
    /// 0 to 1; `None` for a game without a rating.
    pub rating: Option<f32>,
    pub year: Option<u16>,
    pub genre: String,
    /// The most players it supports.
    pub players: u16,
    pub favorite: bool,
    pub completed: bool,
    pub hidden: bool,
    pub play_count: u32,
    /// Seconds.
    pub play_time: u64,
    /// Unix time, taken as if ES-DE's local time were UTC: right to within a day.
    pub last_played: Option<i64>,
    /// Custom collections the game is in.
    pub collections: BTreeSet<String>,
}

impl Meta {
    pub fn played(&self) -> bool {
        self.play_count > 0 || self.play_time > 0 || self.last_played.is_some()
    }

    /// Takes over what another file of the same game (a disc, a track) says about playing it.
    fn absorb(&mut self, o: &Meta) {
        self.favorite |= o.favorite;
        self.completed |= o.completed;
        self.play_count = self.play_count.saturating_add(o.play_count);
        self.play_time = self.play_time.saturating_add(o.play_time);
        self.last_played = self.last_played.max(o.last_played);
    }
}

#[derive(Debug, Default)]
pub struct Gamelist {
    /// System-wide `<alternativeEmulator><label>` override.
    pub system: Option<String>,
    /// Per-game `<altemulator>` labels.
    pub per_game: BTreeSet<String>,
    /// [`rel_key`] of the path -> (is a `<folder>` entry, what it says).
    pub games: HashMap<String, (bool, Meta)>,
}

/// The form a path below the ROM folder is compared in: `./Sub/A.zip` -> `sub\a.zip`.
pub fn rel_key(path: &str) -> String {
    let p = path.trim().replace('/', "\\").to_lowercase();
    p.trim_start_matches(".\\").trim_matches('\\').to_string()
}

/// ES-DE's `20260919T105656`. `None` when it isn't a date, or the epoch ("never").
fn date(s: &str) -> Option<(u16, i64)> {
    let digits: Vec<i64> = s.bytes().filter(|b| *b != b'T').map(|b| b.is_ascii_digit().then(|| i64::from(b - b'0'))).collect::<Option<_>>()?;
    if digits.len() != 14 {
        return None;
    }
    let n = |r: std::ops::Range<usize>| digits[r].iter().fold(0, |a, d| a * 10 + d);
    let (y, mo, d) = (n(0..4), n(4..6), n(6..8));
    if y <= 1970 && n(4..8) <= 102 || !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    Some((y as u16, crate::update::version::unix_from_parts(y, mo, d, n(8..10), n(10..12), n(12..14))))
}

fn set(m: &mut Meta, tag: &str, v: &str) {
    let yes = v == "true";
    match tag {
        "name" => m.name = Some(v.to_string()).filter(|n| !n.is_empty()),
        "rating" => m.rating = v.parse::<f32>().ok().filter(|r| *r > 0.0).map(|r| r.min(1.0)),
        "releasedate" => m.year = date(v).map(|(y, _)| y),
        "genre" => m.genre = v.to_string(),
        "players" => m.players = v.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).max().unwrap_or(0),
        "favorite" => m.favorite = yes,
        "completed" => m.completed = yes,
        "hidden" => m.hidden = yes,
        "playcount" => m.play_count = v.parse().unwrap_or(0),
        "playtime" => m.play_time = v.parse().unwrap_or(0),
        "lastplayed" => m.last_played = date(v).map(|(_, t)| t),
        _ => {}
    }
}

pub fn parse(xml: &str) -> Gamelist {
    let mut r = Reader::from_str(xml);
    r.config_mut().trim_text(true);
    let mut out = Gamelist::default();
    let mut in_alt = false;
    let mut tag = String::new();
    // the entry being read: its path and fields
    let mut cur: Option<(String, Meta)> = None;
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) => {
                tag = tag_name(&e);
                match tag.as_str() {
                    "alternativeEmulator" => in_alt = true,
                    "game" | "folder" => cur = Some(Default::default()),
                    _ => {}
                }
            }
            Ok(Event::Text(t)) => match (tag.as_str(), cur.as_mut()) {
                ("label", _) if in_alt => out.system = Some(text(&t)),
                ("altemulator", _) => {
                    out.per_game.insert(text(&t));
                }
                ("path", Some((path, _))) => *path = rel_key(&text(&t)),
                // descriptions are long and not used
                ("desc", _) | (_, None) => {}
                (tag, Some((_, m))) => set(m, tag, &text(&t)),
            },
            Ok(Event::End(e)) => {
                match e.name().as_ref() {
                    b"alternativeEmulator" => in_alt = false,
                    end @ (b"game" | b"folder") => {
                        let folder = end == b"folder";
                        if let Some((path, m)) = cur.take().filter(|(p, _)| !p.is_empty()) {
                            // a game wins from a folder entry with the same path
                            if !folder || !out.games.contains_key(&path) {
                                out.games.insert(path, (folder, m));
                            }
                        }
                    }
                    _ => {}
                }
                tag.clear();
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

pub fn read(path: &Path) -> Gamelist {
    read_text(path).map(|s| parse(&s)).unwrap_or_default()
}

impl Gamelist {
    /// Gives every game of `list` what this gamelist says about it.
    pub fn describe(&self, list: &mut GameList) {
        let mut below: HashMap<&str, Vec<&String>> = HashMap::new();
        for k in self.games.keys() {
            below.entry(k.split('\\').next().unwrap_or_default()).or_default().push(k);
        }
        for g in &mut list.games {
            let collections = std::mem::take(&mut g.meta.collections);
            g.meta = Meta { collections, ..self.meta_of(g, &below) };
        }
    }

    fn meta_of(&self, g: &Game, below: &HashMap<&str, Vec<&String>>) -> Meta {
        // the entries of the game's own files, and of files inside its folder
        let main = rel_key(&g.key);
        let mut found: BTreeSet<&String> = BTreeSet::new();
        for p in &g.paths {
            let k = rel_key(&p.to_string_lossy());
            let inside = format!("{k}\\");
            let first = k.split('\\').next().unwrap_or_default();
            found.extend(below.get(first).into_iter().flatten().filter(|e| ***e == k || e.starts_with(&inside)));
        }
        let games: Vec<&String> = found.iter().copied().filter(|k| !self.games[*k].0).collect();
        // the entry that names the game: its own, the only one inside it, or the folder's
        let lead = games.iter().copied().find(|k| **k == main).or(match games.as_slice() {
            [one] => Some(*one),
            _ => found.iter().copied().find(|k| **k == main),
        });
        let mut m = match lead {
            Some(k) => self.games[k].1.clone(),
            // several games in one folder: no common title, the best of them decides
            None => Meta { rating: games.iter().filter_map(|k| self.games[*k].1.rating).reduce(f32::max), ..Default::default() },
        };
        for k in games.iter().filter(|k| Some(**k) != lead) {
            m.absorb(&self.games[*k].1);
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_choices() {
        let c = parse(
            r#"<?xml version="1.0"?>
<alternativeEmulator>
	<label>bsnes</label>
</alternativeEmulator>
<gameList>
	<game>
		<path>./a.zip</path>
		<name>A</name>
		<altemulator>Snes9x - Current</altemulator>
	</game>
	<game>
		<path>./b.zip</path>
		<name>label</name>
	</game>
</gameList>"#,
        );
        assert_eq!(c.system.as_deref(), Some("bsnes"));
        assert!(c.per_game.contains("Snes9x - Current"));
        assert_eq!(c.per_game.len(), 1);
    }

    #[test]
    fn reads_what_es_de_knows_about_a_game() {
        let c = parse(
            r#"<gameList>
	<game>
		<path>./Sub/Tom &amp; Jerry.zip</path>
		<name>Tom &amp; Jerry</name>
		<desc>Text with <![CDATA[odd]]> bits.</desc>
		<rating>0.85</rating>
		<releasedate>19930318T000000</releasedate>
		<genre>Platform</genre>
		<players>1-4</players>
		<favorite>true</favorite>
		<playcount>3</playcount>
		<playtime>589</playtime>
		<lastplayed>20260919T105656</lastplayed>
	</game>
	<game><path>./never.zip</path><rating>0</rating><lastplayed>19700101T010000</lastplayed><releasedate>19700101T010000</releasedate></game>
	<folder><path>./_Updates</path><name>_Updates</name><hidden>true</hidden></folder>
</gameList>"#,
        );
        let (folder, m) = &c.games[r"sub\tom & jerry.zip"];
        assert!(!folder && m.favorite && m.played() && !m.completed && !m.hidden);
        assert_eq!((m.name.as_deref(), m.rating, m.year, m.players), (Some("Tom & Jerry"), Some(0.85), Some(1993), 4));
        assert_eq!((m.genre.as_str(), m.play_count, m.play_time), ("Platform", 3, 589));
        assert_eq!(m.last_played.map(crate::update::version::date_text).as_deref(), Some("2026-09-19"));
        let (_, never) = &c.games["never.zip"];
        assert!(!never.played() && never.rating.is_none() && never.year.is_none());
        assert!(c.games["_updates"].0);
    }

    #[test]
    fn describes_discs_folders_and_updates() {
        let tmp = tempfile::tempdir().unwrap();
        for f in [
            "FF (Disc 1).chd", "FF (Disc 2).chd", "FF.m3u", "Odyssey [0100000000010000][v0].nsp",
            r"_Updates\Odyssey [0100000000010800][v1].nsp", r"Folder Game\disc.iso", r"Mix\one.zip", r"Mix\two.zip", "plain.zip",
        ] {
            let p = tmp.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, if f.ends_with("m3u") { "FF (Disc 1).chd\nFF (Disc 2).chd\n" } else { "x" }).unwrap();
        }
        let mut list = crate::games::list(tmp.path());
        parse(
            r#"<gameList>
<game><path>./FF.m3u</path><name>Final Fantasy</name><rating>0.9</rating><playcount>1</playcount></game>
<game><path>./FF (Disc 1).chd</path><name>Disc 1</name><hidden>true</hidden><favorite>true</favorite><playcount>2</playcount></game>
<game><path>./Odyssey [0100000000010000][v0].nsp</path><name>Super Mario Odyssey</name></game>
<game><path>./Folder Game/disc.iso</path><name>A Folder Game</name><rating>0.5</rating></game>
<folder><path>./Folder Game</path><name>Folder Game</name></folder>
<game><path>./Mix/one.zip</path><name>One</name><rating>0.2</rating></game>
<game><path>./Mix/two.zip</path><name>Two</name><rating>0.6</rating><favorite>true</favorite></game>
</gameList>"#,
        )
        .describe(&mut list);
        let m = |start: &str| &list.games.iter().find(|g| g.key.starts_with(start)).unwrap_or_else(|| panic!("{start}")).meta;
        // the playlist names the game; a disc's favourite and plays count, its "hidden" doesn't
        assert_eq!((m("FF").name.as_deref(), m("FF").favorite, m("FF").hidden, m("FF").play_count), (Some("Final Fantasy"), true, false, 3));
        assert_eq!(m("Odyssey").name.as_deref(), Some("Super Mario Odyssey"));
        assert_eq!((m("Folder").name.as_deref(), m("Folder").rating), (Some("A Folder Game"), Some(0.5)));
        // two different games in a folder: no title, but the best rating and the favourite
        assert_eq!((m("Mix").name.clone(), m("Mix").rating, m("Mix").favorite), (None, Some(0.6), true));
        assert_eq!(m("plain"), &Meta::default());
    }
}
