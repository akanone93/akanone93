// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Pages of lists: the size, the direction, and the token that says where the next one begins.

use kit_contract::Token;

use crate::{Fault, LedgerOrder};

/// Before every moment and after every moment that a row can have, in milliseconds.
pub(crate) const EARLIEST: i64 = 0;
pub(crate) const LATEST: i64 = 253_402_300_799_999;

/// What a caller asks for.
pub(crate) struct Page {
    size: usize,
    pub(crate) newest_first: bool,
}

impl Page {
    /// Refuses a size outside 1 to 100. Without a size a page has 20 entries.
    pub(crate) fn of(size: Option<u32>, order: Option<LedgerOrder>) -> Result<Self, Fault> {
        let size = usize::try_from(size.unwrap_or(20)).unwrap_or(usize::MAX);
        if !(1..=100).contains(&size) {
            return Err(Fault::invalid("page_size"));
        }
        let newest_first = match order.unwrap_or(LedgerOrder::NewestFirst) {
            LedgerOrder::NewestFirst => true,
            LedgerOrder::OldestFirst => false,
        };
        Ok(Self { size, newest_first })
    }

    /// One row more than the page, which tells whether there is a next page.
    pub(crate) fn limit(&self) -> i64 {
        i64::try_from(self.size.saturating_add(1)).unwrap_or(i64::MAX)
    }

    /// Cuts the rows to the page, and makes the token of the next one from its last row.
    pub(crate) fn cut<R>(
        &self,
        mut rows: Vec<R>,
        place: impl Fn(&R) -> String,
    ) -> Result<(Vec<R>, Option<Token>), Fault> {
        if rows.len() <= self.size {
            return Ok((rows, None));
        }
        rows.truncate(self.size);
        let token = rows.last().map(|row| Token::parse(&place(row)));
        let token = token
            .transpose()
            .map_err(|_| Fault::Damaged("page token"))?;
        Ok((rows, token))
    }
}

/// Reads the place that a token names, and refuses every text that this program does not write.
pub(crate) fn read_place<T>(
    token: Option<&Token>,
    read: impl FnOnce(&str) -> Option<T>,
    write: impl FnOnce(&T) -> String,
) -> Result<Option<T>, Fault> {
    let Some(token) = token else {
        return Ok(None);
    };
    match read(token.as_str()) {
        Some(place) if write(&place) == token.as_str() => Ok(Some(place)),
        _ => Err(Fault::invalid("page_token")),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests may stop")]

    use super::*;

    // Verifies: LED-052.
    #[test]
    fn a_page_has_1_to_100_entries_and_20_by_default() {
        for (size, limit) in [(None, Some(21)), (Some(1), Some(2)), (Some(100), Some(101))] {
            assert_eq!(Page::of(size, None).ok().map(|page| page.limit()), limit);
        }
        assert!(Page::of(Some(0), None).is_err());
        assert!(Page::of(Some(101), None).is_err());
        assert!(Page::of(None, None).unwrap().newest_first);
    }

    // Verifies: LED-052.
    #[test]
    fn the_token_comes_from_the_last_row_and_only_with_a_next_page() {
        let page = Page::of(Some(2), None).unwrap();
        let (rows, token) = page.cut(vec![1, 2, 3], ToString::to_string).unwrap();
        assert_eq!(
            (rows, token),
            (vec![1, 2], Some(Token::parse("2").unwrap()))
        );
        assert_eq!(page.cut(vec![1, 2], ToString::to_string).unwrap().1, None);
    }

    // Verifies: LED-052.
    #[test]
    fn a_token_of_another_form_is_refused() {
        let read = |text: &str| {
            let token = Token::parse(text).unwrap();
            read_place(
                Some(&token),
                |text| text.parse::<i64>().ok(),
                ToString::to_string,
            )
        };
        assert_eq!(read("12").unwrap(), Some(12));
        assert!(read("012").is_err());
        assert!(read("x").is_err());
    }
}
