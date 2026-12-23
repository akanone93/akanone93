// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// counter keeps small values in the shared cache that parallel sessions change.
type counter struct{ cache Cache }

// errKeep ends an update that has nothing to change.
var errKeep = errors.New("session: the value stays as it is")

// tally is the value of a counter.
type tally struct {
	N int64 `json:"n"`
	// Until is when Plux asks the institution about a PIN again, and Unlock when
	// the institution said that its own lock ends, both in Unix milliseconds and
	// zero for none.
	Until  int64 `json:"until,omitempty"`
	Unlock int64 `json:"unlock,omitempty"`
}

// update changes a value by change, which sees the zero value when there is none
// and may be called again when another session was faster. An error of change ends
// the update and is returned as it is. Any failure of the cache is an error,
// because an attempt or a payment that was not counted must not happen.
func (c counter) update(ctx context.Context, key string, change func(*tally) (ttl time.Duration, err error)) error {
	for {
		if err := ctx.Err(); err != nil {
			return uncounted(err)
		}
		old, found, err := c.cache.Get(ctx, key)
		if err != nil {
			return uncounted(err)
		}
		var t tally
		if !found {
			old = nil
		} else if err := json.Unmarshal(old, &t); err != nil || old == nil {
			return uncounted(errors.New("the counter is not readable"))
		}
		ttl, err := change(&t)
		if err != nil {
			return err
		}
		next, err := json.Marshal(t)
		if err != nil {
			return uncounted(err)
		}
		done, err := c.cache.CompareAndSwap(ctx, key, old, next, ttl)
		if err != nil {
			return uncounted(err)
		}
		if done {
			return nil
		}
	}
}

func (c counter) clear(ctx context.Context, key string) error {
	if err := c.cache.Delete(ctx, key); err != nil {
		return fmt.Errorf("session: clear a counter: %w", err)
	}
	return nil
}

func uncounted(err error) error {
	return plxerr.Wrap(plxerr.TextSessionStateUnavailable, err, "the shared cache cannot count, so nothing that needs counting is done")
}
