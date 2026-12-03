//! Exact positive INR amounts represented as whole paise.
//!
//! This type covers stored/calculated amounts. Input-string parsing remains
//! separate until V2's floating-point rounding behavior has a chosen V3 policy.

const MAX_AMOUNT_PAISE: u64 = 10_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AmountPaise(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmountError {
    Zero,
    AboveLimit,
    ZeroShares,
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
    use super::{AmountError, AmountPaise};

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
    fn rejects_a_split_with_no_participants() {
        assert_eq!(
            AmountPaise::new(100).unwrap().split_equally(0),
            Err(AmountError::ZeroShares)
        );
    }
}
