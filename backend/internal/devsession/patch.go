// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package devsession

import (
	"bytes"
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"maps"
	"slices"
	"strings"
	"sync"
	"testing/fstest"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"
	"google.golang.org/protobuf/proto"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/compiler/incremental"
	"github.com/nightCode42/plux3/backend/internal/document"
	"github.com/nightCode42/plux3/backend/internal/pluxv1"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/jcs"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// sequenceSpace is the number of the development sequence the bundles of a
// session belong to: the session's own, apart from every release sequence.
const sequenceSpace = 1

// defaultChannel is the channel a development manifest names unless the
// options say otherwise (REL-005).
const defaultChannel = "production"

// ErrDeviceOffline is what a Deliverer returns for a device whose socket is
// closed; the device receives the current draft when it reconnects.
var ErrDeviceOffline = errors.New("devsession: the device is not connected")

// Deliverer sends a frame to one paired device of a session (DEV-010). It
// must not retain or modify the frame after it returns; the service gives
// every device its own copy.
type Deliverer interface {
	Deliver(sessionID, deviceID string, frame *pluxv1.DevServerFrame) error
}

// DraftSource reads an app's current draft as the file set the compiler
// reads, in the transaction it is given. document.Service.DraftFiles is one.
type DraftSource interface {
	DraftFiles(ctx context.Context, tx pgx.Tx, appID string) (fstest.MapFS, error)
}

// CompileOptionsFunc returns the compiler options of an environment of an
// app; the service sets the development mode itself. release.Service's
// CompileOptions is one.
type CompileOptionsFunc func(ctx context.Context, tx pgx.Tx, organizationID, appID, environmentID string) (compiler.Options, error)

// ManifestSigner signs a canonical manifest with the environment's key and
// records the key's public half. release.Service is one; it is the only way
// a dev bundle is signed (SEC-056).
type ManifestSigner interface {
	SignDocument(ctx context.Context, q *dbgen.Queries, env dbgen.Environment, canonical []byte) ([]release.ManifestSignature, error)
}

// FileStore stores the files a compilation made (the icon fonts) under their
// content address, where devices download them by the hash their signed
// bundles list (ADR-0117). release.Service is one: the path a publish
// stores them by.
type FileStore interface {
	StoreCompiledFiles(ctx context.Context, files map[[sha256.Size]byte][]byte) error
}

var (
	_ DraftSource    = (*document.Service)(nil)
	_ ManifestSigner = (*release.Service)(nil)
	_ KeyCertifier   = (*release.Service)(nil)
	_ FileStore      = (*release.Service)(nil)
)

// DocumentPatch is a JSON Patch to one document of the session's draft.
type DocumentPatch struct {
	// PluginID names the plugin the document belongs to, "" for the app's;
	// the document is found by Path, which holds the plugin's key.
	PluginID string
	// Path is the document's path in the project layout.
	Path string
	Ops  []document.Op
	// IfRevision is the revision of the document the writer last read, as
	// the session counts them; zero skips the check.
	IfRevision int64
}

// Timings is how long the stages of a push took (NFR-030).
type Timings struct {
	Compile, Sign, Deliver time.Duration
}

// PushResult is the outcome of a push.
type PushResult struct {
	// BundleSHA256 is the hash of the signed manifest that was pushed,
	// lower-case hex; the manifest names every bundle.
	BundleSHA256 string
	// BundleSequence is the bundle's number in the session's sequence.
	BundleSequence uint64
	// Results holds one entry per paired device.
	Results []*pluxv1.DevPatchResult
	// Diagnostics are the findings of compilation: the errors of a refused
	// patch, the warnings of an applied one.
	Diagnostics plxerr.Diagnostics
	// Full says the whole project had to be compiled, and Recompiled lists
	// the files that were recompiled otherwise (CMP-051).
	Full       bool
	Recompiled []string
	// Timings are the durations of compiling, signing and delivering.
	Timings Timings
}

// draftState is a replica's cache of a live session: its draft, the
// incremental compiler's cache and the bundles it pushed. No other replica
// needs it: a CLI session's draft is the stored draft with the session's
// patch log replayed over it, and a Studio session's is the stored draft
// itself, so a replica that lacks the cache, or whose cache is behind the
// log, rebuilds it (ADR-0087 Revision 2026-10-24). It is dropped when the
// session ends or expires.
type draftState struct {
	mu      sync.Mutex
	expires time.Time
	loaded  bool
	files   fstest.MapFS
	// revs counts the patches applied to each document, from one.
	revs  map[string]int64
	cache *incremental.Cache
	// optsKey is optionsKey of the options cache was made with.
	optsKey [sha256.Size]byte
	// stored holds the compiled files this session stored (ADR-0117).
	stored map[[sha256.Size]byte]bool
	// applied is the sequence number of the last entry of the patch log
	// that files hold.
	applied int64
	// sent holds, per session device, the bundles of the last push this
	// replica sent it, the only ones the device can hold; heldBundles.at
	// says whether it still does. A device joining later is sent every
	// bundle, and a replica that did not push them sends them again.
	sent map[string]heldBundles
	// last is this replica's last signed push, which a device that connects
	// afresh is sent again while the stored draft is unchanged (#275).
	last *signedPush
}

// signedPush is a signed development bundle as pushed: the files it was
// compiled from and the key of the options it was compiled with, its frame
// without sections, and every bundle by reference.
type signedPush struct {
	files   fstest.MapFS
	optsKey [sha256.Size]byte
	frame   *pluxv1.DevBundleFrame
	bundles map[string][]byte
}

// CanPush reports whether this service has what pushing a patch needs.
func (s *Service) CanPush() bool {
	return s.o.Drafts != nil && s.o.CompileOptions != nil && s.o.Signer != nil && s.o.Deliverer != nil
}

// stateFor returns the state of a session, creating it, and drops the states
// of sessions that have expired.
func (s *Service) stateFor(id string, expires time.Time) *draftState {
	s.draftsMu.Lock()
	defer s.draftsMu.Unlock()
	now := s.now()
	for k, st := range s.drafts {
		if k != id && !now.Before(st.expires) {
			delete(s.drafts, k)
		}
	}
	st, ok := s.drafts[id]
	if !ok {
		st = &draftState{expires: expires}
		s.drafts[id] = st
	}
	return st
}

// forget drops the state of a session.
func (s *Service) forget(id string) {
	s.draftsMu.Lock()
	defer s.draftsMu.Unlock()
	delete(s.drafts, id)
}

// pushPlan is what the first transaction of a push reads.
type pushPlan struct {
	session Session
	env     dbgen.Environment
	set     limits.Set
	opts    compiler.Options
}

// PushPatch applies patches to the session's draft, compiles it
// incrementally, signs a development bundle with the key of the session's
// environment and delivers it to the paired devices (DEV-010, CMP-051). The
// patches apply all or none; a draft that does not compile is left as it
// was and nothing is delivered. Accepted patches are appended to the
// session's patch log, bounded by devSession.patchLogBytes, so that any
// replica continues the session (DEV-021). Pushes to one session run one at
// a time. A Studio session takes no patches: it follows the stored draft
// (contract #17).
func (s *Service) PushPatch(ctx context.Context, p auth.Principal, sessionID string, patches []DocumentPatch) (PushResult, error) {
	plan, err := s.admitPush(ctx, p, sessionID, patches)
	if err != nil {
		return PushResult{}, err
	}
	if plan.session.Kind == KindStudio {
		return PushResult{}, plxerr.New(plxerr.DevPatchRejected, "a Studio session follows the stored draft and takes no patches")
	}
	records, err := logRecords(patches)
	if err != nil {
		return PushResult{}, err
	}
	st := s.enter(plan)
	defer st.mu.Unlock()
	if err := s.catchUp(ctx, p, st, plan); err != nil {
		return PushResult{}, err
	}
	files, revs, ids, err := applyPatches(st, patches, int(plan.set.Get(limits.DocumentJSONDepth)))
	if err != nil {
		return PushResult{}, err
	}
	last := st.applied
	appendLog := func(ctx context.Context, q *dbgen.Queries) error {
		var err error
		last, err = s.appendLog(ctx, q, plan, st.applied, records)
		return err
	}
	out, err := s.compileAndPush(ctx, p, plan, st, files, revs, ids, appendLog)
	if err == nil {
		st.applied = last
	}
	return out, err
}

// enter returns the session's state, locked, with its room open.
func (s *Service) enter(plan pushPlan) *draftState {
	lim := relayLimitsOf(plan.set)
	lim.expires = plan.session.ExpiresAt
	s.hub.room(plan.session.ID, &lim)
	st := s.stateFor(plan.session.ID, plan.session.ExpiresAt)
	st.mu.Lock()
	return st
}

// compileAndPush compiles files over the session's cache and, when they
// compile, signs the development bundle, runs then in the signing
// transaction and delivers the bundle. The state takes the files only once
// the bundle is signed.
func (s *Service) compileAndPush(ctx context.Context, p auth.Principal, plan pushPlan, st *draftState, files fstest.MapFS, revs map[string]int64, ids []string,
	then func(context.Context, *dbgen.Queries) error,
) (PushResult, error) {
	started := time.Now()
	if key := optionsKey(plan.opts); key != st.optsKey {
		st.cache, st.optsKey = incremental.NewCache(plan.opts), key
	}
	// The module source holds the context of this push's request; the
	// cache must not link with the one of the push that created it.
	st.cache.SetDeviceModules(plan.opts.DeviceModules)
	res, err := incremental.Compile(ctx, st.cache, incremental.Input{FS: files})
	if err != nil {
		return PushResult{}, fmt.Errorf("devsession: compile: %w", err)
	}
	out := PushResult{Diagnostics: res.Diagnostics, Full: res.Full, Recompiled: res.Recompiled}
	out.Timings.Compile = time.Since(started)
	if res.App == nil || res.Diagnostics.HasErrors() {
		out.Diagnostics = append(plxerr.Diagnostics{plxerr.NewDiagnostic(plxerr.DevPatchRejected, plxerr.Location{},
			"the patched draft does not compile; nothing was pushed")}, out.Diagnostics...)
		return out, plxerr.New(plxerr.DevPatchRejected, "the patched draft does not compile; nothing was pushed")
	}
	if err := s.storeFiles(ctx, st, res.Files); err != nil {
		return out, err
	}
	bundles := bundlesOf(res.Result)
	named, err := filesOf(bundles, plan.set)
	if err != nil {
		return out, err
	}
	build := func(seq uint64) ([]byte, error) {
		signed, err := release.CanonicalManifest(manifestOf(plan, files, res.Result, seq, s.now(), s.channel()))
		if err != nil {
			return nil, fmt.Errorf("devsession: %w", err)
		}
		return signed, nil
	}
	started = time.Now()
	signed, manifest, seq, devices, err := s.sign(ctx, p, plan, build, ids, named, then)
	out.Timings.Sign = time.Since(started)
	if err != nil {
		return out, err
	}
	st.files, st.revs = files, revs
	frame, pages := bundleFrame(seq, manifest, res.Pages)
	out.BundleSHA256, out.BundleSequence = digestOf(signed), seq
	started = time.Now()
	out.Results = s.deliver(st, plan.session.ID, devices, s.framesFor(st, plan.session.ID, frame, bundles), frame.GetIncompatibleScopes(), pages)
	out.Timings.Deliver = time.Since(started)
	last := &signedPush{files: files, optsKey: st.optsKey, frame: frame, bundles: make(map[string][]byte, len(bundles))}
	for ref, b := range bundles {
		last.bundles[ref] = b.Data
	}
	st.last = last
	return out, nil
}

// framesFor returns what gives each device its frame of a push: the bundles
// it does not hold yet. A device that paired after the earlier pushes,
// started afresh or refused the last one gets every bundle. A device holds
// only the bundles of the release it last applied, so it then holds this
// push's alone: a bundle that comes back (an undo) is sent again. The
// caller holds the state's lock.
func (s *Service) framesFor(st *draftState, sessionID string, frame *pluxv1.DevBundleFrame, bundles map[string]*compiler.Bundle) func(string) *pluxv1.DevBundleFrame {
	room := s.hub.room(sessionID, nil)
	known := room.catchUp() == nil
	manifest := digestOf(frame.GetManifest())
	return func(deviceID string) *pluxv1.DevBundleFrame {
		now := room.standing(deviceID)
		var held map[string]bool
		if known {
			held = st.sent[deviceID].at(now)
		}
		f := proto.CloneOf(frame)
		f.Sections = map[string][]byte{}
		refs := make(map[string]bool, len(bundles))
		for ref, b := range bundles {
			if !held[ref] {
				f.Sections[ref] = b.Data
			}
			refs[ref] = true
		}
		st.sent[deviceID] = heldBundles{refs: refs, manifest: manifest, doubts: now.doubts}
		return f
	}
}

// sameFiles reports whether two drafts hold the same files, byte for byte.
func sameFiles(a, b fstest.MapFS) bool {
	if len(a) != len(b) {
		return false
	}
	for name, f := range a {
		g, ok := b[name]
		if !ok || !bytes.Equal(f.Data, g.Data) {
			return false
		}
	}
	return true
}

// digestOf is the lower-case hex SHA-256 of data.
func digestOf(data []byte) string {
	sum := sha256.Sum256(data)
	return hex.EncodeToString(sum[:])
}

// admitPush authorises a push and checks its size against the session's limits.
func (s *Service) admitPush(ctx context.Context, p auth.Principal, sessionID string, patches []DocumentPatch) (pushPlan, error) {
	if err := authorizeAnywhere(p, auth.DevSessionCreate); err != nil {
		return pushPlan{}, err
	}
	if !s.CanPush() {
		return pushPlan{}, errors.New("devsession: this server cannot push patches")
	}
	id, err := parseID(sessionID, "session")
	if err != nil {
		return pushPlan{}, err
	}
	if len(patches) == 0 {
		return pushPlan{}, plxerr.New(plxerr.MissingProperty, "a push names at least one patch")
	}
	plan, err := s.plan(ctx, p, id)
	if err != nil {
		return pushPlan{}, err
	}
	return plan, checkSize(plan.set, patches)
}

// channel is the channel the development manifests name.
func (s *Service) channel() string {
	if s.o.Channel != "" {
		return s.o.Channel
	}
	return defaultChannel
}

// plan authorises the push and reads what it needs of the session: it must
// be live, and its environment must be one a dev session may be in (DEV-003,
// PLX-9203).
func (s *Service) plan(ctx context.Context, p auth.Principal, id pgtype.UUID) (pushPlan, error) {
	var out pushPlan
	err := s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		session, err := s.authorized(ctx, tx, p, id, auth.DevSessionCreate, false)
		if err != nil {
			return err
		}
		out, err = s.planOf(ctx, tx, p, session)
		return err
	})
	return out, err
}

// planOf reads what a push to a session needs: the session must be live,
// and its environment one a dev session may be in (DEV-003, PLX-9203).
func (s *Service) planOf(ctx context.Context, tx pgx.Tx, p auth.Principal, session Session) (pushPlan, error) {
	out := pushPlan{session: session}
	var err error
	out.set, err = s.o.Limits(ctx, tx, p.OrganizationID, session.AppID)
	if err != nil {
		return out, fmt.Errorf("devsession: read the limits: %w", err)
	}
	if !session.Live(s.now(), minutes(out.set, limits.DevSessionIdleMinutes)) {
		return out, expired()
	}
	out.env, err = dbgen.New(tx).GetEnvironment(ctx, storage.MustUUID(session.EnvironmentID))
	if err != nil {
		return out, fmt.Errorf("devsession: find the environment: %w", err)
	}
	if out.env.Production || !slices.Contains(s.o.Environments, out.env.Key) {
		return out, plxerr.New(plxerr.DevSessionEnvironment, "a dev bundle is not signed for the environment %q", out.env.Key)
	}
	out.opts, err = s.o.CompileOptions(ctx, tx, p.OrganizationID, session.AppID, session.EnvironmentID)
	if err != nil {
		return out, fmt.Errorf("devsession: compiler options: %w", err)
	}
	out.opts.Mode = compiler.Development
	return out, nil
}

// storeFiles stores the files a compilation made (the icon fonts) that this
// session has not stored yet, under their content address, before the
// bundle naming them is signed and delivered: a device fetches each by the
// hash its signed bundle lists (ADR-0117, AST-001). When they cannot be
// stored nothing is pushed, so no device holds a bundle naming a file it
// cannot get.
func (s *Service) storeFiles(ctx context.Context, st *draftState, files map[[sha256.Size]byte][]byte) error {
	if s.o.Files == nil {
		return nil
	}
	fresh := make(map[[sha256.Size]byte][]byte, len(files))
	for sum, data := range files {
		if !st.stored[sum] {
			fresh[sum] = data
		}
	}
	if len(fresh) == 0 {
		return nil
	}
	if err := s.o.Files.StoreCompiledFiles(ctx, fresh); err != nil {
		return plxerr.Wrap(plxerr.DevPatchRejected, err, "the files the draft's compilation made could not be stored in the object store; nothing was pushed")
	}
	if st.stored == nil {
		st.stored = make(map[[sha256.Size]byte]bool, len(fresh))
	}
	for sum := range fresh {
		st.stored[sum] = true
	}
	return nil
}

// optionsKey identifies what a compilation reads besides its files that can
// change while a session lives: the effective limits, and the app's function
// catalogue, which a deploy or an alias change moves (FN-004, FN-006). An
// incremental cache is bound to the options it was made with, so a session
// whose key changed starts a new cache rather than compiling against the
// catalogue of its first compilation (build log row 358). A catalogue that
// cannot list its answers adds only whether device functions are enabled.
func optionsKey(opts compiler.Options) [sha256.Size]byte {
	h := sha256.New()
	if !opts.Limits.IsZero() {
		for _, d := range limits.Definitions() {
			_, _ = fmt.Fprintf(h, "limit %s %d\n", d.Key, opts.Limits.Get(d.Key))
		}
	}
	if cat := opts.Functions; cat != nil {
		_, _ = fmt.Fprintf(h, "deviceFunctions %t\n", cat.DeviceFunctionsEnabled())
		if lister, ok := cat.(compiler.FunctionLister); ok {
			for _, e := range lister.FunctionEntries() {
				_, _ = fmt.Fprintf(h, "function %q %q %d %s\n", e.Name, e.Alias, e.Info.Version, e.Info.Placement)
			}
		}
	}
	var key [sha256.Size]byte
	h.Sum(key[:0])
	return key
}

// checkSize refuses patches above devSession.patchBytes.
func checkSize(set limits.Set, patches []DocumentPatch) error {
	max := set.Get(limits.DevSessionPatchBytes)
	var n int64
	for _, dp := range patches {
		n += int64(len(dp.Path) + len(dp.PluginID))
		for _, op := range dp.Ops {
			n += int64(len(op.Op) + len(op.Path) + len(op.From))
			if op.Value != nil {
				v, err := jcs.Marshal(op.Value)
				if err != nil {
					return plxerr.Wrap(plxerr.InvalidStructure, err, "a patch value cannot be encoded")
				}
				n += int64(len(v))
			}
		}
	}
	if n > max {
		return plxerr.New(plxerr.LimitExceeded, "the patches are %d bytes, above the limit devSession.patchBytes = %d", n, max)
	}
	return nil
}

// applyPatches applies the patches to a copy of the draft, all or none. It
// returns the new files, the new revisions and the document identifiers
// patched, sorted and without duplicates.
func applyPatches(st *draftState, patches []DocumentPatch, depth int) (fstest.MapFS, map[string]int64, []string, error) {
	files := maps.Clone(st.files)
	if files == nil {
		files = fstest.MapFS{}
	}
	revs := maps.Clone(st.revs)
	var ids []string
	for i, dp := range patches {
		if place, ok := schema.PlaceOf(dp.Path); !ok || place.Kind == "" {
			return nil, nil, nil, plxerr.New(plxerr.DevPatchRejected, "patch %d: %q is not a document path of the project layout", i, dp.Path)
		}
		f, ok := files[dp.Path]
		if !ok {
			return nil, nil, nil, plxerr.New(plxerr.DevPatchRejected, "patch %d: the draft has no document %q", i, dp.Path)
		}
		if dp.IfRevision != 0 && dp.IfRevision != revs[dp.Path]+1 {
			return nil, nil, nil, plxerr.New(plxerr.DevPatchRejected, "patch %d: %q is at revision %d, not %d", i, dp.Path, revs[dp.Path]+1, dp.IfRevision)
		}
		tree, err := jcs.Parse(f.Data, depth)
		if err != nil {
			return nil, nil, nil, plxerr.Wrap(plxerr.DevPatchRejected, err, "patch %d: the draft's %q is not JSON", i, dp.Path)
		}
		patched, err := document.Apply(tree, dp.Ops)
		if err != nil {
			return nil, nil, nil, plxerr.Wrap(plxerr.DevPatchRejected, err, "patch %d: %q: the patch does not apply", i, dp.Path)
		}
		data, err := jcs.Marshal(patched)
		if err != nil {
			return nil, nil, nil, plxerr.Wrap(plxerr.DevPatchRejected, err, "patch %d: the patched %q is not JSON", i, dp.Path)
		}
		files[dp.Path] = &fstest.MapFile{Data: data, Mode: 0o644}
		revs[dp.Path]++
		ids = append(ids, documentID(patched, dp.Path))
	}
	slices.Sort(ids)
	return files, revs, slices.Compact(ids), nil
}

// documentID names a patched document for the audit log: its identifier, or
// its path when it has none.
func documentID(tree any, path string) string {
	if m, ok := tree.(map[string]any); ok {
		if id, ok := m["id"].(string); ok && id != "" {
			return id
		}
	}
	return path
}

// bundlesOf lists the bundles of a compilation by their manifest reference.
func bundlesOf(r *compiler.Result) map[string]*compiler.Bundle {
	out := map[string]*compiler.Bundle{}
	for _, b := range append([]*compiler.Bundle{r.App}, r.Plugins...) {
		if b != nil {
			out["sha256:"+hex.EncodeToString(b.Hash[:])] = b
		}
	}
	return out
}

// manifestOf builds the signed part of a development manifest: the bundles
// of the whole compilation, in the session's sequence, naming the session.
func manifestOf(plan pushPlan, files fstest.MapFS, r *compiler.Result, seq uint64, at time.Time, channel string) release.SignedManifest {
	now := at.UTC().Truncate(time.Second)
	minRuntime := minRuntimeOf(files)
	ref := func(b *compiler.Bundle) release.SignedBundle {
		features := slices.Clone(b.Features)
		if features == nil {
			features = []string{}
		}
		return release.SignedBundle{
			Hash: "sha256:" + hex.EncodeToString(b.Hash[:]), Size: int64(len(b.Data)), RequiredFeatures: features, MinRuntime: minRuntime,
		}
	}
	doc := release.SignedManifest{
		Type: "manifest", SpecVersion: 1, Role: "targets",
		App: plan.session.AppID, Environment: plan.env.Key, Channel: channel, ReleaseSequence: int64(seq), //nolint:gosec // a count of pushes
		IssuedAt: now.Format(time.RFC3339), Expires: plan.session.ExpiresAt.UTC().Truncate(time.Second).Format(time.RFC3339),
		Plugins:            []release.SignedPlugin{},
		Control:            release.SignedControl{KillSwitches: []string{}},
		Experiments:        []release.SignedVariant{},
		DevelopmentSession: &release.SignedDevelopmentSession{SessionID: plan.session.ID, SequenceSpace: sequenceSpace},
	}
	doc.AppBundle = ref(r.App)
	for _, b := range r.Plugins {
		doc.Plugins = append(doc.Plugins, release.SignedPlugin{Key: b.Key, Version: int64(seq), SignedBundle: ref(b)}) //nolint:gosec // a count of pushes
	}
	slices.SortFunc(doc.Plugins, func(a, b release.SignedPlugin) int { return strings.Compare(a.Key, b.Key) })
	return doc
}

// minRuntimeOf is the app's minimum runtime version from its sources.
func minRuntimeOf(files fstest.MapFS) string {
	f, ok := files["app.json"]
	if !ok {
		return ""
	}
	var app struct {
		MinRuntimeVersion string `json:"minRuntimeVersion"`
	}
	_ = json.Unmarshal(f.Data, &app) //nolint:errcheck // validated by the compiler
	return app.MinRuntimeVersion
}

// sign numbers the next bundle of the session, builds its manifest, signs
// it, records the files the draft names from now on, which the paired
// devices may download (DeviceAsset), runs then and audits the push in one
// transaction, and lists the devices to deliver to.
func (s *Service) sign(ctx context.Context, p auth.Principal, plan pushPlan, build func(uint64) ([]byte, error), ids []string, files [][]byte,
	then func(context.Context, *dbgen.Queries) error,
) (signed, manifest []byte, seq uint64, devices []Device, err error) {
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		if then != nil {
			if err := then(ctx, q); err != nil {
				return err
			}
		}
		var err error
		if seq, err = nextBundle(ctx, q, plan.session.ID, files); err != nil {
			return err
		}
		if signed, err = build(seq); err != nil {
			return err
		}
		sigs, err := s.o.Signer.SignDocument(ctx, q, plan.env, signed)
		if err != nil {
			return fmt.Errorf("devsession: sign the bundle: %w", err)
		}
		manifest, err = json.Marshal(struct {
			Signed     []byte                      `json:"signed"`
			Signatures []release.ManifestSignature `json:"signatures"`
		}{signed, sigs})
		if err != nil {
			return fmt.Errorf("devsession: encode the manifest: %w", err)
		}
		rows, err := q.ListDevSessionDevices(ctx, storage.MustUUID(plan.session.ID))
		if err != nil {
			return fmt.Errorf("devsession: list the devices: %w", err)
		}
		for _, r := range rows {
			devices = append(devices, Device{ID: storage.ID(r.ID), DeviceID: r.DeviceID, Name: r.Name})
		}
		_, err = s.o.Audit.Append(ctx, tx, audit.Entry{
			OrganizationID: p.OrganizationID, Actor: p.Actor(), Action: audit.DevSessionPatched, TargetKind: "dev_session", TargetID: plan.session.ID,
			Detail: fmt.Sprintf("bundle %d, documents %s", seq, strings.Join(ids, ",")),
		})
		if err != nil {
			return fmt.Errorf("devsession: %w", err)
		}
		return nil
	})
	return signed, manifest, seq, devices, err
}

// nextBundle numbers the session's next bundle and makes files the ones its
// draft names; the row it numbers with orders the pushes of a session.
func nextBundle(ctx context.Context, q *dbgen.Queries, sessionID string, files [][]byte) (uint64, error) {
	n, err := q.NextDevSessionBundle(ctx, storage.MustUUID(sessionID))
	if err != nil {
		return 0, fmt.Errorf("devsession: number the bundle: %w", err)
	}
	return uint64(n), recordFiles(ctx, q, sessionID, files) //nolint:gosec // a counter from one
}

// bundleFrame builds the frame of a push without its sections, which each
// device is given apart: the manifest and the state scopes the compiler
// says are incompatible, per page.
func bundleFrame(seq uint64, manifest []byte, pages []incremental.PageVerdict) (*pluxv1.DevBundleFrame, []string) {
	f := &pluxv1.DevBundleFrame{BundleSequence: seq, Manifest: manifest, Sections: map[string][]byte{}}
	for _, v := range pages {
		if v.Compatible {
			continue
		}
		if f.IncompatibleScopes == nil {
			f.IncompatibleScopes = map[string]*pluxv1.DevScopeList{}
		}
		f.IncompatibleScopes[v.ID] = &pluxv1.DevScopeList{Scopes: slices.Clone(v.Incompatible)}
	}
	changed := make([]string, 0, len(pages))
	for _, v := range pages {
		changed = append(changed, v.ID)
	}
	slices.Sort(changed)
	return f, changed
}

// deliver sends each device its frame and reports what happened to each. A
// device whose frame did not go out holds none of its bundles. The caller
// holds the state's lock.
func (s *Service) deliver(st *draftState, sessionID string, devices []Device, frameFor func(deviceID string) *pluxv1.DevBundleFrame, scopes map[string]*pluxv1.DevScopeList, pages []string) []*pluxv1.DevPatchResult {
	var reset []string
	for _, l := range scopes {
		reset = append(reset, l.GetScopes()...)
	}
	slices.Sort(reset)
	reset = slices.Compact(reset)
	out := make([]*pluxv1.DevPatchResult, 0, len(devices))
	for _, d := range devices {
		frame := &pluxv1.DevServerFrame{Payload: &pluxv1.DevServerFrame_Bundle{Bundle: frameFor(d.ID)}}
		r := &pluxv1.DevPatchResult{DeviceId: d.ID}
		err := s.o.Deliverer.Deliver(sessionID, d.ID, frame)
		if err != nil {
			delete(st.sent, d.ID)
		}
		switch {
		case err == nil && len(reset) > 0:
			r.Status, r.PagesApplied, r.ScopesReset = pluxv1.DevPatchStatus_DEV_PATCH_STATUS_APPLIED_WITH_RESET, pages, reset
		case err == nil:
			r.Status, r.PagesApplied = pluxv1.DevPatchStatus_DEV_PATCH_STATUS_APPLIED, pages
		case errors.Is(err, ErrDeviceOffline):
			r.Status = pluxv1.DevPatchStatus_DEV_PATCH_STATUS_OFFLINE
		default:
			r.Status, r.Error = pluxv1.DevPatchStatus_DEV_PATCH_STATUS_REFUSED, deliveryError(err)
		}
		out = append(out, r)
	}
	return out
}

// deliveryError describes a failed delivery without the cause's text, which
// belongs to the transport.
func deliveryError(err error) *pluxv1.DevError {
	code := plxerr.DevPatchRejected
	if c, ok := plxerr.CodeOf(err); ok {
		code = c
	}
	reason := ""
	if def, ok := plxerr.Lookup(code); ok {
		reason = string(def.Reason)
	}
	return &pluxv1.DevError{Code: code.String(), Reason: reason, Message: "the bundle could not be delivered to the device"}
}
