// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package provider talks to a language model through the OpenAI-compatible
// chat completions API, which most providers and local servers speak
// (AI-001, ADR-0017).
//
// A Client sends one conversation and streams the answer. It bounds what it
// reads and how long it waits, follows no redirect, and repeats a request
// only while nothing of the answer has arrived. Its errors carry a PLX code
// and never what was sent, what came back, or the credential.
//
// What a model can do is measured, never guessed: Probe asks it a few small
// questions and returns a Profile.
package provider
