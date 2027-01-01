// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a program that pays for a person signs (PMT-101). The module that takes the order and
//! the engine that moves the money compare the same bytes, each for itself.

use kit_ids::{Instant, MandateId, MerchantId};
use kit_money::Money;

use crate::UuidText;

/// How long a signed order may count at most, in milliseconds: a day.
pub const LONGEST_ORDER: i64 = 86_400_000;

/// One payment of a program.
#[derive(Clone, Copy, Debug)]
pub struct ProgramOrder<'a> {
    /// The mandate of the program.
    pub mandate: MandateId,
    /// Who is paid.
    pub merchant: MerchantId,
    /// The amount.
    pub amount: Money,
    /// The number that the program has given the payment.
    pub order: &'a UuidText,
    /// After it the signature is void.
    pub until: Instant,
}

impl ProgramOrder<'_> {
    /// The text whose bytes the program signs, in the canonical form of a confirmed content.
    /// No value in it has a character that would have to be escaped.
    #[must_use]
    pub fn statement(&self) -> String {
        let (amount, currency) = (self.amount.to_decimal_text(), self.amount.currency());
        format!(
            "{{\"act\":\"program_payment\",\"ref\":\"{}\",\"rows\":[\
             {{\"key\":\"amount\",\"type\":\"amount\",\"value\":\"{amount} {}\"}},\
             {{\"key\":\"merchant\",\"type\":\"code\",\"value\":\"{}\"}},\
             {{\"key\":\"order\",\"type\":\"code\",\"value\":\"{}\"}}],\
             \"until\":\"{}\",\"v\":\"1\"}}",
            self.mandate,
            currency.code(),
            self.merchant,
            self.order.as_str(),
            self.until
        )
    }

    /// Whether the order counts at this moment: not ended, and no longer than a day ahead.
    #[must_use]
    pub fn counts(&self, now: Instant) -> bool {
        let left = self.until.unix_millis().checked_sub(now.unix_millis());
        left.is_some_and(|left| (1..=LONGEST_ORDER).contains(&left))
    }
}
