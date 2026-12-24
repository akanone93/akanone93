// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package sessions

import (
	"context"
	"encoding/base64"
	"strconv"
	"sync/atomic"
	"time"

	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/textchan"
)

// guard keeps a flood of dials from taking the answers of the people who are
// in a session (USSD-040). The rates are counted in the shared cache for all
// instances together, and the running requests in this process. Only a new
// session is ever turned away.
type guard struct {
	cache textchan.Cache
	index index
	now   func() time.Time

	perSecond, perHour int64

	most    int64
	running atomic.Int64
}

func newGuard(o Options, x index) *guard {
	g := &guard{
		cache: o.Cache, index: x, now: o.Now, most: int64(o.MaxRunning),
		perSecond: o.Limits.Get(limits.UssdRequestsPerSecondPerCode), perHour: o.Limits.Get(limits.UssdSessionsPerNumberPerHour),
	}
	if g.most <= 0 {
		// As many as one code may bring in the time Plux has for an answer.
		// More than that is work that piles up.
		g.most = max(1, g.perSecond*o.Limits.Get(limits.UssdResponseBudget)/1000)
	}
	return g
}

// full says that this process has as much to do as it can answer in time.
func (g *guard) full() bool { return g.running.Load() > g.most }

// request counts a request to a short code and says whether there is room for
// a new session.
func (g *guard) request(ctx context.Context, adapterID, code string) (bool, error) {
	return g.count(ctx, "rate", g.perSecond, time.Second, adapterID, code)
}

// session counts a session of a person, by their pseudonym in the app, and
// says whether they may have it.
func (g *guard) session(ctx context.Context, person string) (bool, error) {
	return g.count(ctx, "sessions", g.perHour, time.Hour, person)
}

// count adds one to what the parts name in the current span of time.
func (g *guard) count(ctx context.Context, what string, most int64, span time.Duration, parts ...string) (bool, error) {
	key := "ussd-" + what + ":" + base64.RawURLEncoding.EncodeToString(g.index.mac(append([]string{what}, parts...)...)) +
		":" + strconv.FormatInt(g.now().UnixNano()/int64(span), 10)
	n, err := g.cache.Increment(ctx, key, 2*span)
	if err != nil {
		return false, unavailable(err, "the sessions could not be counted")
	}
	return n <= most, nil
}
