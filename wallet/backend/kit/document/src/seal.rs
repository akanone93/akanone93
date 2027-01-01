// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Seals a PDF that the renderer has drawn (`PAdES`, baseline B-B): an addition at the end of the
//! file with an unseen signature field. What was drawn is not touched. The key stays where it
//! is: only the bytes to sign go out through [`Seal`].

use core::fmt::Write as _;
use core::future::Future;
use core::pin::Pin;

use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};

use crate::signed::{self, Certificate};

/// Why a file has no seal. It is then not given out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SealFault {
    /// The key did not answer.
    #[error("the document key did not answer")]
    NoAnswer,
    /// The answer does not fit the certificate, or the certificate cannot seal.
    #[error("the signature does not fit the certificate")]
    WrongKey,
    /// The file is not one of the renderer.
    #[error("the file is not a paper of the renderer")]
    Form,
}

/// The answer of a key.
pub type Sealed<'a> = Pin<Box<dyn Future<Output = Result<Vec<u8>, SealFault>> + Send + 'a>>;

/// The document key of one module (K-27), wherever it is kept.
pub trait Seal: Send + Sync {
    /// Its certificate and those above it, the own one first. Public.
    fn certificates(&self) -> &[Vec<u8>];
    /// Signs these bytes: ECDSA on P-256 with SHA-256, as DER.
    fn sign<'a>(&'a self, content: &'a [u8]) -> Sealed<'a>;
}

/// The most bytes of a signature on P-256 as DER.
pub(crate) const MOST_SIGNATURE: usize = 72;
/// What stands before and after the bytes that hold the seal.
pub(crate) const OPENS: &str = "/Contents<";
pub(crate) const CLOSES: &str = ">/ByteRange[0 ";
/// The digits of a number in the range, with leading spaces.
const DIGITS: usize = 10;

pub(crate) fn hash(bytes: &[u8]) -> Vec<u8> {
    digest(&SHA256, bytes).as_ref().to_vec()
}

fn number_after(text: &str, name: &str) -> Option<usize> {
    let rest = text.get(text.find(name)?.checked_add(name.len())?..)?;
    let rest = rest.trim_start_matches([' ', '[']);
    let end = rest.find(|c: char| !c.is_ascii_digit())?;
    rest.get(..end)?.parse().ok()
}

/// The parts of the drawn file that the addition names.
struct Drawn<'a> {
    file: &'a [u8],
    table: usize,
    trailer: &'a str,
}

fn last(bytes: &[u8], wanted: &[u8]) -> Option<usize> {
    bytes.windows(wanted.len()).rposition(|w| w == wanted)
}

impl<'a> Drawn<'a> {
    fn read(file: &'a [u8]) -> Option<Self> {
        let end = last(file, b"startxref\n")?;
        let tail = std::str::from_utf8(file.get(end..)?).ok()?;
        let table = number_after(tail, "startxref\n")?;
        let begins = last(file.get(..end)?, b"trailer\n")?;
        let trailer = std::str::from_utf8(file.get(begins..end)?).ok()?;
        file.get(table..)?.starts_with(b"xref\n0 ").then_some(Self {
            file,
            table,
            trailer,
        })
    }

    /// The dictionary of an object without its brackets.
    fn object(&self, number: usize) -> Option<&'a str> {
        let entries = self.file.get(self.table.checked_add(7)?..)?;
        let entries = entries.get(entries.iter().position(|b| *b == b'\n')?.checked_add(1)?..)?;
        let from = number.checked_mul(20)?;
        let entry = entries.get(from..from.checked_add(10)?)?;
        let at: usize = std::str::from_utf8(entry).ok()?.parse().ok()?;
        let object = self.file.get(at..)?;
        let head = format!("{number} 0 obj\n<<");
        let object = object.strip_prefix(head.as_bytes())?;
        let end = object.windows(9).position(|w| w == b">>\nendobj")?;
        std::str::from_utf8(object.get(..end)?).ok()
    }
}

/// The time of `2026-12-01T09:15:04.120Z` as a PDF writes it.
fn time(at: &str) -> Option<String> {
    let digits: String = at.get(..19)?.chars().filter(char::is_ascii_digit).collect();
    (digits.len() == 14 && at.ends_with('Z')).then(|| format!("D:{digits}Z"))
}

/// The file with an empty place for the seal, and where that place begins and ends.
struct Prepared {
    file: Vec<u8>,
    from: usize,
    until: usize,
}

/// The objects that are added, and where each begins.
#[derive(Default)]
struct Added {
    file: Vec<u8>,
    places: Vec<(usize, usize)>,
}

impl Added {
    fn object(&mut self, number: usize, content: &str) {
        self.places.push((number, self.file.len()));
        let object = format!("{number} 0 obj\n<<{content}>>\nendobj\n");
        self.file.extend(object.into_bytes());
    }

    /// The table of the added objects and the end of the file.
    fn close(&mut self, drawn: &Drawn<'_>, catalog: usize, size: usize) -> Option<()> {
        let table = self.file.len();
        let mut text = String::from("xref\n");
        self.places.sort_unstable();
        for (number, place) in &self.places {
            write!(text, "{number} 1\n{place:010} 00000 n\r\n").ok()?;
        }
        let trailer = drawn.trailer;
        let information = number_after(trailer, "/Info ")?;
        let first_id = trailer.get(trailer.find("/ID[(")?.checked_add(5)?..)?;
        let first_id = first_id.get(..first_id.find(')')?)?;
        let mut second_id = String::new();
        for byte in hash(drawn.file).iter().take(16) {
            write!(second_id, "{byte:02x}").ok()?;
        }
        write!(
            text,
            "trailer\n<</Size {size}/Root {catalog} 0 R/Info {information} 0 R\
             /ID[({first_id})<{second_id}>]/Prev {}>>\nstartxref\n{table}\n%%EOF\n",
            drawn.table
        )
        .ok()?;
        self.file.extend(text.into_bytes());
        Some(())
    }
}

/// Adds the unseen field and the place for a seal of `room` bytes.
fn prepared(file: &[u8], at: &str, room: usize) -> Option<Prepared> {
    let drawn = Drawn::read(file)?;
    let field = number_after(drawn.trailer, "/Size ")?;
    let holder = field.checked_add(1)?;
    let catalog_number = number_after(drawn.trailer, "/Root ")?;
    let catalog = drawn.object(catalog_number)?;
    let pages = drawn.object(number_after(catalog, "/Pages ")?)?;
    let page_number = number_after(pages, "/Kids")?;
    let page = drawn.object(page_number)?;
    if catalog.contains("/AcroForm") || page.contains("/Annots") {
        return None;
    }
    let mut added = Added {
        file: file.to_vec(),
        ..Added::default()
    };
    if added.file.last() != Some(&b'\n') {
        added.file.push(b'\n');
    }
    let form = format!("{catalog}/AcroForm<</Fields[{field} 0 R]/SigFlags 3>>");
    added.object(catalog_number, &form);
    added.object(page_number, &format!("{page}/Annots[{field} 0 R]"));
    // Outside the page: nobody sees it, and no reader of the page speaks of it.
    let widget = format!(
        "/Type/Annot/Subtype/Widget/FT/Sig/T(seal)/TU(seal)/F 132/Rect[-9 -9 -9 -9]\
         /P {page_number} 0 R/V {holder} 0 R"
    );
    added.object(field, &widget);
    let time = time(at)?;
    let start =
        format!("/Type/Sig/Filter/Adobe.PPKLite/SubFilter/ETSI.CAdES.detached/M({time}){OPENS}");
    let digits = room.checked_mul(2)?;
    let head = format!("{holder} 0 obj\n<<").len();
    let blank = " ".repeat(DIGITS.checked_mul(3)?.checked_add(2)?);
    let zeros = "0".repeat(digits);
    // The place holds the brackets too: only they and the seal are outside what is signed.
    let from = added
        .file
        .len()
        .checked_add(head)?
        .checked_add(start.len())?;
    let from = from.checked_sub(1)?;
    let until = from.checked_add(digits)?.checked_add(2)?;
    added.object(holder, &format!("{start}{zeros}{CLOSES}{blank}]"));
    added.close(&drawn, catalog_number, holder.checked_add(1)?)?;
    let after = added.file.len().checked_sub(until)?;
    let range = format!("{from:>10} {until:>10} {after:>10}");
    let place = until.checked_sub(1)?.checked_add(CLOSES.len())?;
    let slot = added.file.get_mut(place..place.checked_add(range.len())?)?;
    slot.copy_from_slice(range.as_bytes());
    Some(Prepared {
        file: added.file,
        from,
        until,
    })
}

/// Seals a file of the renderer as made at this time, such as `2026-12-01T09:15:04.120Z`.
///
/// # Errors
/// [`SealFault`]; a file without a seal is never given back.
pub async fn sealed(file: &[u8], at: &str, by: &dyn Seal) -> Result<Vec<u8>, SealFault> {
    let chain = by.certificates();
    let own = chain.first().ok_or(SealFault::WrongKey)?;
    let certificate = Certificate::read(own).ok_or(SealFault::WrongKey)?;
    let certificate_hash = hash(own);
    let blank = [0; MOST_SIGNATURE];
    let room = signed::message(chain, &certificate_hash, &[0; 32], &blank);
    let room = room.ok_or(SealFault::WrongKey)?.len();
    let mut ready = prepared(file, at, room).ok_or(SealFault::Form)?;
    let signed = signed_bytes(&ready.file, ready.from, ready.until).ok_or(SealFault::Form)?;
    let digest = hash(&signed);
    let content = signed::to_sign(&digest, &certificate_hash);
    let signature = by.sign(&content).await?;
    if signature.len() > MOST_SIGNATURE {
        return Err(SealFault::WrongKey);
    }
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, certificate.key)
        .verify(&content, &signature)
        .map_err(|_| SealFault::WrongKey)?;
    let message = signed::message(chain, &certificate_hash, &digest, &signature);
    let mut written = String::new();
    for byte in message.ok_or(SealFault::Form)? {
        write!(written, "{byte:02x}").map_err(|_| SealFault::Form)?;
    }
    let begins = ready.from.saturating_add(1);
    ready
        .file
        .get_mut(begins..begins.saturating_add(written.len()))
        .ok_or(SealFault::Form)?
        .copy_from_slice(written.as_bytes());
    Ok(ready.file)
}

/// Everything but the place of the seal.
pub(crate) fn signed_bytes(file: &[u8], from: usize, until: usize) -> Option<Vec<u8>> {
    Some([file.get(..from)?, file.get(until..)?].concat())
}
