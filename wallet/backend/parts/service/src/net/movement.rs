// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Questions to `movement`.

use kit_contract::{UuidText, Value, Wire as _};
use kit_money::Money;
use kit_program::ask::NotDone;
use serde_json::{Map, json};

use super::{END_MANDATE, GET_STATE, Net, PUT_MANDATE, QUOTE, SUBMIT, text, unread};

/// One side of a movement: the word of its kind, such as `WALLET`, and its reference.
pub(crate) type End<'a> = (&'a str, &'a str);

/// What is asked for a quote.
pub(crate) struct QuoteBody<'a> {
    pub(crate) movement_type: &'a str,
    pub(crate) source: End<'a>,
    pub(crate) destination: End<'a>,
    pub(crate) amount: Money,
    pub(crate) reference: Option<&'a str>,
    /// The mandate and the number of its execution.
    pub(crate) mandate: Option<(&'a str, u32)>,
    /// The parent movement and the word of the relation, such as `REFUNDS`.
    pub(crate) parent: Option<(&'a str, &'a str)>,
}

fn end((kind, reference): End<'_>) -> Value {
    json!({"kind": format!("MOVEMENT_ENDPOINT_KIND_{}", kind.to_uppercase()),
        "reference": reference})
}

/// An offer of the engine. What the module does not find in it as it asked is no offer.
pub(crate) struct Quoted(Map<String, Value>);

impl Quoted {
    pub(crate) fn text(&self, name: &str) -> Option<String> {
        self.0.get(name)?.as_str().map(str::to_owned)
    }

    pub(crate) fn money(&self, name: &str) -> Option<Money> {
        Money::accept(self.0.get(name)?.clone()).ok()
    }

    pub(crate) fn field(&self, name: &str) -> Option<&Value> {
        self.0.get(name)
    }

    pub(crate) fn id(&self) -> Option<String> {
        self.text("quoteId")
    }

    /// Kind in small letters and reference of a side.
    pub(crate) fn end(&self, name: &str) -> Option<(String, String)> {
        let side = self.0.get(name)?;
        let kind = text(side, "kind")?;
        let kind = kind.strip_prefix("MOVEMENT_ENDPOINT_KIND_")?.to_lowercase();
        Some((kind, text(side, "reference")?))
    }

    /// The charges that this side pays: code and amount.
    pub(crate) fn charges(&self) -> Option<Vec<(String, Money)>> {
        let rows = self.0.get("charges").and_then(Value::as_array);
        let rows = rows.map_or(&[][..], Vec::as_slice).iter();
        rows.map(|row| {
            let amount = Money::accept(row.get("amount")?.clone()).ok()?;
            Some((text(row, "code")?, amount))
        })
        .collect()
    }

    /// The offer in the words of the modules: a plain word where the engine names a value of a
    /// list, and `version` as the name of the version of the content.
    pub(crate) fn in_words(&self, version: &str) -> Option<Value> {
        let mut whole = Value::Object(self.0.clone());
        let word = |value: &mut Value, prefix: &str| {
            let word = value.as_str()?.strip_prefix(prefix)?.to_lowercase();
            *value = word.into();
            Some(())
        };
        let level = "MOVEMENT_APPROVAL_LEVEL_";
        word(whole.get_mut("approvalLevel")?, level)?;
        if let Some(charges) = whole.get_mut("charges").and_then(Value::as_array_mut) {
            for charge in charges {
                word(charge.get_mut("payer")?, "MOVEMENT_PAYER_")?;
            }
        }
        if let Some(content) = whole.get_mut("content").and_then(Value::as_object_mut) {
            let named = content.remove("v")?;
            content.insert(version.to_owned(), named);
        }
        let fields = whole.as_object_mut()?;
        for own in ["source", "destination", "amountMode"] {
            fields.remove(own);
        }
        Some(whole)
    }

    /// Whether the offer is the one that was asked for: type, both sides and amount.
    fn answers(&self, asked: &QuoteBody<'_>) -> bool {
        let same = |name: &str, (kind, reference): End<'_>| {
            self.end(name) == Some((kind.to_lowercase(), reference.to_owned()))
        };
        self.text("movementType").as_deref() == Some(asked.movement_type)
            && same("source", asked.source)
            && same("destination", asked.destination)
            && self.money("amount") == Some(asked.amount)
            && self.id().is_some()
    }
}

/// How a movement is found.
#[derive(Clone, Copy)]
pub(crate) enum Look<'a> {
    Movement(&'a str),
    Quote(&'a str),
    Key(&'a str),
}

/// How a movement stands. The words are those of the contract in capitals.
pub(crate) struct Standing {
    pub(crate) movement: String,
    pub(crate) state: String,
    pub(crate) reason: Option<String>,
}

impl Standing {
    fn of(value: &Value) -> Option<Self> {
        Some(Self {
            movement: text(value, "movementId")?,
            state: text(value, "state")?
                .strip_prefix("MOVEMENT_STATE_")?
                .to_owned(),
            reason: text(value, "reason"),
        })
    }

    /// `Some(true)` for done, `Some(false)` for certainly not done, nothing while it is open.
    pub(crate) fn ended(&self) -> Option<bool> {
        match self.state.as_str() {
            "COMPLETED" => Some(true),
            "REFUSED" | "FAILED" | "CANCELLED" | "EXPIRED" => Some(false),
            _ => None,
        }
    }
}

/// A standing order for a mandate.
pub(crate) struct MandateBody<'a> {
    pub(crate) mandate: &'a str,
    pub(crate) party: &'a str,
    pub(crate) acting_for: Option<&'a str>,
    pub(crate) destination: End<'a>,
    pub(crate) most: Money,
    /// The word of the rhythm, such as `MONTHLY`.
    pub(crate) rhythm: &'a str,
    pub(crate) executions: Option<u32>,
    pub(crate) last_day: Option<&'a str>,
    /// The proof of the person as the request brought it.
    pub(crate) confirmation: Value,
    pub(crate) replaces: Option<&'a str>,
}

impl Net {
    pub(crate) async fn quote(
        &self,
        key: &UuidText,
        asked: &QuoteBody<'_>,
    ) -> Result<Quoted, NotDone> {
        let mut body = json!({"movementType": asked.movement_type,
            "source": end(asked.source), "destination": end(asked.destination),
            "amountMode": "MOVEMENT_AMOUNT_MODE_SEND", "amount": asked.amount.write()});
        let fields = body.as_object_mut().ok_or(NotDone::NotSent)?;
        if let Some(reference) = asked.reference {
            fields.insert("structuredReference".to_owned(), reference.into());
        }
        if let Some((mandate, execution)) = asked.mandate {
            let used = json!({"mandateId": mandate, "execution": execution});
            fields.insert("mandate".to_owned(), used);
        }
        if let Some((parent, relation)) = asked.parent {
            fields.insert("parentId".to_owned(), parent.into());
            let relation = format!("MOVEMENT_RELATION_{relation}");
            fields.insert("relation".to_owned(), relation.into());
        }
        let mut answer = self.act(QUOTE, key, body).await?;
        let Some(Value::Object(fields)) = answer.get_mut("quote").map(Value::take) else {
            return Err(unread());
        };
        let quoted = Quoted(fields);
        quoted.answers(asked).then_some(quoted).ok_or_else(unread)
    }

    /// Hands a quote in with a mandate, a movement type of the module or the software of a
    /// company as its proof.
    pub(crate) async fn submit(
        &self,
        key: &UuidText,
        quote: &str,
        proof: Value,
    ) -> Result<Standing, NotDone> {
        let body = json!({"quoteId": quote, "proofs": [proof]});
        let answer = self.act(SUBMIT, key, body).await?;
        let movement = answer.get("movement").and_then(Standing::of);
        movement.ok_or_else(unread)
    }

    /// The movement, or nothing if there is none and none can follow any more.
    pub(crate) async fn standing(&self, look: Look<'_>) -> Result<Option<Standing>, NotDone> {
        let lookup = match look {
            Look::Movement(id) => json!({"movementId": id}),
            Look::Quote(id) => json!({"quoteId": id}),
            Look::Key(key) => json!({"key": key}),
        };
        let answer = self.read(GET_STATE, json!({"lookup": lookup})).await?;
        match answer.get("standing") {
            Some(standing) => Standing::of(standing).map(Some).ok_or_else(unread),
            // A default is left out of an answer, so only the word itself says that one may
            // follow.
            None if answer.get("mayFollow").and_then(Value::as_bool) == Some(true) => Err(unread()),
            None => Ok(None),
        }
    }

    /// Gives a mandate and tells whether it is active, with what the engine says about it.
    pub(crate) async fn put_mandate(
        &self,
        key: &UuidText,
        asked: MandateBody<'_>,
    ) -> Result<Mandate, NotDone> {
        let mut terms = json!({"destination": end(asked.destination),
            "most": asked.most.write(),
            "rhythm": format!("MOVEMENT_RHYTHM_{}", asked.rhythm)});
        let inner = terms.as_object_mut().ok_or(NotDone::NotSent)?;
        if let Some(executions) = asked.executions {
            inner.insert("executions".to_owned(), executions.into());
        }
        if let Some(day) = asked.last_day {
            inner.insert("lastDay".to_owned(), day.into());
        }
        let mut body = json!({"mandateId": asked.mandate, "partyId": asked.party,
            "terms": terms, "confirmation": asked.confirmation});
        let fields = body.as_object_mut().ok_or(NotDone::NotSent)?;
        for (name, value) in [
            ("actingFor", asked.acting_for),
            ("replaces", asked.replaces),
        ] {
            if let Some(value) = value {
                fields.insert(name.to_owned(), value.into());
            }
        }
        let answer = self.act(PUT_MANDATE, key, body).await?;
        let mandate = answer.get("mandate").and_then(Mandate::of);
        let mandate = mandate.ok_or_else(unread)?;
        let same = mandate.id == asked.mandate && mandate.party == asked.party;
        same.then_some(mandate).ok_or_else(unread)
    }

    pub(crate) async fn end_mandate(&self, key: &UuidText, mandate: &str) -> Result<(), NotDone> {
        let body = json!({"mandateId": mandate});
        let answer = self.act(END_MANDATE, key, body).await?;
        let ended = answer.get("mandate").and_then(Mandate::of);
        let ended = ended.filter(|m| m.id == mandate && !m.active);
        ended.map(|_| ()).ok_or_else(unread)
    }
}

/// A mandate as the engine keeps it.
pub(crate) struct Mandate {
    pub(crate) id: String,
    pub(crate) party: String,
    pub(crate) owner: String,
    pub(crate) active: bool,
}

impl Mandate {
    fn of(value: &Value) -> Option<Self> {
        Some(Self {
            id: text(value, "mandateId")?,
            party: text(value, "partyId")?,
            owner: text(value, "owner")?,
            active: text(value, "state")? == "MOVEMENT_MANDATE_STATE_ACTIVE",
        })
    }
}
