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
	"github.com/nightCode42/plux3/backend/internal/ussd/sealed"
)

const (
	// MaxTextChars bounds a name the institution gives, such as that of a person.
	MaxTextChars = 128
	// maxLocaleChars is the longest language tag every implementation of
	// BCP 47 must accept (RFC 5646 §4.4.1).
	maxLocaleChars = 35
)

// Source is the delegate a Reply came from, as its errors name it.
type Source struct {
	// Name is how a message calls it, such as "the auth delegate".
	Name string
	Code plxerr.Code
}

var authDelegate = Source{Name: "the auth delegate", Code: plxerr.AuthDelegateFailed}

// Reply reads members of a delegate's reply. It keeps the first problem, so that a
// decoder reads as a list of members. Problems name the member, never its value. The
// contract of the storage delegate uses it as well (internal/userdata).
//
// Members are looked up by their exact name. encoding/json would also match
// "OUTCOME" for outcome, and a reply could then say two things at once.
type Reply struct {
	members map[string]json.RawMessage
	*problem
}

// problem is the first one of a reply, shared with the objects inside it.
type problem struct {
	source Source
	err    error
}

// Fail records a problem, unless there is one already.
func (p *problem) Fail(format string, args ...any) {
	if p.err == nil {
		p.err = plxerr.New(p.source.Code, format, args...)
	}
}

// Err is the first problem, or nil.
func (p *problem) Err() error { return p.err }

// OpenReply checks a reply as a whole: that it is strict JSON of a bounded depth, and
// its version.
func OpenReply(from Source, reply []byte) (*Reply, error) {
	r := &Reply{problem: &problem{source: from}}
	if _, err := jcs.Parse(reply, MaxReplyDepth); err != nil {
		// The parser's message can quote the reply, so it is left out.
		r.Fail("%s's reply is not strict JSON of at most %d levels", from.Name, MaxReplyDepth)
		return nil, r.err
	}
	if err := json.Unmarshal(reply, &r.members); err != nil || r.members == nil {
		r.Fail("%s's reply is not a JSON object", from.Name)
		return nil, r.err
	}
	if v := Required[int64](r, "v"); r.err == nil && v != Version {
		r.Fail("%s's reply has another version than %d", from.Name, Version)
	}
	return r, r.err
}

// Within reads an object inside the reply. A problem in it is one of the reply.
func (r *Reply) Within(members map[string]json.RawMessage) *Reply {
	return &Reply{members: members, problem: r.problem}
}

// Optional reads a member that may be absent or null.
func Optional[T any](r *Reply, name string) (value T, present bool) {
	raw, ok := r.members[name]
	if !ok {
		return value, false
	}
	var p *T
	if err := json.Unmarshal(raw, &p); err != nil {
		r.Fail("member %s of %s's reply has the wrong type", name, r.source.Name)
		return value, false
	}
	if p == nil {
		return value, false
	}
	return *p, true
}

// Required reads a member that has to be there.
func Required[T any](r *Reply, name string) T {
	value, present := Optional[T](r, name)
	if !present {
		r.Fail("member %s of %s's reply is missing", name, r.source.Name)
	}
	return value
}

// Text reads a string of 1 to MaxTextChars printable characters.
func (r *Reply) Text(name string) string {
	value := Required[string](r, name)
	r.checkText(name, value, MaxTextChars)
	return value
}

func (r *Reply) checkText(name, value string, limit int) {
	n := utf8.RuneCountInString(value)
	ok := n >= 1 && n <= limit
	for _, c := range value {
		ok = ok && unicode.IsPrint(c)
	}
	if !ok {
		r.Fail("member %s of %s's reply is not 1 to %d printable characters", name, r.source.Name, limit)
	}
}

func decodeIdentify(reply []byte) (Identified, error) {
	r, err := OpenReply(authDelegate, reply)
	if err != nil {
		return Identified{}, err
	}
	out := Identified{Known: Required[bool](r, "known"), Consent: ConsentUnknown}
	if consent, ok := Optional[Consent](r, "consent"); ok {
		switch consent {
		case ConsentGranted, ConsentRefused, ConsentUnknown:
			out.Consent = consent
		default:
			r.Fail("member consent of the auth delegate's reply is not a known state")
		}
	}
	out.Sealing = sealing(r)
	if out.Known {
		out.UserID = r.Text("userId")
		out.User, _ = Optional[map[string]json.RawMessage](r, "user")
		if locale, ok := Optional[string](r, "locale"); ok {
			r.checkText("locale", locale, maxLocaleChars)
			out.Locale = locale
		}
	}
	if r.err != nil {
		return Identified{}, r.err
	}
	return out, nil
}

// decodeVerify reads the answer to a PIN. What belongs to an accepted PIN is read
// only when the PIN was accepted, so that a token beside another outcome is never
// used.
func decodeVerify(reply []byte, transaction bool, maxLifetime time.Duration) (Verified, error) {
	r, err := OpenReply(authDelegate, reply)
	if err != nil {
		return Verified{}, err
	}
	out := Verified{Outcome: Required[Outcome](r, "outcome")}
	if r.err == nil && !out.Outcome.known() {
		r.Fail("member outcome of the auth delegate's reply is not a known outcome")
	}
	if left, ok := Optional[int](r, "attemptsLeft"); ok {
		if left < 0 {
			r.Fail("member attemptsLeft of the auth delegate's reply is negative")
		}
		out.AttemptsLeft = &left
	}
	if at, ok := Optional[string](r, "unlockAt"); ok {
		out.UnlockAt, err = time.Parse(time.RFC3339, at)
		if err != nil {
			r.Fail("member unlockAt of the auth delegate's reply is not an RFC 3339 time")
		}
	}
	out.Sealing = sealing(r)
	if out.Outcome == OK {
		out.UserID = r.Text("userId")
		out.User, _ = Optional[map[string]json.RawMessage](r, "user")
		out.Token = token(r)
		out.Lifetime = lifetime(r, maxLifetime)
		if transaction {
			out.Approval = approval(r)
		}
	}
	if r.err != nil {
		return Verified{}, r.err
	}
	return out, nil
}

// token reads the token. Only what can stand in a header is accepted, because that
// is where it goes.
func token(r *Reply) Token {
	value := Required[string](r, "token")
	ok := value != ""
	for i := range len(value) {
		ok = ok && value[i] > ' ' && value[i] <= '~'
	}
	if !ok {
		r.Fail("member token of the auth delegate's reply is not visible ASCII")
	}
	return NewToken(value)
}

func lifetime(r *Reply, longest time.Duration) time.Duration {
	seconds := Required[int64](r, "expiresIn")
	if seconds <= 0 {
		r.Fail("member expiresIn of the auth delegate's reply is not a positive number of seconds")
	}
	// Compared in seconds, because a huge number would overflow a Duration.
	if seconds > int64(longest/time.Second) {
		return longest
	}
	return time.Duration(seconds) * time.Second
}

// sealing reads the values for the next secret. They go into names that the
// gateway bounds the same way.
func sealing(r *Reply) *Sealing {
	members, ok := Optional[map[string]json.RawMessage](r, "sealing")
	if !ok {
		return nil
	}
	nested := r.Within(members)
	out := &Sealing{Nonce: Required[string](nested, "nonce")}
	out.ID, _ = Optional[string](nested, "id")
	if !sealed.Name(out.Nonce) || out.ID != "" && !sealed.Name(out.ID) {
		r.Fail("member sealing of the auth delegate's reply holds no usable name")
	}
	return out
}

func approval(r *Reply) *WireApproval {
	nested := r.Within(Required[map[string]json.RawMessage](r, "approval"))
	return &WireApproval{
		Signature: Required[string](nested, "signature"),
		KeyID:     nested.Text("keyId"),
		SignedAt:  Required[string](nested, "signedAt"),
	}
}
