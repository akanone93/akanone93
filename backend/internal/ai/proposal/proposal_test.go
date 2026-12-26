// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package proposal

import (
	"testing"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Verifies: AI-005, AI-044.
func TestWhoMayAskAModel_AI_044(t *testing.T) {
	t.Parallel()
	const app, plugin = "app", "plugin"
	person := func(kind string, holds ...auth.Permission) auth.Principal {
		return auth.Principal{Identity: auth.Identity{Kind: kind, UserID: "ada"}, OrganizationID: "acme", Permissions: append(holds, auth.PluginRead)}
	}
	machine := person(auth.KindCI, auth.AIUse, auth.PluginEdit)
	machine.UserID = ""
	blind := person(auth.KindToken, auth.AIUse, auth.PluginEdit)
	blind.Permissions = []auth.Permission{auth.AIUse, auth.PluginEdit}
	for name, tc := range map[string]struct {
		who    auth.Principal
		plugin string
		want   plxerr.Code
	}{
		"who edits plugins":             {person(auth.KindUser, auth.AIUse, auth.PluginEdit), plugin, plxerr.Code(0)},
		"who uses the CLI":              {person(auth.KindToken, auth.AIUse, auth.PluginEdit), plugin, plxerr.Code(0)},
		"who manages the app":           {person(auth.KindUser, auth.AIUse, auth.AppManage), "", plxerr.Code(0)},
		"a CI job":                      {machine, plugin, plxerr.AINotAllowed},
		"a phone":                       {person(auth.KindPhone, auth.AIUse, auth.PluginEdit), plugin, plxerr.AINotAllowed},
		"who may not use AI":            {person(auth.KindUser, auth.PluginEdit), plugin, plxerr.PermissionDenied},
		"who may not read the project":  {blind, plugin, plxerr.PermissionDenied},
		"who may not edit":              {person(auth.KindUser, auth.AIUse), plugin, plxerr.PermissionDenied},
		"who edits plugins, on the app": {person(auth.KindUser, auth.AIUse, auth.PluginEdit), "", plxerr.PermissionDenied},
	} {
		if got, _ := plxerr.CodeOf(allowed(tc.who, app, tc.plugin)); got != tc.want {
			t.Errorf("%s: got %v, want %v", name, got, tc.want)
		}
	}
}
