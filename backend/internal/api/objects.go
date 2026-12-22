// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"
	"encoding/json"
	"errors"
	"net/http"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/devsession"
	"github.com/nightCode42/plux3/backend/internal/dpop"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage/objects"
)

// ObjectsProcedure names the route of stored objects in the calls the
// authentication middleware sees. It is no Connect procedure, so none of
// the exemptions made for one applies to it.
const ObjectsProcedure = "/v1/objects"

// ObjectReleases says what releases and apps give access to; the release
// service is one.
type ObjectReleases interface {
	PublicObject(ctx context.Context, kind objects.Kind, sum []byte) (bool, error)
	DeviceObject(ctx context.Context, d device.Identity, kind objects.Kind, sum []byte) (bool, error)
	PersonObject(ctx context.Context, p auth.Principal, kind objects.Kind, sum []byte) (bool, error)
}

// ObjectDrafts says what the dev sessions a device is paired with give
// access to; the dev session service is one.
type ObjectDrafts interface {
	DeviceAsset(ctx context.Context, d devsession.Caller, sum []byte) (bool, error)
}

// ObjectAudience is who an object is served to by one request.
type ObjectAudience int

const (
	// ObjectNobody means that the request gets the answer of an object that
	// does not exist. It is the zero value, so that what decides nothing
	// serves nothing.
	ObjectNobody ObjectAudience = iota
	// ObjectAnyone means that the object is public and may be cached by anyone.
	ObjectAnyone
	// ObjectCaller means that the object is served to this caller alone.
	ObjectCaller
	// ObjectAnswered means that the request was refused and the refusal is
	// written.
	ObjectAnswered
)

// ObjectAccess decides who may download a stored object (ADR-0117,
// DEP-041, SEC-053). A public one goes to anyone, and the request's
// credentials are neither looked at nor counted. Any other goes to a caller
// whose credentials, checked as for every other call, give access to it: a
// device by its token and its proof (SEC-021), a person by their session
// with its CSRF token or their access token (SEC-101). Whoever may not have
// it is told what they would be told of an object that does not exist.
type ObjectAccess struct {
	// Devices authenticates devices, and people through its People.
	Devices DeviceAuth
	// Address, when set, is the allowance of the client's address, which a
	// refused credential is charged to (SRV-065, ADR-0114).
	Address Around
	// Handlers resolves a person to their principal in the organisation the
	// request names.
	Handlers *Handlers
	Releases ObjectReleases
	// Drafts is nil on a server without dev sessions.
	Drafts ObjectDrafts
}

// Decide says who a request's object is served to; it writes the answer
// itself only when the credentials are refused or cannot be checked.
func (a ObjectAccess) Decide(w http.ResponseWriter, r *http.Request, kind objects.Kind, sum []byte) ObjectAudience {
	public, err := a.Releases.PublicObject(r.Context(), kind, sum)
	if err != nil {
		writeObjectError(w, err)
		return ObjectAnswered
	}
	if public {
		return ObjectAnyone
	}
	if !hasCredential(r.Header) {
		return ObjectNobody
	}
	audience := ObjectNobody
	authenticated := func(ctx context.Context, c Call, _ func(context.Context) error) error {
		allowed, err := a.caller(ctx, w, r, c, kind, sum)
		if allowed {
			audience = ObjectCaller
		}
		return err
	}
	c := Call{Procedure: ObjectsProcedure, Header: r.Header, ResponseHeader: w.Header(), PeerAddress: r.RemoteAddr}
	if a.Address != nil {
		err = Chain(a.Address, authenticated)(r.Context(), c, nil)
	} else {
		err = authenticated(r.Context(), c, nil)
	}
	if err != nil {
		writeObjectError(w, err)
		return ObjectAnswered
	}
	return audience
}

// caller authenticates the request and reports whether its caller may have
// the object.
func (a ObjectAccess) caller(ctx context.Context, w http.ResponseWriter, r *http.Request, c Call, kind objects.Kind, sum []byte) (bool, error) {
	if usesDPoP(r.Header) {
		d, proof, err := a.Devices.authenticateDownload(ctx, w, r)
		if err != nil {
			return false, err
		}
		return a.device(ctx, d, proof, kind, sum)
	}
	allowed := false
	err := a.Devices.People(ctx, c, func(ctx context.Context) error {
		p, err := a.Handlers.principal(ctx, r.Header, "")
		if code, _ := plxerr.CodeOf(err); code == plxerr.ResourceNotFound {
			return nil // no organisation of theirs, so no object of theirs
		}
		if err != nil {
			return err
		}
		allowed, err = a.Releases.PersonObject(ctx, p, kind, sum)
		return err //nolint:wrapcheck // a domain error
	})
	return allowed && err == nil, err
}

// device reports whether a release or a dev session gives a device access.
func (a ObjectAccess) device(ctx context.Context, d device.Identity, proof dpop.Proof, kind objects.Kind, sum []byte) (bool, error) {
	allowed, err := a.Releases.DeviceObject(ctx, d, kind, sum)
	if err != nil || allowed || kind != objects.KindAsset || a.Drafts == nil {
		return allowed && err == nil, err //nolint:wrapcheck // a domain error
	}
	return a.Drafts.DeviceAsset(ctx, devsession.Caller{ //nolint:wrapcheck // a domain error
		DeviceID: d.DeviceID, OrganizationID: d.OrganizationID, AppID: d.AppID, EnvironmentID: d.EnvironmentID, Thumbprint: proof.JKT,
	}, sum)
}

// authenticateDownload authenticates a device's download as
// AuthenticateRequest does, counts it against the device's own allowance
// (SRV-065) and returns the proof with the device.
func (a DeviceAuth) authenticateDownload(ctx context.Context, w http.ResponseWriter, r *http.Request) (device.Identity, dpop.Proof, error) {
	d, proof, err := a.authenticateRequest(ctx, w, r)
	if err != nil {
		return device.Identity{}, dpop.Proof{}, err
	}
	if a.Limiter.Count != nil {
		retry, err := a.Limiter.Allow(ctx, "rate:device:"+d.DeviceID, a.PerDevice)
		if err != nil {
			if retry > 0 {
				w.Header().Set("Retry-After", retryAfterHeader(retry))
			}
			return device.Identity{}, dpop.Proof{}, err
		}
	}
	markVerified(ctx)
	return d, proof, nil
}

// hasCredential reports whether a request presents a credential at all.
func hasCredential(h http.Header) bool {
	_, session := cookie(h, SessionCookie)
	return session || h.Get("Authorization") != ""
}

// writeObjectError answers a refused credential as JSON with the Plux code
// and reason, never more than the refusal says and never cacheable: whether
// the object exists has no part in it. A failure that is no refusal is the
// server's: it is unavailable and says no more.
func writeObjectError(w http.ResponseWriter, err error) {
	h := w.Header()
	h.Set("Cache-Control", "private, no-store")
	h.Set("Content-Type", "application/json")
	status := gatewayStatus(err)
	var plx *plxerr.Error
	if !errors.As(err, &plx) || status >= http.StatusInternalServerError {
		h.Del("Retry-After")
		w.WriteHeader(http.StatusServiceUnavailable)
		_ = json.NewEncoder(w).Encode(map[string]string{"code": plxerr.InternalServerError.String(), "reason": "INTERNAL_SERVER_ERROR"})
		return
	}
	if status == http.StatusTooManyRequests && h.Get("Retry-After") == "" {
		h.Set("Retry-After", "60")
	}
	w.WriteHeader(status)
	_ = json.NewEncoder(w).Encode(map[string]string{"code": plx.Code.String(), "reason": string(plx.Reason()), "message": plx.Message})
}
