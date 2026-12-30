// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

// Package readiness checks the plan for pre-production in
// docs/plans/readiness: every open requirement of both specifications belongs
// to exactly one task, every section of the wallet's open findings to at least
// one, the order of the gates holds, no task waits for itself, and every
// session finds exactly its own tasks.
package readiness
