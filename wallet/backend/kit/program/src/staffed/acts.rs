// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Who has signed what is about to be done (STF-030 to STF-036). The signatures come with the
//! call; this part compares their digest with the request that it will carry out, and checks
//! keys, origins, persons and rights with its own lists. Whatever does not hold counts as not
//! signed.

use std::collections::BTreeSet;

use kit_contract::{Operation, SIGNING, SIGNING_ALONE, StaffSigned};
use kit_db::RowId;
use kit_ids::StaffId;
use proofs::{Effect, Hash, StaffContent};
use serde_json::Value;

use super::check::{Given, LOOSEN_WAIT_MS, Signed, holds};
use super::{Book, LIST_AGE_MS, StaffRights};

/// The class from which on the approver signs at the safety console.
const AT_CONSOLE: u8 = 3;
/// The class whose change waits where it loosens a protection.
const WAITS: u8 = 4;

/// One call with what came signed beside it.
pub struct Asks<'a> {
    /// The person of the pass.
    pub who: StaffId,
    /// The called operation.
    pub operation: &'static Operation,
    /// The request as it came.
    pub request: &'a [u8],
    /// The signatures, in the form that the request layer has read.
    pub signed: &'a [StaffSigned],
    /// Now, in milliseconds.
    pub now: u64,
}

/// Who has signed this call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signers {
    /// Nobody, as far as this part can tell.
    Nobody,
    /// The person who asks.
    Alone,
    /// The person who asks and this other one.
    Two(StaffId),
}

/// The classes of two persons of an operation and the rights that approve it.
pub(crate) fn classes(operation: &str) -> Option<(u8, u8, &'static [&'static str])> {
    let row = SIGNING.binary_search_by(|(name, ..)| (*name).cmp(operation));
    let (_, lowest, highest, signs) = SIGNING.get(row.ok()?)?;
    Some((*lowest, *highest, signs))
}

/// Whether one person signs the operation.
pub(crate) fn alone(operation: &str) -> bool {
    SIGNING_ALONE.binary_search(&operation).is_ok()
}

fn named(row: RowId) -> Option<StaffId> {
    StaffId::from_bytes(*row.as_bytes()).ok()
}

impl Book {
    fn holds_any<'a>(&self, who: RowId, mut rights: impl Iterator<Item = &'a str>) -> bool {
        let held: BTreeSet<&str> = self.permissions(who);
        rights.any(|right| held.contains(right))
    }

    /// Whether the two signers are who this operation asks for. The first has prepared it, the
    /// second approves it.
    fn approved(
        &self,
        operation: &Operation,
        [first, second]: [&Signed; 2],
        (content, now): (&StaffContent, u64),
    ) -> bool {
        let Some((_, highest, signs)) = classes(content.op.as_str()) else {
            return false;
        };
        let console = highest < AT_CONSOLE || second.console;
        let acts = content.not_before.as_millis();
        // Both persons have signed what the change does to the protections, and the module
        // that acts knows it too; from here on only a loosening one has to wait.
        let waits = highest >= WAITS && content.effect == Effect::Loosens;
        let waited = !waits || acts.saturating_add(LOOSEN_WAIT_MS) <= now;
        // Below `operations` the part that acts compares the rights with its own operation.
        let own = content.op.as_str() == operation.full_name;
        let prepares = self.holds_any(first.person, operation.of_staff());
        let approves = if signs.is_empty() {
            self.holds_any(second.person, operation.of_staff())
        } else {
            self.holds_any(second.person, signs.iter().copied())
        };
        first.apart(second) && console && waited && (!own || prepares && approves)
    }
}

/// The operations that hand a signed change on: the module that acts compares it with its own
/// request, so that here the two signatures tell the persons and nothing else.
const HANDS_ON: [&str; 3] = [
    "ops.ApproveAction",
    "ops.ApproveDecision",
    "ops.ApproveBulk",
];
/// The operation whose module compares the digest itself, with the journal that it has kept.
const KEEPS_CONTENT: &str = "ops.ApproveAdjustment";

/// Whether what was signed is this request.
fn fits(asks: &Asks<'_>, content: &StaffContent) -> bool {
    let called = asks.operation.full_name;
    if content.op.as_str() != called {
        return HANDS_ON.contains(&called);
    }
    let request: Option<Value> = serde_json::from_slice(asks.request).ok();
    let form = request.as_ref().and_then(crate::signed::form);
    called == KEEPS_CONTENT || form.is_some_and(|form| Hash::of(form.as_bytes()) == content.digest)
}

impl StaffRights {
    /// Who has signed this call, by the keys and rights of now and lists that are not too old.
    pub(crate) fn signers(&self, asks: &Asks<'_>) -> Signers {
        self.found(asks).unwrap_or(Signers::Nobody)
    }

    fn found(&self, asks: &Asks<'_>) -> Option<Signers> {
        let book = self.book();
        let fresh = asks.now.saturating_sub(book.as_of?) <= LIST_AGE_MS;
        let content = StaffContent::read(&asks.signed.first()?.content).ok()?;
        let life = content.not_before.as_millis()..content.expires.as_millis();
        if !fresh || !life.contains(&asks.now) || !fits(asks, &content) {
            return None;
        }
        let found: Vec<Signed> = asks
            .signed
            .iter()
            .map(|one| {
                let same = asks
                    .signed
                    .first()
                    .is_some_and(|of| of.content == one.content);
                let given = Given {
                    nonce: &one.nonce,
                    credential: &one.credential,
                    authenticator: &one.authenticator_data,
                    client: &one.client_data_json,
                    signature: &one.signature,
                };
                holds(&given, &content, &book.site, &book.keys).filter(|_| same)
            })
            .collect::<Option<_>>()?;
        let asking = RowId::new(asks.who.to_bytes());
        match found.as_slice() {
            [one] => (one.person == asking && alone(content.op.as_str())).then_some(Signers::Alone),
            [first, second] => {
                let other = if first.person == asking {
                    second.person
                } else if second.person == asking {
                    first.person
                } else {
                    return None;
                };
                let approved = book.approved(asks.operation, [first, second], (&content, asks.now));
                approved.then_some(Signers::Two(named(other)?))
            }
            _ => None,
        }
    }
}
