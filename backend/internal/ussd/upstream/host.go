// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package upstream

import (
	"bytes"
	"context"
	"encoding/json"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/delegate"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
)

var (
	_ textrt.ConfigHost = (*Host)(nil)
	_ session.InApp     = (*Host)(nil)
)

// The details with which the text runtime reads a function's own error.
const (
	detailCode       = "code"
	detailMessageKey = "messageKey"
)

// session is the part of a message that says for whom it is.
func (h *Host) session(ctx context.Context) (*runtimepb.Session, error) {
	out := &runtimepb.Session{AppId: h.s.AppID, EnvironmentId: h.s.EnvironmentID, Channel: h.s.Channel}
	if h.s.Evidence == nil {
		return out, nil
	}
	e, err := h.s.Evidence(ctx)
	if err != nil {
		return nil, err
	}
	out.UserToken, out.Factors, out.SimUnknown, out.ExceptionId = e.Token.Reveal(), e.Factors, e.SIMUnknown, e.ExceptionID
	return out, nil
}

// proving has the transport prove a call of a procedure for the session.
func (h *Host) proving(ctx context.Context, procedure string) context.Context {
	return context.WithValue(ctx, provenKey{}, proven{procedure: procedure, session: h.s.ID})
}

// Call sends the request of a data source through the secure gateway (CHN-019).
func (h *Host) Call(ctx context.Context, c textrt.Call) (textrt.Response, error) {
	s, err := h.session(ctx)
	if err != nil {
		return textrt.Response{}, err
	}
	m := &runtimepb.CallRequest{
		Session: s, Upstream: c.DataSource, Operation: c.Operation, Plugin: c.Plugin,
		Method: c.Method, Path: c.Path, Headers: c.Header, Body: c.Body, IdempotencyKey: c.IdempotencyKey,
	}
	if c.Approval != nil {
		if m.Approval, err = approvalOf(*c.Approval); err != nil {
			return textrt.Response{}, err
		}
	}
	res, err := h.c.gateway.Call(h.proving(ctx, runtimepbconnect.RuntimeGatewayServiceCallProcedure), connect.NewRequest(m))
	if err != nil {
		return textrt.Response{}, failure(ctx, err)
	}
	if most := h.s.Limits.Get(limits.GatewayResponseBytes); int64(len(res.Msg.GetBody())) > most {
		return textrt.Response{}, plxerr.New(plxerr.GatewayUpstreamFailed, "the response of upstream %s is larger than %s allows, which is %d", c.DataSource, limits.GatewayResponseBytes, most)
	}
	return textrt.Response{Status: int(res.Msg.GetStatus()), Header: res.Msg.GetHeaders(), Body: res.Msg.GetBody()}, nil
}

// approvalOf reads the institution's statement out of an approval, whose
// Signature is a delegate.WireApproval as JSON (USSD-027).
func approvalOf(a textrt.Approval) (*runtimepb.Approval, error) {
	var w delegate.WireApproval
	if err := json.Unmarshal(a.Signature, &w); err != nil || a.ChallengeID == "" {
		return nil, plxerr.New(plxerr.USSDApprovalInvalid, "the approval of the transaction is not one of the institution")
	}
	return &runtimepb.Approval{ChallengeId: a.ChallengeID, Signature: w.Signature, KeyId: w.KeyID, SignedAt: w.SignedAt, Shown: a.Shown}, nil
}

// Challenge opens the challenge of a transaction, which the institution
// approves together with the PIN (USSD-027).
//
// The gateway answers with the summary it will check the approval against. When
// that is not what the person was shown, because the server holds a value of the
// transaction that a text channel cannot show, nothing can be approved.
func (h *Host) Challenge(ctx context.Context, t textrt.Transaction) (string, error) {
	id, _, err := h.ContentChallenge(ctx, t)
	return id, err
}

// ContentChallenge is Challenge with the challenge itself, which the page of a
// content is bound to (USSD-021).
func (h *Host) ContentChallenge(ctx context.Context, t textrt.Transaction) (string, []byte, error) {
	s, err := h.session(ctx)
	if err != nil {
		return "", nil, err
	}
	res, err := h.c.gateway.CreateChallenge(h.proving(ctx, runtimepbconnect.RuntimeGatewayServiceCreateChallengeProcedure),
		connect.NewRequest(&runtimepb.CreateChallengeRequest{Session: s, Upstream: t.DataSource, Operation: t.Operation, Summary: t.Summary}))
	if err != nil {
		return "", nil, failure(ctx, err)
	}
	if !bytes.Equal(res.Msg.GetSummary(), t.Summary) {
		return "", nil, plxerr.New(plxerr.USSDApprovalInvalid, "the server holds values of the transaction that the person was not shown")
	}
	return res.Msg.GetChallengeId(), res.Msg.GetChallenge(), nil
}

// Approved asks the api role whether the person has approved the transaction in
// the registered app, which uses the approval up; when they have not, it waits for
// them there (USSD-028). It makes the Host a session.InApp.
//
// Nobody can approve in the app what is no transaction, or of a person nobody
// knows, so the answer is no without a call.
func (h *Host) Approved(ctx context.Context, a session.Action) (bool, error) {
	if a.DataSource == "" || a.Operation == "" || len(a.Summary) == 0 {
		return false, nil
	}
	s, err := h.session(ctx)
	if err != nil {
		return false, err
	}
	if s.GetUserToken() == "" && a.UserID == "" {
		return false, nil
	}
	res, err := h.c.functions.RequestApproval(h.proving(ctx, runtimepbconnect.RuntimeGatewayServiceRequestApprovalProcedure),
		connect.NewRequest(&runtimepb.RequestApprovalRequest{Session: s, Upstream: a.DataSource, Operation: a.Operation, Summary: a.Summary, UserId: a.UserID}))
	if err != nil {
		return false, failure(ctx, err)
	}
	return res.Msg.GetApproved(), nil
}

// ReadConfig reads a live configuration value of the environment, as the server
// has it now (DAT-090). It makes the Host a textrt.ConfigHost.
//
// Nothing of it is kept: a device holds the values it was given and has to
// refresh them, while a session asks for each and so never reads an old one.
func (h *Host) ReadConfig(ctx context.Context, key string) (textrt.ConfigValue, error) {
	s, err := h.session(ctx)
	if err != nil {
		return textrt.ConfigValue{}, err
	}
	res, err := h.c.gateway.ReadConfig(h.proving(ctx, runtimepbconnect.RuntimeGatewayServiceReadConfigProcedure),
		connect.NewRequest(&runtimepb.ReadConfigRequest{Session: s, Key: key}))
	if err != nil {
		return textrt.ConfigValue{}, failure(ctx, err)
	}
	return textrt.ConfigValue{Type: res.Msg.GetType(), Value: res.Msg.GetValue()}, nil
}

// Invoke runs a function and returns its output as JSON (CHN-025). An error the
// function declares is FunctionBusinessError with its own code and message key;
// its parameters stay behind, because they may hold what the person entered.
func (h *Host) Invoke(ctx context.Context, i textrt.Invocation) (json.RawMessage, error) {
	s, err := h.session(ctx)
	if err != nil {
		return nil, err
	}
	res, err := h.c.functions.Invoke(h.proving(ctx, runtimepbconnect.RuntimeGatewayServiceInvokeProcedure),
		connect.NewRequest(&runtimepb.InvokeRequest{
			Session: s, Function: i.Function, Version: i.Version, Input: i.Input, IdempotencyKey: i.IdempotencyKey,
		}))
	if err != nil {
		return nil, failure(ctx, err)
	}
	if b := res.Msg.GetBusinessError(); b != nil {
		return nil, &plxerr.Error{
			Code: plxerr.FunctionBusinessError, Message: "the function answered with an error of its own",
			Details: map[string]string{detailCode: b.GetCode(), detailMessageKey: b.GetMessageKey()},
		}
	}
	return res.Msg.GetOutput(), nil
}
