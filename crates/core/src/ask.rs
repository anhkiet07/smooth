//! A conversation with Claude, held by Claude Code: what it writes while it answers.
use crate::date::DAY;
use crate::usage::{Plan, Window};
use serde_json::Value;

/// How it is to answer.
pub const MANNER: &str = "You answer in a small panel on the user's desktop. Be brief: a few sentences or a short list. Plain text, no Markdown. Answer in the language of the question.";

/// One question and what came of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub question: String,
    pub answer: String,
    pub failed: bool,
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

/// The answer without the marks of Markdown, should there be some all the same.
pub fn plain(answer: &str) -> String {
    let lines = answer.trim().lines().filter(|l| !l.trim_start().starts_with("```"));
    let line = |l: &str| {
        let title = l.trim_start_matches('#');
        let l = if title.len() < l.len() && title.starts_with(' ') { title.trim_start() } else { l };
        l.replace("**", "")
    };
    lines.map(line).collect::<Vec<_>>().join("\n")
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
    fn marks_are_left_out() {
        assert_eq!(plain("## Title\n**Bold** and #tag\n```rust\nlet a = 1;\n```\n"), "Title\nBold and #tag\nlet a = 1;");
    }
}
