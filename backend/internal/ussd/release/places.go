// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"sync"
	"sync/atomic"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
)

// place is an environment the runtime may serve. Manifests and control
// documents name it by its key.
type place struct {
	organization, app, environment, key string
	// production says that no development key may have signed what it serves.
	production bool
}

// places are the environments the api role lists for the runtime. What is not
// among them is never asked for: the api role would refuse the call as it
// refuses a revoked runtime, and the sessions of every other app would end
// for a short code that leads to the wrong one.
type places struct {
	asking flights[struct{}, struct{}]

	mu sync.Mutex
	// byEnvironment is nil until the api role has answered.
	byEnvironment map[string]place
	// next is when an unknown environment is worth another question.
	next time.Time

	// bounds are the limits of the apps that have any of their own. They stay
	// when the rest is dropped: what was lowered is lowered until the api role
	// says otherwise.
	bounds atomic.Pointer[map[appRef]bounds]
}

func (p *places) clear() {
	p.mu.Lock()
	defer p.mu.Unlock()
	p.byEnvironment, p.next = nil, time.Time{}
}

// find returns the first place that matches and whether the api role should
// be asked when there is none.
func (p *places) find(now time.Time, match func(place) bool) (found place, ok, ask bool) {
	p.mu.Lock()
	defer p.mu.Unlock()
	for _, pl := range p.byEnvironment {
		if match(pl) {
			return pl, true, false
		}
	}
	return place{}, false, !now.Before(p.next)
}

// place finds an environment of the runtime.
func (c *Client) place(ctx context.Context, match func(place) bool) (place, error) {
	found, ok, ask := c.places.find(c.now(), match)
	if !ok && ask {
		_, _, err := c.places.asking.do(ctx, struct{}{}, callTimeout, func(ctx context.Context) (struct{}, error) {
			return struct{}{}, c.list(ctx)
		})
		if err != nil {
			return place{}, unavailable(err, "the environments of this server runtime are not known")
		}
		found, ok, _ = c.places.find(c.now(), match)
	}
	if !ok {
		return place{}, plxerr.New(plxerr.TextReleaseUnavailable, "this server runtime is not enrolled for the app and the environment")
	}
	return found, nil
}

// list asks for the environments.
func (c *Client) list(ctx context.Context) error {
	epoch, err := c.current()
	if err != nil {
		return err
	}
	res, err := call(ctx, c, runtimepbconnect.RuntimeSyncServiceListEnvironmentsProcedure, &runtimepb.ListEnvironmentsRequest{}, c.rpc.ListEnvironments)
	if err != nil {
		return err
	}
	all := make(map[string]place, len(res.GetEnvironments()))
	for _, e := range res.GetEnvironments() {
		all[e.GetEnvironmentId()] = place{organization: e.GetOrganizationId(), app: e.GetAppId(), environment: e.GetEnvironmentId(), key: e.GetKey(), production: e.GetProduction()}
	}
	lowered := boundsOf(c.limits, res.GetEnvironments())
	c.places.mu.Lock()
	defer c.places.mu.Unlock()
	// The epoch is read under the lock clear takes after it has changed.
	if c.holds(epoch) {
		c.places.byEnvironment, c.places.next = all, c.now().Add(retryAfter)
		c.places.bounds.Store(&lowered)
	}
	return nil
}
