// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package pkcs11helper

import (
	"context"
	"crypto/ecdh"
	"log/slog"

	"github.com/nightCode42/plux3/backend/internal/pkcs11pb"
)

// SecretSize is the length of a P-256 shared secret, the x-coordinate.
const SecretSize = 32

// derive answers a derive request: an ECDH exchange of an agreement key
// with a peer's point. The point is checked here and not left to the
// module, since an exchange with a point off the curve leaks the key.
func (s *Server) derive(ctx context.Context, req *pkcs11pb.DeriveRequest) *pkcs11pb.Response {
	peer := req.GetPeerPublicKey()
	if _, err := ecdh.P256().NewPublicKey(peer); err != nil {
		return failure(pkcs11pb.ErrorCode_ERROR_CODE_INVALID_REQUEST, "the peer's key is not an uncompressed point on P-256")
	}
	sel, err := ParseKeyRef(req.GetKeyRef())
	if err != nil {
		return failure(pkcs11pb.ErrorCode_ERROR_CODE_INVALID_REQUEST, err.Error())
	}
	private, agrees, fail := s.privateKey(ctx, sel)
	if fail != nil {
		return fail
	}
	if !agrees {
		return failure(pkcs11pb.ErrorCode_ERROR_CODE_KEY_USE_REFUSED, "the key is not one of the helper's key-agreement keys")
	}
	pub, fail := s.publicOf(ctx, sel)
	if fail != nil {
		return fail
	}
	if pub.Algorithm != pkcs11pb.Algorithm_ALGORITHM_ECDSA_P256_SHA256 {
		return failure(pkcs11pb.ErrorCode_ERROR_CODE_UNSUPPORTED_ALGORITHM, "the key is not a P-256 key")
	}
	secret, err := s.token.Derive(private, peer)
	if err != nil {
		return s.tokenFailure(ctx, "derive", err)
	}
	if len(secret) != SecretSize {
		clear(secret)
		s.log.ErrorContext(ctx, "pkcs11 helper: the token returned a secret of the wrong length", slog.Int("length", len(secret)))
		return failure(pkcs11pb.ErrorCode_ERROR_CODE_INTERNAL, "the token returned a malformed secret")
	}
	return &pkcs11pb.Response{Response: &pkcs11pb.Response_Derive{Derive: &pkcs11pb.DeriveResponse{Secret: secret}}}
}

// privateKey says whether the private key a selector names is an agreement
// key. A reference may name a key by its identifier alone, so the label is
// then read from the token; the selector returned carries that label, and
// using it for the operation means the key checked is the key used.
func (s *Server) privateKey(ctx context.Context, sel Selector) (Selector, bool, *pkcs11pb.Response) {
	if sel.Label == "" {
		label, err := s.token.PrivateLabel(sel)
		if err != nil {
			return Selector{}, false, s.tokenFailure(ctx, "read a key's label", err)
		}
		sel.Label = label
	}
	return sel, s.agreement[sel.Label], nil
}
