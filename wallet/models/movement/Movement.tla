------------------------------ MODULE Movement ------------------------------
\* SPDX-FileCopyrightText: 2026 Plux contributors
\* SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
\*
\* States of a movement (wallet/docs/modules/movement.md §3) with several
\* instances of the engine, repeats, crashes between any two steps, an unknown
\* outcome, and late and contradicting answers.
\*
\* One action is one database transaction, one message, or one step of another
\* part. Between any two actions an instance can stop or pause. Time runs for
\* each movement from its authorisation and stands still after the last
\* deadline, which stands for "however long it takes".
\*
\* A key is the idempotency key of a principal or, for money that comes in, the
\* reference of the network (MOV-011, MOV-030).

EXTENDS Naturals, FiniteSets

CONSTANTS
  Engines,        \* instances of the engine
  Keys,           \* keys that clients use, each as often as they like
  Rows,           \* largest number of stored movements
  Kinds,          \* subset of {"internal", "outbound"}
  Money,          \* number of movements that the payer can pay
  SendWindow,     \* `movement.sendWindow`: not_after = authorisation + SendWindow
  NetDelay,       \* longest time from the gate to an effect at the network
  NotFoundAfter,  \* `not_found_after` of the connector, at least NetDelay
  MaxCrashes,     \* instances that lose their memory
  MaxPauses,      \* claims taken over from an instance that still runs
  Contradictions, \* TRUE: the network may contradict itself once per movement
  None

\* Switches. The documents demand TRUE for each; FALSE is a deliberate mistake.
CONSTANTS
  UniqueKey,       \* MOV-011, MOV-030: one movement for each key
  Fenced,          \* MOV-060: a task without its claim cannot store
  OneTransaction,  \* MOV-015, MOV-021: journal, hold and state together
  SilenceIsOpen,   \* MOV-023: no clear answer is not a failure
  NeverSentAgain,  \* MOV-023: an unknown request is only enquired, and never
                   \* sent by another route
  WindowInProof,   \* "not known" is no proof before not_after has passed
  WaitFromWindow   \* the waiting time counts from not_after, not from the
                   \* stored attempt; see "Open points" in the README

ASSUME NetDelay <= NotFoundAfter /\ SendWindow >= 1

Movements == 1..Rows
MaxAge    == SendWindow + NotFoundAfter
Ages      == 0..MaxAge

States == {"none", "received", "checking", "awaiting_approval", "held",
           "authorised", "dispatched", "pending",
           "completed", "refused", "failed", "cancelled", "expired"}
Final  == {"completed", "refused", "failed", "cancelled", "expired"}
Work   == {"received", "checking", "authorised", "dispatched", "pending"}

\* The table of movement.md §3.
Table ==
  { <<"none", "received">>, <<"received", "checking">>,
    <<"checking", "awaiting_approval">>, <<"checking", "held">>,
    <<"checking", "refused">>, <<"checking", "authorised">>,
    <<"awaiting_approval", "checking">>, <<"awaiting_approval", "cancelled">>,
    <<"awaiting_approval", "expired">>, <<"held", "checking">>,
    <<"held", "refused">>, <<"authorised", "completed">>,
    <<"authorised", "dispatched">>, <<"authorised", "failed">>,
    <<"authorised", "cancelled">>, <<"authorised", "expired">>,
    <<"dispatched", "pending">>, <<"dispatched", "completed">>,
    <<"dispatched", "failed">>, <<"pending", "completed">>,
    <<"pending", "failed">> }

VARIABLES
  \* Database of the engine, for each movement
  keyOf, kind, st, passed, hold, journals, claim, lastSent, queue, exception,
  \* Guard, gate and network, for each movement
  guard, atGate, flight, net, paid, contradicted, signedNo, age,
  \* Memory of each instance, and the budget of faults
  task, crashes, pauses

row     == <<keyOf, kind, st, passed, hold, journals, claim, lastSent, queue,
             exception>>
outside == <<guard, atGate, flight, net, paid, contradicted, signedNo, age>>
budget  == <<crashes, pauses>>
vars    == <<row, outside, task, budget>>

Idle == [m |-> 0, pc |-> "idle", ans |-> "none"]

TypeOK ==
  /\ keyOf        \in [Movements -> Keys \cup {None}]
  /\ kind         \in [Movements -> Kinds \cup {None}]
  /\ st           \in [Movements -> States]
  /\ passed       \in [Movements -> SUBSET {"approval", "review"}]
  /\ hold         \in [Movements -> {"none", "active", "captured", "released"}]
  /\ journals     \in [Movements -> 0..2]
  /\ claim        \in [Movements -> Engines \cup {None}]
  /\ lastSent     \in [Movements -> Ages \cup {None}]
  /\ queue        \in [Movements -> BOOLEAN]
  /\ exception    \in [Movements -> BOOLEAN]
  /\ guard        \in [Movements -> {"none", "permit", "refusal"}]
  /\ atGate       \in [Movements -> BOOLEAN]
  /\ flight       \in [Movements -> Ages \cup {None}]
  /\ net          \in [Movements -> {"none", "accepted", "executed", "refused"}]
  /\ paid         \in [Movements -> 0..2]
  /\ contradicted \in [Movements -> BOOLEAN]
  /\ signedNo     \in [Movements -> BOOLEAN]
  /\ age          \in [Movements -> Ages]
  /\ task         \in [Engines ->
       [m : 0..Rows,
        pc : {"idle", "start", "state", "permit", "refusal", "send", "answer"},
        ans : {"none", "unknown", "accepted", "executed", "refused", "absent"}]]
  /\ crashes      \in 0..MaxCrashes
  /\ pauses       \in 0..MaxPauses

Init ==
  /\ keyOf        = [m \in Movements |-> None]
  /\ kind         = [m \in Movements |-> None]
  /\ st           = [m \in Movements |-> "none"]
  /\ passed       = [m \in Movements |-> {}]
  /\ hold         = [m \in Movements |-> "none"]
  /\ journals     = [m \in Movements |-> 0]
  /\ claim        = [m \in Movements |-> None]
  /\ lastSent     = [m \in Movements |-> None]
  /\ queue        = [m \in Movements |-> FALSE]
  /\ exception    = [m \in Movements |-> FALSE]
  /\ guard        = [m \in Movements |-> "none"]
  /\ atGate       = [m \in Movements |-> FALSE]
  /\ flight       = [m \in Movements |-> None]
  /\ net          = [m \in Movements |-> "none"]
  /\ paid         = [m \in Movements |-> 0]
  /\ contradicted = [m \in Movements |-> FALSE]
  /\ signedNo     = [m \in Movements |-> FALSE]
  /\ age          = [m \in Movements |-> 0]
  /\ task         = [e \in Engines |-> Idle]
  /\ crashes      = 0
  /\ pauses       = 0

-----------------------------------------------------------------------------
\* Helpers

Taken == Cardinality({m \in Movements : hold[m] \in {"active", "captured"}})
CanReserve(m) == hold[m] = "active" \/ (hold[m] = "none" /\ Taken < Money)
Freed(m)      == IF hold[m] = "active" THEN "released" ELSE hold[m]

\* A task may store only while its claim stands (MOV-060).
MayStore(e, m) == Fenced => claim[m] = e

\* A new state together with everything that belongs to it, in one transaction.
Store(m, state, newHold, newJournals) ==
  /\ st'       = [st       EXCEPT ![m] = state]
  /\ hold'     = [hold     EXCEPT ![m] = newHold]
  /\ journals' = [journals EXCEPT ![m] = newJournals]

Goto(e, pc) == task' = [task EXCEPT ![e].pc = pc, ![e].ans = "none"]
End(e)      == task' = [task EXCEPT ![e] = Idle]

-----------------------------------------------------------------------------
\* The people

\* Submission and its repeats. A repeat with a known key only returns the
\* stored movement and is therefore no step of the model.
Submit(k) ==
  \E m \in Movements, d \in Kinds :
    /\ st[m] = "none" /\ \A n \in 1..(m - 1) : st[n] # "none"
    /\ UniqueKey => \A n \in Movements : keyOf[n] # k
    /\ keyOf' = [keyOf EXCEPT ![m] = k]
    /\ kind'  = [kind  EXCEPT ![m] = d]
    /\ st'    = [st    EXCEPT ![m] = "received"]
    /\ UNCHANGED <<passed, hold, journals, claim, lastSent, queue, exception,
                   outside, task, budget>>

\* A decision of a person takes the claim away in the same transaction.
Person(m, from, to, newPassed) ==
  /\ st[m] = from
  /\ Store(m, to, IF to = "checking" THEN hold[m] ELSE Freed(m), journals[m])
  /\ passed' = [passed EXCEPT ![m] = newPassed]
  /\ claim'  = [claim  EXCEPT ![m] = None]
  /\ UNCHANGED <<keyOf, kind, lastSent, queue, exception, outside, task, budget>>

Approve(m) == Person(m, "awaiting_approval", "checking",
                     passed[m] \cup {"approval"})
Lapse(m)   == Person(m, "awaiting_approval", "expired", passed[m])
Release(m) == Person(m, "held", "checking", passed[m] \cup {"approval", "review"})
Reject(m)  == Person(m, "held", "refused", passed[m])
\* MOV-040: afterwards the answer is `WLT-1108`, which changes nothing.
Cancel(m)  == \/ Person(m, "awaiting_approval", "cancelled", passed[m])
              \/ Person(m, "authorised", "cancelled", passed[m])

-----------------------------------------------------------------------------
\* The engine

OwnerRuns(m) == claim[m] # None /\ task[claim[m]].m = m

\* A free claim, the claim of an instance that has stopped, or the claim of one
\* that has paused so long that the claim ran out.
Take(e, m, paused) ==
  /\ task[e] = Idle /\ st[m] \in Work
  /\ OwnerRuns(m) = paused
  /\ paused => pauses < MaxPauses
  /\ claim'  = [claim EXCEPT ![m] = e]
  /\ task'   = [task  EXCEPT ![e] = [m |-> m, pc |-> "start", ans |-> "none"]]
  /\ pauses' = IF paused THEN pauses + 1 ELSE pauses
  /\ UNCHANGED <<keyOf, kind, st, passed, hold, journals, lastSent, queue,
                 exception, outside, crashes>>

Check(e, m) ==
  /\ task[e].pc = "start" /\ st[m] = "received"
  /\ st' = [st EXCEPT ![m] = "checking"]
  /\ UNCHANGED <<keyOf, kind, passed, hold, journals, claim, lastSent, queue,
                 exception, outside, task, budget>>

\* The checks of MOV-013. The order inside them is not a subject of this model;
\* what matters is that the reservation comes with the state (MOV-020).
Decide(e, m) ==
  /\ task[e].pc = "start" /\ st[m] = "checking"
  /\ \/ Store(m, "refused", Freed(m), journals[m])
     \/ /\ passed[m] = {}
        /\ Store(m, "awaiting_approval", hold[m], journals[m])
     \/ /\ "review" \notin passed[m] /\ CanReserve(m)
        /\ Store(m, "held", "active", journals[m])
     \/ /\ CanReserve(m)
        /\ Store(m, "authorised", "active", journals[m])
  /\ UNCHANGED <<keyOf, kind, passed, claim, lastSent, queue, exception, outside,
                 task, budget>>

\* MOV-015: an internal movement.
Book(e, m) ==
  /\ task[e].pc = "start" /\ st[m] = "authorised" /\ kind[m] = "internal"
  /\ journals[m] < 2
  /\ IF OneTransaction
     THEN Store(m, "completed", "captured", journals[m] + 1) /\ task' = task
     ELSE Store(m, st[m], "captured", journals[m] + 1) /\ Goto(e, "state")
  /\ UNCHANGED <<keyOf, kind, passed, claim, lastSent, queue, exception, outside,
                 budget>>

\* Only with the mistake OneTransaction = FALSE.
BookState(e, m) ==
  /\ task[e].pc = "state"
  /\ Store(m, "completed", hold[m], journals[m])
  /\ Goto(e, "start")
  /\ UNCHANGED <<keyOf, kind, passed, claim, lastSent, queue, exception, outside,
                 budget>>

Leaves(m) == st[m] = "authorised" /\ kind[m] = "outbound"

\* MOV-111, MOV-114: one instruction, one answer of the guard, the same for ever.
AskGuard(e, m) ==
  /\ task[e].pc = "start" /\ Leaves(m) /\ age[m] < SendWindow
  /\ \E a \in {"permit", "refusal"} :
       /\ guard[m] \in {"none", a}
       /\ guard' = [guard EXCEPT ![m] = a]
       /\ Goto(e, a)
  /\ UNCHANGED <<row, atGate, flight, net, paid, contradicted, signedNo, age, budget>>

\* MOV-112, and MOV-113 when not_after passes while the exit is closed.
NotSent(e, m) ==
  /\ \/ task[e].pc = "refusal"
     \/ task[e].pc = "start" /\ Leaves(m) /\ age[m] >= SendWindow
  /\ Store(m, "failed", Freed(m), journals[m])
  /\ Goto(e, "start")
  /\ UNCHANGED <<keyOf, kind, passed, claim, lastSent, queue, exception, outside,
                 budget>>

\* MOV-020: request, instruction and permit are stored before the sending.
StoreRequest(e, m) ==
  /\ task[e].pc = "permit"
  /\ st'       = [st EXCEPT ![m] = "dispatched"]
  /\ lastSent' = [lastSent EXCEPT ![m] = age[m]]
  /\ Goto(e, "send")
  /\ UNCHANGED <<keyOf, kind, passed, hold, journals, claim, queue, exception,
                 outside, budget>>

\* A message is no store: the claim does not stop it.
Send(e, m) ==
  /\ task[e].pc = "send"
  /\ atGate' = [atGate EXCEPT ![m] = TRUE]
  /\ Goto(e, "start")
  /\ UNCHANGED <<row, guard, flight, net, paid, contradicted, signedNo, age, budget>>

\* Only with the mistake NeverSentAgain = FALSE.
SendAgain(e, m) ==
  /\ ~NeverSentAgain
  /\ task[e].pc = "start" /\ st[m] \in {"dispatched", "pending"}
  /\ atGate' = [atGate EXCEPT ![m] = TRUE]
  /\ UNCHANGED <<row, guard, flight, net, paid, contradicted, signedNo, age, task,
                 budget>>

\* When "not known" is proof (contracts/connectors.md §6 rule 5). The time after
\* ELSE is counted generously, so that no refusal comes from its rounding.
WaitOver(m) ==
  IF WaitFromWindow
  THEN age[m] >= SendWindow + NotFoundAfter
  ELSE /\ age[m] > lastSent[m] + NotFoundAfter
       /\ WindowInProof => age[m] >= SendWindow

Answer(m) == CASE net[m] = "none" -> IF WaitOver(m) THEN "absent" ELSE "unknown"
               [] OTHER -> net[m]

\* MOV-024. The answer is as old as the pause before it is stored. An answer
\* that is lost has the same effect as "unknown".
Enquire(e, m, answers) ==
  /\ task[e].pc = "start" /\ st[m] \in {"dispatched", "pending"}
  /\ \E a \in answers :
       /\ task' = [task EXCEPT ![e].pc = "answer", ![e].ans = a]
       /\ signedNo' = [signedNo EXCEPT ![m] = @ \/ a \in {"refused", "absent"}]
  /\ UNCHANGED <<row, guard, atGate, flight, net, paid, contradicted, age, budget>>

\* MOV-021 and MOV-022: what a clear answer does to an open movement.
Settle(m, answer) ==
  IF answer = "executed"
  THEN Store(m, "completed", "captured", IF journals[m] < 2 THEN journals[m] + 1 ELSE 2)
  ELSE Store(m, "failed", Freed(m), journals[m])

StoreAnswer(e, m) ==
  /\ task[e].pc = "answer"
  /\ LET a    == task[e].ans
         open == a \in {"accepted", "unknown"}
     IN IF open /\ (SilenceIsOpen \/ a = "accepted")
        THEN /\ Store(m, "pending", hold[m], journals[m])
             /\ queue' = [queue EXCEPT ![m] = age[m] = MaxAge]   \* MOV-025
        ELSE /\ Settle(m, a)
             /\ queue' = [queue EXCEPT ![m] = FALSE]
  /\ End(e)
  /\ claim' = [claim EXCEPT ![m] = None]
  /\ UNCHANGED <<keyOf, kind, passed, lastSent, exception, outside, budget>>

Finish(e, m) ==
  /\ task[e].pc = "start" /\ st[m] \notin Work
  /\ End(e)
  /\ claim' = [claim EXCEPT ![m] = IF @ = e THEN None ELSE @]
  /\ UNCHANGED <<keyOf, kind, st, passed, hold, journals, lastSent, queue,
                 exception, outside, budget>>

\* A task that finds its claim gone stops.
Lost(e, m) ==
  /\ ~MayStore(e, m) /\ task[e].pc # "send"
  /\ End(e)
  /\ UNCHANGED <<row, outside, budget>>

Step(e) ==
  \E m \in Movements :
    /\ task[e].m = m
    /\ \/ /\ MayStore(e, m)
          /\ \/ Check(e, m) \/ Decide(e, m) \/ Book(e, m) \/ BookState(e, m)
             \/ Enquire(e, m, {Answer(m), "unknown"})
             \/ NotSent(e, m) \/ StoreRequest(e, m) \/ StoreAnswer(e, m)
             \/ AskGuard(e, m) \/ Finish(e, m)
       \/ Send(e, m)
       \/ Lost(e, m)

\* An enquiry whose answer is not lost.
Heard(m) ==
  \E e \in Engines :
    task[e].m = m /\ MayStore(e, m) /\ Enquire(e, m, {Answer(m)})

\* A callback or a line of a statement, any number of times and at any time.
Callback(m) ==
  /\ net[m] \in {"executed", "refused"} /\ st[m] \in {"dispatched", "pending"}
  /\ Settle(m, net[m])
  /\ signedNo' = [signedNo EXCEPT ![m] = @ \/ net[m] = "refused"]
  /\ claim' = [claim EXCEPT ![m] = None]
  /\ queue' = [queue EXCEPT ![m] = FALSE]
  /\ UNCHANGED <<keyOf, kind, passed, lastSent, exception, guard, atGate, flight,
                 net, paid, contradicted, age, task, budget>>

Conflict(m) == \/ st[m] = "failed" /\ net[m] = "executed"
               \/ st[m] = "completed" /\ net[m] = "refused"

\* MOV-026: the movement stays as it is, and staff see the difference.
ReportConflict(m) ==
  /\ Conflict(m) /\ ~exception[m]
  /\ exception' = [exception EXCEPT ![m] = TRUE]
  /\ UNCHANGED <<keyOf, kind, st, passed, hold, journals, claim, lastSent, queue,
                 outside, task, budget>>

Crash(e) ==
  /\ task[e] # Idle /\ crashes < MaxCrashes
  /\ End(e)
  /\ crashes' = crashes + 1
  /\ UNCHANGED <<row, outside, pauses>>

-----------------------------------------------------------------------------
\* Gate, network and time

\* The gate lets a request out only before not_after.
Gate(m) ==
  /\ atGate[m]
  /\ atGate' = [atGate EXCEPT ![m] = FALSE]
  /\ flight' = IF age[m] < SendWindow /\ flight[m] = None
               THEN [flight EXCEPT ![m] = age[m] + NetDelay] ELSE flight
  /\ UNCHANGED <<row, guard, net, paid, contradicted, signedNo, age, task,
                 budget>>

\* How often the money has moved outside.
Pay(m, n) == paid' = [paid EXCEPT ![m] = IF n = "executed" /\ @ < 2 THEN @ + 1 ELSE @]

\* The request is lost, or acts once for its key. Another route does not know
\* what the first one has done.
Arrive(m) ==
  /\ flight[m] # None
  /\ flight' = [flight EXCEPT ![m] = None]
  /\ \/ UNCHANGED <<net, paid>>
     \/ /\ net[m] = "none" \/ ~NeverSentAgain
        /\ \E n \in {"accepted", "executed", "refused"} :
             net' = [net EXCEPT ![m] = n] /\ Pay(m, n)
  /\ UNCHANGED <<row, guard, atGate, contradicted, signedNo, age, task, budget>>

Conclude(m) ==
  /\ net[m] = "accepted"
  /\ \E n \in {"executed", "refused"} :
       net' = [net EXCEPT ![m] = n] /\ Pay(m, n)
  /\ UNCHANGED <<row, guard, atGate, flight, contradicted, signedNo, age, task,
                 budget>>

\* A network that says the opposite of what it has signed before.
Contradict(m) ==
  /\ Contradictions /\ ~contradicted[m]
  /\ \/ net[m] = "refused"  /\ net' = [net EXCEPT ![m] = "executed"]
     \/ net[m] = "executed" /\ net' = [net EXCEPT ![m] = "refused"]
     \/ net[m] = "none" /\ signedNo[m] /\ net' = [net EXCEPT ![m] = "executed"]
  /\ contradicted' = [contradicted EXCEPT ![m] = TRUE]
  /\ UNCHANGED <<row, guard, atGate, flight, paid, signedNo, age, task, budget>>

\* Time cannot pass the moment at which a request must have had its effect.
Tick(m) ==
  /\ st[m] \in {"authorised", "dispatched", "pending"} \/ atGate[m] \/ flight[m] # None
  /\ age[m] < MaxAge
  /\ flight[m] # None => age[m] < flight[m]
  /\ age' = [age EXCEPT ![m] = @ + 1]
  /\ UNCHANGED <<row, guard, atGate, flight, net, paid, contradicted, signedNo, task,
                 budget>>

-----------------------------------------------------------------------------
Next ==
  \/ \E k \in Keys : Submit(k)
  \/ \E m \in Movements :
       \/ Approve(m) \/ Lapse(m) \/ Release(m) \/ Reject(m) \/ Cancel(m)
       \/ Callback(m) \/ ReportConflict(m)
       \/ Gate(m) \/ Arrive(m) \/ Conclude(m) \/ Contradict(m) \/ Tick(m)
       \/ \E e \in Engines, p \in BOOLEAN : Take(e, m, p)
       \/ \E e \in Engines : task[e].m = m /\ SendAgain(e, m)
  \/ \E e \in Engines : Step(e) \/ Crash(e)

\* Assumed: an instance that runs goes on, time passes, limits of time act, a
\* request arrives or is lost, not every enquiry for ever loses its answer, and a
\* statement about a contradiction comes at last. Not assumed: that the network
\* decides, that a callback comes, or that a person does anything.
Fairness ==
  /\ \A e \in Engines : WF_vars(Step(e))
  /\ \A m \in Movements :
       /\ SF_vars(\E e \in Engines : Take(e, m, FALSE))
       /\ SF_vars(Heard(m)) /\ WF_vars(Lapse(m)) /\ WF_vars(Reject(m)) /\ WF_vars(Tick(m))
       /\ WF_vars(Gate(m)) /\ WF_vars(Arrive(m)) /\ WF_vars(ReportConflict(m))

Spec == Init /\ [][Next]_vars /\ Fairness

-----------------------------------------------------------------------------
\* What must hold in every state

\* MOV-011, MOV-030: however often a key comes, there is one movement.
OneMovementPerKey ==
  \A m, n \in Movements : (keyOf[m] # None /\ keyOf[m] = keyOf[n]) => m = n

\* MOV-015, MOV-021, MOV-027: one journal, one capture, together with the state.
OneEffect ==
  \A m \in Movements :
    /\ journals[m] = (IF st[m] = "completed" THEN 1 ELSE 0)
    /\ (hold[m] = "captured") <=> (st[m] = "completed")

\* MOV-020, MOV-023, MOV-029, MOV-113: the money stays reserved while it could
\* still leave or has left without a clear answer.
Reserved ==
  \A m \in Movements :
    st[m] \in {"held", "authorised", "dispatched", "pending"} => hold[m] = "active"

\* movement.md §3: after another end than `completed` nothing stays reserved.
FreeAgain ==
  \A m \in Movements : st[m] \in Final \ {"completed"} => hold[m] # "active"

\* MOV-022, MOV-023: after the sending, money is freed only with a signed "no".
ProofBeforeRelease ==
  \A m \in Movements :
    (lastSent[m] # None /\ hold[m] = "released") => signedNo[m]

\* MOV-020 to MOV-024: whatever the network has executed is reserved or booked,
\* unless the network has contradicted its own signed word.
Covered ==
  \A m \in Movements :
    (net[m] = "executed" /\ ~contradicted[m]) => hold[m] \in {"active", "captured"}

\* MOV-023: the money moves outside once at most.
PaidOnce == \A m \in Movements : paid[m] <= 1

\* MOV-020, MOV-111: nothing goes out that is not stored and permitted.
StoredBeforeSent ==
  \A m \in Movements :
    (atGate[m] \/ flight[m] # None \/ net[m] # "none")
      => (lastSent[m] # None /\ guard[m] = "permit")

\* Never more reserved and booked than the payer has.
WithinFunds == Taken <= Money

\* MOV-016: every change of state is one of the table.
StepsOfTheTable ==
  [][\A m \in Movements : st'[m] # st[m] => <<st[m], st'[m]>> \in Table]_vars

\* MOV-017: a final movement changes neither state nor money.
FinalStays ==
  [][\A m \in Movements : st[m] \in Final =>
       /\ st'[m] = st[m] /\ hold'[m] = hold[m] /\ journals'[m] = journals[m]
       /\ keyOf'[m] = keyOf[m] /\ kind'[m] = kind[m]]_vars

-----------------------------------------------------------------------------
\* What must happen at last

\* MOV-061, MOV-063: every movement ends or is visible to staff.
EndsOrIsSeen ==
  \A m \in Movements : (st[m] # "none") ~> (st[m] \in Final \/ queue[m])

\* MOV-024: a payment that was executed is booked, also without any callback.
ExecutedIsBooked ==
  \A m \in Movements :
    (net[m] = "executed") ~> (st[m] = "completed" \/ contradicted[m])

\* MOV-026: a contradiction to a final state is reported.
ConflictIsReported == \A m \in Movements : Conflict(m) ~> exception[m]
=============================================================================
