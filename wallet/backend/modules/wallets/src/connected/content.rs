// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Everything that a call is made of, as one text whose hash is recorded before the call. It is
//! written out field by field: the debug form of an amount shows no figure.

use kit_money::Money;

use super::{ConnectedReversal, ConnectedTransfer, RemoteChange, RemoteLine};

fn amount(money: Money) -> String {
    format!("{}{}", money.currency().code(), money.minor_units())
}

fn lines(lines: &[RemoteLine]) -> String {
    let one = |l: &RemoteLine| {
        let side = if l.side == ledger::LedgerSide::Debit {
            "d"
        } else {
            "c"
        };
        format!("{:?}:{side}:{};", l.wallet_ref, amount(l.amount))
    };
    lines.iter().map(one).collect::<Vec<_>>().concat()
}

impl RemoteChange {
    pub(crate) fn content(&self) -> String {
        match self {
            Self::Open { wallet } => format!("open|{wallet}"),
            Self::Hold {
                wallet_ref,
                amount: held,
                expires_at,
                movement,
                hold_ref,
            } => format!(
                "hold|{wallet_ref:?}|{}|{}|{movement}|{hold_ref:?}",
                amount(*held),
                expires_at.unix_millis()
            ),
            Self::Release { hold_ref } => format!("release|{hold_ref:?}"),
            Self::Capture { hold_ref, lines: l } => format!("capture|{hold_ref:?}|{}", lines(l)),
            Self::Post { lines: l } => format!("post|{}", lines(l)),
            Self::Reverse {
                posting_key,
                lines: l,
            } => format!("reverse|{posting_key:?}|{}", lines(l)),
        }
    }
}

impl ConnectedTransfer {
    pub(crate) fn content(&self) -> String {
        let receivers = self.receivers.iter();
        let receivers: Vec<String> = receivers
            .map(|(w, a)| format!("{w}:{};", amount(*a)))
            .collect();
        let receivers = receivers.concat();
        let others = self.others.iter();
        let others: Vec<String> = others
            .map(|(l, a)| format!("{l}:{};", amount(*a)))
            .collect();
        let others = others.concat();
        let approved: Vec<String> = self.approved_by.iter().map(|p| format!("{p};")).collect();
        let approved = approved.concat();
        format!(
            "transfer|{}|{:?}|{}|{receivers}|{others}|{}|{}|{approved}",
            self.movement,
            self.kind.to_string(),
            self.payer,
            self.outside,
            self.expires_at.unix_millis()
        )
    }
}

impl ConnectedReversal {
    pub(crate) fn content(&self) -> String {
        format!(
            "reversal|{}|{:?}|{:?}|{}|{}|{}",
            self.movement,
            self.kind.to_string(),
            self.of_key,
            self.from,
            self.to,
            amount(self.amount)
        )
    }
}
