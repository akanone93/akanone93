// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The movement types between wallets (movement.md §15.1) as data that is checked: proof
//! classes and exit of proofs.md §13.2, the lines of the journal and the states.

use crate::counter::{CASH_IN, CASH_OUT, FLOAT_TRANSFER};
use ledger::LedgerSide::{self, Credit, Debit};

pub use crate::definition_check::load;

use crate::MovementProofClass::{self, Code, Company, Inbound, Mandate, Person, Rule};
use crate::MovementState;
use crate::definition_check::delivered;

/// Whose account a line of a journal stands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Party {
    /// The wallet that pays.
    Source,
    /// The wallet that receives.
    Destination,
    /// An account of the institution with this code.
    Institution,
}

/// The amount of a line, by the names of movement.md §4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Amount {
    /// `A`.
    Amount,
    /// What arrives.
    Received,
    /// What leaves the source.
    Total,
    /// `F`.
    Fee,
    /// `T`.
    Tax,
    /// `M`.
    Margin,
    /// `A - M`.
    AmountLessMargin,
    /// `D`, what the receiving side leaves to the institution.
    Discount,
    /// `A - D`.
    AmountLessDiscount,
    /// Any other sum of named amounts, each with how often it counts. Only the types of
    /// [`crate::designed`] have it.
    Sum(&'static [(&'static str, i64)]),
}

/// One line of a journal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Posting {
    /// Code of the chart of accounts.
    pub account: &'static str,
    /// Whose account.
    pub party: Party,
    /// Debit or credit.
    pub side: LedgerSide,
    /// Which amount.
    pub amount: Amount,
}

/// How a movement of a type runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Completed in the transaction that authorises it.
    Internal,
    /// Reserved first, completed by a second step.
    TwoStep,
    /// Reserved, sent to an external system and booked when it confirms.
    Outbound,
    /// An external system reports that money came in.
    Inbound,
    /// Only holds its items, which are movements of their own.
    Container,
}

/// Where the lines of a journal come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lines {
    /// They stand in the definition.
    Own,
    /// Each item has the journal of its own type.
    Items,
    /// The lines of the original with debit and credit changed over.
    Mirror,
    /// Two persons of the staff enter them, from permitted pairs.
    Entered,
}

/// One delivered movement type, or one of its ways where §15 gives it several journals.
#[derive(Clone, Copy, Debug)]
pub struct Definition {
    /// Code of the type.
    pub name: &'static str,
    /// The way, where the type has several journals; empty for the only one.
    pub way: &'static str,
    /// Version of this definition.
    pub version: u32,
    /// How it runs.
    pub flow: Flow,
    /// The permitted proof classes.
    pub proof: &'static [MovementProofClass],
    /// The way on which the money leaves the institution.
    pub exit: Option<&'static str>,
    /// Where the lines of the journal come from.
    pub lines: Lines,
    /// The journal of a completed movement.
    pub postings: &'static [Posting],
    /// The journal of the reservation of a two-step type that books it.
    pub reserve: &'static [Posting],
}

/// Cash that a machine gives for a code.
pub(crate) const CASH_BY_CODE: &str = "card_withdrawal";

pub(crate) const fn line(
    account: &'static str,
    party: Party,
    side: LedgerSide,
    amount: Amount,
) -> Posting {
    Posting {
        account,
        party,
        side,
        amount,
    }
}

const fn internal(
    name: &'static str,
    proof: &'static [MovementProofClass],
    postings: &'static [Posting],
) -> Definition {
    Definition {
        name,
        way: "",
        version: 1,
        flow: Flow::Internal,
        proof,
        exit: None,
        lines: Lines::Own,
        postings,
        reserve: &[],
    }
}

const INSTANT_IN: &[Posting] = &[
    line("1100", Institution, Debit, Amount::Amount),
    line("2000", Destination, Credit, Amount::Amount),
];
const REMIT_IN: &[Posting] = &[
    line("1120", Institution, Debit, Amount::Amount),
    line("2000", Destination, Credit, Amount::Amount),
];
const BANK_IN: &[Posting] = &[
    line("1200", Institution, Debit, Amount::Amount),
    line("2000", Destination, Credit, Amount::Amount),
];

/// Money received: booked with the statement of the connector that saw it.
const fn incoming(name: &'static str, postings: &'static [Posting]) -> Definition {
    internal(name, &[Inbound], postings)
}

/// The journal of money sent out, when the external system has confirmed it.
const SENT: &[Posting] = &[
    line("2000", Source, Debit, Amount::Total),
    line("2400", Institution, Credit, Amount::Amount),
    FEE,
    TAX,
];

/// The journal of a paid bill.
const BILL: &[Posting] = &[
    line("2000", Source, Debit, Amount::Total),
    line("2410", Institution, Credit, Amount::Amount),
    FEE,
    TAX,
];

/// The journal of airtime: the operator leaves the discount to the institution.
const AIRTIME: &[Posting] = &[
    line("2000", Source, Debit, Amount::Amount),
    line("2410", Institution, Credit, Amount::AmountLessDiscount),
    line("4000", Institution, Credit, Amount::Discount),
];

const fn outbound(
    name: &'static str,
    exit: &'static str,
    postings: &'static [Posting],
) -> Definition {
    Definition {
        name,
        way: "",
        version: 1,
        flow: Flow::Outbound,
        proof: &[Person, Company, Mandate],
        exit: Some(exit),
        lines: Lines::Own,
        postings,
        reserve: &[],
    }
}

use Amount as A;
use Party::{Destination, Institution, Source};

const FEE: Posting = line("4000", Institution, Credit, A::Fee);
const TAX: Posting = line("2500", Institution, Credit, A::Tax);

/// The delivered types of movement.md §15.
pub const DEFINITIONS: &[Definition] = &[
    outbound("bank_transfer_out", "bank", SENT),
    outbound("instant_out", "network", SENT),
    Definition {
        proof: &[Person, Company],
        ..outbound(
            "remit_out",
            "abroad",
            &[
                line("2000", Source, Debit, A::Total),
                line("1400", Institution, Credit, A::AmountLessMargin),
                line("4100", Institution, Credit, A::Margin),
                FEE,
                TAX,
                line("1400", Institution, Debit, A::Received),
                line("2420", Institution, Credit, A::Received),
            ],
        )
    },
    Definition {
        proof: &[Mandate],
        ..outbound("network_debit", "bank", SENT)
    },
    outbound("bill_payment", "biller", BILL),
    outbound("airtime_purchase", "biller", AIRTIME),
    outbound("prepaid_purchase", "biller", BILL),
    internal(
        "merchant_payment",
        &[Person, Company, Mandate, Code],
        &[
            line("2000", Source, Debit, A::Total),
            line("2200", Destination, Credit, A::Received),
            FEE,
            TAX,
        ],
    ),
    // Outbound, to the origin on another network, is not built; the table names its exit.
    Definition {
        exit: Some("network"),
        ..internal(
            "refund",
            &[Person, Company],
            &[
                line("2200", Source, Debit, A::Amount),
                line("2000", Destination, Credit, A::Amount),
            ],
        )
    },
    internal(
        "own_transfer",
        &[Person, Mandate],
        &[
            line("2000", Source, Debit, A::Amount),
            line("2000", Destination, Credit, A::Amount),
        ],
    ),
    internal(
        "savings_contribution",
        &[Person, Company, Mandate],
        &[
            line("2000", Source, Debit, A::Amount),
            line("2010", Destination, Credit, A::Amount),
        ],
    ),
    internal(
        "savings_withdrawal",
        &[Person, Mandate],
        &[
            line("2010", Source, Debit, A::Amount),
            line("2000", Destination, Credit, A::Amount),
        ],
    ),
    internal(
        "p2p_transfer",
        &[Person, Company, Mandate],
        &[
            line("2000", Source, Debit, A::Total),
            line("2000", Destination, Credit, A::Received),
            FEE,
            TAX,
        ],
    ),
    Definition {
        name: "claim_transfer",
        way: "",
        version: 1,
        flow: Flow::TwoStep,
        proof: &[Person],
        exit: None,
        lines: Lines::Own,
        postings: &[
            line("2050", Institution, Debit, A::Amount),
            line("2000", Destination, Credit, A::Amount),
        ],
        reserve: &[
            line("2000", Source, Debit, A::Total),
            line("2050", Institution, Credit, A::Amount),
            FEE,
            TAX,
        ],
    },
    incoming("instant_in", INSTANT_IN),
    incoming("remit_in", REMIT_IN),
    incoming("return", INSTANT_IN),
    // The wallet system starts the debit, or the bank sends the money on its own.
    Definition {
        proof: &[Person, Inbound],
        exit: Some("bank"),
        ..incoming("bank_transfer_in", BANK_IN)
    },
    internal(
        "fx_conversion",
        &[Person, Mandate],
        &[
            line("2000", Source, Debit, A::Amount),
            line("1400", Institution, Credit, A::AmountLessMargin),
            line("4100", Institution, Credit, A::Margin),
            line("1400", Institution, Debit, A::Received),
            line("2000", Destination, Credit, A::Received),
        ],
    ),
    internal(
        "partner_payment",
        &[Person, Mandate],
        &[
            line("2000", Source, Debit, A::Total),
            line("2420", Institution, Credit, A::Amount),
            FEE,
            TAX,
        ],
    ),
    // Cash from a machine with a code (CRD-080): the person confirms, and `cards` reports it.
    Definition {
        flow: Flow::TwoStep,
        exit: Some("card"),
        ..internal(
            CASH_BY_CODE,
            &[Person],
            &[
                line("2000", Source, Debit, A::Total),
                line("1110", Institution, Credit, A::Amount),
                FEE,
                TAX,
            ],
        )
    },
    // At the counter of an agent. No commission plan can be released yet, so none is booked:
    // with the first plan these get their next version, with the lines of `designed`.
    internal(
        CASH_IN,
        &[Person],
        &[
            line("2100", Source, Debit, A::Amount),
            line("2000", Destination, Credit, A::Amount),
        ],
    ),
    Definition {
        exit: Some("cash"),
        ..internal(
            CASH_OUT,
            &[Person],
            &[
                line("2000", Source, Debit, A::Total),
                line("2100", Destination, Credit, A::Amount),
                FEE,
                TAX,
            ],
        )
    },
    internal(
        FLOAT_TRANSFER,
        &[Person],
        &[
            line("2100", Source, Debit, A::Amount),
            line("2100", Destination, Credit, A::Amount),
        ],
    ),
    internal(
        "fee",
        &[Rule],
        &[line("2000", Source, Debit, A::Total), FEE, TAX],
    ),
    internal(
        "debt_recovery",
        &[Rule],
        &[
            line("2000", Source, Debit, A::Amount),
            line("1320", Institution, Credit, A::Amount),
        ],
    ),
    internal(
        "currency_replacement",
        &[Rule],
        &[
            line("2000", Source, Debit, A::Amount),
            line("1400", Institution, Credit, A::Amount),
            line("1400", Institution, Debit, A::Received),
            line("2000", Destination, Credit, A::Received),
        ],
    ),
    internal(
        "dormancy_transfer",
        &[Rule],
        &[
            line("2000", Source, Debit, A::Amount),
            line("2600", Institution, Credit, A::Amount),
        ],
    ),
];

impl Definition {
    /// Whether a movement of the type may have this proof class (MOV-110).
    #[must_use]
    pub fn permits(&self, class: MovementProofClass) -> bool {
        self.proof.contains(&class)
    }
}

/// The definition of a type, if it is delivered and passed its checks (MOV-070).
#[must_use]
pub fn definition(name: &str) -> Option<&'static Definition> {
    newest(delivered(), name)
}

/// The version of a definition that a quote was made with, also after a newer one (MOV-071).
pub(crate) fn definition_at(name: &str, version: u32) -> Option<&'static Definition> {
    at(delivered(), name, version)
}

fn newest<'d>(known: &'d [Definition], name: &str) -> Option<&'d Definition> {
    let named = known.iter().filter(|one| one.name == name);
    named.max_by_key(|one| one.version)
}

fn at<'d>(known: &'d [Definition], name: &str, version: u32) -> Option<&'d Definition> {
    let mut all = known.iter();
    all.find(|one| one.name == name && one.version == version)
}

impl Flow {
    /// The states that a movement of this flow can be in.
    #[must_use]
    pub const fn states(self) -> &'static [MovementState] {
        use MovementState as S;
        match self {
            Self::Outbound => &[
                S::Received,
                S::Checking,
                S::AwaitingApproval,
                S::Held,
                S::Authorised,
                S::Dispatched,
                S::Pending,
                S::Completed,
                S::Refused,
                S::Failed,
                S::Cancelled,
                S::Expired,
            ],
            Self::Internal | Self::Inbound => &[
                S::Received,
                S::Checking,
                S::AwaitingApproval,
                S::Held,
                S::Authorised,
                S::Completed,
                S::Refused,
                S::Failed,
                S::Cancelled,
                S::Expired,
            ],
            // The states of a container (movement.md §7).
            Self::Container => &[],
            Self::TwoStep => &[
                S::Received,
                S::Checking,
                S::AwaitingApproval,
                S::Held,
                S::Authorised,
                S::Completed,
                S::Refused,
                S::Cancelled,
                S::Expired,
            ],
        }
    }
}

#[cfg(test)]
mod versions {
    use super::{DEFINITIONS, Definition, at, newest};

    // Verifies: MOV-071.
    #[test]
    fn a_quoted_version_stays_after_a_newer_one() {
        let mut two: Vec<Definition> = DEFINITIONS.iter().take(1).copied().collect();
        let name = two.first().map_or("", |one| one.name);
        two.extend(two.clone().into_iter().map(|mut one| {
            one.version = 2;
            one
        }));
        assert_eq!(newest(&two, name).map(|one| one.version), Some(2));
        assert_eq!(at(&two, name, 1).map(|one| one.version), Some(1));
        assert!(at(&two, name, 3).is_none());
    }
}
