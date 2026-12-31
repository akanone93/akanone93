// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package runtimegateway

import (
	"context"
	"crypto/sha256"
	"crypto/x509"
	"errors"
	"math"
	"net/http"
	"strings"

	"connectrpc.com/connect"
	"google.golang.org/protobuf/types/known/timestamppb"

	"github.com/nightCode42/plux3/backend/internal/function"
	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/inapp"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
)

// Registry identifies server runtimes and says what they may speak for;
// runtimes.Service is it.
type Registry interface {
	// AuthenticateBody identifies the runtime that makes a call whose proof
	// covers the message.
	AuthenticateBody(ctx context.Context, runtimeID string, cert *x509.Certificate, proof, procedure string, body [sha256.Size]byte) (runtimes.Runtime, error)
	// Organization returns the organisation of an app the runtime serves.
	Organization(ctx context.Context, rt runtimes.Runtime, appID string) (string, error)
	// CheckBackend refuses an environment that is not the app's, or that does
	// not accept where the runtime keeps its keys.
	CheckBackend(ctx context.Context, rt runtimes.Runtime, organizationID, appID, environmentID string) error
}

// Functions runs functions; function.Invoker is it.
type Functions interface {
	// InvokeServer runs a delegate, with nobody's privileges.
	function.ServerInvoker
	// Invoke runs a function for the person of a session.
	Invoke(ctx context.Context, c function.Caller, call function.Call) (function.Result, error)
}

// Configs holds the configuration of the environments; gateway.ConfigResolver
// is it.
type Configs interface {
	Snapshot(ctx context.Context, organizationID, appID, environmentID string) (*gateway.ConfigSnapshot, error)
}

// Approvals keeps what waits for a person in the registered app; inapp.Service
// is it.
type Approvals interface {
	Approved(ctx context.Context, a inapp.Action) (bool, error)
}

// Options are what a Handler answers with.
type Options struct {
	// Runtimes and Gateway are required.
	Runtimes Registry
	Gateway  *gateway.Gateway
	// Functions is nil in a process that runs none, such as the gateway role:
	// only the api role reaches the function runner.
	Functions Functions
	// Delegates is nil in a process that calls no delegate.
	Delegates Delegates
	// Configs is nil in a process that has no configuration to read.
	Configs Configs
	// Approvals is nil in a process that keeps none, such as the gateway role.
	Approvals Approvals
	// Limits bounds a message; the zero value is the registry's defaults.
	Limits limits.Set
	// Connect are the options of the handler, such as the interceptors that
	// translate domain errors.
	Connect []connect.HandlerOption
}

// Handler serves RuntimeGatewayService. It is safe for concurrent use.
type Handler struct {
	o    Options
	most int64
	path string
	rpc  http.Handler
}

var _ runtimepbconnect.RuntimeGatewayServiceHandler = (*Handler)(nil)

// New returns the handler.
func New(o Options) (*Handler, error) {
	if o.Runtimes == nil || o.Gateway == nil {
		return nil, errors.New("runtimegateway: the registry of runtimes and the gateway are required")
	}
	if o.Limits.IsZero() {
		o.Limits = limits.Defaults()
	}
	h := &Handler{o: o, most: MessageBytes(o.Limits)}
	opts := append([]connect.HandlerOption{connect.WithReadMaxBytes(int(h.most))}, o.Connect...)
	h.path, h.rpc = runtimepbconnect.NewRuntimeGatewayServiceHandler(h, opts...)
	return h, nil
}

// caller identifies the runtime of a call and returns the session it speaks
// for (USSD-022, USSD-031). The session is the one the proof names; a message
// has no place to name another.
func (h *Handler) caller(ctx context.Context, r connect.AnyRequest, s *runtimepb.Session) (gateway.Caller, error) {
	in, _ := ctx.Value(receivedKey{}).(received)
	if in.unread {
		return gateway.Caller{}, plxerr.New(plxerr.LimitExceeded, "the message was not received whole; it is at most %d bytes", h.most)
	}
	rt, err := h.o.Runtimes.AuthenticateBody(ctx, r.Header().Get(runtimeproof.HeaderRuntimeID), in.certificate,
		r.Header().Get(runtimeproof.Header), r.Spec().Procedure, in.hash)
	if err != nil {
		return gateway.Caller{}, err //nolint:wrapcheck // a domain error
	}
	if rt.Session == "" {
		return gateway.Caller{}, plxerr.New(plxerr.ServerRuntimeRefused, "the proof of the call names no session")
	}
	organization, err := h.o.Runtimes.Organization(ctx, rt, s.GetAppId())
	if err != nil {
		return gateway.Caller{}, err //nolint:wrapcheck // a domain error
	}
	if err := h.o.Runtimes.CheckBackend(ctx, rt, organization, s.GetAppId(), s.GetEnvironmentId()); err != nil {
		return gateway.Caller{}, err //nolint:wrapcheck // a domain error
	}
	return gateway.TextCaller(gateway.TextSession{ //nolint:wrapcheck // a domain error
		RuntimeID: rt.ID, ProofThumbprint: rt.ProofKey, OrganizationID: organization,
		AppID: s.GetAppId(), EnvironmentID: s.GetEnvironmentId(), Channel: s.GetChannel(), SessionID: rt.Session,
		UserToken: s.GetUserToken(), Factors: s.GetFactors(), SIMUnknown: s.GetSimUnknown(), ExceptionID: s.GetExceptionId(),
	})
}

// Call forwards one request to a registered upstream (CHN-019, SEC-030).
func (h *Handler) Call(ctx context.Context, req *connect.Request[runtimepb.CallRequest]) (*connect.Response[runtimepb.CallResponse], error) {
	m := req.Msg
	c, err := h.caller(ctx, req, m.GetSession())
	if err != nil {
		return nil, err
	}
	p, err := h.o.Gateway.BeginFor(ctx, c, requestOf(m))
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	body := m.GetBody()
	if len(body) == 0 {
		body = nil
		if p.NeedsBody() {
			body = []byte{}
		}
	}
	plan, err := p.Finish(ctx, body)
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	res, err := h.o.Gateway.Do(ctx, plan)
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	headers := make(map[string]string, len(res.Header))
	for name, values := range res.Header {
		headers[name] = strings.Join(values, ", ")
	}
	return connect.NewResponse(&runtimepb.CallResponse{Status: int32(res.Status), Headers: headers, Body: res.Body}), nil //nolint:gosec // an HTTP status
}

// requestOf is the gateway's request of a message. The idempotency key has a
// field of its own, so that a header cannot replace it (CHN-014).
func requestOf(m *runtimepb.CallRequest) gateway.Request {
	header := http.Header{}
	for name, value := range m.GetHeaders() {
		header.Add(name, value)
	}
	header.Del(headerIdempotencyKey)
	if key := m.GetIdempotencyKey(); key != "" {
		header.Set(headerIdempotencyKey, key)
	}
	r := gateway.Request{
		Upstream: m.GetUpstream(), Operation: m.GetOperation(), Plugin: m.GetPlugin(),
		Method: m.GetMethod(), Target: m.GetPath(), Header: header,
	}
	if a := m.GetApproval(); a != nil {
		r.ChallengeID = a.GetChallengeId()
		r.Approval = &delegate.WireApproval{Signature: a.GetSignature(), KeyID: a.GetKeyId(), SignedAt: a.GetSignedAt()}
		r.Shown = a.GetShown()
	}
	return r
}

const headerIdempotencyKey = "Idempotency-Key"

// CreateChallenge opens the challenge of a transaction (USSD-027).
func (h *Handler) CreateChallenge(ctx context.Context, req *connect.Request[runtimepb.CreateChallengeRequest]) (*connect.Response[runtimepb.CreateChallengeResponse], error) {
	m := req.Msg
	c, err := h.caller(ctx, req, m.GetSession())
	if err != nil {
		return nil, err
	}
	out, err := h.o.Gateway.CreateChallengeFor(ctx, c, m.GetUpstream(), m.GetOperation(), m.GetSummary())
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	return connect.NewResponse(&runtimepb.CreateChallengeResponse{
		ChallengeId: out.ID, ExpiresAt: timestamppb.New(out.ExpiresAt), Summary: out.Summary, Challenge: out.Bytes,
	}), nil
}

// Invoke runs a function for a session (CHN-025).
func (h *Handler) Invoke(ctx context.Context, req *connect.Request[runtimepb.InvokeRequest]) (*connect.Response[runtimepb.InvokeResponse], error) {
	m := req.Msg
	c, err := h.caller(ctx, req, m.GetSession())
	if err != nil {
		return nil, err
	}
	if h.o.Functions == nil {
		return nil, connect.NewError(connect.CodeUnimplemented, errors.New("this server runs no functions"))
	}
	if m.GetVersion() == 0 || m.GetVersion() > math.MaxInt32 {
		return nil, plxerr.New(plxerr.FunctionNotFound, "no such function version")
	}
	res, err := h.o.Functions.Invoke(ctx,
		function.Caller{
			Device: c.Identity(),
			Text:   &function.TextSession{Subject: c.Subject(), Access: h.o.Gateway.ForFunction(c, m.GetFunction())},
		},
		function.Call{
			Function: m.GetFunction(), Version: int32(m.GetVersion()), //nolint:gosec // bounded above
			Input: m.GetInput(), IdempotencyKey: m.GetIdempotencyKey(),
		})
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	if b := res.Business; b != nil {
		return connect.NewResponse(&runtimepb.InvokeResponse{Result: &runtimepb.InvokeResponse_BusinessError{
			BusinessError: &runtimepb.BusinessError{Code: b.Code, MessageKey: b.MessageKey, Params: b.Params},
		}}), nil
	}
	return connect.NewResponse(&runtimepb.InvokeResponse{Result: &runtimepb.InvokeResponse_Output{Output: res.Output}}), nil
}

// RequestApproval says whether the person has approved a transaction in the
// registered app, and has it wait for them there when they have not (USSD-028).
func (h *Handler) RequestApproval(ctx context.Context, req *connect.Request[runtimepb.RequestApprovalRequest]) (*connect.Response[runtimepb.RequestApprovalResponse], error) {
	m := req.Msg
	c, err := h.caller(ctx, req, m.GetSession())
	if err != nil {
		return nil, err
	}
	if h.o.Approvals == nil {
		return nil, connect.NewError(connect.CodeUnimplemented, errors.New("this server keeps no approvals"))
	}
	person, err := h.o.Gateway.Approvable(ctx, c, m.GetUpstream(), m.GetOperation(), m.GetSummary(), m.GetUserId())
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	at := c.Identity()
	ok, err := h.o.Approvals.Approved(ctx, inapp.Action{
		OrganizationID: at.OrganizationID, AppID: at.AppID, EnvironmentID: at.EnvironmentID, Runtime: c.Runtime(),
		Person: person, DataSource: m.GetUpstream(), Operation: m.GetOperation(), Summary: m.GetSummary(),
	})
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	return connect.NewResponse(&runtimepb.RequestApprovalResponse{Approved: ok}), nil
}
