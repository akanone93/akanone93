// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package gateway

import (
	"bytes"
	"context"
	"crypto/ecdsa"
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"maps"
	"math/big"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl/decimal"
	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

const (
	challengeBytes = 32
	// usedMargin keeps a spent challenge remembered past its expiry.
	usedMargin = time.Minute
	// jsonDepth bounds the nesting of a transaction summary and body.
	jsonDepth = 32
	// SignatureSize is the length of a transaction signature: ES256 in
	// JOSE form, r then s, 32 bytes each.
	SignatureSize = 64

	challengeKey = "sca:challenge:"
	usedKey      = "sca:used:"
)

// SigningInput returns the message a device's SCA key signs to confirm a
// transaction, and the server verifies (SEC-027, SEC-028): the challenge's
// random bytes followed by the transaction summary, the RFC 8785 canonical
// JSON the challenge was created with. The key signs it with ECDSA over
// P-256 and SHA-256 (ES256), and the signature is 64 bytes, r followed by
// s. What the challenge is for, the device, the upstream and the
// operation, is bound when the server creates it, and not repeated in the
// signed bytes.
func SigningInput(challenge, summary []byte) []byte {
	return append(append(make([]byte, 0, len(challenge)+len(summary)), challenge...), summary...)
}

// SCAKeys finds the SCA key a device enrolled.
type SCAKeys interface {
	SCAKey(ctx context.Context, d device.Identity) (device.SCAKey, error)
}

// SCA issues the challenges of strong customer authentication and verifies
// the signatures that answer them (SEC-027, SEC-028, SEC-032).
type SCA struct {
	// Cache holds the challenges and remembers the spent ones. Losing it
	// costs a confirmation, never correctness: a lost challenge is
	// unknown, and a spent one is remembered for longer than it is valid.
	Cache cache.Cache
	// Keys finds the device's SCA key.
	Keys SCAKeys
	// Approvals finds the keys institutions approve the transactions of text
	// sessions with (USSD-027); nil refuses those transactions.
	Approvals ApprovalKeys
	// Now is the clock; nil uses time.Now.
	Now func() time.Time
	// Random supplies challenges; nil uses crypto/rand.
	Random io.Reader
}

// Challenge is a challenge for the device to answer.
type Challenge struct {
	ID        string
	Bytes     []byte
	ExpiresAt time.Time
	// Summary is the canonical summary the challenge is bound to; the
	// device signs the challenge followed by it.
	Summary []byte
	// Displayed are the server-held values the user is shown (DAT-093).
	Displayed []DisplayedValue
}

// DisplayedValue is a server-held value of a transaction that the user
// sees before they confirm it (DAT-093).
type DisplayedValue struct {
	Label, Value string
}

// answer is what a call brings to confirm a transaction: a device's signature,
// or an institution's approval for a text session.
type answer struct {
	challengeID string
	signature   []byte
	approval    *delegate.WireApproval
}

// record is what the cache keeps of a challenge. Device is the subject of the
// caller, which is a session for a text channel.
type record struct {
	Device    string `json:"d"`
	App       string `json:"a"`
	Env       string `json:"e"`
	Upstream  string `json:"u"`
	Operation string `json:"o"`
	Challenge []byte `json:"c"`
	Summary   []byte `json:"s"`
	// Bound are the displayed server-held values the summary carries, by
	// key (DAT-093).
	Bound map[string]string `json:"b,omitempty"`
}

func (s *SCA) now() time.Time {
	if s.Now != nil {
		return s.Now()
	}
	return time.Now()
}

// Create issues a single-use challenge bound to the device, the upstream's
// operation and the summary, which is what the user is shown. The summary
// must be RFC 8785 canonical JSON with the string members the operation's
// mapping names: amount, currency and payee, and summary when mapped.
func (s *SCA) Create(ctx context.Context, d device.Identity, u Upstream, op Operation, summary []byte, lifetime time.Duration) (Challenge, error) {
	return s.CreateBound(ctx, d, u, op, summary, nil, lifetime)
}

// CreateBound is Create for a summary that carries server-held values the
// user is shown: bound holds their text by key, and the challenge
// remembers it so that a change before execution is noticed (DAT-093).
func (s *SCA) CreateBound(ctx context.Context, d device.Identity, u Upstream, op Operation, summary []byte, bound map[string]string, lifetime time.Duration) (Challenge, error) {
	return s.create(ctx, DeviceCaller(d), u, op, summary, bound, lifetime)
}

// create is CreateBound for either kind of caller.
func (s *SCA) create(ctx context.Context, c Caller, u Upstream, op Operation, summary []byte, bound map[string]string, lifetime time.Duration) (Challenge, error) {
	if op.Transaction == nil {
		return Challenge{}, plxerr.New(plxerr.InvalidFormat, "operation %q is not a transaction", op.Name)
	}
	if err := s.canConfirm(ctx, c); err != nil {
		return Challenge{}, err
	}
	if _, err := parseSummary(summary, *op.Transaction); err != nil {
		return Challenge{}, err
	}
	return s.issue(ctx, c, u.Name, op.Name, summary, bound, lifetime)
}

// canConfirm refuses a challenge to a caller who could not answer it: a device
// without an SCA key, or a session of an app whose institution has registered
// no key to approve with.
func (s *SCA) canConfirm(ctx context.Context, c Caller) error {
	if c.text != nil {
		keys, err := s.approvalKeys(ctx, c)
		if err == nil && len(keys) == 0 {
			err = plxerr.New(plxerr.PreconditionFailed, "the institution has registered no key to approve transactions with")
		}
		return err
	}
	if _, err := s.Keys.SCAKey(ctx, c.id); err != nil {
		if code, _ := plxerr.CodeOf(err); code == plxerr.ResourceNotFound {
			return plxerr.New(plxerr.PreconditionFailed, "the device has no SCA key; enrol one first")
		}
		return err //nolint:wrapcheck // a domain error
	}
	return nil
}

// approvalKeys reads the keys the institution of a session approves with.
func (s *SCA) approvalKeys(ctx context.Context, c Caller) ([]ApprovalKey, error) {
	if s.Approvals == nil {
		return nil, plxerr.New(plxerr.TransactionRequiresGateway, "this server cannot verify the transactions of a text channel")
	}
	keys, err := s.Approvals.ApprovalKeys(ctx, c.id.OrganizationID, c.id.AppID, c.id.EnvironmentID)
	if err != nil {
		return nil, fmt.Errorf("gateway: read the approval keys: %w", err)
	}
	return keys, nil
}

// issue stores a single-use challenge for the caller, bound to what it is
// for and to the summary.
func (s *SCA) issue(ctx context.Context, c Caller, upstream, operation string, summary []byte, bound map[string]string, lifetime time.Duration) (Challenge, error) {
	id, err := randomID(s.Random)
	if err != nil {
		return Challenge{}, err
	}
	challenge := make([]byte, challengeBytes)
	src := s.Random
	if src == nil {
		src = rand.Reader
	}
	if _, err := io.ReadFull(src, challenge); err != nil {
		return Challenge{}, fmt.Errorf("gateway: draw a challenge: %w", err)
	}
	value, err := json.Marshal(record{
		Device: c.Subject(), App: c.id.AppID, Env: c.id.EnvironmentID, Upstream: upstream, Operation: operation,
		Challenge: challenge, Summary: summary, Bound: bound,
	})
	if err != nil {
		return Challenge{}, fmt.Errorf("gateway: encode a challenge: %w", err)
	}
	if err := s.Cache.Set(ctx, challengeKey+id, value, lifetime); err != nil {
		return Challenge{}, plxerr.Wrap(plxerr.UpstreamUnavailable, err, "the challenge store is unavailable")
	}
	return Challenge{ID: id, Bytes: challenge, ExpiresAt: s.now().Add(lifetime).UTC().Truncate(time.Second), Summary: summary}, nil
}

// Verify accepts a transaction call: the challenge must be one this
// server issued to this device for this operation, unexpired and unused;
// the request body must carry the amount, currency and payee the user
// confirmed; and the signature must verify with the device's SCA key. It
// spends the challenge first, so a second call with it fails whatever the
// first did. It returns what the assertion carries.
func (s *SCA) Verify(ctx context.Context, d device.Identity, u Upstream, op Operation, challengeID string, signature, body []byte, lifetime time.Duration) (SCAProof, error) {
	return s.VerifyBound(ctx, d, u, op, challengeID, signature, body, nil, lifetime)
}

// VerifyBound is Verify for an operation with displayed server-held
// values: current holds their text by key as the gateway resolved it now,
// and a difference from what the user confirmed refuses the call without
// spending the challenge (DAT-093, PLX-6066).
func (s *SCA) VerifyBound(ctx context.Context, d device.Identity, u Upstream, op Operation, challengeID string, signature, body []byte, current map[string]string, lifetime time.Duration) (SCAProof, error) {
	return s.verify(ctx, DeviceCaller(d), u, op, answer{challengeID: challengeID, signature: signature}, body, current, lifetime)
}

// verify is VerifyBound for either kind of caller. For a text session, a body
// that is not what was approved is refused as an invalid approval (PLX-6307).
func (s *SCA) verify(ctx context.Context, c Caller, u Upstream, op Operation, a answer, body []byte, current map[string]string, lifetime time.Duration) (SCAProof, error) {
	if op.Transaction == nil {
		return SCAProof{}, plxerr.New(plxerr.InvalidFormat, "operation %q is not a transaction", op.Name)
	}
	rec, err := s.spend(ctx, c, a.challengeID, u.Name, op.Name, current, lifetime)
	if err != nil {
		return SCAProof{}, err
	}
	sum := sha256.Sum256(rec.Summary)
	proof := SCAProof{ChallengeID: a.challengeID, SummaryHash: base64.RawURLEncoding.EncodeToString(sum[:])}
	err = checkLinking(body, *op.Transaction, rec.Summary)
	if c.text == nil {
		if err == nil {
			err = s.checkSignature(ctx, c.id, rec, a.signature)
		}
		if err != nil {
			return SCAProof{}, err
		}
		return proof, nil
	}
	if err != nil {
		var mismatch *plxerr.Error
		if errors.As(err, &mismatch) {
			err = plxerr.New(plxerr.USSDApprovalInvalid, "%s", mismatch.Message)
		}
		return SCAProof{}, err
	}
	if err := s.checkApproval(ctx, c, a, sum[:]); err != nil {
		return SCAProof{}, err
	}
	proof.Method = c.text.Channel + "-pin"
	return proof, nil
}

// checkApproval verifies the institution's approval of the challenge and the
// summary (USSD-027) with the key it names, which must be one the institution
// has registered.
func (s *SCA) checkApproval(ctx context.Context, c Caller, a answer, summaryHash []byte) error {
	keys, err := s.approvalKeys(ctx, c)
	if err != nil {
		return err
	}
	if a.approval == nil {
		return plxerr.New(plxerr.USSDApprovalInvalid, "the call brings no approval")
	}
	i := slices.IndexFunc(keys, func(k ApprovalKey) bool { return k.ID == a.approval.KeyID })
	if i < 0 {
		return plxerr.New(plxerr.USSDApprovalInvalid, "the approval names no key the institution has registered")
	}
	return delegate.VerifyApprovalAt(keys[i].Public, a.challengeID, summaryHash, *a.approval, s.now()) //nolint:wrapcheck // a domain error
}

// spend finds the challenge a call names, checks that it was issued to
// this caller for this upstream and operation, and spends it. It spends it
// before anything else of the call is checked, so a second call with it
// fails whatever the first did.
func (s *SCA) spend(ctx context.Context, c Caller, challengeID, upstream, operation string, current map[string]string, lifetime time.Duration) (record, error) {
	if challengeID == "" || len(challengeID) > 64 {
		return record{}, plxerr.New(plxerr.SCAChallengeInvalid, "the call names no challenge")
	}
	raw, found, err := s.Cache.Get(ctx, challengeKey+challengeID)
	if err != nil {
		return record{}, plxerr.Wrap(plxerr.UpstreamUnavailable, err, "the challenge store is unavailable")
	}
	var rec record
	if !found || json.Unmarshal(raw, &rec) != nil {
		return record{}, plxerr.New(plxerr.SCAChallengeInvalid, "the challenge is unknown or has expired")
	}
	if rec.Device != c.Subject() || rec.App != c.id.AppID || rec.Env != c.id.EnvironmentID || rec.Upstream != upstream || rec.Operation != operation {
		return record{}, plxerr.New(plxerr.SCAChallengeInvalid, "the challenge was issued for another device or operation")
	}
	if !maps.Equal(rec.Bound, current) {
		return record{}, plxerr.New(plxerr.BoundValueChanged, "a server-held value of the transaction changed since the user confirmed it")
	}
	first, err := s.Cache.SetNX(ctx, usedKey+challengeID, []byte{1}, lifetime+usedMargin)
	if err != nil {
		return record{}, plxerr.Wrap(plxerr.UpstreamUnavailable, err, "the challenge store is unavailable")
	}
	if !first {
		return record{}, plxerr.New(plxerr.SCAChallengeInvalid, "the challenge was already used")
	}
	return rec, nil
}

// VerifySignature reports whether signature is that of an SCA key over
// SigningInput. It is the one check of such a signature, for a transaction as
// for an approval in the registered app (USSD-028).
func VerifySignature(key *ecdsa.PublicKey, challenge, summary, signature []byte) bool {
	if key == nil || len(signature) != SignatureSize {
		return false
	}
	digest := sha256.Sum256(SigningInput(challenge, summary))
	r, s := new(big.Int).SetBytes(signature[:SignatureSize/2]), new(big.Int).SetBytes(signature[SignatureSize/2:])
	return ecdsa.Verify(key, digest[:], r, s)
}

// checkSignature verifies the device's signature over the challenge
// followed by the summary with its SCA key.
func (s *SCA) checkSignature(ctx context.Context, d device.Identity, rec record, signature []byte) error {
	key, err := s.Keys.SCAKey(ctx, d)
	if err != nil {
		return plxerr.New(plxerr.SCASignatureInvalid, "the device has no SCA key")
	}
	if !VerifySignature(key.Public, rec.Challenge, rec.Summary, signature) {
		return plxerr.New(plxerr.SCASignatureInvalid, "the signature does not verify with the device's SCA key")
	}
	return nil
}

// summary is a parsed transaction summary.
type summary struct {
	amount, currency, payee, text string
}

// parseSummary parses the summary of a challenge: RFC 8785 canonical JSON,
// an object of string members.
func parseSummary(raw []byte, t Transaction) (summary, error) {
	tree, err := jcs.Parse(raw, jsonDepth)
	if err != nil {
		return summary{}, plxerr.New(plxerr.InvalidFormat, "the transaction summary is not valid JSON")
	}
	if canonical, err := jcs.Marshal(tree); err != nil || !bytes.Equal(canonical, raw) {
		return summary{}, plxerr.New(plxerr.InvalidFormat, "the transaction summary is not in RFC 8785 canonical form")
	}
	obj, ok := tree.(map[string]any)
	if !ok {
		return summary{}, plxerr.New(plxerr.InvalidFormat, "the transaction summary is a JSON object")
	}
	want := 3
	if t.Summary != "" {
		want = 4
	}
	var out summary
	for name, dst := range map[string]*string{"amount": &out.amount, "currency": &out.currency, "payee": &out.payee} {
		v, ok := obj[name].(string)
		if !ok || v == "" {
			return summary{}, plxerr.New(plxerr.InvalidFormat, "the transaction summary needs the string %q", name)
		}
		*dst = v
	}
	if t.Summary != "" {
		v, ok := obj["summary"].(string)
		if !ok || v == "" {
			return summary{}, plxerr.New(plxerr.InvalidFormat, "the transaction summary needs the string \"summary\"")
		}
		out.text = v
	}
	if len(obj) != want {
		return summary{}, plxerr.New(plxerr.InvalidFormat, "the transaction summary has members the operation does not map")
	}
	if _, err := decimal.Parse(out.amount); err != nil {
		return summary{}, plxerr.New(plxerr.InvalidFormat, "the amount of the transaction summary is not a decimal number")
	}
	return out, nil
}

// checkLinking is dynamic linking (SEC-028): the fields the operation's
// mapping finds in the request body must equal what the user confirmed.
// The amount is compared as a decimal number, so 125.5 is 125.50; the
// others must be equal as strings.
func checkLinking(body []byte, t Transaction, signed []byte) error {
	mismatch := func(what string) error {
		return plxerr.New(plxerr.SCADynamicLinkingMismatch, "the %s of the request is not what the user confirmed", what)
	}
	confirmed, err := parseSummary(signed, t)
	if err != nil {
		return mismatch("transaction summary")
	}
	tree, err := jcs.Parse(body, jsonDepth)
	if err != nil {
		return plxerr.New(plxerr.SCADynamicLinkingMismatch, "the body of a transaction is strict JSON without duplicate members")
	}
	amount, err := pointed(tree, t.Amount)
	if err != nil {
		return mismatch("amount")
	}
	signedAmount, err := decimal.Parse(confirmed.amount)
	if err != nil {
		return mismatch("amount")
	}
	sent, err := decimal.Parse(amount)
	if err != nil || sent.Cmp(signedAmount) != 0 {
		return mismatch("amount")
	}
	for _, f := range []struct{ name, pointer, signed string }{
		{"currency", t.Currency, confirmed.currency},
		{"payee", t.Payee, confirmed.payee},
		{"summary", t.Summary, confirmed.text},
	} {
		if f.pointer == "" {
			continue
		}
		got, err := pointed(tree, f.pointer)
		if err != nil || subtle.ConstantTimeCompare([]byte(got), []byte(f.signed)) != 1 {
			return mismatch(f.name)
		}
	}
	return nil
}

// pointed resolves a JSON Pointer (RFC 6901) in a tree parsed by jcs.Parse
// and returns the value as the text a person would compare: a string as
// it is, a number as written.
func pointed(tree any, pointer string) (string, error) {
	cur := tree
	if pointer != "" {
		for _, token := range strings.Split(pointer[1:], "/") {
			token = strings.ReplaceAll(strings.ReplaceAll(token, "~1", "/"), "~0", "~")
			switch c := cur.(type) {
			case map[string]any:
				v, ok := c[token]
				if !ok {
					return "", errors.New("gateway: the pointer finds nothing")
				}
				cur = v
			case []any:
				i, err := strconv.Atoi(token)
				if err != nil || i < 0 || i >= len(c) || (len(token) > 1 && token[0] == '0') {
					return "", errors.New("gateway: the pointer finds nothing")
				}
				cur = c[i]
			default:
				return "", errors.New("gateway: the pointer finds nothing")
			}
		}
	}
	switch v := cur.(type) {
	case string:
		return v, nil
	case json.Number:
		return v.String(), nil
	}
	return "", errors.New("gateway: the pointer finds neither a string nor a number")
}

// mergeSummary puts the server-held values of the displayed bindings into
// the summary a device sent: the device's summary names the other members
// of the transaction, and one that already names a bound member is
// refused (DAT-091). The result is canonical JSON the user signs.
func mergeSummary(raw []byte, t Transaction, displayed []resolvedBinding) ([]byte, error) {
	tree, err := jcs.Parse(raw, jsonDepth)
	if err != nil {
		return nil, plxerr.New(plxerr.InvalidFormat, "the transaction summary is not valid JSON")
	}
	if canonical, err := jcs.Marshal(tree); err != nil || !bytes.Equal(canonical, raw) {
		return nil, plxerr.New(plxerr.InvalidFormat, "the transaction summary is not in RFC 8785 canonical form")
	}
	obj, ok := tree.(map[string]any)
	if !ok {
		return nil, plxerr.New(plxerr.InvalidFormat, "the transaction summary is a JSON object")
	}
	for _, b := range displayed {
		member := summaryMember(t, b.Name)
		if _, set := obj[member]; set {
			return nil, setByDevice(b.Binding)
		}
		obj[member] = b.Value.Text
	}
	merged, err := jcs.Marshal(obj)
	if err != nil {
		return nil, plxerr.New(plxerr.InvalidFormat, "the transaction summary cannot be encoded")
	}
	return merged, nil
}
