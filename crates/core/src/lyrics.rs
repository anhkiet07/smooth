//! The words of a song, line by line, from LRCLIB. Only asked for when the user wants them.
use crate::search::encode;
use serde_json::Value;

/// One recording the service knows, with the second at which each line begins.
#[derive(Clone, Debug, PartialEq)]
pub struct Song {
    pub duration: f64,
    pub lines: Vec<(f64, String)>,
}

/// Longer than this it is a film or a stream, and nobody has to hear of it.
const LONGEST: f64 = 15.0 * 60.0;
/// Seconds two copies of the same recording can differ by.
const APART: f64 = 3.0;

/// Players on the web give the name of the video: `Title (Official Video) [4K]`.
fn plain(title: &str) -> String {
    const NOISE: [&str; 11] = ["official", "video", "audio", "lyric", "visuali", "remaster", "m/v", "mv", "4k", "hd", "hq"];
    let mut out = String::new();
    let mut rest = title;
    while let Some(a) = rest.find(['(', '[']) {
        let close = if rest[a..].starts_with('(') { ')' } else { ']' };
        let Some(b) = rest[a..].find(close).map(|b| a + b + 1) else { break };
        let inside = rest[a + 1..b - 1].to_lowercase();
        let noise = inside.split_whitespace().any(|w| NOISE.iter().any(|n| if n.len() > 3 { w.starts_with(n) } else { w == *n }));
        out += &rest[..if noise { a } else { b }];
        rest = &rest[b..];
    }
    out += rest;
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Where to ask for this song. `None` when it is not one, as far as can be told.
pub fn address(title: &str, artist: &str, duration: f64) -> Option<String> {
    let title = plain(title);
    let artist = artist.trim().trim_end_matches(" - Topic").trim_end_matches("VEVO").trim();
    if title.is_empty() || artist.is_empty() || duration > LONGEST {
        return None;
    }
    let ask = if title.contains(" - ") {
        // `Artist - Title`, and the channel instead of the artist.
        format!("q={}", encode(&title))
    } else {
        format!("track_name={}&artist_name={}", encode(&title), encode(artist))
    };
    Some(format!("https://lrclib.net/api/search?{ask}"))
}

/// The answer, without what has no times in it.
pub fn songs(json: &str) -> Vec<Song> {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let song = |s: &Value| {
        let lines = lines(s["syncedLyrics"].as_str()?);
        (!lines.is_empty()).then(|| Song { duration: s["duration"].as_f64().unwrap_or(0.0), lines })
    };
    v.as_array().into_iter().flatten().filter_map(song).collect()
}

/// `[01:02.34] words`; a line that is sung again has several times in front.
fn lines(lrc: &str) -> Vec<(f64, String)> {
    let mut out = vec![];
    for line in lrc.lines() {
        let (mut rest, mut times) = (line.trim(), vec![]);
        while let Some((stamp, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(t) = seconds(stamp) else { break };
            times.push(t);
            rest = after.trim_start();
        }
        out.extend(times.into_iter().map(|t| (t, rest.to_string())));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}
fn seconds(stamp: &str) -> Option<f64> {
    let (m, s) = stamp.split_once(':')?;
    let t = m.parse::<u32>().ok()? as f64 * 60.0 + s.parse::<f64>().ok()?;
    (t.is_finite() && t >= 0.0).then_some(t)
}

/// The recording that is as long as the one that plays. Another one would be out of step.
pub fn best(songs: &[Song], duration: f64) -> Option<&Song> {
    if duration <= 0.0 {
        return songs.first();
    }
    let off = |s: &Song| (s.duration - duration).abs();
    songs.iter().filter(|s| off(s) <= APART).min_by(|a, b| off(a).total_cmp(&off(b)))
}

impl Song {
    /// What is being sung; `None` before the first line and where only the band plays.
    pub fn at(&self, t: f64) -> Option<&str> {
        let n = self.lines.partition_point(|l| l.0 <= t);
        self.lines[..n].last().map(|l| l.1.as_str()).filter(|l| !l.is_empty())
    }
    /// When the next line begins.
    pub fn next(&self, t: f64) -> Option<f64> {
        self.lines.get(self.lines.partition_point(|l| l.0 <= t)).map(|l| l.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_in_the_order_they_are_sung() {
        let l = lines("[ar:Somebody]\n[00:10.50] one\n[00:30.00][00:20.00]again\n[01:00.00] \nno time\n[xx:yy] bad");
        let l: Vec<_> = l.iter().map(|l| (l.0, l.1.as_str())).collect();
        assert_eq!(l, [(10.5, "one"), (20.0, "again"), (30.0, "again"), (60.0, "")]);
    }
    #[test]
    fn the_line_of_the_moment() {
        let s = Song { duration: 90.0, lines: lines("[00:10.00] one\n[00:20.00] two\n[00:30.00]\n[00:40.00] three") };
        assert_eq!([5.0, 10.0, 19.9, 25.0, 35.0, 80.0].map(|t| s.at(t)), [None, Some("one"), Some("one"), Some("two"), None, Some("three")]);
        assert_eq!([0.0, 10.0, 25.0, 40.0].map(|t| s.next(t)), [Some(10.0), Some(20.0), Some(30.0), None]);
    }
    #[test]
    fn answers_of_the_service() {
        let j = r#"[{"duration":200.0,"syncedLyrics":null,"plainLyrics":"x"},{"duration":180.0,"syncedLyrics":"[00:01.00] a"},{"duration":201.5,"syncedLyrics":"[00:02.00] b"}]"#;
        let s = songs(j);
        assert_eq!(s.len(), 2);
        assert_eq!(best(&s, 200.0).and_then(|s| s.at(5.0)), Some("b"));
        assert_eq!(best(&s, 0.0).and_then(|s| s.at(5.0)), Some("a"));
        assert!(best(&s, 260.0).is_none());
        assert!(songs("<html>").is_empty() && songs("{}").is_empty());
    }
    #[test]
    fn what_is_asked() {
        let ask = |t: &str, a: &str| address(t, a, 200.0).unwrap_or_default().replace("https://lrclib.net/api/search?", "");
        assert_eq!(ask("Northern Lights", "The Quiet Hours"), "track_name=Northern%20Lights&artist_name=The%20Quiet%20Hours");
        assert_eq!(ask("Song (Official Video) [4K]", "BandVEVO"), "track_name=Song&artist_name=Band");
        assert_eq!(ask("Song (feat. Somebody)", "Band - Topic"), "track_name=Song%20%28feat.%20Somebody%29&artist_name=Band");
        assert_eq!(ask("Band - Song (Lyrics)", "Some Channel"), "q=Band%20-%20Song");
        assert_eq!(plain("Khúc (chưa đóng"), "Khúc (chưa đóng");
    }
    #[test]
    fn films_and_nameless_things_are_nobodys_business() {
        assert!(address("A film", "Studio", 7200.0).is_none());
        assert!(address("Something", " ", 100.0).is_none());
        assert!(address("(Official Video)", "Band", 100.0).is_none());
    }
}
