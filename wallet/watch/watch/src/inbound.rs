// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money from outside: the statement of the connector, the original message and the second
//! delivery of the bank or network (SAF-015, SAF-017).

use proofs::{
    Connector, Expected, Hash, InboundSeen, Keys, RegisterEntry, Seen, Statement, Tolerance,
    Word as _,
};
use wallet_verify::roots::{Signer, Stamp};
use wallet_verify::{Archive, Fault};

use crate::books::Found;
use crate::verdict::{Unseal, booked, fit, load, names, once, stop_accounts};
use crate::{Watch, db};

/// Connector, outside reference and content of a genuine statement about inbound money.
fn heard(
    (stamp, keys): &(Stamp, Keys),
    statement: String,
    now: proofs::Instant,
) -> Result<(String, String, InboundSeen), Fault> {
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

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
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
        let (connector, external, seen) = heard(&self.outside.keys.connectors, statement, now)?;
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
            found.insert(("message_differs", format!("connector:{connector}")));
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
            stop_accounts(&tx, movement, "false_movement", &mut found).await?;
        }
        Self::note(&tx, &found).await?;
        tx.commit().await.map_err(db)?;
        drop(client);
        self.react(found).await
    }

    /// The second delivery of the bank or network, read by the watch's own credential and
    /// signed with its own key (SAF-005, SAF-015). It confirms money that the connector has
    /// reported only if amount, currency and account are the same; otherwise the connector is
    /// stopped.
    ///
    /// # Errors
    /// [`Fault::Signature`] for a statement that is not genuine.
    pub async fn second_delivery(
        &self,
        statement: String,
        now: proofs::Instant,
    ) -> Result<bool, Fault> {
        let (connector, external, seen) = heard(&self.outside.keys.delivery, statement, now)?;
        let sql = "UPDATE watch.movement m SET confirmed = true \
                   FROM watch.used_reference r, watch.account_name a \
                   WHERE r.reference = $1 AND m.id = r.movement AND m.amount = $2 AND m.currency = $3 \
                     AND a.hash = $4 AND a.account = m.destination";
        let reference = format!("inbound/{connector}/{external}");
        let amount = i64::try_from(seen.amount.minor_units()).map_err(|_| Fault::Form)?;
        let currency = seen.currency.write();
        let to = Hash::of(seen.to.as_str().as_bytes());
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        let values: [&(dyn tokio_postgres::types::ToSql + Sync); 4] =
            [&reference, &amount, &currency, &to.as_bytes().as_slice()];
        if tx.execute(sql, &values).await.map_err(db)? == 1 {
            tx.commit().await.map_err(db)?;
            return Ok(true);
        }
        // A reference that the connector has reported with other content is a lie of one side.
        let known = "SELECT 1 FROM watch.used_reference WHERE reference = $1";
        let differs = tx.query_opt(known, &[&reference]).await.map_err(db)?;
        drop(tx);
        drop(client);
        if differs.is_some() {
            let scope = format!("connector:{connector}");
            self.react(Found::from([("message_differs", scope)]))
                .await?;
        }
        Ok(false)
    }
}
