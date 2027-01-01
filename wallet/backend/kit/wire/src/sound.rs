// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a program finds wrong with its own machine and papers before others suffer from it: a
//! clock that jumps (`SCR-046`) and a certificate that nobody has renewed (`SCR-033`).
//!
//! A program cannot ask the sources of time of its machine. It sees a jump by itself: the time
//! of the machine and the steady counter of the processor run side by side, and a clock that is
//! set moves only one of them. A slow correction, as every machine makes it, is no jump.

use std::io::Write as _;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use tokio::time::Instant as Steady;

use crate::health::Probe;
use crate::tls::{CertificateSource, Time, life};

/// How often a program looks.
pub const LOOK: Duration = Duration::from_secs(5);
/// How much of the life of a certificate has passed when its exchange has certainly failed.
const OLD: (i64, i64) = (2, 3);

/// What is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsound {
    /// The clock of the machine has jumped. The program is not ready until it starts again.
    Clock,
    /// Two thirds of the life of the certificate have passed and no new one has come.
    Certificate,
}

/// The look of a program at itself.
pub struct Sound {
    time: Time,
    source: Arc<dyn CertificateSource>,
    tolerance: Duration,
    steady: AtomicBool,
    last: Mutex<Option<(i64, Steady)>>,
    /// The end of the certificate that has been told.
    told: Mutex<Option<i64>>,
}

/// The moment from which a span is counted.
#[expect(
    clippy::disallowed_methods,
    reason = "how long something takes, never a time that is kept"
)]
fn passed() -> Steady {
    Steady::now()
}

fn millis(span: Duration) -> i64 {
    i64::try_from(span.as_millis()).unwrap_or(i64::MAX)
}

impl Sound {
    /// Looks at this clock and these papers. `tolerance` is `server.clockTolerance`.
    #[must_use]
    pub fn new(time: Time, source: Arc<dyn CertificateSource>, tolerance: Duration) -> Self {
        Self {
            time,
            source,
            tolerance,
            steady: AtomicBool::new(true),
            last: Mutex::default(),
            told: Mutex::default(),
        }
    }

    /// Whether the clock has never jumped since the program has started.
    #[must_use]
    pub fn steady(&self) -> bool {
        self.steady.load(Ordering::SeqCst)
    }

    /// Whether the program holds an authority and a certificate that counts now.
    #[must_use]
    pub fn certified(&self) -> bool {
        let now = self.time.now().unix_millis();
        let counts = self
            .life()
            .is_some_and(|(from, until)| from <= now && now < until);
        counts && self.source.authority().is_some()
    }

    fn life(&self) -> Option<(i64, i64)> {
        life(self.source.own()?.cert.first()?)
    }

    /// Looks once. Each thing is told once: a jump for good, an old certificate by itself.
    pub fn look(&self) -> Vec<Unsound> {
        let clock = self.jumped().then_some(Unsound::Clock);
        let papers = self.expiring().then_some(Unsound::Certificate);
        clock.into_iter().chain(papers).collect()
    }

    fn jumped(&self) -> bool {
        let before = passed();
        let wall = self.time.now().unix_millis();
        let after = passed();
        // A program that was held up between both cannot compare them.
        let held_up = after.duration_since(before);
        if held_up.saturating_mul(4) >= self.tolerance {
            return false;
        }
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((then, since)) = last.replace((wall, before)) else {
            return false;
        };
        let shown = wall.saturating_sub(then);
        let real = millis(before.duration_since(since));
        let off = shown.saturating_sub(real).saturating_abs();
        off > millis(self.tolerance) && self.steady.swap(false, Ordering::SeqCst)
    }

    fn expiring(&self) -> bool {
        let Some((from, until)) = self.life() else {
            return false;
        };
        let whole = until.saturating_sub(from);
        let gone = self.time.now().unix_millis().saturating_sub(from);
        let old = gone.saturating_mul(OLD.1) >= whole.saturating_mul(OLD.0);
        let mut told = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        old && told.replace(until) != Some(until)
    }
}

/// The clock and the certificate of a program without a database, looked at whenever it is
/// asked whether it is ready. What is wrong stands in its log.
pub fn looks(sound: Sound) -> [(&'static str, Probe); 2] {
    let sound = Arc::new(sound);
    let papers = sound.clone();
    let clock: Probe = Box::new(move || {
        for found in sound.look() {
            let said = match found {
                Unsound::Clock => "server.clockDifference",
                Unsound::Certificate => "server.certificateNotRenewed",
            };
            drop(writeln!(std::io::stderr(), "{said}"));
        }
        Box::pin(std::future::ready(sound.steady()))
    });
    let certificate: Probe = Box::new(move || Box::pin(std::future::ready(papers.certified())));
    [("clock", clock), ("certificate", certificate)]
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]
    #![allow(clippy::arithmetic_side_effects, reason = "small numbers of a test")]

    use std::sync::RwLock;

    use kit_ids::{FixedClock, Instant};
    use rcgen::{CertificateParams, KeyPair, SanType};
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    use rustls::sign::CertifiedKey;

    use super::*;

    const START: i64 = 1_767_225_600_000;

    #[derive(Debug, Default)]
    struct Papers(RwLock<Option<Arc<CertifiedKey>>>);

    impl Papers {
        /// A certificate that counts from and until so many minutes after the start.
        fn give(&self, from: i64, until: i64) {
            let at = |minutes: i64| {
                let seconds = (START / 1000) + minutes * 60;
                rcgen::date_time_ymd(1970, 1, 1) + Duration::from_secs(seconds.unsigned_abs())
            };
            let mut params = CertificateParams::default();
            params.not_before = at(from);
            params.not_after = at(until);
            let name = "spiffe://cell/part/people".try_into().unwrap();
            params.subject_alt_names = vec![SanType::URI(name)];
            let key = KeyPair::generate().unwrap();
            let own = params.self_signed(&key).unwrap();
            let key = PrivateKeyDer::Pkcs8(key.serialize_der().into());
            let provider = rustls::crypto::aws_lc_rs::default_provider();
            let own = CertifiedKey::from_der(vec![own.der().clone()], key, &provider);
            *self.0.write().unwrap() = Some(Arc::new(own.unwrap()));
        }
    }

    impl CertificateSource for Papers {
        fn own(&self) -> Option<Arc<CertifiedKey>> {
            self.0.read().unwrap().clone()
        }
        fn authority(&self) -> Option<CertificateDer<'static>> {
            Some(CertificateDer::from(vec![1]))
        }
        fn withdrawn(&self, _: &CertificateDer<'_>) -> bool {
            false
        }
    }

    fn program() -> (Arc<FixedClock>, Arc<Papers>, Sound) {
        let clock = Arc::new(FixedClock::new(Instant::from_unix_millis(START).unwrap()));
        let papers = Arc::new(Papers::default());
        papers.give(0, 60);
        let sound = Sound::new(clock.clone(), papers.clone(), Duration::from_secs(1));
        (clock, papers, sound)
    }

    /// Lets `real` pass while the clock of the machine moves by `shown`.
    async fn pass(clock: &FixedClock, real: i64, shown: i64) {
        tokio::time::advance(Duration::from_millis(real.unsigned_abs())).await;
        let now = kit_ids::Clock::now(clock).unix_millis();
        clock.set(Instant::from_unix_millis(now + shown).unwrap());
    }

    // Verifies: SCR-046 (F). Fault: F-34.
    #[tokio::test(start_paused = true)]
    async fn a_clock_that_jumps_is_told_once_and_the_program_is_not_ready_again() {
        for jump in [3_000, -3_600_000] {
            let (clock, _, sound) = program();
            assert_eq!(sound.look(), []);
            pass(&clock, 5_000, 5_000).await;
            assert_eq!(sound.look(), []);
            pass(&clock, 5_000, 5_000 + jump).await;
            assert_eq!(sound.look(), [Unsound::Clock], "{jump}");
            assert!(!sound.steady());
            // Set right again, it is still a machine whose clock cannot be believed.
            pass(&clock, 5_000, 5_000 - jump).await;
            assert_eq!(sound.look(), []);
            assert!(!sound.steady());
        }
    }

    // Verifies: SCR-046 (F).
    #[tokio::test(start_paused = true)]
    async fn a_slow_correction_is_no_jump() {
        let (clock, papers, sound) = program();
        papers.give(0, 600);
        for _ in 0..1_000 {
            assert_eq!(sound.look(), []);
            // The fastest correction of a kernel, half a part in a thousand, for 83 minutes.
            pass(&clock, 5_000, 5_003).await;
        }
        assert!(sound.steady());
        sound.look();
        // Exactly the tolerance still counts, one thousandth more does not.
        pass(&clock, 5_000, 6_000).await;
        sound.look();
        assert!(sound.steady());
        pass(&clock, 5_000, 6_001).await;
        sound.look();
        assert!(!sound.steady());
    }

    // Verifies: SCR-033 (F). Fault: F-47.
    #[tokio::test(start_paused = true)]
    async fn a_certificate_that_is_not_renewed_is_told_while_it_still_counts() {
        let (clock, papers, sound) = program();
        let minutes = async |n: i64| pass(&clock, n * 60_000, n * 60_000).await;
        minutes(39).await;
        assert_eq!(sound.look(), []);
        minutes(1).await;
        assert_eq!(sound.look(), [Unsound::Certificate]);
        assert!(sound.certified(), "the service goes on");
        assert_eq!(sound.look(), [], "told once");
        // The next one comes late, and is not renewed either.
        papers.give(50, 110);
        minutes(10).await;
        assert_eq!(sound.look(), []);
        assert!(sound.certified());
        minutes(60).await;
        assert_eq!(sound.look(), [Unsound::Certificate]);
        assert!(!sound.certified(), "its last moment does not count");
        *papers.0.write().unwrap() = None;
        assert!(!sound.certified());
    }
}
