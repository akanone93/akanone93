// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The real module under the checks of its interface. The bench prepares a situation on its
//! own database, puts the caller of the suite in the place of the person of the samples and
//! signs with test keys. What does not pass stands by name in `suite.txt`; a new or a gone
//! finding fails the test.

use core::future::{Future, ready};
use core::pin::Pin;
use core::time::Duration;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock};

use identity::{IdentityApi, OPERATIONS, op};
use kit_contract::suite::Bench;
use kit_contract::{Body, Call, DbStore, Declared, Door, Halted, Operation, Value, enter, leave};
use kit_db::Cause;
use kit_jobs::Tasks;
use tokio::sync::mpsc;

use crate::stage::{self, Staged};

/// Situations in which nothing has been changed, by their name, and the names that somebody has
/// begun to prepare.
#[derive(Default)]
struct Situations {
    ready: Mutex<BTreeMap<String, Vec<Arc<Staged>>>>,
    claimed: Mutex<BTreeSet<String>>,
}

type Kept = Arc<Situations>;

pub(crate) struct Real {
    given: String,
    staged: OnceLock<(String, Arc<Staged>)>,
    kept: Kept,
}

/// A situation is used again only if no row was changed.
impl Drop for Real {
    fn drop(&mut self) {
        if let Some((name, staged)) = self.staged.take()
            && stage::changes(&staged.world) == staged.changes
        {
            // The next check asks with the same key.
            if stage::has_keys(&staged.world) {
                stage::behind(&staged.world, "request", "DELETE FROM identity.request");
            }
            let mut kept = self.kept.ready.lock().unwrap();
            kept.entry(name).or_default().push(staged);
        }
    }
}

impl Real {
    /// A door to a situation that is ready.
    pub(crate) fn prepared(given: &str, operation: &str, staged: Arc<Staged>) -> Self {
        let name = format!("{given}/{operation}");
        Self {
            given: given.to_owned(),
            staged: OnceLock::from((name, staged)),
            kept: Kept::default(),
        }
    }

    /// The situation is prepared at the first call, because the operation shapes it.
    fn staged(&self, operation: &str) -> &Arc<Staged> {
        let (_, staged) = self.staged.get_or_init(|| {
            let name = format!("{}/{operation}", self.given);
            self.kept.claimed.lock().unwrap().insert(name.clone());
            let ready = self
                .kept
                .ready
                .lock()
                .unwrap()
                .get_mut(&name)
                .and_then(Vec::pop);
            let staged = ready.unwrap_or_else(|| {
                // The changes of a situation cannot move between threads: made here.
                tokio::task::block_in_place(|| {
                    let made = stage::situation(&self.given, operation);
                    Arc::new(tokio::runtime::Handle::current().block_on(made))
                })
            });
            (name, staged)
        });
        staged
    }
}

/// Writes each value that is one of the left side as the right one.
fn swap(value: &mut Value, pairs: &[(Value, Value)]) {
    if let Some((_, to)) = pairs.iter().find(|(from, _)| from == value) {
        value.clone_from(to);
        return;
    }
    match value {
        Value::Array(items) => items.iter_mut().for_each(|item| swap(item, pairs)),
        Value::Object(fields) => fields.values_mut().for_each(|item| swap(item, pairs)),
        _ => {}
    }
}

/// Forgets the type of a future where the trait still says that it can move between threads.
/// Without this the compiler cannot show it for the module itself.
fn sendable<'a, T>(
    future: impl Future<Output = T> + Send + 'a,
) -> Pin<Box<dyn Future<Output = T> + Send + 'a>> {
    Box::pin(future)
}

macro_rules! dispatch {
    (
        acts { $($act:ident $act_fn:ident,)+ }
        reads { $($read:ident $read_fn:ident,)+ }
    ) => {
        /// Calls the interface by the name of an operation. It is generic, so that only
        /// what the trait promises is used.
        async fn carry_out<A: IdentityApi<Store = DbStore>>(
            module: &A,
            staged: &Staged,
            call: &Call,
            operation: &str,
            request: Body,
        ) -> Result<Body, Halted> {
            match operation {
                $(stringify!($act) => {
                    let (admitted, request) = enter::<op::$act>(call, request)?;
                    let mut context = staged.world.context();
                    let done = sendable(module.$act_fn(&mut context, &admitted, request)).await;
                    Ok(leave(&done.map_err(Halted::from)?))
                })+
                $(stringify!($read) => {
                    let (admitted, request) = enter::<op::$read>(call, request)?;
                    let mut context = staged.world.context();
                    let done = sendable(module.$read_fn(&mut context, &admitted, request)).await;
                    Ok(leave(&done.map_err(Halted::from)?))
                })+
                "StartSignIn" => sign_in(module, staged, call, request).await,
                other => panic!("no operation {other}"),
            }
        }
    };
}

dispatch! {
    acts {
        AddProof add_proof, CompleteSignIn complete_sign_in, SendCode send_code,
        GetChallenge get_challenge, RenewToken renew_token, UnlockSession unlock_session,
        SignOut sign_out, SwitchRole switch_role, RegisterDevice register_device,
        ReplaceKey replace_key, RemoveDevice remove_device, EndSession end_session,
        SetPin set_pin, ChangePin change_pin, AddPasskey add_passkey,
        RemovePasskey remove_passkey, PrepareApproval prepare_approval,
        RequestSecondProof request_second_proof, AnswerApproval answer_approval,
        VerifyApproval verify_approval, GetEvidence get_evidence,
        CreatePayerCode create_payer_code, CancelPayerCode cancel_payer_code,
        RedeemPayerCode redeem_payer_code, ScanWebCode scan_web_code,
        StartUssdSession start_ussd_session, VerifyUssdPin verify_ussd_pin,
        ChangePhone change_phone, StartRecovery start_recovery, StopRecovery stop_recovery,
        ConfirmPerson confirm_person, DecideRecovery decide_recovery,
        CompleteRecovery complete_recovery, BlockAccess block_access,
        UnblockAccess unblock_access, ExpectPerson expect_person, SetConfirmer set_confirmer,
    }
    reads {
        WatchEnded watch_ended, ListDevices list_devices, ListSessions list_sessions,
        ListSecurityEvents list_security_events, ListOpenApprovals list_open_approvals,
        GetApproval get_approval, GetRecovery get_recovery, ListConfirmers list_confirmers,
        GetCodeOwner get_code_owner, GetMonitor get_monitor, GetSecurityState get_security_state,
    }
}

/// Why a transaction of a call was not completed.
struct Stop(Option<Halted>);

impl From<kit_db::DbError> for Stop {
    fn from(_: kit_db::DbError) -> Self {
        Self(None)
    }
}

/// The one operation that writes inside the transaction of its caller.
async fn sign_in<A: IdentityApi<Store = DbStore>>(
    module: &A,
    staged: &Staged,
    call: &Call,
    request: Body,
) -> Result<Body, Halted> {
    let (admitted, request) = enter::<op::StartSignIn>(call, request)?;
    let name = <op::StartSignIn as Declared>::OPERATION.full_name;
    let mut context = staged.world.context();
    let answer = context
        .transaction_boxed(Cause::operation(name), |tx| {
            let (admitted, request) = (&admitted, request.clone());
            Box::pin(async move {
                let answer = IdentityApi::start_sign_in(module, tx, admitted, request).await;
                answer.map_err(|refusal| Stop(Some(refusal.pass().into())))
            })
        })
        .await
        .map_err(|stop| stop.0.unwrap())?;
    Ok(leave(&answer))
}

impl Door for Real {
    fn operations(&self) -> &'static [Operation] {
        OPERATIONS
    }

    async fn call(&self, call: &Call, operation: &str, request: Body) -> Result<Body, Halted> {
        let mut request = request.into_value();
        let staged = self.staged(&stage::shape(operation, &request));
        stage::before(staged, operation, &request);
        swap(&mut request, &staged.swaps);
        let asked = request.get("after").cloned();
        let signed_in = stage::as_called(staged, operation, call);
        let call = signed_in.as_ref().unwrap_or(call);
        let answer = carry_out(
            &staged.world.sign_in,
            staged,
            call,
            operation,
            Body::new(request),
        )
        .await?;
        let back = staged.swaps.iter().map(|(a, b)| (b.clone(), a.clone()));
        let mut answer = answer.into_value();
        stage::settled(asked.as_ref(), &mut answer);
        swap(&mut answer, &back.collect::<Vec<_>>());
        stage::normalise(operation, &mut answer);
        Ok(Body::new(answer))
    }
}

#[derive(Default)]
struct Database(Kept);

impl Bench for Database {
    type Door = Real;

    fn stage(&self, given: &str) -> impl Future<Output = Real> + Send {
        ready(Real {
            given: given.to_owned(),
            staged: OnceLock::new(),
            kept: self.0.clone(),
        })
    }

    fn effects(&self, door: &Real) -> impl Future<Output = usize> + Send {
        let effects = door.staged.get().map_or(0, |(_, staged)| {
            stage::changes(&staged.world) - staged.changes
        });
        ready(usize::try_from(effects).unwrap())
    }
}

/// Makes the situations of the samples beside the test, in the order in which the checks ask
/// for them, so that a run stays within its minute and a half.
fn ahead(kept: &Kept) -> Tasks {
    let cases: Value = serde_json::from_str(include_str!("../../cases.json")).unwrap();
    let wanted: Vec<_> = cases.as_array().unwrap().iter().map(wanted).collect();
    let (give, take) = mpsc::channel::<(String, String)>(3);
    let mut tasks = Tasks::new();
    tasks.start(async move {
        for next in wanted {
            if give.send(next).await.is_err() {
                break;
            }
        }
    });
    let take = Arc::new(tokio::sync::Mutex::new(take));
    for _ in 0..3 {
        let (kept, take) = (kept.clone(), take.clone());
        tasks.start(async move {
            loop {
                let next = take.lock().await.recv().await;
                let Some((given, operation)) = next else {
                    break;
                };
                let name = format!("{given}/{operation}");
                if kept.claimed.lock().unwrap().insert(name.clone()) {
                    // A situation cannot move between threads while it is made.
                    let runtime = tokio::runtime::Handle::current();
                    let made = tokio::task::spawn_blocking(move || {
                        runtime.block_on(stage::situation(&given, &operation))
                    });
                    let made = Arc::new(made.await.unwrap());
                    kept.ready
                        .lock()
                        .unwrap()
                        .entry(name)
                        .or_default()
                        .push(made);
                }
            }
        });
    }
    tasks
}

/// The situation and the operation of one sample.
fn wanted(case: &Value) -> (String, String) {
    let text = |name: &str| case.get(name).and_then(Value::as_str).unwrap_or_default();
    let none = Value::Null;
    let request = case.get("request").unwrap_or(&none);
    let shape = stage::shape(text("operation"), request);
    (text("given").to_owned(), shape)
}

// Verifies: DLV-006, IDN-073.
#[tokio::test(flavor = "multi_thread")]
async fn the_module_passes_the_checks_of_its_interface() {
    let bench = Database::default();
    let made_ahead = ahead(&bench.0);
    let found = Box::pin(identity::suite::run(&bench)).await;
    made_ahead.end(Duration::from_secs(30)).await;
    let found: BTreeSet<String> = found.into_iter().collect();
    // A line that begins with `~` holds only sometimes: which of two requests at one time is
    // faster decides it.
    let listed = include_str!("suite.txt")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty());
    let (may, must): (Vec<&str>, Vec<&str>) = listed.partition(|line| line.starts_with("~ "));
    let may: BTreeSet<String> = may.iter().map(|line| line.replacen("~ ", "", 1)).collect();
    let must: BTreeSet<String> = must.iter().map(|&line| line.to_owned()).collect();
    let new: Vec<_> = found
        .difference(&must)
        .filter(|f| !may.contains(*f))
        .collect();
    let gone: Vec<_> = must.difference(&found).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "new: {new:#?}\ngone: {gone:#?}"
    );
}
