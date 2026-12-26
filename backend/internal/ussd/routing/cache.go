// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package routing

import (
	"sync"
	"time"
)

// cache keeps values for a fixed time and never more than a fixed number of
// them, whatever is dialled. It is safe for concurrent use.
type cache[K comparable, V any] struct {
	most int
	ttl  time.Duration
	now  func() time.Time

	mu    sync.Mutex
	items map[K]item[V]
}

// item is a value and when it stops being served.
type item[V any] struct {
	value V
	until time.Time
}

// newCache returns an empty cache.
func newCache[K comparable, V any](most int, ttl time.Duration, now func() time.Time) *cache[K, V] {
	return &cache[K, V]{most: most, ttl: ttl, now: now, items: map[K]item[V]{}}
}

// get returns a value that is still fresh.
func (c *cache[K, V]) get(k K) (V, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	it, ok := c.items[k]
	if !ok || !c.now().Before(it.until) {
		var none V
		return none, false
	}
	return it.value, true
}

// put keeps a value. When the cache is full it drops what has expired and, if
// nothing has, the value that expires first.
func (c *cache[K, V]) put(k K, v V) {
	c.mu.Lock()
	defer c.mu.Unlock()
	now := c.now()
	if _, known := c.items[k]; !known && len(c.items) >= c.most {
		c.makeRoom(now)
	}
	c.items[k] = item[V]{value: v, until: now.Add(c.ttl)}
}

// makeRoom removes at least one value of a full cache.
func (c *cache[K, V]) makeRoom(now time.Time) {
	var oldest K
	var until time.Time
	for k, it := range c.items {
		if !now.Before(it.until) {
			delete(c.items, k)
			continue
		}
		if until.IsZero() || it.until.Before(until) {
			oldest, until = k, it.until
		}
	}
	if len(c.items) >= c.most {
		delete(c.items, oldest)
	}
}
