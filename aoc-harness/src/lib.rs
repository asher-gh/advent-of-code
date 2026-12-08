//! Advent of Code harness. A solutions crate calls [`main!`] and gets a CLI that
//! scaffolds days, fetches inputs, checks and submits answers, and benchmarks
//! every part into a scoreboard tied to commits.

pub mod alloc;
mod bench;
mod login;
mod site;
mod standard;

pub use bench::{Outcome, measure};

use bench::{Record, bytes, instructions, time};
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::{fs, io};

type Result<T = ()> = std::result::Result<T, String>;
type Answers = BTreeMap<(u8, u8), String>;

const ANSWERS: &str = "answers.tsv";

/// A day registered by [`main!`], with one measuring function per part.
pub struct Day {
    pub name: &'static str,
    pub parts: [fn(&str, bool) -> Option<Outcome>; 2],
}

impl Day {
    fn number(&self) -> u8 {
        self.name[3..].parse().expect("day modules are named dayNN")
    }
}

/// Declares the day modules, installs the counting allocator and runs the CLI.
/// `cargo aoc new` writes the call, e.g. `aoc_harness::main!(2026; day01, day02);`.
#[macro_export]
macro_rules! main {
    ($year:literal; $($day:ident),* $(,)?) => {
        $(mod $day;)*

        #[global_allocator]
        static ALLOC: $crate::alloc::Counting = $crate::alloc::Counting;

        fn main() {
            $crate::cli($year, env!("CARGO_MANIFEST_DIR"), &[$($crate::Day {
                name: stringify!($day),
                parts: [
                    |input, bench| $crate::measure(input, $day::part1, bench),
                    |input, bench| $crate::measure(input, $day::part2, bench),
                ],
            }),*]);
        }
    };
}

const USAGE: &str = "\
usage:
  cargo aoc login [<browser>]      log in to adventofcode.com in a Chromium browser and save the cookie
  cargo aoc new <day>              create src/dayNN.rs, fetch the input, example and earned answers
  cargo aoc run <day> [--example]  run both parts once and check them against answers.tsv
  cargo aoc submit <day> <part>    run one part on the input and submit its answer
  cargo perf [<day>]               time and count instructions, append to results.tsv, rebuild SCOREBOARD.md";

/// Entry point for [`main!`]. `dir` is the solutions crate; every path is relative to it.
pub fn cli(year: u16, dir: &str, days: &[Day]) {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = std::env::set_current_dir(dir)
        .map_err(|e| format!("{dir}: {e}"))
        .and_then(|()| dispatch(year, days, &args));
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn dispatch(year: u16, days: &[Day], args: &[String]) -> Result {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["login"] => login::login(None),
        ["login", browser] => login::login(Some(browser)),
        ["new", day] => new(year, number(day, 25)?),
        ["run", day] => run(days, number(day, 25)?, false),
        ["run", day, "--example"] => run(days, number(day, 25)?, true),
        ["submit", day, part] => submit(year, days, number(day, 25)?, number(part, 2)?),
        ["perf"] => perf(year, days, None),
        ["perf", day] => perf(year, days, Some(number(day, 25)?)),
        ["count", day, part] => count(days, number(day, 25)?, part),
        _ => Err(USAGE.into()),
    }
}

fn number(arg: &str, max: u8) -> Result<u8> {
    arg.parse()
        .ok()
        .filter(|n| (1..=max).contains(n))
        .ok_or(format!("expected a number from 1 to {max}, got {arg:?}"))
}

fn new(year: u16, day: u8) -> Result {
    let src = format!("src/day{day:02}.rs");
    if !Path::new(&src).exists() {
        let template = include_str!("day_template.txt").replace("{day}", &format!("{day:02}"));
        write(&src, &template)?;
        println!("created {src}");
    }
    write_main(year)?;

    let example = format!("examples/{day:02}.txt");
    if !Path::new(&example).exists() {
        write(&example, "")?; // the day's tests include_str! it
    }
    let page = site::puzzle(year, day)?;
    if read(&example)?.is_empty() {
        match site::example(&page) {
            Some(text) => {
                write(&example, &text)?;
                println!(
                    "saved the first code block on the page to {example}, check it is the example"
                );
            }
            None => println!("no code block on the page, paste the example into {example}"),
        }
    }
    let earned = site::answers(&page);
    if !earned.is_empty() {
        let mut answers = load_answers()?;
        for (part, answer) in (1..).zip(earned) {
            answers.insert((day, part), answer);
        }
        save_answers(&answers)?;
        println!("saved earned answers to {ANSWERS}");
    }

    let input = format!("inputs/{day:02}.txt");
    if !Path::new(&input).exists() {
        write(&input, &site::input(year, day)?)?;
        println!("saved {input}");
    }
    Ok(())
}

/// main.rs is generated: day modules go to `main!`, other src/*.rs files get a plain `mod`.
fn write_main(year: u16) -> Result {
    let mut modules: Vec<String> = fs::read_dir("src")
        .map_err(|e| format!("src: {e}"))?
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            Some(name.strip_suffix(".rs")?.to_string())
        })
        .filter(|m| m != "main")
        .collect();
    modules.sort();
    let (days, others): (Vec<String>, Vec<String>) = modules.into_iter().partition(|m| {
        m.len() == 5 && m.starts_with("day") && m[3..].bytes().all(|b| b.is_ascii_digit())
    });
    let mut main: String = others.iter().map(|m| format!("mod {m};\n")).collect();
    if !main.is_empty() {
        main += "\n";
    }
    main += &format!("aoc_harness::main!({year}; {});\n", days.join(", "));
    write("src/main.rs", &main)
}

fn run(days: &[Day], day: u8, example: bool) -> Result {
    let parts = find(days, day)?.parts;
    let (input, answers) = if example {
        (read(&format!("examples/{day:02}.txt"))?, Answers::new())
    } else {
        (read(&format!("inputs/{day:02}.txt"))?, load_answers()?)
    };
    for (part, solve) in (1..).zip(parts) {
        match solve(&input, false) {
            Some(o) => println!(
                "part {part}: {}  ({}, {} heap)  {}",
                o.answer,
                time(o.nanos),
                bytes(o.bytes),
                verdict(&o.answer, answers.get(&(day, part)))
            ),
            None => println!("part {part}: panicked"),
        }
    }
    Ok(())
}

fn submit(year: u16, days: &[Day], day: u8, part: u8) -> Result {
    let solve = find(days, day)?.parts[part as usize - 1];
    let input = read(&format!("inputs/{day:02}.txt"))?;
    let answer = solve(&input, false)
        .ok_or("the part panicked, nothing to submit")?
        .answer;
    // A wrong answer costs a wait before the next try.
    if answer.is_empty() || answer.contains('\n') {
        return Err(format!(
            "not submitting {answer:?}: AoC expects a single line"
        ));
    }
    let mut answers = load_answers()?;
    if let Some(known) = answers.get(&(day, part)) {
        println!(
            "already solved, not submitting: {}",
            verdict(&answer, Some(known))
        );
        return Ok(());
    }
    println!("submitting {answer}");
    let reply = site::submit(year, day, part, &answer)?;
    println!("{reply}");
    if reply.starts_with("That's the right answer") {
        answers.insert((day, part), answer);
        save_answers(&answers)?;
    }
    Ok(())
}

fn perf(year: u16, days: &[Day], only: Option<u8>) -> Result {
    if cfg!(debug_assertions) {
        return Err("benchmarks need a release build: run `cargo perf`".into());
    }
    let selected = match only {
        Some(day) => vec![find(days, day)?],
        None => days.iter().collect(),
    };
    let image = standard::image()?;
    let status = git(&[
        "status",
        "--porcelain",
        "--",
        ":/",
        ":!results.tsv",
        ":!SCOREBOARD.md",
    ]);
    let answers = load_answers()?;
    let mut passed = Vec::new();
    for d in selected {
        let day = d.number();
        let Ok(input) = fs::read_to_string(format!("inputs/{day:02}.txt")) else {
            println!("day {day:02}: no input, skipped");
            continue;
        };
        for (part, solve) in (1..).zip(d.parts) {
            let Some(o) = solve(&input, true) else {
                println!("day {day:02} part {part}  panicked");
                continue;
            };
            let known = answers.get(&(day, part));
            let check = match known {
                Some(_) => verdict(&o.answer, known),
                None => "unverified".into(),
            };
            println!(
                "day {day:02} part {part}  {:>9}  {:>9}  {check}",
                time(o.nanos),
                bytes(o.bytes)
            );
            if known.is_none_or(|k| *k == o.answer) {
                passed.push((day, part, o, known.is_some()));
            }
        }
    }
    if passed.is_empty() {
        println!("nothing to count");
        return Ok(());
    }

    println!("counting instructions on the standard CPU");
    let parts: Vec<(u8, u8)> = passed.iter().map(|&(day, part, ..)| (day, part)).collect();
    let counts = standard::count(&image, &parts)?;
    let machine = machine();
    let mut records = Vec::new();
    for (day, part, o, verified) in passed {
        let count = counts[&(day, part)];
        println!(
            "day {day:02} part {part}  {:>9}  instructions",
            instructions(count)
        );
        // shortcut: results belong to the last commit that changed src/dayNN.rs, so edits to
        // shared modules or the harness overwrite that commit's numbers; track those paths too
        // if that starts to matter.
        let commit = git(&[
            "log",
            "-1",
            "--date=format-local:%Y-%m-%d %H:%M:%S",
            "--format=%h%x09%cd",
            "--",
            &format!("src/day{day:02}.rs"),
        ]);
        if let Some((hash, date)) = commit.as_deref().and_then(|c| c.split_once('\t')) {
            records.push(Record {
                day,
                part,
                commit: hash.into(),
                date: date.into(),
                machine: machine.clone(),
                instructions: count,
                nanos: o.nanos,
                bytes: o.bytes,
                verified,
            });
        }
    }
    match status.as_deref() {
        None => println!("not recorded: not a git repository"),
        Some(s) if !s.is_empty() => println!("not recorded: commit these changes first\n{s}"),
        _ if records.is_empty() => println!("nothing to record"),
        _ => {
            bench::record(year, &records)?;
            println!("recorded {} results, updated SCOREBOARD.md", records.len());
        }
    }
    Ok(())
}

/// Runs one part once, or for part 0 only reads the input. The standard CPU counts the
/// instructions of both and subtracts them.
fn count(days: &[Day], day: u8, part: &str) -> Result {
    let parts = find(days, day)?.parts;
    let input = read(&format!("inputs/{day:02}.txt"))?;
    match part {
        "0" => {}
        "1" => {
            parts[0](&input, false);
        }
        "2" => {
            parts[1](&input, false);
        }
        _ => return Err(format!("expected part 0, 1 or 2, got {part:?}")),
    }
    Ok(())
}

/// The CPU name that real-time results are grouped by.
fn machine() -> String {
    // shortcut: only macOS reports a CPU name this way, elsewhere results say "unknown";
    // read /proc/cpuinfo when benchmarking on Linux.
    Command::new("sysctl")
        .args(["-n", "machdep.cpu.brand_string"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "unknown".into())
}

fn find(days: &[Day], day: u8) -> Result<&Day> {
    days.iter().find(|d| d.number() == day).ok_or(format!(
        "day {day} is not set up: run `cargo aoc new {day}`"
    ))
}

fn verdict(answer: &str, known: Option<&String>) -> String {
    match known {
        None => String::new(),
        Some(k) if k == answer => "correct".into(),
        Some(k) => format!("WRONG, expected {k}"),
    }
}

fn load_answers() -> Result<Answers> {
    let text = match fs::read_to_string(ANSWERS) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Answers::new()),
        text => text.map_err(|e| format!("{ANSWERS}: {e}"))?,
    };
    text.lines()
        .skip(1)
        .map(|line| {
            let [day, part, answer] = line.split('\t').collect::<Vec<_>>()[..] else {
                return Err(format!("{ANSWERS}: bad line {line:?}"));
            };
            let key = day.parse().ok().zip(part.parse().ok());
            Ok((
                key.ok_or(format!("{ANSWERS}: bad line {line:?}"))?,
                answer.to_string(),
            ))
        })
        .collect()
}

fn save_answers(answers: &Answers) -> Result {
    let mut text = String::from("day\tpart\tanswer\n");
    for ((day, part), answer) in answers {
        text += &format!("{day}\t{part}\t{answer}\n");
    }
    write(ANSWERS, &text)
}

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .env("TZ", "UTC")
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

fn read(path: &str) -> Result<String> {
    fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

fn write(path: &str, text: &str) -> Result {
    if let Some(dir) = Path::new(path).parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::write(path, text).map_err(|e| format!("{path}: {e}"))
}
