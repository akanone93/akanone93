// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"

	"connectrpc.com/connect"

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

// simulatedApp finds the app and its environment on the server.
func (e env) simulatedApp(c common, environment string, start *pluxv1.SimulateStartRequest) (*simulatedApp, error) {
	cl, err := e.connect(c, true)
	if err != nil {
		return nil, err
	}
	if c.app == "" {
		return nil, usageError("no app: pass --app or point the project at one with plux init")
	}
	opt, err := e.authOptions(c)
	if err != nil {
		return nil, err
	}
	if start.EnvironmentId, err = environmentID(context.Background(), cl, c.app, firstOf(environment, "development")); err != nil {
		return nil, err
	}
	start.AppId = c.app
	return &simulatedApp{svc: pluxv1connect.NewUssdSimulatorServiceClient(e.httpClient, c.server, opt), start: start}, nil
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
			return adapter.Reply{}, usageError("the app does not compile:" + diagnosticsLine(ds))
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
