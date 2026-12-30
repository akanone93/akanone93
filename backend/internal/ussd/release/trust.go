// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/base64"
	"encoding/hex"
	"errors"
	"fmt"
	"log/slog"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/controldoc"
	"github.com/nightCode42/plux3/backend/internal/runtimepb"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/updatemeta"
)

// trust is what the process has verified of one environment's update
// metadata. It outlives a refusal of the runtime: a root is trusted on first
// use only once, and a version never goes back while the process runs
// (SEC-050, SEC-051).
type trust struct {
	client      *Client
	app         string
	environment string
	log         *slog.Logger
	now         func() time.Time
	maxBytes    int64
	// pin is the SHA-256 of the first root, nil for trust on first use, which
	// required forbids.
	pin      *[sha256.Size]byte
	required bool
	// production makes everything a development key signed refused (SEC-056).
	production bool

	// busy holds one token, which whoever talks to the api role has. The
	// fields below change only then, and only under mu.
	busy chan struct{}

	mu   sync.Mutex
	root *updatemeta.Root
	// kinds says of each key the environment signs with whether it is a
	// production key. It is learned anew each time the roots are followed.
	kinds    map[string]string
	floor    updatemeta.Floor
	controls map[string]int64
	// expires is the expiry of the newest timestamp, and checked is when it
	// was fetched.
	expires, checked time.Time
}

// fetch reads a file of the metadata; found is false when there is none.
func (t *trust) fetch(ctx context.Context, name string) (raw []byte, found bool, err error) {
	res, err := t.client.metadata(ctx, &runtimepb.GetMetadataRequest{AppId: t.app, EnvironmentId: t.environment, Name: name})
	switch {
	case isMissing(err):
		return nil, false, nil
	case err != nil:
		return nil, false, err
	}
	if strings.HasSuffix(name, rootSuffix) {
		if err := t.learn(res.GetKeyEnvironments()); err != nil {
			return nil, false, err
		}
	}
	switch {
	case res.GetMissing():
		return nil, false, nil
	case int64(len(res.GetDocument())) > t.maxBytes:
		return nil, false, unverified("%s has more than %d bytes (%s)", name, t.maxBytes, limits.UpdateMetadataBytes)
	}
	return res.GetDocument(), true, nil
}

// rootSuffix ends the name of every root file.
const rootSuffix = ".root.json"

// learn notes which keys are production keys. As on a device, one key of a
// production environment that is not refuses the environment (SEC-056).
func (t *trust) learn(kinds map[string]string) error {
	if t.production {
		for id, kind := range kinds {
			if kind != updatemeta.EnvProduction {
				return fmt.Errorf("release: the environment %s lists the key %s: %w", t.environment, id, updatemeta.ErrDevelopmentKey)
			}
		}
	}
	t.mu.Lock()
	defer t.mu.Unlock()
	t.kinds = kinds
	return nil
}

// need is fetch for a file the environment must have.
func (t *trust) need(ctx context.Context, name string) ([]byte, error) {
	raw, found, err := t.fetch(ctx, name)
	if err == nil && !found {
		return nil, unverified("the environment has no %s", name)
	}
	return raw, err
}

// under runs action with the verifier of the trusted root, one call at a
// time. The chain of roots is followed first when no root is trusted yet or
// the trusted one has expired, and once more when too few of its keys signed
// or one is not known to be a production key, since the keys may have been
// rotated. A root keeps its trust even when the action fails.
func (t *trust) under(ctx context.Context, action func(updatemeta.Verifier) error) error {
	select {
	case t.busy <- struct{}{}:
		defer func() { <-t.busy }()
	case <-ctx.Done():
		return fmt.Errorf("release: %w", ctx.Err())
	}
	followed := false
	if t.root == nil || !t.rootValid() {
		if err := t.follow(ctx); err != nil {
			return err
		}
		followed = true
	}
	err := action(t.verifier())
	if err == nil || followed || !errors.Is(err, updatemeta.ErrThreshold) && !errors.Is(err, updatemeta.ErrDevelopmentKey) {
		return err
	}
	if err := t.follow(ctx); err != nil {
		return err
	}
	return action(t.verifier())
}

func (t *trust) verifier() updatemeta.Verifier {
	return updatemeta.Verifier{Root: *t.root, Production: t.production, KeyEnvironments: t.kinds, Floor: t.floor, Now: t.now()}
}

// rootValid reports whether the trusted root has not expired.
func (t *trust) rootValid() bool {
	_, err := updatemeta.RootChain(*t.root, nil, t.now())
	return err == nil
}

// follow trusts the first root if none is trusted yet and then each root that
// replaces the one before it, until there is no next one.
func (t *trust) follow(ctx context.Context) error {
	if t.root == nil {
		if err := t.first(ctx); err != nil {
			return err
		}
	}
	for {
		raw, found, err := t.fetch(ctx, strconv.FormatInt(t.root.Version+1, 10)+rootSuffix)
		if err != nil {
			return err
		}
		if !found {
			break
		}
		next, _, err := updatemeta.NextRoot(*t.root, raw)
		if err != nil {
			return fmt.Errorf("release: %w", err)
		}
		t.trustRoot(next)
	}
	if _, err := updatemeta.RootChain(*t.root, nil, t.now()); err != nil {
		return fmt.Errorf("release: %w", err)
	}
	return nil
}

func (t *trust) trustRoot(r updatemeta.Root) {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.root = &r
}

// first trusts the first root: the pinned one, or the one the api role gives
// over the internal channel.
func (t *trust) first(ctx context.Context) error {
	if t.pin == nil && t.required {
		return unverified("the environment %s has no root in ussd.trustedRoots, and ussd.requireTrustedRoots is set", t.environment)
	}
	raw, err := t.need(ctx, "1"+rootSuffix)
	if err != nil {
		return err
	}
	sum := sha256.Sum256(raw)
	if t.pin != nil && subtle.ConstantTimeCompare(sum[:], t.pin[:]) != 1 {
		return unverified("the first root of the environment %s is not the one ussd.trustedRoots pins", t.environment)
	}
	root, _, err := updatemeta.FirstRoot(raw)
	if err != nil {
		return fmt.Errorf("release: %w", err)
	}
	if t.pin == nil {
		t.log.InfoContext(ctx, "the first root of an environment is trusted on first use; pin it in ussd.trustedRoots",
			slog.String("environment", t.environment), slog.String("sha256", hex.EncodeToString(sum[:])))
	}
	t.trustRoot(root)
	return nil
}

// manifest verifies the signatures of a manifest and that it is the newest:
// the timestamp names the snapshot, and the snapshot the manifest's version.
func (t *trust) manifest(ctx context.Context, m *runtimepb.Manifest) error {
	sigs := make([]updatemeta.Signature, len(m.GetSignatures()))
	for i, s := range m.GetSignatures() {
		sigs[i] = updatemeta.Signature{KeyID: s.GetKeyId(), Alg: s.GetAlg(), Sig: base64.StdEncoding.EncodeToString(s.GetSignature())}
	}
	return t.under(ctx, func(v updatemeta.Verifier) error {
		ts, err := t.timestamp(ctx, v)
		if err != nil {
			return err
		}
		raw, err := t.need(ctx, strconv.FormatInt(ts.Meta.Snapshot.Version, 10)+".snapshot.json")
		if err != nil {
			return err
		}
		snap, err := v.Snapshot(raw, ts)
		if err != nil {
			return fmt.Errorf("release: snapshot: %w", err)
		}
		targets, err := v.Targets(m.GetSigned(), sigs, snap)
		if err != nil {
			return fmt.Errorf("release: manifest: %w", err)
		}
		t.accept(ts, updatemeta.Floor{Timestamp: ts.Version, Snapshot: snap.Version, Targets: targets.Version})
		return nil
	})
}

// timestamp fetches and verifies the timestamp.
func (t *trust) timestamp(ctx context.Context, v updatemeta.Verifier) (updatemeta.Timestamp, error) {
	raw, err := t.need(ctx, "timestamp.json")
	if err != nil {
		return updatemeta.Timestamp{}, err
	}
	ts, err := v.Timestamp(raw)
	if err != nil {
		return updatemeta.Timestamp{}, fmt.Errorf("release: %w", err)
	}
	return ts, nil
}

// refresh verifies the newest timestamp unless one was fetched within age, so
// that an api role that keeps answering with an old release is noticed.
func (t *trust) refresh(ctx context.Context, age time.Duration) error {
	t.mu.Lock()
	fresh := t.now().Sub(t.checked) < age
	t.mu.Unlock()
	if fresh {
		return nil
	}
	return t.under(ctx, func(v updatemeta.Verifier) error {
		ts, err := t.timestamp(ctx, v)
		if err != nil {
			return err
		}
		t.accept(ts, updatemeta.Floor{Timestamp: ts.Version})
		return nil
	})
}

// accept raises the versions below which nothing is accepted any more.
func (t *trust) accept(ts updatemeta.Timestamp, f updatemeta.Floor) {
	// ParseTimestamp has checked the form.
	expires, _ := time.Parse(time.RFC3339, ts.Expires)
	t.mu.Lock()
	defer t.mu.Unlock()
	t.floor.Timestamp = max(t.floor.Timestamp, f.Timestamp)
	t.floor.Snapshot = max(t.floor.Snapshot, f.Snapshot)
	t.floor.Targets = max(t.floor.Targets, f.Targets)
	t.expires, t.checked = expires, t.now()
}

// newest reports whether a manifest version is still the newest one verified
// for the environment. Every publication signs the manifests of all channels
// again, so an older one is one the api role should not give any more.
func (t *trust) newest(version int64) bool {
	t.mu.Lock()
	defer t.mu.Unlock()
	return version >= t.floor.Targets
}

// valid reports whether the newest timestamp has not expired.
func (t *trust) valid() bool {
	t.mu.Lock()
	defer t.mu.Unlock()
	return t.now().Before(t.expires)
}

// control verifies the control document of a channel.
func (t *trust) control(ctx context.Context, raw []byte, scope updatemeta.ControlScope) (controldoc.Document, error) {
	if int64(len(raw)) > t.maxBytes {
		return controldoc.Document{}, unverified("the control document has more than %d bytes (%s)", t.maxBytes, limits.UpdateMetadataBytes)
	}
	var doc controldoc.Document
	err := t.under(ctx, func(v updatemeta.Verifier) error {
		v.Floor.Control = t.controls[scope.Channel]
		d, err := v.Control(raw, scope)
		if err != nil {
			return fmt.Errorf("release: %w", err)
		}
		t.mu.Lock()
		defer t.mu.Unlock()
		if t.controls == nil {
			t.controls = map[string]int64{}
		}
		t.controls[scope.Channel] = int64(d.Version) //nolint:gosec // G115: the verifier compared it with the header's int64
		doc = d
		return nil
	})
	return doc, err
}
