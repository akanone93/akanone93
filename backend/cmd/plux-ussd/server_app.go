// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package main

import (
	"context"
	"net/url"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/cliio"
	"github.com/nightCode42/plux3/backend/internal/localproject"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
)

// simulatedApp plays an app that is on the server: the server runs the session
// and this passes on what is dialled and typed (CLI-009).
type simulatedApp struct {
	svc   pluxv1connect.UssdSimulatorServiceClient
	start *pluxv1.SimulateStartRequest

	session string
	screen  *pluxv1.SimulatedScreen
}

// serverApp says which app to play, as plux found it.
type serverApp struct {
	server, org, app, environment string
	release                       int64
}

// serverApp connects to the server with the token plux passed on.
func (t tool) serverApp(a serverApp, profileID, locale string) (*simulatedApp, error) {
	u, err := url.Parse(a.server)
	if err != nil || (u.Scheme != "https" && u.Scheme != "http") || u.Host == "" || a.environment == "" {
		return nil, cliio.UsageError("--app needs --server and --environment-id; plux ussd simulate finds both")
	}
	signed := connect.WithInterceptors(connect.UnaryInterceptorFunc(func(next connect.UnaryFunc) connect.UnaryFunc {
		return func(ctx context.Context, r connect.AnyRequest) (connect.AnyResponse, error) {
			r.Header().Set("Authorization", "Bearer "+t.token)
			if a.org != "" {
				r.Header().Set("X-Plux-Organization", a.org)
			}
			return next(ctx, r)
		}
	}))
	return &simulatedApp{
		svc: pluxv1connect.NewUssdSimulatorServiceClient(t.httpClient, a.server, signed),
		start: &pluxv1.SimulateStartRequest{
			AppId: a.app, EnvironmentId: a.environment, ReleaseSequence: a.release, Profile: profileID, Locale: locale,
		},
	}, nil
}

// HandleUSSD passes an event on and returns the server's screen.
func (a *simulatedApp) HandleUSSD(ctx context.Context, ev adapter.Event) (adapter.Reply, error) {
	switch ev.Kind {
	case adapter.EventBegin:
		a.start.Dial = ev.Text
		res, err := a.svc.SimulateStart(ctx, connect.NewRequest(a.start))
		if err != nil {
			return adapter.Reply{}, err //nolint:wrapcheck // reported as is
		}
		if ds := res.Msg.GetDiagnostics(); len(ds) > 0 {
			return adapter.Reply{}, cliio.UsageError("the app does not compile:" + localproject.DiagnosticsLine(ds))
		}
		a.session, a.screen = res.Msg.GetSessionId(), res.Msg.GetScreen()
	case adapter.EventContinue:
		res, err := a.svc.SimulateStep(ctx, connect.NewRequest(&pluxv1.SimulateStepRequest{SessionId: a.session, Reply: ev.Text}))
		if err != nil {
			return adapter.Reply{}, err //nolint:wrapcheck // reported as is
		}
		a.screen = res.Msg.GetScreen()
	default:
		_, err := a.svc.SimulateEnd(ctx, connect.NewRequest(&pluxv1.SimulateEndRequest{SessionId: a.session}))
		return adapter.Reply{End: true}, err //nolint:wrapcheck // reported as is
	}
	return adapter.Reply{
		Text: a.screen.GetText(), End: a.screen.GetKind() == pluxv1.SimulatedScreenKind_SIMULATED_SCREEN_KIND_END,
	}, nil
}

// HandleDelivery ignores reports: a simulated session sends no messages.
func (*simulatedApp) HandleDelivery(context.Context, adapter.DeliveryReport) error { return nil }

// Secret reports whether the last screen asks for a secret.
func (a *simulatedApp) Secret() bool {
	return a.screen.GetKind() == pluxv1.SimulatedScreenKind_SIMULATED_SCREEN_KIND_SECRET
}

// Problems are the codes of what went wrong in the last step.
func (a *simulatedApp) Problems() []string { return a.screen.GetProblems() }
