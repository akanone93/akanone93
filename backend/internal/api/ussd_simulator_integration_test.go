// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package api_test

import (
	"context"
	"os"
	"strings"
	"testing"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
)

// ussdPage is a page with a PIN step, and with a button that calls an API.
const ussdPage = `{"id":"01b0c450-6c00-7000-8000-000000000011","key":"home","kind":"page","pageKind":"screen","route":"home","schemaVersion":"1.0.0","title":"Pay",
 "root":{"id":"01b0c450-6c00-7000-8000-000000000012","type":"Column","children":[
  {"id":"01b0c450-6c00-7000-8000-000000000013","type":"Text","props":{"data":{"$expr":"\"Owed: \" + (data.owed.value ?? \"nothing\")"}}},
  {"id":"01b0c450-6c00-7000-8000-000000000014","type":"Text","props":{"data":"In the app"},"channels":{"ussd":{"hide":true}}},
  {"id":"01b0c450-6c00-7000-8000-000000000015","type":"FilledButton","slots":{"child":{"id":"01b0c450-6c00-7000-8000-000000000016","type":"Text","props":{"data":"Pay"}}},
   "events":{"onPressed":{"steps":[{"id":"sure","action":"biometricAuth","input":{"reason":"Pay now?"},"branches":{"success":"said"}},{"id":"said","action":"showSnackbar","input":{"message":"Paid"}}]}}}]}}`

// Verifies: STU-135, USSD-003, USSD-039.
// Over HTTP a developer dials the draft of an app and plays it to its end on
// the design-time values. The session is theirs alone, nobody without
// ussd.simulate begins one, and a draft that does not compile gives its
// errors.
func TestSimulatorPlaysTheDraft_STU_135(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	f := newMatrixFixture(t)
	owner, client := f.owner(), f.w.simulator
	put := func(plugin, path, content string) {
		t.Helper()
		m := &pluxv1.PutDocumentRequest{AppId: f.app, PluginId: plugin, Path: path, Content: []byte(content), Session: "tab-1"}
		if got, err := f.w.document.GetDocument(ctx, req(owner, &pluxv1.GetDocumentRequest{AppId: f.app, PluginId: plugin, Path: path})); err == nil {
			m.IfRevision = got.Msg.GetDocument().GetRevision()
		}
		must(f.w.document.PutDocument(ctx, req(owner, m)))(t)
	}
	theme, err := os.ReadFile("../ussd/simulator/testdata/bank/theme.json")
	if err != nil {
		t.Fatal(err)
	}
	start := &pluxv1.SimulateStartRequest{AppId: f.app, EnvironmentId: f.dev, Dial: "*847*1#", Locale: "en"}
	refused := must(client.SimulateStart(ctx, req(owner, start)))(t)
	if len(refused.GetDiagnostics()) == 0 || refused.GetSessionId() != "" || refused.GetScreen() != nil {
		t.Fatalf("a draft that does not compile: %+v", refused)
	}

	put("", "theme.json", string(theme))
	put("", "app.json", `{"id":"`+f.app+`","key":"shop","kind":"app","name":"Shop","schemaVersion":"1.0.0","defaultLocale":"en","supportedLocales":["en"],"minRuntimeVersion":"0.6.0",
	 "entryRoute":"home","plugins":["loans"],"icon":{"monogram":{"background":"#0B6E4F","text":"S"}},"channels":{"ussd":{"title":"Shop"}},"securityProfile":"standard",
	 "sync":{"activation":"atSafePoint","startup":{"mode":"useCacheThenSync"}},"theme":"01f0c450-6c00-7000-8000-000000000502","variables":[{"name":"apiBaseUrl","type":"string"}],
	 "environments":[{"key":"development","name":"Development","values":{"apiBaseUrl":"https://api.shop.example"}}]}`)
	put(f.plugin, "plugins/loans/plugin.json", `{"id":"`+f.plugin+`","key":"loans","kind":"plugin","name":"Loans","schemaVersion":"1.0.0","team":"t","icon":{"monogram":{"text":"L","background":"#101010"}},
	 "entryPage":"01b0c450-6c00-7000-8000-000000000011","pages":["01b0c450-6c00-7000-8000-000000000011"],"channels":{"ussd":{"enabled":true}},"capabilities":{"networkDomains":["api.shop.example"]},
	 "dataSources":[{"id":"01b0c450-6c00-7000-8000-000000000017","kind":"rest","name":"owed","type":"string","mock":"Birr 12","config":{"baseUrl":"apiBaseUrl","path":"/v1/owed"}}]}`)
	put(f.plugin, "plugins/loans/pages/home.page.json", ussdPage)

	begun := must(client.SimulateStart(ctx, req(owner, start)))(t)
	if len(begun.GetDiagnostics()) > 0 {
		t.Fatalf("diagnostics: %+v", begun.GetDiagnostics())
	}
	now := begun.GetScreen()
	if !strings.Contains(now.GetText(), "Owed: Birr 12") || now.GetEncoding() != "gsm7" || now.GetCharactersAllowed() != 182 || now.GetPluginKey() != "loans" ||
		now.GetKind() != pluxv1.SimulatedScreenKind_SIMULATED_SCREEN_KIND_CHOICE || len(now.GetLeftOut()) != 1 || now.GetLeftOut()[0].GetReason() != "hidden" || begun.GetExpiresAt() == nil {
		t.Fatalf("the first screen: %+v", now)
	}
	step := func(c caller, reply string) (*pluxv1.SimulateStepResponse, error) {
		res, err := client.SimulateStep(ctx, req(c, &pluxv1.SimulateStepRequest{SessionId: begun.GetSessionId(), Reply: reply}))
		if err != nil {
			return nil, err
		}
		return res.Msg, nil
	}
	other := f.newMember(t, auth.RoleDeveloper)
	f.w.withSecondFactor(t, other)
	if _, err := step(other, "1"); connect.CodeOf(err) != connect.CodeNotFound {
		t.Errorf("the session of somebody else: %v", err)
	}
	if _, err := client.SimulateStart(ctx, req(f.callers[auth.RoleViewer], start)); connect.CodeOf(err) != connect.CodePermissionDenied {
		t.Errorf("a viewer: %v", err)
	}
	asked, err := step(owner, "1")
	if err != nil || asked.GetScreen().GetKind() != pluxv1.SimulatedScreenKind_SIMULATED_SCREEN_KIND_SECRET {
		t.Fatalf("the PIN step: %+v %v", asked, err)
	}
	paid, err := step(owner, "4711")
	if err != nil || !strings.Contains(paid.GetScreen().GetText(), "Paid") || len(paid.GetScreen().GetTraces()) == 0 {
		t.Fatalf("after the PIN: %+v %v", paid, err)
	}
	if strings.Contains(paid.String(), "4711") {
		t.Error("the answer holds the PIN")
	}
	must(client.SimulateEnd(ctx, req(owner, &pluxv1.SimulateEndRequest{SessionId: begun.GetSessionId()})))(t)
	if _, err := step(owner, "1"); connect.CodeOf(err) != connect.CodeNotFound {
		t.Errorf("after the end: %v", err)
	}
	if _, err := client.SimulateStart(ctx, req(owner, &pluxv1.SimulateStartRequest{AppId: f.app, EnvironmentId: f.dev, ReleaseSequence: 99, Dial: "*847#"})); connect.CodeOf(err) != connect.CodeNotFound {
		t.Errorf("a release there is not: %v", err)
	}
}
