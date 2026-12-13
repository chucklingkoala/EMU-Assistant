//! Installed versions: the marker EMU Assistant writes after an update, the exe's own
//! version resource, and comparing them with a release.

use std::cmp::Ordering;
use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

/// Written into each install folder after an update; travels with Export / Deploy.
pub const MARKER: &str = "EMUAssistant.version.json";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Marker {
    pub source: String,
    pub version: String,
    pub asset: String,
    pub published: String,
    pub installed_unix: i64,
    /// Size of the program's exe after installing; another size means something else has
    /// updated the program since. 0: not recorded.
    pub exe_size: u64,
}

pub fn read_marker(dir: &Path) -> Option<Marker> {
    serde_json::from_str(&std::fs::read_to_string(dir.join(MARKER)).ok()?).ok()
}

pub fn write_marker(dir: &Path, m: &Marker) -> Result<()> {
    std::fs::write(dir.join(MARKER), serde_json::to_string_pretty(m)?)?;
    Ok(())
}

/// The first dotted version number in a tag or file name: `v2.9.127` -> `2.9.127`,
/// `rpcs3-v0.0.18-12817-ab_win64.7z` -> `0.0.18`. Needs at least one dot.
pub fn version_in(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() && (i == 0 || !b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'v' || b[i - 1] == b'V') {
            let start = i;
            let mut end = i;
            let mut dots = 0;
            while end < b.len() && (b[end].is_ascii_digit() || (b[end] == b'.' && end + 1 < b.len() && b[end + 1].is_ascii_digit())) {
                if b[end] == b'.' {
                    dots += 1;
                }
                end += 1;
            }
            if dots > 0 {
                return Some(s[start..end].to_string());
            }
            i = end.max(i + 1);
        } else {
            i += 1;
        }
    }
    None
}

fn numbers(v: &str) -> Option<Vec<u64>> {
    let mut n: Vec<u64> = version_in(v)?.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    while n.len() > 1 && n.last() == Some(&0) {
        n.pop();
    }
    Some(n)
}

/// Numeric comparison of two version strings (`3.5.0.0` == `v3.5`). `None` if either has no number.
pub fn cmp_numeric(a: &str, b: &str) -> Option<Ordering> {
    Some(numbers(a)?.cmp(&numbers(b)?))
}

/// `major.minor.build.revision` from the exe's version resource.
#[cfg(windows)]
pub fn pe_version(exe: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO,
    };
    let wide: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let size = GetFileVersionInfoSizeW(wide.as_ptr(), std::ptr::null_mut());
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(wide.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let mut info: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let root: Vec<u16> = "\\".encode_utf16().chain([0]).collect();
        if VerQueryValueW(data.as_ptr().cast(), root.as_ptr(), &mut info, &mut len) == 0 || info.is_null() {
            return None;
        }
        let f = &*(info as *const VS_FIXEDFILEINFO);
        let v = [f.dwFileVersionMS >> 16, f.dwFileVersionMS & 0xffff, f.dwFileVersionLS >> 16, f.dwFileVersionLS & 0xffff];
        (v != [0, 0, 0, 0]).then(|| v.iter().map(u32::to_string).collect::<Vec<_>>().join("."))
    }
}

#[cfg(not(windows))]
pub fn pe_version(_: &Path) -> Option<String> {
    None
}

/// What a program says about its own build, for ones that leave the exe's version
/// properties empty but show a version in their window title or log.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Build {
    /// `v1.0.1`, `daily-20261206`, `0.0.43-20237`, or a commit.
    pub version: String,
    /// Running build number, where the project counts builds.
    pub number: Option<u64>,
    pub built_unix: Option<i64>,
    /// The branch it was built from, when it says so.
    pub branch: Option<String>,
}

/// The text between zero bytes that ends just before `at`.
fn text_before(b: &[u8], at: usize) -> &[u8] {
    let end = b[..at].iter().rposition(|&c| c != 0).map_or(0, |i| i + 1);
    let start = b[..end].iter().rposition(|&c| c == 0).map_or(0, |i| i + 1);
    &b[start..end]
}

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

/// `20261206` from `daily-20261206`.
fn daily_number(s: &str) -> Option<u64> {
    let d = s.strip_prefix("daily-").or_else(|| s.strip_prefix("nightly-"))?;
    (d.len() == 8).then(|| d.parse().ok()).flatten()
}

/// yuzu's descendants keep the build time (`2026-12-06T15:54:18Z`) next to the release tag.
fn build_yuzu(b: &[u8]) -> Option<Build> {
    for end in memchr::memmem::find_iter(b, b"Z\0") {
        let Some(date) = end.checked_sub(19).map(|s| &b[s..end]) else { continue };
        let shape = date.iter().enumerate().all(|(i, c)| match i {
            4 | 7 => *c == b'-',
            10 => *c == b'T',
            13 | 16 => *c == b':',
            _ => c.is_ascii_digit(),
        });
        if !shape {
            continue;
        }
        let is_tag = |t: &&str| {
            let digits = t.strip_prefix('v').unwrap_or(t);
            daily_number(t).is_some() || version_in(t).is_some_and(|v| digits.starts_with(&v))
        };
        // the closest one: versions of libraries lie further away
        let texts = |b: &'_ [u8]| b.split(|&c| c == 0).filter_map(|t| std::str::from_utf8(t).ok()).map(String::from).collect::<Vec<_>>();
        let before = texts(&b[(end - 19).saturating_sub(160)..end - 19]);
        let after = texts(&b[end..(end + 160).min(b.len())]);
        let tag = before.iter().rev().map(String::as_str).find(is_tag).or_else(|| after.iter().map(String::as_str).find(is_tag));
        if let Some(tag) = tag {
            let built = std::str::from_utf8(date).ok().and_then(parse_ts);
            return Some(Build { version: tag.to_string(), built_unix: built, ..Default::default() });
        }
    }
    None
}

/// RPCS3 holds `20237-55a3aff3` after its repository and branch; the version in front of it
/// (`0.0.43`) is only in the log of its last start.
fn build_rpcs3(b: &[u8], dir: &Path) -> Option<Build> {
    // links to the project hold the same text, so every place is looked at
    let (branch, number) = memchr::memmem::find_iter(b, b"RPCS3/rpcs3/").find_map(|at| {
        let mut texts = b[at..(at + 200).min(b.len())].split(|&c| c == 0).filter(|t| !t.is_empty()).filter_map(|t| std::str::from_utf8(t).ok());
        let branch = texts.next()?.rsplit('/').next()?.to_string();
        let build = |t: &str| t.split_once('-').filter(|(n, h)| n.len() >= 4 && n.bytes().all(|c| c.is_ascii_digit()) && h.len() == 8 && is_hex(h)).map(|(n, _)| n.to_string());
        Some((branch, texts.find_map(build)?))
    })?;
    let from_log = [r"log\RPCS3.log", "RPCS3.log"].iter().find_map(|f| {
        use std::io::Read;
        let mut head = Vec::new();
        std::fs::File::open(dir.join(f)).ok()?.take(300).read_to_end(&mut head).ok()?;
        let head = String::from_utf8_lossy(&head).into_owned();
        let v = head.split_whitespace().find(|w| w.contains(&format!("-{number}-")))?;
        Some(format!("{}-{number}", version_in(v)?))
    });
    Some(Build { version: from_log.unwrap_or_else(|| format!("build {number}")), number: number.parse().ok(), built_unix: None, branch: Some(branch) })
}

/// Xenia: `(canary_experimental@95a5c3ee2 on Feb 18 2026)`.
fn build_xenia(b: &[u8]) -> Option<Build> {
    memchr::memchr_iter(b'@', b).find_map(|at| {
        let rest = std::str::from_utf8(b[at + 1..(at + 40).min(b.len())].split(|&c| c == 0 || c == b')').next()?).ok()?;
        let (hash, date) = rest.split_once(" on ")?;
        if hash.len() < 7 || !is_hex(hash) {
            return None;
        }
        let start = b[..at].iter().rposition(|c| !(c.is_ascii_alphanumeric() || b"_-./".contains(c))).map_or(0, |i| i + 1);
        let branch = std::str::from_utf8(&b[start..at]).ok().filter(|s| !s.is_empty())?;
        Some(Build { version: hash.into(), number: None, built_unix: Some(parse_ts(&format!("on {date}"))?), branch: Some(branch.into()) })
    })
}

/// RetroArch: its version right before the `Version: %s` text.
fn build_retroarch(b: &[u8]) -> Option<Build> {
    memchr::memmem::find_iter(b, b"Version: %s").find_map(|at| {
        let v = std::str::from_utf8(text_before(b, at)).ok()?;
        (version_in(v).as_deref() == Some(v)).then(|| Build { version: v.into(), ..Default::default() })
    })
}

/// Reads [`Build`] from the exe of a program known to hold it. The exe is read once and
/// the answer kept until the file changes.
pub fn embedded_build(id: &str, exe: &Path) -> Option<Build> {
    type Key = (std::path::PathBuf, u64, Option<std::time::SystemTime>);
    static SEEN: std::sync::Mutex<std::collections::BTreeMap<Key, Option<Build>>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
    let base = id.split('-').next().unwrap_or(id);
    let known = ["EDEN", "EGLANTINE", "CITRON", "SUDACHI", "TORZU", "YUZU", "RPCS3", "XENIA", "RETROARCH"];
    if !known.contains(&base) {
        return None;
    }
    let meta = std::fs::metadata(exe).ok()?;
    let key = (exe.to_path_buf(), meta.len(), meta.modified().ok());
    if let Some(b) = SEEN.lock().unwrap().get(&key) {
        return b.clone();
    }
    let bytes = std::fs::read(exe).ok()?;
    let build = match base {
        "RPCS3" => build_rpcs3(&bytes, exe.parent()?),
        "XENIA" => build_xenia(&bytes),
        "RETROARCH" => build_retroarch(&bytes),
        _ => build_yuzu(&bytes),
    };
    SEEN.lock().unwrap().insert(key, build.clone());
    build
}

impl Build {
    /// How this build compares with a release: its version, build number (if any) and date.
    /// `None` when that can't be told.
    pub fn cmp_release(&self, version: &str, number: Option<u64>, published: Option<i64>) -> Option<Ordering> {
        if let (Some(a), Some(b)) = (self.number, number) {
            return Some(a.cmp(&b));
        }
        if let (Some(a), Some(b)) = (daily_number(&self.version), daily_number(version)) {
            return Some(a.cmp(&b));
        }
        let hashes = self.version.len().min(version.len()) >= 7 && is_hex(&self.version) && is_hex(version);
        if self.version == version || (hashes && (self.version.starts_with(version) || version.starts_with(&self.version))) {
            return Some(Ordering::Equal);
        }
        if let Some(o) = cmp_numeric(&self.version, version) {
            return Some(o);
        }
        // a daily against a stable release, or two commits: the newer one was made later.
        // Publishing takes a few hours after the build.
        let (built, published) = (self.built_unix?, published?);
        Some(if published > built + 6 * 3600 { Ordering::Less } else { Ordering::Greater })
    }
}

/// Shortens `3.5.0.0` to `3.5.0` for display.
pub fn short_version(v: &str) -> String {
    let mut parts: Vec<&str> = v.split('.').collect();
    while parts.len() > 3 && parts.last() == Some(&"0") {
        parts.pop();
    }
    parts.join(".")
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn unix_from_parts(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 {
    days_from_civil(y, mo, d) * 86400 + h * 3600 + mi * 60 + s
}

/// Parses `2026-10-12T06:30:00Z`, `2026-10-12 06:30` (UTC) and HTTP dates
/// (`Mon, 12 Oct 2026 06:30:00 GMT`) to unix seconds.
pub fn parse_ts(s: &str) -> Option<i64> {
    let s = s.trim();
    let nums = |t: &str| -> Vec<i64> { t.split(|c: char| !c.is_ascii_digit()).filter(|p| !p.is_empty()).filter_map(|p| p.parse().ok()).collect() };
    if s.len() >= 10 && s.as_bytes()[4] == b'-' {
        let n = nums(&s[..s.len().min(19)]);
        if n.len() >= 3 {
            let g = |i: usize| n.get(i).copied().unwrap_or(0);
            return Some(unix_from_parts(g(0), g(1), g(2), g(3), g(4), g(5)));
        }
        return None;
    }
    // HTTP date
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let lower = s.to_lowercase();
    let month = MONTHS.iter().position(|m| lower.contains(&format!(" {m} ")))? as i64 + 1;
    let n = nums(s);
    let (d, y) = (*n.first()?, *n.get(1)?);
    Some(unix_from_parts(y, month, d, n.get(2).copied().unwrap_or(0), n.get(3).copied().unwrap_or(0), n.get(4).copied().unwrap_or(0)))
}

pub fn now_unix() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// `yyyy-mm-dd` for a unix time.
pub fn date_text(unix: i64) -> String {
    let days = unix.div_euclid(86400);
    // civil_from_days
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Texts as they lie in an exe, between other bytes and zero bytes.
    fn exe(texts: &[&str]) -> Vec<u8> {
        let mut b = b"\x90\x01MZ\0\x001.3.2\0v7.40.1\0".to_vec();
        for t in texts {
            b.extend_from_slice(t.as_bytes());
            b.extend_from_slice(b"\0\0");
        }
        b.extend_from_slice(b"\xff\xfe9.9.9\0");
        b
    }

    #[test]
    fn reads_builds_from_exes_without_version_properties() {
        // as in Eglantine's daily and stable builds and in Eden
        let daily = build_yuzu(&exe(&["19db03273aff023541d1506ee76680955f5adbfa", "daily-20261206", "19db03273a-daily-20261206", "Eglantine Nightly", "2026-12-06T15:54:18Z", "MSVC 19.52.37029.0"])).unwrap();
        assert_eq!((daily.version.as_str(), daily.built_unix), ("daily-20261206", parse_ts("2026-12-06T15:54:18Z")));
        let stable = build_yuzu(&exe(&["58c1e20ee5", "v0.2.1", "Eden", "2026-06-01T19:09:41Z", "Clang 22.1.4"])).unwrap();
        assert_eq!(stable.version, "v0.2.1");
        assert_eq!(build_yuzu(&exe(&["no date here", "v1.2.3"])), None);

        let x = build_xenia(&exe(&["me@example.com", "Xenia  (master@95a5c3ee2 on Feb 18 2026)"])).unwrap();
        assert_eq!((x.version.as_str(), x.branch.as_deref(), x.built_unix), ("95a5c3ee2", Some("master"), parse_ts("2026-02-18")));
        assert_eq!(build_retroarch(&exe(&["%s - %s", "1.22.2", "Version: %s"])).unwrap().version, "1.22.2");
        assert_eq!(build_retroarch(&exe(&["1.2.8", "zlib"])), None);

        // RPCS3's full version is in its log, when that is from the same build
        let tmp = tempfile::tempdir().unwrap();
        let b = exe(&["https://github.com/RPCS3/rpcs3/wiki", &"x".repeat(300), "RPCS3/rpcs3/master", "20237-55a3aff3", "HEAD"]);
        assert_eq!(build_rpcs3(&b, tmp.path()).unwrap().version, "build 20237");
        std::fs::create_dir_all(tmp.path().join("log")).unwrap();
        std::fs::write(tmp.path().join(r"log\RPCS3.log"), "\u{feff}RPCS3 v0.0.43-20237-55a3aff3 Alpha | master\n").unwrap();
        let r = build_rpcs3(&b, tmp.path()).unwrap();
        assert_eq!((r.version.as_str(), r.number), ("0.0.43-20237", Some(20237)));
        std::fs::write(tmp.path().join(r"log\RPCS3.log"), "RPCS3 v0.0.42-20034-11111111 Alpha\n").unwrap();
        assert_eq!(build_rpcs3(&b, tmp.path()).unwrap().version, "build 20237", "the log is from an older build");
    }

    #[test]
    fn compares_builds_with_releases() {
        use Ordering::*;
        let b = |v: &str, n, d: &str| Build { version: v.into(), number: n, built_unix: parse_ts(d), branch: None };
        let at = |d: &str| parse_ts(d);
        assert_eq!(b("v1.0.1", None, "").cmp_release("1.0.1", None, None), Some(Equal));
        assert_eq!(b("v0.2.1", None, "").cmp_release("0.3", None, None), Some(Less));
        assert_eq!(b("daily-20261206", None, "").cmp_release("daily-20261213", None, None), Some(Less));
        // daily against stable: by date
        assert_eq!(b("daily-20261206", None, "2026-12-06T15:54:18Z").cmp_release("1.0.1", None, at("2026-12-11T13:54:10Z")), Some(Less));
        assert_eq!(b("daily-20261213", None, "2026-12-13T03:00:00Z").cmp_release("1.0.1", None, at("2026-12-11T13:54:10Z")), Some(Greater));
        // RPCS3 counts builds; 0.0.44 alone wouldn't tell two of them apart
        assert_eq!(b("0.0.44-20770", Some(20770), "").cmp_release("0.0.44-20769", Some(20769), None), Some(Greater));
        assert_eq!(b("95a5c3ee2", None, "2026-02-18").cmp_release("95a5c3e", None, None), Some(Equal));
        assert_eq!(b("95a5c3ee2", None, "2026-02-18").cmp_release("02d2cb5", None, at("2026-03-24T10:00:00Z")), Some(Less));
        assert_eq!(b("build 5", None, "").cmp_release("latest", None, None), None);
    }

    #[test]
    fn finds_versions() {
        assert_eq!(version_in("v2.9.127").as_deref(), Some("2.9.127"));
        assert_eq!(version_in("v.0.19.0").as_deref(), Some("0.19.0"));
        assert_eq!(version_in("rpcs3-v0.0.18-12817-fff0c96b_win64.7z").as_deref(), Some("0.0.18"));
        assert_eq!(version_in("mGBA-0.10.5-win64.7z").as_deref(), Some("0.10.5"));
        assert_eq!(version_in("build-fff0c96bf38d"), None);
        assert_eq!(version_in("continuous"), None);
        assert_eq!(version_in("x64.zip"), None);
    }

    #[test]
    fn compares_numerically() {
        assert_eq!(cmp_numeric("3.5.0.0", "v3.5.0"), Some(Ordering::Equal));
        assert_eq!(cmp_numeric("1.9.10", "1.22.2"), Some(Ordering::Less));
        assert_eq!(cmp_numeric("0.8.136", "0.8.99"), Some(Ordering::Greater));
        assert_eq!(cmp_numeric("latest", "1.0"), None);
        assert_eq!(short_version("3.5.0.0"), "3.5.0");
    }

    #[test]
    fn parses_timestamps() {
        let t = unix_from_parts(2026, 10, 12, 6, 30, 0);
        assert_eq!(parse_ts("2026-10-12T06:30:00Z"), Some(t));
        assert_eq!(parse_ts("2026-10-12 06:30"), Some(t));
        assert_eq!(parse_ts("Mon, 12 Oct 2026 06:30:00 GMT"), Some(t));
        assert_eq!(parse_ts(""), None);
        assert_eq!(date_text(t), "2026-10-12");
        assert_eq!(unix_from_parts(1970, 1, 1, 0, 0, 0), 0);
    }

    #[test]
    #[cfg(windows)]
    fn reads_own_exe_version_or_none() {
        // test binaries carry no version resource; the call must simply not crash
        let _ = pe_version(&std::env::current_exe().unwrap());
        let notepad = Path::new(r"C:\Windows\System32\notepad.exe");
        if notepad.is_file() {
            assert!(pe_version(notepad).is_some());
        }
    }
}
