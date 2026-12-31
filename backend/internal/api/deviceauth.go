// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"
	"net/http"
	"net/netip"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/devtoken"
	"github.com/nightCode42/plux3/backend/internal/dpop"
	"github.com/nightCode42/plux3/backend/internal/observability"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// DeviceProcedures are the procedures a device calls with its access
// token and a DPoP proof bound to it (SEC-021).
var DeviceProcedures = map[string]bool{
	pluxv1connect.ManifestServiceGetManifestProcedure:   true,
	pluxv1connect.DeviceServiceReportInstalledProcedure: true,
	pluxv1connect.TelemetryServiceIngestEventsProcedure: true,
	// A consented structural session replay (ANL-050, ADR-0101).
	pluxv1connect.ReplayServiceIngestReplayProcedure:  true,
	pluxv1connect.ManifestServiceGetRootKeysProcedure: true,
	// The signed control document and the push token (SYN-060).
	pluxv1connect.ManifestServiceGetSignedControlProcedure: true,
	pluxv1connect.DeviceServiceRegisterPushTokenProcedure:  true,
	pluxv1connect.DeviceServiceClearPushTokenProcedure:     true,
	// The gateway's procedures: a device calls its upstreams, confirms a
	// transaction and exchanges its user's token with an access token and
	// a proof like any other call (SEC-030, SEC-026, SEC-027).
	pluxv1connect.GatewayServiceCallProcedure:                   true,
	pluxv1connect.ScaServiceCreateTransactionChallengeProcedure: true,
	pluxv1connect.TokenServiceExchangeUserTokenProcedure:        true,
	pluxv1connect.DeviceServiceEnrolScaKeyProcedure:             true,
	pluxv1connect.DeviceServiceEnrolRequestKeyProcedure:         true,
	// What a person started on a text channel waits for them in the app; who
	// they are is proven by the user token of the message (USSD-028).
	pluxv1connect.ScaServiceGetAppApprovalProcedure:    true,
	pluxv1connect.ScaServiceAnswerAppApprovalProcedure: true,
	pluxv1connect.ScaServiceEndAppApprovalsProcedure:   true,
	// A device names an SMS template and presents its user's token (CHN-027).
	pluxv1connect.MessagingServiceSendSmsProcedure: true,
	// A device invokes a server function with its token and proof (FN-020).
	pluxv1connect.FunctionServiceInvokeProcedure: true,
	// A device pairs with a dev session using the pairing token and its
	// proof (DEV-002, ADR-0087).
	pluxv1connect.DevSessionServicePairProcedure: true,
	// A paired device renews its socket ticket to reconnect (DEV-021).
	pluxv1connect.DevSessionServiceRenewSocketTicketProcedure: true,
	// The live configuration of the device's environment (DAT-094).
	pluxv1connect.ConfigServiceGetLiveConfigProcedure: true,
}

// DeviceProofOnly are the procedures a device calls with a DPoP proof
// alone: it has no valid access token yet, or must not need one. They
// authenticate the key; the handler checks that the key is the named
// device's (SEC-025).
var DeviceProofOnly = map[string]bool{
	pluxv1connect.TokenServiceRefreshDeviceTokenProcedure: true,
	pluxv1connect.DeviceServiceReattestDeviceProcedure:    true,
	// A phone claims and completes its sign-in with the proof of the key
	// its token will be bound to (ADR-0104).
	pluxv1connect.DevPhoneServiceClaimPhoneSignInProcedure:    true,
	pluxv1connect.DevPhoneServiceCompletePhoneSignInProcedure: true,
}

// PhoneProcedures are the procedures a phone signed in to the Plux Dev app
// calls with its phone token (`Authorization: DPoP`) and a proof of the key
// the token is bound to (ADR-0104). A phone token is accepted nowhere else.
var PhoneProcedures = map[string]bool{
	pluxv1connect.DevPhoneServiceListPhoneAppsProcedure: true,
	pluxv1connect.DevPhoneServiceRequestJoinProcedure:   true,
	pluxv1connect.DevPhoneServiceCompleteJoinProcedure:  true,
	pluxv1connect.DevPhoneServiceSignOutPhoneProcedure:  true,
}

// PhoneAuthenticator resolves a phone token (auth.Service).
type PhoneAuthenticator interface {
	AuthenticatePhoneToken(ctx context.Context, secret string) (auth.Identity, auth.PhoneKey, error)
}

// PhoneCaller is the phone of a call made with a phone token.
type PhoneCaller struct {
	// Name is the name the phone signed in with.
	Name string
}

// phoneCallerKey carries the PhoneCaller of a phone call.
type phoneCallerKey struct{}

// PhoneFrom returns the phone of a call made with a phone token.
func PhoneFrom(ctx context.Context) (PhoneCaller, bool) {
	c, ok := ctx.Value(phoneCallerKey{}).(PhoneCaller)
	return c, ok
}

// DevicePublic are the device procedures that take no credential: each
// authenticates by what it carries, or, for the two of the secret-based
// registration that P6 retired, is refused.
var DevicePublic = map[string]bool{
	pluxv1connect.DeviceServiceRegisterDeviceProcedure:              true,
	pluxv1connect.TokenServiceIssueDeviceTokenProcedure:             true,
	pluxv1connect.DeviceServiceCreateRegistrationChallengeProcedure: true,
	pluxv1connect.DeviceServiceRegisterAttestedDeviceProcedure:      true,
}

const (
	// nonceHeader carries the server's current DPoP nonce (SEC-024).
	nonceHeader = "DPoP-Nonce"
	// challengeHeader carries the authentication challenge of a refusal
	// (RFC 9449 section 7).
	challengeHeader = "WWW-Authenticate"
	// proofHeader carries the DPoP proof.
	proofHeader = "DPoP"
	// proofMethod is the HTTP method of every Connect call.
	proofMethod = "POST"
	// replayMargin is added to the replay memory beyond the proof's window.
	replayMargin = time.Minute
)

// deviceKey carries an authenticated device in a context.
type deviceKey struct{}

// proofKey carries the verified proof of a proof-only call.
type proofKey struct{}

// proofIDKey carries the identifier of the DPoP proof of a call with an
// access token.
type proofIDKey struct{}

// proofKeyKey carries the thumbprint of the DPoP key of a call with an
// access token.
type proofKeyKey struct{}

// DeviceKeyFrom returns the JWK thumbprint of the DPoP key that signed the
// verified proof of a device call made with an access token; the token is
// bound to the same key (SEC-021).
func DeviceKeyFrom(ctx context.Context) (string, bool) {
	jkt, ok := ctx.Value(proofKeyKey{}).(string)
	return jkt, ok && jkt != ""
}

// ProofIDFrom returns the jti of the verified DPoP proof of a device call.
// The replay check has made it single-use, which is what binds the
// platform evidence of a function invocation to this request (FN-020).
func ProofIDFrom(ctx context.Context) (string, bool) {
	id, ok := ctx.Value(proofIDKey{}).(string)
	return id, ok && id != ""
}

// DeviceFrom returns the authenticated device, when there is one.
func DeviceFrom(ctx context.Context) (device.Identity, bool) {
	d, ok := ctx.Value(deviceKey{}).(device.Identity)
	return d, ok
}

// DeviceProof is the verified DPoP proof of a proof-only call.
type DeviceProof struct {
	// JKT is the thumbprint of the key that signed the proof.
	JKT string
	// Raw is the proof as sent, which an App Attest assertion signs.
	Raw string
}

// ProofFrom returns the verified proof of a proof-only call.
func ProofFrom(ctx context.Context) (DeviceProof, bool) {
	p, ok := ctx.Value(proofKey{}).(DeviceProof)
	return p, ok
}

// DeviceAuth is what DeviceAuthentication needs.
type DeviceAuth struct {
	// Devices answers the questions about devices: environments and
	// revocations.
	Devices *device.Service
	// Tokens verifies access tokens.
	Tokens *devtoken.Verifier
	// Proofs verifies proofs; its Nonces must be set, so that a proof
	// without a current server nonce is refused.
	Proofs *dpop.Verifier
	// Nonces issues the nonce every device response carries.
	Nonces *dpop.Nonces
	// Replay refuses a proof that was used before.
	Replay *dpop.Replay
	// BaseURL is the externally reachable base URL, which the htu claim
	// of every proof names with the procedure's path.
	BaseURL string
	// Window is how far a proof's iat may differ from the clock, and
	// FallbackWindow the narrower window that applies while the replay
	// cache runs degraded (SEC-023).
	Window, FallbackWindow time.Duration
	// Windows, when set, returns the windows of the environment a token
	// names, which an operator may have tightened (SEC-182); Window and
	// FallbackWindow apply to calls without a token, and when it is nil.
	Windows func(ctx context.Context, appID, environmentID string) (window, fallback time.Duration, err error)
	// ReplayPolicy, when set, returns what the replay check does when the
	// shared cache fails for the environment a token names: that
	// environment's replayCacheFallback setting (SEC-023). Replay's own
	// policy applies to calls without a token, and when it is nil.
	ReplayPolicy func(ctx context.Context, appID, environmentID string) (dpop.Fallback, error)
	// Rejected, when set, hears the reason of every call refused for its
	// DPoP proof, for plux_dpop_rejections_total.
	Rejected func(reason string)
	// Now is the clock; nil uses time.Now.
	Now func() time.Time
	// Limiter and PerDevice rate limit a device on its own allowance
	// (SRV-065).
	Limiter   RateLimiter
	PerDevice int64
	// People authenticates every other call: people and CI.
	People Around
	// Phones resolves the tokens of phones signed in to the Plux Dev app;
	// nil refuses every phone call.
	Phones PhoneAuthenticator
	// Trusted are the proxies whose X-Forwarded-For is believed, for the
	// audit of phone calls.
	Trusted []netip.Prefix
}

// DeviceAuthentication authenticates device calls and hands every other
// call to a.People. A device call carries `Authorization: DPoP <token>`
// and a DPoP header, verified in the order of ADR-0012: the shape of the
// headers, the token, the proof with its nonce, the binding of proof to
// token, replay, and revocation; then the device is rate limited on its
// own allowance. A device token is accepted only by device procedures.
// GetRootKeys accepts either kind of caller: devices and `plux pull` both
// need the keys.
//
// RefreshDeviceToken and ReattestDevice are authenticated by the proof
// alone (DeviceProofOnly): the middleware verifies it, checks replay and
// puts it in the context, and the handler checks that its key is the
// named device's. Every response to a device call, whether it succeeds or
// not, carries the current DPoP-Nonce, and a refusal carries a
// WWW-Authenticate challenge naming what failed (SEC-024).
func DeviceAuthentication(a DeviceAuth) Around {
	return func(ctx context.Context, c Call, next func(context.Context) error) error {
		if DeviceProcedures[c.Procedure] || DeviceProofOnly[c.Procedure] || DevicePublic[c.Procedure] || PhoneProcedures[c.Procedure] {
			c.ResponseHeader.Set(nonceHeader, a.Nonces.Current())
		}
		switch {
		case DevicePublic[c.Procedure]:
			return next(ctx)
		case PhoneProcedures[c.Procedure]:
			return a.phoneCall(ctx, c, next)
		case DeviceProofOnly[c.Procedure]:
			ctx, err := a.authenticateProof(ctx, c)
			if err != nil {
				return a.refuse(ctx, c, err)
			}
			return next(ctx)
		case DeviceProcedures[c.Procedure] && (c.Procedure != pluxv1connect.ManifestServiceGetRootKeysProcedure || usesDPoP(c.Header)):
			return a.deviceCall(ctx, c, next)
		case usesDPoP(c.Header):
			return refusedFor(ctx, plxerr.New(plxerr.PermissionDenied, "a device token cannot call %s", c.Procedure))
		default:
			return a.People(ctx, c, next)
		}
	}
}

// deviceCall authenticates a call made with an access token and runs it.
func (a DeviceAuth) deviceCall(ctx context.Context, c Call, next func(context.Context) error) error {
	d, proof, err := a.authenticate(ctx, c)
	if err != nil {
		return a.refuse(ctx, c, err)
	}
	if a.Limiter.Count != nil {
		retry, err := a.Limiter.Allow(ctx, "rate:device:"+d.DeviceID, a.PerDevice)
		if err != nil {
			if retry > 0 {
				c.ResponseHeader.Set("Retry-After", retryAfterHeader(retry))
			}
			return err
		}
	}
	// A verified device is counted against its own allowance, not its address's (ADR-0114).
	markVerified(ctx)
	ctx = context.WithValue(ctx, proofIDKey{}, proof.JTI)
	ctx = context.WithValue(ctx, proofKeyKey{}, proof.JKT)
	return next(context.WithValue(ctx, deviceKey{}, d))
}

// phoneCall authenticates a call made with a phone token and runs it as
// the phone's person: the token, then the proof against the key the token
// is bound to with its nonce, then replay (ADR-0104, SEC-021). The phone is
// rate limited on its own allowance, as a device is.
func (a DeviceAuth) phoneCall(ctx context.Context, c Call, next func(context.Context) error) error {
	if a.Phones == nil {
		return a.refuse(ctx, c, plxerr.New(plxerr.AuthenticationRequired, "this server signs no phones in"))
	}
	ctx = audit.WithRequest(ctx, audit.Request{
		SourceIP:  ClientAddress(c.PeerAddress, c.Header, a.Trusted),
		UserAgent: truncate(c.Header.Get("User-Agent"), 512),
		RequestID: observability.RequestID(ctx),
	})
	token, err := dpopToken(c.Header)
	if err != nil {
		return a.refuse(ctx, c, err)
	}
	rawProof, err := proofOf(c.Header)
	if err != nil {
		return a.refuse(ctx, c, err)
	}
	id, key, err := a.Phones.AuthenticatePhoneToken(ctx, token)
	if err != nil {
		return a.refuse(ctx, c, err)
	}
	proof, err := a.Proofs.Verify(rawProof, dpop.Expect{Method: proofMethod, URL: a.url(c.Procedure), AccessToken: token, JKT: key.JKT, Window: a.Window})
	if err != nil {
		return a.refuse(ctx, c, err)
	}
	if err := a.checkReplay(ctx, a.Replay.Policy(), proof, a.Window, a.FallbackWindow); err != nil {
		return a.refuse(ctx, c, err)
	}
	if a.Limiter.Count != nil {
		retry, err := a.Limiter.Allow(ctx, "rate:phone:"+id.ID, a.PerDevice)
		if err != nil {
			if retry > 0 {
				c.ResponseHeader.Set("Retry-After", retryAfterHeader(retry))
			}
			return err
		}
	}
	// A verified phone is counted against its own allowance, not its address's (ADR-0114).
	markVerified(ctx)
	ctx = context.WithValue(ctx, proofKeyKey{}, proof.JKT)
	ctx = context.WithValue(ctx, phoneCallerKey{}, PhoneCaller{Name: key.Name})
	return next(WithIdentity(ctx, id))
}

// authenticate checks the token and the proof of a device call.
func (a DeviceAuth) authenticate(ctx context.Context, c Call) (device.Identity, dpop.Proof, error) {
	return a.authenticateWith(ctx, c.Header, proofMethod, a.url(c.Procedure))
}

// url is the htu of a proof for a path of this server.
func (a DeviceAuth) url(path string) string {
	return strings.TrimSuffix(a.BaseURL, "/") + path
}

// AuthenticateRequest authenticates an HTTP request that is not a Connect
// call, such as the gateway's streaming route: the same token, the same
// proof, nonce, binding, replay and revocation checks, with the request's
// own method and path as htm and htu. Like a Connect call, the response
// carries the current DPoP nonce, and a refusal carries the challenge that
// names what failed (SEC-021, SEC-024). The device's own rate is the
// caller's to apply.
func (a DeviceAuth) AuthenticateRequest(ctx context.Context, w http.ResponseWriter, r *http.Request) (device.Identity, error) {
	d, _, err := a.authenticateRequest(ctx, w, r)
	return d, err
}

// authenticateRequest is AuthenticateRequest with the verified proof, whose
// key a dev session's pairing is checked against.
func (a DeviceAuth) authenticateRequest(ctx context.Context, w http.ResponseWriter, r *http.Request) (device.Identity, dpop.Proof, error) {
	w.Header().Set(nonceHeader, a.Nonces.Current())
	d, proof, err := a.authenticateWith(ctx, r.Header, r.Method, a.url(r.URL.EscapedPath()))
	if err != nil {
		return device.Identity{}, dpop.Proof{}, a.refuse(ctx, Call{ResponseHeader: w.Header()}, err)
	}
	return d, proof, nil
}

// AuthenticateProofRequest checks the DPoP proof of an HTTP request that
// carries no token, the dev socket's upgrade (ADR-0087): the request's own
// method and URL are htm and htu, the proof needs the current server nonce
// and is single-use like a device call's, and the device's rate applies
// (SEC-021). The response carries the current nonce, and a refusal the
// challenge that names what failed. It returns the thumbprint of the
// proof's key.
func (a DeviceAuth) AuthenticateProofRequest(ctx context.Context, w http.ResponseWriter, r *http.Request) (string, error) {
	w.Header().Set(nonceHeader, a.Nonces.Current())
	c := Call{Header: r.Header, ResponseHeader: w.Header(), Procedure: r.URL.EscapedPath()}
	rawProof, err := proofOf(r.Header)
	if err != nil {
		return "", a.refuse(ctx, c, err)
	}
	proof, err := a.Proofs.Verify(rawProof, dpop.Expect{Method: r.Method, URL: a.url(r.URL.EscapedPath()), Window: a.Window})
	if err != nil {
		return "", a.refuse(ctx, c, err)
	}
	if err := a.checkReplay(ctx, a.Replay.Policy(), proof, a.Window, a.FallbackWindow); err != nil {
		return "", a.refuse(ctx, c, err)
	}
	if a.Limiter.Count != nil {
		if _, err := a.Limiter.Allow(ctx, "rate:device:"+proof.JKT, a.PerDevice); err != nil {
			return "", err
		}
	}
	return proof.JKT, nil
}

// authenticateWith checks the token and the proof of a request made with
// the method to the URL, and returns the verified proof with the device.
func (a DeviceAuth) authenticateWith(ctx context.Context, h http.Header, method, url string) (device.Identity, dpop.Proof, error) {
	token, err := dpopToken(h)
	if err != nil {
		return device.Identity{}, dpop.Proof{}, err
	}
	rawProof, err := proofOf(h)
	if err != nil {
		return device.Identity{}, dpop.Proof{}, err
	}
	claims, err := a.Tokens.VerifyFor(ctx, token, a.production)
	if err != nil {
		return device.Identity{}, dpop.Proof{}, err //nolint:wrapcheck // a domain error
	}
	if claims.JKT == "" {
		return device.Identity{}, dpop.Proof{}, plxerr.New(plxerr.TokenBindingMismatch, "access token is not bound to a device key")
	}
	// The proof's key is checked against the token's binding before
	// anything else in the proof is trusted (ADR-0012).
	window, fallback := a.Window, a.FallbackWindow
	if a.Windows != nil {
		if window, fallback, err = a.Windows(ctx, claims.AppID, claims.Environment); err != nil {
			return device.Identity{}, dpop.Proof{}, err
		}
	}
	expect := dpop.Expect{Method: method, URL: url, AccessToken: token, Window: window}
	expect.JKT = claims.JKT
	proof, err := a.Proofs.Verify(rawProof, expect)
	if err != nil {
		return device.Identity{}, dpop.Proof{}, err //nolint:wrapcheck // a domain error
	}
	policy := a.Replay.Policy()
	if a.ReplayPolicy != nil {
		if policy, err = a.ReplayPolicy(ctx, claims.AppID, claims.Environment); err != nil {
			return device.Identity{}, dpop.Proof{}, err
		}
	}
	if err := a.checkReplay(ctx, policy, proof, window, fallback); err != nil {
		return device.Identity{}, dpop.Proof{}, err
	}
	revoked, err := a.Devices.IsRevoked(ctx, claims.JKT)
	if err != nil {
		return device.Identity{}, dpop.Proof{}, err //nolint:wrapcheck // a domain error
	}
	if revoked {
		return device.Identity{}, dpop.Proof{}, plxerr.New(plxerr.DeviceRevoked, "the device was revoked")
	}
	return device.Identity{
		DeviceID: claims.DeviceID, OrganizationID: claims.OrganizationID, AppID: claims.AppID,
		EnvironmentID: claims.Environment, HostBuild: claims.HostBuild, Assurance: claims.Assurance,
	}, proof, nil
}

// authenticateProof checks the proof of a call that carries no token and
// puts it in the context.
func (a DeviceAuth) authenticateProof(ctx context.Context, c Call) (context.Context, error) {
	rawProof, err := proofOf(c.Header)
	if err != nil {
		return ctx, err
	}
	proof, err := a.Proofs.Verify(rawProof, dpop.Expect{Method: proofMethod, URL: a.url(c.Procedure), Window: a.Window})
	if err != nil {
		return ctx, err //nolint:wrapcheck // a domain error
	}
	if err := a.checkReplay(ctx, a.Replay.Policy(), proof, a.Window, a.FallbackWindow); err != nil {
		return ctx, err
	}
	if a.Limiter.Count != nil {
		retry, err := a.Limiter.Allow(ctx, "rate:device:"+proof.JKT, a.PerDevice)
		if err != nil {
			if retry > 0 {
				c.ResponseHeader.Set("Retry-After", retryAfterHeader(retry))
			}
			return ctx, err
		}
	}
	return context.WithValue(ctx, proofKey{}, DeviceProof{JKT: proof.JKT, Raw: rawProof}), nil
}

// checkReplay refuses a proof that was used before. The proof is
// remembered for as long as it could be accepted: it may be dated a
// window ahead, and stays acceptable a window past its date. While the
// shared cache is down the narrower fallback window applies (SEC-023).
func (a DeviceAuth) checkReplay(ctx context.Context, policy dpop.Fallback, p dpop.Proof, window, fallback time.Duration) error {
	degraded, err := a.Replay.CheckWith(ctx, policy, p.JKT, p.JTI, 2*window+replayMargin)
	if err != nil {
		return err //nolint:wrapcheck // a domain error
	}
	if degraded && a.distance(p.IssuedAt) > fallback {
		return plxerr.New(plxerr.DPoPProofInvalid, "dpop proof is outside the window that applies while the replay cache is degraded")
	}
	return nil
}

// distance is how far a time is from the clock, in either direction.
func (a DeviceAuth) distance(t time.Time) time.Duration {
	now := time.Now
	if a.Now != nil {
		now = a.Now
	}
	return max(now().Sub(t), t.Sub(now()))
}

// production says whether the environment a token names is a production
// one; an environment that does not exist makes the token invalid.
func (a DeviceAuth) production(ctx context.Context, environment string) (bool, error) {
	production, err := a.Devices.EnvironmentIsProduction(ctx, environment)
	if code, _ := plxerr.CodeOf(err); code == plxerr.ResourceNotFound {
		return false, plxerr.New(plxerr.AccessTokenInvalid, "access token failed check %q", "env")
	}
	return production, err //nolint:wrapcheck // a domain error
}

// usesDPoP reports whether a call presents its credential with the DPoP
// scheme, the scheme of device tokens.
func usesDPoP(h http.Header) bool {
	scheme, _, _ := strings.Cut(h.Get("Authorization"), " ")
	return strings.EqualFold(scheme, "DPoP")
}

// dpopToken returns the access token of an `Authorization: DPoP <token>`
// header. A missing header, another scheme (a Bearer token is never
// accepted from a device) and a malformed value are refused apart.
func dpopToken(h http.Header) (string, error) {
	values := h.Values("Authorization")
	switch {
	case len(values) == 0:
		return "", plxerr.New(plxerr.AuthenticationRequired, "this call needs a device token")
	case len(values) > 1 || !usesDPoP(h):
		return "", plxerr.New(plxerr.AccessTokenInvalid, "access token failed check %q", "scheme")
	}
	_, token, _ := strings.Cut(values[0], " ")
	if token == "" || strings.ContainsAny(token, " \t") {
		return "", plxerr.New(plxerr.AccessTokenInvalid, "access token failed check %q", "format")
	}
	return token, nil
}

// proofOf returns the one DPoP proof of a call.
func proofOf(h http.Header) (string, error) {
	values := h.Values(proofHeader)
	switch {
	case len(values) == 0:
		return "", plxerr.New(plxerr.DPoPProofInvalid, "dpop proof failed check %q", "missing")
	case len(values) > 1:
		return "", plxerr.New(plxerr.DPoPProofInvalid, "dpop proof failed check %q", "single")
	}
	return values[0], nil
}

// dpopRejection names the reason, as plux_dpop_rejections_total labels it,
// of each refusal that is about the DPoP proof.
var dpopRejection = map[plxerr.Code]string{
	plxerr.DPoPNonceRequired:      observability.DPoPNonceRequired,
	plxerr.DPoPProofInvalid:       observability.DPoPProofInvalid,
	plxerr.DPoPReplay:             observability.DPoPReplay,
	plxerr.TokenBindingMismatch:   observability.DPoPBindingMismatch,
	plxerr.ReplayCacheUnavailable: observability.DPoPReplayCacheUnavailable,
}

// refuse sets the challenge that names why a device call was refused and
// returns the error.
func (a DeviceAuth) refuse(ctx context.Context, c Call, err error) error {
	code, _ := plxerr.CodeOf(err)
	if reason, ok := dpopRejection[code]; ok && a.Rejected != nil {
		a.Rejected(reason)
	}
	switch code {
	case plxerr.DPoPNonceRequired:
		c.ResponseHeader.Set(challengeHeader, `DPoP error="use_dpop_nonce"`)
	case plxerr.DPoPProofInvalid, plxerr.DPoPReplay, plxerr.TokenBindingMismatch:
		c.ResponseHeader.Set(challengeHeader, `DPoP error="invalid_dpop_proof"`)
	case plxerr.AccessTokenInvalid, plxerr.DeviceRevoked:
		c.ResponseHeader.Set(challengeHeader, `DPoP error="invalid_token"`)
	case plxerr.AuthenticationRequired:
		c.ResponseHeader.Set(challengeHeader, "DPoP")
	}
	return refusedFor(ctx, err)
}

// deviceOf returns the authenticated device.
func deviceOf(ctx context.Context) (device.Identity, error) {
	d, ok := DeviceFrom(ctx)
	if !ok {
		return device.Identity{}, plxerr.New(plxerr.AuthenticationRequired, "this call needs a device token")
	}
	return d, nil
}
