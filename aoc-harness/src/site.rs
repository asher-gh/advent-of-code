use crate::Result;
use std::fs::{self, OpenOptions, Permissions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;
use std::process::{Command, Stdio};

pub(crate) fn puzzle(year: u16, day: u8) -> Result<String> {
    let url = format!("https://adventofcode.com/{year}/day/{day}");
    curl(&url, &[], session().as_deref())
}

pub(crate) fn input(year: u16, day: u8) -> Result<String> {
    fetch_input(year, day, &logged_in()?)
}

/// Fails unless `session` belongs to a logged-in account.
pub(crate) fn check_session(session: &str) -> Result {
    // 2015 day 1 is open to every account at any time of year.
    fetch_input(2015, 1, session).map(drop)
}

fn fetch_input(year: u16, day: u8, session: &str) -> Result<String> {
    let url = format!("https://adventofcode.com/{year}/day/{day}/input");
    let input = curl(&url, &[], Some(session))?;
    if input.is_empty() {
        return Err(format!("{url}: empty response"));
    }
    Ok(input)
}

/// Posts an answer and returns AoC's verdict as plain text.
pub(crate) fn submit(year: u16, day: u8, part: u8, answer: &str) -> Result<String> {
    let url = format!("https://adventofcode.com/{year}/day/{day}/answer");
    let level = format!("level={part}");
    let answer = format!("answer={answer}");
    let session = logged_in()?;
    let html = curl(
        &url,
        &["--data", &level, "--data-urlencode", &answer],
        Some(&session),
    )?;
    Ok(article_text(&html).unwrap_or(html))
}

fn curl(url: &str, args: &[&str], session: Option<&str>) -> Result<String> {
    // The cookie goes to curl as config on stdin so it never shows up in `ps`.
    let config = match session {
        Some(s) if s.bytes().all(|b| b.is_ascii_alphanumeric()) => {
            format!("cookie = \"session={s}\"\n")
        }
        Some(_) => return Err("the session cookie should only contain letters and digits".into()),
        None => String::new(),
    };
    // AoC asks automated tools to say who is behind them.
    let email = crate::git(&["config", "user.email"]).unwrap_or_default();
    let mut child = Command::new("curl")
        .args(["--silent", "--show-error", "--fail", "--config", "-"])
        .args(["--user-agent", &format!("aoc-harness by {email}")])
        .args(args)
        .arg(url)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not run curl: {e}"))?;
    let mut stdin = child.stdin.take().expect("stdin is piped");
    stdin
        .write_all(config.as_bytes())
        .map_err(|e| format!("curl: {e}"))?;
    drop(stdin);
    let out = child.wait_with_output().map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "{url}: {} (is the day unlocked and the session cookie current?)",
            err.trim()
        ));
    }
    String::from_utf8(out.stdout).map_err(|_| format!("{url}: response is not UTF-8"))
}

fn session_file() -> Option<PathBuf> {
    Some(std::env::home_dir()?.join(".adventofcode.session"))
}

fn session() -> Option<String> {
    let session = std::env::var("AOC_SESSION")
        .ok()
        .or_else(|| fs::read_to_string(session_file()?).ok())?;
    Some(session.trim().to_string()).filter(|s| !s.is_empty())
}

fn logged_in() -> Result<String> {
    session().ok_or("no session cookie: run `cargo aoc login`".into())
}

/// Saves the cookie where [`session`] looks, readable only by you.
pub(crate) fn save_session(session: &str) -> Result {
    let path = session_file().ok_or("could not find your home directory")?;
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    // `mode` only applies to new files, so tighten an existing one before writing.
    file.set_permissions(Permissions::from_mode(0o600))
        .and_then(|()| writeln!(file, "{session}"))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    println!("saved the session cookie to {}", path.display());
    Ok(())
}

/// The first `<pre><code>` block on the puzzle page, which is usually the example.
pub(crate) fn example(html: &str) -> Option<String> {
    let (_, rest) = html.split_once("<pre><code>")?;
    let (code, _) = rest.split_once("</code></pre>")?;
    Some(text(code))
}

/// Answers AoC already accepted for this day, part 1 first.
pub(crate) fn answers(html: &str) -> Vec<String> {
    html.split("Your puzzle answer was <code>")
        .skip(1)
        .filter_map(|s| Some(text(s.split_once("</code>")?.0)))
        .collect()
}

/// AoC puts the verdict of a submission in the page's only `<article>`.
fn article_text(html: &str) -> Option<String> {
    let (_, rest) = html.split_once("<article")?;
    let (article, _) = rest.split_once("</article>")?;
    Some(text(article.split_once('>')?.1).trim().to_string())
}

/// Strips tags and decodes the entities AoC uses.
fn text(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_example_and_earned_answers_from_the_puzzle_page() {
        let html = "<article class=\"day-desc\"><p>For example:</p>\
            <pre><code>1 &lt; <em>2</em>\nA &amp;&amp; B &amp;lt;\n</code></pre>\
            <pre><code>second block</code></pre></article>\
            <p>Your puzzle answer was <code>42</code>.</p>\
            <p>Your puzzle answer was <code>ABC</code>.</p>";
        assert_eq!(example(html).as_deref(), Some("1 < 2\nA && B &lt;\n"));
        assert_eq!(answers(html), ["42", "ABC"]);
        assert_eq!(example("<p>no code</p>"), None);
    }

    #[test]
    fn reads_the_submit_verdict() {
        let html = "<main>\n<article><p>That's the right answer!  You are \
            <span class=\"day-success\">one gold star</span> closer. \
            <a href=\"/2026/day/1#part2\">[Continue to Part Two]</a></p></article>\n</main>";
        assert_eq!(
            article_text(html).as_deref(),
            Some("That's the right answer!  You are one gold star closer. [Continue to Part Two]")
        );
    }
}
