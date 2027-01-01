// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Questions to `wallets`.

use kit_contract::{UuidText, Value, Wire as _};
use kit_ids::Instant;
use kit_money::{Currency, Money};
use kit_program::ask::NotDone;
use serde_json::json;

use super::party::PAGES;
use super::{
    CLOSE_WALLET, GET_BALANCE, GET_WALLET, LIFT_RESTRICTION, LIST_ENTRIES, LIST_WALLETS, Net,
    OPEN_WALLET, SET_RESTRICTION, step, text, unread,
};

/// A wallet as its module describes it.
#[derive(Clone)]
pub(crate) struct Wallet {
    pub(crate) id: String,
    /// The word of the kind, such as `CUSTOMER`.
    pub(crate) kind: String,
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

/// Money that is reserved.
pub(crate) struct Held {
    pub(crate) amount: Money,
    /// The word of the reason, such as `PAYMENT`.
    pub(crate) reason: String,
    pub(crate) ends_at: Option<Instant>,
}

/// What a wallet holds at a time.
pub(crate) struct Position {
    pub(crate) booked: Money,
    pub(crate) available: Money,
    pub(crate) as_of: Instant,
    pub(crate) holds: Vec<Held>,
}

fn money(value: &Value, name: &str) -> Option<Money> {
    Money::accept(value.get(name)?.clone()).ok()
}

impl Position {
    fn of(value: &Value) -> Option<Self> {
        if value.get("stale").and_then(Value::as_bool) == Some(true) {
            return None;
        }
        let holds = value.get("holds").and_then(Value::as_array);
        let holds = holds.map_or(&[][..], Vec::as_slice).iter().map(|row| {
            let ends_at = row.get("expiresAt").cloned().map(Instant::accept);
            Some(Held {
                amount: money(row, "amount")?,
                reason: text(row, "reason")?
                    .strip_prefix("WALLET_HOLD_REASON_")?
                    .to_owned(),
                ends_at: ends_at.transpose().ok()?,
            })
        });
        Some(Self {
            booked: money(value, "booked")?,
            available: money(value, "available")?,
            as_of: Instant::accept(value.get("asOf")?.clone()).ok()?,
            holds: holds.collect::<Option<_>>()?,
        })
    }
}

/// An entry of a wallet.
pub(crate) struct Line {
    pub(crate) id: String,
    pub(crate) movement: Option<String>,
    pub(crate) kind: String,
    pub(crate) incoming: bool,
    pub(crate) amount: Money,
    /// The booked balance after it.
    pub(crate) after: Money,
    pub(crate) business_date: String,
}

impl Line {
    fn of(value: &Value) -> Option<Self> {
        Some(Self {
            id: text(value, "entryId")?,
            movement: text(value, "movementId"),
            kind: text(value, "type")?,
            incoming: match text(value, "side")?.as_str() {
                "WALLET_ENTRY_SIDE_INCOMING" => true,
                "WALLET_ENTRY_SIDE_OUTGOING" => false,
                _ => return None,
            },
            amount: money(value, "amount")?,
            after: money(value, "bookedAfter")?,
            business_date: text(value, "businessDate")?,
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
    /// What the person, or two of the staff, have done for it; without it nothing is opened.
    pub(crate) evidence: &'a [String],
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

    /// The booked and the available amount of a wallet with its holds, never an old reading.
    pub(crate) async fn position(&self, wallet: &str) -> Result<Position, NotDone> {
        let answer = self.read(GET_BALANCE, json!({"walletId": wallet})).await?;
        let found = answer.get("balance").and_then(Position::of);
        found.ok_or_else(unread)
    }

    /// The booked and the available amount alone.
    pub(crate) async fn balance(&self, wallet: &str) -> Result<(Money, Money), NotDone> {
        let found = self.position(wallet).await?;
        Ok((found.booked, found.available))
    }

    /// The entries of a wallet, newest first, down to the business date `first`, and the time
    /// up to which they are complete. More than the pages hold are no answer.
    pub(crate) async fn lines(
        &self,
        wallet: &str,
        first: Option<&str>,
    ) -> Result<(Vec<Line>, Instant), NotDone> {
        let mut found = Vec::new();
        let mut body = json!({"walletId": wallet, "pageSize": 100});
        let mut complete = None;
        for _ in 0..PAGES {
            let answer = self.read(LIST_ENTRIES, body.clone()).await?;
            let as_of = answer.get("asOf").cloned().ok_or_else(unread)?;
            let as_of = Instant::accept(as_of).map_err(|_| unread())?;
            // An entry that comes in between may be missing on a later page.
            let complete = *complete.get_or_insert(as_of);
            let rows = answer.get("entries").and_then(Value::as_array);
            for row in rows.map_or(&[][..], Vec::as_slice) {
                let line = Line::of(row).ok_or_else(unread)?;
                if first.is_some_and(|first| line.business_date.as_str() < first) {
                    return Ok((found, complete));
                }
                found.push(line);
            }
            let Some(next) = text(&answer, "nextPageToken") else {
                return Ok((found, complete));
            };
            let fields = body.as_object_mut().ok_or_else(unread)?;
            fields.insert("pageToken".to_owned(), next.into());
        }
        Err(unread())
    }

    /// The booked balance at the end of a business date.
    pub(crate) async fn closing(&self, wallet: &str, date: &str) -> Result<Money, NotDone> {
        let known = self.wallet(wallet).await?.ok_or_else(unread)?;
        let mut body = json!({"walletId": wallet, "pageSize": 100});
        for _ in 0..PAGES {
            let answer = self.read(LIST_ENTRIES, body.clone()).await?;
            let rows = answer.get("entries").and_then(Value::as_array);
            // The newest comes first.
            for row in rows.map_or(&[][..], Vec::as_slice) {
                let line = Line::of(row).ok_or_else(unread)?;
                if line.business_date.as_str() <= date {
                    return Ok(line.after);
                }
            }
            let Some(next) = text(&answer, "nextPageToken") else {
                return Ok(Money::new(known.currency, 0));
            };
            let fields = body.as_object_mut().ok_or_else(unread)?;
            fields.insert("pageToken".to_owned(), next.into());
        }
        Err(unread())
    }

    pub(crate) async fn open_wallet(
        &self,
        key: &UuidText,
        opening: &Opening<'_>,
    ) -> Result<Wallet, NotDone> {
        let mut body = json!({
            "kind": format!("WALLET_KIND_{}", opening.kind),
            "purpose": format!("WALLET_PURPOSE_{}", opening.purpose),
            "currency": opening.currency,
            "ownerRef": opening.owner,
            "ownerKind": opening.owner_kind,
            "level": opening.level,
            "evidence": opening.evidence,
        });
        if let (Some(party), Some(fields)) = (opening.party, body.as_object_mut()) {
            fields.insert("partyId".to_owned(), party.into());
        }
        let answer = self.act(OPEN_WALLET, key, body).await?;
        answer.get("wallet").and_then(Wallet::of).ok_or_else(unread)
    }

    /// Closes a wallet for good; `false` while it holds money. Again it changes nothing.
    pub(crate) async fn end_wallet(&self, wallet: &str, reason: &str) -> Result<bool, NotDone> {
        let found = self.wallet(wallet).await?.ok_or_else(unread)?;
        if found.state == "CLOSED" {
            return Ok(true);
        }
        let key = step(&["close_wallet", wallet, &found.etag])?;
        let body = json!({"walletId": wallet, "etag": found.etag, "reasonCode": reason});
        match self.act(CLOSE_WALLET, &key, body).await {
            Ok(_) => Ok(true),
            // `ACCOUNT_NOT_EMPTY`.
            Err(fault) if fault.is(1010) => Ok(false),
            Err(fault) => Err(fault),
        }
    }

    /// Sets the stop of a service on a side of a wallet, or lifts it. What already stands as
    /// asked is left alone.
    pub(crate) async fn stopped(
        &self,
        wallet: &str,
        side: &str,
        reason: &str,
        on: bool,
    ) -> Result<(), NotDone> {
        self.stopped_for(wallet, side, (reason, None), on).await
    }

    /// As [`Net::stopped`] for one case: the stop of another case is never touched.
    pub(crate) async fn stopped_for(
        &self,
        wallet: &str,
        side: &str,
        (reason, case): (&str, Option<&str>),
        on: bool,
    ) -> Result<(), NotDone> {
        let standing = self.restrictions(wallet, reason, case).await?;
        if !on {
            for restriction in standing {
                let key = step(&["lift", &restriction])?;
                let body = json!({"restrictionId": restriction, "reasonCode": reason});
                self.act(LIFT_RESTRICTION, &key, body).await?;
            }
            return Ok(());
        }
        if !standing.is_empty() {
            return Ok(());
        }
        let key = self.fresh().ok_or(NotDone::NotSent)?;
        let mut body = json!({"walletId": wallet, "source": "WALLET_RESTRICTION_SOURCE_SERVICE",
            "side": format!("WALLET_RESTRICTION_SIDE_{side}"), "reasonCode": reason,
            "reasonClass": reason});
        if let (Some(case), Some(fields)) = (case, body.as_object_mut()) {
            fields.insert("orderRef".to_owned(), case.into());
        }
        self.act(SET_RESTRICTION, &key, body).await.map(|_| ())
    }

    /// The active stops of a service on a wallet with this reason, and of this case alone.
    async fn restrictions(
        &self,
        wallet: &str,
        reason: &str,
        case: Option<&str>,
    ) -> Result<Vec<String>, NotDone> {
        let answer = self.read(GET_WALLET, json!({"walletId": wallet})).await?;
        let rows = answer.get("restrictions").and_then(Value::as_array);
        let rows = rows.map_or(&[][..], Vec::as_slice).iter();
        let own = rows.filter(|row| {
            text(row, "source").as_deref() == Some("WALLET_RESTRICTION_SOURCE_SERVICE")
                && text(row, "state").as_deref() == Some("WALLET_RESTRICTION_STATE_ACTIVE")
                && text(row, "reasonCode").as_deref() == Some(reason)
                && case.is_none_or(|case| text(row, "orderRef").as_deref() == Some(case))
        });
        own.map(|row| text(row, "id"))
            .collect::<Option<_>>()
            .ok_or_else(unread)
    }
}
