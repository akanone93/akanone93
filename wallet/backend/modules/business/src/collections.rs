// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Collections from many payers (BUS-080 to BUS-083).

use kit_contract::Admitted;
use kit_db::{Context, Tx};
use kit_flow::{Boundary, Moment};
use kit_money::{Currency, Money};
use serde_json::{Value, json};

use crate::access::names_of;
use crate::billing::{json_of, number_of};
use crate::invoices::refused;
use crate::module::{accept, acting, one_row, read_answer, said};
use crate::once::Once;
use crate::queries::{
    CollectionChange, CollectionClose, CollectionCreate, CollectionGet, CollectionHead,
    CollectionList,
};
use crate::{
    BusinessCollectionState, BusinessModule, BusinessPayer, ChangeCollectionRequest,
    ChangeCollectionResponse, CloseCollectionRequest, CloseCollectionResponse,
    CreateCollectionRequest, CreateCollectionResponse, Fault, GetCollectionRequest,
    GetCollectionResponse, ListCollectionsRequest, ListCollectionsResponse, op,
};

/// A collection within the accounts that the right covers; one outside them does not exist.
struct Found {
    wallet: String,
    currency: Currency,
    largest: i64,
}

async fn found(
    tx: &mut Tx<'_>,
    account: &str,
    wallets: &[String],
    id: &str,
) -> Result<Found, Fault> {
    let wallets: Vec<&str> = wallets.iter().map(String::as_str).collect();
    let row = tx
        .optional::<CollectionHead>((account, &wallets, id))
        .await?;
    let value = json_of(&row.ok_or(Fault::not_found())?.0)?;
    let currency = Currency::parse(said(&value, "currency"));
    Ok(Found {
        wallet: said(&value, "wallet").to_owned(),
        currency: currency.map_err(|_| Fault::Damaged("currency"))?,
        largest: number_of(&value, "largest")?,
    })
}

impl BusinessModule {
    /// The entries as the database takes them, with a reference for each new line, and the
    /// largest amount among them, against which the ceiling is checked.
    fn entries(
        &self,
        currency: Currency,
        payers: &[BusinessPayer],
    ) -> Result<(Vec<Value>, i64), Fault> {
        let invalid = || Fault::invalid("payers");
        if payers.is_empty() {
            return Err(invalid());
        }
        let mut largest = 0;
        let mut entries = Vec::with_capacity(payers.len());
        for payer in payers {
            let amount = payer.amount;
            let fits = payer.remove || (amount.currency() == currency && amount.minor_units() > 0);
            let new = payer.line.is_none() && !payer.remove;
            // The module gives the references and counts what was paid.
            if !fits || payer.paid.is_some() || (new && payer.reference.is_some()) {
                return Err(invalid());
            }
            if !payer.remove {
                largest = largest.max(amount.minor_units());
            }
            entries.push(json!({
                "line": payer.line,
                "payer": payer.payer_ref.to_string(),
                "amount": amount.minor_units(),
                "remove": payer.remove,
                "reference": new.then(|| self.random_reference()),
            }));
        }
        Ok((entries, largest))
    }

    pub(crate) async fn do_create_collection(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CreateCollection>,
        request: CreateCollectionRequest,
    ) -> Result<CreateCollectionResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::CreateCollection>();
        let (member, wallets) = self.writer(tx, who, &names).await?;
        let wallet = wallets.first().ok_or(Fault::not_allowed())?;
        let title = request.title_ref.to_string();
        let mut owned: Vec<String> = request
            .payers
            .iter()
            .map(|p| p.payer_ref.to_string())
            .collect();
        owned.push(title.clone());
        self.owned(who.organisation, &owned).await?;
        let currency = self.currency_of(wallet).await?;
        if request.payers.iter().any(|p| p.remove || p.line.is_some()) {
            return Err(Fault::invalid("payers"));
        }
        let (payers, largest) = self.entries(currency, &request.payers)?;
        let amount = Money::new(currency, largest);
        self.touching(tx, who, &names, wallet, amount).await?;
        let due = request.due_date.map(|d| d.to_string());
        let body = json!({ "title": title, "currency": currency.code(), "due": due,
            "payers": payers })
        .to_string();
        let (id, actor) = (self.new_uuid(), who.actor());
        let params = (&*id, &*member.account, &**wallet, &*body, &*actor);
        let row = tx.optional::<CollectionCreate>(params).await?;
        let made = json_of(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        let answer: CreateCollectionResponse = accept(json!({ "collection": made }))?;
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.CreateCollection",
            "create_collection",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn do_change_collection(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::ChangeCollection>,
        request: ChangeCollectionRequest,
    ) -> Result<ChangeCollectionResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::ChangeCollection>();
        let (member, wallets) = self.writer(tx, who, &names).await?;
        let id = request.collection_id.to_string();
        let old = found(tx, &member.account, &wallets, &id).await?;
        let (payers, largest) = self.entries(old.currency, &request.payers)?;
        let amount = Money::new(old.currency, largest.max(old.largest));
        self.touching(tx, who, &names, &old.wallet, amount).await?;
        let owned: Vec<String> = request
            .payers
            .iter()
            .map(|p| p.payer_ref.to_string())
            .collect();
        self.owned(who.organisation, &owned).await?;
        let (body, actor) = (Value::Array(payers).to_string(), who.actor());
        let params = (&*member.account, &*id, &*body, &*actor);
        let row = tx.optional::<CollectionChange>(params).await?;
        let told = json_of(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        refused(said(&told, "outcome"))?;
        // Read again, so that the counts are those after the change.
        let scope: Vec<&str> = wallets.iter().map(String::as_str).collect();
        let row = tx
            .optional::<CollectionHead>((&member.account, &scope, &id))
            .await?;
        let after = json_of(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        let answer: ChangeCollectionResponse =
            accept(json!({ "collection": after.get("collection") }))?;
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.ChangeCollection",
            "change_collection",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn do_close_collection(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::CloseCollection>,
        request: CloseCollectionRequest,
    ) -> Result<CloseCollectionResponse, Fault> {
        let who = acting(admitted)?;
        let once = Once::of(admitted, &request)?;
        if let Some(answer) = once.first(tx).await? {
            return Ok(answer);
        }
        let names = names_of::<op::CloseCollection>();
        let (member, wallets) = self.writer(tx, who, &names).await?;
        let id = request.collection_id.to_string();
        let old = found(tx, &member.account, &wallets, &id).await?;
        let amount = Money::new(old.currency, old.largest);
        self.touching(tx, who, &names, &old.wallet, amount).await?;
        let actor = who.actor();
        let params = (&*member.account, &*id, request.cancel, &*actor);
        let row = tx.optional::<CollectionClose>(params).await?;
        refused(&row.ok_or(Fault::Damaged("answer"))?.0)?;
        let state = if request.cancel {
            BusinessCollectionState::Cancelled
        } else {
            BusinessCollectionState::Closed
        };
        let answer = CloseCollectionResponse { state };
        once.keep(tx, &answer).await?;
        self.boundaries.step_boundary(Boundary::new(
            "business.CloseCollection",
            "close_collection",
            Moment::BeforeChange,
        ));
        Ok(answer)
    }

    pub(crate) async fn do_list_collections(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::ListCollections>,
        request: ListCollectionsRequest,
    ) -> Result<ListCollectionsResponse, Fault> {
        let (member, wallets) = self.reader(ctx, admitted).await?;
        let after = request.page_token.map(|t| t.as_str().to_owned());
        let rows = ctx
            .read_boxed(|rx| {
                let (account, wallets) = (&member.account, &wallets);
                let after = after.as_deref();
                Box::pin(async move {
                    let wallets: Vec<&str> = wallets.iter().map(String::as_str).collect();
                    rx.all::<CollectionList>((account, &wallets, after)).await
                })
            })
            .await?;
        read_answer(&one_row(rows).ok_or(Fault::Damaged("answer"))?)
    }

    pub(crate) async fn do_get_collection(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::GetCollection>,
        request: GetCollectionRequest,
    ) -> Result<GetCollectionResponse, Fault> {
        let (member, wallets) = self.reader(ctx, admitted).await?;
        let id = request.collection_id.to_string();
        // A token that this list never gave is as good as none.
        let after = request.page_token.map(|t| t.as_str().to_owned());
        let after = after.filter(|a| a.parse::<i32>().is_ok());
        let rows = ctx
            .read_boxed(|rx| {
                let (account, wallets, id) = (&member.account, &wallets, &id);
                let after = after.as_deref();
                Box::pin(async move {
                    let wallets: Vec<&str> = wallets.iter().map(String::as_str).collect();
                    rx.all::<CollectionGet>((account, &wallets, id, after))
                        .await
                })
            })
            .await?;
        read_answer(&one_row(rows).ok_or(Fault::not_found())?)
    }
}
