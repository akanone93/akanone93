// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package runtimegateway serves RuntimeGatewayService, the way of a server
// runtime to the secure gateway and to functions for the sessions of text
// channels (CHN-019, CHN-025, ADR-0126).
//
// It decides who calls and nothing else. The connection's client certificate
// and the proof in a header identify the runtime; the proof also names the
// session and covers the bytes of the message, so a proof taken from one call
// is worth nothing for another. The scopes of the runtime decide which app and
// environment it may speak for. What is said of the person, their token, the
// factors, the exception and the approval, goes to the gateway as it came, and
// the gateway checks it with the code that checks a device.
//
// Nothing of a message, and no header that holds a credential, is logged here
// or put into an error.
package runtimegateway
