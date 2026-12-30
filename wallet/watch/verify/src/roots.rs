// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The roots: every minute the heads of all chains are joined, signed, stored and witnessed
//! (SAF-023), and everybody can check a range with public keys alone (SAF-024).

use std::collections::BTreeMap;

use proofs::{
    Algorithm, CellId, Common, Draft, Env, Expected, Hash, Instant, Keys, Root, Single, Statement,
    Text, Tolerance, Witness, Word as _,
};

use crate::{Archive, Entry, Fault, start};

const STREAM: &str = "roots";
/// How long the signature of a root can be used: less than the longest life of its type.
const LIFE: u64 = 365 * 24 * 60 * 60 * 1000;

/// A key that signs. The private part stays in a key service.
pub trait Signer {
    /// The name of the key.
    fn kid(&self) -> &Text;
    /// The algorithm of the key.
    fn algorithm(&self) -> Algorithm;
    /// The signature over the bytes.
    ///
    /// # Errors
    /// [`Fault::Store`] if the key service does not answer.
    fn sign(&self, bytes: &[u8]) -> Result<Vec<u8>, Fault>;
}

/// Who signs statements, and for whom.
#[derive(Clone)]
pub struct Stamp {
    /// Identity of the signer.
    pub issuer: Text,
    /// Who may use the statement.
    pub audience: Text,
    /// The cell.
    pub cell: CellId,
    /// The environment.
    pub env: Env,
}

impl Stamp {
    /// Signs a statement.
    ///
    /// # Errors
    /// [`Fault::Signature`] if the statement cannot be made.
    pub fn sign<T: proofs::Kind>(
        &self,
        key: &impl Signer,
        id: &str,
        times: (Instant, Instant),
        body: &T,
    ) -> Result<String, Fault> {
        let common = Common {
            iss: self.issuer.clone(),
            aud: vec![self.audience.clone()],
            cell: self.cell.clone(),
            env: self.env,
            iat: times.0,
            exp: times.1,
            jti: Text::read(id).map_err(|_| Fault::Form)?,
        };
        let draft =
            Draft::new(key.algorithm(), key.kid(), &common, body).map_err(|_| Fault::Signature)?;
        let signature = key.sign(draft.bytes())?;
        let statement = draft.sign(&signature).map_err(|_| Fault::Signature)?;
        Ok(statement.as_str().to_owned())
    }

    fn check<T: Single>(
        &self,
        text: &str,
        at: Instant,
        keys: &Keys,
    ) -> Result<proofs::Statement<proofs::Checked<T>>, Fault> {
        let expected = Expected {
            issuer: self.issuer.as_str(),
            audience: self.audience.as_str(),
            cell: &self.cell,
            env: self.env,
            now: at,
            tolerance: Tolerance::default(),
        };
        Statement::received(text.to_owned())
            .check::<T>(&expected, keys, proofs::RegisterEntry::entered)
            .map_err(|_| Fault::Signature)
    }
}

/// The head of one chain: its name, the number of entries and the hash of the last.
pub type Heads = BTreeMap<String, (u64, Hash)>;

/// A root as the archive holds it.
struct Stored {
    at: Instant,
    root: String,
    witness: String,
    heads: Heads,
}

fn lines(heads: &Heads) -> String {
    let line = |(name, (count, head)): (&String, &(u64, Hash))| {
        format!("\n{name} {} {}", count.write(), head.write())
    };
    heads.iter().map(line).collect()
}

fn parse(bytes: &[u8]) -> Result<Stored, Fault> {
    let text = core::str::from_utf8(bytes).map_err(|_| Fault::Form)?;
    let mut all = text.split('\n');
    let mut next = || all.next().ok_or(Fault::Form);
    let at = u64::read(next()?).map_err(|_| Fault::Form)?;
    let at = Instant::from_millis(at).map_err(|_| Fault::Form)?;
    let (root, witness) = (next()?.to_owned(), next()?.to_owned());
    let mut heads = Heads::new();
    for line in all {
        let mut parts = line.split(' ');
        let mut part = || parts.next().ok_or(Fault::Form);
        let name = part()?.to_owned();
        let count = u64::read(part()?).map_err(|_| Fault::Form)?;
        let head = Hash::read(part()?).map_err(|_| Fault::Form)?;
        if parts.next().is_some() || heads.insert(name, (count, head)).is_some() {
            return Err(Fault::Form);
        }
    }
    Ok(Stored {
        at,
        root,
        witness,
        heads,
    })
}

/// The body of root `n` over these heads, after the root with the hash `prev`.
///
/// # Errors
/// [`Fault::Form`].
pub fn body(n: u64, prev: Hash, heads: &Heads) -> Result<Root, Fault> {
    let count = heads
        .values()
        .try_fold(0_u64, |sum, (count, _)| sum.checked_add(*count));
    Ok(Root {
        chain: Text::read("cell").map_err(|_| Fault::Form)?,
        n,
        count: count.ok_or(Fault::Form)?,
        head: Hash::of(lines(heads).as_bytes()),
        prev,
    })
}

/// Signs root `n`, has the second place sign it and stores both. Without the signature of the
/// second place nothing is stored; the caller tells safety staff after 15 min.
///
/// # Errors
/// [`Fault`] of a key service or of the archive.
pub fn seal(
    archive: &impl Archive,
    watch: (&Stamp, &impl Signer),
    second: (&Stamp, &impl Signer),
    (n, prev): (u64, Hash),
    heads: &Heads,
    at: Instant,
) -> Result<Hash, Fault> {
    let until = at.as_millis().checked_add(LIFE).ok_or(Fault::Form)?;
    let until = Instant::from_millis(until).map_err(|_| Fault::Form)?;
    let body = body(n, prev, heads)?;
    let id = format!("root-{}", n.write());
    let root = watch.0.sign(watch.1, &id, (at, until), &body)?;
    let seen = Witness {
        chain: body.chain,
        n,
        count: body.count,
        head: body.head,
        prev,
    };
    let witness = second.0.sign(second.1, &id, (at, until), &seen)?;
    let hash = Hash::of(root.as_bytes());
    let stored = format!(
        "{}\n{root}\n{witness}{}",
        at.as_millis().write(),
        lines(heads)
    );
    archive.put(STREAM, n, stored.as_bytes())?;
    Ok(hash)
}

/// The public side of the two signers.
pub struct Public {
    /// The watch and its keys.
    pub watch: (Stamp, Keys),
    /// The second place and its keys.
    pub second: (Stamp, Keys),
}

/// The first place where the archive does not fit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Unfit {
    /// Number of the root.
    pub root: u64,
    /// Time of the last root that fitted: everything after it is in doubt.
    pub after: Option<Instant>,
    /// What does not fit.
    pub fault: Fault,
}

fn chain(
    archive: &impl Archive,
    name: &str,
    from: (u64, Hash),
    to: (u64, Hash),
) -> Result<(), Fault> {
    if to.0 < from.0 {
        return Err(Fault::Missing);
    }
    let mut head = from;
    while head.0 < to.0 {
        let n = head.0.checked_add(1).ok_or(Fault::Form)?;
        let bytes = archive.get(name, n)?.ok_or(Fault::Missing)?;
        let entry = Entry::read(&bytes)?;
        entry.follows(head)?;
        head = (n, entry.hash()?);
    }
    if head == to {
        Ok(())
    } else {
        Err(Fault::Broken)
    }
}

fn one(
    archive: &impl Archive,
    public: &Public,
    n: u64,
    prev: Hash,
    seen: &mut Heads,
    stored: &Stored,
) -> Result<Hash, Fault> {
    let wanted = body(n, prev, &stored.heads)?;
    let (stamp, keys) = &public.watch;
    let root = stamp.check::<Root>(&stored.root, stored.at, keys)?;
    let (stamp, keys) = &public.second;
    let witness = stamp.check::<Witness>(&stored.witness, stored.at, keys)?;
    let (root, witness) = (root.body(), witness.body());
    let same = |chain: &Text, m: u64, count: u64, head: Hash, before: Hash| {
        chain.as_str() == "cell"
            && (m, count, head, before) == (wanted.n, wanted.count, wanted.head, wanted.prev)
    };
    if !same(&root.chain, root.n, root.count, root.head, root.prev)
        || !same(
            &witness.chain,
            witness.n,
            witness.count,
            witness.head,
            witness.prev,
        )
    {
        return Err(Fault::Broken);
    }
    if seen.keys().any(|name| !stored.heads.contains_key(name)) {
        return Err(Fault::Missing);
    }
    for (name, to) in &stored.heads {
        let from = seen.get(name).copied().unwrap_or((0, start()));
        chain(archive, name, from, *to)?;
        seen.insert(name.clone(), *to);
    }
    Ok(Hash::of(stored.root.as_bytes()))
}

/// Checks every root from the first to `last` and every entry under them. `last` is the number
/// that the second place names, so that roots cut off at the end are seen.
///
/// # Errors
/// The first root that does not fit.
pub fn verify(archive: &impl Archive, public: &Public, last: u64) -> Result<(), Unfit> {
    let (mut prev, mut seen, mut after) = (start(), Heads::new(), None);
    for n in 1..=last {
        let unfit = |fault| Unfit {
            root: n,
            after,
            fault,
        };
        let bytes = archive.get(STREAM, n).map_err(unfit)?;
        let stored = parse(&bytes.ok_or(unfit(Fault::Missing))?).map_err(unfit)?;
        prev = one(archive, public, n, prev, &mut seen, &stored).map_err(unfit)?;
        after = Some(stored.at);
    }
    Ok(())
}
