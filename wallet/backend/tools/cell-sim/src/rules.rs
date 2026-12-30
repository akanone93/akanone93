// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The first release of the rules of `risk`: no rule, signed by the two staff persons. No
//! procedure of an installation puts one in force yet, so the simulated cell writes it itself.

use kit_db::install::{self, Statement};
use kit_db::types::ToSql;

use crate::programs::Database;
use crate::release::{AUTHOR, Refused, SIGNERS, pair};

/// Every change has a cause, also this one.
const BEGIN: &str = "BEGIN; SELECT kit.open_cause('cell-sim', sha256('cell-sim'), \
    'risk.Release', '\\x00000000000000000000000000000001', sha256('release'), 'release-line', \
    NULL, NULL)";
const INSERT: &str = "INSERT INTO risk.release (version, content_hash, rules, mandatory, author, \
    first_signer, first_signature, second_signer, second_signature, basis, reason) \
    VALUES (1, encode(sha256('[]'), 'hex'), '[]', '[]', $1, $2, $3, $4, $5, 'urgent', 'test')";

pub(crate) async fn release(database: Database<'_>) -> Result<(), Refused> {
    let unsigned = |signer: &str| risk::Signature {
        staff: signer.to_owned(),
        bytes: Vec::new(),
    };
    let [(one, first), (two, second)] = SIGNERS;
    let message = risk::Release {
        version: 1,
        rules: "[]".to_owned(),
        mandatory: "[]".to_owned(),
        author: AUTHOR.to_owned(),
        signatures: [unsigned(one), unsigned(two)],
        basis: risk::Basis::Urgent("test".to_owned()),
    }
    .digest();
    let sign = |number| Ok::<_, Refused>(pair(number)?.sign(&message).as_ref().to_vec());
    let (first, second) = (sign(first)?, sign(second)?);
    let address: std::net::SocketAddr = database.address.parse()?;
    let mut config = kit_db::Config::new();
    config.host(address.ip().to_string()).port(address.port());
    config.user("postgres").dbname(database.name);
    let values: [&(dyn ToSql + Sync); 5] = [&AUTHOR, &one, &first, &two, &second];
    let insert = Statement {
        text: INSERT,
        values: &values,
    };
    let holds = Statement {
        text: "SELECT count(*) = 1 FROM risk.release",
        values: &[],
    };
    if install::change(config, BEGIN, &[insert], holds).await? {
        Ok(())
    } else {
        Err("the rules of risk are there already".into())
    }
}
