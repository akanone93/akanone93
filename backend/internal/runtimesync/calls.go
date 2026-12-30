// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimesync

import (
	"context"
	"encoding/base64"
	"fmt"
	"slices"
	"strings"

	"connectrpc.com/connect"
	"google.golang.org/protobuf/types/known/timestamppb"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/updatemeta"
)

// chunkBytes is how much of a bundle one message of a stream carries.
const chunkBytes = 256 << 10

// ListEnvironments lists the environments in the runtime's scopes, each with
// the limits that its app has lowered (LIM-002).
func (h *Handler) ListEnvironments(ctx context.Context, r *connect.Request[runtimepb.ListEnvironmentsRequest]) (*connect.Response[runtimepb.ListEnvironmentsResponse], error) {
	rt, err := h.authenticate(ctx, r)
	if err != nil {
		return nil, err
	}
	all, err := h.o.Runtimes.Environments(ctx, rt)
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	out := &runtimepb.ListEnvironmentsResponse{Environments: make([]*runtimepb.Environment, len(all))}
	lowered := map[string]map[string]int64{}
	for i, e := range all {
		if _, ok := lowered[e.AppID]; !ok {
			if lowered[e.AppID], err = h.lowered(ctx, e.OrganizationID, e.AppID); err != nil {
				return nil, err
			}
		}
		out.Environments[i] = &runtimepb.Environment{
			OrganizationId: e.OrganizationID, AppId: e.AppID, EnvironmentId: e.ID, Key: e.Key, Production: e.Production,
			Limits: lowered[e.AppID],
		}
	}
	return connect.NewResponse(out), nil
}

// lowered returns the limits in force for an app that differ from the
// installation's.
func (h *Handler) lowered(ctx context.Context, organization, app string) (map[string]int64, error) {
	set, err := h.o.Limits(ctx, organization, app)
	if err != nil {
		return nil, fmt.Errorf("runtimesync: the limits of an app: %w", err)
	}
	out := map[string]int64{}
	for _, d := range limits.Definitions() {
		if v := set.Get(d.Key); v != h.o.Installation.Get(d.Key) {
			out[string(d.Key)] = v
		}
	}
	return out, nil
}

// GetManifest returns the manifest that applies to a caller (USSD-034).
func (h *Handler) GetManifest(ctx context.Context, r *connect.Request[runtimepb.GetManifestRequest]) (*connect.Response[runtimepb.GetManifestResponse], error) {
	rt, organization, err := h.place(ctx, r, r.Msg.GetAppId(), r.Msg.GetEnvironmentId())
	if err != nil {
		return nil, err
	}
	m, err := h.o.Releases.RuntimeManifest(ctx, release.RuntimeRequest{
		RuntimeID: rt.ID, RuntimeName: rt.Name, Agreement: rt.Agreement,
		OrganizationID: organization, AppID: r.Msg.GetAppId(), EnvironmentID: r.Msg.GetEnvironmentId(), Channel: r.Msg.GetChannel(), Held: r.Msg.GetHeld(),
		UserHash: r.Msg.GetCaller().GetUserHash(), Locale: r.Msg.GetCaller().GetLocale(), Region: r.Msg.GetCaller().GetRegion(),
	})
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	out := &runtimepb.GetManifestResponse{NoRelease: m.NoRelease, Etag: m.ETag, Varies: m.Varies}
	if m.NoRelease || m.Known {
		return connect.NewResponse(out), nil
	}
	out.Manifest, out.Config = &runtimepb.Manifest{Signed: m.Signed}, m.Config
	for _, s := range m.Signatures {
		raw, err := base64.StdEncoding.DecodeString(s.Signature)
		if err != nil {
			return nil, fmt.Errorf("runtimesync: a stored signature: %w", err)
		}
		out.Manifest.Signatures = append(out.Manifest.Signatures, &runtimepb.Signature{KeyId: s.KeyID, Alg: s.Algorithm, Signature: raw})
	}
	if m.ContentKey != nil {
		out.ContentKey = wrappedKey(*m.ContentKey)
	}
	return connect.NewResponse(out), nil
}

// GetControl returns the newest signed control document of a channel.
func (h *Handler) GetControl(ctx context.Context, r *connect.Request[runtimepb.GetControlRequest]) (*connect.Response[runtimepb.GetControlResponse], error) {
	_, organization, err := h.place(ctx, r, r.Msg.GetAppId(), r.Msg.GetEnvironmentId())
	if err != nil {
		return nil, err
	}
	c, err := h.o.Releases.GetControlDocument(ctx, release.ControlRequest{
		OrganizationID: organization, EnvironmentID: r.Msg.GetEnvironmentId(), Channel: r.Msg.GetChannel(), IfNoneMatch: r.Msg.GetIfNoneMatch(),
	})
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	return connect.NewResponse(&runtimepb.GetControlResponse{NotModified: c.NotModified, Etag: c.ETag, Signed: c.Signed}), nil
}

// GetMetadata returns a file of the update metadata (SEC-050). With a root
// file goes which keys are production keys, because the file does not say it
// (SEC-056).
func (h *Handler) GetMetadata(ctx context.Context, r *connect.Request[runtimepb.GetMetadataRequest]) (*connect.Response[runtimepb.GetMetadataResponse], error) {
	_, organization, err := h.place(ctx, r, r.Msg.GetAppId(), r.Msg.GetEnvironmentId())
	if err != nil {
		return nil, err
	}
	out := &runtimepb.GetMetadataResponse{}
	file, err := h.o.Releases.Metadata(ctx, r.Msg.GetEnvironmentId(), r.Msg.GetName())
	switch code, _ := plxerr.CodeOf(err); {
	case code == plxerr.ResourceNotFound:
		out.Missing = true
	case err != nil:
		return nil, err //nolint:wrapcheck // a domain error
	default:
		out.Document = file.Document
	}
	if strings.HasSuffix(r.Msg.GetName(), "."+updatemeta.RoleRoot+".json") {
		keys, err := h.o.Releases.RootKeys(ctx, organization, r.Msg.GetEnvironmentId())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out.KeyEnvironments = keyEnvironments(keys)
	}
	return connect.NewResponse(out), nil
}

// keyEnvironments says of each key which kind of environment it is for. A key
// that is listed twice, as one the environment signed with and as one of its
// root, is a production key only when both say so.
func keyEnvironments(keys []release.RootKey) map[string]string {
	out := make(map[string]string, len(keys))
	for _, k := range keys {
		if was, ok := out[k.KeyID]; !ok || was == updatemeta.EnvProduction {
			out[k.KeyID] = k.EnvironmentType
		}
	}
	return out
}

// GetBundle streams a bundle that a manifest of the environment names. The api
// role reads it from object storage, to which a runtime has no access.
func (h *Handler) GetBundle(ctx context.Context, r *connect.Request[runtimepb.GetBundleRequest], stream *connect.ServerStream[runtimepb.GetBundleResponse]) error {
	_, organization, err := h.place(ctx, r, r.Msg.GetAppId(), r.Msg.GetEnvironmentId())
	if err != nil {
		return err
	}
	data, err := h.o.Releases.RuntimeBundle(ctx, organization, r.Msg.GetEnvironmentId(), r.Msg.GetSha256())
	if err != nil {
		return err //nolint:wrapcheck // a domain error
	}
	for chunk := range slices.Chunk(data, chunkBytes) {
		if err := stream.Send(&runtimepb.GetBundleResponse{Chunk: chunk}); err != nil {
			return fmt.Errorf("runtimesync: send a bundle: %w", err)
		}
	}
	return nil
}

// GetChannelKeys returns the text-channel keys of an app (USSD-033).
func (h *Handler) GetChannelKeys(ctx context.Context, r *connect.Request[runtimepb.GetChannelKeysRequest]) (*connect.Response[runtimepb.GetChannelKeysResponse], error) {
	rt, err := h.authenticate(ctx, r)
	if err != nil {
		return nil, err
	}
	keys, err := h.o.Runtimes.ChannelKeys(ctx, rt, r.Msg.GetAppId())
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	out := &runtimepb.GetChannelKeysResponse{Keys: make([]*runtimepb.ChannelKey, len(keys))}
	for i, k := range keys {
		out.Keys[i] = &runtimepb.ChannelKey{Id: k.ID, Key: wrappedKey(k.Wrapped), CreatedAt: timestamppb.New(k.CreatedAt)}
	}
	return connect.NewResponse(out), nil
}

// auditedKind is how the audit log names a kind of connection.
func auditedKind(k runtimepb.ConnectionKind) string {
	switch k {
	case runtimepb.ConnectionKind_CONNECTION_KIND_AUTH_DELEGATE:
		return "auth_delegate"
	case runtimepb.ConnectionKind_CONNECTION_KIND_STORAGE_DELEGATE:
		return "storage_delegate"
	default:
		return "ussd_adapter"
	}
}

// GetConnectionSecrets returns the secrets of a connection, sealed for the
// runtime (USSD-033).
func (h *Handler) GetConnectionSecrets(ctx context.Context, r *connect.Request[runtimepb.GetConnectionSecretsRequest]) (*connect.Response[runtimepb.GetConnectionSecretsResponse], error) {
	rt, err := h.authenticate(ctx, r)
	if err != nil {
		return nil, err
	}
	kind, id := r.Msg.GetKind(), r.Msg.GetConnectionId()
	source, ok := h.o.Secrets[kind]
	if !ok {
		return nil, plxerr.New(plxerr.ResourceNotFound, "no such connection")
	}
	c, err := source.ConnectionSecrets(ctx, kind, id)
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	if c.Environment != "" {
		// The scopes are of apps, and an app's environments may differ in where
		// a runtime has to keep the keys that open these secrets (USSD-032).
		if err := h.o.Runtimes.CheckBackend(ctx, rt, c.Organization, c.App, c.Environment); err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
	}
	sealed, err := h.o.Runtimes.SealConnection(ctx, rt, runtimes.Connection{
		Kind: auditedKind(kind), ID: id, OrganizationID: c.Organization, AppID: c.App, Version: c.Version, Secrets: c.Secrets,
	})
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	return connect.NewResponse(&runtimepb.GetConnectionSecretsResponse{
		Version: sealed.Version, Key: wrappedKey(sealed.Key), Nonce: sealed.Nonce, Ciphertext: sealed.Ciphertext,
	}), nil
}

func wrappedKey(w bundle.WrappedKey) *runtimepb.WrappedKey {
	return &runtimepb.WrappedKey{EphemeralPublicKey: w.EphemeralPublicKey, Wrapped: w.Wrapped}
}
