// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package textchan

import (
	"context"
	"fmt"
	"sync"
)

// tracker counts the work in progress. A sync.WaitGroup cannot stand in for
// it: contacts may still arrive while a drain waits.
type tracker struct {
	mu   sync.Mutex
	n    int
	idle chan struct{}
}

func (t *tracker) add() {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.n++
}

func (t *tracker) done() {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.n--
	if t.n == 0 && t.idle != nil {
		close(t.idle)
		t.idle = nil
	}
}

// goes runs f in a goroutine that counts as work.
func (t *tracker) goes(f func()) {
	t.add()
	go func() {
		defer t.done()
		f()
	}()
}

// wait returns once there is no work, or with an error when ctx ends first.
func (t *tracker) wait(ctx context.Context) error {
	t.mu.Lock()
	if t.n == 0 {
		t.mu.Unlock()
		return nil
	}
	if t.idle == nil {
		t.idle = make(chan struct{})
	}
	idle := t.idle
	t.mu.Unlock()
	select {
	case <-idle:
		return nil
	case <-ctx.Done():
		return fmt.Errorf("textchan: text sessions are still at work: %w", ctx.Err())
	}
}
