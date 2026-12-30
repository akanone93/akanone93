// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Money that leaves: the instruction of the engine, the permit of the guard and the statement
//! of the connector (SAF-010 check 7, SAF-013).

use proofs::{
    Checked, Connector, Expected, Hash, Instant, Instruction, Keys, Ordered, Permit, RegisterEntry,
    Seen, SeenResult, Single, Statement, Tolerance, Word as _,
};
use tokio_postgres::Transaction;
use wallet_verify::roots::{Signer, Stamp};
use wallet_verify::{Archive, Fault};

use crate::books::Found;
use crate::verdict::{Movement, Unseal, load};
use crate::{Watch, db};

fn genuine<T: Single>(
    text: String,
    (stamp, keys): &(Stamp, Keys),
    now: Instant,
) -> Result<Statement<Checked<T>>, Fault> {
    let expected = Expected {
        issuer: stamp.issuer.as_str(),
        audience: stamp.audience.as_str(),
        cell: &stamp.cell,
        env: stamp.env,
        now,
        tolerance: Tolerance::default(),
    };
    Statement::received(text)
        .check::<T>(&expected, keys, RegisterEntry::entered)
        .map_err(|_| Fault::Signature)
}

/// Whether the permit is for exactly this instruction.
fn fits(permit: &Permit, order: &Instruction, statement: Hash) -> bool {
    permit.instruction == statement
        && permit.request_key == order.request_key
        && permit.connector == order.connector
        && permit.op == order.op
        && permit.amount == order.amount
        && permit.currency == order.currency
        && permit.to_hash == Hash::of(order.to.as_str().as_bytes())
}

impl<A: Archive, S: Signer, U: Unseal> Watch<A, S, U> {
    /// An outside payment is proven by the confirmation of the person for the destination of
    /// the permitted instruction, after the connector has said that it was executed.
    pub(crate) async fn exit(
        &self,
        tx: &Transaction<'_>,
        id: &str,
        m: &Movement,
    ) -> Result<&'static str, Fault> {
        let sql = "SELECT amount, currency, destination, executed FROM watch.permit \
                   WHERE movement = $1::text::uuid ORDER BY n DESC LIMIT 1";
        let Some(row) = tx.query_opt(sql, &[&id]).await.map_err(db)? else {
            return Ok("waiting");
        };
        let amount = u64::try_from(row.get::<_, i64>(0)).map_err(|_| Fault::Form)?;
        if amount != m.amount || row.get::<_, &str>(1) != m.currency {
            return Ok("false");
        }
        if !row.get::<_, bool>(3) {
            return Ok("waiting");
        }
        self.by_person(tx, id, m, Some(row.get(2))).await
    }

    /// Takes permit number `n` of the guard with its instruction.
    ///
    /// # Errors
    /// [`Fault::Signature`] for statements that are not genuine or do not fit, with a finding;
    /// [`Fault::Twice`] for another permit under a used number.
    pub async fn permit(
        &self,
        n: u64,
        instruction: String,
        permit: String,
        now: Instant,
    ) -> Result<(), Fault> {
        let statement = Hash::of(permit.as_bytes());
        let order = genuine::<Instruction>(instruction, &self.outside.keys.engine, now)?;
        let given = genuine::<Permit>(permit, &self.outside.keys.guard, now)?;
        let body = order.body();
        if !fits(given.body(), body, order.hash()) {
            self.finding("permit_without_instruction", "guard").await?;
            return Err(Fault::Signature);
        }
        let Ordered::Movement(movement) = &body.movement else {
            return Err(Fault::Form);
        };
        let movement = crate::ids::uuid(&movement.write())?;
        let n = i64::try_from(n).map_err(|_| Fault::Form)?;
        let amount = i64::try_from(body.amount.minor_units()).map_err(|_| Fault::Form)?;
        let connector = body.connector.as_ref().map(|c| c.as_str().to_owned());
        let currency = body.currency.write();
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        let insert = "INSERT INTO watch.permit (n, movement, statement, amount, currency, destination, connector) \
                      VALUES ($1, $2::text::uuid, $3, $4, $5, $6, $7) ON CONFLICT DO NOTHING";
        let values: [&(dyn tokio_postgres::types::ToSql + Sync); 7] = [
            &n,
            &movement,
            &statement.as_bytes().as_slice(),
            &amount,
            &currency,
            &body.to.as_str(),
            &connector,
        ];
        if tx.execute(insert, &values).await.map_err(db)? == 0 {
            let same = "SELECT 1 FROM watch.permit WHERE n = $1 AND statement = $2";
            let digest = statement.as_bytes().as_slice();
            let known = tx.query_opt(same, &[&n, &digest]).await.map_err(db)?;
            return match known {
                Some(_) => Ok(()),
                None => Err(Fault::Twice),
            };
        }
        let mut found = Found::new();
        if load(&tx, &movement).await?.is_some() {
            self.judge(&tx, &movement, &mut found).await?;
        }
        Self::note(&tx, &found).await?;
        tx.commit().await.map_err(db)?;
        drop(client);
        self.react(found).await
    }

    /// Takes the statement of a connector about what became of an instruction. Money that went
    /// out without a permit stops the connector.
    ///
    /// # Errors
    /// [`Fault::Signature`] for a statement that is not genuine.
    pub async fn outcome(&self, statement: String, now: Instant) -> Result<(), Fault> {
        let checked = genuine::<Connector>(statement, &self.outside.keys.connectors, now)?;
        let body = checked.body();
        let Seen::Outcome(seen) = &body.seen else {
            return Err(Fault::Form);
        };
        if seen.result != SeenResult::Executed {
            return Ok(());
        }
        let mut client = self.db.lock().await;
        let tx = client.transaction().await.map_err(db)?;
        let sql = "UPDATE watch.permit SET executed = true WHERE statement = $1 AND connector = $2 \
                   RETURNING movement::text";
        let values: [&(dyn tokio_postgres::types::ToSql + Sync); 2] =
            [&seen.permit.as_bytes().as_slice(), &body.connector.as_str()];
        let mut found = Found::new();
        if let Some(row) = tx.query_opt(sql, &values).await.map_err(db)? {
            let movement: String = row.get(0);
            if load(&tx, &movement).await?.is_some() {
                self.judge(&tx, &movement, &mut found).await?;
            }
        } else {
            let scope = format!("connector:{}", body.connector.as_str());
            found.insert(("outside_without_permit", scope));
        }
        Self::note(&tx, &found).await?;
        tx.commit().await.map_err(db)?;
        drop(client);
        self.react(found).await
    }
}
