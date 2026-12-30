// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The service with what it is given at its start.

use deadpool_postgres::{Object, Pool};
use proofs::{
    Algorithm, CellId, Connector, Env, Expected, Hash, Instant, Key, Keys, Kind, PartyId, Refusal,
    ServiceLevel, Single, StaffKeys, Statement, Stop, Text, Tolerance, Unchecked, Unused,
    UssdInput, Word as _,
};
use tokio::sync::Semaphore;

use crate::outside::{Guard, KeyService, Source};
use crate::staff::WebPlaces;
use crate::store::lists::ConnectorKey;
use crate::store::person::{self, Signal};
use crate::store::{Tx, lists};
use crate::{EnvelopeKey, PinError};

/// The public key of another part.
#[derive(Clone)]
pub struct PartKey {
    /// Its name.
    pub kid: Text,
    /// Its method.
    pub alg: Algorithm,
    /// The point or the 32 bytes of the key.
    pub public: Vec<u8>,
}

/// Another part whose statements count.
#[derive(Clone)]
pub struct Part {
    /// Its identity, which its statements name in `iss`.
    pub name: Text,
    /// Its keys that may be used now.
    pub keys: Vec<PartKey>,
}

/// What the service is given when it is installed. No operation changes it.
#[derive(Clone)]
pub struct Setup {
    /// The cell.
    pub cell: CellId,
    /// The environment.
    pub env: Env,
    /// Identity of this part, which its proofs name in `iss`.
    pub name: Text,
    /// Identities of the parts that read a PIN proof.
    pub readers: Vec<Text>,
    /// The keys for envelopes (K-05), also those that have ended for new ones.
    pub envelope_keys: Vec<EnvelopeKey>,
    /// Name of the newest verifier key (K-06).
    pub verifier_key: Text,
    /// Name of the key for PIN proofs (K-07).
    pub proof_key: Text,
    /// The gateway of USSD.
    pub gateway: Part,
    /// The watch.
    pub watch: Part,
    /// The custodians of the key ceremony: their keys are given at installation, and the list of
    /// the first staff keys counts only with two of them.
    pub custodians: Part,
    /// Where staff sign.
    pub places: WebPlaces,
    /// How far the clock of another part may be ahead.
    pub tolerance: Tolerance,
    /// How many PINs are compared at the same moment. Each needs 19 MiB of memory.
    pub comparisons: usize,
}

/// The PIN service: the only place where a PIN is opened and compared. Each operation of the
/// contract is one function; there is no other way to a PIN proof.
pub struct PinService<K, G, S> {
    pub(crate) pool: Pool,
    pub(crate) keys: K,
    pub(crate) guard: G,
    pub(crate) source: S,
    pub(crate) setup: Setup,
    pub(crate) turns: Semaphore,
    gateway: Keys,
    watch: Keys,
    custodians: Keys,
}

impl<K: KeyService, G: Guard, S: Source> PinService<K, G, S> {
    /// Puts the service together. Refuses keys that do not have the form of their method, or
    /// two with one name.
    ///
    /// # Errors
    /// [`Refusal::Key`].
    pub fn new(pool: Pool, keys: K, guard: G, source: S, setup: Setup) -> Result<Self, Refusal> {
        let gateway = part_keys::<UssdInput>(&setup.gateway, &setup.cell, setup.env)?;
        let watch = part_keys::<Stop>(&setup.watch, &setup.cell, setup.env)?;
        let custodians = part_keys::<StaffKeys>(&setup.custodians, &setup.cell, setup.env);
        Ok(Self {
            pool,
            keys,
            guard,
            source,
            turns: Semaphore::new(setup.comparisons.max(1)),
            setup,
            gateway,
            watch,
            custodians: custodians?,
        })
    }

    pub(crate) async fn client(&self) -> Result<Object, PinError> {
        Ok(self.pool.get().await?)
    }

    /// Checks a statement of the gateway.
    pub(crate) fn gateway_statement(
        &self,
        text: &str,
        now: Instant,
    ) -> Result<Statement<Unused<UssdInput>>, Refusal> {
        self.verify(text, &self.setup.gateway.name, &self.gateway, now)
    }

    /// Checks a statement of the watch.
    pub(crate) fn watch_statement(
        &self,
        text: &str,
        now: Instant,
    ) -> Result<Statement<Unused<Stop>>, Refusal> {
        self.verify(text, &self.setup.watch.name, &self.watch, now)
    }

    /// Checks a statement of one of the connector programs whose keys are known.
    /// The list of a key ceremony: two statements with one payload, under two keys of
    /// custodians.
    pub(crate) fn custodian_list(
        &self,
        first: &str,
        second: &str,
        now: Instant,
    ) -> Result<Statement<Unused<StaffKeys>>, Refusal> {
        let expected = self.expected(&self.setup.custodians.name, now);
        let second = Statement::received(second.to_owned());
        Statement::received(first.to_owned()).verify_both(&second, &expected, &self.custodians)
    }

    fn expected<'a>(&'a self, issuer: &'a Text, now: Instant) -> Expected<'a> {
        Expected {
            issuer: issuer.as_str(),
            audience: self.setup.name.as_str(),
            cell: &self.setup.cell,
            env: self.setup.env,
            now,
            tolerance: self.setup.tolerance,
        }
    }

    pub(crate) fn connector_statement(
        &self,
        text: &str,
        known: &[ConnectorKey],
        now: Instant,
    ) -> Result<Statement<Unused<Connector>>, Refusal> {
        let cell = &self.setup.cell;
        let key = |key: &ConnectorKey| {
            let (kid, issuer) = (key.kid.clone(), key.issuer.clone());
            let env = self.setup.env;
            Key::new::<Connector>(kid, key.alg, issuer, cell.clone(), env, &key.public)
        };
        let keys = Keys::new(known.iter().map(key).collect::<Result<_, _>>()?)?;
        let mut last = Refusal::Key;
        for connector in known {
            match self.verify(text, &connector.issuer, &keys, now) {
                Err(refusal) => last = refusal,
                right => return right,
            }
        }
        Err(last)
    }

    fn verify<T: Single>(
        &self,
        text: &str,
        issuer: &Text,
        keys: &Keys,
        now: Instant,
    ) -> Result<Statement<Unused<T>>, Refusal> {
        let expected = self.expected(issuer, now);
        let statement: Statement<Unchecked> = Statement::received(text.to_owned());
        statement.verify(&expected, keys)
    }

    /// Refuses a person or phone that an order of the watch stops, and everything while the cell
    /// is closed. `renews` says that the call brings a new PIN or a new phone.
    pub(crate) async fn admit(
        &self,
        tx: &Tx<'_>,
        party: &PartyId,
        phone_key: Option<Hash>,
        renews: bool,
        now: Instant,
    ) -> Result<(), PinError> {
        match lists::level(tx, now).await? {
            ServiceLevel::Normal | ServiceLevel::Tightened => {}
            ServiceLevel::Safe | ServiceLevel::ReadOnly if !renews => {}
            _ => return Err(PinError::ReducedService),
        }
        let mut scopes = vec![
            format!("party:{}", party.write()),
            format!("part:{}", self.setup.name.as_str()),
        ];
        scopes.extend(phone_key.map(|key| format!("key:{}", key.write())));
        if lists::is_stopped(tx, &scopes, now).await? {
            Err(PinError::Stopped)
        } else {
            Ok(())
        }
    }

    /// Leaves a trace of a refusal, in a transaction of its own because the call left none.
    pub(crate) async fn trace(
        &self,
        kind: Signal,
        party: &PartyId,
        now: Instant,
    ) -> Result<(), PinError> {
        let mut client = self.client().await?;
        let tx = client.transaction().await?;
        person::signal(&tx, kind, party, now).await?;
        Ok(tx.commit().await?)
    }
}

fn part_keys<T: Kind>(part: &Part, cell: &CellId, env: Env) -> Result<Keys, Refusal> {
    let key = |key: &PartKey| {
        let (kid, name) = (key.kid.clone(), part.name.clone());
        Key::new::<T>(kid, key.alg, name, cell.clone(), env, &key.public)
    };
    Keys::new(part.keys.iter().map(key).collect::<Result<_, _>>()?)
}
