// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"bytes"
	"context"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/pluxv1/pluxv1connect"
)

// fakeUssd records what the CLI asked of the three services.
type fakeUssd struct {
	pluxv1connect.UnimplementedUssdServiceHandler
	pluxv1connect.UnimplementedUssdAdapterServiceHandler
	pluxv1connect.UnimplementedServerRuntimeServiceHandler
	calls *[]string
}

func (f fakeUssd) record(format string, args ...any) {
	*f.calls = append(*f.calls, fmt.Sprintf(format, args...))
}

func shortCode(state pluxv1.ShortCodeState) *pluxv1.ShortCode {
	return &pluxv1.ShortCode{Id: "sc1", Code: "847", Country: "ET", State: state}
}

func (f fakeUssd) RegisterShortCode(_ context.Context, r *connect.Request[pluxv1.RegisterShortCodeRequest]) (*connect.Response[pluxv1.RegisterShortCodeResponse], error) {
	f.record("register %s %s %s", r.Msg.GetOrgId(), r.Msg.GetCode(), r.Msg.GetCountry())
	return connect.NewResponse(&pluxv1.RegisterShortCodeResponse{ShortCode: shortCode(pluxv1.ShortCodeState_SHORT_CODE_STATE_UNPROVEN)}), nil
}

func (f fakeUssd) ListShortCodes(context.Context, *connect.Request[pluxv1.ListShortCodesRequest]) (*connect.Response[pluxv1.ListShortCodesResponse], error) {
	return connect.NewResponse(&pluxv1.ListShortCodesResponse{ShortCodes: []*pluxv1.ShortCode{shortCode(pluxv1.ShortCodeState_SHORT_CODE_STATE_ACTIVE)}}), nil
}

func (f fakeUssd) StartShortCodeProof(_ context.Context, r *connect.Request[pluxv1.StartShortCodeProofRequest]) (*connect.Response[pluxv1.StartShortCodeProofResponse], error) {
	f.record("prove %s", r.Msg.GetShortCodeId())
	return connect.NewResponse(&pluxv1.StartShortCodeProofResponse{Dial: "*847*402913#"}), nil
}

func (f fakeUssd) ConfirmShortCode(_ context.Context, r *connect.Request[pluxv1.ConfirmShortCodeRequest]) (*connect.Response[pluxv1.ConfirmShortCodeResponse], error) {
	f.record("confirm %s %s", r.Msg.GetShortCodeId(), r.Msg.GetReference())
	return connect.NewResponse(&pluxv1.ConfirmShortCodeResponse{ShortCode: shortCode(pluxv1.ShortCodeState_SHORT_CODE_STATE_PROVEN)}), nil
}

func (f fakeUssd) ReleaseShortCode(_ context.Context, r *connect.Request[pluxv1.ReleaseShortCodeRequest]) (*connect.Response[pluxv1.ReleaseShortCodeResponse], error) {
	f.record("release %s", r.Msg.GetShortCodeId())
	return connect.NewResponse(&pluxv1.ReleaseShortCodeResponse{}), nil
}

func (f fakeUssd) GetShortCodeRoutes(context.Context, *connect.Request[pluxv1.GetShortCodeRoutesRequest]) (*connect.Response[pluxv1.GetShortCodeRoutesResponse], error) {
	return connect.NewResponse(&pluxv1.GetShortCodeRoutesResponse{Routes: &pluxv1.ShortCodeRoutes{
		ShortCodeId: "sc1", Version: 4, SubCodes: []*pluxv1.UssdSubCode{{Code: "1", App: &pluxv1.UssdAppTarget{AppId: "a1", Environment: "production"}, Plugin: "loans"}},
	}}), nil
}

func (f fakeUssd) SetShortCodeRoutes(_ context.Context, r *connect.Request[pluxv1.SetShortCodeRoutesRequest]) (*connect.Response[pluxv1.SetShortCodeRoutesResponse], error) {
	f.record("routes %d %s", r.Msg.GetExpectedVersion(), r.Msg.GetRoutes().GetSubCodes()[0].GetPlugin())
	return connect.NewResponse(&pluxv1.SetShortCodeRoutesResponse{Routes: r.Msg.GetRoutes()}), nil
}

func connection() *pluxv1.UssdAdapter {
	return &pluxv1.UssdAdapter{
		Id: "ad1", Name: "old", Profile: "africastalking", Version: 3, Enabled: true, Ready: true,
		Values: map[string]string{"username": "u"}, AllowedNetworks: []string{"192.0.2.0/24"}, Region: "KE",
	}
}

func (f fakeUssd) ListGatewayProfiles(context.Context, *connect.Request[pluxv1.ListGatewayProfilesRequest]) (*connect.Response[pluxv1.ListGatewayProfilesResponse], error) {
	return connect.NewResponse(&pluxv1.ListGatewayProfilesResponse{Profiles: []*pluxv1.GatewayProfile{{
		Id: "africastalking", Kind: "africastalking", Fields: []*pluxv1.GatewayProfileField{{Name: "pathSecret", Type: "secret", Required: true}},
	}}}), nil
}

func (f fakeUssd) ListUssdAdapters(context.Context, *connect.Request[pluxv1.ListUssdAdaptersRequest]) (*connect.Response[pluxv1.ListUssdAdaptersResponse], error) {
	return connect.NewResponse(&pluxv1.ListUssdAdaptersResponse{Adapters: []*pluxv1.UssdAdapter{connection()}}), nil
}

func (f fakeUssd) CreateUssdAdapter(_ context.Context, r *connect.Request[pluxv1.CreateUssdAdapterRequest]) (*connect.Response[pluxv1.CreateUssdAdapterResponse], error) {
	m := r.Msg
	f.record("create %s %s %s secret=%s nets=%v", m.GetName(), m.GetProfile(), m.GetValues()["username"], m.GetSecrets()["apiKey"], m.GetAllowedNetworks())
	return connect.NewResponse(&pluxv1.CreateUssdAdapterResponse{Adapter: connection(), CallbackPath: "/ussd/x"}), nil
}

func (f fakeUssd) UpdateUssdAdapter(_ context.Context, r *connect.Request[pluxv1.UpdateUssdAdapterRequest]) (*connect.Response[pluxv1.UpdateUssdAdapterResponse], error) {
	m := r.Msg
	f.record("update %s %s v%d enabled=%t region=%s nets=%v user=%s", m.GetId(), m.GetName(), m.GetExpectedVersion(), m.GetEnabled(), m.GetRegion(), m.GetAllowedNetworks(), m.GetValues()["username"])
	return connect.NewResponse(&pluxv1.UpdateUssdAdapterResponse{Adapter: connection()}), nil
}

func (f fakeUssd) DeleteUssdAdapter(_ context.Context, r *connect.Request[pluxv1.DeleteUssdAdapterRequest]) (*connect.Response[pluxv1.DeleteUssdAdapterResponse], error) {
	f.record("delete %s", r.Msg.GetId())
	return connect.NewResponse(&pluxv1.DeleteUssdAdapterResponse{}), nil
}

func (f fakeUssd) SwitchShortCodeAdapter(_ context.Context, r *connect.Request[pluxv1.SwitchShortCodeAdapterRequest]) (*connect.Response[pluxv1.SwitchShortCodeAdapterResponse], error) {
	f.record("switch %s %s %s", r.Msg.GetShortCodeId(), r.Msg.GetAdapterId(), r.Msg.GetReason())
	return connect.NewResponse(&pluxv1.SwitchShortCodeAdapterResponse{PendingApprovalId: "ap1"}), nil
}

func runtimeMsg() *pluxv1.ServerRuntime {
	return &pluxv1.ServerRuntime{
		Id: "rt1", Name: "edge", Status: pluxv1.ServerRuntimeStatus_SERVER_RUNTIME_STATUS_ACTIVE,
		Scopes: []*pluxv1.ServerRuntimeScope{{OrgId: "org-1"}}, Keys: []*pluxv1.ServerRuntimeKey{{Generation: 1, Thumbprint: "tp"}},
	}
}

func (f fakeUssd) ListServerRuntimes(context.Context, *connect.Request[pluxv1.ListServerRuntimesRequest]) (*connect.Response[pluxv1.ListServerRuntimesResponse], error) {
	return connect.NewResponse(&pluxv1.ListServerRuntimesResponse{ServerRuntimes: []*pluxv1.ServerRuntime{runtimeMsg()}}), nil
}

func (f fakeUssd) GetServerRuntime(context.Context, *connect.Request[pluxv1.GetServerRuntimeRequest]) (*connect.Response[pluxv1.GetServerRuntimeResponse], error) {
	return connect.NewResponse(&pluxv1.GetServerRuntimeResponse{ServerRuntime: runtimeMsg()}), nil
}

func (f fakeUssd) EnrolServerRuntime(_ context.Context, r *connect.Request[pluxv1.EnrolServerRuntimeRequest]) (*connect.Response[pluxv1.EnrolServerRuntimeResponse], error) {
	s := r.Msg.GetScopes()
	f.record("enrol %s %s %s/%s", r.Msg.GetName(), r.Msg.GetRequest(), s[0].GetOrgId(), s[0].GetAppId())
	return connect.NewResponse(&pluxv1.EnrolServerRuntimeResponse{ServerRuntime: runtimeMsg()}), nil
}

func (f fakeUssd) SetServerRuntimeScopes(_ context.Context, r *connect.Request[pluxv1.SetServerRuntimeScopesRequest]) (*connect.Response[pluxv1.SetServerRuntimeScopesResponse], error) {
	f.record("scopes %s %d", r.Msg.GetServerRuntimeId(), len(r.Msg.GetScopes()))
	return connect.NewResponse(&pluxv1.SetServerRuntimeScopesResponse{ServerRuntime: runtimeMsg()}), nil
}

func (f fakeUssd) RotateServerRuntime(_ context.Context, r *connect.Request[pluxv1.RotateServerRuntimeRequest]) (*connect.Response[pluxv1.RotateServerRuntimeResponse], error) {
	f.record("rotate %s %s", r.Msg.GetServerRuntimeId(), r.Msg.GetRequest())
	return connect.NewResponse(&pluxv1.RotateServerRuntimeResponse{ServerRuntime: runtimeMsg()}), nil
}

func (f fakeUssd) RevokeServerRuntime(_ context.Context, r *connect.Request[pluxv1.RevokeServerRuntimeRequest]) (*connect.Response[pluxv1.RevokeServerRuntimeResponse], error) {
	f.record("revoke %s %s", r.Msg.GetServerRuntimeId(), r.Msg.GetReason())
	return connect.NewResponse(&pluxv1.RevokeServerRuntimeResponse{ServerRuntime: runtimeMsg()}), nil
}

// ussdRig runs plux ussd against a fake server.
type ussdRig struct {
	calls []string
	run   func(stdin string, args ...string) (int, string, string)
}

func newUssdRig(t *testing.T) *ussdRig {
	t.Helper()
	t.Setenv(tokenEnv, "plux_pat_ussd")
	t.Setenv(serverEnv, "")
	t.Setenv(orgEnv, "")
	rig := &ussdRig{}
	fake := fakeUssd{calls: &rig.calls}
	mux := http.NewServeMux()
	mux.Handle(pluxv1connect.NewUssdServiceHandler(fake))
	mux.Handle(pluxv1connect.NewUssdAdapterServiceHandler(fake))
	mux.Handle(pluxv1connect.NewServerRuntimeServiceHandler(fake))
	srv := httptest.NewServer(mux)
	t.Cleanup(srv.Close)
	t.Setenv(serverEnv, srv.URL)
	t.Setenv(orgEnv, "org-1")
	rig.run = func(stdin string, args ...string) (int, string, string) {
		var out, errOut bytes.Buffer
		e := newEnv(&out, &errOut)
		e.creds = credentials{dir: t.TempDir()}
		e.stdin = strings.NewReader(stdin)
		code := e.ussd(args)
		return code, out.String(), errOut.String()
	}
	return rig
}

func writeTemp(t *testing.T, name, content string) string {
	t.Helper()
	path := filepath.Join(t.TempDir(), name)
	if err := os.WriteFile(path, []byte(content), 0o600); err != nil {
		t.Fatal(err)
	}
	return path
}

func (r *ussdRig) want(t *testing.T, wantCalls []string, commands ...[]string) {
	t.Helper()
	r.calls = nil
	for _, args := range commands {
		if code, out, errOut := r.run("", args...); code != exitOK {
			t.Errorf("%v: %d %q %q", args[:2], code, out, errOut)
		}
	}
	if got := strings.Join(r.calls, "\n"); got != strings.Join(wantCalls, "\n") {
		t.Errorf("calls:\n%s", got)
	}
}

// Verifies: CLI-010.
// plux ussd codes registers, proves, confirms, releases and lists short codes
// and replaces their routes with the version that was read.
func TestUssdCodes_CLI_010(t *testing.T) { //nolint:paralleltest // the environment is process-wide
	rig := newUssdRig(t)
	rig.want(t, []string{"register org-1 847 ET", "prove sc1", "confirm sc1 MOU-7", "release sc1"},
		[]string{"codes", "register", "--country", "ET", "847"},
		[]string{"codes", "prove", "sc1"},
		[]string{"codes", "confirm", "--reference", "MOU-7", "sc1"},
		[]string{"codes", "release", "sc1"})
	if code, out, _ := rig.run("", "codes", "list"); code != exitOK || !strings.Contains(out, "*847#\tET\tactive") {
		t.Errorf("list: %d %q", code, out)
	}
	code, shown, _ := rig.run("", "codes", "routes", "show", "--json", "sc1")
	if code != exitOK || !strings.Contains(shown, `"version": "4"`) {
		t.Fatalf("show: %d %q", code, shown)
	}
	rig.want(t, []string{"routes 4 loans"}, []string{"codes", "routes", "set", writeTemp(t, "routes.json", shown)})
	if code, out, _ := rig.run("", "codes", "routes", "show", "sc1"); code != exitOK || !strings.Contains(out, "*1  a1 in production loans") {
		t.Errorf("show: %d %q", code, out)
	}
	for _, args := range [][]string{{"codes"}, {"codes", "nope"}, {"codes", "routes", "set", "missing.json"}, {"codes", "routes", "set", writeTemp(t, "bad.json", "{")}, {"nope"}} {
		if code, _, _ := rig.run("", args...); code != exitUsage {
			t.Errorf("%v: %d", args, code)
		}
	}
}

// Verifies: CLI-011.
// Connections are configured from a file, their secrets from a file or stdin;
// no output holds a secret; an update keeps what it was not told and names
// the version it read.
func TestUssdAdapters_CLI_011(t *testing.T) { //nolint:paralleltest // the environment is process-wide
	rig := newUssdRig(t)
	file := writeTemp(t, "c.json", `{"values":{"username":"sandbox"},"networks":["198.51.100.0/24"]}`)
	code, out, errOut := rig.run(`{"apiKey":"s3cr3t"}`, "adapters", "create", "--name", "at", "--profile", "africastalking", "--file", file, "--secrets-file", "-")
	if code != exitOK || !strings.Contains(out, "/ussd/x") || strings.Contains(out+errOut, "s3cr3t") {
		t.Errorf("create: %d %q %q", code, out, errOut)
	}
	if want := "create at africastalking sandbox secret=s3cr3t nets=[198.51.100.0/24]"; len(rig.calls) != 1 || rig.calls[0] != want {
		t.Errorf("calls: %d", len(rig.calls))
	}
	rig.want(t, []string{
		"update ad1 new v3 enabled=false region=KE nets=[192.0.2.0/24] user=u",
		"delete ad1", "switch sc1 ad2 outage",
	},
		[]string{"adapters", "update", "--name", "new", "--enabled=false", "ad1"},
		[]string{"adapters", "delete", "ad1"},
		[]string{"adapters", "switch", "--reason", "outage", "sc1", "ad2"})
	if _, out, _ := rig.run("", "adapters", "list"); !strings.Contains(out, "old\tafricastalking\tv3\tready") {
		t.Errorf("list: %q", out)
	}
	if _, out, _ := rig.run("", "adapters", "profiles"); !strings.Contains(out, "pathSecret\tsecret (required)") {
		t.Errorf("profiles: %q", out)
	}
	for _, args := range [][]string{
		{"adapters", "create", "--file", writeTemp(t, "x.json", `{"value":{}}`)},
		{"adapters", "create", "--secrets-file", writeTemp(t, "s.json", `{"apiKey":s3cr3t}`)},
		{"adapters", "update", "other"},
	} {
		if code, _, errOut := rig.run("", args...); code != exitUsage || strings.Contains(errOut, "s3cr3t") {
			t.Errorf("%v: %d", args[:2], code)
		}
	}
}

// Verifies: CLI-012.
// plux ussd runtimes lists, shows, enrols, rescopes, rotates and revokes.
func TestUssdRuntimes_CLI_012(t *testing.T) { //nolint:paralleltest // the environment is process-wide
	rig := newUssdRig(t)
	request := writeTemp(t, "req.txt", "enrolment\n")
	rig.want(t, []string{"enrol edge enrolment org-1/app-1", "scopes rt1 2", "rotate rt1 enrolment", "revoke rt1 retired"},
		[]string{"runtimes", "enrol", "--name", "edge", "--request", request, "--scope", "org-1/app-1"},
		[]string{"runtimes", "scopes", "--scope", "org-1", "--scope", "org-2", "rt1"},
		[]string{"runtimes", "rotate", "--request", request, "rt1"},
		[]string{"runtimes", "revoke", "--reason", "retired", "rt1"})
	if _, out, _ := rig.run("", "runtimes", "list"); !strings.Contains(out, "rt1\tedge\tactive") {
		t.Errorf("list: %q", out)
	}
	if _, out, _ := rig.run("", "runtimes", "show", "rt1"); !strings.Contains(out, "key 1\ttp") {
		t.Errorf("show: %q", out)
	}
	for _, args := range [][]string{
		{"runtimes", "enrol", "--request", request},
		{"runtimes", "enrol", "--scope", "org-1/", "--request", request},
		{"runtimes", "enrol", "--scope", "org-1"},
		{"runtimes", "rotate", "rt1"},
	} {
		if code, _, _ := rig.run("", args...); code != exitUsage {
			t.Errorf("%v: %d", args, code)
		}
	}
}
