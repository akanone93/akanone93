// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a serving program knows of the others: the keys that sign tokens, the signed lists and
//! where they come from, and the rights of who acts for somebody else.

use std::sync::Arc;
use std::time::Duration;

use kit_contract::Module;
use kit_flow::Boundaries;
use kit_ids::SystemClock;
use kit_request::{ListKeys, ListOwner, Part, Setup};
use proofs::{Algorithm, Key, Keys, Session, StaffSession, Word as _};

use crate::client::Target;
use crate::ground::Persons;
use crate::lists::{Copies, Remote, Source};
use crate::part::{Common, hex};
use crate::rights::{PARTY_SERVICE, PartyRights};
use crate::run::StartFault;
use crate::tls::FolderSource;

impl Common {
    /// What checks passes: the file `tokens` in the folder of keys, with lines
    /// `identity <name> <hex of the public key>` and `staff <name> <hex>`; the lists may tell
    /// the keys instead. Without the file and without lists (`told`) every call for a person
    /// is refused.
    ///
    /// # Errors
    /// For a file that cannot be read completely.
    pub fn persons(&self, told: bool) -> Result<Option<Persons>, StartFault> {
        let text = std::fs::read_to_string(self.keys.join("tokens")).ok();
        if text.is_none() && !told {
            return Ok(None);
        }
        let setup = Setup {
            identity_issuer: self.issuer(Module::Identity)?,
            staff_issuer: self.issuer(Module::Staff)?,
            tolerance: Duration::from_secs(1),
            home: self.home,
        };
        let text = text.unwrap_or_default();
        let lines = text.lines().filter(|line| !line.is_empty());
        let keys: Option<Vec<Key>> = lines.map(|line| self.token_key(&setup, line)).collect();
        let keys = keys.and_then(|keys| Keys::new(keys).ok());
        let keys = keys.ok_or(StartFault::Keys("the keys of tokens"))?;
        let rights = None;
        Ok(Some(Persons {
            setup,
            keys,
            rights,
            approvals: None,
        }))
    }

    /// The job of the lists: the owners of the settings and `local`, which the program of an
    /// owner gives itself, with the keys of the file `lists` in the folder of keys, with lines
    /// `identity <hex>` and `staff <hex>`.
    ///
    /// # Errors
    /// For lists without a file that can be read completely.
    pub fn lists(
        &self,
        certificates: &Arc<FolderSource>,
        local: Vec<Source>,
    ) -> Result<Option<Copies>, StartFault> {
        let mut sources = local;
        for (owner, address) in &self.owners {
            let (module, service) = match owner {
                ListOwner::Identity => (Module::Identity, "wallet.v1.IdentityService"),
                ListOwner::Staff => (Module::Staff, "wallet.v1.StaffService"),
            };
            let part = Part::home(module).ok_or(StartFault::Keys("the keys of lists"))?;
            let target = Target {
                part,
                address: *address,
                service,
                boundaries: Boundaries::default(),
            };
            let giver = Arc::new(Remote {
                home: self.home,
                target,
                source: certificates.clone(),
                time: Arc::new(SystemClock),
            });
            sources.push(Source {
                owner: *owner,
                giver,
            });
        }
        if sources.is_empty() {
            return Ok(None);
        }
        let unread = StartFault::Keys("the keys of lists");
        let Ok(text) = std::fs::read_to_string(self.keys.join("lists")) else {
            return Err(unread);
        };
        let mut keys = ListKeys::default();
        for line in text.lines().filter(|line| !line.is_empty()) {
            let (owner, public) = line.split_once(' ').unwrap_or((line, ""));
            let public = hex(public).filter(|public| public.len() == 65);
            match (owner, public) {
                ("identity", Some(public)) => keys.identity = Some(public),
                ("staff", Some(public)) => keys.staff = Some(public),
                _ => return Err(unread),
            }
        }
        Ok(Some(Copies { sources, keys }))
    }

    /// What checks passes, with `party.CheckRight` of the part `people` for who acts for
    /// somebody else, where its address is set.
    pub(crate) fn persons_with_rights(
        &self,
        source: Arc<FolderSource>,
        told: bool,
    ) -> Result<Option<Persons>, StartFault> {
        let mut persons = self.persons(told)?;
        let part = Part::home(Module::Parties);
        if let (Some(persons), Some(address), Some(part)) = (persons.as_mut(), self.people, part) {
            persons.rights = Some(Arc::new(PartyRights {
                home: self.home,
                people: Target {
                    part,
                    address,
                    service: PARTY_SERVICE,
                    boundaries: Boundaries::default(),
                },
                source,
                time: Arc::new(SystemClock),
            }));
        }
        Ok(persons)
    }

    fn issuer(&self, module: Module) -> Result<String, StartFault> {
        let part = Part::home(module).ok_or(StartFault::Keys("the keys of tokens"))?;
        Ok(self.home.identity(part))
    }

    fn token_key(&self, setup: &Setup, line: &str) -> Option<Key> {
        let words: Vec<&str> = line.split(' ').collect();
        let [signer, name, public] = words.as_slice() else {
            return None;
        };
        let cell = proofs::CellId::read(&self.home.cell.to_string()).ok()?;
        let name = proofs::Text::read(name).ok()?;
        let public = hex(public)?;
        let (algorithm, env) = (Algorithm::Es256, self.home.env);
        let key = |issuer: &str| proofs::Text::read(issuer).ok();
        match *signer {
            "identity" => {
                let issuer = key(&setup.identity_issuer)?;
                Key::new::<Session>(name, algorithm, issuer, cell, env, &public).ok()
            }
            "staff" => {
                let issuer = key(&setup.staff_issuer)?;
                Key::new::<StaffSession>(name, algorithm, issuer, cell, env, &public).ok()
            }
            _ => None,
        }
    }
}
