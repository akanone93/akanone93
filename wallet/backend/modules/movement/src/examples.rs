// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! One worked example for each delivered type (movement.md §4): the amounts in minor units and
//! every line of the journals that they give.

use ledger::LedgerSide::{self, Credit, Debit};

/// Account, side and amount of one line.
pub(crate) type Line = (&'static str, LedgerSide, i64);

/// The worked example of one version of a type.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Example {
    /// The type.
    pub(crate) of: &'static str,
    /// The way of the type.
    pub(crate) way: &'static str,
    /// The version of its definition.
    pub(crate) version: u32,
    /// The amounts by name.
    pub(crate) amounts: &'static [(&'static str, i64)],
    /// The journal of the completed movement.
    pub(crate) journal: &'static [Line],
    /// The journal of its reservation.
    pub(crate) reserve: &'static [Line],
}

pub(crate) const EXAMPLES: &[Example] = &[
    Example {
        of: "bank_transfer_out",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000), ("fee", 500), ("tax", 75)],
        journal: &[
            ("2000", Debit, 100_575),
            ("2400", Credit, 100_000),
            ("4000", Credit, 500),
            ("2500", Credit, 75),
        ],
        reserve: &[],
    },
    Example {
        of: "instant_out",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000), ("fee", 500), ("tax", 75)],
        journal: &[
            ("2000", Debit, 100_575),
            ("2400", Credit, 100_000),
            ("4000", Credit, 500),
            ("2500", Credit, 75),
        ],
        reserve: &[],
    },
    Example {
        of: "remit_out",
        way: "",
        version: 1,
        amounts: &[
            ("amount", 100_000),
            ("fee", 500),
            ("tax", 75),
            ("margin", 300),
            ("received", 1_750),
        ],
        journal: &[
            ("2000", Debit, 100_575),
            ("1400", Credit, 99_700),
            ("4100", Credit, 300),
            ("4000", Credit, 500),
            ("2500", Credit, 75),
            ("1400", Debit, 1_750),
            ("2420", Credit, 1_750),
        ],
        reserve: &[],
    },
    Example {
        of: "network_debit",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000), ("fee", 500), ("tax", 75)],
        journal: &[
            ("2000", Debit, 100_575),
            ("2400", Credit, 100_000),
            ("4000", Credit, 500),
            ("2500", Credit, 75),
        ],
        reserve: &[],
    },
    Example {
        of: "bill_payment",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000), ("fee", 500), ("tax", 75)],
        journal: &[
            ("2000", Debit, 100_575),
            ("2410", Credit, 100_000),
            ("4000", Credit, 500),
            ("2500", Credit, 75),
        ],
        reserve: &[],
    },
    Example {
        of: "airtime_purchase",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000), ("discount", 2_000)],
        journal: &[
            ("2000", Debit, 100_000),
            ("2410", Credit, 98_000),
            ("4000", Credit, 2_000),
        ],
        reserve: &[],
    },
    Example {
        of: "prepaid_purchase",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000), ("fee", 500), ("tax", 75)],
        journal: &[
            ("2000", Debit, 100_575),
            ("2410", Credit, 100_000),
            ("4000", Credit, 500),
            ("2500", Credit, 75),
        ],
        reserve: &[],
    },
    Example {
        of: "merchant_payment",
        way: "",
        version: 1,
        amounts: &[
            ("amount", 100_000),
            ("fee", 500),
            ("tax", 75),
            ("received", 100_000),
        ],
        journal: &[
            ("2000", Debit, 100_575),
            ("2200", Credit, 100_000),
            ("4000", Credit, 500),
            ("2500", Credit, 75),
        ],
        reserve: &[],
    },
    Example {
        of: "refund",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000)],
        journal: &[("2200", Debit, 100_000), ("2000", Credit, 100_000)],
        reserve: &[],
    },
    Example {
        of: "own_transfer",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000)],
        journal: &[("2000", Debit, 100_000), ("2000", Credit, 100_000)],
        reserve: &[],
    },
    Example {
        of: "savings_contribution",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000)],
        journal: &[("2000", Debit, 100_000), ("2010", Credit, 100_000)],
        reserve: &[],
    },
    Example {
        of: "savings_withdrawal",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000)],
        journal: &[("2010", Debit, 100_000), ("2000", Credit, 100_000)],
        reserve: &[],
    },
    Example {
        of: "p2p_transfer",
        way: "",
        version: 1,
        amounts: &[
            ("amount", 100_000),
            ("fee", 500),
            ("tax", 75),
            ("received", 100_000),
        ],
        journal: &[
            ("2000", Debit, 100_575),
            ("2000", Credit, 100_000),
            ("4000", Credit, 500),
            ("2500", Credit, 75),
        ],
        reserve: &[],
    },
    Example {
        of: "claim_transfer",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000), ("fee", 500), ("tax", 75)],
        journal: &[("2050", Debit, 100_000), ("2000", Credit, 100_000)],
        reserve: &[
            ("2000", Debit, 100_575),
            ("2050", Credit, 100_000),
            ("4000", Credit, 500),
            ("2500", Credit, 75),
        ],
    },
    Example {
        of: "instant_in",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000)],
        journal: &[("1100", Debit, 100_000), ("2000", Credit, 100_000)],
        reserve: &[],
    },
    Example {
        of: "remit_in",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000)],
        journal: &[("1120", Debit, 100_000), ("2000", Credit, 100_000)],
        reserve: &[],
    },
    Example {
        of: "return",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000)],
        journal: &[("1100", Debit, 100_000), ("2000", Credit, 100_000)],
        reserve: &[],
    },
    Example {
        of: "bank_transfer_in",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000)],
        journal: &[("1200", Debit, 100_000), ("2000", Credit, 100_000)],
        reserve: &[],
    },
    Example {
        of: "fx_conversion",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000), ("margin", 300), ("received", 1_750)],
        journal: &[
            ("2000", Debit, 100_000),
            ("1400", Credit, 99_700),
            ("4100", Credit, 300),
            ("1400", Debit, 1_750),
            ("2000", Credit, 1_750),
        ],
        reserve: &[],
    },
    Example {
        of: "partner_payment",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000), ("fee", 500), ("tax", 75)],
        journal: &[
            ("2000", Debit, 100_575),
            ("2420", Credit, 100_000),
            ("4000", Credit, 500),
            ("2500", Credit, 75),
        ],
        reserve: &[],
    },
    Example {
        of: "card_withdrawal",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000), ("fee", 500), ("tax", 75)],
        journal: &[
            ("2000", Debit, 100_575),
            ("1110", Credit, 100_000),
            ("4000", Credit, 500),
            ("2500", Credit, 75),
        ],
        reserve: &[],
    },
    Example {
        of: "cash_in",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000)],
        journal: &[("2100", Debit, 100_000), ("2000", Credit, 100_000)],
        reserve: &[],
    },
    Example {
        of: "cash_out",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000), ("fee", 500), ("tax", 75)],
        journal: &[
            ("2000", Debit, 100_575),
            ("2100", Credit, 100_000),
            ("4000", Credit, 500),
            ("2500", Credit, 75),
        ],
        reserve: &[],
    },
    Example {
        of: "float_transfer",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000)],
        journal: &[("2100", Debit, 100_000), ("2100", Credit, 100_000)],
        reserve: &[],
    },
    // Of a fee there is no amount beside the fee and its tax.
    Example {
        of: "fee",
        way: "",
        version: 1,
        amounts: &[("fee", 500), ("tax", 75)],
        journal: &[
            ("2000", Debit, 575),
            ("4000", Credit, 500),
            ("2500", Credit, 75),
        ],
        reserve: &[],
    },
    Example {
        of: "debt_recovery",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000)],
        journal: &[("2000", Debit, 100_000), ("1320", Credit, 100_000)],
        reserve: &[],
    },
    Example {
        of: "currency_replacement",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000), ("received", 1_750)],
        journal: &[
            ("2000", Debit, 100_000),
            ("1400", Credit, 100_000),
            ("1400", Debit, 1_750),
            ("2000", Credit, 1_750),
        ],
        reserve: &[],
    },
    Example {
        of: "dormancy_transfer",
        way: "",
        version: 1,
        amounts: &[("amount", 100_000)],
        journal: &[("2000", Debit, 100_000), ("2600", Credit, 100_000)],
        reserve: &[],
    },
];
