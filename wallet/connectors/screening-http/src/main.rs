// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The program `connector-screening-http`: the connector of a service that compares persons with
//! lists. It takes requests of the part `connector` and hands finished messages to its gate, and
//! reaches nothing else.

use std::process::ExitCode;

use connector_screening_http::{
    Agreement, Entry, GetListEntry, Hit, ListKind, MANIFEST, Party, Payment, ScreenParty,
    ScreenPayment, Screened, Side, Subject, Wanted,
};
use kit_partner::{Manifest, Partner, Run};
use serde_json::{Map, Value, json};

struct Service;

fn text(fields: &Map<String, Value>, name: &str) -> Option<String> {
    fields.get(name)?.as_str().map(str::to_owned)
}

/// The name of a `Name` of the contract; nothing where it has none, because a comparison
/// without a name finds nobody.
fn name(value: &Value) -> Option<String> {
    let shown = value.get("display")?.as_str()?;
    Some(shown.to_owned())
}

fn subject(fields: &Map<String, Value>) -> Option<Subject> {
    let person = fields.get("person")?.as_object()?;
    let mut names = vec![name(person.get("name")?)?];
    if let Some(others) = fields.get("other_names") {
        let others = others.as_array()?.iter().map(name);
        names.extend(others.collect::<Option<Vec<_>>>()?);
    }
    Some(Subject {
        subject_key: text(fields, "subject_key")?,
        names,
        birth_date: text(person, "birth_date"),
        country: country(person),
        watch: fields.get("watch")?.as_bool()?,
    })
}

/// The country of residence, or else that of the nationality.
fn country(person: &Map<String, Value>) -> Option<String> {
    let address = person.get("address");
    let lives = address.and_then(|a| a.get("country")?.as_str());
    lives
        .map(str::to_owned)
        .or_else(|| text(person, "nationality"))
}

fn party(fields: &Map<String, Value>, which: &str) -> Option<Party> {
    let person = fields.get(which)?.as_object()?;
    Some(Party {
        name: name(person.get("name")?)?,
        birth_date: text(person, "birth_date"),
        country: country(person),
    })
}

fn payment(fields: &Map<String, Value>) -> Option<Payment> {
    let amount = fields.get("amount")?.as_object()?;
    let countries = fields.get("countries")?.as_array()?.iter();
    let countries = countries.map(|one| one.as_str().map(str::to_owned));
    Some(Payment {
        payer: party(fields, "payer")?,
        payee: party(fields, "payee")?,
        participants: ["payer_participant", "payee_participant"].map(|name| text(fields, name)),
        countries: countries.collect::<Option<_>>()?,
        amount: (
            text(amount, "minor_units")?.parse().ok()?,
            text(amount, "currency_code")?,
        ),
        text: text(fields, "text"),
    })
}

fn wanted(fields: &Map<String, Value>) -> Option<Wanted> {
    Some(Wanted {
        list: text(fields, "list")?,
        entry_ref: text(fields, "entry_ref")?,
    })
}

const fn kind(kind: ListKind) -> &'static str {
    match kind {
        ListKind::Sanction => "sanction",
        ListKind::Exposed => "politically_exposed",
        ListKind::News => "news",
        ListKind::Own => "own_list",
    }
}

fn entry(entry: Entry) -> Map<String, Value> {
    let source = entry.source_url.map(|url| ("source_url", url.into()));
    let fields: [(&str, Value); 8] = [
        ("kind", kind(entry.kind).into()),
        ("names", entry.names.into()),
        ("birth_dates", entry.birth_dates.into()),
        ("countries", entry.countries.into()),
        ("numbers", entry.numbers.into()),
        ("reasons", entry.reasons.into()),
        ("published_at", entry.published_at.into()),
        ("entry_fingerprint", entry.fingerprint.into()),
    ];
    fields
        .into_iter()
        .chain(source)
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

fn hit(hit: &Hit) -> Value {
    let attributes = hit.attributes.iter().map(|(name, result)| {
        let result = match result {
            Agreement::Agrees => "agrees",
            Agreement::Contradicts => "contradicts",
            Agreement::Missing => "missing",
        };
        json!({"name": name, "result": result})
    });
    let mut said = json!({"list": hit.list, "entry_ref": hit.entry_ref, "kind": kind(hit.kind),
        "similarity": hit.similarity, "attributes": attributes.collect::<Vec<_>>(),
        "entry_fingerprint": hit.fingerprint});
    let side = hit.side.map(|side| match side {
        Side::Payer => "payer",
        Side::Payee => "payee",
        Side::Participant => "participant",
        Side::Text => "text",
    });
    if let (Some(side), Some(said)) = (side, said.as_object_mut()) {
        said.insert("side".to_owned(), side.into());
    }
    said
}

fn screened(found: &Screened) -> Map<String, Value> {
    let result = if found.hits.is_empty() {
        "clear"
    } else {
        "hit"
    };
    let lists = found.lists.iter();
    let lists = lists.map(|(list, version)| json!({"list": list, "version": version}));
    let lists: Vec<Value> = lists.collect();
    let hits: Vec<Value> = found.hits.iter().map(hit).collect();
    let fields: [(&str, Value); 4] = [
        ("result", result.into()),
        ("hits", hits.into()),
        ("list_versions", lists.into()),
        ("watched", found.watched.into()),
    ];
    fields
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect()
}

impl Partner for Service {
    const MANIFEST: Manifest = MANIFEST;

    fn run(operation: &str, run: Run<'_>) -> Option<Value> {
        match operation {
            "ScreenParty" => Some(run.operation::<ScreenParty>(subject, |found| screened(&found))),
            "ScreenPayment" => {
                Some(run.operation::<ScreenPayment>(payment, |found| screened(&found)))
            }
            "GetListEntry" => Some(run.operation::<GetListEntry>(wanted, entry)),
            _ => None,
        }
    }
}

fn main() -> ExitCode {
    kit_partner::main::<Service>()
}
