// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money from outside: the statement of the connector, the original message and the second
//! delivery of the bank or network (SAF-015, SAF-017).

use proofs::{
    Connector, Expected, Hash, InboundSeen, RegisterEntry, Seen, Statement, Tolerance, Word as _,
};
use wallet_verify::roots::Signer;
use wallet_verify::{Archive, Fault};

use crate::books::Found;
use crate::verdict::{Unseal, booked, fit, load, names, once, stop_accounts};
use crate::{Watch, db};

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    /// Connector, outside reference and content of a genuine statement about inbound money.
    fn heard(
        &self,
        statement: String,
        now: proofs::Instant,
    ) -> Result<(String, String, InboundSeen), Fault> {
        let (stamp, keys) = &self.outside.keys.connectors;
        let expected = Expected {
            issuer: stamp.issuer.as_str(),
            audience: stamp.audience.as_str(),
            cell: &stamp.cell,
            env: stamp.env,
            now,
            tolerance: Tolerance::default(),
        };
        let checked = Statement::received(statement)
            .check::<Connector>(&expected, keys, RegisterEntry::entered)
            .map_err(|_| Fault::Signature)?;
        let body = checked.body();
        let Seen::Inbound(seen) = &body.seen else {
            return Err(Fault::Form);
        };
        Ok((
            body.connector.as_str().into(),
            body.external_ref.as_str().into(),
            seen.clone(),
        ))
    }

    /// Takes the statement of a connector program about money that came in (checks 1 to 3,
    /// SAF-017). It counts for the movement only if the original message says the same.
    ///
    /// # Errors
    /// [`Fault::Signature`] for a statement that is not genuine.
    pub async fn inbound(
        &self,
        movement: &str,
        statement: String,
        now: proofs::Instant,
    ) -> Result<(), Fault> {
        let (connector, external, seen) = self.heard(statement, now)?;
        let (connector, external) = (connector.as_str(), external.as_str());
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        let mut found = Found::new();
        let m = load(&tx, movement).await?.ok_or(Fault::Missing)?;
        if !booked(&tx, movement).await? {
            return Err(Fault::Missing);
        }
        let amount = seen.amount.minor_units();
        let original = "SELECT 1 FROM watch.original WHERE connector = $1 AND external_ref = $2 \
                        AND amount = $3 AND currency = $4 AND to_hash = $5";
        let (signed_amount, to) = (
            i64::try_from(amount).map_err(|_| Fault::Form)?,
            Hash::of(seen.to.as_str().as_bytes()),
        );
        let values: [&(dyn tokio_postgres::types::ToSql + Sync); 5] = [
            &connector,
            &external,
            &signed_amount,
            &seen.currency.write(),
            &to.as_bytes().as_slice(),
        ];
        if tx.query_opt(original, &values).await.map_err(db)?.is_none() {
            found.insert(("original_differs", format!("connector:{connector}")));
        }
        let reference = format!("inbound/{connector}/{external}");
        let good = found.is_empty()
            && m.kind == "bank_transfer_in"
            && amount == m.amount
            && seen.currency.write() == m.currency
            && names(&tx, &m, seen.to.as_str()).await?
            && fit(&tx, movement, &m).await?
            && once(&tx, &reference, movement).await?;
        let update =
            "UPDATE watch.movement SET verdict = $2, connector = $3 WHERE id = $1::text::uuid";
        let verdict = if good { "proven" } else { "false" };
        tx.execute(update, &[&movement, &verdict, &connector])
            .await
            .map_err(db)?;
        if !good {
            stop_accounts(&tx, movement, "not_proven", &mut found).await?;
        }
        Self::note(&tx, &found).await?;
        tx.commit().await.map_err(db)?;
        drop(client);
        self.react(found).await
    }

    /// The second delivery of the bank or network names money that came in (SAF-015).
    ///
    /// # Errors
    /// [`Fault::Store`].
    pub async fn bank_confirms(
        &self,
        connector: &str,
        external_ref: &str,
        amount: u64,
    ) -> Result<bool, Fault> {
        let sql = "UPDATE watch.movement SET confirmed = true WHERE amount = $2 AND id = \
                   (SELECT movement FROM watch.used_reference WHERE reference = $1)";
        let reference = format!("inbound/{connector}/{external_ref}");
        let amount = i64::try_from(amount).map_err(|_| Fault::Form)?;
        let done = self
            .db
            .lock()
            .await
            .execute(sql, &[&reference, &amount])
            .await;
        Ok(done.map_err(db)? == 1)
    }
}
