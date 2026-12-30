// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The core of the `OpenID` Connect provider (STF-050): code flow with PKCE. It hands out an ID
//! token for one client and nothing that a part of the wallet system accepts: no access token,
//! and the signer is a port of its own, never the key of the staff tokens.

use kit_contract::{Refusal, UuidText};
use kit_db::{DbError, RowId, Tx};
use kit_flow::{Boundaries, Boundary, Moment};

use crate::StaffError;
use crate::common::uuid_text;
use crate::fault::{Fault, refusal};
use crate::queries::{OidcIssue, OidcRedeem};

/// What an ID token says. It carries no right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdClaims {
    /// The client, and nobody else.
    pub audience: UuidText,
    /// The person ID of this client only.
    pub subject: UuidText,
    /// The value of the client's request.
    pub nonce: String,
}

/// The keys of the provider, held by the host. The defaults refuse.
pub trait ProviderKeys: Send + Sync {
    /// Whether the client proved itself with a signed statement under its registered key.
    fn client_proved(&self, _client: RowId, _statement: &str) -> bool {
        false
    }

    /// The signed ID token.
    fn sign_id(&self, _claims: &IdClaims) -> Option<String> {
        None
    }
}

/// A request for a code, from a person who is signed in.
pub struct Authorize<'a> {
    /// The session of the person.
    pub session: RowId,
    /// The client.
    pub client: RowId,
    /// The redirect address, exactly as registered.
    pub redirect_address: &'a str,
    /// The SHA-256 of the verifier.
    pub challenge: &'a [u8],
    /// The method of PKCE; only `S256`.
    pub method: &'a str,
    /// The nonce of the client.
    pub nonce: &'a str,
}

/// The exchange of a code.
pub struct Redeem<'a> {
    /// The code.
    pub code: &'a str,
    /// The client.
    pub client: RowId,
    /// Its signed statement.
    pub statement: &'a str,
    /// The redirect address of the request for the code.
    pub redirect_address: &'a str,
    /// The verifier of PKCE.
    pub verifier: &'a str,
}

/// A code for one exchange within a minute; nothing for every refusal.
///
/// # Errors
/// A failure of the store.
pub async fn authorize(
    tx: &mut Tx<'_>,
    boundaries: &Boundaries,
    request: &Authorize<'_>,
) -> Result<Option<String>, Refusal<StaffError>> {
    boundaries.step_boundary(Boundary::new(
        "staff.Authorize",
        "code",
        Moment::BeforeChange,
    ));
    let params = (
        request.session,
        request.client,
        request.redirect_address,
        request.challenge,
        request.method,
        request.nonce,
    );
    let row = tx.optional::<OidcIssue>(params).await.map_err(stored)?;
    Ok(row.and_then(|(code,)| code))
}

/// The ID token for a code; nothing for every refusal. A transaction with a refusal is
/// committed too, so that the code stays used.
///
/// # Errors
/// A failure of the store.
pub async fn redeem(
    tx: &mut Tx<'_>,
    boundaries: &Boundaries,
    keys: &dyn ProviderKeys,
    request: &Redeem<'_>,
) -> Result<Option<String>, Refusal<StaffError>> {
    if !keys.client_proved(request.client, request.statement) {
        return Ok(None);
    }
    boundaries.step_boundary(Boundary::new(
        "staff.RedeemCode",
        "code",
        Moment::BeforeChange,
    ));
    let params = (
        request.code,
        request.client,
        request.redirect_address,
        request.verifier,
    );
    let Some((subject, nonce)) = tx.optional::<OidcRedeem>(params).await.map_err(stored)? else {
        return Ok(None);
    };
    Ok(keys.sign_id(&IdClaims {
        audience: uuid_text(request.client).map_err(refusal)?,
        subject: uuid_text(subject).map_err(refusal)?,
        nonce,
    }))
}

fn stored(error: DbError) -> Refusal<StaffError> {
    refusal(Fault::from(error))
}
