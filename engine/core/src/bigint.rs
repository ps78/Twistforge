//! A small unsigned big integer, enough for group orders.
//!
//! A 10×10×10 has about 10³⁴⁸ states, far beyond `u128`. The engine only ever multiplies and
//! divides orders by small numbers (orbit lengths, factorials, powers of two) and prints them, so
//! this is a few dozen lines instead of a dependency.

use std::fmt;

/// Limbs are base 10⁹, so printing in decimal is direct.
const BASE: u64 = 1_000_000_000;

/// An unsigned integer of any size, as base-10⁹ limbs, least significant first, with no leading
/// zero limbs (zero is the empty list).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct BigUint {
    limbs: Vec<u32>,
}

impl BigUint {
    /// Zero.
    pub fn zero() -> Self {
        Self { limbs: Vec::new() }
    }

    /// One.
    pub fn one() -> Self {
        Self::from(1u64)
    }

    /// Whether this is zero.
    pub fn is_zero(&self) -> bool {
        self.limbs.is_empty()
    }

    /// `self * factor`.
    pub fn mul_small(&self, factor: u32) -> Self {
        let mut limbs = Vec::with_capacity(self.limbs.len() + 2);
        let mut carry = 0u64;
        for &limb in &self.limbs {
            let value = u64::from(limb) * u64::from(factor) + carry;
            limbs.push((value % BASE) as u32);
            carry = value / BASE;
        }
        while carry > 0 {
            limbs.push((carry % BASE) as u32);
            carry /= BASE;
        }
        let mut out = Self { limbs };
        out.trim();
        out
    }

    /// `self * other`.
    pub fn mul(&self, other: &Self) -> Self {
        let mut wide = vec![0u64; self.limbs.len() + other.limbs.len() + 1];
        for (i, &a) in self.limbs.iter().enumerate() {
            let mut carry = 0u64;
            for (j, &b) in other.limbs.iter().enumerate() {
                let value = wide[i + j] + u64::from(a) * u64::from(b) + carry;
                wide[i + j] = value % BASE;
                carry = value / BASE;
            }
            let mut k = i + other.limbs.len();
            while carry > 0 {
                let value = wide[k] + carry;
                wide[k] = value % BASE;
                carry = value / BASE;
                k += 1;
            }
        }
        let mut out = Self {
            limbs: wide.into_iter().map(|v| v as u32).collect(),
        };
        out.trim();
        out
    }

    /// `self ^ exponent`.
    pub fn pow(&self, exponent: u32) -> Self {
        (0..exponent).fold(Self::one(), |acc, _| acc.mul(self))
    }

    /// `n!`.
    pub fn factorial(n: u32) -> Self {
        (2..=n).fold(Self::one(), |acc, k| acc.mul_small(k))
    }

    /// The quotient and remainder of division by a small non-zero number.
    ///
    /// # Panics
    ///
    /// If `divisor` is zero.
    pub fn div_small(&self, divisor: u32) -> (Self, u32) {
        assert!(divisor != 0, "division by zero");
        let mut limbs = vec![0u32; self.limbs.len()];
        let mut remainder = 0u64;
        for i in (0..self.limbs.len()).rev() {
            let value = remainder * BASE + u64::from(self.limbs[i]);
            limbs[i] = (value / u64::from(divisor)) as u32;
            remainder = value % u64::from(divisor);
        }
        let mut out = Self { limbs };
        out.trim();
        (out, remainder as u32)
    }

    /// Drops leading zero limbs, so every value has one representation and zero has no limbs.
    fn trim(&mut self) {
        while self.limbs.last() == Some(&0) {
            self.limbs.pop();
        }
    }
}

/// Splits a machine integer into base-10⁹ limbs, least significant first.
impl From<u64> for BigUint {
    fn from(mut value: u64) -> Self {
        let mut limbs = Vec::new();
        while value > 0 {
            limbs.push((value % BASE) as u32);
            value /= BASE;
        }
        Self { limbs }
    }
}

/// Writes the number in decimal. The base is a power of ten, so each limb below the top one is
/// printed as nine zero-padded digits and no division is needed.
impl fmt::Display for BigUint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some((last, rest)) = self.limbs.split_last() else {
            return f.write_str("0");
        };
        write!(f, "{last}")?;
        for limb in rest.iter().rev() {
            write!(f, "{limb:09}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_in_decimal() {
        assert_eq!(BigUint::zero().to_string(), "0");
        assert_eq!(BigUint::from(1_000_000_007).to_string(), "1000000007");
        assert_eq!(
            BigUint::factorial(25).to_string(),
            "15511210043330985984000000"
        );
    }

    #[test]
    fn multiplies_and_divides() {
        let a = BigUint::factorial(30);
        let b = BigUint::factorial(20);
        let product = a.mul(&b);
        let (back, remainder) = (21..=30).fold((product.clone(), 0), |(acc, r), k| {
            let (q, rk) = acc.div_small(k);
            (q, r + rk)
        });
        assert_eq!(remainder, 0);
        assert_eq!(back, b.mul(&b));
        assert_eq!(
            BigUint::from(2).pow(100).to_string(),
            "1267650600228229401496703205376"
        );
        assert_eq!(BigUint::from(7).div_small(2), (BigUint::from(3), 1));
    }
}
