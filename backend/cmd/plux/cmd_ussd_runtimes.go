// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"flag"
	"fmt"
	"os"
	"strings"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
)

const ussdRuntimesUsage = "Usage: plux ussd runtimes list|show|enrol|scopes|rotate|revoke [flags]\n"

// runtimeInput gathers the flags of the runtime subcommands.
type runtimeInput struct {
	name, request, identity, reason string
	scopes                          listFlag
}

func runtimeLine(r *pluxv1.ServerRuntime) string {
	scopes := make([]string, 0, len(r.GetScopes()))
	for _, s := range r.GetScopes() {
		scopes = append(scopes, strings.TrimSuffix(s.GetOrgId()+"/"+s.GetAppId(), "/"))
	}
	return fmt.Sprintf("%s\t%s\t%s\tseen %s\t%s\n", r.GetId(), r.GetName(), enumText(r.GetStatus(), "SERVER_RUNTIME_STATUS_"),
		stamp(r.GetLastSeenAt()), strings.Join(scopes, ","))
}

// scopesOf reads repeated --scope org[/app] flags.
func scopesOf(values []string) ([]*pluxv1.ServerRuntimeScope, error) {
	out := make([]*pluxv1.ServerRuntimeScope, 0, len(values))
	for _, v := range values {
		org, app, slash := strings.Cut(v, "/")
		if org == "" || (slash && app == "") {
			return nil, usageError("a scope is an organisation id, or organisation/app, not " + v)
		}
		out = append(out, &pluxv1.ServerRuntimeScope{OrgId: org, AppId: app})
	}
	if len(out) == 0 {
		return nil, usageError("name at least one --scope")
	}
	return out, nil
}

// requestOf reads the enrolment request a runtime wrote to its log.
func requestOf(path string) (string, error) {
	if path == "" {
		return "", usageError("pass --request with the file of the runtime's enrolment request")
	}
	b, err := os.ReadFile(path) //nolint:gosec // G304: the file the caller names.
	if err != nil {
		return "", usageError(err.Error())
	}
	return strings.TrimSpace(string(b)), nil
}

// ussdRuntimes enrols, lists, rotates and revokes server runtimes (CLI-012).
// The server asks for a step-up, which the command runs.
func (e env) ussdRuntimes(args []string) int {
	var in runtimeInput
	c, rest, code, ok := e.governanceCmd("ussd runtimes", ussdRuntimesUsage, args, map[string]subUsage{
		"list":   {"Usage: plux ussd runtimes list [--json]\n\nLists the server runtimes, revoked ones included.", 0},
		"show":   {"Usage: plux ussd runtimes show [--json] <id>\n\nPrints a runtime with its keys.", 1},
		"enrol":  {"Usage: plux ussd runtimes enrol --name text --request file --scope org[/app]... [--workload-identity name] [--json]\n\nLets a runtime serve the apps in its scopes.", 0},
		"scopes": {"Usage: plux ussd runtimes scopes --scope org[/app]... [--json] <id>\n\nReplaces what a runtime may serve.", 1},
		"rotate": {"Usage: plux ussd runtimes rotate --request file [--json] <id>\n\nGives a runtime new keys from a new enrolment request.", 1},
		"revoke": {"Usage: plux ussd runtimes revoke [--reason text] [--json] <id>\n\nEnds a runtime for good.", 1},
	}, func(set *flag.FlagSet) {
		set.StringVar(&in.name, "name", "", "the runtime `name`: lower-case letters, digits and hyphens")
		set.StringVar(&in.request, "request", "", "the `file` with the runtime's enrolment request")
		set.StringVar(&in.identity, "workload-identity", "", "a URI or DNS `name` of the runtime's certificate")
		set.StringVar(&in.reason, "reason", "", "why the runtime is revoked")
		set.Var(&in.scopes, "scope", "an `org[/app]` the runtime may serve (repeatable)")
	})
	if !ok {
		return code
	}
	opt, err := e.authOptions(c)
	if err != nil {
		return e.fail("ussd runtimes", err)
	}
	svc := pluxv1connect.NewServerRuntimeServiceClient(e.httpClient, c.server, opt)
	ctx := context.Background()
	cmd := "ussd runtimes " + args[0]
	if args[0] == "list" {
		return e.ussdRuntimesList(ctx, svc, c)
	}
	r, err := runtimeCall(ctx, svc, args[0], rest, in)
	if err != nil {
		return e.fail(cmd, err)
	}
	text := runtimeLine(r)
	if args[0] == "show" {
		for _, k := range r.GetKeys() {
			text += fmt.Sprintf("key %d\t%s\t%s\tretired %s\n", k.GetGeneration(), k.GetThumbprint(),
				enumText(k.GetBackend(), "RUNTIME_KEY_BACKEND_"), stamp(k.GetRetiredAt()))
		}
	}
	return e.emit(c.json, protoView(r), text)
}

// runtimeCall runs a subcommand that answers with one runtime.
func runtimeCall(ctx context.Context, svc pluxv1connect.ServerRuntimeServiceClient, sub string, rest []string, in runtimeInput) (*pluxv1.ServerRuntime, error) {
	switch sub {
	case "enrol":
		scopes, err := scopesOf(in.scopes)
		if err != nil {
			return nil, err
		}
		request, err := requestOf(in.request)
		if err != nil {
			return nil, err
		}
		res, err := svc.EnrolServerRuntime(ctx, connect.NewRequest(&pluxv1.EnrolServerRuntimeRequest{Name: in.name, Request: request, WorkloadIdentity: in.identity, Scopes: scopes}))
		if err != nil {
			return nil, err //nolint:wrapcheck // the server's answer, shown as it is
		}
		return res.Msg.GetServerRuntime(), nil
	case "scopes":
		scopes, err := scopesOf(in.scopes)
		if err != nil {
			return nil, err
		}
		res, err := svc.SetServerRuntimeScopes(ctx, connect.NewRequest(&pluxv1.SetServerRuntimeScopesRequest{ServerRuntimeId: rest[0], Scopes: scopes}))
		if err != nil {
			return nil, err //nolint:wrapcheck // the server's answer
		}
		return res.Msg.GetServerRuntime(), nil
	case "rotate":
		request, err := requestOf(in.request)
		if err != nil {
			return nil, err
		}
		res, err := svc.RotateServerRuntime(ctx, connect.NewRequest(&pluxv1.RotateServerRuntimeRequest{ServerRuntimeId: rest[0], Request: request}))
		if err != nil {
			return nil, err //nolint:wrapcheck // the server's answer
		}
		return res.Msg.GetServerRuntime(), nil
	case "revoke":
		res, err := svc.RevokeServerRuntime(ctx, connect.NewRequest(&pluxv1.RevokeServerRuntimeRequest{ServerRuntimeId: rest[0], Reason: in.reason}))
		if err != nil {
			return nil, err //nolint:wrapcheck // the server's answer
		}
		return res.Msg.GetServerRuntime(), nil
	}
	res, err := svc.GetServerRuntime(ctx, connect.NewRequest(&pluxv1.GetServerRuntimeRequest{ServerRuntimeId: rest[0]}))
	if err != nil {
		return nil, err //nolint:wrapcheck // the server's answer
	}
	return res.Msg.GetServerRuntime(), nil
}

func (e env) ussdRuntimesList(ctx context.Context, svc pluxv1connect.ServerRuntimeServiceClient, c common) int {
	var all []*pluxv1.ServerRuntime
	err := eachPage(func(token string) (string, error) {
		res, err := svc.ListServerRuntimes(ctx, connect.NewRequest(&pluxv1.ListServerRuntimesRequest{Page: &pluxv1.Page{PageToken: token}}))
		if err != nil {
			return "", err //nolint:wrapcheck // reported as is
		}
		all = append(all, res.Msg.GetServerRuntimes()...)
		return res.Msg.GetPage().GetNextPageToken(), nil
	})
	if err != nil {
		return e.fail("ussd runtimes list", err)
	}
	var text strings.Builder
	for _, r := range all {
		text.WriteString(runtimeLine(r))
	}
	return e.emit(c.json, map[string]any{"serverRuntimes": protoViews(all)}, text.String())
}
