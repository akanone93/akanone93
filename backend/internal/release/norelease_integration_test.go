// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release_test

import (
	"context"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
)

// A channel nothing has been published to answers "no release", not "no
// such manifest", so a device installed before the first publish is up to
// date rather than failing; a channel that does not exist is still an
// error, so a wrong channel is not hidden (SYN-016).
func TestAChannelWithNoReleaseSaysSo_SYN_016(t *testing.T) {
	f := newFixture(t)
	ctx := context.Background()
	prod := f.envs["production"].ID
	m, err := f.rel.GetManifest(ctx, release.ManifestRequest{OrganizationID: f.org, AppID: f.app, EnvironmentID: prod})
	if err != nil {
		t.Fatalf("an empty channel: %v", err)
	}
	if !m.NoRelease || m.NotModified || m.ETag != "" || len(m.Signed) != 0 || len(m.Plan) != 0 {
		t.Errorf("an empty channel answers only NoRelease: %+v", m)
	}
	// Asked again within the cache's lifetime, the answer is the same.
	if again, err := f.rel.GetManifest(ctx, release.ManifestRequest{OrganizationID: f.org, AppID: f.app, EnvironmentID: prod}); err != nil || !again.NoRelease {
		t.Errorf("asked again: %+v, %v", again, err)
	}
	_, err = f.rel.GetManifest(ctx, release.ManifestRequest{OrganizationID: f.org, AppID: f.app, EnvironmentID: prod, Channel: "nonesuch"})
	if code(err) != plxerr.ResourceNotFound {
		t.Errorf("a channel that does not exist: %v, want ResourceNotFound", err)
	}
}
