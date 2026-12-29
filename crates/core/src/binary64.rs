use std::fmt::{self, Write};

/// Representation identity for constants and flow facts. Source comparisons
/// use IEEE numeric comparison, which treats zeros and NaNs differently.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Binary64(u64);

impl Binary64 {
    pub fn new(value: f64) -> Self {
        Self(if value.is_nan() {
            f64::NAN.to_bits()
        } else {
            value.to_bits()
        })
    }

    pub fn get(self) -> f64 {
        f64::from_bits(self.0)
    }
}

impl fmt::Display for Binary64 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let value = self.get();
        if value.is_nan() {
            return f.write_str("NaN");
        }
        if value.is_sign_negative() {
            f.write_char('-')?;
        }
        if value.is_infinite() {
            return f.write_str("Infinity");
        }
        let mut buffer = zmij::Buffer::new();
        let shortest = buffer.format_finite(value.abs());
        let Some((mantissa, exponent)) = shortest.split_once('e') else {
            f.write_str(shortest)?;
            return if shortest.contains('.') {
                Ok(())
            } else {
                f.write_str(".0")
            };
        };
        // The decimal point follows one digit in normalized scientific notation.
        let digits = mantissa.replace('.', "");
        let point = 1 + exponent.parse::<i32>().expect("decimal exponent");
        if point <= 0 {
            f.write_str("0.")?;
            for _ in point..0 {
                f.write_char('0')?;
            }
            f.write_str(&digits)
        } else if point as usize >= digits.len() {
            f.write_str(&digits)?;
            for _ in digits.len()..point as usize {
                f.write_char('0')?;
            }
            f.write_str(".0")
        } else {
            let (whole, fraction) = digits.split_at(point as usize);
            write!(f, "{whole}.{fraction}")
        }
    }
}
