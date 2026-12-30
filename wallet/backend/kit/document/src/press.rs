// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Prints: one process of the part `worker` for one paper, then the seal.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use kit_sandbox::{ChildLimits, HandFault, hand};
use tokio::sync::Semaphore;

use crate::seal::{Seal, SealFault, sealed};
use crate::{MOST_INPUT, Paper};

/// Where the program is and how much it may do.
#[derive(Clone, Debug)]
pub struct Workshop {
    /// The program `worker`.
    pub program: PathBuf,
    /// The folder with the fonts of the installation.
    pub fonts: PathBuf,
    /// How many papers are drawn at the same time; the others wait.
    pub at_once: usize,
    /// How long one may take.
    pub time: Duration,
    /// The most bytes of a finished paper.
    pub most: u64,
}

/// Why there is no paper.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PressFault {
    /// The paper says something that cannot be printed; it stays so.
    #[error("the paper cannot be printed")]
    Refused,
    /// The program did not start or not end; a repeat may help.
    #[error("the program for papers did not answer")]
    NoAnswer,
    /// No seal, so no paper.
    #[error(transparent)]
    Seal(#[from] SealFault),
}

/// Draws papers and seals them with the key of one module.
pub struct Press {
    workshop: Workshop,
    places: Arc<Semaphore>,
    seal: Arc<dyn Seal>,
}

impl Press {
    /// A press with the document key of a module.
    #[must_use]
    pub fn new(workshop: Workshop, seal: Arc<dyn Seal>) -> Self {
        let places = Arc::new(Semaphore::new(workshop.at_once.max(1)));
        Self {
            workshop,
            places,
            seal,
        }
    }

    async fn draw(&self, paper: &Paper, how: &'static str) -> Result<Vec<u8>, PressFault> {
        let input = paper.written().ok_or(PressFault::Refused)?;
        let place = Arc::clone(&self.places).acquire_owned().await;
        let place = place.map_err(|_| PressFault::NoAnswer)?;
        let workshop = self.workshop.clone();
        let drawn = tokio::task::spawn_blocking(move || {
            // The place is free again only when the process has ended.
            let _place = place;
            let fonts = workshop.fonts.to_str().ok_or(HandFault::Start)?;
            let limits = ChildLimits {
                input: MOST_INPUT,
                output: workshop.most,
                time: workshop.time,
            };
            hand(&workshop.program, &[how, fonts], &input, limits)
        });
        match drawn.await {
            Ok(Ok(file)) => Ok(file),
            // It ended by itself: this paper cannot be drawn.
            Ok(Err(HandFault::Ended(None) | HandFault::TooLarge | HandFault::Output)) => {
                Err(PressFault::Refused)
            }
            Ok(Err(_)) | Err(_) => Err(PressFault::NoAnswer),
        }
    }

    /// The paper as a sealed PDF.
    ///
    /// # Errors
    /// [`PressFault`]
    pub async fn paper(&self, paper: &Paper) -> Result<Vec<u8>, PressFault> {
        let drawn = self.draw(paper, "paper").await?;
        Ok(sealed(&drawn, &paper.made_at, self.seal.as_ref()).await?)
    }

    /// The first page as a PNG picture. A picture has no seal: its QR code leads to the check.
    ///
    /// # Errors
    /// [`PressFault`]
    pub async fn picture(&self, paper: &Paper) -> Result<Vec<u8>, PressFault> {
        self.draw(paper, "picture").await
    }
}
