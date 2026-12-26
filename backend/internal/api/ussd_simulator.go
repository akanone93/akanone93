// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api

import (
	"context"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
	"github.com/nightCode42/plux3/backend/internal/ussd/simulator"
	"github.com/nightCode42/plux3/backend/internal/ussd/simulator/preview"
)

// UssdSimulator serves UssdSimulatorService: an app's USSD flows beside the
// canvas (USSD-003, STU-135). Its calls keep no result for a repeat with the
// same idempotency key: a session is in the memory of one process, and what
// a person types stays out of every store.
type UssdSimulator struct{ h *Handlers }

var _ pluxv1connect.UssdSimulatorServiceHandler = UssdSimulator{}

// UssdSimulator returns the UssdSimulatorService handler.
func (h *Handlers) UssdSimulator() UssdSimulator { return UssdSimulator{h: h} }

// SimulateStart dials an app.
func (s UssdSimulator) SimulateStart(ctx context.Context, req *connect.Request[pluxv1.SimulateStartRequest]) (*connect.Response[pluxv1.SimulateStartResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.SimulateStartResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		m := req.Msg
		started, diags, err := s.h.Simulator.Start(ctx, p, preview.Request{
			AppID: m.GetAppId(), EnvironmentID: m.GetEnvironmentId(), Sequence: m.GetReleaseSequence(),
			Profile: m.GetProfile(), Locale: m.GetLocale(), Dial: m.GetDial(),
		})
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		if len(diags) > 0 {
			return &pluxv1.SimulateStartResponse{Diagnostics: diagnosticProtos(diags)}, nil
		}
		out := &pluxv1.SimulateStartResponse{Screen: simulatedScreenProto(started.Screen)}
		if !started.Screen.End {
			out.SessionId, out.ExpiresAt = started.ID, ts(started.Expires)
		}
		return out, nil
	})
}

// SimulateStep answers the last screen.
func (s UssdSimulator) SimulateStep(ctx context.Context, req *connect.Request[pluxv1.SimulateStepRequest]) (*connect.Response[pluxv1.SimulateStepResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.SimulateStepResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		now, expires, err := s.h.Simulator.Step(ctx, p, req.Msg.GetSessionId(), req.Msg.GetReply())
		if err != nil {
			return nil, err //nolint:wrapcheck // a domain error
		}
		out := &pluxv1.SimulateStepResponse{Screen: simulatedScreenProto(now)}
		if !now.End {
			out.ExpiresAt = ts(expires)
		}
		return out, nil
	})
}

// SimulateEnd hangs up.
func (s UssdSimulator) SimulateEnd(ctx context.Context, req *connect.Request[pluxv1.SimulateEndRequest]) (*connect.Response[pluxv1.SimulateEndResponse], error) {
	return read(ctx, func(ctx context.Context) (*pluxv1.SimulateEndResponse, error) {
		p, err := s.h.principal(ctx, req.Header(), "")
		if err != nil {
			return nil, err
		}
		return &pluxv1.SimulateEndResponse{}, s.h.Simulator.End(p, req.Msg.GetSessionId())
	})
}

func simulatedScreenProto(s simulator.Screen) *pluxv1.SimulatedScreen {
	out := &pluxv1.SimulatedScreen{
		Text: s.Text, Kind: simulatedKind(s), Encoding: s.Encoding,
		Characters: int32(s.Characters), CharactersAllowed: int32(s.Allowed), Part: int32(s.Part), More: s.More, //nolint:gosec // bounded by a screen
		BackReply: s.Back, HomeReply: s.Home, PluginKey: s.Place.Plugin, PageKey: s.Place.Page, PageId: s.Place.PageID, Route: s.Place.Route,
		Problems: s.Problems,
	}
	for _, l := range s.LeftOut {
		out.LeftOut = append(out.LeftOut, &pluxv1.SimulatedLeftOut{NodeId: l.NodeID, Element: l.Element, Reason: string(l.Reason), Detail: l.Detail})
	}
	for _, t := range s.Traces {
		out.Traces = append(out.Traces, simulatedTraceProto(t))
	}
	return out
}

func simulatedKind(s simulator.Screen) pluxv1.SimulatedScreenKind {
	if s.End {
		return pluxv1.SimulatedScreenKind_SIMULATED_SCREEN_KIND_END
	}
	switch s.Prompt {
	case screen.PromptChoice:
		return pluxv1.SimulatedScreenKind_SIMULATED_SCREEN_KIND_CHOICE
	case screen.PromptInput:
		return pluxv1.SimulatedScreenKind_SIMULATED_SCREEN_KIND_INPUT
	case screen.PromptSecret:
		return pluxv1.SimulatedScreenKind_SIMULATED_SCREEN_KIND_SECRET
	}
	return pluxv1.SimulatedScreenKind_SIMULATED_SCREEN_KIND_INFO
}

func simulatedTraceProto(t textrt.RunTrace) *pluxv1.SimulatedTrace {
	out := &pluxv1.SimulatedTrace{GraphId: t.GraphID, Trigger: t.Trigger, Status: string(t.Status), ErrorCode: t.ErrorCode}
	for _, step := range t.Steps {
		inputs := make(map[string]string, len(step.Inputs))
		for name, v := range step.Inputs {
			inputs[name] = textrt.TraceText(v)
		}
		out.Steps = append(out.Steps, &pluxv1.SimulatedTraceStep{
			StepId: step.ID, Action: step.Action, Status: string(step.Status), ErrorCode: step.ErrorCode, Note: step.Note,
			Inputs: inputs, Output: textrt.TraceText(step.Output),
		})
	}
	return out
}
