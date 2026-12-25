// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Statements of the safeguarded bank accounts, taken once each and only with a chain that has
//! no gap (WAL-054).

use kit_contract::{Admitted, Declared, Module, Wire};
use kit_db::{RowId, Tx};
use kit_errors::GeneralError;

use crate::queries::PutStatement;
use crate::{About, Fault, PutStatementRequest, PutStatementResponse, WalletError, Wallets};

impl Wallets {
    pub(crate) async fn statement_for<O: Declared>(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<O>,
        request: &PutStatementRequest,
    ) -> Result<PutStatementResponse, Fault> {
        if admitted.principal().calling_module() != Some(Module::Settlement) {
            return Err(Fault::General(GeneralError::NotAllowed));
        }
        let statement = &request.statement;
        let whole = About {
            party: None,
            wallet: None,
            class: None,
        };
        self.not_stopped(tx, &whole).await?;
        let currency = statement.closing.currency();
        let listed = (currency, statement.account_id);
        if !self.settings.safeguard_accounts.contains(&listed)
            || statement.opening.currency() != currency
            || statement
                .items
                .iter()
                .any(|i| i.amount.currency() != currency)
        {
            return Err(WalletError::StatementRefused.into());
        }
        let version = i32::try_from(statement.version);
        let version = version.map_err(|_| WalletError::StatementRefused)?;
        let day = statement.business_date.to_string();
        let content = statement.write().to_string();
        let params = (
            RowId::new(statement.account_id.to_bytes()),
            day.as_str(),
            version,
            currency.code(),
            statement.opening.minor_units(),
            statement.closing.minor_units(),
            content.as_str(),
        );
        let answer = tx.optional::<PutStatement>(params).await?;
        match answer.as_ref().map(|(word,)| word.as_str()) {
            Some("done") => {
                // A statement that arrives or is corrected later gives a further version of
                // the proofs it changes (`WAL-053`).
                self.prove_again(tx, currency, statement.account_id, statement.business_date)
                    .await?;
            }
            Some("repeat") => {}
            Some("refused") => return Err(WalletError::StatementRefused.into()),
            _ => return Err(Fault::Damaged("answer")),
        }
        Ok(PutStatementResponse {
            account_id: statement.account_id,
            version: statement.version,
        })
    }
}
