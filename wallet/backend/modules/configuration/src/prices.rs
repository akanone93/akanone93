// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The price documents at the hook of their owner: `pricing-limits` reads, checks and tries
//! them; this file only carries its words.

use std::sync::Arc;

use kit_contract::Code;
use kit_ids::Instant;
use pricing_limits::{PRICE_KINDS, PriceDraft, PriceNotice, PriceOwner, Surroundings};

use crate::owner::{Answer, Draft, Notice, Owner, Word};
use crate::values::Unanswered;

/// The owner of `fees`, `commission`, `limits` and `rates`.
pub struct Prices<S>(pub Arc<PriceOwner<S>>);

fn of<'a>(draft: &Draft<'a>) -> PriceDraft<'a> {
    PriceDraft {
        kind: draft.kind,
        name: draft.name,
        before: draft.before,
        after: draft.after,
    }
}

impl<S: Surroundings> Owner for Prices<S> {
    fn kinds(&self) -> &'static [&'static str] {
        &PRICE_KINDS
    }

    fn check<'a>(&'a self, draft: Draft<'a>) -> Answer<'a, Word> {
        Box::pin(async move {
            let found = self.0.check(&of(&draft)).map_err(|_| Unanswered)?;
            let faults = found.faults.into_iter().map(Code::parse);
            Ok(Word {
                content_hash: draft.content_hash.to_owned(),
                faults: faults.collect::<Result<_, _>>().map_err(|_| Unanswered)?,
                trial: found.trial,
            })
        })
    }

    fn notice<'a>(
        &'a self,
        draft: Draft<'a>,
        start: Instant,
        known_at: Instant,
    ) -> Answer<'a, Notice> {
        Box::pin(async move {
            match self.0.notice(&of(&draft), start, known_at) {
                Ok(PriceNotice::None) => Ok(Notice::None),
                Ok(PriceNotice::Due) => Ok(Notice::Due),
                Ok(PriceNotice::TooShort) => Ok(Notice::TooShort),
                Err(_) => Err(Unanswered),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::indexing_slicing,
        reason = "the test knows the shape of its data"
    )]

    use serde_json::json;

    use crate::checks::shape;

    /// A number as a document writes it.
    fn number(text: &str) -> serde_json::Value {
        serde_json::from_str(text).unwrap()
    }

    // Verifies: CFG-001.
    #[test]
    fn the_schemas_of_prices_refuse_fractions_and_unknown_fields() {
        let good = json!({
            "code": "standard", "version": 1, "effectiveFrom": "2027-01-01T00:00:00.000Z",
            "rules": [{"code": "a", "from": "XOF", "to": "KWD", "when": [], "margin": 10}],
        });
        let faults = |document| {
            let mut found = Vec::new();
            shape("rates", "standard", document, &mut found);
            found.len()
        };
        assert_eq!(faults(&good), 0);
        let mut fraction = good.clone();
        fraction["rules"][0]["margin"] = number("1.5");
        assert_eq!(faults(&fraction), 1);
        let mut unknown = good.clone();
        unknown["rules"][0]["extra"] = json!(1);
        assert_eq!(faults(&unknown), 1);
    }

    // Verifies: CFG-001, MSG-030, RCH-083.
    #[test]
    fn the_schemas_of_messages_refuse_unknown_words_and_loose_digests() {
        let faults = |kind: &str, document: &serde_json::Value| {
            let mut found = Vec::new();
            shape(kind, "default", document, &mut found);
            found.len()
        };
        let rules = json!({"rules": [{"templateKey": "cash_in_done", "senders": ["agents"],
            "to": "owner", "topic": "money", "category": "payment", "off": "no",
            "channels": ["push"], "placeholders": [{"name": "money", "type": "money"}]}]});
        assert_eq!(faults("message_rules", &rules), 0);
        for (field, wrong) in [("topic", "urgent"), ("off", "maybe"), ("text", "Hello")] {
            let mut other = rules.clone();
            other["rules"][0][field] = json!(wrong);
            assert_eq!(faults("message_rules", &other), 1, "{field}");
        }
        let releases = json!({"approved": [{"release": "ab".repeat(32), "languages": ["en"],
            "textPack": "cd".repeat(32)}]});
        assert_eq!(faults("releases", &releases), 0);
        let mut short = releases.clone();
        short["approved"][0]["textPack"] = json!("cd");
        assert_eq!(faults("releases", &short), 1);
    }
}
