// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Why data is changed.

use tokio_postgres::types::ToSql;

use crate::session::Session;
use crate::{Database, DbError, Digest, Request, RowId};

const OPEN_CAUSE: &str = include_str!("../queries/open_cause.sql");

/// The class of the evidence that a movement rests on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProofClass {
    /// Approval of the paying person.
    Person,
    /// Approvals of users of a company, or a statement of its software.
    Company,
    /// A mandate and its approval.
    Mandate,
    /// The approval that made a payer code.
    Code,
    /// Inbound statement of a connector.
    Inbound,
    /// Statement of the card connector.
    Card,
    /// Inbound statement of the original payment.
    Origin,
    /// Version of a signed rule and its inputs.
    Rule,
    /// Two signatures of staff over the same content.
    Staff,
    /// Statement of the network for a direct debit without a mandate of the customer.
    Debit,
}

impl ProofClass {
    /// The name of the class as the contracts write it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Company => "company",
            Self::Mandate => "mandate",
            Self::Code => "code",
            Self::Inbound => "inbound",
            Self::Card => "card",
            Self::Origin => "origin",
            Self::Rule => "rule",
            Self::Staff => "staff",
            Self::Debit => "debit",
        }
    }
}

/// The cause of a change of data. Every transaction that writes needs one; the database writes it
/// down with the part, the time and the number of rows, and refuses rows without it.
#[derive(Debug, Clone, Copy)]
pub struct Cause {
    op: &'static str,
    proof: Option<(ProofClass, Digest)>,
}

impl Cause {
    /// The operation that leads to the change, for example `movement.Submit`. The database
    /// refuses a name of another form.
    #[must_use]
    pub const fn operation(name: &'static str) -> Self {
        Self {
            op: name,
            proof: None,
        }
    }

    /// The job that leads to the change.
    #[must_use]
    pub const fn job(name: &'static str) -> Self {
        Self {
            op: name,
            proof: None,
        }
    }

    /// The event that leads to the change.
    #[must_use]
    pub const fn event(name: &'static str) -> Self {
        Self {
            op: name,
            proof: None,
        }
    }

    /// The name of the operation, job or event.
    pub(crate) const fn name(&self) -> &'static str {
        self.op
    }

    /// The same cause with the class and the hash of its evidence.
    #[must_use]
    pub const fn with_proof(self, class: ProofClass, hash: Digest) -> Self {
        Self {
            op: self.op,
            proof: Some((class, hash)),
        }
    }
}

/// Writes the cause into the open transaction. The database adds time, part and transaction and
/// refuses a second cause.
pub(crate) async fn open_cause(
    session: &Session,
    database: &Database,
    request: &Request,
    cause: &Cause,
) -> Result<RowId, DbError> {
    let program = database.program();
    let class = cause.proof.map(|(class, _)| class.as_str());
    let hash = cause.proof.map(|(_, hash)| hash);
    let principal = request.principal.as_str();
    let values: [&(dyn ToSql + Sync); 8] = [
        &program.instance,
        &program.build,
        &cause.op,
        &request.trace,
        &request.hash,
        &principal,
        &class,
        &hash,
    ];
    let client = session.raw()?;
    let statement = client.prepare_cached(OPEN_CAUSE).await?;
    Ok(client.query_one(&statement, &values).await?.try_get(0)?)
}
