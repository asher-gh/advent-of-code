use crate::{Result, git};
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::process::{Command, Stdio};

/// Defines the standard CPU: changing it changes every instruction count.
const DOCKERFILE: &str = include_str!("../Dockerfile");

/// Builds the solutions, then runs each `day:part` job under Callgrind and prints its total.
/// `$0` is the binary name. Part 0 only reads the input, as the baseline to subtract.
const SCRIPT: &str = r#"set -e
cargo build --release --locked --quiet
for job in "$@"; do
  valgrind --tool=callgrind --callgrind-out-file=/tmp/callgrind.out \
    "$CARGO_TARGET_DIR/release/$0" count "${job%:*}" "${job#*:}" >/dev/null 2>/tmp/valgrind.log \
    || { cat /tmp/valgrind.log >&2; exit 1; }
  echo "$job $(sed -n 's/^totals: //p' /tmp/callgrind.out)"
done"#;

/// Checks that Docker can run the standard CPU and builds its image if needed. Returns the tag.
pub(crate) fn image() -> Result<String> {
    if std::env::consts::ARCH != "aarch64" {
        return Err(
            "the standard CPU is linux/arm64: run `cargo perf` on an ARM machine \
                    such as an Apple Silicon Mac"
                .into(),
        );
    }
    if !docker(&["info"]) {
        return Err(
            "`cargo perf` counts instructions in Docker: start Docker and try again".into(),
        );
    }
    let tag = format!("aoc-harness-bench:{:016x}", hash(DOCKERFILE));
    if !docker(&["image", "inspect", &tag]) {
        println!("building the standard CPU image, the first time takes a few minutes");
        let mut child = Command::new("docker")
            .args(["build", "--platform", "linux/arm64", "--tag", &tag, "-"])
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|e| format!("could not run docker: {e}"))?;
        child
            .stdin
            .take()
            .expect("stdin is piped")
            .write_all(DOCKERFILE.as_bytes())
            .map_err(|e| format!("docker build: {e}"))?;
        if !child.wait().is_ok_and(|status| status.success()) {
            return Err("docker build failed".into());
        }
    }
    Ok(tag)
}

/// Instructions each `(day, part)` executes on the standard CPU.
pub(crate) fn count(image: &str, parts: &[(u8, u8)]) -> Result<BTreeMap<(u8, u8), u64>> {
    let root =
        git(&["rev-parse", "--show-toplevel"]).ok_or("`cargo perf` needs a git repository")?;
    let crate_dir = git(&["rev-parse", "--show-prefix"]).unwrap_or_default();
    let exe = std::env::current_exe()
        .ok()
        .and_then(|path| Some(path.file_name()?.to_str()?.to_string()))
        .ok_or("could not tell the solutions binary's name")?;
    let days: BTreeSet<u8> = parts.iter().map(|&(day, _)| day).collect();
    let jobs = days
        .iter()
        .map(|&day| (day, 0))
        .chain(parts.iter().copied())
        .map(|(day, part)| format!("{day}:{part}"));
    // One build volume per repo, because cargo decides what to rebuild from file times.
    let target = format!("aoc-harness-target-{:016x}", hash(&root));
    let out = Command::new("docker")
        .args(["run", "--rm", "--platform", "linux/arm64"])
        .args(["--volume", &format!("{root}:/repo:ro")])
        .args(["--volume", &format!("{target}:/target")])
        .args(["--volume", "aoc-harness-registry:/usr/local/cargo/registry"])
        .args(["--env", "CARGO_TARGET_DIR=/target"])
        .args(["--workdir", &format!("/repo/{crate_dir}")])
        .args([image, "sh", "-c", SCRIPT, &exe])
        .args(jobs)
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("could not run docker: {e}"))?;
    if !out.status.success() {
        return Err("counting instructions in Docker failed".into());
    }
    let output = String::from_utf8_lossy(&out.stdout);
    per_part(&output, parts).ok_or(format!("unexpected output from Callgrind:\n{output}"))
}

/// Turns the script's `day:part total` lines into each part's total minus its day's baseline.
fn per_part(output: &str, parts: &[(u8, u8)]) -> Option<BTreeMap<(u8, u8), u64>> {
    let mut totals = BTreeMap::new();
    for line in output.lines() {
        let (job, total) = line.split_once(' ')?;
        let (day, part) = job.split_once(':')?;
        let key: (u8, u8) = (day.parse().ok()?, part.parse().ok()?);
        totals.insert(key, total.trim().parse::<u64>().ok()?);
    }
    parts
        .iter()
        .map(|&(day, part)| {
            let count = totals
                .get(&(day, part))?
                .saturating_sub(*totals.get(&(day, 0))?);
            Some(((day, part), count))
        })
        .collect()
}

fn docker(args: &[&str]) -> bool {
    Command::new("docker")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn hash(value: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtracts_each_days_baseline() {
        let output = "1:0 405297\n3:0 500000\n1:1 1305390\n3:2 750000\n";
        let counts = per_part(output, &[(1, 1), (3, 2)]).unwrap();
        assert_eq!(
            counts,
            BTreeMap::from([((1, 1), 900_093), ((3, 2), 250_000)])
        );
        assert_eq!(per_part("1:1 1305390\n", &[(1, 1)]), None, "no baseline");
        assert_eq!(per_part("1:0 1\n1:1 \n", &[(1, 1)]), None, "empty total");
    }
}
