// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a checked pass says. Only [`Checker::check`](crate::Checker::check) makes it, and it
//! cannot be copied to be used for a later call.

use core::fmt;

use kit_contract::{
    ActingFor, Approved, Caller, Channel, Code, EntityRef, Hash, Operation, PersonalText,
    Principal, Session, Signed,
};
use kit_ids::{CellId, Instant, PartyId, SessionId, StaffId};
use proofs::{Role, SignInWay, Word as _};

use crate::pass::{LONGEST_AGE, PassFault};

#[derive(Clone, Copy)]
pub(crate) enum Who {
    Party(PartyId),
    Staff(StaffId),
    /// A phone key without a token, which names nobody.
    Key,
}

/// What a session token says, after its check.
pub(crate) struct Token {
    who: Who,
    role: Caller,
    whom: Option<EntityRef>,
    pub(crate) session: Option<SessionId>,
    way: Option<SignInWay>,
    pub(crate) channel: Channel,
    pub(crate) key: Option<proofs::Hash>,
    pub(crate) bound_to: String,
}

impl Token {
    pub(crate) fn person(token: &proofs::Session) -> Result<Self, PassFault> {
        let refused = |_| PassFault::Token;
        let role = match token.role {
            Role::Customer => Caller::Customer,
            Role::Agent => Caller::Agent,
            Role::Merchant => Caller::Merchant,
            Role::Business => Caller::Business,
            Role::Partner => Caller::Partner,
        };
        let channel = match token.channel {
            proofs::Channel::App => Channel::App,
            proofs::Channel::Ussd => Channel::Ussd,
            proofs::Channel::Business => Channel::Business,
            proofs::Channel::Partner => Channel::Partner,
        };
        let whom = token.acting_for.as_ref();
        let whom = whom.map(|whom| EntityRef::parse(&whom.write()));
        Ok(Self {
            who: Who::Party(PartyId::parse(&token.subject.write()).map_err(refused)?),
            role,
            whom: whom.transpose().map_err(|_| PassFault::Token)?,
            session: Some(SessionId::parse(&token.session.write()).map_err(refused)?),
            way: Some(token.way),
            channel,
            key: token.key(),
            bound_to: token.bound_to.as_str().to_owned(),
        })
    }

    pub(crate) fn staff(token: &proofs::StaffSession) -> Result<Self, PassFault> {
        let refused = |_| PassFault::Token;
        Ok(Self {
            who: Who::Staff(StaffId::parse(&token.subject.write()).map_err(refused)?),
            role: Caller::Staff,
            whom: None,
            session: Some(SessionId::parse(&token.session.write()).map_err(refused)?),
            way: None,
            channel: Channel::Ops,
            key: Some(token.key),
            bound_to: String::new(),
        })
    }
}

/// The checked pass of one request: person, role, for whom, session and way of sign-in.
pub struct Passed {
    /// The cell of the part that has checked it.
    cell: CellId,
    token: Token,
    key: Hash,
    op: String,
    content: proofs::Hash,
    #[cfg_attr(
        not(feature = "store"),
        expect(dead_code, reason = "only a part with tables notes a used pass")
    )]
    nonce: [u8; 16],
    made: i64,
    /// Hash and end of the content that two persons have signed for this request.
    #[cfg_attr(
        not(feature = "store"),
        expect(dead_code, reason = "only a part with tables notes what was signed")
    )]
    signed: Option<([u8; 32], i64)>,
}

pub(crate) fn hex(hash: proofs::Hash) -> Result<Hash, PassFault> {
    use core::fmt::Write as _;
    let mut text = String::with_capacity(64);
    for byte in hash.as_bytes() {
        write!(text, "{byte:02x}").map_err(|_| PassFault::Form)?;
    }
    Hash::parse(&text).map_err(|_| PassFault::Form)
}

impl Passed {
    pub(crate) fn new(
        cell: CellId,
        token: Token,
        key: Hash,
        op: String,
        content: proofs::Hash,
        nonce: [u8; 16],
        made: i64,
    ) -> Self {
        Self {
            cell,
            token,
            key,
            op,
            content,
            nonce,
            made,
            signed: None,
        }
    }

    pub(crate) fn without_token(
        cell: CellId,
        key: Hash,
        op: String,
        content: proofs::Hash,
        nonce: [u8; 16],
        made: i64,
        channel: Channel,
    ) -> Self {
        let token = Token {
            who: Who::Key,
            role: Caller::Customer,
            whom: None,
            session: None,
            way: None,
            channel,
            key: None,
            bound_to: String::new(),
        };
        Self::new(cell, token, key, op, content, nonce, made)
    }

    /// Whether a key that a browser keeps signed the pass: a company user or a person of the
    /// staff.
    #[must_use]
    pub const fn by_browser(&self) -> bool {
        matches!(self.token.channel, Channel::Business | Channel::Ops)
    }

    fn handed(&self, principal: Principal) -> Principal {
        if self.by_browser() {
            principal.signed_by_browser(self.key.clone())
        } else {
            principal
        }
    }

    /// Under which the nonce of the pass counts once: the session, or the key without one.
    #[cfg_attr(
        not(feature = "store"),
        expect(dead_code, reason = "only a part with tables notes a used pass")
    )]
    pub(crate) fn row(&self) -> [u8; 16] {
        if let Some(session) = self.token.session {
            return session.to_bytes();
        }
        let mut row = [0; 16];
        for (to, pair) in row.iter_mut().zip(self.key.as_str().as_bytes().chunks(2)) {
            let pair = core::str::from_utf8(pair).unwrap_or_default();
            *to = u8::from_str_radix(pair, 16).unwrap_or_default();
        }
        row
    }

    /// The operation that the device has signed.
    #[must_use]
    pub fn operation(&self) -> &str {
        &self.op
    }

    /// SHA-256 of the content that the device has signed. A module that is called below the
    /// operation of the pass compares what it is asked with it.
    #[must_use]
    pub const fn content_hash(&self) -> &proofs::Hash {
        &self.content
    }

    /// The signed-in party; nothing for staff.
    #[must_use]
    pub const fn party(&self) -> Option<PartyId> {
        match self.token.who {
            Who::Party(party) => Some(party),
            Who::Staff(_) | Who::Key => None,
        }
    }

    /// The role.
    #[must_use]
    pub const fn role(&self) -> Caller {
        self.token.role
    }

    /// For whom the person acts, if not for oneself.
    #[must_use]
    pub const fn acting_for(&self) -> Option<&EntityRef> {
        self.token.whom.as_ref()
    }

    /// The session; nothing for a pass without a token.
    #[must_use]
    pub const fn session(&self) -> Option<SessionId> {
        self.token.session
    }

    /// How the person has signed in; nothing for staff.
    #[must_use]
    pub const fn way(&self) -> Option<SignInWay> {
        self.token.way
    }

    #[cfg(feature = "store")]
    pub(crate) const fn nonce(&self) -> [u8; 16] {
        self.nonce
    }

    /// From when on the pass is refused.
    pub(crate) fn until(&self) -> i64 {
        let longest = i64::try_from(LONGEST_AGE.as_millis()).unwrap_or(0);
        self.made.saturating_add(longest)
    }

    fn fresh(&self, now: Instant) -> Result<(), PassFault> {
        if now.unix_millis() > self.until() {
            Err(PassFault::Time)
        } else {
            Ok(())
        }
    }

    /// The session, if the person has signed in: a USSD menu without PIN has none.
    fn signed_in(&self, now: Instant) -> Result<Option<Session>, PassFault> {
        self.fresh(now)?;
        let Who::Party(party) = self.token.who else {
            return Err(PassFault::Token);
        };
        let signed_in = self.token.way.is_some_and(|way| way != SignInWay::None);
        let session = self.token.session.filter(|_| signed_in);
        Ok(session.map(|session| self.proven(session, party)))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the request layer, after the check of token and pass"
    )]
    fn proven(&self, session: SessionId, party: PartyId) -> Session {
        Session::proven(session, party, self.key.clone())
    }

    fn whom(&self, rights: impl IntoIterator<Item = Code>) -> Option<ActingFor> {
        #[expect(
            clippy::disallowed_methods,
            reason = "the request layer: the party from the checked token, the rights from the \
                      part's own check"
        )]
        self.token
            .whom
            .clone()
            .map(|whom| ActingFor::proven(whom, rights))
    }

    /// The principal of this person. `rights` are what the part has learned from
    /// `party.CheckRight` for the party the person acts for.
    ///
    /// # Errors
    /// `Time` after the life of the pass, `Token` for a pass of staff.
    pub fn person(
        &self,
        rights: impl IntoIterator<Item = Code>,
        now: Instant,
    ) -> Result<Principal, PassFault> {
        self.confirmed(rights, None, now)
    }

    /// [`Passed::person`] with the approval that `identity` has checked for this request. It
    /// counts only for a person who is signed in.
    ///
    /// # Errors
    /// As [`Passed::person`].
    pub fn confirmed(
        &self,
        rights: impl IntoIterator<Item = Code>,
        approved: Option<Approved>,
        now: Instant,
    ) -> Result<Principal, PassFault> {
        if matches!(self.token.who, Who::Key) {
            self.fresh(now)?;
            let channel = self.token.channel;
            let nobody = Principal::nobody(self.cell, channel, Caller::Customer);
            let nobody = nobody.ok_or(PassFault::Token)?;
            return Ok(if self.by_browser() {
                nobody.signed_by_browser(self.key.clone())
            } else {
                nobody.holding_phone_key(self.key.clone())
            });
        }
        let principal = match self.signed_in(now)? {
            Some(session) => Principal::person(
                self.cell,
                self.token.channel,
                self.token.role,
                session,
                approved,
            ),
            None => Principal::nobody(self.cell, self.token.channel, self.token.role),
        };
        let principal = self.handed(principal.ok_or(PassFault::Token)?);
        Ok(match self.whom(rights) {
            Some(whom) => principal.acting(whom),
            None => principal,
        })
    }

    /// A module that is called on behalf of this person, from
    /// [`Peer::module`](crate::Peer::module).
    ///
    /// # Errors
    /// `Time` after the life of the pass, `Session` without a sign-in, `Token` for staff and
    /// for a confirmation of somebody else.
    pub fn on_behalf(
        &self,
        module: Principal,
        rights: impl IntoIterator<Item = Code>,
        now: Instant,
    ) -> Result<Principal, PassFault> {
        let session = self.signed_in(now)?.ok_or(PassFault::Session)?;
        module
            .for_person(session, self.token.role, self.whom(rights))
            .and_then(|principal| principal.under(&self.op))
            .map(|principal| self.handed(principal.signed_in_at(self.token.channel)))
            .ok_or(PassFault::Token)
    }

    /// The person of the staff of the pass; nothing for anybody else.
    #[must_use]
    pub const fn staff_person(&self) -> Option<kit_ids::StaffId> {
        match &self.token.who {
            Who::Staff(staff) => Some(*staff),
            _ => None,
        }
    }

    /// The person of the staff with the permissions of the signed lists. `second` is the other
    /// person whose signature over this request this part has checked itself, and `reason` what
    /// the person has written.
    ///
    /// # Errors
    /// `Time` after the life of the pass, `Token` for a pass of another person, `Signatures`
    /// for the same person twice.
    pub fn staff(
        &self,
        permissions: impl IntoIterator<Item = Code>,
        second: Option<StaffId>,
        reason: Option<PersonalText>,
        now: Instant,
    ) -> Result<Principal, PassFault> {
        self.fresh(now)?;
        let Who::Staff(staff) = self.token.who else {
            return Err(PassFault::Token);
        };
        #[expect(
            clippy::disallowed_methods,
            reason = "the request layer, after the check of token, pass and signatures"
        )]
        let signed = {
            let one = Signed::proven(staff, permissions);
            match second {
                Some(second) => one.proven_twice(second).ok_or(PassFault::Signatures)?,
                None => one,
            }
        };
        let signed = match reason {
            Some(reason) => signed.with_reason(reason),
            None => signed,
        };
        Ok(self.handed(Principal::staff(self.cell, signed)))
    }

    /// Notes the content that staff have signed for this request, so that it counts once as the
    /// nonce of the pass does (`STF-036`). A content of another operation is noted where that
    /// one is carried out.
    ///
    /// # Errors
    /// `Signatures` for what is no content of staff.
    pub fn sign(&mut self, operation: &Operation, content: &[u8]) -> Result<(), PassFault> {
        let refused = PassFault::Signatures;
        let read = proofs::StaffContent::read(content).map_err(|_| refused)?;
        if read.op.as_str() == operation.full_name {
            let until = i64::try_from(read.expires.as_millis()).map_err(|_| refused)?;
            self.signed = Some((*proofs::Hash::of(content).as_bytes(), until));
        }
        Ok(())
    }

    #[cfg(feature = "store")]
    pub(crate) fn signed(&self) -> Option<([u8; 16], [u8; 16], i64)> {
        let (hash, until) = self.signed?;
        let (first, last) = hash.split_at(16);
        Some((first.try_into().ok()?, last.try_into().ok()?, until))
    }
}

impl fmt::Debug for Passed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Passed({}, {:?})", self.op, self.token.role)
    }
}
