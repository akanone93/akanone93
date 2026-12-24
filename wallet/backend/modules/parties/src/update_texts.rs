// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Changing names and the data of an organisation, and keeping the old values.

use crate::update::{Changes, Current, Name, ORGANISATION, Organisation, PARTS};
use kit_contract::Code;
use kit_db::Tx;

use crate::module::row;
use crate::queries::{AddHistory, PutName, PutOrganisation, SetNameParts};
use crate::reading::Opened;
use crate::register::clear;
use crate::seal::seal;
use crate::{Fault, Parties, PartyName, UpdateRequest};

impl Parties {
    pub(crate) async fn change_names(
        &self,
        tx: &mut Tx<'_>,
        opened: &Opened,
        request: &UpdateRequest,
        current: &mut Current,
        changes: &mut Changes,
    ) -> Result<(), Fault> {
        let preferred = request.preferred_name.as_ref().map(clear);
        if request.names.is_empty() && preferred.is_none() {
            return Ok(());
        }
        let old_names = shown(&current.names, 4);
        let old_preferred = shown(&current.names, 5);
        for given in &request.names {
            merge_name(&mut current.names, given)?;
        }
        if let Some(preferred) = preferred {
            crate::normal::text(preferred, "preferred")?;
            for name in &mut current.names {
                name.parts[5] = Some(preferred.to_owned());
                name.changed = true;
            }
            changes.push("preferred_name", old_preferred);
        }
        for name in current.names.iter().filter(|n| n.changed) {
            self.write_name(tx, opened, name).await?;
        }
        if !request.names.is_empty() {
            changes.push("names", old_names);
            let mut hashes = Vec::new();
            for name in &current.names {
                for part in name.parts.iter().take(4).flatten() {
                    let words = crate::normal::name_parts(part);
                    hashes.extend(words.iter().map(|w| self.sealer.hash(&["name", w])));
                }
            }
            tx.optional::<SetNameParts>((row(opened.party), &hashes))
                .await?;
        }
        Ok(())
    }

    async fn write_name(&self, tx: &mut Tx<'_>, opened: &Opened, name: &Name) -> Result<(), Fault> {
        let mut sealed: [Option<Vec<u8>>; 6] = Default::default();
        for ((out, part), place) in sealed.iter_mut().zip(&name.parts).zip(PARTS) {
            let place = format!("name.{place}");
            *out = part
                .as_deref()
                .map(|v| seal(&opened.contact, opened.party, &place, v))
                .transpose()?;
        }
        let [given, fathers, grandfathers, family, display, preferred] = &sealed;
        tx.optional::<PutName>((
            row(opened.party),
            &name.script,
            given.as_deref(),
            fathers.as_deref(),
            grandfathers.as_deref(),
            family.as_deref(),
            display.as_deref(),
            preferred.as_deref(),
            name.verified,
            name.source.as_deref(),
        ))
        .await?;
        Ok(())
    }

    pub(crate) async fn change_organisation(
        &self,
        tx: &mut Tx<'_>,
        opened: &Opened,
        request: &UpdateRequest,
        current: &mut Current,
        changes: &mut Changes,
    ) -> Result<(), Fault> {
        let (Some(given), Some(stored)) = (&request.organisation, &mut current.organisation) else {
            return Ok(());
        };
        let new = [
            Some(clear(&given.legal_name)),
            given.trade_name.as_ref().map(clear),
            given.registration_number.as_ref().map(clear),
            given.registration_date.as_ref().map(clear),
        ];
        for ((old, new), field) in stored.texts.iter_mut().zip(new).zip(ORGANISATION) {
            if let Some(new) = new {
                crate::normal::text(new, field)?;
                changes.push(field, old.replace(new.to_owned()));
            }
        }
        let code = |c: &Option<Code>| c.as_ref().map(|c| c.as_str().to_owned());
        stored.form = code(&given.legal_form).or(stored.form.take());
        stored.activity = code(&given.activity_code).or(stored.activity.take());
        stored.source = code(&given.source).or(stored.source.take());
        stored.verified = given.verified;
        let sealed = seal_organisation(opened, stored)?;
        let [legal, trade, number, date] = &sealed;
        let hash = stored.texts[2..3].iter().flatten().next();
        let hash = hash.map(|n| crate::normal::number(n)).transpose()?;
        let hash = hash.map(|n| self.sealer.hash(&["registration", &n]));
        tx.optional::<PutOrganisation>((
            row(opened.party),
            legal.as_deref().ok_or(Fault::field("legal_name"))?,
            trade.as_deref(),
            number.as_deref(),
            hash.as_deref(),
            stored.form.as_deref(),
            date.as_deref(),
            stored.activity.as_deref(),
            stored.verified,
            stored.source.as_deref(),
        ))
        .await?;
        Ok(())
    }

    /// The history of a change: old values and evidence, sealed.
    pub(crate) async fn keep_old(
        &self,
        tx: &mut Tx<'_>,
        opened: &Opened,
        changes: &Changes,
        source: &str,
        actor: &str,
        evidence: &[kit_contract::PersonalText],
    ) -> Result<(), Fault> {
        let (party, key) = (opened.party, &opened.protected);
        let old = changes.fields.iter().zip(&changes.old).map(|(field, old)| {
            let place = format!("history.{field}");
            old.as_deref()
                .map(|v| seal(key, party, &place, v))
                .transpose()
        });
        let old: Vec<Option<Vec<u8>>> = old.collect::<Result<_, Fault>>()?;
        let evidence: Vec<&str> = evidence.iter().map(clear).collect();
        let evidence = (!evidence.is_empty())
            .then(|| seal(key, party, "history.evidence", &evidence.join("\n")))
            .transpose()?;
        tx.optional::<AddHistory>((
            row(party),
            &changes.fields,
            &old,
            source,
            actor,
            evidence.as_deref(),
        ))
        .await?;
        Ok(())
    }
}

/// One column of every script, as one text.
pub(crate) fn shown(names: &[Name], column: usize) -> Option<String> {
    let all: Vec<&str> = names
        .iter()
        .filter_map(|n| n.parts.get(column).and_then(Option::as_deref))
        .collect();
    (!all.is_empty()).then(|| all.join(" "))
}

/// The given name replaces the name of its script.
pub(crate) fn merge_name(names: &mut Vec<Name>, given: &PartyName) -> Result<(), Fault> {
    if given.given.is_none() {
        return Err(Fault::field("given"));
    }
    let values = [
        &given.given,
        &given.fathers,
        &given.grandfathers,
        &given.family,
    ]
    .map(|v| v.as_ref().map(clear));
    for value in values.into_iter().flatten() {
        crate::normal::text(value, "names")?;
    }
    let script = given.script.code();
    let kept = names.iter().position(|n| n.script == script);
    let preferred = given.preferred.as_ref().map(clear).map(str::to_owned);
    let kept = kept.map(|at| names.remove(at));
    let preferred = preferred.or_else(|| kept.and_then(|n| n.parts[5].clone()));
    let [first, second, third, family] = values.map(|v| v.map(str::to_owned));
    let display = values.into_iter().flatten().collect::<Vec<_>>().join(" ");
    names.push(Name {
        script: script.to_owned(),
        parts: [first, second, third, family, Some(display), preferred],
        verified: given.verified,
        source: given.source.as_ref().map(|s| s.as_str().to_owned()),
        changed: true,
    });
    Ok(())
}

fn seal_organisation(
    opened: &Opened,
    stored: &Organisation,
) -> Result<[Option<Vec<u8>>; 4], Fault> {
    let mut sealed: [Option<Vec<u8>>; 4] = Default::default();
    let keys = [
        &opened.contact,
        &opened.contact,
        &opened.protected,
        &opened.protected,
    ];
    let each = sealed
        .iter_mut()
        .zip(&stored.texts)
        .zip(ORGANISATION.iter().zip(keys));
    for ((out, text), (field, key)) in each {
        let place = format!("organisation.{field}");
        *out = text
            .as_deref()
            .map(|v| seal(key, opened.party, &place, v))
            .transpose()?;
    }
    Ok(sealed)
}
