// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"encoding/json"
	"flag"
	"fmt"
	"os"
	"strings"

	"connectrpc.com/connect"
	"google.golang.org/protobuf/encoding/protojson"
	"google.golang.org/protobuf/proto"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
)

const (
	ussdUsage      = "Usage: plux ussd codes|adapters|runtimes|simulate|usage|test-numbers|debug [flags]\n"
	ussdCodesUsage = "Usage: plux ussd codes list|register|prove|confirm|release|routes show|routes set [flags]\n"
)

// ussd manages the USSD channel and plays it locally (CLI-009 to CLI-013).
func (e env) ussd(args []string) int {
	if code, done := e.groupUsage(args, ussdUsage); done {
		return code
	}
	switch args[0] {
	case "codes":
		return e.ussdCodes(args[1:])
	case "adapters":
		return e.ussdAdapters(args[1:])
	case "runtimes":
		return e.ussdRuntimes(args[1:])
	case "simulate":
		return e.ussdSimulate(args[1:])
	case "usage":
		return e.ussdUsageReport(args[1:])
	case "test-numbers":
		return e.ussdTestNumbers(args[1:])
	case "debug":
		return e.ussdDebug(args[1:])
	}
	_, _ = fmt.Fprintf(e.stderr, "%s ussd: unknown subcommand %q\n\n%s", name, args[0], ussdUsage)
	return exitUsage
}

// protoView is a response message as --json prints it, so that every field
// of the API is there under its API name.
func protoView(m proto.Message) json.RawMessage {
	b, err := protojson.Marshal(m)
	if err != nil {
		return json.RawMessage("null")
	}
	return b
}

func protoViews[M proto.Message](ms []M) []json.RawMessage {
	out := []json.RawMessage{}
	for _, m := range ms {
		out = append(out, protoView(m))
	}
	return out
}

// enumText is an enum value without its prefix, in lower case.
func enumText(v fmt.Stringer, prefix string) string {
	return strings.ToLower(strings.TrimPrefix(v.String(), prefix))
}

func codeLine(c *pluxv1.ShortCode) string {
	return fmt.Sprintf("%s\t*%s#\t%s\t%s\t%s\n", c.GetId(), c.GetCode(), c.GetCountry(),
		enumText(c.GetState(), "SHORT_CODE_STATE_"), c.GetDescription())
}

// ussdCodesInput gathers the flags of the codes subcommands.
type ussdCodesInput struct{ country, description, reference string }

// ussdCodes lists and registers short codes, proves their ownership and
// shows and changes what they open (CLI-010).
func (e env) ussdCodes(args []string) int {
	if len(args) > 1 && args[0] == "routes" {
		args = append([]string{"routes " + args[1]}, args[2:]...)
	}
	var in ussdCodesInput
	c, rest, code, ok := e.governanceCmd("ussd codes", ussdCodesUsage, args, map[string]subUsage{
		"list":        {"Usage: plux ussd codes list [--json]\n\nLists the organisation's short codes.", 0},
		"register":    {"Usage: plux ussd codes register --country XX [--description text] [--json] <code>\n\nRecords a short code, such as 847. It opens nothing until it is proven and approved.", 1},
		"prove":       {"Usage: plux ussd codes prove [--json] <short-code-id>\n\nPrints the one-time number to dial through the code's connection.", 1},
		"confirm":     {"Usage: plux ussd codes confirm --reference text [--json] <short-code-id>\n\nRecords the operator's written confirmation of the route, in place of a dial. It is for an installation administrator.", 1},
		"release":     {"Usage: plux ussd codes release [--json] <short-code-id>\n\nGives a short code up; its routes are removed.", 1},
		"routes show": {"Usage: plux ussd codes routes show [--json] <short-code-id>\n\nPrints what a short code opens, with the version of the routes. The --json output is the file that routes set reads.", 1},
		"routes set":  {"Usage: plux ussd codes routes set [--json] <file.json>\n\nReplaces the routes with those of the file, which holds the output of routes show --json with its version. PLX-1030 when the routes changed since.", 1},
	}, func(set *flag.FlagSet) {
		set.StringVar(&in.country, "country", "", "the ISO 3166-1 `code` of the country the code is dialled in")
		set.StringVar(&in.description, "description", "", "what the code is for")
		set.StringVar(&in.reference, "reference", "", "the operator's confirmation, such as a contract number")
	})
	if !ok {
		return code
	}
	opt, err := e.authOptions(c)
	if err != nil {
		return e.fail("ussd codes", err)
	}
	svc := pluxv1connect.NewUssdServiceClient(e.httpClient, c.server, opt)
	ctx := context.Background()
	cmd := "ussd codes " + args[0]
	switch args[0] {
	case "list":
		return e.ussdCodesList(ctx, svc, c)
	case "routes show", "routes set":
		return e.ussdRoutes(ctx, svc, c, cmd, rest[0])
	case "register":
		res, err := svc.RegisterShortCode(ctx, connect.NewRequest(&pluxv1.RegisterShortCodeRequest{OrgId: c.org, Code: rest[0], Country: in.country, Description: in.description}))
		if err != nil {
			return e.fail(cmd, err)
		}
		sc := res.Msg.GetShortCode()
		return e.emit(c.json, protoView(sc), "Registered "+codeLine(sc))
	case "prove":
		res, err := svc.StartShortCodeProof(ctx, connect.NewRequest(&pluxv1.StartShortCodeProofRequest{ShortCodeId: rest[0]}))
		if err != nil {
			return e.fail(cmd, err)
		}
		return e.emit(c.json, protoView(res.Msg), fmt.Sprintf("Dial %s before %s", res.Msg.GetDial(), stamp(res.Msg.GetExpiresAt())))
	case "confirm":
		res, err := svc.ConfirmShortCode(ctx, connect.NewRequest(&pluxv1.ConfirmShortCodeRequest{ShortCodeId: rest[0], Reference: in.reference}))
		if err != nil {
			return e.fail(cmd, err)
		}
		return e.emit(c.json, protoView(res.Msg.GetShortCode()), "Confirmed "+codeLine(res.Msg.GetShortCode()))
	}
	if _, err := svc.ReleaseShortCode(ctx, connect.NewRequest(&pluxv1.ReleaseShortCodeRequest{ShortCodeId: rest[0]})); err != nil {
		return e.fail(cmd, err)
	}
	return e.emit(c.json, map[string]any{"released": rest[0]}, "Released "+rest[0])
}

func (e env) ussdCodesList(ctx context.Context, svc pluxv1connect.UssdServiceClient, c common) int {
	var codes []*pluxv1.ShortCode
	err := eachPage(func(token string) (string, error) {
		res, err := svc.ListShortCodes(ctx, connect.NewRequest(&pluxv1.ListShortCodesRequest{OrgId: c.org, Page: &pluxv1.Page{PageToken: token}}))
		if err != nil {
			return "", err //nolint:wrapcheck // reported as is
		}
		codes = append(codes, res.Msg.GetShortCodes()...)
		return res.Msg.GetPage().GetNextPageToken(), nil
	})
	if err != nil {
		return e.fail("ussd codes list", err)
	}
	var text strings.Builder
	for _, sc := range codes {
		text.WriteString(codeLine(sc))
	}
	return e.emit(c.json, map[string]any{"shortCodes": protoViews(codes)}, text.String())
}

// ussdRoutes shows the routes of a code, or replaces them with a file's,
// naming the version that was read.
func (e env) ussdRoutes(ctx context.Context, svc pluxv1connect.UssdServiceClient, c common, cmd, arg string) int {
	if cmd == "ussd codes routes show" {
		res, err := svc.GetShortCodeRoutes(ctx, connect.NewRequest(&pluxv1.GetShortCodeRoutesRequest{ShortCodeId: arg}))
		if err != nil {
			return e.fail(cmd, err)
		}
		return e.emit(c.json, protoView(res.Msg.GetRoutes()), routesText(res.Msg.GetRoutes()))
	}
	data, err := os.ReadFile(arg) //nolint:gosec // G304: the file the caller names.
	if err != nil {
		return e.fail(cmd, usageError(err.Error()))
	}
	routes := &pluxv1.ShortCodeRoutes{}
	if err := protojson.Unmarshal(data, routes); err != nil {
		return e.fail(cmd, usageError("the file does not hold routes as routes show --json prints them: "+err.Error()))
	}
	res, err := svc.SetShortCodeRoutes(ctx, connect.NewRequest(&pluxv1.SetShortCodeRoutesRequest{Routes: routes, ExpectedVersion: routes.GetVersion()}))
	if err != nil {
		return e.fail(cmd, err)
	}
	return e.emit(c.json, protoView(res.Msg.GetRoutes()), routesText(res.Msg.GetRoutes()))
}

func routesText(r *pluxv1.ShortCodeRoutes) string {
	var b strings.Builder
	fmt.Fprintf(&b, "version %d\n", r.GetVersion())
	target := func(t *pluxv1.UssdAppTarget) string { return t.GetAppId() + " in " + t.GetEnvironment() }
	if r.GetApp() != nil {
		fmt.Fprintf(&b, "code  %s\n", target(r.GetApp()))
	}
	for i, m := range r.GetMenu() {
		hidden := ""
		if m.GetHidden() {
			hidden = " (hidden)"
		}
		fmt.Fprintf(&b, "menu %d  %s%s\n", i+1, target(m.GetApp()), hidden)
	}
	for _, s := range r.GetSubCodes() {
		fmt.Fprintf(&b, "*%s  %s %s\n", s.GetCode(), target(s.GetApp()), firstOf(s.GetPlugin(), s.GetRoute()))
	}
	return b.String()
}
