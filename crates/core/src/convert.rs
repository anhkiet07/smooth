//! Files that become another kind of file, done by Filee: what it offers for them, and what it writes meanwhile.
use serde_json::Value;
use std::collections::HashMap;

/// What Filee can do with files of one ending.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kind {
    pub category: String,
    pub targets: Vec<String>,
    /// There would be more, had it another engine.
    pub lacks: bool,
}

/// Reads `filee formats … --json`. An ending it does not know has nothing on offer.
pub fn kind(json: &str) -> Kind {
    let v: Value = serde_json::from_str(json).unwrap_or_default();
    let targets = v["targets"].as_array().into_iter().flatten().filter_map(|t| Some(t.as_str()?.to_string())).collect();
    Kind { category: v["category"].as_str().unwrap_or("").into(), targets, lacks: v["withEngines"].as_array().is_some_and(|e| !e.is_empty()) }
}

/// What people want most often, the likeliest first.
fn wanted(category: &str) -> &'static [&'static str] {
    match category {
        "image" | "vector" => &["pdf", "jpg", "png", "webp", "docx", "ico", "svg", "gif", "avif"],
        "pdf" => &["docx", "jpg", "png", "xlsx", "pptx", "txt", "epub", "html"],
        "spreadsheet" | "data" => &["pdf", "xlsx", "csv", "json", "yaml", "html"],
        "presentation" => &["pdf", "png", "docx", "pptx", "md"],
        "video" => &["mp4", "gif", "mp3", "mov", "webm", "mkv", "m4a", "avi"],
        "audio" => &["mp3", "m4a", "wav", "flac", "ogg"],
        "archive" => &["zip", "7z", "tar", "tgz", "cbz", "iso"],
        "font" => &["ttf", "otf", "woff2", "woff"],
        _ => &["pdf", "docx", "html", "epub", "txt", "md", "png", "jpg"],
    }
}
/// How many of them there is room for.
const MOST: usize = 8;

/// What all of these can become.
pub fn choices(kinds: &[&Kind]) -> Vec<&'static str> {
    let Some(first) = kinds.first() else { return vec![] };
    wanted(&first.category).iter().filter(|t| kinds.iter().all(|k| k.targets.iter().any(|x| x == *t))).take(MOST).copied().collect()
}

/// Which of `n` pieces of a donut a point is in, seen from its middle. The first is at the top, the others follow clockwise;
/// further out than the donut still counts.
pub fn piece(n: usize, dx: f32, dy: f32, hole: f32) -> Option<usize> {
    if n == 0 || dx.hypot(dy) <= hole {
        return None;
    }
    let turn = (dx.atan2(-dy) / std::f32::consts::TAU).rem_euclid(1.0);
    Some((turn * n as f32).round() as usize % n)
}

/// The ending of a file, as Filee calls it.
pub fn ending(path: &str) -> Option<String> {
    let e = std::path::Path::new(path).extension()?.to_str()?;
    (e.len() <= 12 && e.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then(|| e.to_ascii_lowercase())
}
/// The endings of several files, each once. `None` when one of them has none, as folders do.
pub fn endings(files: &[String]) -> Option<Vec<String>> {
    let mut v = files.iter().map(|f| ending(f)).collect::<Option<Vec<_>>>()?;
    v.sort();
    v.dedup();
    Some(v)
}

/// A conversion while it runs.
#[derive(Debug, Default)]
pub struct Course {
    files: usize,
    far: HashMap<String, f32>,
    told: i32,
    pub made: Vec<String>,
    pub failed: usize,
    /// What Filee says about the first one that failed.
    pub why: String,
}
impl Course {
    pub fn new(files: usize) -> Course {
        Course { files: files.max(1), ..Default::default() }
    }
    /// Reads one line of `filee convert … --json`. How far all of it is, whenever that can be seen to change.
    pub fn hear(&mut self, line: &str) -> Option<f32> {
        let v: Value = serde_json::from_str(line).ok()?;
        let source = v["source"].as_str()?.to_string();
        match v["event"].as_str()? {
            "progress" => {
                self.far.insert(source, v["fraction"].as_f64()?.clamp(0.0, 1.0) as f32);
            }
            "file" => {
                self.far.insert(source, 1.0);
                self.made.extend(v["outputs"].as_array().into_iter().flatten().filter_map(|o| Some(o.as_str()?.to_string())));
                if v["state"] == "failed" {
                    self.failed += 1;
                    if self.why.is_empty() {
                        self.why = v["error"].as_str().unwrap_or("").into();
                    }
                }
            }
            _ => return None,
        }
        let all = (self.far.values().sum::<f32>() / self.files as f32).min(1.0);
        let percent = (all * 100.0) as i32;
        (percent > self.told).then(|| {
            self.told = percent;
            all
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn of(category: &str, targets: &[&str]) -> Kind {
        Kind { category: category.into(), targets: targets.iter().map(|t| t.to_string()).collect(), lacks: false }
    }
    #[test]
    fn a_donut_begins_at_the_top() {
        let at = |x, y| piece(4, x, y, 40.0);
        assert_eq!([at(0.0, -80.0), at(80.0, 0.0), at(0.0, 80.0), at(-80.0, 0.0)], [0, 1, 2, 3].map(Some));
        assert_eq!((at(-5.0, -80.0), at(-60.0, -70.0)), (Some(0), Some(0)), "to both sides of the top");
        assert_eq!((at(10.0, 10.0), piece(0, 80.0, 0.0, 40.0)), (None, None));
    }
    #[test]
    fn offers_are_read() {
        let k = kind(r#"{"id":"png","category":"image","targets":["jpg","pdf","tiff"],"withEngines":["mp4"]}"#);
        assert_eq!(k, Kind { lacks: true, ..of("image", &["jpg", "pdf", "tiff"]) });
        assert_eq!(kind(r#"{"error":"unknown format","errorKey":"cli.unknown_format"}"#), Kind::default());
        assert_eq!(kind("no json"), Kind::default());
    }
    #[test]
    fn only_what_fits_all_of_them_is_offered() {
        let (a, b) = (of("image", &["png", "tiff", "pdf", "webp"]), of("image", &["jpg", "pdf", "webp"]));
        assert_eq!(choices(&[&a]), ["pdf", "png", "webp"]);
        assert_eq!(choices(&[&a, &b]), ["pdf", "webp"]);
        assert!(choices(&[&a, &Kind::default()]).is_empty());
        assert!(choices(&[]).is_empty());
    }
    #[test]
    fn endings_say_what_a_file_is() {
        let files = |v: &[&str]| v.iter().map(|f| f.to_string()).collect::<Vec<_>>();
        assert_eq!(endings(&files(&[r"C:\a\B.PNG", r"C:\c.jpg", r"C:\d.png"])), Some(vec!["jpg".into(), "png".into()]));
        assert_eq!(endings(&files(&[r"C:\a.png", r"C:\folder"])), None);
        assert_eq!(ending(r"C:\a.not an ending"), None);
    }
    #[test]
    fn progress_goes_over_all_files() {
        let mut c = Course::new(2);
        assert_eq!(c.hear(r#"{"event":"progress","source":"a","fraction":0.5}"#), Some(0.25));
        // Too little to be seen.
        assert_eq!(c.hear(r#"{"event":"progress","source":"a","fraction":0.501}"#), None);
        assert_eq!(c.hear(r#"{"event":"file","source":"a","state":"done","outputs":["a.pdf"]}"#), Some(0.5));
        assert_eq!(c.hear(r#"{"event":"file","source":"b","state":"failed","outputs":[],"error":"No"}"#), Some(1.0));
        assert_eq!((c.made, c.failed, c.why.as_str()), (vec!["a.pdf".to_string()], 1, "No"));
        assert_eq!(Course::new(1).hear("Converted 1 of 1"), None);
    }
}
