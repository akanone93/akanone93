// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The types of loans, savings, interest and loyalty (movement.md §15.6 and §15.7).

use super::{
    A, ANY, Amounts, Credit, Debit, Designed, From, Internal, Mandate, ONE, Outbound, Own, Person,
    Proof, RULE, Rule, STAFF, Staff, TAX, To, designed, line,
};

/// `P` and `I` of a loan or a deposit.
const PRINCIPAL: A = A::Sum(&[("principal", 1)]);
const INTEREST: A = A::Sum(&[("interest", 1)]);
const OWED: A = A::Sum(&[("principal", 1), ("interest", 1)]);
const LESS_TAX: A = A::Sum(&[("interest", 1), ("tax", -1)]);
const LOAN: Amounts = &[("principal", 100_000), ("interest", 4_000)];

const PLAN: Proof = &[Person, Mandate];
const DECIDED: Proof = &[Person, Rule, Staff];

/// A loan paid out, less the fee that the borrower pays from it.
macro_rules! disbursed {
    ($way:literal, $flow:expr, $credit:literal $to:ident) => {
        designed(
            ("loan_disbursement", $way),
            ($flow, DECIDED),
            &[
                line("1300", Own, Debit, PRINCIPAL),
                line(
                    $credit,
                    $to,
                    Credit,
                    A::Sum(&[("principal", 1), ("fee", -1)]),
                ),
                line("4200", Own, Credit, A::Fee),
            ],
            &[("principal", 100_000), ("fee", 1_500)],
            &[
                ("1300", Debit, 100_000),
                ($credit, Credit, 98_500),
                ("4200", Credit, 1_500),
            ],
        )
    };
}

/// A loan taken off the books, from the allowance or as a loss.
macro_rules! written_off {
    ($way:literal, $debit:literal) => {
        designed(
            ("loan_writeoff", $way),
            (Internal, STAFF),
            &[
                line($debit, Own, Debit, OWED),
                line("1300", Own, Credit, PRINCIPAL),
                line("1310", Own, Credit, INTEREST),
            ],
            LOAN,
            &[
                ($debit, Debit, 104_000),
                ("1300", Credit, 100_000),
                ("1310", Credit, 4_000),
            ],
        )
    };
}

pub(super) const LOANS: &[Designed] = &[
    disbursed!("to_wallet", Internal, "2000" To),
    disbursed!("to_merchant", Internal, "2200" To),
    disbursed!("to_unsettled", Internal, "2210" To),
    disbursed!("to_bank", Outbound, "2400" Own).exit("bank"),
    moves!("loan_disbursement", "of_partner", Internal, DECIDED, "2420" Own => "2000" To),
    designed(
        ("loan_repayment", ""),
        (Internal, ANY),
        &[
            line(
                "2000",
                From,
                Debit,
                A::Sum(&[("principal", 1), ("interest", 1), ("penalty", 1)]),
            ),
            line(
                "1310",
                Own,
                Credit,
                A::Sum(&[("interest", 1), ("penalty", 1)]),
            ),
            line("1300", Own, Credit, PRINCIPAL),
        ],
        &[
            ("principal", 100_000),
            ("interest", 4_000),
            ("penalty", 250),
        ],
        &[
            ("2000", Debit, 104_250),
            ("1310", Credit, 4_250),
            ("1300", Credit, 100_000),
        ],
    ),
    moves!("loan_repayment", "to_partner", Internal, ANY, "2000" From => "2420" Own),
    designed(
        ("loan_cancellation", ""),
        (Internal, PLAN),
        &[
            line(
                "2000",
                From,
                Debit,
                A::Sum(&[("principal", 1), ("fee", -1), ("interest", 1)]),
            ),
            line("4200", Own, Debit, A::Fee),
            line("1300", Own, Credit, PRINCIPAL),
            line("1310", Own, Credit, INTEREST),
        ],
        &[("principal", 100_000), ("fee", 1_500), ("interest", 200)],
        &[
            ("2000", Debit, 98_700),
            ("4200", Debit, 1_500),
            ("1300", Credit, 100_000),
            ("1310", Credit, 200),
        ],
    ),
    moves!("loan_provision", "more", Internal, RULE, "5200" Own => "1390" Own),
    moves!("loan_provision", "less", Internal, RULE, "1390" Own => "5200" Own),
    written_off!("from_allowance", "1390"),
    written_off!("as_loss", "5200"),
    moves!("loan_recovery", "", Internal, ANY, "2000" From => "5200" Own),
];

/// Interest for a saver, less the tax on it.
macro_rules! saver_interest {
    ($way:literal, $credit:literal) => {
        designed(
            ("interest", $way),
            (Internal, RULE),
            &[
                line("5500", Own, Debit, INTEREST),
                line($credit, To, Credit, LESS_TAX),
                TAX,
            ],
            &[("interest", 4_000), ("tax", 200)],
            &[
                ("5500", Debit, 4_000),
                ($credit, Credit, 3_800),
                ("2500", Credit, 200),
            ],
        )
    };
}

pub(super) const SAVINGS: &[Designed] = &[
    moves!("savings_contribution", "", Internal, ANY, "2000" From => "2010" To),
    moves!("savings_withdrawal", "", Internal, PLAN, "2010" From => "2000" To),
    moves!("deposit_open", "", Internal, PLAN, "2000" From => "2030" To),
    designed(
        ("deposit_close", ""),
        (Internal, &[Person, Rule]),
        &[
            line("2030", From, Debit, PRINCIPAL),
            line("5500", Own, Debit, INTEREST),
            line(
                "2000",
                To,
                Credit,
                A::Sum(&[("principal", 1), ("interest", 1), ("tax", -1)]),
            ),
            TAX,
        ],
        &[("principal", 100_000), ("interest", 4_000), ("tax", 200)],
        &[
            ("2030", Debit, 100_000),
            ("5500", Debit, 4_000),
            ("2000", Credit, 103_800),
            ("2500", Credit, 200),
        ],
    ),
    moves!("group_contribution", "", Internal, ANY, "2000" From => "2020" To),
    moves!("group_payout", "", Internal, &[Person], "2020" From => "2000" To),
    moves!("interest", "loan", Internal, RULE, "1310" Own => "4200" Own),
    moves!("interest", "late_islamic", Internal, RULE, "1310" Own => "2510" Own),
    saver_interest!("goal", "2010"),
    saver_interest!("group", "2020"),
    saver_interest!("deposit", "2030"),
    moves!("promotion_credit", "", Internal, RULE, "5300" Own => "2000" To),
    moves!("points_earn", "", Internal, RULE, "2710" Own => "2700" To),
    // Points and money balance each for itself.
    designed(
        ("points_redeem", ""),
        (Internal, &[Person]),
        &[
            line("2700", From, Debit, A::Amount),
            line("2710", Own, Credit, A::Amount),
            line("5300", Own, Debit, A::Received),
            line("2000", To, Credit, A::Received),
        ],
        &[("amount", 1_000), ("received", 5_000)],
        &[
            ("2700", Debit, 1_000),
            ("2710", Credit, 1_000),
            ("5300", Debit, 5_000),
            ("2000", Credit, 5_000),
        ],
    ),
];
