// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Tokens of phone wallets and shops (`CRD-064`, `CRD-065`). A token belongs to one card and
//! one device, and does not outlive its card.

use kit_contract::{Admitted, Declared, Wire};
use kit_db::{Context, Tx};
use kit_errors::GeneralError;
use kit_ids::{CardId, PartyId};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::life::{lost_or_stolen, own};
use crate::module::{CardModule, clean, connector, person, transaction};
use crate::ports::Said;
use crate::queries::{DeadTokens, FindToken, HolderTokens, ListTokensOf, SaveToken};
use crate::store::{
    Fault, Once, Stored, by_reference, lock, message, moment, not_found, refused, tell,
};
use crate::text::holds_card_number;
use crate::{
    CardError, CardEvent, HandleTokenChangeRequest, HandleTokenChangeResponse, ListTokensRequest,
    ListTokensResponse, RemoveTokenRequest, RemoveTokenResponse, StartWalletProvisioningRequest,
    StartWalletProvisioningResponse, op,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Token {
    connector: String,
    #[serde(rename = "token_ref")]
    reference: String,
    card_id: String,
    wallet_kind: String,
    device_label_code: Option<String>,
    state: String,
    position: i64,
    removal_unsent: bool,
}

impl Token {
    fn read(text: &str) -> Result<Self, Fault> {
        serde_json::from_str(text).map_err(|_| Fault::Damaged("token"))
    }
}

async fn put(tx: &mut Tx<'_>, token: &Token) -> Result<(), Fault> {
    let text = serde_json::to_string(token).map_err(|_| Fault::Damaged("token"))?;
    tx.run::<SaveToken>((&text,)).await?;
    Ok(())
}

async fn tell_token(tx: &mut Tx<'_>, token: &Token, state: &str) -> Result<(), Fault> {
    let data = json!({ "cardId": token.card_id, "holderKind": "phone_wallet",
        "name": token.wallet_kind, "state": state });
    tell(tx, &token.card_id, CardEvent::TokenChanged, data).await
}

async fn tokens(tx: &mut Tx<'_>, card: &str) -> Result<Vec<Token>, Fault> {
    let found = tx.all::<ListTokensOf>((card,)).await?;
    found.iter().map(|f| Token::read(&f.0)).collect()
}

/// Marks the token of a card for removal, for staff or for one who has the card.
async fn ask_removal(
    tx: &mut Tx<'_>,
    card: &str,
    wanted: &str,
    staff: bool,
    party: Option<&str>,
) -> Result<(), Fault> {
    let row = lock(tx, card).await?;
    if !staff && !party.is_some_and(|party| row.belongs_to(party)) {
        return Err(not_found());
    }
    let found = tokens(tx, &row.id).await?;
    let mut token = found
        .into_iter()
        .find(|t| t.reference == wanted)
        .ok_or_else(not_found)?;
    if token.state != "removed" {
        token.removal_unsent = true;
        put(tx, &token).await?;
    }
    Ok(())
}

/// A token and what is known of its card.
struct Dead {
    token: Token,
    card_ref: Option<String>,
    state: String,
    block_reason: Option<String>,
    successor: Option<(String, String)>,
}

impl CardModule {
    pub(crate) async fn provision(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::StartWalletProvisioning>,
        request: StartWalletProvisioningRequest,
    ) -> Result<StartWalletProvisioningResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let party = person(admitted)?.to_string();
        let row = self.card_now(ctx, &request.card_id.to_string()).await?;
        if row.holder != party {
            return Err(not_found());
        }
        // The key is taken for this content; the data itself is kept nowhere.
        let taken = once.clone();
        transaction(
            &self.boundaries,
            ctx,
            "card.StartWalletProvisioning",
            move |tx| {
                let once = taken.clone();
                Box::pin(async move {
                    if once.first(tx).await?.is_none() {
                        once.pending(tx, "").await?;
                    }
                    Ok(())
                })
            },
        )
        .await?;
        let card_ref = row
            .processor_ref
            .as_deref()
            .filter(|_| row.state == "active");
        let card_ref = card_ref.ok_or_else(|| refused(CardError::WalletProvisioning))?;
        let written = request.write();
        let field = |name: &str| {
            written
                .get(name)
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        let (processor, key) = (&self.parts.processor, once.scoped_key());
        let said = processor
            .start_provisioning(&key, card_ref, field("phoneWallet"), field("deviceData"))
            .await;
        match said {
            Said::Done(data) if !holds_card_number(&Value::String(data.clone())) => {
                message(json!({ "provisioningData": data }))
            }
            Said::Done(_) | Said::Refused => Err(refused(CardError::WalletProvisioning)),
            Said::Unconfirmed => Err(refused(CardError::ProcessorUnavailable)),
        }
    }

    pub(crate) async fn tokens_of<O: Declared + Send + Sync + 'static>(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<O>,
        request: ListTokensRequest,
    ) -> Result<ListTokensResponse, Fault> {
        let card = request.card_id;
        let found = transaction(&self.boundaries, ctx, "card.ListTokens", move |tx| {
            Box::pin(async move {
                let row = own(tx, admitted, card).await?;
                tokens(tx, &row.id).await
            })
        })
        .await?;
        let entries: Vec<Value> = found
            .iter()
            .map(|t| {
                json!({ "tokenRef": t.reference, "walletKind": t.wallet_kind,
                "state": t.state })
            })
            .collect();
        message(json!({ "entries": entries, "asOf": moment(self.now_ms())? }))
    }

    pub(crate) async fn remove_token_of(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::RemoveToken>,
        request: RemoveTokenRequest,
    ) -> Result<RemoveTokenResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let card: CardId = request.card_id;
        let wanted = request.token_ref.as_str().to_owned();
        let holder = admitted.principal().party().map(|p| p.to_string());
        let staff = crate::module::is_staff(admitted);
        let (id, token, first) = (card.to_string(), wanted.clone(), once.clone());
        let done = transaction(&self.boundaries, ctx, "card.RemoveToken", move |tx| {
            let (id, wanted, holder) = (id.clone(), token.clone(), holder.clone());
            let once = first.clone();
            Box::pin(async move {
                let stored = once.stored::<RemoveTokenResponse>(tx).await?;
                if let Stored::Answered(answer) = stored {
                    return Ok(Some(*answer));
                }
                let party = holder.filter(|_| !staff);
                ask_removal(tx, &id, &wanted, staff, party.as_deref()).await?;
                once.pending(tx, &id).await?;
                Ok(None)
            })
        })
        .await?;
        if let Some(first) = done {
            return Ok(first);
        }
        self.sweep_tokens(ctx).await?;
        let id = card.to_string();
        let left = transaction(&self.boundaries, ctx, "card.RemoveToken", move |tx| {
            let id = id.clone();
            Box::pin(async move { tokens(tx, &id).await })
        })
        .await?;
        if left
            .iter()
            .any(|t| t.reference == wanted && t.state != "removed")
        {
            // It stays due; nothing is said to be done.
            return Err(refused(CardError::ProcessorUnavailable));
        }
        let answer: RemoveTokenResponse = message(json!({ "state": "removed" }))?;
        transaction(&self.boundaries, ctx, "card.RemoveToken", move |tx| {
            let (once, answer) = (once.clone(), answer.clone());
            Box::pin(async move { once.finalise(tx, answer).await })
        })
        .await
    }

    /// Marks every token of the holder for removal, for a phone that is lost or replaced.
    ///
    /// # Errors
    /// That the database did not answer.
    pub async fn remove_tokens_of(
        &self,
        ctx: &mut Context,
        holder: PartyId,
    ) -> Result<(), CardError> {
        let party = holder.to_string();
        transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let party = party.clone();
            Box::pin(async move { Ok(tx.run::<HolderTokens>((&party,)).await?) })
        })
        .await
        .map_err(|_: Fault| CardError::ProcessorUnavailable)?;
        let _ = self.sweep_tokens(ctx).await;
        Ok(())
    }

    /// Removes the tokens that are to go, or moves them to the card that replaces theirs.
    pub(crate) async fn sweep_tokens(&self, ctx: &mut Context) -> Result<(), Fault> {
        let found = transaction(&self.boundaries, ctx, "card.Sweep", |tx| {
            Box::pin(async move { Ok(tx.all::<DeadTokens>(()).await?) })
        })
        .await?;
        for (text, card_ref, state, block_reason, id, new_ref) in found {
            let dead = Dead {
                token: Token::read(&text)?,
                card_ref,
                state,
                block_reason,
                successor: id.zip(new_ref),
            };
            self.end_token(ctx, dead).await?;
        }
        Ok(())
    }

    async fn end_token(&self, ctx: &mut Context, dead: Dead) -> Result<(), Fault> {
        let mut token = dead.token;
        let processor = &self.parts.processor;
        let renewed = dead.state == "replaced"
            && !lost_or_stolen(dead.block_reason.as_deref())
            && !token.removal_unsent;
        let mut moved = false;
        if let Some((id, new_ref)) = dead.successor.filter(|_| renewed) {
            match processor.move_token(&token.reference, &new_ref).await {
                Said::Done(()) => {
                    token.card_id = id;
                    moved = true;
                }
                Said::Refused => {}
                Said::Unconfirmed => return Ok(()),
            }
        }
        if !moved {
            let Some(card_ref) = dead.card_ref else {
                return Ok(());
            };
            if processor.remove_token(&card_ref, &token.reference).await != Said::Done(()) {
                return Ok(());
            }
            "removed".clone_into(&mut token.state);
            token.removal_unsent = false;
        }
        transaction(&self.boundaries, ctx, "card.Sweep", move |tx| {
            let token = token.clone();
            Box::pin(async move {
                lock(tx, &token.card_id).await?;
                put(tx, &token).await?;
                tell_token(tx, &token, &token.state).await
            })
        })
        .await
    }

    pub(crate) async fn token_change(
        &self,
        ctx: &mut Context,
        admitted: &Admitted<op::HandleTokenChange>,
        request: HandleTokenChangeRequest,
    ) -> Result<HandleTokenChangeResponse, Fault> {
        let once = Once::of(admitted, &clean(&request)?)?;
        let (module, processor) = (self.clone(), connector(admitted));
        let answer = transaction(&self.boundaries, ctx, "card.HandleTokenChange", move |tx| {
            let (module, once, processor) = (module.clone(), once.clone(), processor.clone());
            let request = request.clone();
            Box::pin(async move {
                if let Some(first) = once.answered::<HandleTokenChangeResponse>(tx).await? {
                    return Ok(first);
                }
                module.take_token(tx, &processor, &request).await?;
                once.answer(tx, message(json!({ "accepted": true }))?).await
            })
        })
        .await?;
        let _ = self.sweep_tokens(ctx).await;
        Ok(answer)
    }

    async fn take_token(
        &self,
        tx: &mut Tx<'_>,
        processor: &str,
        request: &HandleTokenChangeRequest,
    ) -> Result<(), Fault> {
        let invalid = |field| Fault::General(GeneralError::InvalidRequest { field });
        let position = request.position.as_str().parse::<i64>();
        let position = position.map_err(|_| invalid("position"))?;
        let state = request.state.as_str();
        if !["active", "suspended", "removed"].contains(&state) {
            return Err(invalid("state"));
        }
        let id = by_reference(tx, processor, request.card_ref.as_str()).await?;
        let row = lock(tx, &id).await?;
        let reference = request.token_ref.as_str();
        let found = tx.optional::<FindToken>((processor, reference)).await?;
        let found = found.map(|f| Token::read(&f.0)).transpose()?;
        let device = request
            .device_label_code
            .as_ref()
            .map(kit_contract::Code::as_str);
        let kind = request.wallet_kind.as_ref().map(kit_contract::Code::as_str);
        let mut token = match found {
            Some(token) => {
                let other_device = device.is_some() && device != token.device_label_code.as_deref();
                if token.card_id != row.id || other_device {
                    self.parts.alerts.raise("card.tokenElsewhere", &row.id);
                    return Err(invalid("token_ref"));
                }
                // A repeated or older report changes nothing, and nothing removed returns.
                if position <= token.position || token.state == "removed" {
                    return Ok(());
                }
                token
            }
            None => Token {
                connector: processor.to_owned(),
                reference: reference.to_owned(),
                card_id: row.id.clone(),
                wallet_kind: kind.unwrap_or("unknown").to_owned(),
                device_label_code: device.map(str::to_owned),
                state: String::new(),
                position: 0,
                removal_unsent: false,
            },
        };
        let changed = token.state != state;
        state.clone_into(&mut token.state);
        token.position = position;
        token.removal_unsent &= state != "removed";
        put(tx, &token).await?;
        if changed {
            tell_token(tx, &token, state).await?;
        }
        Ok(())
    }
}
