// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package setup holds what an administrator decides about AI: the providers
// and their models, which model does which task, and what an organisation
// allows (AI-001, AI-040, ADR-0134).
//
// Two scopes exist. An installation administrator adds providers for the
// installation and says which organisations may use them; an organisation
// adds its own and, for each task, its choice wins over the installation's.
// Nothing works before somebody has decided: without a provider there is no
// model, and without a policy an organisation's AI is off.
//
// A credential is sealed under the provider's identifier, opened for the one
// client that needs it, and never returned, logged or put into an error
// (SEC-106). It belongs to an address: a provider that moves to another host
// needs its credential again, so nobody can have it sent elsewhere.
package setup
