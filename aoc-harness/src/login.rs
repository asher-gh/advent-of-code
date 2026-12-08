use crate::{Result, site};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

const GET_COOKIES: &[u8] = b"{\"id\":1,\"method\":\"Storage.getCookies\"}\0";
const CLOSE: &[u8] = b"{\"id\":2,\"method\":\"Browser.close\"}\0";

/// Resolves the default browser, an app name or an .app path to its executable.
const FIND_APP: &str = r#"
ObjC.import("AppKit");
function run(argv) {
  const ws = $.NSWorkspace.sharedWorkspace;
  const app = argv.length === 0
    ? ws.URLForApplicationToOpenURL($.NSURL.URLWithString("https://adventofcode.com")).path
    : argv[0].includes("/") ? $(argv[0]) : ws.fullPathForApplication(argv[0]);
  return $.NSBundle.bundleWithPath(app).executablePath.js;
}"#;

/// Opens a Chromium browser on the AoC login page with a throwaway profile, reads the
/// session cookie over the browser's debugging pipe, checks it and saves it.
pub(crate) fn login(browser: Option<&str>) -> Result {
    let out = Command::new("osascript")
        .args(["-l", "JavaScript", "-e", FIND_APP])
        .args(browser)
        .output()
        .map_err(|e| format!("could not run osascript: {e}"))?;
    let exe = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !out.status.success() || exe.is_empty() {
        return Err(format!(
            "could not find the browser {}",
            browser.unwrap_or("(default)")
        ));
    }

    let profile = std::env::temp_dir().join("aoc-harness-login");
    let _ = fs::remove_dir_all(&profile);
    // --remote-debugging-pipe talks on fds 3 and 4, so the shell moves our pipes there.
    let mut child = Command::new("/bin/sh")
        .args([
            "-c",
            r#"exec "$0" "$@" 3<&0 4>&1 0</dev/null 1>/dev/null"#,
            &exe,
        ])
        .arg("--remote-debugging-pipe")
        .arg(format!("--user-data-dir={}", profile.display()))
        .args(["--no-first-run", "--no-default-browser-check"])
        .arg("https://adventofcode.com/auth/login")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("could not start {exe}: {e}"))?;
    println!("log in to Advent of Code in the browser window that opened (Ctrl+C to cancel)");

    let mut commands = child.stdin.take().expect("stdin is piped");
    let replies = child.stdout.take().expect("stdout is piped");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for reply in BufReader::new(replies).split(0).map_while(|r| r.ok()) {
            if tx.send(reply).is_err() {
                break;
            }
        }
    });

    let closed = || "the browser closed before you logged in".to_string();
    let deadline = Instant::now() + Duration::from_secs(300);
    let found = loop {
        if commands.write_all(GET_COOKIES).is_err() {
            break Err(closed());
        }
        match rx.recv_timeout(Duration::from_secs(15)) {
            Ok(reply) => {
                if let Some(cookie) = session_cookie(&String::from_utf8_lossy(&reply)) {
                    break Ok(cookie.to_string());
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                break Err(format!("{exe} is not answering, is it a Chromium browser?"));
            }
            Err(RecvTimeoutError::Disconnected) => break Err(closed()),
        }
        if Instant::now() > deadline {
            break Err("gave up waiting for the login after 5 minutes".into());
        }
        thread::sleep(Duration::from_secs(1));
    };

    let _ = commands.write_all(CLOSE);
    drop(commands);
    for _ in 0..50 {
        if !matches!(child.try_wait(), Ok(None)) {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
    // The profile holds your login at GitHub, Google or Reddit.
    let _ = fs::remove_dir_all(&profile);

    let cookie = found?;
    site::check_session(&cookie)
        .map_err(|e| format!("adventofcode.com did not accept the new cookie: {e}"))?;
    site::save_session(&cookie)
}

/// The adventofcode.com `session` cookie in a Storage.getCookies reply.
fn session_cookie(reply: &str) -> Option<&str> {
    // Quotes inside JSON strings are escaped, so `{"name":` only ever starts a cookie.
    reply.split("{\"name\":").skip(1).find_map(|cookie| {
        let fields = cookie.strip_prefix("\"session\",")?;
        let ours = fields.contains("\"domain\":\".adventofcode.com\"")
            || fields.contains("\"domain\":\"adventofcode.com\"");
        let value = fields.split_once("\"value\":\"")?.1.split('"').next()?;
        ours.then_some(value)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_aoc_session_cookie_only() {
        let reply = r#"{"id":1,"result":{"cookies":[
            {"name":"session","value":"decoy","domain":".github.com","path":"/"},
            {"name":"_ga","value":"x","domain":".adventofcode.com","path":"/"},
            {"name":"session","value":"53616c74","domain":".adventofcode.com","path":"/"}]}}"#;
        assert_eq!(session_cookie(reply), Some("53616c74"));
        assert_eq!(session_cookie(r#"{"id":1,"result":{"cookies":[]}}"#), None);
    }
}
