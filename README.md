# Advent of Code

Rust solutions plus a harness that fetches inputs, checks and submits answers, and benchmarks every part.

- `aoc-harness/`: the harness. No crate dependencies; needs `curl` and `git` on the PATH, and Docker for `cargo perf`.
- `aoc-2026/`: the solutions. Benchmark results are in `aoc-2026/SCOREBOARD.md`.

## Setup

```sh
cargo aoc login                  # or: cargo aoc login "Google Chrome"
```

This opens your default browser on the Advent of Code login page, using a throwaway profile. Once you log in, it saves the `session` cookie to `~/.adventofcode.session` and closes the window. It needs a Chromium-based browser, and you log in from scratch each time. Run it again when the cookie expires. Setting `AOC_SESSION` overrides the file.

## A day

```sh
cargo aoc new 9           # src/day09.rs, input, example and any answers you already earned
cargo test day09          # the example tests; type the expected answers into them
cargo aoc run 9           # both parts on your input, checked against answers.tsv
cargo aoc submit 9 1      # submit part 1; a correct answer is saved to answers.tsv
git commit -am "day 9"
cargo perf 9              # benchmark and record; leave out the day to run every day
git commit -am "bench day 9"
```

`cargo aoc run 9 --example` runs on the example instead. `cargo aoc new` never overwrites a file, so run it again to pick up answers you submitted in the browser.

## Benchmarks

`cargo perf` measures each part three ways:

- **Instructions:** counted by Valgrind's Callgrind on a standard CPU, the `linux/arm64` container in `aoc-harness/Dockerfile`. The count is the same on every machine that runs the container, so parts rank by it first. It is the part's run minus a run that only reads the input, so parsing inside the part counts. With threads, every thread's work is added up.
- **Time:** the median of repeated runs (about a second's worth, at least 3) of a release build on your machine. It breaks ranking ties, and it is the column that shows a speed-up from threads.
- **Peak heap:** the most heap the part held at once, tracked by a counting global allocator.

`SCOREBOARD.md` has a section per machine, named after its CPU. Each section shows the latest result for every part, and ranks every benchmarked commit of that part by instructions, then time.

- **Requirements:** Docker must be running, on an ARM machine such as an Apple Silicon Mac. The first run builds the container, which takes a few minutes.
- **Recording:** `cargo perf` records only when nothing but `results.tsv` and `SCOREBOARD.md` is uncommitted, and skips any part whose answer disagrees with `answers.tsv`.
- **Commits:** a result belongs to the last commit that changed that day's `src/dayNN.rs`. Benchmarking that commit again on the same machine replaces its numbers; `results.tsv` keeps every run.
- **Changing the Dockerfile:** a new Rust version, for example, changes every count, so benchmark older commits again before comparing them.

## Next year

Add an `aoc-2027` member with `src/main.rs` containing `aoc_harness::main!(2027;);`, then point the aliases in `.cargo/config.toml` at it.
