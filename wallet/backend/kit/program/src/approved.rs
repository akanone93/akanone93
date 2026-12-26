// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The approval that a request names in `wallet-approval` (identity.md §4.7). The acting part
//! gives the content that it has computed itself, and only the checked answer of
//! `identity.VerifyApproval` for exactly this claim makes evidence of it.

use std::fmt::Write as _;

use aws_lc_rs::digest::{SHA256, digest};
use kit_contract::{Approved, Code, Hash, Strength};
use kit_ids::{ApprovalId, PartyId, SessionId};

/// What `identity` is asked to check and to use once.
pub struct Claim<'a> {
    /// The operation that acts.
    pub operation: &'a str,
    /// The idempotency key of the request, to which the use is bound.
    pub action_key: &'a str,
    /// The person of the pass.
    pub party: PartyId,
    /// The session of the pass, under which `identity` is asked.
    pub session: SessionId,
    /// The content as the acting part has computed it.
    pub content: &'a [u8],
    /// The approval that the request names.
    pub approval: ApprovalId,
}

/// The answer of `identity` to a claim that holds.
#[derive(Clone, Copy)]
pub struct Verified {
    /// The approval that was used.
    pub approval: ApprovalId,
    /// Whose it is.
    pub party: PartyId,
    /// How strong it is.
    pub strength: Strength,
}

/// `identity.VerifyApproval`: one use, same content, same person, same session.
pub trait Confirming: Send + Sync {
    /// Nothing for a claim that does not hold or cannot be checked.
    fn verify(&self, claim: &Claim<'_>) -> impl Future<Output = Option<Verified>> + Send;
}

/// The evidence of a claim that `identity` has checked; nothing otherwise, also for an answer
/// about another approval or person, or one that is too weak.
pub async fn approved<I: Confirming>(
    identity: &I,
    claim: &Claim<'_>,
    (needs, act): (Strength, Code),
) -> Option<Approved> {
    let found = identity.verify(claim).await?;
    let fits = found.approval == claim.approval && found.party == claim.party;
    if !fits || found.strength < needs {
        return None;
    }
    let mut hex = String::new();
    for byte in digest(&SHA256, claim.content).as_ref() {
        write!(hex, "{byte:02x}").ok()?;
    }
    let content = Hash::parse(&hex).ok()?;
    #[expect(
        clippy::disallowed_methods,
        reason = "the request layer, after the checked call of identity"
    )]
    let approved = Approved::proven(found.approval, found.strength, act, content);
    Some(approved)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::unused_async_trait_impl,
        reason = "a failed step stops the test; the fake awaits nothing"
    )]

    use std::sync::Mutex;

    use super::*;

    const PERSON: &str = "pty_01m8qedc00e008000000000001";
    const OTHER: &str = "pty_01m8qedc00e008000000000002";

    /// Holds one approval of `content` of one person in one session.
    struct Fake {
        approval: ApprovalId,
        used: Mutex<bool>,
    }

    impl Confirming for Fake {
        async fn verify(&self, claim: &Claim<'_>) -> Option<Verified> {
            let mut used = self.used.lock().ok()?;
            let holds = claim.approval == self.approval
                && claim.party == PartyId::parse(PERSON).ok()?
                && claim.content == b"pay 100";
            (holds && !std::mem::replace(&mut *used, true)).then_some(Verified {
                approval: self.approval,
                party: claim.party,
                strength: Strength::Approve,
            })
        }
    }

    // Verifies: IDN-094.
    #[tokio::test]
    async fn an_approval_counts_once_for_its_own_person_and_content() {
        let approval = ApprovalId::parse("apr_01m8qedc00e008000000000001").unwrap();
        let session = SessionId::parse("ses_01m8qedc00e008000000000001").unwrap();
        let fake = Fake {
            approval,
            used: Mutex::new(false),
        };
        let claim = |party: &str, content: &'static [u8]| Claim {
            operation: "card.Unfreeze",
            action_key: "01890000-0000-7000-8000-000000000001",
            party: PartyId::parse(party).unwrap(),
            session,
            content,
            approval,
        };
        let ask = |needs| (needs, Code::parse("change").unwrap());
        let one = || ask(Strength::Approve);
        for wrong in [claim(OTHER, b"pay 100"), claim(PERSON, b"pay 900")] {
            assert!(approved(&fake, &wrong, one()).await.is_none());
        }
        let right = claim(PERSON, b"pay 100");
        let found = approved(&fake, &right, one()).await.unwrap();
        assert_eq!(found.id(), approval);
        assert!(approved(&fake, &right, one()).await.is_none());
        // Too weak for what the operation needs.
        *fake.used.lock().unwrap() = false;
        let more = ask(Strength::ApprovePlus);
        assert!(approved(&fake, &right, more).await.is_none());
    }
}
