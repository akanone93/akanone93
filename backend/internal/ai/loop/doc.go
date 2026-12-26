// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package loop runs one request to a model from the prompt to checked
// changes (ADR-0017): it tells the model about Plux and the project, answers
// what the model asks for, applies the operations of its answer to a copy of
// the project, has the compiler check the result, and sends errors back until
// there are none or the attempts are used up (AI-002, AI-003, AI-004).
//
// The result is a list of changes for a person to review. The package writes
// nothing and knows no database; what a run consumed is returned also when it
// fails. A run that was interrupted goes on from the answers it had.
package loop
