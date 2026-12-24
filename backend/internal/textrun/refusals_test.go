// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textrun_test

import (
	"context"
	"errors"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrun"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
)

// failing serves no release.
type failing struct{ err error }

func (f failing) For(context.Context, release.Ref, release.Caller) (*release.Serving, error) {
	return nil, f.err
}

func (f failing) Pinned(context.Context, release.Ref, int64) (*release.Serving, error) {
	return nil, f.err
}

// Verifies: CHN-013.
// No session starts or goes on without knowing how the app is served and
// which release it is on: the failure is returned and no run.
func TestNoRunWithoutARelease_CHN_013(t *testing.T) {
	t.Parallel()
	down := errors.New("the api role is away")
	served := func(context.Context, string, string) (textrun.Service, error) { return textrun.Service{}, nil }
	lost := func(context.Context, string, string) (textrun.Service, error) { return textrun.Service{}, down }
	for name, o := range map[string]textrun.Options{
		"how the app is served": {Releases: failing{}, Service: lost},
		"the release":           {Releases: failing{down}, Service: served},
	} {
		x, err := textrun.New(o)
		if err != nil {
			t.Fatal(err)
		}
		run, err := x.Start(t.Context(), "a", "e", textchan.StartOptions{Subject: subject}, nil)
		if !errors.Is(err, down) || run != nil {
			t.Errorf("a start without %s: %v", name, err)
		}
		run, err = x.Resume(t.Context(), "a", "e", []byte("no snapshot"), nil)
		if err == nil || run != nil {
			t.Errorf("a resume without %s: %v", name, err)
		}
	}
}
