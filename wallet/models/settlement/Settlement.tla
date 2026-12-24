---- MODULE Settlement ----
\* SPDX-FileCopyrightText: 2026 Plux contributors
\* SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
\* Cut-off, payout, stop, repeat and unknown outcome (settlement.md 4.1, STL-017).
\* Every action is one transaction of the module or one step of `movement`. A stop of the
\* program falls between any two of them; nothing is kept in memory. An answer that is lost
\* is a Learn that does not happen, or happens later.
EXTENDS Naturals, FiniteSets

CONSTANTS Lines, MaxAttempts, Mistake

Batches == 1..Cardinality(Lines)
Attempts == 1..MaxAttempts

VARIABLES posted, batchOf, count, state, attempt, movement
vars == <<posted, batchOf, count, state, attempt, movement>>

Init ==
    /\ posted = {}
    /\ batchOf = [l \in Lines |-> 0]
    /\ count = 0
    /\ state = [b \in Batches |-> "none"]
    /\ attempt = [b \in Batches |-> 0]
    /\ movement = [b \in Batches, a \in Attempts |-> "none"]

Post(l) ==
    /\ l \notin posted
    /\ posted' = posted \cup {l}
    /\ UNCHANGED <<batchOf, count, state, attempt, movement>>

\* The cut-off takes every posted line that no batch has. Two jobs are one after the other
\* under the lock of the counterparty.
CutOff ==
    LET free == {l \in posted : batchOf[l] = 0} IN
    /\ free # {}
    /\ count' = count + 1
    /\ batchOf' = [l \in Lines |-> IF l \in free THEN count + 1 ELSE batchOf[l]]
    /\ state' = [state EXCEPT ![count + 1] = "approved"]
    /\ UNCHANGED <<posted, attempt, movement>>

\* The order is stored before it is submitted.
Start(b) ==
    /\ state[b] = "approved"
    /\ attempt[b] < MaxAttempts
    /\ attempt' = [attempt EXCEPT ![b] = @ + 1]
    /\ state' = [state EXCEPT ![b] = "paying"]
    /\ UNCHANGED <<posted, batchOf, count, movement>>

\* The key is batch and attempt: a repeat of it changes nothing in `movement`.
Submit(b) ==
    /\ state[b] = "paying"
    /\ movement[b, attempt[b]] = "none"
    /\ movement' = [movement EXCEPT ![b, attempt[b]] = "pending"]
    /\ UNCHANGED <<posted, batchOf, count, state, attempt>>

Finish(b, a, end) ==
    /\ movement[b, a] = "pending"
    /\ movement' = [movement EXCEPT ![b, a] = end]
    /\ UNCHANGED <<posted, batchOf, count, state, attempt>>

Learn(b) ==
    /\ state[b] = "paying"
    /\ movement[b, attempt[b]] \in {"completed", "failed"}
    /\ state' = [state EXCEPT ![b] =
            IF movement[b, attempt[b]] = "completed" THEN "paid" ELSE "failed"]
    /\ UNCHANGED <<posted, batchOf, count, attempt, movement>>

Retry(b) ==
    /\ state[b] = "failed"
    /\ state' = [state EXCEPT ![b] = "approved"]
    /\ UNCHANGED <<posted, batchOf, count, attempt, movement>>

\* The deliberate mistake: an unknown outcome is taken for a failure.
UnknownIsFailed(b) ==
    /\ Mistake = "unknown_is_failed"
    /\ state[b] = "paying"
    /\ movement[b, attempt[b]] = "pending"
    /\ state' = [state EXCEPT ![b] = "failed"]
    /\ UNCHANGED <<posted, batchOf, count, attempt, movement>>

Done == UNCHANGED vars

Next ==
    \/ \E l \in Lines : Post(l)
    \/ CutOff
    \/ \E b \in Batches : Start(b) \/ Submit(b) \/ Learn(b) \/ Retry(b) \/ UnknownIsFailed(b)
    \/ \E b \in Batches, a \in Attempts, end \in {"completed", "failed"} : Finish(b, a, end)
    \/ Done

Spec == Init /\ [][Next]_vars

\* No line is paid twice.
NoLinePaidTwice ==
    \A l \in Lines :
        Cardinality({a \in Attempts :
            batchOf[l] # 0 /\ movement[batchOf[l], a] = "completed"}) <= 1

\* No line is lost: it waits for a cut-off or stands in a batch that exists; a batch counts
\* as paid only with a completed movement, and a completed one is never paid again.
NoLineLost ==
    /\ \A l \in posted : batchOf[l] = 0 \/ state[batchOf[l]] # "none"
    /\ \A b \in Batches :
        state[b] = "paid" => movement[b, attempt[b]] = "completed"
    /\ \A b \in Batches, a \in Attempts :
        movement[b, a] = "completed" => state[b] \in {"paying", "paid"} /\ attempt[b] = a
====
