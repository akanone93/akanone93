// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package cachetest

import (
	"context"
	"strconv"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/cache"
)

// SwapCache is a cache with conditional writes.
type SwapCache interface {
	cache.Cache
	cache.Swapper
}

// Swapper checks the conditional writes of a backend. Every backend runs it,
// so that the session engine may rely on the same behaviour from each.
func Swapper(t *testing.T, c SwapCache) {
	t.Helper()
	steps := []struct {
		name string
		do   func(ctx context.Context, key string) (bool, error)
		done bool
		// want is the value afterwards; nil for an absent key.
		want []byte
	}{
		{"a swap of an absent key needs a nil old", swap(c, []byte("x"), []byte("1")), false, nil},
		{"an empty old is not an absent key", swap(c, []byte{}, []byte("1")), false, nil},
		{"a nil old creates", swap(c, nil, []byte("1")), true, []byte("1")},
		{"a nil old creates once", swap(c, nil, []byte("2")), false, []byte("1")},
		{"another old loses", swap(c, []byte("0"), []byte("2")), false, []byte("1")},
		{"the current old wins", swap(c, []byte("1"), []byte("a\r\n\x00' .. \xff")), true, []byte("a\r\n\x00' .. \xff")},
		{"binary values compare", swap(c, []byte("a\r\n\x00' .. \xff"), []byte{}), true, []byte{}},
		{"a nil old does not match an empty value", swap(c, nil, []byte("3")), false, []byte{}},
		{"a nil old deletes nothing", remove(c, nil), false, []byte{}},
		{"an empty value is swapped", swap(c, []byte{}, []byte("4")), true, []byte("4")},
		{"another old deletes nothing", remove(c, []byte("5")), false, []byte("4")},
		{"the current old deletes", remove(c, []byte("4")), true, nil},
		{"an absent key is not deleted", remove(c, []byte("4")), false, nil},
	}
	key := t.Name() + ":steps"
	for _, s := range steps {
		done, err := s.do(t.Context(), key)
		if err != nil || done != s.done {
			t.Fatalf("%s: got %v, %v, want %v", s.name, done, err, s.done)
		}
		got, ok, err := c.Get(t.Context(), key)
		if err != nil || ok != (s.want != nil) || string(got) != string(s.want) {
			t.Fatalf("%s: the key holds %q, %v, %v, want %q", s.name, got, ok, err, s.want)
		}
	}
	for _, old := range [][]byte{nil, []byte("1")} {
		if _, err := c.CompareAndSwap(t.Context(), key, old, []byte("1"), 0); err == nil {
			t.Fatal("a value without a lifetime was accepted")
		}
	}
	oneWinner(t, c)
}

func swap(c SwapCache, old, value []byte) func(context.Context, string) (bool, error) {
	return func(ctx context.Context, key string) (bool, error) {
		return c.CompareAndSwap(ctx, key, old, value, time.Minute)
	}
}

func remove(c SwapCache, old []byte) func(context.Context, string) (bool, error) {
	return func(ctx context.Context, key string) (bool, error) {
		return c.CompareAndDelete(ctx, key, old)
	}
}

// oneWinner has several writers swap the same old value at once.
func oneWinner(t *testing.T, c SwapCache) {
	t.Helper()
	key := t.Name() + ":race"
	if err := c.Set(t.Context(), key, []byte("old"), time.Minute); err != nil {
		t.Fatal(err)
	}
	var wg sync.WaitGroup
	var wins atomic.Int32
	for i := range 16 {
		wg.Go(func() {
			ok, err := c.CompareAndSwap(t.Context(), key, []byte("old"), []byte(strconv.Itoa(i)), time.Minute)
			if err != nil {
				t.Errorf("CompareAndSwap: %v", err)
			}
			if ok {
				wins.Add(1)
			}
		})
	}
	wg.Wait()
	if wins.Load() != 1 {
		t.Fatalf("%d writers won, want 1", wins.Load())
	}
}
