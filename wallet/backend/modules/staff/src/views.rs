// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A change as it is shown: its content, who has signed and who still can (STF-037).

use kit_contract::{Code, EntityRef};
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;
use kit_ids::{StaffChangeId, StaffId};
use kit_money::{Currency, Money};

use crate::common::{codes, digest_of, staff_id};
use crate::fault::Fault;
use crate::module::{Core, id, staff_row};
use crate::queries::{Change, ChangeRow, SignaturesOf};
use crate::webauthn::encode;
use crate::{
    Outside, StaffChange, StaffChangeClass, StaffChangeEffect, StaffChangeKind,
    StaffChangeSignature, StaffChangeState, StaffSignature, StaffSignatureOrigin,
};

impl<O: Outside + 'static> Core<O> {
    pub(crate) fn built(
        &self,
        row: ChangeRow,
        signatures: Vec<StaffChangeSignature>,
    ) -> Result<StaffChange, Fault> {
        let (change, texts, content, class, units, currency, to, by, at, reason, ..) = row;
        let (.., expires, acts, objected, roles, signed_in) =
            (row.10, row.11, row.12, row.13, row.14);
        let [kind, op, reference, effect, state] =
            <[String; 5]>::try_from(texts).map_err(|_| Fault::Damaged)?;
        let amount = match (units, currency) {
            (Some(units), Some(currency)) => {
                let currency = Currency::parse(&currency).map_err(|_| Fault::Damaged)?;
                Some(Money::new(currency, units))
            }
            _ => None,
        };
        let code = |word: &str| Code::parse(word).map_err(|_| Fault::Damaged);
        let to = to.map(|to| EntityRef::parse(&to).map_err(|_| Fault::Damaged));
        Ok(StaffChange {
            id: id(change, StaffChangeId::from_bytes)?,
            kind: StaffChangeKind::of(&kind).ok_or(Fault::Damaged)?,
            op: code(&op)?,
            r#ref: code(&reference)?,
            digest: digest_of(&content)?,
            content: encode(&content).ok_or(Fault::Damaged)?,
            effect: StaffChangeEffect::of(&effect).ok_or(Fault::Damaged)?,
            change_class: StaffChangeClass::of(&format!("s{class}")).ok_or(Fault::Damaged)?,
            amount,
            to: to.transpose()?,
            prepared_by: staff_id(by)?,
            prepared_at: at.0,
            reason: self.open_reason(change, &reason)?,
            signatures,
            acts_at: acts.map(|at| at.0),
            expires_at: expires.0,
            state: StaffChangeState::of(&state).ok_or(Fault::Damaged)?,
            objected_by: objected.map(staff_id).transpose()?,
            signer_role_codes: codes(&roles)?,
            signer_signed_in: signed_in,
        })
    }

    /// The change as this person may see it; nothing for a system caller sees all.
    pub(crate) async fn change_view(
        &self,
        tx: &mut Tx<'_>,
        change: StaffChangeId,
        viewer: Option<StaffId>,
    ) -> Result<StaffChange, Fault> {
        let row = RowId::new(change.to_bytes());
        let params = (row, viewer.map(staff_row));
        let found = tx.optional::<Change>(params).await?;
        let found = found.ok_or(Fault::General(GeneralError::NotFound))?;
        let signatures = signatures(tx, &[row]).await?;
        let signatures = signatures.into_iter().map(|(_, signature)| signature);
        self.built(found, signatures.collect())
    }
}

/// The standing signatures of these changes, in one query.
pub(crate) async fn signatures(
    tx: &mut Tx<'_>,
    changes: &[RowId],
) -> Result<Vec<(RowId, StaffChangeSignature)>, Fault> {
    let rows = tx.all::<SignaturesOf>((changes,)).await?;
    let bytes = |value: &[u8]| encode(value).ok_or(Fault::Damaged);
    rows.into_iter()
        .map(|row| {
            let (change, person, credential, origin, nonce, data, client, proof, at) = row;
            let evidence = StaffSignature {
                credential_id: bytes(&credential)?,
                nonce: bytes(&nonce)?,
                authenticator_data: bytes(&data)?,
                client_data_json: bytes(&client)?,
                signature: bytes(&proof)?,
            };
            let signature = StaffChangeSignature {
                person_id: staff_id(person)?,
                origin: StaffSignatureOrigin::of(&origin).ok_or(Fault::Damaged)?,
                evidence,
                signed_at: at.0,
            };
            Ok((change, signature))
        })
        .collect()
}
