// Its own test binary, so the counting allocator is installed and no other test allocates meanwhile.

#[global_allocator]
static ALLOC: aoc_harness::alloc::Counting = aoc_harness::alloc::Counting;

#[test]
fn measures_answer_and_peak_heap_and_survives_panics() {
    let part = |input: &str| std::hint::black_box(vec![0u8; 1 << 20]).len() + input.len();
    let out = aoc_harness::measure("abc", part, false).unwrap();
    assert_eq!(out.answer, "1048579");
    assert!(
        (1 << 20..2 << 20).contains(&out.bytes),
        "peak {}",
        out.bytes
    );

    let unsolved = |_: &str| -> u64 { todo!() };
    assert!(aoc_harness::measure("abc", unsolved, false).is_none());
}
