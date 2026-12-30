// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"crypto/sha256"
	"errors"
	"log/slog"
	"regexp"
	"slices"
	"sync"
	"time"

	"github.com/prometheus/client_golang/prometheus"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/updatemeta"
)

// Options says how releases are fetched and what is trusted.
type Options struct {
	// Client reaches the api role. Required.
	Client *Client
	// Keys open the content keys of confidential releases
	// (signing.RuntimeOnly). Required.
	Keys signing.RuntimeKeys
	// Limits are those of the installation, as the client has them. They bound
	// what is read and kept; the zero value is the client's.
	Limits limits.Set
	// Features are the features a bundle may require of the executor
	// (BND-008). A release that requires another is refused (CHN-010), as is
	// one with a text-channel feature that textrt does not have.
	Features []string
	// Roots pins the SHA-256 of the first root file of environments, by their
	// identifiers. RequireRoots refuses the environments that are not pinned.
	Roots        map[string][sha256.Size]byte
	RequireRoots bool
	// Poll is how often control documents are asked for; zero is 15 seconds.
	Poll time.Duration
	// Now is the clock; nil is time.Now.
	Now func() time.Time
	// Log receives no personal data and no key; nil discards.
	Log *slog.Logger
	// Registerer receives the metrics; nil uses a private registry.
	Registerer prometheus.Registerer
	// OnRevoked is called once each time the api role begins to refuse the
	// runtime, after everything held is gone: the role ends its sessions. It
	// must not call Releases.
	OnRevoked func()
}

// Ref names a release channel by the identifiers of its organisation, app and
// environment, and by its own key.
type Ref struct{ Organization, App, Environment, Channel string }

// Caller is what a rollout may place a person by. The zero value is nobody in
// particular, who gets the channel's own release.
type Caller struct {
	// UserHash is the UserHash of the person's NumberHash or end-user ID.
	UserHash string
	Locale   string
	// Region is the country of the short code.
	Region string
}

// Serving is a release for one caller at one moment.
type Serving struct {
	// Release stays valid however long a session uses it.
	Release  *textrt.Release
	Sequence int64
	Settings Settings
	Control  ControlView
	// Environment is the environment's key, which people outside Plux know it by.
	Environment string
}

// accepted is a manifest that has been verified, with what it leads to.
type accepted struct {
	etag     string
	manifest manifest
	settings Settings
	// lowered are the limits it was opened under (bounds.lowered).
	lowered string
	// opened is the release, or nil when this runtime cannot run it; refusal
	// then says why.
	opened  *opened
	refusal error
}

// sequence is the number of the release.
func (a *accepted) sequence() int64 { return a.manifest.ReleaseSequence }

// channel is a release channel the runtime serves.
type channel struct {
	at    place
	name  string
	trust *trust

	mu       sync.Mutex
	used     time.Time
	controls controls
	// held are the manifests the runtime does not ask for again.
	held []*accepted
	// last is what serves when there is nothing newer it can run (CHN-010).
	last *accepted
	// answer holds for every caller until the given time; varies says that
	// the last answer was only for the one who asked.
	answer *accepted
	until  time.Time
	varies bool
	// failure is why the last question had no usable answer, and retry when
	// the next one is asked.
	failure error
	retry   time.Time
	// reported is the control document whose rollback could not be followed.
	reported uint64
}

// answerTTL is how long an answer that does not vary serves every caller.
const answerTTL = 5 * time.Second

// Releases gives the callers of text channels their releases. It is safe for
// concurrent use.
type Releases struct {
	client    *Client
	keys      signing.RuntimeKeys
	limits    limits.Set
	features  map[string]bool
	roots     map[string][sha256.Size]byte
	required  bool
	poll      time.Duration
	now       func() time.Time
	log       *slog.Logger
	metrics   *metrics
	cache     *releaseCache
	onRevoked func()

	controlling flights[*channel, struct{}]
	asking      flights[question, answer]
	accepting   flights[naming, *accepted]
	opening     flights[opening, *opened]

	mu       sync.Mutex
	channels map[Ref]*channel
	// trusts stay for as long as the process runs.
	trusts map[string]*trust
}

// New returns the releases of a runtime. It makes no call; Run polls.
func New(o Options) (*Releases, error) {
	if o.Client == nil || o.Keys == nil {
		return nil, errors.New("release: the client and the runtime's keys are required")
	}
	if o.Limits.IsZero() {
		o.Limits = o.Client.limits
	}
	if o.Poll <= 0 {
		o.Poll = defaultPoll
	}
	if o.Now == nil {
		o.Now = time.Now
	}
	if o.Log == nil {
		o.Log = slog.New(slog.DiscardHandler)
	}
	if o.Registerer == nil {
		o.Registerer = prometheus.NewRegistry()
	}
	r := &Releases{
		client: o.Client, keys: o.Keys, limits: o.Limits, features: map[string]bool{}, roots: o.Roots, required: o.RequireRoots,
		poll: o.Poll, now: o.Now, log: o.Log, onRevoked: o.OnRevoked,
		cache:    newReleaseCache(int(o.Limits.Get(limits.UssdReleasesCached))),
		channels: map[Ref]*channel{}, trusts: map[string]*trust{},
	}
	for _, f := range o.Features {
		r.features[f] = true
	}
	var err error
	if r.metrics, err = newMetrics(o.Registerer, r.cache.size); err != nil {
		return nil, err
	}
	o.Client.onRefusal(r.forget)
	return r, nil
}

// forget drops everything but what is trusted: the api role refuses the
// runtime.
func (r *Releases) forget() {
	r.cache.clear()
	r.mu.Lock()
	clear(r.channels)
	r.mu.Unlock()
	r.metrics.updates.WithLabelValues(outcomeRefused).Inc()
	r.log.Error("the api role refuses this server runtime; its releases, keys and control documents are dropped (PLX-6309)")
	if r.onRevoked != nil {
		r.onRevoked()
	}
}

// userHashPattern is the form of a UserHash. Anything else could be a number.
var userHashPattern = regexp.MustCompile(`^[0-9a-f]{64}$`)

// For returns the release of a channel for a caller, with the control
// document in force. When the api role is away, or gives something that is
// not genuine or that this runtime cannot run, the last verified release goes
// on serving until the update metadata or the control document expires, which
// is PLX-4501. PLX-4502 means that there is no release this runtime can run.
func (r *Releases) For(ctx context.Context, ref Ref, caller Caller) (*Serving, error) {
	if caller.UserHash != "" && !userHashPattern.MatchString(caller.UserHash) {
		return nil, errors.New("release: the caller's hash is not a SHA-256 in hexadecimal")
	}
	epoch, ch, err := r.enter(ctx, ref)
	if err != nil {
		return nil, err
	}
	a, err := r.applying(ctx, ch, caller)
	if err != nil {
		return nil, err
	}
	a = r.forcedBack(ctx, ch, a)
	s, err := r.serve(ch, a, epoch)
	if err == nil {
		r.keepLast(ch, a, epoch)
	}
	return s, err
}

// Pinned returns the release a session began with. It is PLX-4502 when the
// runtime does not have it and the channel no longer gives it, and when the
// channel is forced back to an earlier one.
func (r *Releases) Pinned(ctx context.Context, ref Ref, sequence int64) (*Serving, error) {
	epoch, ch, err := r.enter(ctx, ref)
	if err != nil {
		return nil, err
	}
	a := ch.retained(sequence)
	if a == nil {
		if a, err = r.applying(ctx, ch, Caller{}); err != nil {
			return nil, err
		}
	}
	s, err := r.serve(ch, a, epoch)
	if err != nil {
		return nil, err
	}
	if to, forced := s.Control.ForcedRollback(); a.sequence() != sequence || forced && to < sequence {
		return nil, plxerr.New(plxerr.TextReleaseUnavailable, "release %d is no longer served on the channel", sequence)
	}
	return s, nil
}

// enter finds the channel and makes sure of its control document.
func (r *Releases) enter(ctx context.Context, ref Ref) (epoch uint64, ch *channel, err error) {
	if epoch, err = r.client.current(); err != nil {
		return 0, nil, err
	}
	if ch, err = r.channel(ctx, ref); err != nil {
		return 0, nil, err
	}
	return epoch, ch, r.freshControl(ctx, ch)
}

// channel returns the state of a channel, which is in use from now on.
func (r *Releases) channel(ctx context.Context, ref Ref) (*channel, error) {
	if ch := r.known(ref); ch != nil {
		return ch, nil
	}
	epoch, err := r.client.current()
	if err != nil {
		return nil, err
	}
	at, err := r.client.place(ctx, func(p place) bool {
		return p.environment == ref.Environment && p.app == ref.App && p.organization == ref.Organization
	})
	if err != nil {
		return nil, err
	}
	r.mu.Lock()
	defer r.mu.Unlock()
	if ch, ok := r.channels[ref]; ok {
		return ch, nil
	}
	t, ok := r.trusts[at.environment]
	if !ok {
		t = &trust{
			client: r.client, app: at.app, environment: at.environment, production: at.production, log: r.log, now: r.now, required: r.required,
			maxBytes: r.limits.Get(limits.UpdateMetadataBytes), busy: make(chan struct{}, 1),
		}
		if pin, ok := r.roots[at.environment]; ok {
			t.pin = &pin
		}
		r.trusts[at.environment] = t
	}
	ch := &channel{at: at, name: ref.Channel, trust: t, used: r.now()}
	if r.client.holds(epoch) {
		r.channels[ref] = ch
	}
	return ch, nil
}

// known returns a channel that is in use, or nil.
func (r *Releases) known(ref Ref) *channel {
	r.mu.Lock()
	ch := r.channels[ref]
	r.mu.Unlock()
	if ch != nil {
		ch.mu.Lock()
		ch.used = r.now()
		ch.mu.Unlock()
	}
	return ch
}

// inUse returns the channels that are polled. One that is not in use any more
// keeps its last state for as long as it could still serve.
func (r *Releases) inUse() []*channel {
	r.mu.Lock()
	defer r.mu.Unlock()
	var out []*channel
	now := r.now()
	for ref, ch := range r.channels {
		ch.mu.Lock()
		idle, usable := now.Sub(ch.used) >= idleAfter, ch.last != nil && !ch.controls.expired(now)
		ch.mu.Unlock()
		switch {
		case !idle:
			out = append(out, ch)
		case !usable || !ch.trust.valid():
			delete(r.channels, ref)
		}
	}
	return out
}

// retained returns the release with a sequence that the channel still has.
func (ch *channel) retained(sequence int64) *accepted {
	ch.mu.Lock()
	defer ch.mu.Unlock()
	for _, a := range ch.held {
		if a.sequence() == sequence && a.opened != nil {
			return a
		}
	}
	return nil
}

// forcedBack returns the release a forced rollback orders in place of a, when
// a is a later one. As on a device, it is taken from what is retained, and a
// rollback to a release that is not retained changes nothing but is reported.
func (r *Releases) forcedBack(ctx context.Context, ch *channel, a *accepted) *accepted {
	view := r.view(ch, a)
	to, ok := view.ForcedRollback()
	if !ok || a.sequence() <= to {
		return a
	}
	if earlier := ch.retained(to); earlier != nil {
		return earlier
	}
	ch.mu.Lock()
	again := ch.reported == view.Version()
	ch.reported = view.Version()
	ch.mu.Unlock()
	if !again {
		r.metrics.updates.WithLabelValues(outcomeNotRetained).Inc()
		r.log.ErrorContext(ctx, "the forced rollback names a release this runtime does not retain; the channel's release goes on serving",
			slog.String("app", ch.at.app), slog.String("environment", ch.at.key), slog.String("channel", ch.name),
			slog.Int64("rollback_to", to), slog.Int64("serving", a.sequence()))
	}
	return a
}

func (r *Releases) view(ch *channel, a *accepted) ControlView {
	ch.mu.Lock()
	defer ch.mu.Unlock()
	return ControlView{doc: ch.controls.doc, switches: a.manifest.Control, now: r.now}
}

// serve gives out a release, if what vouches for it still holds.
func (r *Releases) serve(ch *channel, a *accepted, epoch uint64) (*Serving, error) {
	if !ch.trust.valid() {
		return nil, unavailable(updatemeta.ErrExpired, "the update metadata of the environment has expired")
	}
	r.cache.use(a.opened, func() bool { return r.client.holds(epoch) })
	if !r.client.holds(epoch) {
		return nil, unavailable(ErrRefused, "the api role refuses this server runtime")
	}
	return &Serving{Release: a.opened.release, Sequence: a.sequence(), Settings: a.settings, Control: r.view(ch, a), Environment: ch.at.key}, nil
}

// keepLast makes a the release that serves when there is no newer one. While
// the channel serves a rollout, that is the earlier of its two releases: a
// failure must not put more people into the rollout.
func (r *Releases) keepLast(ch *channel, a *accepted, epoch uint64) {
	ch.mu.Lock()
	defer ch.mu.Unlock()
	last := ch.last
	if last != nil && ch.varies && a.manifest.Version <= last.manifest.Version && a.sequence() >= last.sequence() {
		return
	}
	if r.client.holds(epoch) {
		ch.last = a
	}
}

// holding returns the manifests that need not be sent again, by their ETags.
// A manifest is only held together with its release: the content key of a
// confidential one comes with the manifest and is not kept.
//
// One that was opened under other limits than the app has now is asked for
// again, which has it opened anew. The sessions that run on it may finish.
func (ch *channel) holding(c *releaseCache, now bounds) map[string]*accepted {
	ch.mu.Lock()
	defer ch.mu.Unlock()
	out := make(map[string]*accepted, len(ch.held))
	for _, a := range ch.held {
		if a.lowered == now.lowered && (a == ch.last || a.opened == nil || c.has(a.opened)) {
			out[a.etag] = a
		}
	}
	return out
}

// hold keeps a verified manifest in place of the one its release had before.
func (r *Releases) hold(ch *channel, a *accepted, epoch uint64) {
	ch.mu.Lock()
	defer ch.mu.Unlock()
	if !r.client.holds(epoch) {
		return
	}
	ch.held = append(slices.DeleteFunc(ch.held, func(h *accepted) bool {
		return h.sequence() == a.sequence() || h != ch.last && h.opened != nil && !r.cache.has(h.opened)
	}), a)
	// Releases the runtime cannot run are not in the cache; as many of them
	// are remembered as releases it can run.
	if i := 0; len(ch.held) > 2*r.cache.most {
		if ch.held[0] == ch.last {
			i = 1
		}
		ch.held = slices.Delete(ch.held, i, i+1)
	}
}
