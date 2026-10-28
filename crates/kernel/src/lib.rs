//! IdeaPot kernel — deterministic primitives, zero internal deps.
//!
//! Re-exports foundational types used across every layer and hosts the frozen
//! canonical codec plus per-stream event hash-chain primitives.

pub mod blob;
pub mod canonical;
pub mod epistemic;
pub mod hashchain;

pub use epistemic::EpistemicTier;

pub use rust_decimal::Decimal;
pub use sha2;
pub use uuid::Uuid;

/// Global ledger position; zero denotes the point before the first event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LedgerPosition(pub u64);

impl LedgerPosition {
    pub const ZERO: Self = Self(0);

    pub const fn get(self) -> u64 {
        self.0
    }
}

impl From<u64> for LedgerPosition {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl TryFrom<i64> for LedgerPosition {
    type Error = core::num::TryFromIntError;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        u64::try_from(value).map(Self)
    }
}

impl TryFrom<LedgerPosition> for i64 {
    type Error = core::num::TryFromIntError;

    fn try_from(value: LedgerPosition) -> Result<Self, Self::Error> {
        Self::try_from(value.0)
    }
}

impl core::fmt::Display for LedgerPosition {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::LedgerPosition;

    #[test]
    fn ledger_positions_preserve_unsigned_order_and_checked_database_bounds() {
        assert_eq!(LedgerPosition::ZERO.get(), 0);
        assert_eq!(LedgerPosition::from(7).get(), 7);
        assert!(LedgerPosition::from(7) > LedgerPosition::ZERO);
        assert_eq!(LedgerPosition::try_from(7_i64), Ok(LedgerPosition(7)));
        assert!(LedgerPosition::try_from(-1_i64).is_err());
        assert_eq!(i64::try_from(LedgerPosition(i64::MAX as u64)), Ok(i64::MAX));
        assert!(i64::try_from(LedgerPosition(u64::MAX)).is_err());
    }
}
