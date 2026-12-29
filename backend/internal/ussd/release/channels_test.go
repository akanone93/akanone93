// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"testing"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
)

// Verifies: CHN-001.
// The one signed release a device is served is what the text channel accepts:
// each of its plugin bundles holds the device's pages and the channel's
// settings.
func TestOneSignedReleaseServesBothChannels_CHN_001(t *testing.T) {
	t.Parallel()
	g := newRig(t)
	s := g.want(Caller{}, 1)
	if s.Release == nil {
		t.Fatal("the text channel holds no release")
	}
	// The bundles the manifest lists, which are those a device fetches.
	signed := build(t, "one")
	for key, data := range signed.plugins {
		b, err := bundle.Read(data, bundle.ReadOptions{Limits: limits.Defaults(), Supports: func(string) bool { return true }})
		if err != nil {
			t.Fatalf("%s: %v", key, err)
		}
		if b.Meta == nil || b.Meta.PagesLength() == 0 || b.Meta.ChannelsLength() != 1 {
			t.Errorf("%s: the bundle does not serve both channels", key)
		}
	}
	if g.api.count("GetBundle") != len(signed.plugins)+1 {
		t.Errorf("%d bundles fetched for one release", g.api.count("GetBundle"))
	}
}
