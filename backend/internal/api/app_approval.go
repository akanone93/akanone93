// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"
	"errors"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/inapp"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// approver returns the device of a call and the service that keeps what waits
// for its person.
func (s ScaService) approver(ctx context.Context, deviceID string) (device.Identity, *inapp.Service, error) {
	d, err := deviceOf(ctx)
	if err != nil {
		return d, nil, err
	}
	if deviceID != "" && deviceID != d.DeviceID {
		return d, nil, plxerr.New(plxerr.PermissionDenied, "a device asks for its own approvals only")
	}
	if s.h.InApp == nil {
		return d, nil, connect.NewError(connect.CodeUnimplemented, errors.New("this server keeps no approvals"))
	}
	return d, s.h.InApp, nil
}

// GetAppApproval returns the action that the person signed in on the device
// started on a text channel and has to approve here (USSD-028).
func (s ScaService) GetAppApproval(ctx context.Context, req *connect.Request[pluxv1.GetAppApprovalRequest]) (*connect.Response[pluxv1.GetAppApprovalResponse], error) {
	d, approvals, err := s.approver(ctx, req.Msg.GetDeviceId())
	if err != nil {
		return nil, err
	}
	w, err := approvals.Open(ctx, d, req.Msg.GetUserToken())
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	out := &pluxv1.GetAppApprovalResponse{Asked: w.Asked, UserTokenRequired: w.ProofRequired}
	if r := w.Request; r != nil {
		out.Approval = &pluxv1.AppApproval{
			ApprovalId: r.ID, DataSource: r.DataSource, Operation: r.Operation,
			Challenge: r.Challenge, TransactionSummaryJcs: r.Summary, ExpiresAt: ts(r.ExpiresAt),
		}
	}
	return connect.NewResponse(out), nil
}

// AnswerAppApproval approves or declines that action (USSD-028).
func (s ScaService) AnswerAppApproval(ctx context.Context, req *connect.Request[pluxv1.AnswerAppApprovalRequest]) (*connect.Response[pluxv1.AnswerAppApprovalResponse], error) {
	m := req.Msg
	d, approvals, err := s.approver(ctx, m.GetDeviceId())
	if err != nil {
		return nil, err
	}
	if err := approvals.Answer(ctx, d, m.GetUserToken(), m.GetApprovalId(), m.GetApprove(), m.GetSignature()); err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	return connect.NewResponse(&pluxv1.AnswerAppApprovalResponse{}), nil
}

// EndAppApprovals forgets who is signed in on the device (USSD-028).
func (s ScaService) EndAppApprovals(ctx context.Context, req *connect.Request[pluxv1.EndAppApprovalsRequest]) (*connect.Response[pluxv1.EndAppApprovalsResponse], error) {
	d, approvals, err := s.approver(ctx, req.Msg.GetDeviceId())
	if err != nil {
		return nil, err
	}
	if err := approvals.SignedOut(ctx, d); err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	return connect.NewResponse(&pluxv1.EndAppApprovalsResponse{}), nil
}
