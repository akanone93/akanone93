// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The session list of the operator of USSD (SAF-018, watch §4.3): where one is delivered, a
//! confirmation typed in a session that the operator does not know is false.

use proofs::Word as _;
use tokio_postgres::Transaction;
use wallet_verify::roots::Signer;
use wallet_verify::{Archive, Fault};

use crate::books::Found;
use crate::verdict::Unseal;
use crate::{PartKeys, Watch, db};

/// The verdict of a confirmation typed in `session` at `created_ms`, as far as the operator
/// speaks to it.
pub(crate) async fn heard_of(
    tx: &Transaction<'_>,
    session: &str,
    created_ms: u64,
) -> Result<&'static str, Fault> {
    let sql = "SELECT (SELECT value FROM watch.setting WHERE name = 'ussd_delivered') = 0 \
                      OR EXISTS (SELECT 1 FROM watch.ussd_session WHERE session = $1), \
                      (SELECT n FROM watch.counter WHERE name = 'ussd_complete_ms') >= $2";
    let created = i64::try_from(created_ms).map_err(|_| Fault::Form)?;
    let row = tx.query_one(sql, &[&session, &created]).await.map_err(db)?;
    Ok(if row.get(0) {
        "proven"
    } else if row.get(1) {
        "false"
    } else {
        "waiting"
    })
}

/// A list of the operator: every session up to a time.
#[derive(Clone, Copy)]
pub struct Sessions<'a> {
    /// The IDs of the sessions.
    pub sessions: &'a [&'a str],
    /// Up to when the list is complete, in ms.
    pub complete_ms: u64,
    /// Over `sessions <cell> <complete>` and each session, joined by line feeds.
    pub signature: &'a [u8],
}

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    /// Takes a list of the operator, signed with the key of its delivery (`operator`/`ussd`),
    /// and judges the movements that waited for it.
    ///
    /// # Errors
    /// [`Fault::Signature`] for a list that the operator has not signed.
    pub async fn operator_sessions(
        &self,
        list: &Sessions<'_>,
        keys: &impl PartKeys,
    ) -> Result<(), Fault> {
        let mut content = format!(
            "sessions {} {}",
            self.outside.stamp.cell.write(),
            list.complete_ms.write()
        );
        for session in list.sessions {
            if session.is_empty() || session.contains('\n') {
                return Err(Fault::Form);
            }
            content.push('\n');
            content.push_str(session);
        }
        if !keys.signed("operator", "ussd", content.as_bytes(), list.signature) {
            return Err(Fault::Signature);
        }
        let complete = i64::try_from(list.complete_ms).map_err(|_| Fault::Form)?;
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        let insert = "INSERT INTO watch.ussd_session SELECT * FROM unnest($1::text[]) ON CONFLICT DO NOTHING";
        tx.execute(insert, &[&list.sessions]).await.map_err(db)?;
        let update = "UPDATE watch.counter SET n = greatest(n, $1) WHERE name = 'ussd_complete_ms'";
        tx.execute(update, &[&complete]).await.map_err(db)?;
        let waiting = "SELECT m.id::text FROM watch.movement m JOIN watch.proof p ON p.movement = m.id \
                       WHERE m.verdict IN ('waiting', 'unproven') AND m.ussd ORDER BY m.arrived";
        let mut found = Found::new();
        for row in tx.query(waiting, &[]).await.map_err(db)? {
            self.judge(&tx, row.get(0), &mut found).await?;
        }
        Self::note(&tx, &found).await?;
        tx.commit().await.map_err(db)?;
        drop(client);
        self.react(found).await
    }
}
