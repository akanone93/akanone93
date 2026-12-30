// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"crypto/sha256"
	"crypto/subtle"
	"errors"
	"fmt"
	"log/slog"
	"maps"
	"slices"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/updatemeta"
)

const (
	// updateTimeout bounds the fetching and opening of a release. It goes on
	// when the caller who needed it has given up, for the next one.
	updateTimeout = 2 * time.Minute
	// fetchers is how many bundles of a release are fetched at the same time.
	fetchers = 4
)

// question is what is asked of the api role once for all who want to know:
// which release of a channel applies to everyone, or to one caller.
type question struct {
	ch     *channel
	caller Caller
}

// answer is the manifest that applies, and whether it is only for the caller
// who asked.
type answer struct {
	accepted *accepted
	varies   bool
}

// naming is a manifest of a channel by its ETag.
type naming struct {
	ch   *channel
	etag string
}

// opening is a release by its bundles and by the limits it is opened under.
type opening struct {
	id releaseID
	// content is the hash of the bundles. The same release has other ones after
	// the environment began to seal them.
	content [sha256.Size]byte
	// lowered are the limits it is opened under (bounds.lowered).
	lowered string
}

// incompatible is the refusal of a genuine release this runtime cannot run.
// It holds until there is another manifest.
type incompatible struct{ err error }

// Error returns the reason.
func (e *incompatible) Error() string { return e.err.Error() }

// Unwrap returns the reason.
func (e *incompatible) Unwrap() error { return e.err }

// applying returns the release that applies to a caller and that this runtime
// can run: the one the api role names, or the channel's own when the caller's
// is a candidate it cannot run, or the last one that served.
func (r *Releases) applying(ctx context.Context, ch *channel, caller Caller) (*accepted, error) {
	ans, err := r.ask(ctx, ch, caller)
	if err == nil && ans.accepted.refusal != nil && ans.varies && caller != (Caller{}) {
		ans, err = r.ask(ctx, ch, Caller{})
	}
	if err == nil {
		if err = ans.accepted.refusal; err == nil {
			return ans.accepted, nil
		}
	}
	if ctx.Err() != nil {
		return nil, unavailable(ctx.Err(), "the release of the channel did not arrive in time")
	}
	ch.mu.Lock()
	defer ch.mu.Unlock()
	if ch.last != nil {
		return ch.last, nil
	}
	return nil, unavailable(err, "the channel has no verified release this runtime can run")
}

// ask returns the answer for a caller. One that holds for everybody is reused
// for a while; a failure is not repeated for a while.
func (r *Releases) ask(ctx context.Context, ch *channel, caller Caller) (answer, error) {
	now := r.now()
	ch.mu.Lock()
	known, until, varies, failure, retry := ch.answer, ch.until, ch.varies, ch.failure, ch.retry
	ch.mu.Unlock()
	switch {
	case known != nil && now.Before(until):
		return answer{accepted: known}, nil
	case failure != nil && now.Before(retry):
		return answer{}, failure
	}
	q := question{ch: ch}
	if varies {
		q.caller = caller
	}
	update := func(ctx context.Context) (answer, error) { return r.update(ctx, ch, caller) }
	ans, began, err := r.asking.do(ctx, q, updateTimeout, update)
	if err == nil && ans.varies && !varies && !began {
		// Somebody else asked, and the answer turned out to be only theirs.
		q.caller = caller
		ans, _, err = r.asking.do(ctx, q, updateTimeout, update)
	}
	return ans, err
}

// update asks the api role and notes what it answers.
func (r *Releases) update(ctx context.Context, ch *channel, caller Caller) (answer, error) {
	epoch, err := r.client.current()
	if err != nil {
		return answer{}, err
	}
	ans, err := r.question(ctx, ch, caller, epoch)
	if err != nil {
		r.report(ctx, ch, "the channel could not be brought up to date; the last verified release goes on serving", err)
	}
	ch.mu.Lock()
	defer ch.mu.Unlock()
	switch {
	case !r.client.holds(epoch):
		return answer{}, unavailable(ErrRefused, "the api role refuses this server runtime")
	case err != nil:
		ch.answer, ch.failure, ch.retry = nil, err, r.now().Add(retryAfter)
		return answer{}, err
	}
	ch.answer, ch.failure, ch.varies = nil, nil, ans.varies
	if !ans.varies {
		ch.answer, ch.until = ans.accepted, r.now().Add(answerTTL)
	}
	return ans, nil
}

// question asks for the manifest and verifies it if it is a new one. A
// publication between the manifest and the metadata makes them disagree, so
// it is asked once more then.
func (r *Releases) question(ctx context.Context, ch *channel, caller Caller, epoch uint64) (answer, error) {
	ans, err := r.questionOnce(ctx, ch, caller, epoch)
	if errors.Is(err, updatemeta.ErrMismatch) {
		return r.questionOnce(ctx, ch, caller, epoch)
	}
	return ans, err
}

func (r *Releases) questionOnce(ctx context.Context, ch *channel, caller Caller, epoch uint64) (answer, error) {
	held := ch.holding(r.cache, r.bounds(ch.at))
	req := &runtimepb.GetManifestRequest{
		AppId: ch.at.app, EnvironmentId: ch.at.environment, Channel: ch.name, Held: slices.Sorted(maps.Keys(held)),
	}
	if caller != (Caller{}) {
		req.Caller = &runtimepb.Caller{UserHash: caller.UserHash, Locale: caller.Locale, Region: caller.Region}
	}
	res, err := r.client.manifest(ctx, req)
	if err != nil {
		return answer{}, err
	}
	if res.GetNoRelease() {
		return answer{}, plxerr.New(plxerr.TextReleaseUnavailable, "nothing has been published to the channel")
	}
	if a, ok := held[res.GetEtag()]; ok {
		r.refreshTimestamp(ctx, ch)
		if !ch.trust.newest(a.manifest.Version) {
			return answer{}, unverified("the api role names an older manifest than it gave before")
		}
		return answer{accepted: a, varies: res.GetVaries()}, nil
	}
	a, _, err := r.accepting.do(ctx, naming{ch: ch, etag: res.GetEtag()}, updateTimeout, func(ctx context.Context) (*accepted, error) {
		return r.accept(ctx, ch, res, epoch)
	})
	return answer{accepted: a, varies: res.GetVaries()}, err
}

// accept verifies a manifest and everything it names, in the order a device
// does (SEC-052).
func (r *Releases) accept(ctx context.Context, ch *channel, res *runtimepb.GetManifestResponse, epoch uint64) (*accepted, error) {
	if res.GetManifest() == nil {
		return nil, unverified("the api role names a manifest that this runtime does not hold")
	}
	if err := ch.trust.manifest(ctx, res.GetManifest()); err != nil {
		return nil, err
	}
	m, err := parseManifest(res.GetManifest().GetSigned(), ch.at, ch.name)
	if err != nil {
		return nil, err
	}
	within := r.bounds(ch.at)
	a := &accepted{etag: res.GetEtag(), manifest: m, lowered: within.lowered}
	if a.settings, err = readSettings(m.Config, res.GetConfig()); err != nil {
		return nil, err
	}
	a.opened, err = r.open(ctx, ch, m, res.GetContentKey(), within, epoch)
	var cannot *incompatible
	switch {
	case errors.As(err, &cannot):
		a.opened, a.refusal = nil, cannot.err
		r.metrics.updates.WithLabelValues(outcomeIncompatible).Inc()
		r.log.ErrorContext(ctx, "a release cannot run on this server runtime; the last compatible one goes on serving (CHN-010)",
			slog.String("app", ch.at.app), slog.String("environment", ch.at.key), slog.String("channel", ch.name),
			slog.Int64("release", a.sequence()), slog.String("error", err.Error()))
	case err != nil:
		return nil, err
	}
	r.hold(ch, a, epoch)
	return a, nil
}

// open returns the release a verified manifest names, from memory when it has
// the same bundles there, opened under the same limits.
func (r *Releases) open(ctx context.Context, ch *channel, m manifest, wrapped *runtimepb.WrappedKey, within bounds, epoch uint64) (*opened, error) {
	for _, b := range m.bundles() {
		for _, f := range b.RequiredFeatures {
			if f != bundle.FeatureConfidential && !r.features[f] {
				return nil, &incompatible{plxerr.New(plxerr.TextReleaseUnavailable, "bundle %q requires the feature %s, which this runtime lacks", b.Key, f)}
			}
		}
	}
	what := opening{id: releaseID{app: ch.at.app, environment: ch.at.environment, sequence: m.ReleaseSequence}, content: m.content(), lowered: within.lowered}
	if o, ok := r.cache.get(what); ok {
		return o, nil
	}
	o, _, err := r.opening.do(ctx, what, updateTimeout, func(ctx context.Context) (*opened, error) {
		src, err := r.fetch(ctx, ch, m, wrapped)
		if err != nil {
			return nil, err
		}
		rel, err := textrt.Open(src, textrt.Options{Limits: within.set, Features: func(f string) bool { return r.features[f] }})
		if err != nil {
			// The bundles are what was signed, so this does not change before
			// the limits do.
			return nil, &incompatible{fmt.Errorf("release: %w", err)}
		}
		o := &opened{opening: what, release: rel}
		r.cache.use(o, func() bool { return r.client.holds(epoch) })
		r.metrics.updates.WithLabelValues(outcomeOpened).Inc()
		r.log.InfoContext(ctx, "a release is ready to run", slog.String("app", ch.at.app), slog.String("environment", ch.at.key),
			slog.Int64("release", m.ReleaseSequence))
		return o, nil
	})
	return o, err
}

// fetch gets the bundles of a release, verified and in the clear, in memory.
func (r *Releases) fetch(ctx context.Context, ch *channel, m manifest, wrapped *runtimepb.WrappedKey) (textrt.Source, error) {
	parts := m.bundles()
	var key []byte
	if slices.ContainsFunc(parts, func(p pluginRef) bool { return p.sealed() }) {
		var err error
		key, err = unwrap(ctx, r.keys, wrapped, bundle.RuntimeKeyInfo(r.client.runtimeID, m.App, m.Environment, m.ReleaseSequence))
		if err != nil {
			return textrt.Source{}, err
		}
		defer clear(key)
	}
	ctx, cancel := context.WithCancelCause(ctx)
	defer cancel(nil)
	got := make([]textrt.Bundle, len(parts))
	slots := make(chan struct{}, fetchers)
	var wg sync.WaitGroup
	for i, p := range parts {
		wg.Go(func() {
			slots <- struct{}{}
			defer func() { <-slots }()
			var err error
			if got[i], err = r.fetchOne(ctx, ch, p, key); err != nil {
				cancel(err)
			}
		})
	}
	wg.Wait()
	if err := context.Cause(ctx); err != nil {
		return textrt.Source{}, fmt.Errorf("release: fetch release %d: %w", m.ReleaseSequence, err)
	}
	return textrt.Source{App: got[0], Plugins: got[1:], Sequence: m.ReleaseSequence, Environment: m.Environment}, nil
}

// fetchOne gets a bundle and compares it with the hash in the signed manifest
// before anything but its header is read. The hash covers the directory of
// the bundle and the directory the hash of each section, which are compared
// next. A confidential bundle is only then decrypted (SEC-053).
func (r *Releases) fetchOne(ctx context.Context, ch *channel, p pluginRef, key []byte) (textrt.Bundle, error) {
	want, ok := parseHash(p.Hash)
	if !ok {
		return textrt.Bundle{}, unverified("bundle %q has no valid hash in the manifest", p.Key)
	}
	data, err := r.client.bundle(ctx, &runtimepb.GetBundleRequest{AppId: ch.at.app, EnvironmentId: ch.at.environment, Sha256: want[:]}, p.Size)
	if err != nil {
		return textrt.Bundle{}, err
	}
	hash, err := bundle.HashOf(data)
	if err != nil || subtle.ConstantTimeCompare(hash[:], want[:]) != 1 {
		return textrt.Bundle{}, unverified("bundle %q does not have the hash the manifest names", p.Key)
	}
	if !p.sealed() {
		if _, err := bundle.ReadStructure(data); err != nil {
			return textrt.Bundle{}, fmt.Errorf("%w: bundle %q: %w", errUnverified, p.Key, err)
		}
		return textrt.Bundle{Key: p.Key, Hash: hash, Data: data}, nil
	}
	plain, err := bundle.Decrypt(data, key)
	if err != nil {
		return textrt.Bundle{}, fmt.Errorf("%w: bundle %q: %w", errUnverified, p.Key, err)
	}
	if hash, err = bundle.HashOf(plain); err != nil {
		return textrt.Bundle{}, fmt.Errorf("release: bundle %q: %w", p.Key, err)
	}
	return textrt.Bundle{Key: p.Key, Hash: hash, Data: plain}, nil
}
