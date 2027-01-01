//! A conversation with Claude, held by Claude Code: what it writes while it answers.
use crate::date::DAY;
use crate::usage::{Plan, Window};
use serde_json::{json, Value};

/// How it is to answer.
pub const MANNER: &str = "You answer in a small panel on the user's desktop. Be brief: a few sentences or a short list. Plain text, no Markdown. Answer in the language of the question.";

/// One question and what came of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub question: String,
    /// What came with the question.
    pub with: Vec<Extra>,
    pub answer: String,
    pub failed: bool,
    /// What was done in Smooth because of it, and whether that worked.
    pub done: Vec<(String, bool)>,
}

/// Something that goes along with a question.
#[derive(Clone, Debug, PartialEq)]
pub enum Extra {
    File(String),
    /// A text that was copied.
    Text(String),
}
impl Extra {
    /// In a few words: the name of the file, or how the text begins.
    pub fn name(&self) -> String {
        match self {
            Extra::File(f) => f.rsplit(['\\', '/']).next().unwrap_or(f).into(),
            Extra::Text(t) => t.trim_start().chars().take(80).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" "),
        }
    }
}
/// How many of them one question can have.
pub const EXTRAS: usize = 10;

/// What has to be done with a file for Claude to see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Picture,
    Pdf,
    /// The words have to be taken out of it first.
    Office,
    Text,
}
pub fn way(file: &str) -> Way {
    let ending = file.rsplit(['\\', '/']).next().and_then(|n| n.rsplit_once('.')).map(|e| e.1.to_lowercase()).unwrap_or_default();
    match ending.as_str() {
        "png" | "jpg" | "jpeg" | "jfif" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "ico" | "heic" | "heif" | "avif" => Way::Picture,
        "pdf" => Way::Pdf,
        "doc" | "docx" | "docm" | "dotx" | "odt" | "rtf" | "xls" | "xlsx" | "xlsm" | "ods" | "ppt" | "pptx" | "pptm" | "odp" | "epub" | "hwp" | "hwpx" => Way::Office,
        _ => Way::Text,
    }
}
/// What is written in a file, if that is text at all.
pub fn words(b: &[u8]) -> Option<String> {
    let wide = |b: &[u8], of: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| of(*c)).collect::<Vec<_>>());
    match b {
        [0xff, 0xfe, rest @ ..] => Some(wide(rest, u16::from_le_bytes)),
        [0xfe, 0xff, rest @ ..] => Some(wide(rest, u16::from_be_bytes)),
        _ if b.contains(&0) => None,
        _ => Some(String::from_utf8_lossy(b.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(b)).into_owned()),
    }
}
/// A whole book would use up the limits with one question.
pub fn cut(t: &str) -> String {
    const MOST: usize = 200_000;
    match t.char_indices().nth(MOST) {
        Some((at, _)) => format!("{}\n[The rest was left out because of its length.]", &t[..at]),
        None => t.into(),
    }
}
/// The same in the form in which it is sent. Pictures are PNG.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Picture(Vec<u8>),
    Pdf(String, Vec<u8>),
    /// A name, or nothing for what was copied.
    Text(String, String),
}
/// One line of `--input-format stream-json`.
pub fn message(parts: &[Part], question: &str) -> String {
    let data = |kind: &str, b: &[u8]| json!({ "type": "base64", "media_type": kind, "data": base64(b) });
    let mut all: Vec<Value> = parts
        .iter()
        .map(|p| match p {
            Part::Picture(b) => json!({ "type": "image", "source": data("image/png", b) }),
            Part::Pdf(name, b) => json!({ "type": "document", "title": name, "source": data("application/pdf", b) }),
            Part::Text(name, t) if name.is_empty() => json!({ "type": "text", "text": format!("<copied_text>\n{t}\n</copied_text>") }),
            Part::Text(name, t) => json!({ "type": "text", "text": format!("<file name={name:?}>\n{t}\n</file>") }),
        })
        .collect();
    all.push(json!({ "type": "text", "text": question }));
    format!("{}\n", json!({ "type": "user", "message": { "role": "user", "content": all } }))
}
fn base64(b: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            out.push(if i <= c.len() { SIGNS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    out
}

/// What a line of its output says.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// More of the answer.
    Text(String),
    Limits(Plan),
    /// All of it is here; the conversation goes on under this name.
    Done(String),
    Failed(String),
}

/// Reads one line of `--output-format stream-json`.
pub fn step(line: &str, now: i64) -> Option<Step> {
    let v: Value = serde_json::from_str(line).ok()?;
    let text = |p: &str| v.pointer(p).and_then(Value::as_str);
    match text("/type")? {
        "stream_event" if text("/event/delta/type") == Some("text_delta") => Some(Step::Text(text("/event/delta/text")?.into())),
        "rate_limit_event" => {
            let win = |k: &str, length: i64| {
                let w = v.pointer("/rate_limit_info/unifiedWindows")?.get(k)?;
                let used = (w.get("utilization")?.as_f64()? * 100.0).clamp(0.0, 100.0) as f32;
                Some(Window { label: String::new(), used, resets_at: w.get("resetsAt").and_then(Value::as_i64).unwrap_or(0), length })
            };
            let windows: Vec<_> = [win("five_hour", 5 * 3600), win("seven_day", 7 * DAY)].into_iter().flatten().collect();
            (!windows.is_empty()).then(|| Step::Limits(Plan { id: "claude".into(), name: "Claude".into(), maker: "Claude".into(), windows, seen: now, spare: 0 }))
        }
        "result" if v.get("is_error").and_then(Value::as_bool) == Some(true) || text("/subtype") != Some("success") => Some(Step::Failed(text("/result").unwrap_or("").into())),
        "result" => Some(Step::Done(text("/session_id")?.into())),
        _ => None,
    }
}

/// The answer without the marks of Markdown, should there be some all the same, and without orders to Smooth.
pub fn plain(answer: &str) -> String {
    let all = answer.trim();
    let n = all.lines().count();
    let lines = all.lines().enumerate().filter(|(i, l)| !l.trim_start().starts_with("```") && !crate::orders::hidden(l, i + 1 == n)).map(|l| l.1);
    let line = |l: &str| {
        let title = l.trim_start_matches('#');
        let l = if title.len() < l.len() && title.starts_with(' ') { title.trim_start() } else { l };
        l.replace("**", "")
    };
    lines.map(line).collect::<Vec<_>>().join("\n").trim_end().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_answer_comes_in_pieces() {
        let piece = r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Chào "}},"session_id":"a"}"#;
        assert_eq!(step(piece, 0), Some(Step::Text("Chào ".into())));
        // The whole of it comes once more at the end, and must not be said twice.
        assert_eq!(step(r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Chào bạn"}]}}"#, 0), None);
        assert_eq!(step(r#"{"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"thinking_delta","thinking":"so"}}}"#, 0), None);
        assert_eq!(step(r#"{"type":"system","subtype":"init","session_id":"a"}"#, 0), None);
        assert_eq!(step("not json", 0), None);
    }
    #[test]
    fn it_ends_well_or_not() {
        assert_eq!(step(r#"{"type":"result","subtype":"success","is_error":false,"result":"Hi","session_id":"ab"}"#, 0), Some(Step::Done("ab".into())));
        assert_eq!(step(r#"{"type":"result","subtype":"success","is_error":true,"result":"Please run /login","session_id":"ab"}"#, 0), Some(Step::Failed("Please run /login".into())));
        assert_eq!(step(r#"{"type":"result","subtype":"error_during_execution","session_id":"ab"}"#, 0), Some(Step::Failed(String::new())));
    }
    #[test]
    fn it_tells_the_limits() {
        let line = r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed","unifiedWindows":{"five_hour":{"utilization":0.39,"resetsAt":1798630200},"seven_day":{"utilization":0.29,"resetsAt":1799085600}}}}"#;
        let Some(Step::Limits(p)) = step(line, 7) else { panic!() };
        assert_eq!((p.seen, p.windows.len(), p.windows[0].used.round(), p.windows[1].resets_at), (7, 2, 39.0, 1799085600));
        assert_eq!(step(r#"{"type":"rate_limit_event","rate_limit_info":{}}"#, 7), None);
    }
    #[test]
    fn bytes_become_signs() {
        assert_eq!(["", "f", "fo", "foo", "foob"].map(|s| base64(s.as_bytes())), ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg=="]);
        assert_eq!(base64(&[0xff, 0xef, 0xbe]), "/+++");
    }
    #[test]
    fn a_question_takes_things_along() {
        let m = message(&[Part::Picture(b"foo".to_vec()), Part::Text("a.txt".into(), "x\ny".into()), Part::Text(String::new(), "z".into())], "Why?");
        assert_eq!(m.matches('\n').count(), 1);
        let v: Value = serde_json::from_str(&m).unwrap();
        let at = |p: &str| v.pointer(&format!("/message/content/{p}")).and_then(Value::as_str).unwrap_or("").to_string();
        assert_eq!((at("0/source/data"), at("0/source/media_type")), ("Zm9v".into(), "image/png".into()));
        assert!(at("1/text").contains("a.txt") && at("1/text").contains("x\ny") && at("2/text").contains("copied"));
        assert_eq!(at("3/text"), "Why?");
    }
    #[test]
    fn every_file_has_its_way() {
        assert_eq!([r"C:\a.b\Photo.JPG", "a.pdf", "b.docx", "notes", r"C:\x.png\notes", "main.rs"].map(way), [Way::Picture, Way::Pdf, Way::Office, Way::Text, Way::Text, Way::Text]);
        assert_eq!(Extra::File(r"C:\a\b.txt".into()).name(), "b.txt");
        assert_eq!(words(b"\xef\xbb\xbfhi").as_deref(), Some("hi"));
        assert_eq!(words(b"\xff\xfeh\0i\0").as_deref(), Some("hi"));
        assert_eq!(words(b"MZ\0\x01"), None);
        assert!(cut(&"ế".repeat(200_001)).contains("left out") && cut("ế") == "ế");
    }
    #[test]
    fn marks_are_left_out() {
        assert_eq!(plain("## Title\n**Bold** and #tag\n```rust\nlet a = 1;\n```\n"), "Title\nBold and #tag\nlet a = 1;");
        assert_eq!(plain("Done.\n\n@smooth timer 60\n@smo"), "Done.");
    }
}
