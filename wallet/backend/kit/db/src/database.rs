// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The connections of one part to one database.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use deadpool_postgres::{ClientWrapper, Manager, Object, Pool, PoolError, Runtime};
use tokio_postgres::Socket;
use tokio_postgres::config::{Host, SslMode};
use tokio_postgres::tls::{MakeTlsConnect, TlsConnect};

use crate::{DbError, Deadline, Digest};

/// The running program as it stands in every cause. The name of the part is not here, because
/// the database takes it from the sign-in.
#[derive(Debug, Clone)]
pub struct Program {
    /// The name of this instance.
    pub instance: String,
    /// The digest of the program.
    pub build: Digest,
}

/// Upper bounds for one part. A shorter deadline always wins.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// How many connections are kept.
    pub connections: usize,
    /// How long one statement may run.
    pub statement: Duration,
    /// How long one statement may wait for a lock.
    pub lock_wait: Duration,
}

/// The connections of one part, kept and used again. A clone uses the same connections.
#[derive(Clone)]
pub struct Database {
    pool: Pool,
    program: Arc<Program>,
    limits: Limits,
}

impl Database {
    /// Prepares the connections; the first one is made when it is needed.
    ///
    /// # Errors
    /// `Unprotected` if a connection to another machine could be made without encryption.
    pub fn open<T>(
        config: tokio_postgres::Config,
        tls: T,
        program: Program,
        limits: Limits,
    ) -> Result<Self, DbError>
    where
        T: MakeTlsConnect<Socket> + Clone + Sync + Send + 'static,
        T::Stream: Sync + Send,
        T::TlsConnect: Sync + Send,
        <T::TlsConnect as TlsConnect<Socket>>::Future: Send,
    {
        if config.get_ssl_mode() != SslMode::Require && !stays_on_this_machine(&config) {
            return Err(DbError::Unprotected);
        }
        let pool = Pool::builder(Manager::new(config, tls))
            .max_size(limits.connections)
            .runtime(Runtime::Tokio1)
            .build()
            .map_err(|_| DbError::Unavailable)?;
        Ok(Self {
            pool,
            program: Arc::new(program),
            limits,
        })
    }

    pub(crate) fn program(&self) -> &Program {
        &self.program
    }

    pub(crate) fn limits(&self) -> Limits {
        self.limits
    }

    /// Takes a connection for one transaction.
    pub(crate) async fn lease(&self, deadline: Deadline) -> Result<Lease, DbError> {
        match deadline.limit(self.pool.get()).await? {
            Ok(object) => Ok(Lease {
                object: Some(object),
            }),
            Err(PoolError::Backend(error)) => Err(error.into()),
            Err(_) => Err(DbError::Unavailable),
        }
    }
}

fn stays_on_this_machine(config: &tokio_postgres::Config) -> bool {
    let named = config.get_hosts().iter().all(|host| match host {
        Host::Unix(_) => true,
        Host::Tcp(name) => {
            name == "localhost"
                || name
                    .parse::<IpAddr>()
                    .is_ok_and(|address| address.is_loopback())
        }
    });
    named && config.get_hostaddrs().iter().all(IpAddr::is_loopback)
}

/// A connection for one transaction. Unless it is given back after a clean end, it is closed:
/// the server then rolls back, and no later transaction meets what was left behind.
pub(crate) struct Lease {
    object: Option<Object>,
}

impl Lease {
    pub(crate) fn client(&mut self) -> Result<&mut ClientWrapper, DbError> {
        self.object.as_deref_mut().ok_or(DbError::Unavailable)
    }

    pub(crate) fn give_back(mut self) {
        drop(self.object.take());
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(object) = self.object.take() {
            drop(Object::take(object));
        }
    }
}

#[cfg(test)]
mod tests {
    use tokio_postgres::NoTls;

    use super::*;

    fn open(configure: impl Fn(&mut tokio_postgres::Config)) -> Result<Database, DbError> {
        let mut config = tokio_postgres::Config::new();
        configure(&mut config);
        let program = Program {
            instance: "one".to_owned(),
            build: Digest::new([1; 32]),
        };
        let second = Duration::from_secs(1);
        Database::open(
            config,
            NoTls,
            program,
            Limits {
                connections: 1,
                statement: second,
                lock_wait: second,
            },
        )
    }

    // Verifies: SCR-054.
    #[test]
    fn refuses_a_connection_that_could_be_read_on_the_way() {
        let remote = open(|config| {
            config.host("db.example");
        });
        assert_eq!(remote.err(), Some(DbError::Unprotected));
        let mixed = open(|config| {
            config.host("localhost").hostaddr([192, 0, 2, 1].into());
        });
        assert_eq!(mixed.err(), Some(DbError::Unprotected));
        let protected = open(|config| {
            config.host("db.example").ssl_mode(SslMode::Require);
        });
        assert!(protected.is_ok());
        let local = open(|config| {
            config.host("127.0.0.1");
        });
        assert!(local.is_ok());
    }
}
