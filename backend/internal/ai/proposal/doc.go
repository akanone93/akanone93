// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package proposal carries a person's request to a model through its life
// (AI-005, ADR-0135): it is admitted under the organisation's policy and the
// quotas, waits in a queue, runs in the ai role, and becomes a proposal the
// person accepts, change by change, or rejects.
//
// A request belongs to one process at a time. The process holds a lease it
// renews while it works; when it dies, the lease runs out and another
// process goes on from the answers the first one stored. A person's
// connection matters to none of this: the state is in the database, and the
// progress in a log every replica can read.
//
// The model gets the rights of nobody. A request runs only for a person who
// may make the edit, what it proposes is written only when that person
// accepts it, and the write takes the path of every other edit, with its
// permission, locks, validation and undo.
package proposal
