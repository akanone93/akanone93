// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package ops turns what a model answers into documents, and documents into
// changes a person can review (AI-005, ADR-0017, ADR-0135).
//
// A model writes Operations on entities it knows by short aliases. Apply
// translates the aliases, mints the identifiers of new entities and edits a
// copy of the project. Diff then compares the project before and after: the
// changes a person sees come from the result, not from the operations, so a
// repair leaves no trace in them and no operation can slip past the rules
// for security-relevant changes (AI-042).
//
// The package is pure: it reads no clock, no network and no database. Where
// identifiers stand in a document is read from the JSON Schemas, so a new
// field is handled as soon as the schema has it.
package ops
