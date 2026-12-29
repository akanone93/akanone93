// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"crypto/sha256"
	"slices"
	"sync"

	"github.com/nightCode42/plux3/backend/internal/textrt"
)

// releaseID names a release of an app in an environment.
type releaseID struct {
	app, environment string
	sequence         int64
}

// opened is a release that is ready to run.
type opened struct {
	id releaseID
	// content is the hash of the bundles it was opened from. The same release
	// has other bundles after the environment began to seal them.
	content [sha256.Size]byte
	release *textrt.Release
}

// releaseCache keeps the releases of each app that were used last, up to
// ussd.releasesCached of them (CHN-033). One that is dropped stays usable for
// the sessions that have it. It is safe for concurrent use.
type releaseCache struct {
	most int

	mu sync.Mutex
	// apps holds the releases of an app, the one used last at the end.
	apps map[string][]*opened
}

func newReleaseCache(most int) *releaseCache {
	return &releaseCache{most: most, apps: map[string][]*opened{}}
}

// get returns the release with this content.
func (c *releaseCache) get(id releaseID, content [sha256.Size]byte) (*opened, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	for _, o := range c.apps[id.app] {
		if o.id == id && o.content == content {
			return o, true
		}
	}
	return nil, false
}

// use makes a release the one used last, adding it if it is not there, and
// drops the one that was not used for the longest time when there are too
// many. Nothing is added when keep says no; it is asked under the lock that
// clear takes.
func (c *releaseCache) use(o *opened, keep func() bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if !keep() {
		return
	}
	list := slices.DeleteFunc(c.apps[o.id.app], func(other *opened) bool { return other.id == o.id })
	list = append(list, o)
	if extra := len(list) - c.most; extra > 0 {
		list = slices.Delete(list, 0, extra)
	}
	c.apps[o.id.app] = list
}

// has reports whether a release is still kept.
func (c *releaseCache) has(o *opened) bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	return slices.Contains(c.apps[o.id.app], o)
}

// clear drops every release.
func (c *releaseCache) clear() {
	c.mu.Lock()
	defer c.mu.Unlock()
	clear(c.apps)
}

// size returns the number of releases kept.
func (c *releaseCache) size() int {
	c.mu.Lock()
	defer c.mu.Unlock()
	n := 0
	for _, list := range c.apps {
		n += len(list)
	}
	return n
}
