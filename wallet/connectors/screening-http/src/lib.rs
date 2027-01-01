// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The connector `screening-http`: a service that compares persons and payments with lists of sanctions and
//! of exposed persons, called over HTTPS with JSON (`screening`). It is made of pure functions. What
//! is not certain is never `clear` (connector types §12).

use std::collections::BTreeSet;

use kit_connector::{
    Enquiry, Intended, Manifest, Message, Operation, OperationDecl, RawAnswer, ReadContext,
    Reading, RequestFault, Seen, WriteContext,
};
use serde_json::{Value, json};

/// A question that changes nothing and is asked anew instead of enquired about.
const fn reading(name: &'static str) -> OperationDecl {
    OperationDecl {
        name,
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
    }
}

/// What this program says about itself (contract §7).
pub const MANIFEST: Manifest = Manifest {
    name: "screening-http",
    version: env!("CARGO_PKG_VERSION"),
    build_id: "00",
    contract_version: "1.0",
    types: &["screening"],
    simulator: false,
    operations: &[
        reading("ScreenParty"),
        reading("ScreenPayment"),
        reading("GetListEntry"),
    ],
    refusals: &[("entry_unknown", "ENTRY_UNKNOWN")],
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
const MOST_COUNTRIES: usize = 20;
const MOST_TEXTS: usize = 100;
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

/// Where in a payment a hit lies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The payer.
    Payer,
    /// The payee.
    Payee,
    /// A participant of the network.
    Participant,
    /// The text of the payment.
    Text,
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
    /// Where it lies; only in the answer about a payment, and there always.
    pub side: Option<Side>,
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
        kind: kind(value)?,
        side: match value.get("side") {
            None => None,
            Some(_) => Some(match text(value, "side", 20)? {
                "payer" => Side::Payer,
                "payee" => Side::Payee,
                "participant" => Side::Participant,
                "text" => Side::Text,
                _ => return None,
            }),
        },
        similarity: u32::try_from(similarity).ok()?,
        attributes: value
            .get("attributes")?
            .as_array()?
            .iter()
            .map(attribute)
            .collect::<Option<_>>()?,
        fingerprint: fingerprint(value)?,
    })
}

/// The whole answer or nothing: a hit that cannot be read must not look like none.
fn screened(answer: &Value, watch: bool) -> Option<Screened> {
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
    (sound && watched == watch).then_some(Screened {
        hits,
        lists,
        watched,
    })
}

/// A text that a person can read, without a control character.
fn shown(text: &str, longest: usize) -> bool {
    (1..=longest).contains(&text.chars().count()) && !text.chars().any(char::is_control)
}

/// A certain answer, or none.
fn certain<A>(answer: Option<A>, cx: &ReadContext) -> Reading<A> {
    let Some(answer) = answer else {
        return Reading::Unknown;
    };
    Reading::Done {
        answer,
        // The service gives a question no name of its own.
        external_ref: cx.reference.clone(),
        seen: Seen {
            reference: Some(cx.reference.clone()),
            ..Seen::default()
        },
    }
}

impl Operation for ScreenParty {
    type Request = Subject;
    type Answer = Screened;
    const NAME: &'static str = "ScreenParty";

    fn write(request: &Subject, cx: &WriteContext) -> Result<Message, RequestFault> {
        let fits = (1..=NAMES).contains(&request.names.len())
            && request.names.iter().all(|name| shown(name, LONGEST_NAME))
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
        let found = screened(&body, request.watch);
        certain(
            found.filter(|f| ours && f.hits.iter().all(|h| h.side.is_none())),
            cx,
        )
    }

    /// There is nothing to ask about a question: it is asked anew.
    fn enquiry(_: &WriteContext) -> Message {
        Message::default()
    }
}

/// One side of a payment. It has no `Debug`, because it names a person.
#[derive(Clone)]
pub struct Party {
    /// The name.
    pub name: String,
    /// The day of birth, `YYYY-MM-DD`.
    pub birth_date: Option<String>,
    /// The country of residence.
    pub country: Option<String>,
}

/// A payment to compare. It has no `Debug`, because it names persons.
#[derive(Clone)]
pub struct Payment {
    /// Who pays.
    pub payer: Party,
    /// Who is paid.
    pub payee: Party,
    /// The participants of the network, of the payer and of the payee.
    pub participants: [Option<String>; 2],
    /// Every country that the payment touches.
    pub countries: Vec<String>,
    /// The amount in the smallest unit, and its currency.
    pub amount: (u64, String),
    /// What the payer wrote.
    pub text: Option<String>,
}

impl Intended for Payment {
    /// Nothing is moved by the question.
    fn intended(&self) -> Option<(u64, &str, &str)> {
        None
    }
}

fn country(code: &str) -> bool {
    code.len() == 2 && code.bytes().all(|b| b.is_ascii_uppercase())
}

fn party(party: &Party) -> Option<Value> {
    let known = party.country.as_deref().is_none_or(country);
    (known && shown(&party.name, LONGEST_NAME)).then_some(())?;
    let mut one = json!({"name": party.name});
    let fields = one.as_object_mut()?;
    for (name, value) in [
        ("birth_date", &party.birth_date),
        ("country", &party.country),
    ] {
        if let Some(value) = value {
            fields.insert(name.to_owned(), value.clone().into());
        }
    }
    Some(one)
}

/// The comparison of both sides of a payment, its participants and its text.
pub struct ScreenPayment;

impl Operation for ScreenPayment {
    type Request = Payment;
    type Answer = Screened;
    const NAME: &'static str = "ScreenPayment";

    fn write(request: &Payment, cx: &WriteContext) -> Result<Message, RequestFault> {
        let (units, currency) = &request.amount;
        let participants = || request.participants.iter().flatten();
        let fits = request.countries.len() <= MOST_COUNTRIES
            && request.countries.iter().all(|one| country(one))
            && participants().all(|one| shown(one, 35))
            && request.text.as_ref().is_none_or(|text| shown(text, 140))
            && currency.len() == 3
            && currency.bytes().all(|b| b.is_ascii_uppercase());
        if !fits {
            return Err(RequestFault);
        }
        let mut body = json!({
            "id": cx.reference,
            "payer": party(&request.payer).ok_or(RequestFault)?,
            "payee": party(&request.payee).ok_or(RequestFault)?,
            "participants": participants().collect::<Vec<_>>(),
            "countries": request.countries,
            "amount": units.to_string(),
            "currency": currency,
        });
        let body = body.as_object_mut().ok_or(RequestFault)?;
        if let Some(text) = &request.text {
            body.insert("text".to_owned(), text.clone().into());
        }
        Ok(Message {
            body: std::mem::take(body),
            open: &["id"],
            ..Message::default()
        })
    }

    fn read(_: &Payment, answer: &RawAnswer, cx: &ReadContext) -> Reading<Screened> {
        let body = Value::Object(answer.body.clone());
        let ours = body.get("id").and_then(Value::as_str) == Some(&cx.reference);
        // A hit that does not say whom it concerns cannot be decided by anybody.
        let found = screened(&body, false);
        certain(
            found.filter(|f| ours && f.hits.iter().all(|h| h.side.is_some())),
            cx,
        )
    }

    /// There is nothing to ask about a question: it is asked anew.
    fn enquiry(_: &WriteContext) -> Message {
        Message::default()
    }
}

/// Which entry of a list.
#[derive(Clone, Debug)]
pub struct Wanted {
    /// The list.
    pub list: String,
    /// The entry in it.
    pub entry_ref: String,
}

impl Intended for Wanted {
    fn intended(&self) -> Option<(u64, &str, &str)> {
        None
    }
}

/// An entry as its publisher wrote it, for the staff who decide about a hit. It has no `Debug`,
/// because it names a person.
#[derive(Clone, PartialEq, Eq)]
pub struct Entry {
    /// The kind of its list.
    pub kind: ListKind,
    /// Its names.
    pub names: Vec<String>,
    /// Its days of birth, often only a year.
    pub birth_dates: Vec<String>,
    /// Its countries.
    pub countries: Vec<String>,
    /// Numbers of documents.
    pub numbers: Vec<String>,
    /// Why it is listed.
    pub reasons: Vec<String>,
    /// When it was published.
    pub published_at: String,
    /// Where it can be read.
    pub source_url: Option<String>,
    /// Changes when the entry changes, as 64 hexadecimal digits.
    pub fingerprint: String,
}

/// One entry of a list.
pub struct GetListEntry;

fn kind(value: &Value) -> Option<ListKind> {
    Some(match text(value, "kind", 30)? {
        "sanction" => ListKind::Sanction,
        "politically_exposed" => ListKind::Exposed,
        "news" => ListKind::News,
        "own_list" => ListKind::Own,
        _ => return None,
    })
}

fn fingerprint(value: &Value) -> Option<String> {
    let text = text(value, "fingerprint", 64)?;
    let hex = text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit());
    hex.then(|| text.to_owned())
}

fn entry(body: &Value) -> Option<Entry> {
    let texts = |name: &str, longest: usize| {
        let all = body.get(name)?.as_array()?;
        (all.len() <= MOST_TEXTS).then_some(())?;
        let one = |one: &Value| {
            let text = one.as_str().filter(|text| shown(text, longest))?;
            Some(text.to_owned())
        };
        all.iter().map(one).collect::<Option<Vec<_>>>()
    };
    let names = texts("names", 140)?;
    (!names.is_empty()).then_some(())?;
    Some(Entry {
        kind: kind(body)?,
        names,
        birth_dates: texts("birth_dates", 10)?,
        countries: texts("countries", 2)?,
        numbers: texts("numbers", 50)?,
        reasons: texts("reasons", 300)?,
        published_at: text(body, "published_at", 30)?.to_owned(),
        source_url: match body.get("source_url") {
            // Staff click on it: no other scheme.
            Some(_) => Some(text(body, "source_url", 500)?)
                .filter(|url| url.starts_with("https://"))
                .map(str::to_owned),
            None => None,
        },
        fingerprint: fingerprint(body)?,
    })
}

impl Operation for GetListEntry {
    type Request = Wanted;
    type Answer = Entry;
    const NAME: &'static str = "GetListEntry";

    fn write(request: &Wanted, cx: &WriteContext) -> Result<Message, RequestFault> {
        let word = |text: &str, longest: usize| {
            (1..=longest).contains(&text.len()) && text.bytes().all(|b| (b'!'..=b'~').contains(&b))
        };
        if !word(&request.list, 35) || !word(&request.entry_ref, 64) {
            return Err(RequestFault);
        }
        let mut body =
            json!({"id": cx.reference, "list": request.list, "entry": request.entry_ref});
        Ok(Message {
            body: std::mem::take(body.as_object_mut().ok_or(RequestFault)?),
            open: &["id", "list", "entry"],
            ..Message::default()
        })
    }

    fn read(request: &Wanted, answer: &RawAnswer, cx: &ReadContext) -> Reading<Entry> {
        let body = Value::Object(answer.body.clone());
        let same = |name: &str, want: &str| body.get(name).and_then(Value::as_str) == Some(want);
        let ours = same("id", &cx.reference)
            && same("list", &request.list)
            && same("entry", &request.entry_ref);
        if ours && same("state", "unknown") {
            return Reading::Refused {
                code: "entry_unknown".to_owned(),
            };
        }
        certain(entry(&body).filter(|_| ours), cx)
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

    fn raw(body: &Value) -> RawAnswer {
        RawAnswer {
            status: 200,
            raw: Vec::new(),
            body: body.as_object().unwrap().clone(),
        }
    }

    fn named(name: &str) -> Party {
        Party {
            name: name.to_owned(),
            birth_date: None,
            country: Some("XU".to_owned()),
        }
    }

    // Verifies: RSK-063.
    #[test]
    fn a_hit_in_a_payment_that_does_not_say_whom_it_concerns_is_no_answer() {
        let payment = Payment {
            payer: named("Payer One"),
            payee: named("Payee Two"),
            participants: [Some("BANKXUXX".to_owned()), None],
            countries: vec!["XU".to_owned()],
            amount: (9_007_199_254_740_993, "XTS".to_owned()),
            text: None,
        };
        let cx = WriteContext {
            reference: "K1".to_owned(),
            now_ms: 0,
        };
        let sent = ScreenPayment::write(&payment, &cx).ok().unwrap();
        // A number of JSON would lose the last digit.
        assert_eq!(sent.body.get("amount"), Some(&json!("9007199254740993")));
        for wrong in ["xu", "XUX", ""] {
            let mut other = payment.clone();
            other.countries = vec![wrong.to_owned()];
            assert!(ScreenPayment::write(&other, &cx).is_err(), "{wrong}");
        }
        let cx = ReadContext {
            reference: "K1".to_owned(),
        };
        let mut body = answer();
        *body.get_mut("watched").unwrap() = false.into();
        let read = |body: &Value| ScreenPayment::read(&payment, &raw(body), &cx);
        assert_eq!(read(&body), Reading::Unknown);
        let hit = body
            .pointer_mut("/hits/0")
            .unwrap()
            .as_object_mut()
            .unwrap();
        hit.insert("side".to_owned(), "payee".into());
        let Reading::Done { answer, .. } = read(&body) else {
            unreachable!("a hit")
        };
        assert_eq!(answer.hits.first().unwrap().side, Some(Side::Payee));
        *body.pointer_mut("/hits/0/side").unwrap() = "somebody".into();
        assert_eq!(read(&body), Reading::Unknown);
    }

    // Verifies: CNX-012.
    #[test]
    fn an_entry_is_that_which_was_asked_for_and_leads_to_no_strange_address() {
        let wanted = Wanted {
            list: "world".to_owned(),
            entry_ref: "E7".to_owned(),
        };
        let cx = ReadContext {
            reference: "K1".to_owned(),
        };
        let read = |body: &Value| GetListEntry::read(&wanted, &raw(body), &cx);
        let good = json!({"id": "K1", "list": "world", "entry": "E7", "kind": "sanction",
            "names": ["ሰላም ዓለም"], "birth_dates": ["1990"], "countries": ["XU"], "numbers": [],
            "reasons": ["a reason"], "published_at": "2027-01-01T00:00:00Z",
            "source_url": "javascript:alert(1)", "fingerprint": "ab".repeat(32)});
        let Reading::Done { answer, .. } = read(&good) else {
            unreachable!("an entry")
        };
        assert_eq!(answer.source_url, None);
        for (name, wrong) in [
            ("id", json!("K2")),
            ("list", json!("other")),
            ("entry", json!("E8")),
            ("names", json!([])),
            ("countries", json!(["XUX"])),
            ("fingerprint", json!("ab")),
        ] {
            let mut body = good.clone();
            *body.get_mut(name).unwrap() = wrong;
            assert!(read(&body) == Reading::Unknown, "{name}");
        }
        let gone = json!({"id": "K1", "list": "world", "entry": "E7", "state": "unknown"});
        assert!(matches!(read(&gone), Reading::Refused { code } if code == "entry_unknown"));
    }
}
