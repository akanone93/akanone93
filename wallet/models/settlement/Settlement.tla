---- MODULE Settlement ----
\* SPDX-FileCopyrightText: 2026 Plux contributors
\* SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
\* Cut-off, payout, stop, repeat, unknown outcome and carry (settlement.md 3.1, 4.1, STL-017).
\* Every action is one transaction of the module or one step of `movement`. A stop of the
\* program falls between any two of them; nothing is kept in memory. An answer that is lost
\* is a Learn that does not happen, or happens later.
EXTENDS Naturals, FiniteSets

CONSTANTS Lines, MaxBatches, MaxAttempts, Mistake

Batches == 1..MaxBatches
Attempts == 1..MaxAttempts

\* into[b] is the later batch that has taken the amount of the carried batch b, or 0.
VARIABLES posted, batchOf, count, state, attempt, movement, into
vars == <<posted, batchOf, count, state, attempt, movement, into>>

Init ==
    /\ posted = {}
    /\ batchOf = [l \in Lines |-> 0]
    /\ count = 0
    /\ state = [b \in Batches |-> "none"]
    /\ attempt = [b \in Batches |-> 0]
    /\ movement = [b \in Batches, a \in Attempts |-> "none"]
    /\ into = [b \in Batches |-> 0]

Post(l) ==
    /\ l \notin posted
    /\ posted' = posted \cup {l}
    /\ UNCHANGED <<batchOf, count, state, attempt, movement, into>>

Waiting == {b \in Batches : state[b] = "carried" /\ into[b] = 0}

\* The cut-off takes every posted line that no batch has, and every carried amount that no
\* batch has taken. Two jobs are one after the other under the lock of the counterparty.
CutOff ==
    LET free == {l \in posted : batchOf[l] = 0} IN
    /\ free # {} \/ Waiting # {}
    /\ count < MaxBatches
    /\ count' = count + 1
    /\ batchOf' = [l \in Lines |-> IF l \in free THEN count + 1 ELSE batchOf[l]]
    /\ into' = [b \in Batches |-> IF b \in Waiting THEN count + 1 ELSE into[b]]
    /\ state' = [state EXCEPT ![count + 1] = "approved"]
    /\ UNCHANGED <<posted, attempt, movement>>

\* The order is stored before it is submitted.
Start(b) ==
    /\ state[b] = "approved"
    /\ attempt[b] < MaxAttempts
    /\ attempt' = [attempt EXCEPT ![b] = @ + 1]
    /\ state' = [state EXCEPT ![b] = "paying"]
    /\ UNCHANGED <<posted, batchOf, count, movement, into>>

\* The key is batch and attempt: a repeat of it changes nothing in `movement`.
Submit(b) ==
    /\ state[b] = "paying"
    /\ movement[b, attempt[b]] = "none"
    /\ movement' = [movement EXCEPT ![b, attempt[b]] = "pending"]
    /\ UNCHANGED <<posted, batchOf, count, state, attempt, into>>

Finish(b, a, end) ==
    /\ movement[b, a] = "pending"
    /\ movement' = [movement EXCEPT ![b, a] = end]
    /\ UNCHANGED <<posted, batchOf, count, state, attempt, into>>

Learn(b) ==
    /\ state[b] = "paying"
    /\ movement[b, attempt[b]] \in {"completed", "failed"}
    /\ state' = [state EXCEPT ![b] =
            IF movement[b, attempt[b]] = "completed" THEN "paid" ELSE "failed"]
    /\ UNCHANGED <<posted, batchOf, count, attempt, movement, into>>

Retry(b) ==
    /\ state[b] = "failed"
    /\ state' = [state EXCEPT ![b] = "approved"]
    /\ UNCHANGED <<posted, batchOf, count, attempt, movement, into>>

\* The account cannot be used: only from `failed`, never from `paying`.
Carry(b) ==
    /\ state[b] = "failed"
    /\ state' = [state EXCEPT ![b] = "carried"]
    /\ UNCHANGED <<posted, batchOf, count, attempt, movement, into>>

\* The first deliberate mistake: an unknown outcome is taken for a failure.
UnknownIsFailed(b) ==
    /\ Mistake = "unknown_is_failed"
    /\ state[b] = "paying"
    /\ movement[b, attempt[b]] = "pending"
    /\ state' = [state EXCEPT ![b] = "failed"]
    /\ UNCHANGED <<posted, batchOf, count, attempt, movement, into>>

\* The second: the amount of a payout under way goes into the next batch.
CarryWhilePaying(b) ==
    /\ Mistake = "carry_while_paying"
    /\ state[b] = "paying"
    /\ state' = [state EXCEPT ![b] = "carried"]
    /\ UNCHANGED <<posted, batchOf, count, attempt, movement, into>>

Done == UNCHANGED vars

Next ==
    \/ \E l \in Lines : Post(l)
    \/ CutOff
    \/ \E b \in Batches : Start(b) \/ Submit(b) \/ Learn(b) \/ Retry(b) \/ Carry(b)
    \/ \E b \in Batches : UnknownIsFailed(b) \/ CarryWhilePaying(b)
    \/ \E b \in Batches, a \in Attempts, end \in {"completed", "failed"} : Finish(b, a, end)
    \/ Done

Spec == Init /\ [][Next]_vars

\* The batches through which the money of a batch has gone.
RECURSIVE Chain(_)
Chain(b) == IF b = 0 THEN {} ELSE {b} \cup Chain(into[b])

\* No line is paid twice.
NoLinePaidTwice ==
    \A l \in Lines :
        Cardinality({x \in Chain(batchOf[l]) \X Attempts : movement[x[1], x[2]] = "completed"})
            <= 1

\* No line is lost: it waits for a cut-off or its money is in a batch that exists; a batch
\* counts as paid only with a completed movement, and a completed one is never paid again.
NoLineLost ==
    /\ \A l \in posted : batchOf[l] = 0 \/ state[batchOf[l]] # "none"
    /\ \A b \in Batches : into[b] # 0 => state[b] = "carried" /\ state[into[b]] # "none"
    /\ \A b \in Batches :
        state[b] = "paid" => movement[b, attempt[b]] = "completed"
    /\ \A b \in Batches, a \in Attempts :
        movement[b, a] = "completed" => state[b] \in {"paying", "paid"} /\ attempt[b] = a
====
