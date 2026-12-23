// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimeproof

import (
	"context"
	"crypto/ecdh"
	"crypto/ecdsa"
	"crypto/sha256"
	"crypto/x509"
	"encoding/hex"
	"errors"
	"fmt"
	"slices"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/signing"
)

// enrolmentType is the type header of an enrolment request.
const enrolmentType = "plux-runtime-enrolment+jwt"

// The signing backends that hold a runtime's keys, as a request names them.
const (
	BackendFile   = "file"
	BackendVault  = "vault"
	BackendPKCS11 = "pkcs11"
)

// maxTime bounds an issued-at claim, so that it always fits a time.
const maxTime = 1_000_000_000_000

// Enrolment is what a runtime asks to be enrolled with: its public keys, the
// certificate it calls with and where its keys are. Only the possession of
// the proof key is shown; the backend and the identities are what the runtime
// says of itself, for the administrator to compare with what they installed.
type Enrolment struct {
	Proof *ecdsa.PublicKey
	// Thumbprint is the RFC 7638 thumbprint of Proof, which names it.
	Thumbprint string
	Agreement  *ecdh.PublicKey
	// Certificate is the SHA-256 of the client certificate.
	Certificate [sha256.Size]byte
	// IDs are the URI and DNS names of the certificate (see Identities).
	IDs      []string
	Backend  string
	IssuedAt time.Time
}

// enrolmentHeader is the protected header of a request.
type enrolmentHeader struct {
	Typ string `json:"typ"`
	Alg string `json:"alg"`
	JWK jwk    `json:"jwk"`
}

// enrolmentClaims is the payload of a request.
type enrolmentClaims struct {
	Agreement jwk      `json:"agreement"`
	Certs     string   `json:"certs"`
	IDs       []string `json:"ids"`
	Backend   string   `json:"backend"`
	IAT       int64    `json:"iat"`
}

// Fingerprint is the SHA-256 of a certificate.
func Fingerprint(cert *x509.Certificate) [sha256.Size]byte { return sha256.Sum256(cert.Raw) }

// Identities returns the URI and DNS names of a certificate, sorted, each
// once. DNS names are in lower case, and one that could be read as a URI is
// left out, so that a certificate for host names never stands for a workload
// identity.
func Identities(cert *x509.Certificate) []string {
	out := []string{}
	for _, uri := range cert.URIs {
		out = append(out, uri.String())
	}
	for _, name := range cert.DNSNames {
		if name != "" && !strings.ContainsAny(name, ":/") {
			out = append(out, strings.ToLower(name))
		}
	}
	slices.Sort(out)
	return slices.Compact(out)
}

// NewEnrolment returns the request that enrols, or rotates, the runtime with
// the keys of a backend and a client certificate.
func NewEnrolment(ctx context.Context, keys signing.RuntimeKeys, cert *x509.Certificate, backend string, now time.Time) (string, error) {
	if cert == nil || len(cert.Raw) == 0 {
		return "", errors.New("runtimeproof: a client certificate is required")
	}
	if !knownBackend(backend) {
		return "", errors.New("runtimeproof: the backend is not one that holds a runtime's keys")
	}
	public, err := keys.PublicKeys(ctx)
	if err != nil {
		return "", fmt.Errorf("runtimeproof: read the public keys: %w", err)
	}
	point, err := Point(public.Proof)
	if err != nil {
		return "", err
	}
	fingerprint := Fingerprint(cert)
	return sign(ctx, keys, public.ProofID,
		enrolmentHeader{Typ: enrolmentType, Alg: algorithm, JWK: newJWK(point)},
		enrolmentClaims{
			Agreement: newJWK(public.Agreement.Bytes()), Certs: hex.EncodeToString(fingerprint[:]),
			IDs: Identities(cert), Backend: backend, IAT: now.Unix(),
		})
}

// knownBackend reports whether a backend can hold a runtime's keys.
func knownBackend(name string) bool {
	return name == BackendFile || name == BackendVault || name == BackendPKCS11
}

// ParseEnrolment reads a request and checks the signature its own key made.
// The refusal says what is wrong, for the administrator who pasted it.
func ParseEnrolment(request string) (Enrolment, error) {
	out, err := parseEnrolment(request)
	if err != nil {
		return Enrolment{}, plxerr.New(plxerr.InvalidFormat, "the enrolment request is not valid: %s", err.Error())
	}
	return out, nil
}

// parseEnrolment is ParseEnrolment with the bare reason as its error.
func parseEnrolment(request string) (Enrolment, error) {
	s, err := split(request)
	if err != nil {
		return Enrolment{}, err
	}
	var h enrolmentHeader
	if err := decodeStrict(s.header, &h); err != nil {
		return Enrolment{}, err
	}
	if h.Typ != enrolmentType || h.Alg != algorithm {
		return Enrolment{}, errors.New("it is of another type or algorithm")
	}
	key, err := h.JWK.proof()
	if err != nil {
		return Enrolment{}, err
	}
	if !s.verifies(key) {
		return Enrolment{}, errors.New("its signature is not of its key")
	}
	var c enrolmentClaims
	if err := decodeStrict(s.payload, &c); err != nil {
		return Enrolment{}, err
	}
	return c.enrolment(h.JWK, key)
}

// enrolment checks the claims of a request signed with a key.
func (c enrolmentClaims) enrolment(proof jwk, key *ecdsa.PublicKey) (Enrolment, error) {
	out := Enrolment{Proof: key, IDs: c.IDs, Backend: c.Backend, IssuedAt: time.Unix(c.IAT, 0).UTC()}
	var err error
	if out.Agreement, err = c.Agreement.agreement(); err != nil {
		return Enrolment{}, err
	}
	if c.Agreement == proof {
		return Enrolment{}, errors.New("one key is given for both uses")
	}
	fingerprint, err := hex.DecodeString(c.Certs)
	if err != nil || len(fingerprint) != sha256.Size || hex.EncodeToString(fingerprint) != c.Certs {
		return Enrolment{}, errors.New("the certificate's fingerprint is malformed")
	}
	copy(out.Certificate[:], fingerprint)
	if !knownBackend(c.Backend) {
		return Enrolment{}, errors.New("the backend is unknown")
	}
	if c.IAT <= 0 || c.IAT > maxTime {
		return Enrolment{}, errors.New("the time is malformed")
	}
	if c.IDs == nil || slices.Contains(c.IDs, "") {
		return Enrolment{}, errors.New("the identities are malformed")
	}
	if out.Thumbprint, err = thumbprint(key); err != nil {
		return Enrolment{}, err
	}
	return out, nil
}
