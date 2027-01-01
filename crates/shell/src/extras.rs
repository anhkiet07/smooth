//! What goes to Claude together with a question: read here, so that Claude Code needs no access to any file.
use smooth_core::ask::{self, Extra, Part, Way};
use smooth_core::i18n::tr;
use smooth_platform as os;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// The most that one picture, one document and the whole message may have, in bytes, before they are written as text.
const PICTURE: usize = 3_600_000;
const DOCUMENT: u64 = 20 << 20;
const ALL: usize = 22 << 20;

/// A folder for what comes up on the way. It leaves nothing behind.
struct Desk(PathBuf);
impl Desk {
    fn new() -> std::io::Result<Self> {
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!("smooth-ask-{}-{}", std::process::id(), N.fetch_add(1, Relaxed)));
        std::fs::create_dir(&d)?;
        Ok(Desk(d))
    }
}
impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The question and what belongs to it, as Claude Code reads it. Or what was wrong with one of the files.
pub fn message(question: &str, with: &[Extra]) -> Result<String, String> {
    let desk = Desk::new().map_err(|e| e.to_string())?;
    let (mut parts, mut sum) = (vec![], 0);
    for x in with {
        let p = part(x, &desk.0)?;
        sum += match &p {
            Part::Picture(b) | Part::Pdf(_, b) => b.len(),
            Part::Text(_, t) => t.len(),
        };
        if sum > ALL {
            return Err(large(&x.name()));
        }
        parts.push(p);
    }
    Ok(ask::message(&parts, question))
}
fn large(name: &str) -> String {
    tr("{} is too large").replace("{}", name)
}
fn part(x: &Extra, desk: &Path) -> Result<Part, String> {
    let name = x.name();
    let f = match x {
        Extra::Text(t) => return Ok(Part::Text(String::new(), ask::cut(t))),
        Extra::File(f) => f,
    };
    let no = || tr("Claude cannot read {}").replace("{}", &name);
    let size = std::fs::metadata(f).map_err(|_| tr("It is no longer there").to_string())?;
    if !size.is_file() {
        return Err(no());
    }
    match ask::way(f) {
        Way::Picture => picture(f, &desk.join("picture.png")).map(Part::Picture).ok_or_else(no),
        Way::Pdf if size.len() > DOCUMENT => Err(large(&name)),
        Way::Pdf => std::fs::read(f).map(|b| Part::Pdf(name.clone(), b)).map_err(|_| no()),
        Way::Office => office(f, desk).map(|t| Part::Text(name.clone(), ask::cut(&t))).ok_or_else(no),
        Way::Text if size.len() > DOCUMENT => Err(large(&name)),
        Way::Text => std::fs::read(f).ok().and_then(|b| ask::words(&b)).map(|t| Part::Text(name.clone(), ask::cut(&t))).ok_or_else(no),
    }
}
/// As large as Claude looks at pictures, or smaller if it is too much all the same.
fn picture(f: &str, to: &Path) -> Option<Vec<u8>> {
    [1568, 1100, 760].into_iter().find_map(|side| {
        os::image::save_png(to, &os::image::load(f, side).ok()?).ok()?;
        std::fs::read(to).ok().filter(|b| b.len() <= PICTURE)
    })
}
/// The words of a document, which Filee takes out of it on this computer.
fn office(f: &str, desk: &Path) -> Option<String> {
    let mut c = Command::new(crate::jobs::filee()?);
    c.arg("convert").arg(f).args(["--to", "md", "-o"]).arg(desk);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NO_WINDOW.0);
    c.status().ok()?;
    let made = std::fs::read_dir(desk).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "md"))?;
    let words = std::fs::read(&made).ok().and_then(|b| ask::words(&b));
    // The next document may have the same name.
    let _ = std::fs::remove_file(made);
    words.filter(|w| !w.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn files_are_read_or_named() {
        let d = Desk::new().unwrap();
        let at = |n: &str, b: &[u8]| {
            std::fs::write(d.0.join(n), b).unwrap();
            Extra::File(d.0.join(n).to_string_lossy().into_owned())
        };
        let m = message("What is it?", &[at("a.txt", "Chào".as_bytes()), Extra::Text("copied".into()), at("b.pdf", b"%PDF")]).unwrap();
        assert!(m.contains("a.txt") && m.contains("Chào") && m.contains("copied") && m.contains("JVBERg==") && m.ends_with('\n') && m.lines().count() == 1);
        assert!(message("?", &[at("c.exe", &[0, 1, 2])]).unwrap_err().contains("c.exe"));
        assert!(message("?", &[at("d.png", b"no picture")]).unwrap_err().contains("d.png"));
        assert!(message("?", &[Extra::File(d.0.to_string_lossy().into_owned())]).is_err());
    }
    /// `cargo test -p smooth-shell reads_documents -- --ignored`, with Filee installed, `SMOOTH_TEST_FILE` and `SMOOTH_TEST_OUT` set.
    #[test]
    #[ignore = "needs Filee and a document"]
    fn reads_documents() {
        let f = std::env::var("SMOOTH_TEST_FILE").unwrap();
        let all: Vec<_> = f.split(';').map(|f| Extra::File(f.into())).chain([Extra::Text("The third word is PLUM.".into())]).collect();
        // What Claude Code is given, to be tried with it by hand.
        let (tx, rx) = std::sync::mpsc::channel();
        // Pictures need a thread like the one that asks.
        os::util::thread("ask", move || drop(tx.send(message("Name three file names in the picture, the code word in the file and the third word. One line.", &all))));
        std::fs::write(std::env::var("SMOOTH_TEST_OUT").unwrap(), rx.recv().unwrap().unwrap()).unwrap();
    }
}
