// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"
	"encoding/base64"
	"fmt"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/keyuse"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/signing"
)

// Watch serves WatchService: the facts for an application's own watch and
// its owner's stop keys (SEC-145, SEC-146, ADR-0155).
type Watch struct {
	h *Handlers
	// keyUse is nil where the installation does not publish its keys' use.
	keyUse *keyuse.Publisher
}

var _ pluxv1connect.WatchServiceHandler = Watch{}

// Watch returns the WatchService handler.
func (h *Handlers) Watch(keyUse *keyuse.Publisher) Watch { return Watch{h: h, keyUse: keyUse} }

// ListReleaseRecords lists what was signed for an environment.
func (s Watch) ListReleaseRecords(ctx context.Context, req *connect.Request[pluxv1.ListReleaseRecordsRequest]) (*connect.Response[pluxv1.ListReleaseRecordsResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.ListReleaseRecordsResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		records, controls, more, err := s.h.Releases.WatchRecords(ctx, p, req.Msg.GetAppId(), req.Msg.GetEnvironmentId(), req.Msg.GetAfterId())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.ListReleaseRecordsResponse{More: more}
		for _, r := range records {
			rec := &pluxv1.ReleaseRecord{Id: r.ID, ChannelKey: r.ChannelKey, ReleaseSequence: r.ReleaseSequence, IssuedAt: ts(r.IssuedAt), Signed: r.Signed}
			for _, sig := range r.Signatures {
				raw, err := base64.StdEncoding.DecodeString(sig.Signature)
				if err != nil {
					return nil, fmt.Errorf("api: a stored signature: %w", err)
				}
				rec.Signatures = append(rec.Signatures, &pluxv1.Signature{KeyId: sig.KeyID, Algorithm: sig.Algorithm, Signature: raw})
			}
			out.Records = append(out.Records, rec)
		}
		for _, c := range controls {
			out.Controls = append(out.Controls, &pluxv1.ControlRecord{ChannelKey: c.ChannelKey, Version: c.Version, Signed: c.Signed})
		}
		return out, nil
	})
}

// ListKeyUse lists the signed records of the use of signing keys.
func (s Watch) ListKeyUse(ctx context.Context, req *connect.Request[pluxv1.ListKeyUseRequest]) (*connect.Response[pluxv1.ListKeyUseResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.ListKeyUseResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		if err := p.Authorize(auth.WatchRead); err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		if s.keyUse == nil {
			return nil, plxerr.New(plxerr.PreconditionFailed, "this installation does not publish the use of its signing keys (audit.keyUse)")
		}
		records, err := s.keyUse.List(ctx, req.Msg.GetAfterSequence())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.ListKeyUseResponse{}
		for _, r := range records {
			out.Records = append(out.Records, &pluxv1.KeyUseRecord{
				Sequence: r.Sequence, Signed: r.Signed,
				Signature: &pluxv1.Signature{KeyId: r.KeyID, Algorithm: signing.Algorithm, Signature: r.Signature},
			})
		}
		return out, nil
	})
}

// RegisterStopKey adds a stop key to an environment.
func (s Watch) RegisterStopKey(ctx context.Context, req *connect.Request[pluxv1.RegisterStopKeyRequest]) (*connect.Response[pluxv1.RegisterStopKeyResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.RegisterStopKeyResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		m := req.Msg
		key, err := s.h.Releases.RegisterStopKey(ctx, p, m.GetAppId(), m.GetEnvironmentId(), m.GetName(), m.GetPublicKey())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.RegisterStopKeyResponse{Key: stopKeyProto(key)}, nil
	})
}

// ListStopKeys lists the stop keys of an environment.
func (s Watch) ListStopKeys(ctx context.Context, req *connect.Request[pluxv1.ListStopKeysRequest]) (*connect.Response[pluxv1.ListStopKeysResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.ListStopKeysResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		keys, err := s.h.Releases.ListStopKeys(ctx, p, req.Msg.GetAppId(), req.Msg.GetEnvironmentId())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.ListStopKeysResponse{}
		for _, k := range keys {
			out.Keys = append(out.Keys, stopKeyProto(k))
		}
		return out, nil
	})
}

// RevokeStopKey removes a stop key.
func (s Watch) RevokeStopKey(ctx context.Context, req *connect.Request[pluxv1.RevokeStopKeyRequest]) (*connect.Response[pluxv1.RevokeStopKeyResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.RevokeStopKeyResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		m := req.Msg
		if err := s.h.Releases.RevokeStopKey(ctx, p, m.GetAppId(), m.GetEnvironmentId(), m.GetId()); err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.RevokeStopKeyResponse{}, nil
	})
}

// SubmitStopOrder carries out a signed stop order. Repeating one is
// refused, so it needs no idempotency key.
func (s Watch) SubmitStopOrder(ctx context.Context, req *connect.Request[pluxv1.SubmitStopOrderRequest]) (*connect.Response[pluxv1.SubmitStopOrderResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.SubmitStopOrderResponse, error) {
		channels, err := s.h.Releases.SubmitStopOrder(ctx, req.Msg.GetOrder(), req.Msg.GetSignature())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.SubmitStopOrderResponse{Channels: channels}, nil
	})
}

func stopKeyProto(k release.StopKey) *pluxv1.StopKey {
	return &pluxv1.StopKey{Id: k.ID, Name: k.Name, PublicKey: k.PublicKey, CreatedAt: ts(k.CreatedAt)}
}
