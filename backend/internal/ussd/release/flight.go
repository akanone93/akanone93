// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"fmt"
	"sync"
	"time"
)

// flight is one piece of work that several callers wait for.
type flight[V any] struct {
	done  chan struct{}
	value V
	err   error
}

// flights runs the work for a key once, however many ask for it at the same
// time. The work goes on when the caller that began it gives up, because the
// others still wait. Its zero value is ready for use.
type flights[K comparable, V any] struct {
	mu      sync.Mutex
	running map[K]*flight[V]
}

// do returns the result of work for key and whether this call began it. The
// work gets at most the given time.
func (f *flights[K, V]) do(ctx context.Context, key K, most time.Duration, work func(context.Context) (V, error)) (value V, began bool, err error) {
	f.mu.Lock()
	fl, ok := f.running[key]
	if !ok {
		fl = &flight[V]{done: make(chan struct{})}
		if f.running == nil {
			f.running = map[K]*flight[V]{}
		}
		f.running[key] = fl
		working, cancel := context.WithTimeout(context.WithoutCancel(ctx), most)
		go func() {
			defer cancel()
			fl.value, fl.err = work(working)
			f.mu.Lock()
			delete(f.running, key)
			f.mu.Unlock()
			close(fl.done)
		}()
	}
	f.mu.Unlock()
	select {
	case <-fl.done:
		return fl.value, !ok, fl.err
	case <-ctx.Done():
		var none V
		return none, !ok, fmt.Errorf("release: %w", ctx.Err())
	}
}
