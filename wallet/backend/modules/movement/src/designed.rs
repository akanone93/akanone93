// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The movement types of movement.md §15 that no build starts yet, and the further ways of
//! those it starts: each checked like a delivered one, with its worked example. The engine
//! looks them up nowhere, so that a request or a configuration that names one is refused; the
//! module that brings the flow moves its type to [`crate::definitions`].

use ledger::LedgerSide::{Credit, Debit};

use crate::MovementError;
use crate::MovementProofClass::{
    self, Card, Code, Company, Inbound, Mandate, Origin, Person, Rule, Staff,
};
use crate::definition_check::check;
use crate::definitions::Party::{Destination as To, Institution as Own, Source as From};
use crate::definitions::{Amount as A, Definition, Flow, Lines, Posting, line};
use crate::examples::{Example, Line};

/// A definition together with its worked example.
#[derive(Clone, Copy, Debug)]
pub struct Designed {
    /// The definition.
    pub definition: Definition,
    amounts: &'static [(&'static str, i64)],
    journal: &'static [Line],
}

impl Designed {
    /// Checks the definition with its example, as a delivered one is checked.
    ///
    /// # Errors
    /// `DefinitionInvalid`, as [`crate::definitions::load`] says.
    pub fn load(&self) -> Result<(), MovementError> {
        check(
            &self.definition,
            &[Example {
                of: self.definition.name,
                way: self.definition.way,
                version: self.definition.version,
                amounts: self.amounts,
                journal: self.journal,
                reserve: &[],
            }],
        )
    }

    /// Account, side and amount of every line of the worked example.
    #[must_use]
    pub const fn example(&self) -> &'static [Line] {
        self.journal
    }

    const fn exit(mut self, exit: &'static str) -> Self {
        self.definition.exit = Some(exit);
        self
    }

    const fn lines(mut self, lines: Lines) -> Self {
        self.definition.lines = lines;
        self
    }
}

type Proof = &'static [MovementProofClass];
type Amounts = &'static [(&'static str, i64)];

const fn designed(
    (name, way): (&'static str, &'static str),
    (flow, proof): (Flow, Proof),
    postings: &'static [Posting],
    amounts: Amounts,
    journal: &'static [Line],
) -> Designed {
    Designed {
        definition: Definition {
            name,
            way,
            version: 1,
            flow,
            proof,
            exit: None,
            lines: Lines::Own,
            postings,
            reserve: &[],
        },
        amounts,
        journal,
    }
}

const ONE: Amounts = &[("amount", 100_000)];
const CHARGED: Amounts = &[("amount", 100_000), ("fee", 500), ("tax", 75)];

/// A type of one amount that goes from one account to another.
macro_rules! moves {
    ($name:literal, $way:literal, $flow:expr, $proof:expr,
     $debit:literal $from:ident => $credit:literal $to:ident) => {
        designed(
            ($name, $way),
            ($flow, $proof),
            &[
                line($debit, $from, Debit, A::Amount),
                line($credit, $to, Credit, A::Amount),
            ],
            ONE,
            &[($debit, Debit, 100_000), ($credit, Credit, 100_000)],
        )
    };
}

/// A type whose source pays the charges on top of the amount.
macro_rules! charged {
    ($name:literal, $flow:expr, $proof:expr,
     $debit:literal $from:ident => $credit:literal $to:ident) => {
        charged!($name, "", $flow, $proof, $debit $from => $credit $to)
    };
    ($name:literal, $way:literal, $flow:expr, $proof:expr,
     $debit:literal $from:ident => $credit:literal $to:ident) => {
        designed(
            ($name, $way),
            ($flow, $proof),
            &[
                line($debit, $from, Debit, A::Total),
                line($credit, $to, Credit, A::Amount),
                FEE,
                TAX,
            ],
            CHARGED,
            &[
                ($debit, Debit, 100_575),
                ($credit, Credit, 100_000),
                ("4000", Credit, 500),
                ("2500", Credit, 75),
            ],
        )
    };
}

/// A type whose receiver pays the charges out of the amount.
macro_rules! deducted {
    ($name:literal, $way:literal, $flow:expr, $proof:expr,
     $debit:literal $from:ident => $credit:literal $to:ident) => {
        designed(
            ($name, $way),
            ($flow, $proof),
            &[
                line($debit, $from, Debit, A::Amount),
                line($credit, $to, Credit, LESS_CHARGES),
                FEE,
                TAX,
            ],
            CHARGED,
            &[
                ($debit, Debit, 100_000),
                ($credit, Credit, 99_425),
                ("4000", Credit, 500),
                ("2500", Credit, 75),
            ],
        )
    };
}

// Below the macros, which it uses.
mod products;

const FEE: Posting = line("4000", Own, Credit, A::Fee);
const TAX: Posting = line("2500", Own, Credit, A::Tax);
const LESS_CHARGES: A = A::Sum(&[("amount", 1), ("fee", -1), ("tax", -1)]);
const CHARGES: A = A::Sum(&[("fee", 1), ("tax", 1)]);

/// `C`, `W` and `C - W` of a commission line.
const COMMISSION: Posting = line("5000", Own, Debit, A::Sum(&[("commission", 1)]));
const WITHHELD: Posting = line("2500", Own, Credit, A::Sum(&[("tax.withheld", 1)]));
const EARNED: A = A::Sum(&[("commission", 1), ("tax.withheld", -1)]);

const RULE: Proof = &[Rule];
const STAFF: Proof = &[Staff];
const IN: Proof = &[Inbound];
const ANY: Proof = &[Person, Company, Mandate];

use Flow::{Container, Inbound as FromOutside, Internal, Outbound, TwoStep};

/// Every type and way of movement.md §15 that is not started by this build, by its section.
pub const DESIGNED: &[&[Designed]] = &[
    OTHER_INSTITUTIONS,
    CASH,
    SHOPS,
    CARDS,
    products::LOANS,
    products::SAVINGS,
    INSTITUTION,
];

const OTHER_INSTITUTIONS: &[Designed] = &[
    moves!("dormancy_transfer", "back", Internal, RULE, "2600" Own => "2000" To),
    moves!("bank_transfer_in", "settled", FromOutside, &[Person, Inbound], "1000" Own => "1200" Own)
        .exit("bank"),
    // The core moves the amount itself. It takes the charges from the bank account too, so
    // that they are in transit until its statement shows them.
    designed(
        ("account_transfer", ""),
        (Outbound, ANY),
        &[line("1200", Own, Debit, CHARGES), FEE, TAX],
        &[("fee", 500), ("tax", 75)],
        &[
            ("1200", Debit, 575),
            ("4000", Credit, 500),
            ("2500", Credit, 75),
        ],
    )
    .exit("bank"),
    moves!("debit_collect", "not_final", FromOutside, IN, "1100" Own => "2210" To),
    deducted!("debit_collect", "final_merchant", FromOutside, IN, "2210" To => "2200" To),
    moves!("debit_collect", "final_company", FromOutside, IN, "2210" To => "2300" To),
    moves!("return", "not_taken", FromOutside, IN, "2400" Own => "2000" To),
];

const CASH: &[Designed] = &[
    designed(
        ("cash_in", ""),
        (Internal, &[Person]),
        &[
            line("2100", From, Debit, A::Amount),
            line("2000", To, Credit, A::Amount),
            COMMISSION,
            line("2110", From, Credit, EARNED),
            WITHHELD,
        ],
        &[
            ("amount", 100_000),
            ("commission", 400),
            ("tax.withheld", 40),
        ],
        &[
            ("2100", Debit, 100_000),
            ("2000", Credit, 100_000),
            ("5000", Debit, 400),
            ("2110", Credit, 360),
            ("2500", Credit, 40),
        ],
    ),
    designed(
        ("cash_out", ""),
        (Internal, &[Person, Code]),
        &[
            line("2000", From, Debit, A::Total),
            line("2100", To, Credit, A::Amount),
            FEE,
            TAX,
            COMMISSION,
            line("2110", To, Credit, EARNED),
            WITHHELD,
        ],
        &[
            ("amount", 100_000),
            ("fee", 500),
            ("tax", 75),
            ("commission", 400),
            ("tax.withheld", 40),
        ],
        &[
            ("2000", Debit, 100_575),
            ("2100", Credit, 100_000),
            ("4000", Credit, 500),
            ("2500", Credit, 75),
            ("5000", Debit, 400),
            ("2110", Credit, 360),
            ("2500", Credit, 40),
        ],
    )
    .exit("cash"),
    moves!("float_topup", "", FromOutside, &[Person, Inbound], "1000" Own => "2100" To)
        .exit("bank"),
    charged!("float_withdrawal", Outbound, ANY, "2100" From => "2400" Own).exit("bank"),
    moves!("float_transfer", "", Internal, &[Person], "2100" From => "2100" To),
    designed(
        ("commission_credit", ""),
        (Internal, RULE),
        &[COMMISSION, line("2110", To, Credit, EARNED), WITHHELD],
        &[("commission", 400), ("tax.withheld", 40)],
        &[
            ("5000", Debit, 400),
            ("2110", Credit, 360),
            ("2500", Credit, 40),
        ],
    ),
    moves!("commission_payout", "to_float", Internal, RULE, "2110" From => "2100" To),
    moves!("commission_payout", "to_wallet", Internal, RULE, "2110" From => "2000" To),
];

const MERCHANT: Proof = &[Person, Company, Mandate, Code];
const GIVES_BACK: Proof = &[Person, Company, Origin];

const SHOPS: &[Designed] = &[
    deducted!("merchant_payment", "unsettled", Internal, MERCHANT, "2000" From => "2210" To),
    deducted!("merchant_payment_in", "card", FromOutside, IN, "1110" Own => "2210" To),
    deducted!("merchant_payment_in", "network", FromOutside, IN, "1100" Own => "2210" To),
    deducted!("merchant_payment_in", "card_at_once", FromOutside, IN, "1110" Own => "2200" To),
    deducted!("merchant_payment_in", "network_at_once", FromOutside, IN, "1100" Own => "2200" To),
    moves!("refund", "unsettled", Internal, &[Person, Company], "2210" From => "2000" To),
    moves!("refund", "network", Outbound, GIVES_BACK, "2210" From => "2400" Own).exit("network"),
    moves!("refund", "card", Outbound, GIVES_BACK, "2210" From => "1110" Own).exit("card"),
    moves!("settlement_payout", "to_wallet", Internal, &[Rule, Staff], "2210" From => "2200" To)
        .exit("settlement"),
    moves!("settlement_payout", "to_bank", Outbound, &[Rule, Staff], "2210" From => "2400" Own)
        .exit("settlement"),
    moves!("partner_payout", "", FromOutside, IN, "2420" Own => "2000" To),
    designed(("bulk_payment", ""), (Container, &[Company]), &[], &[], &[]).lines(Lines::Items),
];

const CARD: Proof = &[Card];
const DISPUTE: Proof = &[Rule, Staff];

const CARDS: &[Designed] = &[
    deducted!("card_topup", "", FromOutside, IN, "1110" Own => "2000" To),
    moves!("card_payment", "", TwoStep, CARD, "2000" From => "1110" Own).exit("card"),
    charged!("card_withdrawal", "card", TwoStep, CARD, "2000" From => "1110" Own).exit("card"),
    moves!("dispute_credit", "", Internal, DISPUTE, "1330" Own => "2000" To),
    moves!("dispute_credit_back", "", Internal, DISPUTE, "2000" From => "1330" Own),
    moves!("chargeback", "holder", FromOutside, IN, "1110" Own => "2000" To),
    moves!("chargeback", "holder_credited", FromOutside, IN, "1110" Own => "1330" Own),
    moves!("chargeback", "unsettled", FromOutside, IN, "2210" From => "1110" Own),
    moves!("chargeback", "reserve", FromOutside, IN, "2220" From => "1110" Own),
    moves!("chargeback", "merchant", FromOutside, IN, "2200" From => "1110" Own),
    moves!("chargeback", "unsettled_to_holder", FromOutside, IN, "2210" From => "2000" To),
    moves!("chargeback", "reserve_to_holder", FromOutside, IN, "2220" From => "2000" To),
    moves!("chargeback", "merchant_to_holder", FromOutside, IN, "2200" From => "2000" To),
];

/// A type that staff start towards a registered account.
macro_rules! settled {
    ($name:literal, $way:literal, $flow:expr, $debit:literal => $credit:literal) => {
        moves!($name, $way, $flow, STAFF, $debit Own => $credit Own).exit("settlement")
    };
}

const INSTITUTION: &[Designed] = &[
    settled!("network_settlement", "to_network", Outbound, "2400" => "1000"),
    settled!("network_settlement", "to_biller", Outbound, "2410" => "1000"),
    settled!("network_settlement", "to_partner", Outbound, "2420" => "1000"),
    settled!("network_settlement", "from_network", FromOutside, "1000" => "1100"),
    settled!("network_settlement", "from_card", FromOutside, "1000" => "1110"),
    settled!("network_settlement", "from_partner", FromOutside, "1000" => "1120"),
    settled!("network_cost", "network", Outbound, "5100" => "2400"),
    settled!("network_cost", "biller", Outbound, "5100" => "2410"),
    settled!("network_cost", "partner", Outbound, "5100" => "2420"),
    settled!("network_cost", "card", Outbound, "5100" => "1110"),
    settled!("network_cost", "bank", Outbound, "5100" => "1000"),
    settled!("income_withdrawal", "", Outbound, "3000" => "1000"),
    // The example is the mirror of the one of `p2p_transfer`.
    designed(
        ("reversal", ""),
        (Internal, STAFF),
        &[],
        &[],
        &[
            ("2000", Credit, 100_575),
            ("2000", Debit, 100_000),
            ("4000", Debit, 500),
            ("2500", Debit, 75),
        ],
    )
    .lines(Lines::Mirror),
    // The example gives a customer the money for a loss that the institution caused.
    designed(
        ("adjustment", ""),
        (Internal, STAFF),
        &[],
        &[],
        &[("5400", Debit, 100_000), ("2000", Credit, 100_000)],
    )
    .lines(Lines::Entered),
    moves!("probe", "", Internal, RULE, "2000" From => "2000" To),
];
