// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session

import (
	"encoding/base64"
	"encoding/json"
	"math"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

// clockSkew is how far the institution's clock may run ahead.
const clockSkew = time.Minute

// Token is the end-user token for a gateway call, the zero Token when no PIN was
// verified in the session. A token that has expired or that was made for another
// runtime is PLX-6306; the person enters the PIN again (USSD-022).
func (i *Identity) Token() (delegate.Token, error) {
	i.mu.Lock()
	defer i.mu.Unlock()
	if i.state.TokenUntil.IsZero() {
		return delegate.Token{}, nil
	}
	if !i.state.signedIn(i.deps.Now()) {
		i.state.Token = ""
		return delegate.Token{}, tokenRefused("it has expired or belongs to another runtime")
	}
	return delegate.NewToken(i.state.Token), nil
}

func tokenRefused(why string) error {
	return plxerr.New(plxerr.SessionTokenInvalid, "the end-user token cannot be used: %s", why)
}

// bind checks that a token is good for this session and this runtime only, and
// returns when it stops being used. The signature is the gateway's to check, which
// knows the app's identity provider; the token came straight from the institution
// over mutual TLS.
func (i *Identity) bind(v delegate.Verified) (time.Time, error) {
	now := i.deps.Now()
	expires, err := i.claims(v.Token.Reveal(), now)
	if err != nil {
		return time.Time{}, err
	}
	for _, longest := range []time.Duration{v.Lifetime, i.rules.token} {
		if end := now.Add(longest); end.Before(expires) {
			expires = end
		}
	}
	return expires, nil
}

// claims reads what binds a token and returns its own end.
func (i *Identity) claims(token string, now time.Time) (time.Time, error) {
	parts := strings.Split(token, ".")
	if len(parts) != 3 {
		return time.Time{}, tokenRefused("it is no signed token with claims")
	}
	payload, err := base64.RawURLEncoding.DecodeString(parts[1])
	if err != nil {
		return time.Time{}, tokenRefused("its claims are not readable")
	}
	// Maps are used because the names of claims are compared exactly.
	var claims, confirmation map[string]json.RawMessage
	var session, key string
	var issued, expires float64
	if json.Unmarshal(payload, &claims) != nil {
		return time.Time{}, tokenRefused("its claims are not readable")
	}
	if json.Unmarshal(claims["sid"], &session) != nil || session != i.scope.Session {
		return time.Time{}, tokenRefused("it belongs to another session")
	}
	if json.Unmarshal(claims["cnf"], &confirmation) != nil || json.Unmarshal(confirmation["jkt"], &key) != nil || key != i.deps.ProofKey {
		return time.Time{}, tokenRefused("it is not bound to this runtime's key")
	}
	if json.Unmarshal(claims["exp"], &expires) != nil || json.Unmarshal(claims["iat"], &issued) != nil {
		return time.Time{}, tokenRefused("it does not say how long it is valid")
	}
	if seconds := expires - issued; !(seconds > 0) || seconds > i.rules.token.Seconds() {
		return time.Time{}, tokenRefused("its lifetime is longer than the app allows")
	}
	if issued < 0 || issued > unixSeconds(now.Add(clockSkew)) || expires <= unixSeconds(now) {
		return time.Time{}, tokenRefused("it is not valid now")
	}
	whole, fraction := math.Modf(expires)
	return time.Unix(int64(whole), int64(fraction*float64(time.Second))), nil
}

func unixSeconds(t time.Time) float64 { return float64(t.UnixMilli()) / 1000 }
