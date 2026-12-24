// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The operations. In each one everything that others need to agree on stands in transactions
//! under the lock of the person; nothing slow and no other part is waited for inside of one.

mod attempt;
mod check;
mod entry;
mod evidence;
mod lists;
mod number;
mod orders;
mod plan;
mod proof;
mod recovery;
mod report;
mod set;
mod state;
mod stored;
