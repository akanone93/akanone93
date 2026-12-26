// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Technical users of company software (BUS-101): who they are, and their end. A new one is
//! a change of two persons; its rights create what persons then approve, or see the delivery
//! of statements.

use std::collections::BTreeSet;
use std::net::IpAddr;

use kit_contract::{Admitted, Wire};
use kit_db::{Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::access::{Member, Touches, names_of};
use crate::module::{acting, one_row, read_answer};
use crate::once::Once;
use crate::queries::{RevokeSoftware, SoftwareRows};
use crate::rights::check_rights;
use crate::{
    BusinessChangeState, BusinessModule, BusinessRight, BusinessTechnicalState,
    CreateTechnicalUserRequest, CreateTechnicalUserResponse, Fault, ListTechnicalUsersRequest,
    ListTechnicalUsersResponse, RevokeTechnicalUserRequest, RevokeTechnicalUserResponse, op,
};

/// Software creates payments and files, each with a ceiling, and may see where statements
/// go; nothing else (BUS-101, §10.2).
fn check_software(member: &Member, rights: &[BusinessRight]) -> Result<(), Fault> {
    check_rights(member, rights, false, false)?;
    let fits = |right: &BusinessRight| {
        let only = |wanted| right.actions.iter().all(|action| action.code() == wanted);
        match right.service.code() {
            "payments" | "files" | "salary" => only("create") && right.max_amount.is_some(),
            "statements" => only("view"),
            _ => false,
        }
    };
    if rights.is_empty() || !rights.iter().all(fits) {
        return Err(Fault::invalid("rights"));
    }
    Ok(())
}

fn check_addresses(addresses: &[String]) -> Result<(), Fault> {
    let mut seen = BTreeSet::new();
    let fits = |text: &String| text.parse::<IpAddr>().is_ok_and(|a| !a.is_unspecified());
    if addresses.is_empty()
        || addresses.len() > 20
        || !addresses.iter().all(|a| fits(a) && seen.insert(a))
    {
        return Err(Fault::invalid("allowed_addresses"));
    }
    Ok(())
}

impl BusinessModule {
    pub(crate) async fn do_create_technical_user(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CreateTechnicalUser>,
        request: CreateTechnicalUserRequest,
    ) -> Result<CreateTechnicalUserResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::CreateTechnicalUser>();
        let member = self.require_in(tx, who, &names, Touches::default()).await?;
        check_software(&member, &request.rights)?;
        let addresses: Vec<String> = request
            .allowed_addresses
            .iter()
            .map(|address| address.as_str().to_owned())
            .collect();
        check_addresses(&addresses)?;
        let fingerprint = request.key_fingerprint.to_string();
        let payment = request.payment_key_fingerprint.as_ref();
        let payment = payment.map(ToString::to_string);
        let rights: Vec<Value> = request.rights.iter().map(Wire::write).collect();
        // The principal of the software, made here: a UUID of version 7 as every party has.
        let party = PartyId::new(self.clock.as_ref(), self.random.as_ref()).to_string();
        let payload = json!({ "party": party, "fingerprint": fingerprint, "paymentFingerprint": payment,
            "rights": rights, "addresses": addresses });
        let item = format!(
            "technical:{}",
            fingerprint.get(..64).unwrap_or(&fingerprint)
        );
        let asked = self
            .ask_confirmed(
                tx,
                admitted,
                who,
                &member.account,
                "technical_user",
                item,
                &payload,
            )
            .await?;
        let answer = CreateTechnicalUserResponse {
            change_id: asked.id,
            state: BusinessChangeState::Waiting,
            effective_at: asked.effective_at,
            content_hash: Some(asked.hash),
        };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.CreateTechnicalUser",
            "create_technical_user",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn do_revoke_technical_user(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RevokeTechnicalUser>,
        request: RevokeTechnicalUserRequest,
    ) -> Result<RevokeTechnicalUserResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::RevokeTechnicalUser>();
        let member = self.require_in(tx, who, &names, Touches::default()).await?;
        let (id, person) = (
            request.technical_user_id.to_string(),
            who.person.to_string(),
        );
        let params = (&*member.account, &*id, &*person);
        match tx.optional::<RevokeSoftware>(params).await? {
            Some((done,)) if done == "OK" => {}
            _ => return Err(Fault::not_found()),
        }
        let answer = RevokeTechnicalUserResponse {
            state: BusinessTechnicalState::Revoked,
        };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.RevokeTechnicalUser",
            "revoke_technical_user",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn do_list_technical_users(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListTechnicalUsers>,
        request: ListTechnicalUsersRequest,
    ) -> Result<ListTechnicalUsersResponse, Fault> {
        let names = names_of::<op::ListTechnicalUsers>();
        let member = self.require(ctx, acting(admitted)?, &names).await?;
        let after = request.page_token.map(|token| token.as_str().to_owned());
        let rows = ctx
            .read_boxed(|rx| {
                let params = (&*member.account, after.as_deref());
                Box::pin(async move { rx.all::<SoftwareRows>(params).await })
            })
            .await?;
        read_answer(&one_row(rows).ok_or(Fault::Damaged("answer"))?)
    }
}
