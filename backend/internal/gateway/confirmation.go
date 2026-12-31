// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package gateway

import (
	"context"
	"crypto/ecdsa"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/base64"
	"math/big"
	"time"

	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// Confirmation makes an operation one that a person confirms by a content of
// codes and values (SEC-028, ADR-0145), in place of the amount, currency and
// payee of a Transaction.
type Confirmation struct {
	// Content is the JSON Pointer to the content in the request body.
	Content string
}

// signed says whether a call of the operation needs strong customer
// authentication, in either form.
func (op Operation) signed() bool { return op.Transaction != nil || op.Confirmation != nil }

// ShownProof is what the person had before them when they signed.
type ShownProof struct {
	// Release is the digest of the bundle that holds the words.
	Release string `json:"rel"`
	// Language is the language they were in.
	Language string `json:"lang"`
	// Lines is the unpadded base64url SHA-256 of the lines.
	Lines string `json:"lines"`
}

// contentLimits are the most rows and bytes of a content for an app.
func contentLimits(lim limits.Set) confirm.Limits {
	return confirm.Limits{Rows: int(lim.Get(limits.ScaContentRows)), Bytes: int(lim.Get(limits.ScaContentBytes))}
}

// contentChallenge issues the challenge of a content: it must be in the one
// canonical form and still open, and the challenge does not outlive it.
func (s *SCA) contentChallenge(ctx context.Context, c Caller, u Upstream, op Operation, content []byte, most confirm.Limits, lifetime time.Duration) (Challenge, error) {
	if c.text != nil {
		return Challenge{}, contentOnText()
	}
	if err := s.canConfirm(ctx, c); err != nil {
		return Challenge{}, err
	}
	parsed, err := confirm.Parse(content, most)
	if err != nil {
		return Challenge{}, plxerr.Wrap(plxerr.InvalidFormat, err, "the content to confirm is not in its canonical form")
	}
	left, open := s.left(parsed)
	if !open {
		return Challenge{}, plxerr.New(plxerr.SCAChallengeInvalid, "the time to confirm this content has passed")
	}
	return s.issue(ctx, c, u.Name, op.Name, content, nil, min(lifetime, left))
}

// left is how long a content can still be confirmed, and whether it can.
func (s *SCA) left(content confirm.Content) (time.Duration, bool) {
	end, err := content.End()
	if err != nil {
		return 0, false
	}
	d := end.Sub(s.now())
	return d, d > 0
}

// contentOnText refuses a content to a text session, which has no key of a
// phone and no sheet of the runtime.
func contentOnText() error {
	return plxerr.New(plxerr.USSDApprovalInvalid, "a text session cannot confirm a content; this operation is for the app")
}

// verifyContent accepts the call of an operation with a Confirmation: the
// challenge is one this server issued to this device for this operation and
// this content, unused; the body still carries exactly the content; and the
// device's key signed the challenge, the content and what was shown. Like
// verify, it spends the challenge before it looks at anything else.
func (s *SCA) verifyContent(ctx context.Context, c Caller, u Upstream, op Operation, a answer, body []byte, most confirm.Limits, lifetime time.Duration) (SCAProof, error) {
	if c.text != nil {
		return SCAProof{}, contentOnText()
	}
	rec, err := s.spend(ctx, c, a.challengeID, u.Name, op.Name, nil, lifetime)
	if err != nil {
		return SCAProof{}, err
	}
	content, err := confirm.Parse(rec.Summary, most)
	if _, open := s.left(content); err != nil || !open {
		return SCAProof{}, plxerr.New(plxerr.SCAChallengeInvalid, "the time to confirm this content has passed")
	}
	if err := carries(body, op.Confirmation.Content, rec.Summary); err != nil {
		return SCAProof{}, err
	}
	shown, err := confirm.ParseShown(a.shown)
	if err != nil {
		return SCAProof{}, plxerr.New(plxerr.SCASignatureInvalid, "what was shown is not described in its canonical form")
	}
	key, err := s.Keys.SCAKey(ctx, c.id)
	if err != nil {
		return SCAProof{}, plxerr.New(plxerr.SCASignatureInvalid, "the device has no SCA key")
	}
	if len(rec.Challenge) != confirm.ChallengeSize {
		return SCAProof{}, plxerr.New(plxerr.SCAChallengeInvalid, "the challenge has another form")
	}
	message := confirm.Signed([confirm.ChallengeSize]byte(rec.Challenge), rec.Summary, a.shown)
	if !verifyES256(key.Public, message[:], a.signature) {
		return SCAProof{}, plxerr.New(plxerr.SCASignatureInvalid, "the signature does not verify with the device's SCA key")
	}
	sum := sha256.Sum256(rec.Summary)
	return SCAProof{
		ChallengeID: a.challengeID, SummaryHash: base64.RawURLEncoding.EncodeToString(sum[:]),
		Shown: &ShownProof{Release: shown.Release, Language: shown.Language, Lines: shown.Lines},
	}, nil
}

// carries requires the body to hold exactly the signed content at the pointer:
// the application acts on what is there (dynamic linking).
func carries(body []byte, pointer string, content []byte) error {
	tree, err := jcs.Parse(body, jsonDepth)
	if err != nil {
		return plxerr.New(plxerr.SCADynamicLinkingMismatch, "the body of a confirmed operation is strict JSON without duplicate members")
	}
	sent, err := pointed(tree, pointer)
	if err != nil || subtle.ConstantTimeCompare([]byte(sent), content) != 1 {
		return plxerr.New(plxerr.SCADynamicLinkingMismatch, "the content of the request is not what the user confirmed")
	}
	return nil
}

// verifyES256 checks a signature of the r and s of ES256, 32 bytes each.
func verifyES256(key *ecdsa.PublicKey, message, signature []byte) bool {
	if key == nil || len(signature) != SignatureSize {
		return false
	}
	digest := sha256.Sum256(message)
	r, s := new(big.Int).SetBytes(signature[:SignatureSize/2]), new(big.Int).SetBytes(signature[SignatureSize/2:])
	return ecdsa.Verify(key, digest[:], r, s)
}

// validateConfirmation checks where a content lies, and that the operation
// can carry a body.
func (op Operation) validateConfirmation(u Upstream) error {
	if op.Transaction != nil {
		return invalid("operation %q is confirmed as a transaction or by a content, not both", op.Name)
	}
	if ptr := op.Confirmation.Content; ptr == "" || !pointerForm.MatchString(ptr) {
		return invalid("the confirmation of operation %q names its content by a JSON Pointer", op.Name)
	}
	return op.needsBody(u)
}
