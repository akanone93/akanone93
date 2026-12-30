// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The daily work, the files and the counter as the tests have them.

#![allow(
    clippy::unused_async_trait_impl,
    reason = "the parts of a test answer at once"
)]

use kit_contract::{Code, Principal, Token};
use kit_ids::{BusinessDate, PartyId, PrivateTextId};
use operations::{Alarms, Daily, Down, Files, PeerFault, Record, Sheet, Watch};

use crate::world::Others;

impl Daily for Others {
    fn checklist(&self, _: &Code) -> Vec<Code> {
        vec![Code::parse("sample").unwrap()]
    }

    fn due_checklists(&self) -> Vec<(Code, BusinessDate)> {
        self.due
            .lock()
            .unwrap()
            .iter()
            .map(|role| (Code::parse(role).unwrap(), self.today()))
            .collect()
    }

    fn today(&self) -> BusinessDate {
        BusinessDate::parse("2026-12-01").unwrap()
    }

    async fn note_has_customer_data(&self, _: &Principal, _: PrivateTextId) -> Result<bool, Down> {
        Ok(*self.personal.lock().unwrap())
    }

    // A stand-in that binds the text to its row; the program encrypts.
    fn seal(&self, row: &[u8], plain: &[u8]) -> Vec<u8> {
        row.iter()
            .copied()
            .chain(plain.iter().map(|b| b ^ 0x5a))
            .collect()
    }

    fn open(&self, row: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
        let text = sealed.strip_prefix(row)?;
        Some(text.iter().map(|b| b ^ 0x5a).collect())
    }

    fn is_live(&self) -> bool {
        *self.live.lock().unwrap()
    }

    async fn probe(&self, key: &str) -> Result<(), Down> {
        self.probes.lock().unwrap().push(key.to_owned());
        Ok(())
    }
}

/// The one line of the file of a bulk action in the tests.
pub(crate) const BULK_FILE: &[u8] =
    b"pty_01m8qedc00e008000000000001,pty_01m8qedc00e008000000000001\n";

impl Files for Others {
    async fn rows(&self, _: &Principal, _: &Code, _: &[Code], _: bool) -> Result<Sheet, PeerFault> {
        let count = *self.sheet.lock().unwrap();
        Ok(Sheet {
            header: vec!["name".to_owned()],
            rows: vec![vec!["=HYPERLINK(\"x\")".to_owned()]; count.unwrap_or(1)],
            persons: 1,
        })
    }

    async fn change_class(&self, _: &Principal, _: &str) -> Result<i16, Down> {
        Ok(3)
    }

    async fn bulk_file(&self, _: &Principal, _: &str) -> Result<Vec<u8>, PeerFault> {
        Ok(BULK_FILE.to_vec())
    }

    async fn presence(
        &self,
        _: &Principal,
        _: PartyId,
        _: &'static str,
        _: &Token,
    ) -> Result<bool, PeerFault> {
        Ok(!*self.absent.lock().unwrap())
    }

    fn needs_presence(&self, _: &Principal, _: &str) -> bool {
        *self.counter.lock().unwrap()
    }

    fn export_max_rows(&self) -> u32 {
        self.max_rows.lock().unwrap().unwrap_or(3)
    }

    fn export_lifetime_seconds(&self) -> u32 {
        86_400
    }

    fn bulk_max_rows(&self) -> u32 {
        5
    }

    fn persons_step(&self) -> u32 {
        500
    }
}

impl Watch for Others {
    async fn store(&self, records: &[Record]) -> Result<(), Down> {
        if *self.down.lock().unwrap() {
            return Err(Down);
        }
        self.watched.lock().unwrap().extend_from_slice(records);
        Ok(())
    }
}

impl Alarms for Others {
    fn raise(&self, code: &'static str, _: &str) {
        self.alerts.lock().unwrap().push(code);
    }
}
