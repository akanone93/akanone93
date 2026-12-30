// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A small strict reader of `pain.001` (BUS-030). The file is input of an attacker: no document
//! type, no entity but the five of XML, no processing instruction, no comment, a fixed depth,
//! and no element that the reader does not know where money or a receiver is named.

use kit_money::{Currency, Money};

use crate::file_csv::{Fields, Sheet, amount, sheet};

const DEEPEST: usize = 12;
const LONGEST_NAME: usize = 64;
const LONGEST_TEXT: usize = 1_000;
const TRANSFER: &str = "CdtTrfTxInf";

/// Two elements where one may stand.
struct Twice;

#[derive(Default)]
struct Node {
    name: String,
    currency: Option<String>,
    text: String,
    children: Vec<Node>,
}

impl Node {
    fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |c| c.name == name)
    }

    /// The only child of this name, or none; two of them are refused.
    fn only(&self, name: &str) -> Result<Option<&Node>, Twice> {
        let mut found = self.children.iter().filter(|c| c.name == name);
        let first = found.next();
        match found.next() {
            None => Ok(first),
            Some(_) => Err(Twice),
        }
    }

    fn one(&self, name: &str) -> Option<&Node> {
        self.only(name).ok().flatten()
    }

    fn knows(&self, names: &[&str]) -> bool {
        let known = |c: &Node| names.contains(&c.name.as_str());
        self.children.iter().all(known)
    }
}

/// The number of transfers, counted before the file is parsed.
pub(crate) fn transfers(bytes: &[u8]) -> usize {
    let open = b"<CdtTrfTxInf";
    bytes.windows(open.len()).filter(|w| *w == open).count()
}

fn unescape(text: &str) -> Option<String> {
    let mut parts = text.split('&');
    let mut out = parts.next()?.to_owned();
    for part in parts {
        let (entity, rest) = part.split_once(';')?;
        out.push(match entity {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => return None,
        });
        out.push_str(rest);
    }
    Some(out)
}

fn is_name(name: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-');
    !name.is_empty() && name.len() <= LONGEST_NAME && name.bytes().all(plain)
}

/// The element of an opening tag. Only the namespaces of the root and the currency of an amount
/// are attributes that the reader knows.
fn element(tag: &str, root: bool) -> Option<Node> {
    let (name, mut rest) = tag.split_once([' ', '\t', '\r', '\n']).unwrap_or((tag, ""));
    let mut node = Node {
        name: is_name(name).then(|| name.to_owned())?,
        ..Node::default()
    };
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            return Some(node);
        }
        let (key, after) = rest.split_once("=\"")?;
        let (value, after) = after.split_once('"')?;
        rest = after;
        let space = key == "xmlns" || key.starts_with("xmlns:") || key == "xsi:schemaLocation";
        if key == "Ccy" && node.name == "InstdAmt" && node.currency.is_none() {
            node.currency = Some(value.to_owned());
        } else if !(root && space) {
            return None;
        }
    }
}

/// The text after the declaration, which may name no other encoding than UTF-8.
fn declared(text: &str) -> Option<&str> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Some(after) = text.strip_prefix("<?xml ") else {
        return Some(text);
    };
    let (declared, after) = after.split_once("?>")?;
    let lower = declared.to_ascii_lowercase();
    let fits = !lower.contains("encoding") || lower.contains("\"utf-8\"");
    fits.then_some(after)
}

/// The tree of the document, built without recursion and never deeper than the bound.
fn parse(text: &str) -> Option<Node> {
    let mut rest = declared(text)?;
    let mut stack = vec![Node::default()];
    while let Some((before, after)) = rest.split_once('<') {
        let top = stack.last_mut()?;
        top.text.push_str(&unescape(before)?);
        if top.text.len() > LONGEST_TEXT {
            return None;
        }
        let (tag, after) = after.split_once('>')?;
        rest = after;
        if tag.starts_with(['!', '?']) || tag.contains('<') {
            return None;
        }
        if let Some(name) = tag.strip_prefix('/') {
            let node = stack.pop().filter(|n| n.name == name.trim_end())?;
            stack.last_mut()?.children.push(node);
        } else {
            let (tag, empty) = tag.strip_suffix('/').map_or((tag, false), |t| (t, true));
            let node = element(tag, stack.len() == 1)?;
            if empty {
                stack.last_mut()?.children.push(node);
            } else if stack.len() > DEEPEST {
                return None;
            } else {
                stack.push(node);
            }
        }
    }
    let mut document = stack.pop().filter(|_| stack.is_empty())?;
    let alone = document.text.trim().is_empty() && rest.trim().is_empty();
    (alone && document.children.len() == 1).then(|| document.children.pop())?
}

/// Trailing zeros of a fraction say nothing.
fn plain_amount(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}

/// The five values of one transfer; nothing where it does not say each of them once.
fn transfer(node: &Node) -> Option<Fields> {
    let known = [
        "PmtId", "PmtTpInf", "Amt", "ChrgBr", "CdtrAgt", "Cdtr", "CdtrAcct", "Purp", "RmtInf",
    ];
    let amounts = node
        .one("Amt")
        .filter(|a| node.knows(&known) && a.knows(&["InstdAmt"]))?;
    let amount = amounts.one("InstdAmt")?;
    let id = node.one("CdtrAcct")?.one("Id")?;
    let account = match (id.only("IBAN").ok()?, id.only("Othr").ok()?) {
        (Some(iban), None) => iban,
        (None, Some(other)) => other.one("Id")?,
        _ => return None,
    };
    let name = match node.only("Cdtr").ok()? {
        Some(creditor) => creditor.only("Nm").ok()?,
        None => None,
    };
    let told = match node.only("RmtInf").ok()? {
        Some(remittance) => remittance.only("Ustrd").ok()?,
        None => None,
    };
    let told = match (told, node.only("PmtId").ok()?) {
        (Some(told), _) => Some(told),
        (None, Some(id)) => id.only("EndToEndId").ok()?,
        (None, None) => None,
    };
    let text = |n: Option<&Node>| n.map_or_else(String::new, |n| n.text.clone());
    Some([
        account.text.trim().to_owned(),
        text(name),
        plain_amount(amount.text.trim()).to_owned(),
        amount.currency.clone()?,
        text(told),
    ])
}

/// A sheet and the latest date on which the file asks to be paid.
pub(crate) struct Initiation {
    pub(crate) sheet: Sheet,
    pub(crate) wanted: Option<String>,
}

fn units(text: &str, currency: Currency) -> Option<i64> {
    amount(plain_amount(text), currency)
}

/// Whether the number and sum that the file states are those of its transfers.
fn adds_up(header: &Node, read: &Sheet) -> bool {
    let number = header
        .only("NbOfTxs")
        .is_ok_and(|stated| stated.is_none_or(|n| n.text.trim().parse() == Ok(read.lines.len())));
    let total: Option<i64> = read.lines.iter().try_fold(0_i64, |all, line| {
        all.checked_add(line.amount.map_or(0, Money::minor_units))
    });
    let sum = header
        .only("CtrlSum")
        .is_ok_and(|stated| stated.is_none_or(|s| units(s.text.trim(), read.currency) == total));
    number && sum
}

/// The latest requested day of the groups of an initiation.
fn wanted(initiation: &Node) -> Option<Vec<String>> {
    let known = [
        "PmtInfId",
        "PmtMtd",
        "BtchBookg",
        "NbOfTxs",
        "CtrlSum",
        "PmtTpInf",
        "ReqdExctnDt",
        "Dbtr",
        "DbtrAcct",
        "DbtrAgt",
        "ChrgBr",
        TRANSFER,
    ];
    let mut wanted = Vec::new();
    for group in initiation.all("PmtInf") {
        let date = group
            .only("ReqdExctnDt")
            .ok()
            .filter(|_| group.knows(&known))?;
        if let Some(date) = date {
            let day = date.one("Dt").unwrap_or(date).text.trim().to_owned();
            wanted.push(day);
        }
    }
    Some(wanted)
}

/// Reads an initiation, or names its first faulty transfers, counted from one.
pub(crate) fn read(bytes: &[u8]) -> Result<Initiation, Vec<u32>> {
    let damaged = || vec![1_u32];
    let text = core::str::from_utf8(bytes).map_err(|_| damaged())?;
    let root = parse(text).filter(|r| r.name == "Document" && r.knows(&["CstmrCdtTrfInitn"]));
    let root = root.ok_or_else(damaged)?;
    let initiation = root
        .one("CstmrCdtTrfInitn")
        .filter(|i| i.knows(&["GrpHdr", "PmtInf"]));
    let initiation = initiation.ok_or_else(damaged)?;
    let header = initiation.one("GrpHdr").ok_or_else(damaged)?;
    let wanted = wanted(initiation).ok_or_else(damaged)?;
    let transfers = initiation.all("PmtInf").flat_map(|g| g.all(TRANSFER));
    let read = sheet((1_u32..).zip(transfers.map(transfer)))?;
    if !adds_up(header, &read) {
        return Err(damaged());
    }
    Ok(Initiation {
        sheet: read,
        wanted: wanted.into_iter().max(),
    })
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::indexing_slicing,
        reason = "a test may stop at a broken answer"
    )]

    use super::{read, transfers};

    fn transfer(amounts: &str, account: &str) -> String {
        format!(
            "<CdtTrfTxInf><PmtId><EndToEndId>e</EndToEndId></PmtId><Amt>{amounts}</Amt>\
             <Cdtr><Nm>=A &amp; B</Nm></Cdtr><CdtrAcct><Id><Othr><Id>{account}</Id></Othr></Id>\
             </CdtrAcct></CdtTrfTxInf>"
        )
    }

    fn file(before: &str, header: &str, body: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>{before}<Document xmlns=\"urn:x\">\
             <CstmrCdtTrfInitn><GrpHdr>{header}</GrpHdr><PmtInf>{body}</PmtInf>\
             </CstmrCdtTrfInitn></Document>"
        )
    }

    const ONE: &str = "<InstdAmt Ccy=\"XAF\">100.00</InstdAmt>";

    // Verifies: BUS-030, BUS-032.
    #[test]
    fn a_transfer_is_read_as_a_line() {
        let header = "<NbOfTxs>1</NbOfTxs><CtrlSum>100</CtrlSum>";
        let text = file("", header, &transfer(ONE, "a"));
        let done = read(text.as_bytes()).ok().unwrap();
        let line = &done.sheet.lines[0];
        assert_eq!(
            (line.account.as_str(), line.name.as_str()),
            ("a", "'=A & B")
        );
        assert_eq!((done.sheet.largest, transfers(text.as_bytes())), (100, 1));
        // Another currency than that of the first line is no amount.
        let other = ONE.replace("XAF", "USD");
        let text = file("", "", &(transfer(ONE, "a") + &transfer(&other, "b")));
        let done = read(text.as_bytes()).ok().unwrap();
        assert!(done.sheet.lines[1].amount.is_none());
    }

    // Verifies: BUS-030, BUS-031.
    #[test]
    fn an_attack_on_the_reader_is_refused() {
        let good = transfer(ONE, "a");
        let entity = "<!DOCTYPE d [<!ENTITY x SYSTEM \"file:///etc/passwd\">]>";
        let deep = "<a>".repeat(10_000) + &"</a>".repeat(10_000);
        for text in [
            file(entity, "", &good),
            file("<?go now?>", "", &good),
            file("", "", &transfer(ONE, "&x;")),
            file("", "", &deep),
            file("", "<NbOfTxs>2</NbOfTxs>", &good),
            file("", "<CtrlSum>99</CtrlSum>", &good),
            file("", "", &good.replace("<Nm>", "<Nm a=\"1\">")),
            file("", "", &(good.clone() + "<Other/>")),
            file("", "", &good) + "more",
        ] {
            assert!(read(text.as_bytes()).is_err(), "{text:.80}");
        }
        let two = file("", "", &(good.clone() + &transfer(&ONE.repeat(2), "b")));
        assert_eq!(read(two.as_bytes()).err(), Some(vec![2]));
        let huge = ONE.replace("100.00", "9223372036854775807");
        let text = file("", "", &(transfer(&huge, "a") + &good));
        assert_eq!(read(text.as_bytes()).err(), Some(vec![2]));
    }
}
