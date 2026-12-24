// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"
	"time"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/textmeter"
	"github.com/nightCode42/plux3/backend/internal/ussd/telemetry"
)

// UssdTelemetry serves the metering and test numbers of UssdService (CHN-030,
// USSD-038).
type UssdTelemetry struct {
	Usage   *textmeter.Postgres
	Numbers *telemetry.Numbers
	// PageSize is the most rows or events of one answer (api.pageSize).
	PageSize int
}

func (s Ussd) telemetry() (*UssdTelemetry, error) {
	if s.h.UssdTelemetry == nil {
		return nil, connect.NewError(connect.CodeUnimplemented, nil)
	}
	return s.h.UssdTelemetry, nil
}

// GetUssdUsage returns what was metered.
func (s Ussd) GetUssdUsage(ctx context.Context, req *connect.Request[pluxv1.GetUssdUsageRequest]) (*connect.Response[pluxv1.GetUssdUsageResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.GetUssdUsageResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), req.Msg.GetOrgId())
		if err != nil {
			return nil, err
		}
		t, err := s.telemetry()
		if err != nil {
			return nil, err
		}
		var days [2]time.Time
		for i, d := range []string{req.Msg.GetFrom(), req.Msg.GetTo()} {
			if days[i], err = time.Parse(time.DateOnly, d); err != nil {
				return nil, plxerr.New(plxerr.InvalidFormat, "the days are given as YYYY-MM-DD")
			}
		}
		rows, err := t.Usage.Usage(ctx, p, req.Msg.GetAppId(), days[0], days[1], t.PageSize)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.GetUssdUsageResponse{}
		for _, r := range rows {
			out.Usage = append(out.Usage, &pluxv1.UssdUsage{
				AppId: r.App, Environment: r.Environment, Channel: r.Channel, Day: r.Day.Format(time.DateOnly),
				Sessions: r.Sessions, Screens: r.Screens, Pushes: r.Pushes, SmsSegments: r.Segments,
			})
		}
		return out, nil
	})
}

func testNumberProto(n telemetry.TestNumber) *pluxv1.UssdTestNumber {
	return &pluxv1.UssdTestNumber{Id: n.ID, Label: n.Label, ExpiresAt: ts(n.ExpiresAt)}
}

// AllowUssdTestNumber allowlists a number for the dev tools.
func (s Ussd) AllowUssdTestNumber(ctx context.Context, req *connect.Request[pluxv1.AllowUssdTestNumberRequest]) (*connect.Response[pluxv1.AllowUssdTestNumberResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.AllowUssdTestNumberResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		t, err := s.telemetry()
		if err != nil {
			return nil, err
		}
		m := req.Msg
		n, err := t.Numbers.Allow(ctx, p, m.GetAppId(), m.GetEnvironment(), m.GetNumber(), m.GetLabel(), time.Duration(m.GetTtlSeconds())*time.Second)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.AllowUssdTestNumberResponse{TestNumber: testNumberProto(n)}, nil
	})
}

// ListUssdTestNumbers returns the numbers allowlisted now.
func (s Ussd) ListUssdTestNumbers(ctx context.Context, req *connect.Request[pluxv1.ListUssdTestNumbersRequest]) (*connect.Response[pluxv1.ListUssdTestNumbersResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.ListUssdTestNumbersResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		t, err := s.telemetry()
		if err != nil {
			return nil, err
		}
		list, err := t.Numbers.List(ctx, p, req.Msg.GetAppId(), req.Msg.GetEnvironment())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.ListUssdTestNumbersResponse{}
		for _, n := range list {
			out.TestNumbers = append(out.TestNumbers, testNumberProto(n))
		}
		return out, nil
	})
}

// RemoveUssdTestNumber takes a number off the allowlist.
func (s Ussd) RemoveUssdTestNumber(ctx context.Context, req *connect.Request[pluxv1.RemoveUssdTestNumberRequest]) (*connect.Response[pluxv1.RemoveUssdTestNumberResponse], error) {
	return mutate(ctx, s.h, req, func(ctx context.Context) (*pluxv1.RemoveUssdTestNumberResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		t, err := s.telemetry()
		if err != nil {
			return nil, err
		}
		if err := t.Numbers.Remove(ctx, p, req.Msg.GetAppId(), req.Msg.GetEnvironment(), req.Msg.GetId()); err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.RemoveUssdTestNumberResponse{}, nil
	})
}

// ReadUssdDebugEvents returns the dev events after a sequence.
func (s Ussd) ReadUssdDebugEvents(ctx context.Context, req *connect.Request[pluxv1.ReadUssdDebugEventsRequest]) (*connect.Response[pluxv1.ReadUssdDebugEventsResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.ReadUssdDebugEventsResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		t, err := s.telemetry()
		if err != nil {
			return nil, err
		}
		events, err := t.Numbers.Read(ctx, p, req.Msg.GetAppId(), req.Msg.GetEnvironment(), req.Msg.GetAfter(), t.PageSize)
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		return &pluxv1.ReadUssdDebugEventsResponse{Events: events}, nil
	})
}
