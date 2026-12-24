// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package delegate

import (
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/sha256"
	"encoding/base64"
	"encoding/binary"
	"math/big"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

const (
	approvalLabel = "plux/ussd-approval/v1"
	// approvalLifetime is how old an approval may be. The person waits on the
	// line while it is made and used, so minutes are plenty.
	approvalLifetime = 300 * time.Second
	// approvalSkew is how far the institution's clock may run ahead.
	approvalSkew = time.Minute
	// es256Half is the size of each of r and s (RFC 7518 §3.4).
	es256Half = 32
)

// ApprovalMessage is what an institution signs to approve a transaction: a label,
// then the challenge, the summary's hash and the time, each preceded by its length.
func ApprovalMessage(challengeID string, summaryHash []byte, signedAt string) []byte {
	out := []byte(approvalLabel)
	for _, part := range [][]byte{[]byte(challengeID), summaryHash, []byte(signedAt)} {
		out = binary.BigEndian.AppendUint32(out, uint32(len(part))) //nolint:gosec // G115: parts are an ID, a hash and a time
		out = append(out, part...)
	}
	return out
}

// VerifyApproval checks that the institution approved exactly this transaction, just
// now: an ES256 signature of its registered key over ApprovalMessage, at most 300
// seconds old. The challenge and the hash are the server's own, never what a reply
// repeats.
func VerifyApproval(pub *ecdsa.PublicKey, challengeID string, summaryHash []byte, a WireApproval) error {
	return verifyApproval(pub, challengeID, summaryHash, a, time.Now())
}

// VerifyApprovalAt is VerifyApproval at a time the caller gives.
func VerifyApprovalAt(pub *ecdsa.PublicKey, challengeID string, summaryHash []byte, a WireApproval, now time.Time) error {
	return verifyApproval(pub, challengeID, summaryHash, a, now)
}

func verifyApproval(pub *ecdsa.PublicKey, challengeID string, summaryHash []byte, a WireApproval, now time.Time) error {
	if pub == nil || pub.Curve != elliptic.P256() {
		return plxerr.New(plxerr.USSDApprovalInvalid, "the institution's approval key is not a P-256 key")
	}
	if challengeID == "" || len(summaryHash) != sha256.Size {
		return plxerr.New(plxerr.USSDApprovalInvalid, "there is no challenge or summary the approval could belong to")
	}
	signature, err := base64.RawURLEncoding.Strict().DecodeString(a.Signature)
	if err != nil || len(signature) != 2*es256Half {
		return plxerr.New(plxerr.USSDApprovalInvalid, "the approval's signature is not an ES256 signature")
	}
	digest := sha256.Sum256(ApprovalMessage(challengeID, summaryHash, a.SignedAt))
	r, s := new(big.Int).SetBytes(signature[:es256Half]), new(big.Int).SetBytes(signature[es256Half:])
	if !ecdsa.Verify(pub, digest[:], r, s) {
		return plxerr.New(plxerr.USSDApprovalInvalid, "the approval's signature does not cover this transaction")
	}
	signedAt, err := time.Parse(time.RFC3339, a.SignedAt)
	if err != nil {
		return plxerr.New(plxerr.USSDApprovalInvalid, "the approval's time is not an RFC 3339 time")
	}
	if now.Sub(signedAt) > approvalLifetime || signedAt.Sub(now) > approvalSkew {
		return plxerr.New(plxerr.USSDApprovalInvalid, "the approval is older than %d seconds or from the future", int(approvalLifetime.Seconds()))
	}
	return nil
}
