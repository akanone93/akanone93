// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A small strict reader of XML: no document type, no entity but the five of XML, no processing
//! instruction, no comment, no raw section, no prefix, bounds for depth, elements and texts.

use crate::FormatFault;

const DEEPEST: usize = 32;
const LONGEST_NAME: usize = 64;
const LONGEST_TEXT: usize = 64 << 10;
/// The most elements of a message; a file may have more.
pub(crate) const MESSAGE_ELEMENTS: usize = 100_000;
/// The most elements of a file.
pub(crate) const FILE_ELEMENTS: usize = 5_000_000;

#[derive(Default)]
pub(crate) struct Node {
    name: String,
    space: Option<String>,
    currency: Option<String>,
    text: String,
    children: Vec<Node>,
}

impl Node {
    pub(crate) fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Node> {
        self.children.iter().filter(move |child| child.name == name)
    }

    /// The only child of this name; nothing where there are none or several.
    pub(crate) fn one(&self, name: &str) -> Option<&Node> {
        let mut found = self.children.iter().filter(|child| child.name == name);
        found.next().filter(|_| found.next().is_none())
    }

    /// The only node at the end of this path of names.
    pub(crate) fn at(&self, path: &str) -> Option<&Node> {
        path.split('/').try_fold(self, |node, name| node.one(name))
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.all(name).next().is_some()
    }

    /// The text at the end of this path, without blanks around it; an empty one is nothing.
    pub(crate) fn text(&self, path: &str) -> Option<&str> {
        let node = self.at(path)?;
        let text = node.text.trim();
        (node.children.is_empty() && !text.is_empty()).then_some(text)
    }

    /// The amount and its currency at the end of this path.
    pub(crate) fn amount(&self, path: &str) -> Option<kit_money::Money> {
        let currency = self.at(path)?.currency.as_deref()?;
        crate::units::money(self.text(path)?, '.', currency)
    }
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

/// The text with the five signs of markup as entities, and without control characters.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for letter in text.chars().filter(|letter| !letter.is_control()) {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn is_name(name: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-');
    !name.is_empty() && name.len() <= LONGEST_NAME && name.bytes().all(plain)
}

/// The element of an opening tag. The space of the document, its schema and the currency of an
/// amount are the only attributes that are known; another one is passed over, except a second
/// space or currency.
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
        let free = |slot: &Option<String>| slot.is_none().then_some(());
        match key {
            "xmlns" if root => {
                free(&node.space)?;
                node.space = Some(value.to_owned());
            }
            "Ccy" => {
                free(&node.currency)?;
                node.currency = Some(value.to_owned());
            }
            _ if root && (key.starts_with("xmlns:") || key == "xsi:schemaLocation") => {}
            _ => return None,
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
    let fits = !lower.contains("encoding") || lower.contains("utf-8");
    fits.then_some(after)
}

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
            let node = stack.pop().filter(|node| node.name == name.trim_end())?;
            // Text beside elements is in no message, so nobody would see it.
            (node.children.is_empty() || node.text.trim().is_empty()).then_some(())?;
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
    let root = stack.pop().filter(|_| stack.is_empty())?;
    let quiet = rest.trim().is_empty() && root.text.trim().is_empty();
    quiet.then_some(root)
}

/// The content of the one `Document` of this message, such as `pacs.002`, in any version.
pub(crate) fn document(
    bytes: &[u8],
    longest: usize,
    elements: usize,
    message: &str,
    content: &str,
) -> Result<Node, FormatFault> {
    let count = bytes.split(|byte| *byte == b'<').count();
    if bytes.len() > longest || count > elements {
        return Err(FormatFault::TooLarge);
    }
    let read = || {
        let mut root = parse(std::str::from_utf8(bytes).ok()?)?;
        let mut document = root.children.pop().filter(|_| root.children.is_empty())?;
        let space = document.space.as_deref()?;
        let version = space.strip_prefix("urn:iso:std:iso:20022:tech:xsd:")?;
        let fits = version.strip_prefix(message)?.starts_with('.');
        let body = document
            .children
            .pop()
            .filter(|_| document.children.is_empty())?;
        (fits && document.name == "Document" && body.name == content).then_some(body)
    };
    read().ok_or(FormatFault::Unreadable)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    fn read(body: &str) -> Result<Node, FormatFault> {
        let text = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Document \
             xmlns=\"urn:iso:std:iso:20022:tech:xsd:pacs.002.001.10\">{body}</Document>"
        );
        document(text.as_bytes(), 10_000, 100, "pacs.002", "A")
    }

    // Verifies: CNX-058.
    #[test]
    fn what_an_attacker_writes_is_refused() {
        let good = read("<A><B Ccy=\"EUR\">1.5</B><C>a &amp; b</C></A>").unwrap();
        assert_eq!(good.amount("B").unwrap().minor_units(), 150);
        assert_eq!(good.text("C"), Some("a & b"));
        for wrong in [
            "<A><B></A></B>",
            "<A>&xxe;</A>",
            "<A>&#60;</A>",
            "<A><!-- x --></A>",
            "<A><![CDATA[x]]></A>",
            "<A><?php ?></A>",
            "<x:A></x:A>",
            "<A b=\"1\"></A>",
            "<A Ccy=\"EUR\" Ccy=\"USD\"></A>",
            "<A></A><A></A>",
            "<A>",
            "<B></B>",
            "text<A></A>",
        ] {
            assert_eq!(read(wrong).err(), Some(FormatFault::Unreadable), "{wrong}");
        }
        let deep = format!("<A>{}{}</A>", "<D>".repeat(40), "</D>".repeat(40));
        assert!(read(&deep).is_err());
        assert_eq!(read(&"<E/>".repeat(200)).err(), Some(FormatFault::TooLarge));
        let other = b"<!DOCTYPE a><Document></Document>";
        assert!(document(other, 100, 10, "pacs.002", "A").is_err());
    }

    #[test]
    fn a_name_that_stands_twice_is_no_value() {
        let twice = read("<A><B>1</B><B>2</B><C><D>x</D></C></A>").unwrap();
        assert!(twice.one("B").is_none());
        assert_eq!(twice.text("C/D"), Some("x"));
        assert_eq!(twice.text("C"), None);
    }
}
