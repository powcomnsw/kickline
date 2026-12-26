//! Mixxx's own library: its tracks, their beat grids, and what it has played.
//!
//! Mixxx keeps everything in one plain SQLite file. A track's grid is there
//! as a few bytes of protobuf (a tempo and a first beat, or every beat), and
//! what a deck plays is added to a history playlist within seconds. It says
//! nothing of bars or song parts, and its waveforms are a cache that can be
//! switched off, so those are worked out from the music file
//! (`lumen_audio::plain`). Read only, and never while Mixxx has nothing new:
//! see `claude/mixxx-integration.md` in the project for how it was looked into.

use crate::rekordbox::Played;
use lumen_audio::plain::PlainGrid;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Shorter than this is a sample or a loop, not a track.
const SHORTEST_S: f64 = 30.0;

/// Mixxx's library on this computer, if it has one.
pub fn find_db() -> Option<PathBuf> {
    let from = |var: &str, rest: &str| std::env::var_os(var).map(|v| PathBuf::from(v).join(rest));
    let places = if cfg!(target_os = "windows") {
        vec![from("LOCALAPPDATA", "Mixxx/mixxxdb.sqlite")]
    } else if cfg!(target_os = "macos") {
        // (From 2.3 on it runs in a sandbox, and keeps its files in there.)
        vec![from("HOME", "Library/Containers/org.mixxx.mixxx/Data/Library/Application Support/Mixxx/mixxxdb.sqlite"), from("HOME", "Library/Application Support/Mixxx/mixxxdb.sqlite")]
    } else {
        vec![from("HOME", ".mixxx/mixxxdb.sqlite")]
    };
    places.into_iter().flatten().find(|p| p.exists())
}

fn open(db: &Path) -> Result<rusqlite::Connection, String> {
    use rusqlite::{Connection, OpenFlags};
    let conn = Connection::open_with_flags(db, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|e| format!("couldn't open {}: {e}", db.display()))?;
    conn.busy_timeout(Duration::from_millis(300)).ok();
    Ok(conn)
}

/// How a track of Mixxx's is told from one of rekordbox's.
fn id_of(row: i64) -> String {
    format!("mixxx{row}")
}

const COLUMNS: &str = "l.id, IFNULL(l.title, ''), IFNULL(l.artist, ''), IFNULL(l.bpm, 0.0), IFNULL(l.duration, 0.0), IFNULL(l.genre, ''), \
    IFNULL(t.location, ''), IFNULL(l.samplerate, 0), l.beats, IFNULL(l.beats_version, '')";

fn track(r: &rusqlite::Row) -> rusqlite::Result<Played> {
    let beats: Option<Vec<u8>> = r.get(8)?;
    let version: String = r.get(9)?;
    let rate: i64 = r.get(7)?;
    Ok(Played {
        content_id: id_of(r.get(0)?),
        title: r.get(1)?,
        artist: r.get(2)?,
        bpm: r.get::<_, f64>(3)? as f32,
        length_s: r.get::<_, f64>(4)?.max(0.0) as u32,
        genre: r.get(5)?,
        path: r.get(6)?,
        plain: beats.and_then(|b| grid_of(&b, &version, rate as f64)),
        ..Default::default()
    })
}

/// rekordbox's own samples, which Mixxx takes in with the rest of the music
/// folder, and anything else too short to be a track.
const A_TRACK: &str = "l.mixxx_deleted = 0 AND t.fs_deleted = 0 AND lower(trim(IFNULL(l.artist, ''))) <> 'rekordbox' \
    AND instr(lower(replace(IFNULL(t.location, ''), '\\', '/')), '/rekordbox/sampler/') = 0";

/// Every track in the library, the one added last first, `most` at most; and how many there are in all.
pub fn read_library(db: &Path, most: usize) -> Result<(Vec<Played>, usize), String> {
    let conn = open(db)?;
    let from = format!("FROM library AS l JOIN track_locations AS t ON l.location = t.id WHERE {A_TRACK} AND l.duration >= {SHORTEST_S}");
    let total = conn.query_row(&format!("SELECT count(*) {from}"), [], |r| r.get::<_, i64>(0)).map_err(|e| e.to_string())?.max(0) as usize;
    let mut st = conn.prepare(&format!("SELECT {COLUMNS} {from} ORDER BY l.id DESC LIMIT ?1")).map_err(|e| e.to_string())?;
    let rows = st.query_map([most as i64], track).map_err(|e| e.to_string())?;
    Ok((rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())?, total))
}

/// The tracks `long_s` seconds long, the nearest first: how a track on a deck
/// is known, since the decks say nothing else of it. (Mixxx keeps the length to
/// the sample, and gives the same one for the deck.)
pub fn that_long(db: &Path, long_s: f64) -> Result<Vec<Played>, String> {
    let conn = open(db)?;
    let sql = format!("SELECT {COLUMNS} FROM library AS l JOIN track_locations AS t ON l.location = t.id WHERE {A_TRACK} AND abs(l.duration - ?1) < 0.01 ORDER BY abs(l.duration - ?1)");
    let mut st = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = st.query_map([long_s], track).map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// The newest `n` tracks Mixxx has played.
fn read_history(db: &Path, n: usize) -> Result<Vec<Played>, String> {
    let conn = open(db)?;
    // (Playlists it keeps for itself are "hidden": 2 is a history.)
    let mut st = conn
        .prepare(&format!(
            "SELECT {COLUMNS}, CAST(p.pl_datetime_added AS TEXT) FROM PlaylistTracks AS p JOIN Playlists AS s ON p.playlist_id = s.id \
             JOIN library AS l ON p.track_id = l.id JOIN track_locations AS t ON l.location = t.id \
             WHERE s.hidden = 2 AND p.pl_datetime_added IS NOT NULL ORDER BY p.pl_datetime_added DESC, p.id DESC LIMIT ?1"
        ))
        .map_err(|e| e.to_string())?;
    let rows = st
        .query_map([n as i64], |r| {
            let added: String = r.get(10)?;
            // (In UTC, with no word of that.)
            Ok(Played { added_unix: crate::rekordbox::parse_time(&added), added, ..track(r)? })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}

/// Mixxx's history, read again only when its library file has changed: it is
/// looked at every second or two, and Mixxx writes there while it plays.
#[derive(Default)]
pub struct History {
    changed: Option<SystemTime>,
    tracks: Vec<Played>,
}

impl History {
    pub fn newest(&mut self, db: &Path, n: usize) -> &[Played] {
        let changed = std::fs::metadata(db).and_then(|m| m.modified()).ok();
        if changed.is_none() || changed != self.changed {
            // (Busy writing: as it was, and another try at the next look.)
            if let Ok(t) = read_history(db, n) {
                (self.tracks, self.changed) = (t, changed);
            }
        }
        &self.tracks
    }
}

/// One field of a protobuf message: its number, and a number or bytes.
enum Field<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

fn fields(mut b: &[u8]) -> Option<Vec<(u64, Field<'_>)>> {
    fn varint(b: &mut &[u8]) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let (first, rest) = b.split_first()?;
            *b = rest;
            v |= ((first & 0x7f) as u64) << shift;
            if first & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
    let mut out = Vec::new();
    while !b.is_empty() {
        let key = varint(&mut b)?;
        let long = match key & 7 {
            0 => {
                out.push((key >> 3, Field::Number(varint(&mut b)?)));
                continue;
            }
            1 => 8,
            2 => usize::try_from(varint(&mut b)?).ok()?,
            5 => 4,
            _ => return None,
        };
        let part = b.get(..long)?;
        b = &b[long..];
        out.push((key >> 3, if key & 7 == 1 { Field::Number(u64::from_le_bytes(part.try_into().ok()?)) } else { Field::Bytes(part) }));
    }
    Some(out)
}

/// A track's grid as Mixxx saved it (`beats.proto`): one tempo and a first
/// beat, or every beat of it.
fn grid_of(beats: &[u8], version: &str, rate: f64) -> Option<PlainGrid> {
    if rate < 8000.0 {
        return None;
    }
    let sub = |fields: &[(u64, Field)], n: u64| -> Option<u64> {
        let bytes = fields.iter().find_map(|(k, f)| match f {
            Field::Bytes(b) if *k == n => Some(*b),
            _ => None,
        })?;
        self::fields(bytes)?.into_iter().find_map(|(k, f)| match f {
            Field::Number(v) if k == 1 => Some(v),
            _ => None,
        })
    };
    // (A frame is an int32: one before the start of the file is a very big number here.)
    let seconds = |frame: u64| frame as i64 as i32 as f64 / rate;
    let all = fields(beats)?;
    let grid = if version.starts_with("BeatGrid-2") {
        PlainGrid { bpm: f64::from_bits(sub(&all, 1)?), first_s: seconds(sub(&all, 2).unwrap_or(0)) }
    } else if version.starts_with("BeatMap") {
        let at: Vec<f64> = all.iter().filter_map(|(k, f)| match f {
            Field::Bytes(b) if *k == 1 => fields(b)?.into_iter().find_map(|(k, f)| match f {
                Field::Number(v) if k == 1 => Some(seconds(v)),
                _ => None,
            }),
            _ => None,
        }).collect();
        steady(&at)?
    } else {
        return None;
    };
    ((20.0..=400.0).contains(&grid.bpm) && grid.first_s.is_finite()).then_some(grid)
}

/// The one tempo of a track whose every beat is given: the beats a DJ's ear
/// calls steady wander by a few milliseconds. None when it isn't at one tempo.
fn steady(at: &[f64]) -> Option<PlainGrid> {
    let n = at.len();
    if n < 32 {
        return None;
    }
    // The straight line through them.
    let (mx, my) = ((n - 1) as f64 / 2.0, at.iter().sum::<f64>() / n as f64);
    let (sxy, sxx) = at.iter().enumerate().fold((0.0, 0.0), |(a, b), (i, t)| (a + (i as f64 - mx) * (t - my), b + (i as f64 - mx).powi(2)));
    let beat = sxy / sxx;
    let first_s = my - mx * beat;
    let off = at.iter().enumerate().map(|(i, t)| (t - first_s - i as f64 * beat).abs()).fold(0.0, f64::max);
    (beat > 0.0 && off < beat * 0.1).then(|| PlainGrid { bpm: 60.0 / beat, first_s })
}

/// A track's name and file in a form two libraries can be compared by.
fn plain_words(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).filter(|c| c.is_alphanumeric()).collect()
}

fn plain_path(s: &str) -> String {
    s.strip_prefix("file://localhost").unwrap_or(s).replace('\\', "/").trim_start_matches('/').to_lowercase()
}

/// Whether two libraries' entries are of one track, by the file or by name and length.
fn same_track(a: &Played, b: &Played) -> bool {
    if !a.path.is_empty() && plain_path(&a.path) == plain_path(&b.path) {
        return true;
    }
    if a.length_s.abs_diff(b.length_s) > 2 || a.title.is_empty() || b.title.is_empty() {
        return false;
    }
    if a.artist.is_empty() || b.artist.is_empty() {
        // (With no tags in one of them, its title is the file's name, artist and all.)
        let (la, lb) = (plain_words(&a.label()), plain_words(&b.label()));
        return !la.is_empty() && !lb.is_empty() && (la.contains(&lb) || lb.contains(&la));
    }
    // (Artists are written in many ways: one name in common will do.)
    let names = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() > 2).map(str::to_string).collect::<Vec<_>>();
    let (na, nb) = (names(&a.artist), names(&b.artist));
    plain_words(&a.title) == plain_words(&b.title) && (plain_words(&a.artist) == plain_words(&b.artist) || na.iter().any(|w| nb.contains(w)))
}

/// Both libraries as one, `most` tracks at most: a track in both is
/// rekordbox's, which has its parts and bars, if it was analysed there.
/// With it, each of Mixxx's ids that is one of rekordbox's: a track known
/// twice is as good as two that sound the same, and neither would be named.
pub fn together(rekordbox: Vec<Played>, mixxx: Vec<Played>, most: usize) -> (Vec<Played>, Vec<(String, String)>) {
    use std::collections::HashMap;
    // (By length first: names are only compared for tracks as long as each other.)
    let mut long: HashMap<u32, Vec<usize>> = HashMap::new();
    rekordbox.iter().enumerate().filter(|(_, r)| r.anlz.is_some()).for_each(|(i, r)| long.entry(r.length_s).or_default().push(i));
    let (mut own, mut same) = (Vec::new(), Vec::new());
    for m in mixxx {
        let twin = (m.length_s.saturating_sub(3)..=m.length_s + 3).filter_map(|s| long.get(&s)).flatten().map(|i| &rekordbox[*i]).find(|r| same_track(r, &m));
        match twin {
            Some(r) => same.push((m.content_id, r.content_id.clone())),
            None => own.push(m),
        }
    }
    let room = most.saturating_sub(own.len()).max(most / 2);
    let mut all = rekordbox;
    // (rekordbox's unanalysed copy of a track Mixxx has a grid for only stands in its way.)
    all.retain(|r| r.anlz.is_some() || !own.iter().any(|m| m.plain.is_some() && same_track(r, m)));
    all.truncate(room);
    own.truncate(most - all.len());
    all.extend(own);
    (all, same)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kickline-mixxx-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn bytes(hex: &str) -> Vec<u8> {
        (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap()).collect()
    }

    /// A library as Mixxx 2.6.1 makes it, with only the columns read here.
    fn mixxx_db(dir: &Path) -> PathBuf {
        let db = dir.join("mixxxdb.sqlite");
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute_batch(
            "CREATE TABLE track_locations (id INTEGER PRIMARY KEY, location varchar(512), fs_deleted INTEGER);
             CREATE TABLE library (id INTEGER PRIMARY KEY, artist TEXT, title TEXT, genre TEXT, location INTEGER, duration FLOAT, samplerate INTEGER, bpm FLOAT, mixxx_deleted INTEGER, beats BLOB, beats_version TEXT);
             CREATE TABLE Playlists (id INTEGER PRIMARY KEY, name TEXT, hidden INTEGER);
             CREATE TABLE PlaylistTracks (id INTEGER PRIMARY KEY, playlist_id INTEGER, track_id INTEGER, position INTEGER, pl_datetime_added);
             INSERT INTO track_locations VALUES (1, 'C:/Music/Hard Beat.m4a', 0), (2, 'C:/Music/JUDAS.m4a', 0), (3, 'C:/Users/dj/Music/rekordbox/Sampler/LOOP/House3.wav', 0), (4, 'C:/Music/gone.mp3', 1), (5, 'C:/Music/new.mp3', 0);
             INSERT INTO library VALUES (1, 'TNT', 'Hard Beat', 'Hardstyle', 1, 188.7, 44100, 160.0, 0, X'0a09090000000000006440120308c852', 'BeatGrid-2.0');
             INSERT INTO library VALUES (2, 'SICK LEGEND', 'JUDAS (HARDSTYLE)', NULL, 2, 184.7, 44100, 177.02890267798824, 0, X'0a09093e174fc5ec2066401203088a11', 'BeatGrid-2.0');
             INSERT INTO library VALUES (3, 'rekordbox', 'House 3', NULL, 3, 43.7, 44100, 0.0, 0, NULL, NULL);
             INSERT INTO library VALUES (4, 'X', 'Gone', NULL, 4, 200.0, 44100, 150.0, 0, NULL, NULL);
             INSERT INTO library VALUES (5, NULL, 'Not analysed yet', NULL, 5, 200.0, 44100, 0.0, 0, NULL, NULL);
             INSERT INTO Playlists VALUES (1, 'Auto DJ', 1), (2, '2026-12-26 #7', 2), (3, 'My list', 0);
             INSERT INTO PlaylistTracks VALUES (1, 1, 2, 1, '2026-12-27 00:00:00'), (2, 2, 1, 1, '2026-12-26 04:34:44'), (3, 2, 2, 2, '2026-12-26 04:37:39'), (4, 3, 1, 1, '2026-12-28 00:00:00');",
        )
        .unwrap();
        db
    }

    /// The bytes are from the DJ's own library: Hard Beat at 160, its first beat 0.240 s in.
    #[test]
    fn a_grid_is_read_as_mixxx_saved_it() {
        let g = grid_of(&bytes("0a09090000000000006440120308c852"), "BeatGrid-2.0", 44_100.0).unwrap();
        assert_eq!(g.bpm, 160.0);
        assert!((g.first_s - 0.2397).abs() < 0.001, "{g:?}");
        // One before the start of the file, and what isn't a grid at all.
        let before = grid_of(&bytes("0a09090000000000006440120b08f8ffffffffffffffff01"), "BeatGrid-2.0", 44_100.0).unwrap();
        assert!(before.first_s < 0.0 && before.first_s > -0.001, "{before:?}");
        for (b, version) in [("0a0909", "BeatGrid-2.0"), ("", "BeatGrid-2.0"), ("0a09090000000000006440", "BeatGrid-1.0"), ("ffffffffffffffffffffffff", "BeatMap-1.0")] {
            assert_eq!(grid_of(&bytes(b), version, 44_100.0), None, "{b} {version}");
        }
    }

    /// With "assume constant tempo" off Mixxx saves every beat. A track that keeps time is read; one that doesn't isn't.
    #[test]
    fn a_grid_given_beat_by_beat_is_read_when_it_keeps_time() {
        let save = |at: &dyn Fn(usize) -> f64| -> Vec<u8> {
            (0..100).flat_map(|i| {
                let (mut v, mut inner) = ((at(i) * 44_100.0) as u32, vec![0x08u8]);
                while v > 0x7f {
                    inner.push(v as u8 & 0x7f | 0x80);
                    v >>= 7;
                }
                inner.push(v as u8);
                [vec![0x0a, inner.len() as u8], inner].concat()
            }).collect()
        };
        let g = grid_of(&save(&|i| 0.5 + i as f64 * 0.4 + if i % 3 == 0 { 0.006 } else { 0.0 }), "BeatMap-1.0", 44_100.0).unwrap();
        assert!((g.bpm - 150.0).abs() < 0.05 && (g.first_s - 0.5).abs() < 0.01, "{g:?}");
        assert_eq!(grid_of(&save(&|i| i as f64 * 0.4 + (i as f64 / 20.0).powi(2)), "BeatMap-1.0", 44_100.0), None);
    }

    #[test]
    fn the_library_is_read_without_samples_or_lost_files() {
        let dir = temp("library");
        let (all, total) = read_library(&mixxx_db(&dir), 10).unwrap();
        assert_eq!((all.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), total), (vec!["Not analysed yet", "JUDAS (HARDSTYLE)", "Hard Beat"], 3));
        assert!(all[0].plain.is_none() && all[0].artist.is_empty());
        assert_eq!((all[2].content_id.as_str(), all[2].bpm, all[2].length_s, all[2].genre.as_str(), all[2].path.as_str()), ("mixxx1", 160.0, 188, "Hardstyle", "C:/Music/Hard Beat.m4a"));
        assert!((all[1].plain.unwrap().bpm - 177.0289).abs() < 0.001);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Only what was played counts: not Auto DJ's list, nor one of the DJ's own.
    #[test]
    fn the_history_is_what_mixxx_played_newest_first() {
        let dir = temp("history");
        let db = mixxx_db(&dir);
        let mut h = History::default();
        let t = h.newest(&db, 5);
        assert_eq!(t.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["JUDAS (HARDSTYLE)", "Hard Beat"]);
        assert_eq!(t[0].added_unix, Some(1_798_259_859.0), "in UTC");
        // With the library gone for a moment, what was known stays.
        std::fs::write(&db, b"not a library").unwrap();
        assert_eq!(h.newest(&db, 5).len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// All 13 of the DJ's Mixxx tracks are in rekordbox too: known twice, neither would stand out from the other.
    #[test]
    fn a_track_in_both_libraries_is_one_track() {
        let r = |id: &str, artist: &str, title: &str, long: u32, path: &str| Played { content_id: id.into(), artist: artist.into(), title: title.into(), length_s: long, path: path.into(), anlz: Some("x".into()), ..Default::default() };
        let m = |id: &str, artist: &str, title: &str, long: u32, path: &str| Played { anlz: None, plain: Some(PlainGrid { bpm: 150.0, first_s: 0.0 }), ..r(id, artist, title, long, path) };
        let rekordbox = vec![r("1", "TNT", "Hard Beat", 188, "C:/Music/a.m4a"), r("2", "", "SICK LEGEND - PART OF ME (HARDSTYLE)", 131, "D:/x.mp3"), r("3", "A", "Intro", 60, "C:/i.mp3"), Played { anlz: None, ..r("4", "B", "Never analysed", 200, "C:/n.mp3") }];
        let mixxx = vec![
            m("mixxx1", "", "something else", 188, "c:\\music\\A.m4a"),
            m("mixxx2", "SICK LEGEND", "PART OF ME (HARDSTYLE)", 132, "C:/y.m4a"),
            m("mixxx3", "Z", "Intro", 60, "C:/j.mp3"),
            m("mixxx4", "B", "Never analysed", 200, "C:/n.mp3"),
            m("mixxx5", "SICK LEGEND", "PART OF ME (HARDSTYLE)", 240, "C:/long.m4a"),
        ];
        let (all, same) = together(rekordbox.clone(), mixxx.clone(), 100);
        assert_eq!(same, [("mixxx1".to_string(), "1".to_string()), ("mixxx2".into(), "2".into())]);
        assert_eq!(all.iter().map(|t| t.content_id.as_str()).collect::<Vec<_>>(), ["1", "2", "3", "mixxx3", "mixxx4", "mixxx5"]);
        // Neither library crowds the other out.
        let (all, _) = together(rekordbox, mixxx, 4);
        assert_eq!(all.iter().map(|t| t.content_id.as_str()).collect::<Vec<_>>(), ["1", "2", "mixxx3", "mixxx4"]);
    }
}
