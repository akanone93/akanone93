// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package brief writes what a model is told about the project it works on:
// one line for every page, component, type, data source, function, token,
// text and asset it can use, and the document it is to edit (AI-004).
//
// It is built from a list of what may leave the server, not of what may not
// (ADR-0135). Values of variables and of sensitive data are never on it, and
// a text that looks like a credential stops the request (AI-040).
//
// The overview fits a budget, so that a large project still works with a
// small model: long lists are cut and say how to ask for the rest, and a
// document that is too large is shown as an outline.
package brief
