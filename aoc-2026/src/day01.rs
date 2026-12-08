pub fn part1(input: &str) -> u64 {
    // max 3 digits
    let counts = get_counts(input);

    let mut top = [(0u32, 0usize); 3]; // (count, id)

    for (i, &count) in counts.iter().enumerate() {
        if count > top[2].0 {
            top[2] = (count, i);
            top.sort_unstable_by(|a, b| b.cmp(a));
        }
    }

    (top[0].1 * top[1].1 * top[2].1) as u64
}

pub fn part2(input: &str) -> u64 {
    let counts = get_counts(input);

    let mut least = [(u32::MAX, 0usize); 3]; // (count, id)

    for (i, &count) in counts.iter().enumerate() {
        if count > 0 && count < least[2].0 {
            least[2] = (count, i);
            least.sort_unstable();
        }
    }

    (least[0].1 * least[1].1 * least[2].1) as u64
}

pub fn get_counts(input: &str) -> [u32; 1000] {
    let mut counts: [u32; 1000] = [0; 1000];

    let mut n = 0usize;

    for &b in input.as_bytes() {
        if b == b'\n' {
            counts[n] += 1;
            n = 0;
        } else {
            n = n * 10 + (b - b'0') as usize;
        }
    }
    if !input.ends_with('\n') {
        counts[n] += 1;
    }
    counts
}

#[cfg(test)]
mod tests {
    const EXAMPLE: &str = include_str!("../examples/01.txt");

    #[test]
    fn part1() {
        assert_eq!(super::part1(EXAMPLE), 186276);
    }

    #[test]
    fn part2() {
        assert_eq!(super::part2(EXAMPLE), 193050);
    }
}
