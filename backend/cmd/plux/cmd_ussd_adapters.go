// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bytes"
	"context"
	"encoding/json"
	"flag"
	"fmt"
	"os"
	"strings"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
)

const ussdAdaptersUsage = "Usage: plux ussd adapters profiles|list|create|update|delete|switch|test [flags]\n"

// connectionFile is what an administrator fills in for a connection.
type connectionFile struct {
	Values   map[string]string `json:"values"`
	Secrets  map[string]string `json:"secrets"`
	Networks []string          `json:"networks"`
}

// readConnection reads a connection's file; an unknown key is refused, so
// that a misspelt one cannot silently do nothing. No error holds a value.
func readConnection(path string) (connectionFile, error) {
	var f connectionFile
	if path == "" {
		return f, nil
	}
	data, err := os.ReadFile(path) //nolint:gosec // G304: the file the caller names.
	if err != nil {
		return f, usageError(err.Error())
	}
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.DisallowUnknownFields()
	if dec.Decode(&f) != nil {
		return f, usageError(path + " is not a JSON object with values, secrets and networks")
	}
	return f, nil
}

// adapterInput gathers the flags of the adapter subcommands.
type adapterInput struct {
	name, profile, file, secretsFile, region, reason string
	enabled                                          bool
	version                                          int64
	// given names the flags on the command line, for an update that keeps
	// what it was not told.
	given map[string]bool
}

func adapterLine(a *pluxv1.UssdAdapter) string {
	state := "ready"
	if !a.GetReady() {
		state = "not ready " + a.GetProblem()
	}
	if !a.GetEnabled() {
		state = "disabled"
	}
	warn := ""
	if a.GetOutsideResidencyRegion() {
		warn = "\toutside the data-residency region"
	}
	return fmt.Sprintf("%s\t%s\t%s\tv%d\t%s%s\n", a.GetId(), a.GetName(), a.GetProfile(), a.GetVersion(), strings.TrimSpace(state), warn)
}

// ussdAdapters manages the connections to operators (CLI-011).
func (e env) ussdAdapters(args []string) int {
	if len(args) > 0 && args[0] == "test" {
		return e.ussdContract(args[1:])
	}
	var in adapterInput
	var set *flag.FlagSet
	c, rest, code, ok := e.governanceCmd("ussd adapters", ussdAdaptersUsage, args, map[string]subUsage{
		"profiles": {"Usage: plux ussd adapters profiles [--json]\n\nLists the operator profiles of the installation with their fields.", 0},
		"list":     {"Usage: plux ussd adapters list [--json]\n\nLists the organisation's connections with their state.", 0},
		"create":   {"Usage: plux ussd adapters create --name text --profile id [--file connection.json] [--secrets-file path|-] [--region XX] [--json]\n\nConfigures a connection. The file holds {\"values\":{},\"secrets\":{},\"networks\":[]}; secrets can come from their own file or stdin instead. The callback path is printed once.", 0},
		"update":   {"Usage: plux ussd adapters update [--name text] [--file connection.json] [--secrets-file path|-] [--region XX] [--enabled=false] [--version n] [--json] <id>\n\nChanges a connection; what is not given stays. Values and networks of a file replace all of them; an empty secret is removed.", 1},
		"delete":   {"Usage: plux ussd adapters delete [--json] <id>\n\nRemoves a connection that serves no short code.", 1},
		"switch":   {"Usage: plux ussd adapters switch [--reason text] [--json] <short-code-id> <adapter-id>\n\nMakes another connection the active one of a short code.", 2},
	}, func(s *flag.FlagSet) {
		set = s
		s.StringVar(&in.name, "name", "", "the connection's `name`")
		s.StringVar(&in.profile, "profile", "", "the gateway profile `id`")
		s.StringVar(&in.file, "file", "", "the connection's JSON `file`")
		s.StringVar(&in.secretsFile, "secrets-file", "", "a JSON `file` of secrets, or - for stdin")
		s.StringVar(&in.region, "region", "", "the ISO 3166-1 `code` of the country the endpoint stands in")
		s.StringVar(&in.reason, "reason", "", "why, kept in the audit log")
		s.BoolVar(&in.enabled, "enabled", true, "whether the connection runs")
		s.Int64Var(&in.version, "version", 0, "the version that was read (default the current one)")
	})
	if !ok {
		return code
	}
	in.given = map[string]bool{}
	set.Visit(func(f *flag.Flag) { in.given[f.Name] = true })
	opt, err := e.authOptions(c)
	if err != nil {
		return e.fail("ussd adapters", err)
	}
	svc := pluxv1connect.NewUssdAdapterServiceClient(e.httpClient, c.server, opt)
	ctx := context.Background()
	cmd := "ussd adapters " + args[0]
	switch args[0] {
	case "profiles":
		return e.ussdProfiles(ctx, svc, c)
	case "list":
		all, err := listAdapters(ctx, svc, c.org)
		if err != nil {
			return e.fail(cmd, err)
		}
		var text strings.Builder
		for _, a := range all {
			text.WriteString(adapterLine(a))
		}
		return e.emit(c.json, map[string]any{"adapters": protoViews(all)}, text.String())
	case "create":
		return e.ussdAdapterCreate(ctx, svc, c, in)
	case "update":
		return e.ussdAdapterUpdate(ctx, svc, c, rest[0], in)
	case "delete":
		if _, err := svc.DeleteUssdAdapter(ctx, connect.NewRequest(&pluxv1.DeleteUssdAdapterRequest{Id: rest[0]})); err != nil {
			return e.fail(cmd, err)
		}
		return e.emit(c.json, map[string]any{"deleted": rest[0]}, "Removed connection "+rest[0])
	}
	res, err := svc.SwitchShortCodeAdapter(ctx, connect.NewRequest(&pluxv1.SwitchShortCodeAdapterRequest{ShortCodeId: rest[0], AdapterId: rest[1], Reason: in.reason}))
	if err != nil {
		return e.fail(cmd, err)
	}
	text := "Switched " + rest[0] + " to " + rest[1]
	if id := res.Msg.GetPendingApprovalId(); id != "" {
		text = "The switch waits for approval " + id
	}
	return e.emit(c.json, protoView(res.Msg), text)
}

func (e env) ussdProfiles(ctx context.Context, svc pluxv1connect.UssdAdapterServiceClient, c common) int {
	res, err := svc.ListGatewayProfiles(ctx, connect.NewRequest(&pluxv1.ListGatewayProfilesRequest{}))
	if err != nil {
		return e.fail("ussd adapters profiles", err)
	}
	var text strings.Builder
	for _, p := range res.Msg.GetProfiles() {
		fmt.Fprintf(&text, "%s\t%s\t%s\n", p.GetId(), p.GetKind(), p.GetTitle())
		for _, f := range p.GetFields() {
			need := ""
			if f.GetRequired() {
				need = " (required)"
			}
			fmt.Fprintf(&text, "  %s\t%s%s\t%s\n", f.GetName(), f.GetType(), need, f.GetLabel())
		}
	}
	return e.emit(c.json, map[string]any{"profiles": protoViews(res.Msg.GetProfiles())}, text.String())
}

func listAdapters(ctx context.Context, svc pluxv1connect.UssdAdapterServiceClient, org string) ([]*pluxv1.UssdAdapter, error) {
	var all []*pluxv1.UssdAdapter
	err := eachPage(func(token string) (string, error) {
		res, err := svc.ListUssdAdapters(ctx, connect.NewRequest(&pluxv1.ListUssdAdaptersRequest{OrgId: org, Page: &pluxv1.Page{PageToken: token}}))
		if err != nil {
			return "", err //nolint:wrapcheck // reported as is
		}
		all = append(all, res.Msg.GetAdapters()...)
		return res.Msg.GetPage().GetNextPageToken(), nil
	})
	return all, err
}

// connectionOf reads the connection's file and the separate secrets, which
// win over the file's.
func (e env) connectionOf(in adapterInput) (connectionFile, error) {
	f, err := readConnection(in.file)
	if err != nil {
		return f, err
	}
	secrets, err := e.readSecrets(in.secretsFile)
	if err != nil {
		return f, err
	}
	for k, v := range secrets {
		if f.Secrets == nil {
			f.Secrets = map[string]string{}
		}
		f.Secrets[k] = v
	}
	return f, nil
}

func (e env) ussdAdapterCreate(ctx context.Context, svc pluxv1connect.UssdAdapterServiceClient, c common, in adapterInput) int {
	f, err := e.connectionOf(in)
	if err != nil {
		return e.fail("ussd adapters create", err)
	}
	res, err := svc.CreateUssdAdapter(ctx, connect.NewRequest(&pluxv1.CreateUssdAdapterRequest{
		OrgId: c.org, Name: in.name, Profile: in.profile, Values: f.Values, Secrets: f.Secrets, AllowedNetworks: f.Networks, Region: in.region,
	}))
	if err != nil {
		return e.fail("ussd adapters create", err)
	}
	text := "Created " + adapterLine(res.Msg.GetAdapter())
	if p := res.Msg.GetCallbackPath(); p != "" {
		text += "Callback path (shown once): " + p
	}
	return e.emit(c.json, protoView(res.Msg), text)
}

// ussdAdapterUpdate reads the connection first, so that what is not given
// stays and the update names the version it replaces.
func (e env) ussdAdapterUpdate(ctx context.Context, svc pluxv1connect.UssdAdapterServiceClient, c common, id string, in adapterInput) int {
	const cmd = "ussd adapters update"
	f, err := e.connectionOf(in)
	if err != nil {
		return e.fail(cmd, err)
	}
	all, err := listAdapters(ctx, svc, c.org)
	if err != nil {
		return e.fail(cmd, err)
	}
	var cur *pluxv1.UssdAdapter
	for _, a := range all {
		if a.GetId() == id {
			cur = a
		}
	}
	if cur == nil {
		return e.fail(cmd, usageError("the organisation has no connection "+id))
	}
	req := &pluxv1.UpdateUssdAdapterRequest{
		Id: id, Name: cur.GetName(), Values: cur.GetValues(), Secrets: f.Secrets, AllowedNetworks: cur.GetAllowedNetworks(),
		Region: cur.GetRegion(), Enabled: cur.GetEnabled(), ExpectedVersion: cur.GetVersion(),
	}
	if in.given["name"] {
		req.Name = in.name
	}
	if f.Values != nil {
		req.Values = f.Values
	}
	if f.Networks != nil {
		req.AllowedNetworks = f.Networks
	}
	if in.given["region"] {
		req.Region = in.region
	}
	if in.given["enabled"] {
		req.Enabled = in.enabled
	}
	if in.given["version"] {
		req.ExpectedVersion = in.version
	}
	res, err := svc.UpdateUssdAdapter(ctx, connect.NewRequest(req))
	if err != nil {
		return e.fail(cmd, err)
	}
	text := "Updated " + adapterLine(res.Msg.GetAdapter())
	if a := res.Msg.GetPendingApproval(); a != "" {
		text = "The update waits for approval " + a + "; run the same command once it is given"
	}
	return e.emit(c.json, protoView(res.Msg), text)
}
