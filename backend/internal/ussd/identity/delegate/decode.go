// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package delegate

import (
	"encoding/json"
	"time"
	"unicode"
	"unicode/utf8"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
)

const (
	// maxUserIDChars bounds the institution's name for a person.
	maxUserIDChars = 128
	// maxLocaleChars is the longest language tag every implementation of
	// BCP 47 must accept (RFC 5646 §4.4.1).
	maxLocaleChars = 35
)

// object reads members of a reply's object. It keeps the first problem, so that a
// decoder reads as a list of members. Problems name the member, never its value.
//
// Members are looked up by their exact name. encoding/json would also match
// "OUTCOME" for outcome, and a reply could then say two things at once.
type object struct {
	members map[string]json.RawMessage
	err     error
}

func (o *object) fail(format string, args ...any) {
	if o.err == nil {
		o.err = plxerr.New(plxerr.AuthDelegateFailed, format, args...)
	}
}

// open checks a reply as a whole: its size, that it is strict JSON of a bounded
// depth, and its version.
func open(reply []byte) (*object, error) {
	o := &object{}
	if len(reply) > MaxReplyBytes {
		o.fail("the auth delegate's reply is larger than %d bytes", MaxReplyBytes)
		return nil, o.err
	}
	if _, err := jcs.Parse(reply, MaxReplyDepth); err != nil {
		// The parser's message can quote the reply, so it is left out.
		o.fail("the auth delegate's reply is not strict JSON of at most %d levels", MaxReplyDepth)
		return nil, o.err
	}
	if err := json.Unmarshal(reply, &o.members); err != nil || o.members == nil {
		o.fail("the auth delegate's reply is not a JSON object")
		return nil, o.err
	}
	if v := required[int64](o, "v"); o.err == nil && v != Version {
		o.fail("the auth delegate's reply has another version than %d", Version)
	}
	return o, o.err
}

// optional reads a member that may be absent or null.
func optional[T any](o *object, name string) (value T, present bool) {
	raw, ok := o.members[name]
	if !ok {
		return value, false
	}
	var p *T
	if err := json.Unmarshal(raw, &p); err != nil {
		o.fail("member %s of the auth delegate's reply has the wrong type", name)
		return value, false
	}
	if p == nil {
		return value, false
	}
	return *p, true
}

func required[T any](o *object, name string) T {
	value, present := optional[T](o, name)
	if !present {
		o.fail("member %s of the auth delegate's reply is missing", name)
	}
	return value
}

// text reads a string of 1 to limit printable characters.
func text(o *object, name string) string {
	value := required[string](o, name)
	checkText(o, name, value, maxUserIDChars)
	return value
}

func checkText(o *object, name, value string, limit int) {
	n := utf8.RuneCountInString(value)
	ok := n >= 1 && n <= limit
	for _, r := range value {
		ok = ok && unicode.IsPrint(r)
	}
	if !ok {
		o.fail("member %s of the auth delegate's reply is not 1 to %d printable characters", name, limit)
	}
}

func decodeIdentify(reply []byte) (Identified, error) {
	o, err := open(reply)
	if err != nil {
		return Identified{}, err
	}
	out := Identified{Known: required[bool](o, "known"), Consent: ConsentUnknown}
	if consent, ok := optional[Consent](o, "consent"); ok {
		switch consent {
		case ConsentGranted, ConsentRefused, ConsentUnknown:
			out.Consent = consent
		default:
			o.fail("member consent of the auth delegate's reply is not a known state")
		}
	}
	if out.Known {
		out.UserID = text(o, "userId")
		out.User, _ = optional[map[string]json.RawMessage](o, "user")
		if locale, ok := optional[string](o, "locale"); ok {
			checkText(o, "locale", locale, maxLocaleChars)
			out.Locale = locale
		}
	}
	if o.err != nil {
		return Identified{}, o.err
	}
	return out, nil
}

// decodeVerify reads the answer to a PIN. What belongs to an accepted PIN is read
// only when the PIN was accepted, so that a token beside another outcome is never
// used.
func decodeVerify(reply []byte, transaction bool, maxLifetime time.Duration) (Verified, error) {
	o, err := open(reply)
	if err != nil {
		return Verified{}, err
	}
	out := Verified{Outcome: required[Outcome](o, "outcome")}
	if o.err == nil && !out.Outcome.known() {
		o.fail("member outcome of the auth delegate's reply is not a known outcome")
	}
	if left, ok := optional[int](o, "attemptsLeft"); ok {
		if left < 0 {
			o.fail("member attemptsLeft of the auth delegate's reply is negative")
		}
		out.AttemptsLeft = &left
	}
	if at, ok := optional[string](o, "unlockAt"); ok {
		out.UnlockAt, err = time.Parse(time.RFC3339, at)
		if err != nil {
			o.fail("member unlockAt of the auth delegate's reply is not an RFC 3339 time")
		}
	}
	if out.Outcome == OK {
		out.UserID = text(o, "userId")
		out.User, _ = optional[map[string]json.RawMessage](o, "user")
		out.Token = token(o)
		out.Lifetime = lifetime(o, maxLifetime)
		if transaction {
			out.Approval = approval(o)
		}
	}
	if o.err != nil {
		return Verified{}, o.err
	}
	return out, nil
}

// token reads the token. Only what can stand in a header is accepted, because that
// is where it goes.
func token(o *object) Token {
	value := required[string](o, "token")
	ok := value != ""
	for i := range len(value) {
		ok = ok && value[i] > ' ' && value[i] <= '~'
	}
	if !ok {
		o.fail("member token of the auth delegate's reply is not visible ASCII")
	}
	return NewToken(value)
}

func lifetime(o *object, longest time.Duration) time.Duration {
	seconds := required[int64](o, "expiresIn")
	if seconds <= 0 {
		o.fail("member expiresIn of the auth delegate's reply is not a positive number of seconds")
	}
	// Compared in seconds, because a huge number would overflow a Duration.
	if seconds > int64(longest/time.Second) {
		return longest
	}
	return time.Duration(seconds) * time.Second
}

func approval(o *object) *WireApproval {
	nested := &object{members: required[map[string]json.RawMessage](o, "approval")}
	out := &WireApproval{
		Signature: required[string](nested, "signature"),
		KeyID:     text(nested, "keyId"),
		SignedAt:  required[string](nested, "signedAt"),
	}
	if o.err == nil {
		o.err = nested.err
	}
	return out
}
