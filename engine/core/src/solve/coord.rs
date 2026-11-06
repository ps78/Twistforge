//! Coordinates: permutations, orientations and choices of positions as dense integers.
//!
//! Table-driven solvers index their move and distance tables by these numbers, so they must be
//! exact bijections onto `0..size`. Everything here is small and allocation-free.

/// `n!` for `n ≤ 12`.
pub fn factorial(n: usize) -> u32 {
    (1..=n as u32).product()
}

/// The binomial coefficient `C(n, k)` for small `n`.
pub fn binomial(n: usize, k: usize) -> u32 {
    if k > n {
        return 0;
    }
    let k = k.min(n - k);
    let mut c: u64 = 1;
    for i in 0..k {
        c = c * (n - i) as u64 / (i + 1) as u64;
    }
    c as u32
}

/// The rank of a permutation of `0..n` (its Lehmer code read as a factorial-base number): the
/// identity is 0. `n ≤ 12`.
pub fn rank_permutation(p: &[u8]) -> u32 {
    let n = p.len();
    let mut rank = 0u32;
    for i in 0..n {
        let smaller_after = p[i + 1..].iter().filter(|&&x| x < p[i]).count() as u32;
        rank = rank * (n - i) as u32 + smaller_after;
    }
    rank
}

/// The permutation of `0..out.len()` with this rank.
pub fn unrank_permutation(mut rank: u32, out: &mut [u8]) {
    let n = out.len();
    let mut digits = [0u8; 16];
    for i in (0..n).rev() {
        let base = (n - i) as u32;
        digits[i] = (rank % base) as u8;
        rank /= base;
    }
    let mut unused: [u8; 16] = std::array::from_fn(|i| i as u8);
    let mut left = n;
    for i in 0..n {
        let d = digits[i] as usize;
        out[i] = unused[d];
        unused.copy_within(d + 1..left, d);
        left -= 1;
    }
}

/// The parity of a permutation: 0 even, 1 odd.
pub fn parity(p: &[u8]) -> u8 {
    let mut inversions = 0usize;
    for i in 0..p.len() {
        for j in i + 1..p.len() {
            if p[j] < p[i] {
                inversions += 1;
            }
        }
    }
    (inversions % 2) as u8
}

/// The rank of a set of positions among all sets of the same size from `0..n`, the set given as
/// a bitmask. The combinatorial number system: the empty set and `{0..k}` are 0.
pub fn rank_combination(mask: u32, n: usize) -> u32 {
    let mut rank = 0;
    let mut k = 0;
    for i in 0..n {
        if mask & (1 << i) != 0 {
            k += 1;
            rank += binomial(i, k);
        }
    }
    rank
}

/// The set of `k` positions from `0..n` with this rank, as a bitmask.
pub fn unrank_combination(mut rank: u32, n: usize, k: usize) -> u32 {
    let mut mask = 0;
    let mut k = k;
    for i in (0..n).rev() {
        if k == 0 {
            break;
        }
        let c = binomial(i, k);
        if rank >= c {
            rank -= c;
            mask |= 1 << i;
            k -= 1;
        }
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permutation_ranks_are_a_bijection() {
        let mut seen = vec![false; 720];
        let mut p = [0u8; 6];
        for r in 0..720 {
            unrank_permutation(r, &mut p);
            assert_eq!(rank_permutation(&p), r);
            seen[r as usize] = true;
        }
        assert!(seen.iter().all(|&s| s));
        unrank_permutation(0, &mut p);
        assert_eq!(p, [0, 1, 2, 3, 4, 5]);
        assert_eq!(parity(&[1, 0, 2]), 1);
        assert_eq!(parity(&[1, 2, 0]), 0);
    }

    #[test]
    fn combination_ranks_are_a_bijection() {
        assert_eq!(binomial(12, 4), 495);
        let mut seen = vec![false; 495];
        for r in 0..495 {
            let mask = unrank_combination(r, 12, 4);
            assert_eq!(mask.count_ones(), 4);
            assert_eq!(rank_combination(mask, 12), r);
            seen[r as usize] = true;
        }
        assert!(seen.iter().all(|&s| s));
        assert_eq!(rank_combination(0b1111, 12), 0);
    }
}
