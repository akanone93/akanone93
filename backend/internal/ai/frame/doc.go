// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package frame writes what a model is told about Plux itself: the shape of
// the documents, one line for every widget and action, and on request the
// full details of single items (AI-004, ADR-0017).
//
// All of it is a pure function of the generated registries and the embedded
// JSON Schemas, so a new widget or field is known to the model as soon as
// `make gen` has run, and nothing here can drift from what the compiler
// accepts. The text is the same for the same build, which lets providers
// cache it.
package frame
