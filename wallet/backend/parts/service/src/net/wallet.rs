// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Questions to `wallets`.

use kit_contract::{Value, Wire as _};
use kit_money::{Currency, Money};
use kit_program::ask::NotDone;
use serde_json::json;

use super::{
    CLOSE_WALLET, GET_BALANCE, GET_WALLET, LIFT_RESTRICTION, LIST_WALLETS, Net, OPEN_WALLET,
    SET_RESTRICTION, keyed, text, unread,
};

/// A wallet as its module describes it.
#[derive(Clone)]
pub(crate) struct Wallet {
    pub(crate) id: String,
    /// The words of the kind and purpose, such as `CUSTOMER` and `MAIN`.
    pub(crate) kind: String,
    pub(crate) purpose: String,
    pub(crate) owner: Option<String>,
    pub(crate) party: Option<String>,
    pub(crate) currency: Currency,
    pub(crate) number: String,
    pub(crate) state: String,
    /// Whether money may come in, and whether it may go out.
    pub(crate) takes: bool,
    pub(crate) gives: bool,
    pub(crate) main: bool,
    pub(crate) etag: String,
}

impl Wallet {
    fn of(value: &Value) -> Option<Self> {
        let state = text(value, "state")?;
        let state = state.strip_prefix("WALLET_STATE_")?.to_owned();
        let open = matches!(state.as_str(), "ACTIVE" | "RESTRICTED");
        let blocked = text(value, "blockedSides")?;
        let (takes, gives) = match blocked.as_str() {
            "WALLET_SIDES_NONE" => (true, true),
            "WALLET_SIDES_OUTGOING" => (true, false),
            "WALLET_SIDES_INCOMING" => (false, true),
            "WALLET_SIDES_BOTH" => (false, false),
            _ => return None,
        };
        Some(Self {
            id: text(value, "id")?,
            kind: text(value, "kind")?
                .strip_prefix("WALLET_KIND_")?
                .to_owned(),
            purpose: text(value, "purpose")?
                .strip_prefix("WALLET_PURPOSE_")?
                .to_owned(),
            owner: text(value, "ownerRef"),
            party: text(value, "partyId"),
            currency: Currency::parse(&text(value, "currency")?).ok()?,
            number: text(value, "number")?,
            state,
            takes: open && takes,
            gives: open && gives,
            main: value.get("isDefault").and_then(Value::as_bool) == Some(true),
            etag: text(value, "etag")?,
        })
    }
}

/// The wallet that is to be opened.
pub(crate) struct Opening<'a> {
    pub(crate) kind: &'a str,
    pub(crate) purpose: &'a str,
    pub(crate) currency: &'a str,
    pub(crate) owner: &'a str,
    pub(crate) party: Option<&'a str>,
    pub(crate) owner_kind: &'a str,
    pub(crate) level: &'a str,
}

impl Net {
    /// The wallet, or nothing for an unknown one.
    pub(crate) async fn wallet(&self, id: &str) -> Result<Option<Wallet>, NotDone> {
        match self.read(GET_WALLET, json!({"walletId": id})).await {
            Ok(answer) => {
                let wallet = answer.get("wallet").and_then(Wallet::of);
                wallet.map(Some).ok_or_else(unread)
            }
            Err(fault) if fault.is(4) => Ok(None),
            Err(fault) => Err(fault),
        }
    }

    /// All wallets that fit this filter, such as `{"partyId": …}`. More than the pages hold
    /// are no answer.
    pub(crate) async fn wallets(&self, mut filter: Value) -> Result<Vec<Wallet>, NotDone> {
        let mut found = Vec::new();
        for _ in 0..PAGES {
            let answer = self.read(LIST_WALLETS, filter.clone()).await?;
            let rows = answer.get("wallets").and_then(Value::as_array);
            for row in rows.map_or(&[][..], Vec::as_slice) {
                found.push(Wallet::of(row).ok_or_else(unread)?);
            }
            let Some(next) = text(&answer, "nextPageToken") else {
                return Ok(found);
            };
            let fields = filter.as_object_mut().ok_or_else(unread)?;
            fields.insert("pageToken".to_owned(), next.into());
        }
        Err(unread())
    }

    /// The booked and the available amount of a wallet, never an old reading.
    pub(crate) async fn balance(&self, wallet: &str) -> Result<(Money, Money), NotDone> {
        let answer = self.read(GET_BALANCE, json!({"walletId": wallet})).await?;
        let read = || {
            let balance = answer.get("balance")?;
            let money = |name: &str| Money::accept(balance.get(name)?.clone()).ok();
            let stale = balance.get("stale").and_then(Value::as_bool) == Some(true);
            let found = (money("booked")?, money("available")?);
            (!stale).then_some(found)
        };
        read().ok_or_else(unread)
    }

    pub(crate) async fn open_wallet(
        &self,
        key: [u8; 16],
        opening: &Opening<'_>,
    ) -> Result<Wallet, NotDone> {
        let mut body = json!({
            "kind": format!("WALLET_KIND_{}", opening.kind),
            "purpose": format!("WALLET_PURPOSE_{}", opening.purpose),
            "currency": opening.currency,
            "ownerRef": opening.owner,
            "ownerKind": opening.owner_kind,
            "level": opening.level,
        });
        if let (Some(party), Some(fields)) = (opening.party, body.as_object_mut()) {
            fields.insert("partyId".to_owned(), party.into());
        }
        let answer = self.act(OPEN_WALLET, &keyed(key)?, body).await?;
        answer.get("wallet").and_then(Wallet::of).ok_or_else(unread)
    }

    pub(crate) async fn close_wallet(
        &self,
        key: [u8; 16],
        wallet: &Wallet,
        reason: &str,
    ) -> Result<(), NotDone> {
        let body = json!({"walletId": wallet.id, "etag": wallet.etag, "reasonCode": reason});
        self.act(CLOSE_WALLET, &keyed(key)?, body).await.map(|_| ())
    }

    /// Stops both sides of a wallet for a service and gives the identifier of the stop.
    pub(crate) async fn restrict(
        &self,
        key: [u8; 16],
        wallet: &str,
        reason: &str,
    ) -> Result<String, NotDone> {
        let body = json!({"walletId": wallet, "source": "WALLET_RESTRICTION_SOURCE_SERVICE",
            "side": "WALLET_RESTRICTION_SIDE_BOTH", "reasonCode": reason, "reasonClass": reason});
        let answer = self.act(SET_RESTRICTION, &keyed(key)?, body).await?;
        let restriction = answer.get("restriction").ok_or_else(unread)?;
        text(restriction, "id").ok_or_else(unread)
    }

    /// The active stops of a service on a wallet with this reason.
    pub(crate) async fn restrictions(
        &self,
        wallet: &str,
        reason: &str,
    ) -> Result<Vec<String>, NotDone> {
        let answer = self.read(GET_WALLET, json!({"walletId": wallet})).await?;
        let rows = answer.get("restrictions").and_then(Value::as_array);
        let rows = rows.map_or(&[][..], Vec::as_slice).iter();
        let own = rows.filter(|row| {
            text(row, "source").as_deref() == Some("WALLET_RESTRICTION_SOURCE_SERVICE")
                && text(row, "state").as_deref() == Some("WALLET_RESTRICTION_STATE_ACTIVE")
                && text(row, "reasonCode").as_deref() == Some(reason)
        });
        own.map(|row| text(row, "id"))
            .collect::<Option<_>>()
            .ok_or_else(unread)
    }

    pub(crate) async fn lift(
        &self,
        key: [u8; 16],
        restriction: &str,
        reason: &str,
    ) -> Result<(), NotDone> {
        let body = json!({"restrictionId": restriction, "reasonCode": reason});
        self.act(LIFT_RESTRICTION, &keyed(key)?, body)
            .await
            .map(|_| ())
    }
}

/// The most pages that one question reads.
const PAGES: u8 = 10;
