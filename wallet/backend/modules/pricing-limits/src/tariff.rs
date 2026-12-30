// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Values of charges and commission: fixed amounts, shares, and bands with either.

use kit_money::{Currency, Money, MoneyError, Ppm};

/// How a charge or a commission follows from an amount. All amounts are in the smallest unit of
/// the currency of the rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tariff {
    /// How the value is found.
    pub kind: TariffKind,
    /// The value is never below this.
    pub minimum: Option<i64>,
    /// The value is never above this.
    pub maximum: Option<i64>,
}

/// The kinds of values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TariffKind {
    /// Always the same amount.
    Fixed(i64),
    /// A share of the amount.
    Share(Ppm),
    /// The value of the band in which the amount lies, for the whole amount.
    Bands(Vec<Band>),
}

/// The amounts from `from` to `to`, both included, and their value. The last band can be open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Band {
    /// The smallest amount of the band.
    pub from: i64,
    /// The largest amount of the band.
    pub to: Option<i64>,
    /// The value.
    pub value: BandValue,
}

/// The value of a band.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandValue {
    /// A fixed amount.
    Fixed(i64),
    /// A share of the whole amount.
    Share(Ppm),
}

/// A range of amounts in which a tariff follows one simple rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Piece {
    pub(crate) from: i64,
    pub(crate) to: i64,
    pub(crate) value: BandValue,
}

/// Why a tariff has no pieces for a range.
pub(crate) enum NoPieces {
    /// An amount without exactly one band.
    At(i64),
    /// A value that is not possible.
    Value,
    Range(MoneyError),
}

impl From<MoneyError> for NoPieces {
    fn from(error: MoneyError) -> Self {
        Self::Range(error)
    }
}

impl Tariff {
    /// A fixed amount.
    #[must_use]
    pub const fn fixed(units: i64) -> Self {
        Self {
            kind: TariffKind::Fixed(units),
            minimum: None,
            maximum: None,
        }
    }

    /// A share of the amount.
    #[must_use]
    pub const fn share(share: Ppm) -> Self {
        Self {
            kind: TariffKind::Share(share),
            minimum: None,
            maximum: None,
        }
    }

    /// The value for an amount, rounded half to even once.
    ///
    /// # Errors
    /// `OutOfRange` for an amount in no band, `Overflow` for a value that is too large.
    pub fn value(&self, amount: Money) -> Result<Money, MoneyError> {
        let units = amount.minor_units();
        let value = match &self.kind {
            TariffKind::Fixed(units) => BandValue::Fixed(*units),
            TariffKind::Share(share) => BandValue::Share(*share),
            TariffKind::Bands(bands) => bands
                .iter()
                .find(|band| band.from <= units && band.to.is_none_or(|to| units <= to))
                .map(|band| band.value)
                .ok_or(MoneyError::OutOfRange)?,
        };
        let raw = match value {
            BandValue::Fixed(units) => units,
            BandValue::Share(share) => amount.percentage(share)?.minor_units(),
        };
        let raised = self.minimum.map_or(raw, |minimum| raw.max(minimum));
        let units = self.maximum.map_or(raised, |maximum| raised.min(maximum));
        Ok(Money::new(amount.currency(), units))
    }

    fn is_possible(&self) -> bool {
        let good = |value: &BandValue| !matches!(value, BandValue::Fixed(units) if *units < 0);
        let values = match &self.kind {
            TariffKind::Fixed(units) => *units >= 0,
            TariffKind::Share(_) => true,
            TariffKind::Bands(bands) => {
                bands.iter().all(|band| band.from >= 0 && good(&band.value))
            }
        };
        values
            && self.minimum.is_none_or(|minimum| minimum >= 0)
            && self
                .maximum
                .is_none_or(|maximum| maximum >= self.minimum.unwrap_or(0))
    }

    /// Cuts the range where the rule of the tariff changes. The pieces follow each other without
    /// a gap; a range that the bands do not fill exactly once is refused with an amount in it.
    pub(crate) fn pieces(
        &self,
        currency: Currency,
        (from, to): (i64, i64),
    ) -> Result<Vec<Piece>, NoPieces> {
        if !self.is_possible() {
            return Err(NoPieces::Value);
        }
        let whole = |value| vec![Piece { from, to, value }];
        let raw = match &self.kind {
            TariffKind::Fixed(units) => whole(BandValue::Fixed(*units)),
            TariffKind::Share(share) => whole(BandValue::Share(*share)),
            TariffKind::Bands(bands) => banded(bands, (from, to)).map_err(NoPieces::At)?,
        };
        let mut pieces = Vec::new();
        for piece in raw {
            self.bounded(currency, piece, &mut pieces)?;
        }
        Ok(pieces)
    }

    /// Cuts a piece where its share passes the minimum or the maximum.
    fn bounded(
        &self,
        currency: Currency,
        piece: Piece,
        pieces: &mut Vec<Piece>,
    ) -> Result<(), MoneyError> {
        let (low, high) = (self.minimum.unwrap_or(0), self.maximum.unwrap_or(i64::MAX));
        let share = match piece.value {
            BandValue::Fixed(units) => {
                let value = BandValue::Fixed(units.max(low).min(high));
                pieces.push(Piece { value, ..piece });
                return Ok(());
            }
            BandValue::Share(share) => share,
        };
        let above = |limit: i64| {
            first_where(piece.from, piece.to, |units| {
                Ok(Money::new(currency, units).percentage(share)?.minor_units() > limit)
            })
        };
        let minimum_ends = match low.checked_sub(1).filter(|below| *below >= 0) {
            Some(below) => above(below)?,
            None => Some(piece.from),
        };
        let maximum_begins = if high == i64::MAX { None } else { above(high)? };
        let parts = [
            (
                Some(piece.from),
                minimum_ends,
                BandValue::Fixed(low.min(high)),
            ),
            (minimum_ends, maximum_begins, piece.value),
            (maximum_begins, None, BandValue::Fixed(high)),
        ];
        for (begins, ends, value) in parts {
            let Some(from) = begins else { continue };
            let to = ends.map_or(Some(piece.to), |next| next.checked_sub(1));
            if let Some(to) = to.filter(|to| from <= *to) {
                pieces.push(Piece { from, to, value });
            }
        }
        Ok(())
    }
}

/// The first number of the range for which the test holds. Once it holds, it holds for all
/// larger ones.
fn first_where(
    from: i64,
    to: i64,
    test: impl Fn(i64) -> Result<bool, MoneyError>,
) -> Result<Option<i64>, MoneyError> {
    if !test(to)? {
        return Ok(None);
    }
    let (mut low, mut high) = (from, to);
    while low < high {
        let middle = low.midpoint(high);
        if test(middle)? {
            high = middle;
        } else {
            low = middle.checked_add(1).ok_or(MoneyError::Overflow)?;
        }
    }
    Ok(Some(low))
}

/// The bands that lie in the range, or an amount that lies in none or in two.
fn banded(bands: &[Band], (from, to): (i64, i64)) -> Result<Vec<Piece>, i64> {
    let mut sorted: Vec<&Band> = bands.iter().collect();
    sorted.sort_by_key(|band| band.from);
    let mut pieces = Vec::new();
    let mut before = None;
    // The first amount that has no band yet, until the range is full.
    let mut open = Some(from);
    for band in sorted {
        let end = band.to.unwrap_or(i64::MAX);
        if end < band.from || before.is_some_and(|before| before >= band.from) {
            return Err(band.from);
        }
        before = Some(end);
        let Some(start) = open.filter(|start| *start <= end) else {
            continue;
        };
        if band.from > start {
            return Err(start.midpoint(band.from.saturating_sub(1).min(to)));
        }
        pieces.push(Piece {
            from: start,
            to: end.min(to),
            value: band.value,
        });
        open = end.checked_add(1).filter(|next| *next <= to);
    }
    open.map_or(Ok(pieces), |start| Err(start.midpoint(to)))
}
