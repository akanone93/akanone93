// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The connector `screening-http`: a service that compares a person with lists of sanctions and of
//! exposed persons, called over HTTPS with JSON (`screening`). It is made of pure functions. What
//! is not certain is never `clear` (connector types §12).

use std::collections::BTreeSet;

use kit_connector::{
    Enquiry, Intended, Manifest, Message, Operation, OperationDecl, RawAnswer, ReadContext,
    Reading, RequestFault, Seen, WriteContext,
};
use serde_json::{Value, json};

/// What this program says about itself (contract §7).
pub const MANIFEST: Manifest = Manifest {
    name: "screening-http",
    version: env!("CARGO_PKG_VERSION"),
    build_id: "00",
    contract_version: "1.0",
    types: &["screening"],
    simulator: false,
    operations: &[OperationDecl {
        name: "ScreenParty",
        value: false,
        effect: false,
        timeout_ms: 15_000,
        not_found_after_ms: 60_000,
        kept_for_ms: 86_400_000,
        enquiry: Enquiry::StatementOnly,
        per_minute: 6_000,
        minute_amounts: &[],
        largest_amounts: &[],
        places: None,
        fixed: &[],
        absent: &[],
    }],
    refusals: &[],
    busy: &["too_many"],
    server_error_means_not_executed: false,
    settings: &[],
    callbacks: &[],
    files: &[],
    features: &[],
    transliteration: &[],
};

const NAMES: usize = 10;
const LONGEST_NAME: usize = 200;
/// More hits than staff can decide say that the question was too wide.
const MOST_HITS: usize = 1_000;
const WHOLE: u64 = 1_000_000;

/// Who is compared. It has no `Debug`, because it names a person.
#[derive(Clone)]
pub struct Subject {
    /// A pseudonym; the service never learns who the customer is at the institution.
    pub subject_key: String,
    /// The name, and every other one, in the original script and in Latin letters.
    pub names: Vec<String>,
    /// The day of birth, `YYYY-MM-DD`.
    pub birth_date: Option<String>,
    /// The country of residence.
    pub country: Option<String>,
    /// Whether later entries are compared as well.
    pub watch: bool,
}

impl Intended for Subject {
    fn intended(&self) -> Option<(u64, &str, &str)> {
        None
    }
}

/// What kind of list an entry stands in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListKind {
    /// A sanction.
    Sanction,
    /// A politically exposed person.
    Exposed,
    /// News.
    News,
    /// A list of the institution.
    Own,
}

/// What an attribute says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agreement {
    /// The same.
    Agrees,
    /// Another one.
    Contradicts,
    /// One side does not have it.
    Missing,
}

/// One entry that is similar. Whether it is the same person is decided by `risk` and staff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// The list.
    pub list: String,
    /// The entry in it.
    pub entry_ref: String,
    /// The kind of the list.
    pub kind: ListKind,
    /// How similar the names are, in millionths.
    pub similarity: u32,
    /// Birth date, number, country and sex.
    pub attributes: Vec<(String, Agreement)>,
    /// Changes when the entry changes, as 64 hexadecimal digits.
    pub fingerprint: String,
}

/// The answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screened {
    /// Every similar entry; none means that nothing was found in these lists.
    pub hits: Vec<Hit>,
    /// The lists and versions that were searched.
    pub lists: Vec<(String, String)>,
    /// Whether later entries are compared as well.
    pub watched: bool,
}

/// The operation.
pub struct ScreenParty;

fn text<'a>(value: &'a Value, name: &str, longest: usize) -> Option<&'a str> {
    let text = value.get(name)?.as_str()?;
    let plain = text.bytes().all(|b| (b'!'..=b'~').contains(&b));
    (!text.is_empty() && text.len() <= longest && plain).then_some(text)
}

fn hit(value: &Value) -> Option<Hit> {
    let similarity = value.get("similarity")?.as_u64().filter(|s| *s <= WHOLE)?;
    let fingerprint = text(value, "fingerprint", 64)?;
    let hex = fingerprint.len() == 64 && fingerprint.bytes().all(|b| b.is_ascii_hexdigit());
    hex.then_some(())?;
    let attribute = |one: &Value| {
        let result = match text(one, "result", 20)? {
            "agrees" => Agreement::Agrees,
            "contradicts" => Agreement::Contradicts,
            "missing" => Agreement::Missing,
            _ => return None,
        };
        Some((text(one, "name", 40)?.to_owned(), result))
    };
    Some(Hit {
        list: text(value, "list", 35)?.to_owned(),
        entry_ref: text(value, "entry", 64)?.to_owned(),
        kind: match text(value, "kind", 30)? {
            "sanction" => ListKind::Sanction,
            "politically_exposed" => ListKind::Exposed,
            "news" => ListKind::News,
            "own_list" => ListKind::Own,
            _ => return None,
        },
        similarity: u32::try_from(similarity).ok()?,
        attributes: value
            .get("attributes")?
            .as_array()?
            .iter()
            .map(attribute)
            .collect::<Option<_>>()?,
        fingerprint: fingerprint.to_owned(),
    })
}

/// The whole answer or nothing: a hit that cannot be read must not look like none.
fn screened(answer: &Value, asked: &Subject) -> Option<Screened> {
    let hits = answer.get("hits")?.as_array()?;
    (hits.len() <= MOST_HITS).then_some(())?;
    let hits = hits.iter().map(hit).collect::<Option<Vec<_>>>()?;
    let clear = match text(answer, "result", 10)? {
        "clear" => true,
        "hit" => false,
        _ => return None,
    };
    let lists = answer.get("lists")?.as_array()?.iter();
    let lists = lists.map(|one| {
        let (list, version) = (text(one, "list", 35)?, text(one, "version", 35)?);
        Some((list.to_owned(), version.to_owned()))
    });
    let lists = lists.collect::<Option<Vec<_>>>()?;
    let searched: BTreeSet<&str> = lists.iter().map(|(list, _)| list.as_str()).collect();
    let of_lists = hits.iter().all(|hit| searched.contains(hit.list.as_str()));
    let watched = answer.get("watched")?.as_bool()?;
    // A `clear` that searched nothing, or with entries beside it, says nothing.
    let sound = clear == hits.is_empty() && !lists.is_empty() && of_lists;
    (sound && watched == asked.watch).then_some(Screened {
        hits,
        lists,
        watched,
    })
}

impl Operation for ScreenParty {
    type Request = Subject;
    type Answer = Screened;
    const NAME: &'static str = "ScreenParty";

    fn write(request: &Subject, cx: &WriteContext) -> Result<Message, RequestFault> {
        let name = |name: &String| {
            let length = name.chars().count();
            (1..=LONGEST_NAME).contains(&length) && !name.chars().any(char::is_control)
        };
        let fits = (1..=NAMES).contains(&request.names.len())
            && request.names.iter().all(name)
            && (1..=64).contains(&request.subject_key.len());
        if !fits {
            return Err(RequestFault);
        }
        let mut body = json!({
            "id": cx.reference,
            "subject": request.subject_key,
            "names": request.names,
            "watch": request.watch,
        });
        let body = body.as_object_mut().ok_or(RequestFault)?;
        let more = [
            ("birth_date", &request.birth_date),
            ("country", &request.country),
        ];
        for (name, value) in more {
            if let Some(value) = value {
                body.insert(name.to_owned(), value.clone().into());
            }
        }
        Ok(Message {
            body: std::mem::take(body),
            open: &["id", "watch"],
            ..Message::default()
        })
    }

    fn read(request: &Subject, answer: &RawAnswer, cx: &ReadContext) -> Reading<Screened> {
        let body = Value::Object(answer.body.clone());
        // An answer about somebody else would clear the wrong person.
        let ours = body.get("subject").and_then(Value::as_str) == Some(&request.subject_key)
            && body.get("id").and_then(Value::as_str) == Some(&cx.reference);
        match screened(&body, request).filter(|_| ours) {
            Some(answer) => Reading::Done {
                answer,
                external_ref: String::new(),
                seen: Seen {
                    reference: Some(cx.reference.clone()),
                    ..Seen::default()
                },
            },
            None => Reading::Unknown,
        }
    }

    /// There is nothing to ask about a question: it is asked anew.
    fn enquiry(_: &WriteContext) -> Message {
        Message::default()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    fn subject() -> Subject {
        Subject {
            subject_key: "sbj-1".to_owned(),
            names: vec!["ሰላም ዓለም".to_owned(), "Selam Alem".to_owned()],
            birth_date: Some("1990-02-03".to_owned()),
            country: None,
            watch: true,
        }
    }

    fn answer() -> Value {
        json!({
            "id": "K1", "subject": "sbj-1", "result": "hit", "watched": true,
            "lists": [{"list": "world", "version": "2027-01-01"}],
            "hits": [{"list": "world", "entry": "E7", "kind": "sanction",
                "similarity": 940_000, "fingerprint": "ab".repeat(32),
                "attributes": [{"name": "birth_date", "result": "agrees"}]}],
        })
    }

    fn read(body: &Value) -> Reading<Screened> {
        let answer = RawAnswer {
            status: 200,
            raw: Vec::new(),
            body: body.as_object().unwrap().clone(),
        };
        let cx = ReadContext {
            reference: "K1".to_owned(),
        };
        ScreenParty::read(&subject(), &answer, &cx)
    }

    // Verifies: RSK-063.
    #[test]
    fn only_a_whole_answer_about_this_person_counts_and_nothing_else_is_clear() {
        let Reading::Done { answer: found, .. } = read(&answer()) else {
            unreachable!("a hit")
        };
        let hit = found.hits.first().unwrap();
        assert_eq!((hit.kind, hit.similarity), (ListKind::Sanction, 940_000));
        let mut clear = answer();
        *clear.get_mut("result").unwrap() = "clear".into();
        // `clear` with an entry beside it is no answer.
        assert_eq!(read(&clear), Reading::Unknown);
        *clear.get_mut("hits").unwrap() = json!([]);
        assert!(matches!(read(&clear), Reading::Done { answer, .. } if answer.hits.is_empty()));
        for (place, wrong) in [
            ("/subject", json!("sbj-2")),
            ("/id", json!("K2")),
            ("/lists", json!([])),
            ("/lists/0/list", json!("other")),
            ("/watched", json!(false)),
            ("/result", json!("CLEAR")),
            ("/hits", json!([])),
            ("/hits/0/kind", json!("unheard")),
            ("/hits/0/similarity", json!(1_000_001)),
            ("/hits/0/fingerprint", json!("ab")),
            ("/hits/0/attributes/0/result", json!("perhaps")),
        ] {
            let mut body = answer();
            *body.pointer_mut(place).unwrap() = wrong;
            assert_eq!(read(&body), Reading::Unknown, "{place}");
        }
        for name in ["lists", "watched"] {
            let mut body = clear.clone();
            body.as_object_mut().unwrap().remove(name);
            assert_eq!(read(&body), Reading::Unknown, "{name}");
        }
    }

    // Verifies: CNX-059.
    #[test]
    fn every_script_is_sent_and_no_name_stands_in_a_record() {
        let cx = WriteContext {
            reference: "K1".to_owned(),
            now_ms: 0,
        };
        let sent = ScreenParty::write(&subject(), &cx).unwrap();
        assert_eq!(sent.body.get("names").unwrap().as_array().unwrap().len(), 2);
        assert!(
            !sent
                .open
                .iter()
                .any(|open| ["names", "birth_date"].contains(open))
        );
        assert!(!sent.body.contains_key("country"));
        for names in [Vec::new(), vec![String::new()], vec!["a\nb".to_owned()]] {
            let wrong = Subject { names, ..subject() };
            assert!(ScreenParty::write(&wrong, &cx).is_err());
        }
    }
}
