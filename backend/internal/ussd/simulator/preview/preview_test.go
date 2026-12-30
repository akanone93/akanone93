// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package preview_test

import (
	"testing"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/ussd/simulator/preview"
)

type (
	drafts   struct{ preview.Drafts }
	releases struct{ preview.Releases }
)

// Without the permission nothing is read and no session is told of; with it,
// what is asked for is checked before the database is.
//
// Verifies: STU-135.
func TestRefusals_STU_135(t *testing.T) {
	t.Parallel()
	if _, err := preview.New(preview.Options{}); err == nil {
		t.Error("a service without a database was built")
	}
	s, err := preview.New(preview.Options{DB: &storage.DB{}, Drafts: drafts{}, Releases: releases{}})
	if err != nil {
		t.Fatal(err)
	}
	nobody := auth.Principal{Kind: auth.KindUser, ID: "user-1", UserID: "user-1", OrganizationID: "org-1"}
	inApp, inEnvironment, token := nobody, nobody, nobody
	inApp.AppPermissions = map[string][]auth.Permission{"app-1": {auth.USSDSimulate}}
	inEnvironment.EnvPermissions = map[auth.EnvScope][]auth.Permission{{AppID: "app-1", Environment: "development"}: {auth.USSDSimulate}}
	token.UserID, token.Kind, token.AppPermissions = "", auth.KindToken, inApp.AppPermissions

	want := func(name string, err error, code plxerr.Code) {
		t.Helper()
		if got, _ := plxerr.CodeOf(err); err == nil || got != code {
			t.Errorf("%s: %v, want %v", name, err, code)
		}
	}
	start := func(p auth.Principal, r preview.Request) error {
		_, _, err := s.Start(t.Context(), p, r)
		return err
	}
	step := func(p auth.Principal) error {
		_, _, err := s.Step(t.Context(), p, "session-1", "1")
		return err
	}
	want("start without the permission", start(nobody, preview.Request{AppID: "app-1"}), plxerr.PermissionDenied)
	want("start another app", start(inApp, preview.Request{AppID: "app-2"}), plxerr.PermissionDenied)
	want("an environment that is none", start(inApp, preview.Request{AppID: "app-1", Profile: "simulator", EnvironmentID: "x"}), plxerr.InvalidFormat)
	if err := start(inApp, preview.Request{AppID: "app-1", Profile: "nobody's"}); err == nil {
		t.Error("an unknown profile was accepted")
	}
	want("a step without the permission", step(nobody), plxerr.PermissionDenied)
	want("ending without the permission", s.End(nobody, "session-1"), plxerr.PermissionDenied)
	for name, p := range map[string]auth.Principal{"app": inApp, "environment": inEnvironment, "token": token} {
		if err := step(p); err == nil {
			t.Errorf("%s: a session nobody started was answered", name)
		}
		if err := s.End(p, "session-1"); err != nil {
			t.Errorf("%s: %v", name, err)
		}
	}
}
