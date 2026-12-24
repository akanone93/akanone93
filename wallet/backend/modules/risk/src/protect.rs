// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The own protection of a person and the answers to warnings (`RSK-007`, `RSK-009`).

use aws_lc_rs::digest;
use kit_contract::{Admitted, Wire};
use kit_db::Tx;

use crate::fault::Fault;
use crate::once::Once;
use crate::queries::{AddWarningAnswer, LockSubjects, Protections, SetProtectionRow, UseEvidence};
use crate::{
    RecordWarningAnswerRequest, RecordWarningAnswerResponse, RiskError, RiskFirstPaymentChoice,
    RiskModule, SetProtectionRequest, SetProtectionResponse, op,
};

/// The protection of one party as it is stored.
#[derive(Clone, Default)]
struct Protection {
    stopped: bool,
    trusted: Option<String>,
    above: Option<i64>,
    also: Vec<String>,
    choice: String,
    wait: i64,
}

/// How strict a choice for first payments is.
fn rank(choice: &str) -> u8 {
    match choice {
        "off" => 2,
        "wait" => 1,
        _ => 0,
    }
}

impl Protection {
    fn changed(&self, request: &SetProtectionRequest, currency: &str) -> Result<Self, Fault> {
        let mut new = self.clone();
        new.stopped = request.stop.unwrap_or(self.stopped);
        if request.remove_trusted_person {
            (new.trusted, new.above, new.also) = (None, None, Vec::new());
        }
        if let Some(trusted) = request.trusted_party_id {
            if trusted == request.party_id {
                return Err(Fault::invalid("trusted_party_id"));
            }
            new.trusted = Some(trusted.to_string());
            new.also = request
                .trusted_also
                .iter()
                .map(|k| k.code().to_owned())
                .collect();
            new.above = match request.trusted_above {
                Some(m) if m.minor_units() < 0 || m.currency().code() != currency => {
                    return Err(Fault::invalid("trusted_above"));
                }
                above => above.map(kit_money::Money::minor_units),
            };
        }
        if let Some(choice) = request.first_payment {
            choice.code().clone_into(&mut new.choice);
            new.wait = 0;
            if choice == RiskFirstPaymentChoice::Wait {
                let wait = request.first_payment_wait.as_ref();
                let wait = wait.and_then(|d| crate::facts::seconds(d.as_str()));
                new.wait = wait
                    .filter(|w| (1..=30 * 86_400).contains(w))
                    .ok_or(Fault::invalid("first_payment_wait"))?;
            }
        }
        Ok(new)
    }

    /// Whether the change takes away any protection.
    fn looser(&self, new: &Self) -> bool {
        // With no amount and no kind, the trusted person is asked for everything.
        let everything = |p: &Self| p.above.is_none() && p.also.is_empty();
        let less_asked = !everything(new)
            && (everything(self)
                || self
                    .above
                    .is_some_and(|old| new.above.is_none_or(|n| n > old))
                || self.also.iter().any(|a| !new.also.contains(a)));
        (self.stopped && !new.stopped)
            || (self.trusted.is_some() && (self.trusted != new.trusted || less_asked))
            || rank(&new.choice) < rank(&self.choice)
            || (new.choice == "wait" && self.choice == "wait" && new.wait < self.wait)
    }
}

impl RiskModule {
    pub(crate) async fn protect(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetProtection>,
        request: SetProtectionRequest,
    ) -> Result<SetProtectionResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let party = request.party_id.to_string();
        let own = [party.clone()];
        tx.optional::<LockSubjects>((&own[..],)).await?;
        let rows = tx.all::<Protections>((&own[..],)).await?;
        let old = rows.into_iter().next().map_or_else(
            || Protection {
                choice: "at_once".to_owned(),
                ..Protection::default()
            },
            |(_, stopped, trusted, above, also, choice, wait)| Protection {
                stopped,
                trusted,
                above,
                also,
                choice,
                wait,
            },
        );
        let new = old.changed(&request, &self.ports.settings().currency)?;
        if old.looser(&new) {
            self.proven(tx, admitted, &party, &request).await?;
        }
        let params = (
            &*party,
            new.stopped,
            new.trusted.as_deref(),
            new.above,
            &*new.also,
            &*new.choice,
            new.wait,
        );
        tx.run::<SetProtectionRow>(params).await?;
        let response = SetProtectionResponse {
            effective_from: self.clock.now(),
        };
        once.keep(tx, &response).await?;
        Ok(response)
    }

    /// Less protection needs evidence over this very request and key, which counts once.
    async fn proven(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::SetProtection>,
        party: &str,
        request: &SetProtectionRequest,
    ) -> Result<(), Fault> {
        let missing = Fault::Own(RiskError::EvidenceMissing);
        let key = admitted.key().ok_or(Fault::invalid("idempotency_key"))?;
        let mut unsigned = request.clone();
        unsigned.evidence = Vec::new();
        let content = format!("{} {}", key.as_str(), unsigned.write());
        let evidence = &request.evidence;
        if evidence.is_empty()
            || !self
                .ports
                .protection_evidence(party, &content, evidence)
                .await
        {
            return Err(missing);
        }
        for each in evidence {
            let hash = digest::digest(&digest::SHA256, each.write().to_string().as_bytes());
            let text = crate::lists::letters(hash.as_ref());
            if tx.run::<UseEvidence>((&*text,)).await? == 0 {
                return Err(missing);
            }
        }
        Ok(())
    }

    pub(crate) async fn warned(
        &self,
        tx: &mut Tx<'_>,
        admitted: &Admitted<op::RecordWarningAnswer>,
        request: RecordWarningAnswerRequest,
    ) -> Result<RecordWarningAnswerResponse, Fault> {
        let once = Once::of(admitted, &request)?;
        if let Some(first) = once.first(tx).await? {
            return Ok(first);
        }
        let party = request.party_id.to_string();
        let pass = request.pass.as_ref().map(|t| t.as_str().to_owned());
        let proof = pass.or_else(|| request.session_id.map(|s| s.to_string()));
        let own = match proof {
            Some(proof) => self.ports.person_answered(&party, &proof).await,
            None => false,
        };
        if !own {
            return Err(Fault::Own(RiskError::EvidenceMissing));
        }
        let quote = request.quote_id.to_string();
        let params = (
            &*party,
            &*quote,
            request.warning.as_str(),
            request.answer.code(),
        );
        tx.run::<AddWarningAnswer>(params).await?;
        let response = RecordWarningAnswerResponse {};
        once.keep(tx, &response).await?;
        Ok(response)
    }
}
