// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The session token of a person, from what the module says about it.

use identity::{IdentityChannel, IdentityRole, IdentityWay, TokenClaims};
use kit_contract::SessionToken;
use kit_program::signing::TokenKeys;
use proofs::{ActingFor, Channel, PartyId, Role, Session, SessionId, SignInWay, Text, Word as _};

/// The life of a session token, which `proofs` fixes.
const LIFE: u64 = 5 * 60 * 1000;

fn body(claims: &TokenClaims) -> Option<Session> {
    let acting_for = match &claims.acting_for {
        None => None,
        // Named but unreadable is refused, never left out.
        Some(who) => Some(ActingFor::read(&who.to_string()).ok()?),
    };
    Some(Session {
        subject: PartyId::read(&claims.party.to_string()).ok()?,
        session: SessionId::read(&claims.session.to_string()).ok()?,
        role: match claims.role {
            IdentityRole::Customer => Role::Customer,
            IdentityRole::Agent => Role::Agent,
            IdentityRole::Merchant => Role::Merchant,
            IdentityRole::Business => Role::Business,
            IdentityRole::Partner => Role::Partner,
        },
        acting_for,
        bound_to: Text::read(&claims.key).ok()?,
        channel: match claims.channel {
            IdentityChannel::App => Channel::App,
            IdentityChannel::Ussd => Channel::Ussd,
            IdentityChannel::Business => Channel::Business,
            IdentityChannel::Partner => Channel::Partner,
        },
        way: match claims.way {
            IdentityWay::None => SignInWay::None,
            IdentityWay::Pin => SignInWay::Pin,
            IdentityWay::Device => SignInWay::Device,
            IdentityWay::Key => SignInWay::Key,
            IdentityWay::Code => SignInWay::Code,
        },
        at: proofs::Instant::from_millis(u64::try_from(claims.at.unix_millis()).ok()?).ok()?,
    })
}

/// The signed `wallet-session`; nothing for claims that cannot be written, without the key of
/// this name, or for a session that ends before its token would: a token has one length of life.
pub(crate) fn token(keys: &TokenKeys, claims: &TokenClaims, signer: &str) -> Option<SessionToken> {
    let ends = claims
        .at
        .unix_millis()
        .checked_add(i64::try_from(LIFE).ok()?)?;
    if claims.until.is_some_and(|until| until.unix_millis() < ends) {
        return None;
    }
    let statement = keys.sign(signer, claims.at, LIFE, &body(claims)?)?;
    SessionToken::parse(&statement).ok()
}
