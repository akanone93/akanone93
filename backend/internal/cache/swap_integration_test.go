// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package cache_test

import (
	"errors"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cache"
	"github.com/nightCode42/plux3/backend/internal/cache/cachetest"
)

// TestSwapper_CHN_012 runs the shared suite of conditional writes on both
// backends.
//
// Verifies: CHN-012.
func TestSwapper_CHN_012(t *testing.T) {
	t.Parallel()
	t.Run("memory", func(t *testing.T) {
		t.Parallel()
		cachetest.Swapper(t, cache.NewMemory(nil))
	})
	t.Run("valkey", func(t *testing.T) {
		t.Parallel()
		v, err := cache.NewValkey(cachetest.Start(t).URL)
		if err != nil {
			t.Fatal(err)
		}
		t.Cleanup(func() { _ = v.Close() })
		cachetest.Swapper(t, v)
		// The lifetime of a swapped value is set, not inherited.
		if err := v.Set(t.Context(), "ttl", []byte("1"), time.Hour); err != nil {
			t.Fatal(err)
		}
		if ok, err := v.CompareAndSwap(t.Context(), "ttl", []byte("1"), []byte("2"), time.Second); err != nil || !ok {
			t.Fatalf("CompareAndSwap: %v, %v", ok, err)
		}
		eventually(t, "the swapped value to expire", func() bool {
			_, ok, err := v.Get(t.Context(), "ttl")
			return err == nil && !ok
		})
	})
}

// TestSwapperFailures_CHN_012 shows that a conditional write that could not be
// made is an error and never a lost comparison: a caller that took it for one
// would answer from a state it does not know.
//
// Verifies: CHN-012.
func TestSwapperFailures_CHN_012(t *testing.T) {
	t.Parallel()
	closed := cache.NewMemory(nil)
	if err := closed.Close(); err != nil {
		t.Fatal(err)
	}
	server := cachetest.Start(t)
	gone, err := cache.NewValkey(server.URL)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = gone.Close() })
	server.Stop()
	for name, c := range map[string]cachetest.SwapCache{"memory": closed, "valkey": gone} {
		if _, err := c.CompareAndSwap(t.Context(), "k", []byte("1"), []byte("2"), time.Minute); err == nil {
			t.Errorf("%s: a swap that was not made reported no error", name)
		}
		if _, err := c.CompareAndDelete(t.Context(), "k", []byte("1")); err == nil {
			t.Errorf("%s: a deletion that was not made reported no error", name)
		}
	}
	if _, err := closed.CompareAndSwap(t.Context(), "k", nil, []byte("2"), time.Minute); !errors.Is(err, cache.ErrClosed) {
		t.Errorf("a closed cache returned %v", err)
	}
}
