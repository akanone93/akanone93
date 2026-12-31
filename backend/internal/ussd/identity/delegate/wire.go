// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package delegate

import (
	"log/slog"

	"github.com/nightCode42/plux3/backend/internal/ussd/identity/pinenv"
)

// The contract's version, in the header and in the member v of every message, and
// how deep a reply may nest, which is a rule of its form.
const (
	Version       = 1
	VersionHeader = "Plux-Delegate-Version"
	MaxReplyDepth = 16
)

// The operations of the contract.
const (
	OpIdentify = "identify"
	OpVerify   = "verify"
	OpConsent  = "consent"
)

// Outcome is what the institution says about a PIN.
type Outcome string

// The outcomes of verify. The set is closed within a version: a reader that met a
// new one could only guess whether it lets the person in.
const (
	OK           Outcome = "ok"
	Wrong        Outcome = "wrong"
	Locked       Outcome = "locked"
	Expired      Outcome = "expired"
	Refused      Outcome = "refused"
	Unregistered Outcome = "unregistered"
)

func (o Outcome) known() bool {
	switch o {
	case OK, Wrong, Locked, Expired, Refused, Unregistered:
		return true
	default:
		return false
	}
}

// Consent is what a person said about the use of their data (CHN-021).
type Consent string

// The states of a consent.
const (
	ConsentGranted Consent = "granted"
	ConsentRefused Consent = "refused"
	ConsentUnknown Consent = "unknown"
)

// WireRequest is the body of every call. A member an operation does not use is
// absent.
type WireRequest struct {
	Unprintable

	V           int    `json:"v"`
	Op          string `json:"op"`
	ID          string `json:"id"`
	App         string `json:"app"`
	Environment string `json:"environment"`
	Channel     string `json:"channel"`
	Session     string `json:"session"`
	MSISDN      string `json:"msisdn"`
	Locale      string `json:"locale,omitempty"`
	Network     string `json:"network,omitempty"`

	PIN         *pinenv.Envelope `json:"pin,omitempty"`
	Transaction *WireTransaction `json:"transaction,omitempty"`
	CNF         *WireCNF         `json:"cnf,omitempty"`
	Granted     *bool            `json:"granted,omitempty"`

	// The members of a session that came through the institution's own gateway
	// (docs/reference/ussd-gateway.md). Secret stands in the place of PIN.
	Start       string      `json:"start,omitempty"`
	Secret      *WireSecret `json:"secret,omitempty"`
	Content     string      `json:"content,omitempty"`
	Shown       string      `json:"shown,omitempty"`
	Challenge   string      `json:"challenge,omitempty"`
	ChallengeID string      `json:"challengeId,omitempty"`
}

// WireSecret is a secret as the institution's own gateway sealed it, and the
// gateway's statement that it was typed.
type WireSecret struct {
	Unprintable

	Envelope  string `json:"envelope"`
	Statement string `json:"statement"`
}

// Sealing are the one-time values the application wants in the next envelope.
type Sealing struct {
	Nonce string `json:"nonce"`
	ID    string `json:"id,omitempty"`
}

// WireTransaction is what a person was shown and confirms with the PIN.
type WireTransaction struct {
	Unprintable

	ChallengeID string `json:"challengeId"`
	// Summary is the canonical JSON, and SummaryHash its SHA-256, both in
	// base64url without padding.
	Summary     string `json:"summary"`
	SummaryHash string `json:"summaryHash"`
}

// WireCNF is the confirmation claim the institution copies into the token, as
// RFC 7800 and RFC 9449 name it.
type WireCNF struct {
	JKT string `json:"jkt"`
}

// WireIdentifyReply answers identify.
type WireIdentifyReply struct {
	Unprintable

	V       int            `json:"v"`
	Known   bool           `json:"known"`
	UserID  string         `json:"userId,omitempty"`
	User    map[string]any `json:"user,omitempty"`
	Consent Consent        `json:"consent,omitempty"`
	Locale  string         `json:"locale,omitempty"`
	Sealing *Sealing       `json:"sealing,omitempty"`
}

// WireVerifyReply answers verify.
type WireVerifyReply struct {
	Unprintable

	V            int            `json:"v"`
	Outcome      Outcome        `json:"outcome"`
	UserID       string         `json:"userId,omitempty"`
	User         map[string]any `json:"user,omitempty"`
	Token        string         `json:"token,omitempty"`
	ExpiresIn    int64          `json:"expiresIn,omitempty"`
	AttemptsLeft *int           `json:"attemptsLeft,omitempty"`
	UnlockAt     string         `json:"unlockAt,omitempty"`
	Approval     *WireApproval  `json:"approval,omitempty"`
	Sealing      *Sealing       `json:"sealing,omitempty"`
}

// WireConsentReply answers consent.
type WireConsentReply struct {
	V int `json:"v"`
}

// WireApproval is the institution's signature over a transaction, see
// VerifyApproval.
type WireApproval struct {
	// Signature is r and s of an ES256 signature, 64 bytes in base64url without
	// padding.
	Signature string `json:"signature"`
	KeyID     string `json:"keyId"`
	// SignedAt is an RFC 3339 time. The signature covers its text.
	SignedAt string `json:"signedAt"`
}

const redacted = "delegate:redacted"

// Unprintable hides the struct that embeds it from formatted output and logs. The
// contract's messages carry numbers, PINs and tokens, and a debug line that prints
// one whole is the easiest way to leak them (SEC-092).
type Unprintable struct{}

// String hides the value.
func (Unprintable) String() string { return redacted }

// GoString hides the value from %#v.
func (Unprintable) GoString() string { return redacted }

// LogValue hides the value from structured logs.
func (Unprintable) LogValue() slog.Value { return slog.StringValue(redacted) }

// private hides a struct that is no message of the contract from JSON as well.
type private struct{ Unprintable }

// MarshalJSON hides the value.
func (private) MarshalJSON() ([]byte, error) { return []byte(`"` + redacted + `"`), nil }
