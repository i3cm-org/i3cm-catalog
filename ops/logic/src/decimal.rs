//! Exact decimal numbers as the kernel writes them (strings), kept as integers of a fixed scale.

/// Digits after the point every number is kept with.
const SCALE: u32 = 6;
const ONE: i128 = 1_000_000;

/// A number with six digits after the point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Dec(i128);

impl Dec {
    pub const ZERO: Dec = Dec(0);

    /// Reads `12`, `-3.50`; none for anything else, for more than six digits after the point
    /// that are not zero, and for more than 12 before it.
    pub fn parse(text: &str) -> Option<Dec> {
        let (negative, digits) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
        let plain = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
        if whole.is_empty() || whole.len() > 12 || !plain(whole) || !plain(fraction) {
            return None;
        }
        let kept = fraction.trim_end_matches('0');
        if kept.len() > SCALE as usize {
            return None;
        }
        let mut n: i128 = whole.parse().ok()?;
        for i in 0..SCALE as usize {
            let digit = kept.as_bytes().get(i).map_or(0, |b| b - b'0');
            n = n * 10 + i128::from(digit);
        }
        Some(Dec(if negative { -n } else { n }))
    }

    /// The product, rounded half away from zero at the sixth digit.
    pub fn times(self, other: Dec) -> Dec {
        Dec(div_round(self.0 * other.0, ONE))
    }

    /// Whole cents, rounded half away from zero.
    pub fn cents(self) -> i128 {
        div_round(self.0, ONE / 100)
    }
}

fn div_round(n: i128, d: i128) -> i128 {
    let half = if n < 0 { -d / 2 } else { d / 2 };
    (n + half) / d
}

/// Cents as an amount with two digits.
pub fn cents_text(cents: i128) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let c = cents.abs();
    format!("{sign}{}.{:02}", c / 100, c % 100)
}

/// Splits `total` cents in proportion to `weights`; the parts add up to exactly `total`. Cents left
/// over go to the largest remainders, the first of equals. None when every weight is zero but the
/// total is not, when a number is negative, or when the numbers are too large.
pub fn split(total: i128, weights: &[Dec]) -> Option<Vec<i128>> {
    if total < 0 || weights.iter().any(|w| *w < Dec::ZERO) {
        return None;
    }
    let sum: i128 = weights.iter().map(|w| w.0).sum();
    if sum == 0 {
        return (total == 0).then(|| vec![0; weights.len()]);
    }
    let products: Vec<i128> = weights
        .iter()
        .map(|w| total.checked_mul(w.0))
        .collect::<Option<_>>()?;
    let mut parts: Vec<i128> = products.iter().map(|p| p / sum).collect();
    let mut order: Vec<usize> = (0..weights.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(products[i] % sum));
    let rest = total - parts.iter().sum::<i128>();
    for &i in order.iter().take(rest as usize) {
        parts[i] += 1;
    }
    Some(parts)
}
