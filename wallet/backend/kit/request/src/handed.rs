// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The two staff signatures that come with a call (`PRF-008`,
//! [proofs](../../../../docs/contracts/proofs.md) §4). The part checks what it can without the
//! staff key list and hands them on to the module, which checks the rest itself.
//!
//! The header holds two signatures separated by `,`, each the six members `content`, `nonce`,
//! `credential`, `authenticator_data`, `client_data_json` and `signature` in base64url,
//! separated by `;`.

use kit_contract::{Operation, StaffSigned};
use kit_ids::Instant;
use proofs::StaffContent;

use crate::b64;
use crate::pass::PassFault;
use crate::table::registered;

/// The longest header.
const LONGEST: usize = 48 * 1024;

fn bytes(text: &str) -> Result<Vec<u8>, PassFault> {
    let found = b64::decode_all(text).filter(|bytes| !bytes.is_empty());
    found.ok_or(PassFault::Signatures)
}

fn one(text: &str, operation: &Operation, now: u64) -> Result<StaffSigned, PassFault> {
    let refused = PassFault::Signatures;
    let members: Vec<&str> = text.split(';').collect();
    let [content, nonce, credential, authenticator, client, signature] = members.as_slice() else {
        return Err(refused);
    };
    let content = bytes(content)?;
    let signed = StaffContent::read(&content).map_err(|_| refused)?;
    // For this operation, or for one that this operation is registered to call.
    let op = signed.op.as_str();
    if op != operation.full_name && !registered(operation.full_name, op) {
        return Err(refused);
    }
    if now < signed.not_before.as_millis() || now >= signed.expires.as_millis() {
        return Err(refused);
    }
    let nonce = b64::decode::<32>(nonce).ok_or(refused)?;
    let client_data_json = bytes(client)?;
    let data: serde_json::Value = serde_json::from_slice(&client_data_json).map_err(|_| refused)?;
    let challenge = signed.challenge(&nonce).map_err(|_| refused)?;
    let challenge = b64::encode(challenge.as_bytes());
    let member = |name| data.get(name).and_then(serde_json::Value::as_str);
    if member("type") != Some("webauthn.get") || member("challenge") != Some(&challenge) {
        return Err(refused);
    }
    Ok(StaffSigned {
        digest: *signed.digest.as_bytes(),
        nonce,
        credential: bytes(credential)?,
        authenticator_data: bytes(authenticator)?,
        client_data_json,
        signature: bytes(signature)?,
        content,
    })
}

/// Reads and checks the header: one signature, or two. Two with one credential, one nonce or over
/// two contents are refused. Whether two credentials belong to one person, and whether a signature
/// holds, only the staff key list tells.
///
/// # Errors
/// `Signatures` for every other form, content, operation or time.
pub fn staff_signatures(
    header: &str,
    operation: &Operation,
    now: Instant,
) -> Result<Vec<StaffSigned>, PassFault> {
    let refused = PassFault::Signatures;
    if header.len() > LONGEST {
        return Err(refused);
    }
    let now = u64::try_from(now.unix_millis()).map_err(|_| refused)?;
    let Some((first, second)) = header.split_once(',') else {
        return Ok(vec![one(header, operation, now)?]);
    };
    let first = one(first, operation, now)?;
    let second = one(second, operation, now)?;
    if first.content != second.content
        || first.credential == second.credential
        || first.nonce == second.nonce
    {
        return Err(refused);
    }
    Ok(vec![first, second])
}
