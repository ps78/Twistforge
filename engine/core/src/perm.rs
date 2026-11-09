//! Permutations of `0..n`.
//!
//! A move of any puzzle is, at bottom, a permutation of its stickers, so this is the most basic
//! type the engine has. It is deliberately plain: an owned vector of images.

use std::fmt;

/// A permutation of the points `0..n`, stored as the image of each point.
///
/// `images[i]` is where point `i` goes. Composition follows the order moves are written in:
/// [`Permutation::then`] applies `self` first and `other` second, the way `R U` means "R, then U".
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Permutation {
    images: Vec<u32>,
}

/// Why a list of images is not a permutation.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PermutationError {
    /// An image is `>= n`, so it names a point that does not exist.
    OutOfRange {
        /// The position holding the bad image.
        index: usize,
        /// The image found there.
        image: u32,
    },
    /// Two points map to the same image, so the mapping is not one-to-one.
    Repeated {
        /// The image that appears twice.
        image: u32,
    },
}

/// Names the offending image, for error messages.
impl fmt::Display for PermutationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfRange { index, image } => {
                write!(f, "image {image} at position {index} is out of range")
            }
            Self::Repeated { image } => write!(f, "image {image} appears more than once"),
        }
    }
}

/// Lets a permutation error travel as a `dyn Error`.
impl std::error::Error for PermutationError {}

impl Permutation {
    /// The permutation that leaves all `n` points where they are.
    pub fn identity(n: usize) -> Self {
        Self {
            images: (0..n as u32).collect(),
        }
    }

    /// Checks that `images` is a bijection of `0..images.len()` and wraps it.
    ///
    /// Input from outside the engine (JSON from a bridge) always comes through here, so the rest
    /// of the engine can assume every permutation is valid.
    pub fn from_images(images: Vec<u32>) -> Result<Self, PermutationError> {
        let n = images.len();
        let mut seen = vec![false; n];
        for (index, &image) in images.iter().enumerate() {
            let slot = seen
                .get_mut(image as usize)
                .ok_or(PermutationError::OutOfRange { index, image })?;
            if *slot {
                return Err(PermutationError::Repeated { image });
            }
            *slot = true;
        }
        Ok(Self { images })
    }

    /// The number of points this permutation acts on.
    pub fn len(&self) -> usize {
        self.images.len()
    }

    /// Whether this permutation acts on no points at all.
    pub fn is_empty(&self) -> bool {
        self.images.is_empty()
    }

    /// The image of each point, in point order.
    pub fn images(&self) -> &[u32] {
        &self.images
    }

    /// Whether every point stays where it is.
    pub fn is_identity(&self) -> bool {
        self.images
            .iter()
            .enumerate()
            .all(|(i, &p)| p as usize == i)
    }

    /// `self` followed by `other`. Both must act on the same number of points.
    ///
    /// # Panics
    ///
    /// If the two permutations have different lengths: that is a bug in the caller, not bad input.
    pub fn then(&self, other: &Self) -> Self {
        assert_eq!(
            self.len(),
            other.len(),
            "composing permutations of different sizes"
        );
        Self {
            images: self
                .images
                .iter()
                .map(|&p| other.images[p as usize])
                .collect(),
        }
    }

    /// The permutation that undoes this one.
    pub fn inverse(&self) -> Self {
        let mut images = vec![0; self.len()];
        for (i, &p) in self.images.iter().enumerate() {
            images[p as usize] = i as u32;
        }
        Self { images }
    }

    /// The smallest `k > 0` with `self^k` the identity: the lcm of the cycle lengths.
    ///
    /// Used to check that a move has the order its axis says it has (`R⁴ = id`).
    pub fn order(&self) -> u64 {
        let mut seen = vec![false; self.len()];
        let mut order = 1u64;
        for start in 0..self.len() {
            if seen[start] {
                continue;
            }
            let mut length = 0u64;
            let mut point = start;
            while !seen[point] {
                seen[point] = true;
                point = self.images[point] as usize;
                length += 1;
            }
            order = lcm(order, length);
        }
        order
    }
}

/// Greatest common divisor, by Euclid's algorithm.
fn gcd(mut a: u64, mut b: u64) -> u64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

/// Least common multiple, dividing first so it overflows as late as possible.
fn lcm(a: u64, b: u64) -> u64 {
    a / gcd(a, b) * b
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a test permutation from its images, which must be valid.
    fn p(images: &[u32]) -> Permutation {
        Permutation::from_images(images.to_vec()).unwrap()
    }

    #[test]
    fn rejects_images_that_are_not_a_bijection() {
        assert_eq!(
            Permutation::from_images(vec![0, 3, 1]),
            Err(PermutationError::OutOfRange { index: 1, image: 3 })
        );
        assert_eq!(
            Permutation::from_images(vec![1, 1, 0]),
            Err(PermutationError::Repeated { image: 1 })
        );
    }

    #[test]
    fn then_applies_left_first() {
        // a: 0→1, b: 1→2; a then b sends 0 to 2.
        let a = p(&[1, 0, 2]);
        let b = p(&[0, 2, 1]);
        assert_eq!(a.then(&b).images(), &[2, 0, 1]);
    }

    #[test]
    fn inverse_undoes() {
        let a = p(&[3, 0, 4, 1, 2]);
        assert!(a.then(&a.inverse()).is_identity());
        assert!(a.inverse().then(&a).is_identity());
    }

    #[test]
    fn order_is_lcm_of_cycle_lengths() {
        assert_eq!(Permutation::identity(4).order(), 1);
        // A 2-cycle and a 3-cycle: order 6.
        assert_eq!(p(&[1, 0, 3, 4, 2]).order(), 6);
    }
}
