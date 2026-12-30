// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"fmt"
	"time"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/runtimegateway"
	"github.com/nightCode42/plux3/backend/internal/seccfg"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
)

// registerRuntimeGateway mounts RuntimeGatewayService on the internal
// listener, where server runtimes make the calls of their sessions (CHN-019).
// Only the api role runs functions, so a runtime sends those there (CHN-025).
func (s *Server) registerRuntimeGateway(svc *Services) error {
	if svc.Runtimes == nil || svc.Gateway == nil {
		return nil
	}
	o := runtimegateway.Options{
		Runtimes: svc.Runtimes, Gateway: svc.Gateway.Gateway, Limits: s.limits,
		Connect: []connect.HandlerOption{connect.WithInterceptors(s.InternalInterceptors()...)},
	}
	if svc.FunctionRuntime != nil && svc.FunctionRuntime.invoker != nil {
		o.Functions = svc.FunctionRuntime.invoker
	}
	if svc.InApp != nil {
		o.Approvals = svc.InApp
	}
	if svc.Registered != nil {
		o.Delegates = svc.Registered
	}
	if svc.Gateway.Resolver != nil {
		o.Configs = svc.Gateway.Resolver
	}
	h, err := runtimegateway.New(o)
	if err != nil {
		return fmt.Errorf("server: %w", err)
	}
	s.runtimeGateway = h
	s.RegisterInternal(h.Mutual())
	return nil
}

// textAccess is what the gateway checks the sessions of text channels with. It
// is nil, which refuses them all, where no security configuration says whether
// an app may use a channel.
func textAccess(d gatewayDeps, users *gateway.Exchanger) *gateway.TextAccess {
	if d.configs == nil {
		return nil
	}
	exceptions := d.exceptions
	if exceptions == nil {
		exceptions = noExceptions{}
	}
	return &gateway.TextAccess{Exceptions: exceptions, Policy: textPolicy(d.configs), Users: users}
}

// channelAllowed is the value of the setting ussdChannel that lets every app use
// the channel. Any other needs an exception.
const channelAllowed = "allowed"

// textPolicy reads the policy of a text channel from the security configuration
// of an environment (SEC-107).
func textPolicy(configs *seccfg.Service) func(context.Context, string, string, string) (gateway.TextPolicy, error) {
	return func(ctx context.Context, appID, environmentID, channel string) (gateway.TextPolicy, error) {
		if channel != gateway.ChannelUSSD {
			return gateway.TextPolicy{ExceptionOnly: true}, nil
		}
		v, _, err := configs.Effective(ctx, appID, environmentID)
		if err != nil {
			return gateway.TextPolicy{}, fmt.Errorf("server: the security configuration: %w", err)
		}
		return gateway.TextPolicy{
			ExceptionOnly: v.Get(settings.UssdChannel).Text() != channelAllowed,
			TokenLifetime: time.Duration(v.Get(settings.UssdSessionTokenLifetime).Int()) * time.Second,
		}, nil
	}
}

// noExceptions is a process without a registry of exceptions: nobody has one.
type noExceptions struct{}

// Exceptions returns none.
func (noExceptions) Exceptions(context.Context, string, string, string) ([]gateway.Exception, error) {
	return nil, nil
}
