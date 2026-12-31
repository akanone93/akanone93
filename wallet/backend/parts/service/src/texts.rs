// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `messages` says and when: the rules of the release in force, and the texts of the
//! releases of the plugin `inbox` that the institution has approved (`RCH-083`). A text comes
//! only from a pack whose digest stands in the release and which the platform has signed.

use std::path::Path;
use std::sync::Arc;

use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use kit_contract::{Language, Value};
use kit_program::part::hex;
use kit_program::run::StartFault;
use messages::{Book, MessageChannel, Rule, RuleBook, Timing, Words};
use reach::texts::{Approved, PackKey, Shelf};
use standing::{Live, Release};

/// The plugin whose texts are the messages.
const PLUGIN: &str = "inbox";
/// The largest text pack.
const LARGEST: u64 = 32 * 1024 * 1024;

/// The keys of the platform for text packs (`K-51`), more than one while they are exchanged:
/// points of P-256, signatures as `r` and `s`.
struct Platform(Vec<Vec<u8>>);

impl Platform {
    /// One key in hexadecimal digits on each line of the file `text-packs`.
    fn read(keys: &Path) -> Option<Self> {
        let text = std::fs::read_to_string(keys.join("text-packs")).ok()?;
        let point = |line: &str| hex(line).filter(|key| key.len() == 65);
        let all: Vec<_> = text.lines().map(point).collect::<Option<_>>()?;
        (!all.is_empty()).then_some(Self(all))
    }
}

impl PackKey for Platform {
    fn signed(&self, bytes: &[u8], signature: &[u8]) -> bool {
        self.0.iter().any(|key| {
            let key = UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, key);
            key.verify(bytes, signature).is_ok()
        })
    }
}

/// What the module says for one release.
pub(crate) struct Told {
    pub(crate) rules: RuleBook,
    pub(crate) shelf: Shelf,
    /// The digest of the release approved last; empty before the first.
    pub(crate) newest: String,
    pub(crate) institution: String,
    pub(crate) language: Language,
    pub(crate) timing: Timing,
}

fn wrong(what: &'static str) -> StartFault {
    StartFault::Serve(what)
}

fn digits(bytes: &[u8]) -> String {
    let digit = |half: u8| char::from_digit(u32::from(half), 16);
    let halves = bytes.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    halves.filter_map(digit).collect()
}

fn small(path: &Path) -> Option<Vec<u8>> {
    let size = std::fs::metadata(path).ok()?.len();
    (size <= LARGEST).then(|| std::fs::read(path).ok())?
}

/// The entries of the approved list, the oldest first.
fn approved(release: &Release) -> Option<Vec<Approved>> {
    let mut found = release.documents("releases");
    let Some((_, document)) = found.find(|(name, _)| *name == PLUGIN) else {
        return Some(Vec::new());
    };
    let all = document.get("approved")?.as_array()?.iter();
    all.map(|entry| {
        let word = |name| entry.get(name).and_then(Value::as_str);
        let languages = entry.get("languages")?.as_array()?.iter();
        let languages = languages.map(|one| one.as_str().map(str::to_owned));
        Some(Approved {
            release: word("release")?.to_owned(),
            pack_digest: hex(word("textPack")?)?.try_into().ok()?,
            languages: languages.collect::<Option<_>>()?,
        })
    })
    .collect()
}

/// The approved packs that lie in the folder, each as `<digest>.json` with `<digest>.sig`. An
/// older one may be gone; without the newest the release is not used.
fn shelf(approved: &[Approved], folder: Option<&Path>, keys: &Path) -> Option<Shelf> {
    let mut shelf = Shelf::default();
    let Some(newest) = approved.last() else {
        return Some(shelf);
    };
    let key = Platform::read(keys)?;
    for one in approved {
        let name = digits(&one.pack_digest);
        let read = |kind| small(&folder?.join(format!("{name}.{kind}")));
        let admitted = read("json")
            .zip(read("sig"))
            .is_some_and(|(pack, signature)| shelf.admit(one, &pack, &signature, &key).is_ok());
        if !admitted && one.release == newest.release {
            return None;
        }
    }
    Some(shelf)
}

/// The rules and texts of a release.
pub(crate) fn told(
    release: &Release,
    (folder, keys): (Option<&Path>, &Path),
    language: Language,
    timing: Timing,
) -> Result<Told, StartFault> {
    let mut documents = release.documents("message_rules").map(|(_, rules)| rules);
    let rules = match (documents.next(), documents.next()) {
        (None, _) => RuleBook::default(),
        (Some(one), None) => RuleBook::read(one).map_err(|_| wrong("the rules of messages"))?,
        (Some(_), Some(_)) => return Err(wrong("more than one document of rules")),
    };
    let approved = approved(release).ok_or(wrong("the approved releases"))?;
    let shelf = shelf(&approved, folder, keys).ok_or(wrong("the approved text pack"))?;
    let mut own = release.documents("institution").map(|(_, own)| own);
    let name = own.next().and_then(|own| own.get("legalName")?.as_str());
    Ok(Told {
        rules,
        shelf,
        newest: approved
            .last()
            .map_or_else(String::new, |last| last.release.clone()),
        institution: name.unwrap_or_default().to_owned(),
        language,
        timing,
    })
}

/// The book of the module: always that of the release in force.
pub(crate) struct Texts(pub(crate) Arc<Live<Told>>);

impl Book for Texts {
    fn rules(&self, event: &str) -> Vec<Rule> {
        self.0.now().rules.of_event(event)
    }

    fn rule_of(&self, template_key: &str) -> Option<Rule> {
        self.0.now().rules.of_key(template_key)
    }

    fn release(&self) -> String {
        self.0.now().newest.clone()
    }

    fn all_rules(&self) -> Vec<Rule> {
        self.0.now().rules.all()
    }

    fn institution(&self) -> String {
        self.0.now().institution.clone()
    }

    fn default_language(&self) -> Language {
        self.0.now().language.clone()
    }

    fn text(
        &self,
        release: &str,
        key: &str,
        channel: MessageChannel,
        language: &Language,
    ) -> Option<String> {
        let told = self.0.now();
        // A message names its release for ever; another one never takes its place here.
        let pack = told
            .shelf
            .pack(release)
            .filter(|pack| pack.release == release)?;
        let key = format!("message.{key}.{}", channel.code());
        let found = pack.text(&key, &[language.as_str().to_owned()]).ok()?;
        Some(found.text.to_owned())
    }

    fn words(&self, release: &str, language: &Language) -> Option<Words> {
        let told = self.0.now();
        let pack = told
            .shelf
            .pack(release)
            .filter(|pack| pack.release == release)?;
        let words = pack.words(language.as_str())?;
        Some(Words {
            secrets: words.secrets.clone(),
            asks: words.asks.clone(),
            negations: words.negations.clone(),
        })
    }

    fn timing(&self) -> Timing {
        self.0.now().timing
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::disallowed_methods)]

    use aws_lc_rs::digest::{SHA256, digest};
    use aws_lc_rs::rand::SystemRandom;
    use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair as _};

    use super::*;

    // Verifies: RCH-083, MSG-030.
    // Example: RCH-083/a.
    #[test]
    fn a_pack_counts_only_with_its_digest_and_a_key_of_the_platform() {
        let folder = std::env::temp_dir().join(format!("wallet-texts-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let release = "ab".repeat(32);
        let bytes =
            format!(r#"{{"release":"{release}","languages":[],"texts":{{}},"words":{{}}}}"#);
        let (own, other) = [(); 2]
            .map(|()| EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap())
            .into();
        let sum = digest(&SHA256, bytes.as_bytes());
        let one = |pack_digest: &[u8]| Approved {
            release: release.clone(),
            pack_digest: pack_digest.try_into().unwrap(),
            languages: Vec::new(),
        };
        let name = digits(sum.as_ref());
        let keys = |all: &[&EcdsaKeyPair]| {
            let lines: Vec<_> = all
                .iter()
                .map(|k| digits(k.public_key().as_ref()))
                .collect();
            std::fs::write(folder.join("text-packs"), lines.join("\n")).unwrap();
        };
        let signature = own.sign(&SystemRandom::new(), bytes.as_bytes()).unwrap();
        std::fs::write(folder.join(format!("{name}.json")), &bytes).unwrap();
        std::fs::write(folder.join(format!("{name}.sig")), signature.as_ref()).unwrap();
        let approved = [one(sum.as_ref())];
        let read = |approved: &[Approved]| shelf(approved, Some(&folder), &folder).is_some();

        // No key file, a foreign key, and both keys while they are exchanged.
        assert!(!read(&approved));
        keys(&[&other]);
        assert!(!read(&approved));
        keys(&[&other, &own]);
        assert!(read(&approved));
        // An approval that names another digest, and no folder at all.
        assert!(!read(&[one(&[7; 32])]));
        assert!(shelf(&approved, None, &folder).is_none());
        // Bytes changed after the signature.
        std::fs::write(folder.join(format!("{name}.json")), bytes + " ").unwrap();
        assert!(!read(&approved));
        // Without an approval nothing is read.
        assert!(read(&[]));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
