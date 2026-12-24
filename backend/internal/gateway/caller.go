// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package gateway

import (
	"slices"

	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// ChannelUSSD is the text channel the gateway serves today.
const ChannelUSSD = "ussd"

// The factors a session on a text channel can have verified (ADR-0127).
const (
	// FactorSIM is the operator's number, with the SIM-swap rule satisfied.
	// The runtime that holds the operator's connection states it.
	FactorSIM = "sim"
	// FactorPIN is a PIN the institution verified. It counts only with the
	// token the institution issued for it.
	FactorPIN = "pin"
	// FactorInApp is an approval in the registered app.
	FactorInApp = "inapp"
)

// textAssurance is the assurance level of every session on a text channel:
// there is no device to attest. Nothing raises it (ADR-0127).
const textAssurance = "AL0"

// TextSession is a session of a text channel that an enrolled server runtime
// makes a call for (CHN-019). The caller of the gateway has authenticated the
// runtime and checked that it serves the app and the environment; everything
// that is said of the person the gateway checks itself.
type TextSession struct {
	// RuntimeID is the runtime, and ProofThumbprint the thumbprint of the key
	// it proved this call with (USSD-022).
	RuntimeID, ProofThumbprint string
	OrganizationID             string
	AppID, EnvironmentID       string
	Channel                    string
	// SessionID is the session the proof of the call names.
	SessionID string
	// UserToken is the institution's token of the person; empty before they
	// have signed in.
	UserToken string
	// Factors are what the runtime says was verified. The gateway counts a
	// factor only when it can see why.
	Factors []string
	// SIMUnknown says that the operator gives no SIM-swap answer, which is not
	// the same as a SIM that was swapped: both lack FactorSIM.
	SIMUnknown bool
	// ExceptionID names the exception the call relies on, which the gateway
	// reads and checks itself (USSD-026).
	ExceptionID string
}

const redactedSession = "gateway:session-redacted"

// String hides the session, which carries the person's token (SEC-092).
func (TextSession) String() string { return redactedSession }

// GoString hides it from %#v.
func (TextSession) GoString() string { return redactedSession }

// MarshalJSON hides it from JSON.
func (TextSession) MarshalJSON() ([]byte, error) { return []byte(`"` + redactedSession + `"`), nil }

// Caller is who asks the gateway for a call: a device, or a session of a text
// channel. Every check runs in the same code for both and asks the caller only
// for what differs. The zero value is nobody, and reaches nothing.
type Caller struct {
	// id has the organisation, the app, the environment and the assurance of
	// either kind. It names no device for a text session.
	id   device.Identity
	text *TextSession
}

// DeviceCaller is an authenticated device.
func DeviceCaller(d device.Identity) Caller { return Caller{id: d} }

// TextCaller is a session of a text channel whose runtime is authenticated.
func TextCaller(s TextSession) (Caller, error) {
	for _, v := range []string{s.RuntimeID, s.ProofThumbprint, s.OrganizationID, s.AppID, s.EnvironmentID, s.SessionID} {
		if v == "" {
			return Caller{}, plxerr.New(plxerr.MissingProperty, "a call of a text channel names its runtime, app, environment and session")
		}
	}
	if s.Channel != ChannelUSSD {
		return Caller{}, plxerr.New(plxerr.InvalidEnumValue, "the channel is not one the gateway serves")
	}
	for _, f := range s.Factors {
		if f != FactorSIM && f != FactorPIN && f != FactorInApp {
			return Caller{}, plxerr.New(plxerr.InvalidEnumValue, "a factor of the session is not one the gateway knows")
		}
	}
	s.Factors = slices.Clone(s.Factors)
	return Caller{
		id:   device.Identity{OrganizationID: s.OrganizationID, AppID: s.AppID, EnvironmentID: s.EnvironmentID, Assurance: textAssurance},
		text: &s,
	}, nil
}

// Identity is the organisation, the app, the environment and the assurance of
// the caller. It names no device for a text session.
func (c Caller) Identity() device.Identity { return c.id }

// Runtime is the server runtime that speaks for a text session, or "" for a
// device.
func (c Caller) Runtime() string {
	if c.text == nil {
		return ""
	}
	return c.text.RuntimeID
}

// Subject names the caller where calls are counted and challenges are bound:
// the device, or the runtime and its session. The two forms never meet, because
// a device's identifier has no colon.
func (c Caller) Subject() string {
	if c.text == nil {
		return c.id.DeviceID
	}
	return "text:" + c.text.RuntimeID + ":" + c.text.SessionID
}

// channel is the caller's text channel, or "" for a device.
func (c Caller) channel() string {
	if c.text == nil {
		return ""
	}
	return c.text.Channel
}

// factors are the factors of a text session that hold: those the runtime
// states and the gateway can account for. A PIN is accounted for by the token
// the institution issued when it verified it. An approval in the app leaves
// nothing here that proves it, so it does not count.
func (c Caller) factors(user *User) []string {
	if c.text == nil {
		return nil
	}
	var out []string
	if slices.Contains(c.text.Factors, FactorSIM) {
		out = append(out, FactorSIM)
	}
	if user != nil && slices.Contains(c.text.Factors, FactorPIN) {
		out = append(out, FactorPIN)
	}
	return out
}
