// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ussdbench_test

import (
	"context"
	"encoding/json"
	"fmt"
	"os"
	"slices"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/sim"
)

// The budgets of NFR-050 and NFR-052.
const (
	wantRate = 1000
	wantP95  = 150 * time.Millisecond
)

// press does one key press and returns the screen and Plux's own time.
type press func(ctx context.Context, send func(context.Context) (adapter.Reply, error)) (adapter.Reply, error)

// flow is one person's whole session: dial, the list of tasks, the call to
// the backend, the PIN, the result and the end.
func flow(ctx context.Context, op *sim.Adapter, msisdn, code string, do press) error {
	var id string
	reply, err := do(ctx, func(ctx context.Context) (r adapter.Reply, err error) {
		id, r, err = op.Dial(ctx, msisdn, "*"+code+"#")
		return r, err
	})
	if err != nil {
		return fmt.Errorf("dial: %w", err)
	}
	say := func(text, want string) error {
		reply, err = do(ctx, func(ctx context.Context) (adapter.Reply, error) { return op.Send(ctx, id, text) })
		if err != nil || !strings.Contains(reply.Text, want) {
			return fmt.Errorf("no %q after a reply (%w):\n%s", want, err, reply.Text)
		}
		return nil
	}
	add, err := option(reply.Text, "Add")
	if err != nil {
		return err
	}
	if err := say(add, "To confirm"); err != nil {
		return err
	}
	if err := say(pin, "It is done"); err != nil {
		return err
	}
	if _, err := do(ctx, func(ctx context.Context) (adapter.Reply, error) { return adapter.Reply{}, op.Hang(ctx, id) }); err != nil {
		return fmt.Errorf("hang up: %w", err)
	}
	return nil
}

func simulator(t testing.TB, h adapter.Handler) *sim.Adapter {
	t.Helper()
	op := sim.New(adapter.Config{ID: "bench"})
	op.Attach(h)
	return op
}

// The flow the benchmark measures works, and the backend is asked once.
//
// Verifies: NFR-052.
func TestFullFlow_NFR_052(t *testing.T) {
	t.Parallel()
	u := newUpstream(time.Millisecond)
	op := simulator(t, newHandler(t, instance{release: bankRelease(t), upstream: u}))
	var presses int
	err := flow(t.Context(), op, "+251900000001", "847", func(ctx context.Context, send func(context.Context) (adapter.Reply, error)) (adapter.Reply, error) {
		presses++
		return send(ctx)
	})
	if err != nil {
		t.Fatal(err)
	}
	if effects, requests := u.counts(); effects != 1 || requests != 1 || presses != 4 {
		t.Errorf("%d effects of %d requests in %d key presses", effects, requests, presses)
	}
}

func setting(name string, otherwise int) int {
	if n, err := strconv.Atoi(os.Getenv(name)); err == nil && n > 0 {
		return n
	}
	return otherwise
}

func percentile(sorted []time.Duration, p int) time.Duration {
	return sorted[min(len(sorted)-1, len(sorted)*p/100)]
}

// TestBenchKeyPresses offers key presses at a fixed rate (PLUX_BENCH_USSD_RATE,
// per second) for PLUX_BENCH_USSD_SECONDS and prints the rate that was served
// and Plux's time per press as JSON. It fails below NFR-050 and above NFR-052.
//
// Verifies: NFR-050, NFR-051, NFR-052.
func TestBenchKeyPresses_NFR_050(t *testing.T) {
	if os.Getenv("PLUX_BENCH_USSD") == "" {
		t.Skip("a benchmark: run make bench-ussd")
	}
	rate, seconds := setting("PLUX_BENCH_USSD_RATE", wantRate), setting("PLUX_BENCH_USSD_SECONDS", 20)
	delay := time.Duration(setting("PLUX_BENCH_USSD_UPSTREAM_MS", 100)) * time.Millisecond
	u := newUpstream(delay)
	op := simulator(t, newHandler(t, instance{release: bankRelease(t), upstream: u}))

	// A token is one key press that is due.
	due := make(chan struct{}, rate)
	ctx, cancel := context.WithTimeout(t.Context(), time.Duration(seconds)*time.Second)
	defer cancel()
	go func() {
		started, issued := time.Now(), 0
		tick := time.NewTicker(time.Millisecond)
		defer tick.Stop()
		for {
			select {
			case <-ctx.Done():
				close(due)
				return
			case <-tick.C:
			}
			for ; issued < int(time.Since(started).Seconds()*float64(rate)); issued++ {
				select {
				case due <- struct{}{}:
				default: // The server is behind: the press is lost to the rate.
				}
			}
		}
	}()

	var (
		mu    sync.Mutex
		times []time.Duration
		wg    sync.WaitGroup
	)
	do := func(ctx context.Context, send func(context.Context) (adapter.Reply, error)) (adapter.Reply, error) {
		<-due
		var w atomic.Int64
		started := time.Now()
		reply, err := send(context.WithValue(ctx, waited{}, &w))
		own := time.Since(started) - time.Duration(w.Load())
		mu.Lock()
		times = append(times, own)
		mu.Unlock()
		return reply, err
	}
	started := time.Now()
	// Everybody is new, on one of ten codes: the limits per number and per
	// code are not what is measured (USSD-040).
	var people atomic.Int64
	for range setting("PLUX_BENCH_USSD_PEOPLE", 200) {
		wg.Go(func() {
			// A flow that has begun is finished, also after the last token.
			for ctx.Err() == nil {
				n := people.Add(1)
				if err := flow(context.WithoutCancel(ctx), op, fmt.Sprintf("+2519%08d", n), strconv.FormatInt(840+n%10, 10), do); err != nil {
					t.Error(err)
					return
				}
			}
		})
	}
	wg.Wait()
	elapsed := time.Since(started)
	slices.Sort(times)
	if len(times) == 0 {
		t.Fatal("no key press was served")
	}
	served := float64(len(times)) / elapsed.Seconds()
	p95 := percentile(times, 95)
	ms := func(d time.Duration) float64 { return float64(d.Microseconds()) / 1000 }
	out, err := json.Marshal(map[string]any{
		"offeredPerSecond": rate, "servedPerSecond": served, "keyPresses": len(times), "upstreamDelayMs": delay.Milliseconds(),
		"p50Ms": ms(percentile(times, 50)), "p95Ms": ms(p95), "p99Ms": ms(percentile(times, 99)),
	})
	if err != nil {
		t.Fatal(err)
	}
	t.Log(string(out))
	if served < 0.95*wantRate && rate >= wantRate {
		t.Errorf("%.0f key presses a second were served, NFR-050 wants %d", served, wantRate)
	}
	if p95 > wantP95 {
		t.Errorf("p95 is %v, NFR-052 allows %v", p95, wantP95)
	}
}
