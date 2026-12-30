// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package httpgw

import (
	"crypto/hmac"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/hex"
	"net/http"
	"net/netip"
	"strconv"
	"strings"
	"time"
)

// signatureWindow is how far a signed request's time may be from the
// server's, in either direction (USSD-011).
const signatureWindow = 300 * time.Second

// minPathSecret is 128 bits written in unpadded base64.
const minPathSecret = 22

// authenticator holds what a request must show. Everything configured must
// pass (USSD-011).
type authenticator struct {
	networks                     []netip.Prefix
	certFingerprint, certSubject string
	hmacKey                      []byte
	hmacHeader, timeHeader       string
	bearer, basicUser, basicPass string
	pathSecret                   string
	now                          func() time.Time
}

// fromNetwork checks the connection's own peer address. Headers that name a
// client are not read: the caller writes them.
func (a *authenticator) fromNetwork(r *http.Request) bool {
	peer, err := netip.ParseAddrPort(r.RemoteAddr)
	if err != nil {
		return false
	}
	addr := peer.Addr().Unmap().WithZone("")
	for _, n := range a.networks {
		if n.Contains(addr) {
			return true
		}
	}
	return false
}

// proven checks the credentials of a request. segment is the path segment
// that may carry the secret, and signed is what the signature covers.
func (a *authenticator) proven(r *http.Request, segment string, signed []byte) bool {
	if a.pathSecret != "" && !same(segment, a.pathSecret) {
		return false
	}
	if !a.certified(r) {
		return false
	}
	if len(a.hmacKey) != 0 && !a.signed(r, signed) {
		return false
	}
	if a.bearer != "" {
		token, ok := strings.CutPrefix(r.Header.Get("Authorization"), "Bearer ")
		if !ok || !same(token, a.bearer) {
			return false
		}
	}
	if a.basicUser != "" || a.basicPass != "" {
		user, pass, ok := r.BasicAuth()
		userOK, passOK := same(user, a.basicUser), same(pass, a.basicPass)
		if !ok || !userOK || !passOK {
			return false
		}
	}
	return true
}

// certified reports whether the request came with the client certificate the
// gateway is known by; without such a setting it did.
func (a *authenticator) certified(r *http.Request) bool {
	if a.certFingerprint == "" && a.certSubject == "" {
		return true
	}
	if r.TLS == nil || len(r.TLS.PeerCertificates) == 0 {
		return false
	}
	cert := r.TLS.PeerCertificates[0]
	sum := sha256.Sum256(cert.Raw)
	if a.certFingerprint != "" && !same(hex.EncodeToString(sum[:]), a.certFingerprint) {
		return false
	}
	return a.certSubject == "" || cert.Subject.CommonName == a.certSubject
}

func (a *authenticator) signed(r *http.Request, body []byte) bool {
	stamp := r.Header.Get(a.timeHeader)
	seconds, err := strconv.ParseInt(stamp, 10, 64)
	if err != nil {
		return false
	}
	if age := a.now().Sub(time.Unix(seconds, 0)); age > signatureWindow || age < -signatureWindow {
		return false
	}
	got, err := hex.DecodeString(r.Header.Get(a.hmacHeader))
	if err != nil {
		return false
	}
	mac := hmac.New(sha256.New, a.hmacKey)
	mac.Write([]byte(stamp + "."))
	mac.Write(body)
	return hmac.Equal(got, mac.Sum(nil))
}

// same compares in constant time, also when the lengths differ.
func same(got, want string) bool {
	g, w := sha256.Sum256([]byte(got)), sha256.Sum256([]byte(want))
	return subtle.ConstantTimeCompare(g[:], w[:]) == 1
}
