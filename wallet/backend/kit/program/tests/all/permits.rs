// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The small module of the attack tests: a write, an act and a read.

use std::sync::atomic::{AtomicU32, Ordering};

use kit_contract::shared::queue::{WithdrawRequest, WithdrawResponse};
use kit_contract::{
    Access, Admitted, Approval, Assurance, Caller, DbStore, Effect, Halt, Module, NoError,
    Operation, Refusal, Store,
};
use kit_db::{Context, RowId};
use kit_errors::{Failure, GeneralError};

kit_db::module!(
    /// The storage of the test module.
    pub Vouchers = "permits"
);

kit_db::shared_queries! {
    list = voucher_checks;
    /// Adds under a key.
    write Put = "tests/queries/test_add.sql": (RowId, &'a str) -> ();
    /// What stands under a key.
    read Find = "tests/queries/test_find.sql": (RowId) -> (String);
    /// How many there are.
    read CountAll = "tests/queries/test_count.sql": () -> (i64);
}

const ACCESS: &[Access] = &[
    Access::new(Caller::Customer, &[Approval::Session]),
    Access::new(Caller::Business, &[Approval::Session]),
    Access::new(Caller::Staff, &[Approval::Session]),
    Access::modules(&[Module::Cards], &[Approval::None]),
];

const fn declared(name: &'static str, full_name: &'static str, effect: Effect) -> Operation {
    Operation {
        name,
        full_name,
        effect,
        access: ACCESS,
        permissions: &["company.user"],
        feature: "",
        assurance: Assurance::Al0,
        steps: &[],
        acts: &[],
        confirmation: "",
        part: "",
        takes_id: false,
    }
}

// A pass only names an operation that exists: the full names are real ones.
const ADD: Operation = declared("Add", "message.SetPreferences", Effect::Writes);
const SPEND: Operation = declared("Spend", "message.TestTemplate", Effect::Acts);
const COUNT: Operation = declared("Count", "message.GetPreferences", Effect::Reads);

kit_contract::interface! {
    /// The test module.
    pub trait VoucherApi, VoucherDoor, NoError {
        writes Add(ADD) fn add(WithdrawRequest) -> WithdrawResponse;
        acts Spend(SPEND) fn spend(WithdrawRequest) -> WithdrawResponse;
        reads Count(COUNT) fn count(WithdrawRequest) -> WithdrawResponse;
    }
}

#[derive(Default)]
pub(crate) struct Module_(pub(crate) AtomicU32);

fn internal(error: kit_db::DbError) -> Refusal<NoError> {
    Failure::internal(error).into()
}

impl VoucherApi for Module_ {
    type Store = DbStore;

    async fn add(
        &self,
        tx: &mut <DbStore as Store>::Transaction<'_>,
        admitted: &Admitted<op::Add>,
        request: WithdrawRequest,
    ) -> Result<WithdrawResponse, Refusal<NoError>> {
        let key = admitted.key().expect("a change has a key").to_string();
        let key = key.replace('-', "");
        let key = RowId::new(u128::from_str_radix(&key, 16).unwrap().to_be_bytes());
        let item = request.id.as_str();
        let put = tx.run::<Put<Vouchers>>((key, item));
        if put.await.map_err(internal)? == 0 {
            let found = tx.optional::<Find<Vouchers>>((key,)).await;
            if found.map_err(internal)?.map(|row| row.0).as_deref() != Some(item) {
                return Err(Failure::from(GeneralError::KeyReused).into());
            }
        }
        Ok(WithdrawResponse {})
    }

    async fn spend(
        &self,
        _: &mut Context,
        _: &Admitted<op::Spend>,
        _: WithdrawRequest,
    ) -> Result<WithdrawResponse, Halt<NoError>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(WithdrawResponse {})
    }

    async fn count(
        &self,
        _: &mut Context,
        _: &Admitted<op::Count>,
        _: WithdrawRequest,
    ) -> Result<WithdrawResponse, Refusal<NoError>> {
        Ok(WithdrawResponse {})
    }
}
