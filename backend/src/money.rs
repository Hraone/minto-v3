//! Exact positive INR amounts represented as whole paise.
//!
//! The compatibility parser intentionally matches V2's float-then-round input
//! behavior. Stored and calculated amounts remain whole paise.

const MAX_AMOUNT_PAISE: u64 = 10_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AmountPaise(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParsedAmount {
    Missing,
    Paise(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmountParseError {
    InvalidNumber,
    Negative,
    Zero,
    AboveLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmountError {
    Zero,
    AboveLimit,
    ZeroShares,
}

/// Parses money like V2: strip commas, parse a binary float, check the raw
/// value, then round to two decimal places before converting to integer paise.
/// A tiny positive amount may therefore round to zero, matching V2's order of
/// validation. Callers may supply their own default when this returns Missing.
pub fn parse_v2_amount(
    raw: Option<&str>,
    allow_zero: bool,
) -> Result<ParsedAmount, AmountParseError> {
    let Some(raw) = raw else {
        return Ok(ParsedAmount::Missing);
    };
    let normalized = raw.trim().replace(',', "");
    if normalized.is_empty() {
        return Ok(ParsedAmount::Missing);
    }

    let value = normalized
        .parse::<f64>()
        .map_err(|_| AmountParseError::InvalidNumber)?;
    if !value.is_finite() {
        return Err(AmountParseError::InvalidNumber);
    }
    if value < 0.0 {
        return Err(AmountParseError::Negative);
    }
    if value > 100_000_000.0 {
        return Err(AmountParseError::AboveLimit);
    }
    if value == 0.0 && !allow_zero {
        return Err(AmountParseError::Zero);
    }
    if value == 0.0 {
        return Ok(ParsedAmount::Paise(0));
    }

    let rounded = format!("{value:.2}");
    let (rupees, paise) = rounded
        .split_once('.')
        .ok_or(AmountParseError::InvalidNumber)?;
    let rupees = rupees
        .parse::<u64>()
        .map_err(|_| AmountParseError::AboveLimit)?;
    let paise = paise
        .parse::<u64>()
        .map_err(|_| AmountParseError::InvalidNumber)?;
    let total_paise = rupees
        .checked_mul(100)
        .and_then(|amount| amount.checked_add(paise))
        .ok_or(AmountParseError::AboveLimit)?;

    Ok(ParsedAmount::Paise(total_paise))
}

impl AmountPaise {
    pub fn new(paise: u64) -> Result<Self, AmountError> {
        if paise == 0 {
            return Err(AmountError::Zero);
        }
        if paise > MAX_AMOUNT_PAISE {
            return Err(AmountError::AboveLimit);
        }
        Ok(Self(paise))
    }

    pub fn paise(self) -> u64 {
        self.0
    }

    pub fn format_rupees(self) -> String {
        format!("{}.{:02}", self.0 / 100, self.0 % 100)
    }

    /// Splits a positive amount by participant order. Any remainder paise go
    /// to the first participants, matching V2's equal trip split behavior.
    pub fn split_equally(self, participant_count: usize) -> Result<Vec<Self>, AmountError> {
        if participant_count == 0 {
            return Err(AmountError::ZeroShares);
        }

        let participant_count =
            u64::try_from(participant_count).map_err(|_| AmountError::ZeroShares)?;
        let base = self.0 / participant_count;
        let remainder = self.0 % participant_count;

        Ok((0..participant_count)
            .map(|index| Self(base + u64::from(index < remainder)))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::{AmountError, AmountPaise, AmountParseError, ParsedAmount, parse_v2_amount};

    #[test]
    fn validates_positive_amounts_within_the_v2_limit() {
        assert_eq!(AmountPaise::new(1).expect("one paise").paise(), 1);
        assert_eq!(
            AmountPaise::new(10_000_000_000).unwrap().paise(),
            10_000_000_000
        );
        assert_eq!(AmountPaise::new(0), Err(AmountError::Zero));
        assert_eq!(
            AmountPaise::new(10_000_000_001),
            Err(AmountError::AboveLimit)
        );
    }

    #[test]
    fn formats_rupees_without_floating_point() {
        assert_eq!(AmountPaise::new(1).unwrap().format_rupees(), "0.01");
        assert_eq!(AmountPaise::new(120).unwrap().format_rupees(), "1.20");
    }

    #[test]
    fn splits_evenly_and_allocates_remainder_in_participant_order() {
        let split = AmountPaise::new(1_001).unwrap().split_equally(3).unwrap();

        assert_eq!(
            split
                .iter()
                .map(|amount| amount.paise())
                .collect::<Vec<_>>(),
            vec![334, 334, 333]
        );
        assert_eq!(
            split.iter().map(|amount| amount.paise()).sum::<u64>(),
            1_001
        );
    }

    #[test]
    fn parses_inputs_with_v2_float_rounding_and_comma_rules() {
        assert_eq!(
            parse_v2_amount(Some("1,234.56"), false),
            Ok(ParsedAmount::Paise(123_456))
        );
        assert_eq!(
            parse_v2_amount(Some("2.675"), false),
            Ok(ParsedAmount::Paise(267))
        );
        assert_eq!(
            parse_v2_amount(Some("2.685"), false),
            Ok(ParsedAmount::Paise(269))
        );
        assert_eq!(
            parse_v2_amount(Some("1.005"), false),
            Ok(ParsedAmount::Paise(100))
        );
        assert_eq!(
            parse_v2_amount(Some("0.001"), false),
            Ok(ParsedAmount::Paise(0))
        );
    }

    #[test]
    fn preserves_v2_missing_zero_and_limit_validation_order() {
        assert_eq!(parse_v2_amount(None, false), Ok(ParsedAmount::Missing));
        assert_eq!(
            parse_v2_amount(Some("  "), false),
            Ok(ParsedAmount::Missing)
        );
        assert_eq!(
            parse_v2_amount(Some("0"), false),
            Err(AmountParseError::Zero)
        );
        assert_eq!(
            parse_v2_amount(Some("-1"), true),
            Err(AmountParseError::Negative)
        );
        assert_eq!(
            parse_v2_amount(Some("100000000.01"), false),
            Err(AmountParseError::AboveLimit)
        );
        assert_eq!(
            parse_v2_amount(Some("NaN"), false),
            Err(AmountParseError::InvalidNumber)
        );
        assert_eq!(
            parse_v2_amount(Some("abc"), false),
            Err(AmountParseError::InvalidNumber)
        );
        assert_eq!(parse_v2_amount(Some("0"), true), Ok(ParsedAmount::Paise(0)));
    }

    #[test]
    fn rejects_a_split_with_no_participants() {
        assert_eq!(
            AmountPaise::new(100).unwrap().split_equally(0),
            Err(AmountError::ZeroShares)
        );
    }
}
