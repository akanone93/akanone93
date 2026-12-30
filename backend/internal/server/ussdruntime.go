// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package server

import (
	"context"
	"crypto/hkdf"
	"crypto/sha256"
	"crypto/tls"
	"crypto/x509"
	"encoding/hex"
	"errors"
	"fmt"
	"log/slog"
	"net/http"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/config"
	"github.com/nightCode42/plux3/backend/internal/dpop"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/runtimepb/runtimepbconnect"
	"github.com/nightCode42/plux3/backend/internal/runtimeproof"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/ussd/release"
)

const (
	// runtimeKeysTimeout bounds the use of the runtime's keys at start.
	runtimeKeysTimeout = 15 * time.Second
	// roleCallTimeout bounds one call to another role. The steps of a session
	// have tighter budgets of their own; this is for a bundle on a slow line.
	roleCallTimeout = time.Minute
	// inProcessURL is the address of a role in the same process. Nothing
	// resolves it.
	inProcessURL = "http://in-process.invalid"
	// sessionIndexInfo separates the key that names sessions in the cache from
	// every other use of the agreement key.
	sessionIndexInfo = "plux/ussd-session-index/v1"
)

// serverRuntime is this process as a server runtime (USSD-031): its keys, its
// certificate and the way to the other roles.
type serverRuntime struct {
	id   string
	keys signing.RuntimeKeys
	// backend names what holds the keys, for the enrolment.
	backend     string
	certificate *x509.Certificate
	http        *http.Client
	// apiURL and gatewayURL are the internal listeners of those roles.
	apiURL, gatewayURL string
}

// newServerRuntime reads the identity of the runtime. It makes no call and
// does not use the keys yet.
func (s *Server) newServerRuntime() (*serverRuntime, error) {
	u := s.cfg.USSD
	keys, err := buildRuntimeKeys(s.cfg)
	if err != nil {
		return nil, err
	}
	identity := u.InternalTLS
	if !identity.Enabled() {
		// Beside the api role the process has one identity.
		identity = s.cfg.Server.InternalTLS
	}
	if !identity.Enabled() {
		return nil, errors.New("server: ussd.internalTLS (or server.internalTLS beside the api role) must be set: a server runtime is enrolled with its certificate (USSD-031)")
	}
	own, err := tls.LoadX509KeyPair(identity.CertFile, identity.KeyFile)
	if err != nil {
		return nil, fmt.Errorf("server: ussd: the certificate of the server runtime: %w", err)
	}
	certificate, err := x509.ParseCertificate(own.Certificate[0])
	if err != nil {
		return nil, fmt.Errorf("server: ussd: the certificate of the server runtime: %w", err)
	}
	remote, err := httpx.NewInternalClient(httpx.InternalTLSOptions{CAFile: identity.CAFile, CertFile: identity.CertFile, KeyFile: identity.KeyFile}, roleCallTimeout)
	if err != nil {
		return nil, fmt.Errorf("server: ussd: %w", err)
	}
	r := &serverRuntime{
		id: u.RuntimeID, keys: keys, backend: s.cfg.Signing.Backend, certificate: certificate, http: remote,
		apiURL: u.APIURL, gatewayURL: u.GatewayURL,
	}
	if r.apiURL == "" || r.gatewayURL == "" {
		remote.Transport = s.beside(certificate, remote.Transport)
	}
	if r.apiURL == "" {
		r.apiURL = inProcessURL
	}
	if r.gatewayURL == "" {
		r.gatewayURL = inProcessURL
	}
	return r, nil
}

// buildRuntimeKeys opens the keys of the server runtime (USSD-032). The role is
// given this capability only: neither a release nor a token can be signed
// through it (L-3).
func buildRuntimeKeys(cfg *config.Config) (signing.RuntimeKeys, error) {
	var keys signing.RuntimeKeys
	var err error
	proof, agreement := cfg.Signing.Keys.RuntimeProof, cfg.Signing.Keys.RuntimeAgreement
	switch cfg.Signing.Backend {
	case runtimeproof.BackendFile:
		keys, err = signing.NewFileWithOptions(signing.FileOptions{Dir: cfg.Signing.Directory, RuntimeProofKey: proof, RuntimeAgreementKey: agreement})
	case runtimeproof.BackendVault:
		v := cfg.Signing.Vault
		keys, err = signing.NewVault(signing.VaultOptions{
			Address: v.Address, Token: v.Token.Value(), Mount: v.Mount, Namespace: v.Namespace, WrapKey: v.WrapKey,
			RuntimeProofKey: proof, RuntimeAgreementKey: agreement,
			// Transit cannot agree on keys: what it wrapped is kept beside.
			RuntimeStore: signing.KeyFile(filepath.Join(cfg.Signing.Directory, agreement+".wrapped")),
		})
	case runtimeproof.BackendPKCS11:
		p := cfg.Signing.PKCS11
		keys, err = signing.NewPKCS11(signing.PKCS11Options{Socket: p.Socket, WrapKey: p.WrapKey, RuntimeProofKey: proof, RuntimeAgreementKey: agreement})
	default:
		return nil, fmt.Errorf("server: ussd: signing backend %q holds no keys of a server runtime", cfg.Signing.Backend)
	}
	if err != nil {
		return nil, fmt.Errorf("server: ussd: the keys of the server runtime: %w", err)
	}
	return signing.RuntimeOnly(keys), nil
}

// enrolment returns the request an administrator enrols the runtime with. It
// holds public data only.
func (r *serverRuntime) enrolment(ctx context.Context) (string, error) {
	return runtimeproof.NewEnrolment(ctx, r.keys, r.certificate, r.backend, time.Now()) //nolint:wrapcheck // it names what failed
}

// thumbprint names the key the calls are proved with.
func (r *serverRuntime) thumbprint(ctx context.Context) (string, error) {
	public, err := r.keys.PublicKeys(ctx)
	if err != nil {
		return "", fmt.Errorf("server: ussd: the keys of the server runtime: %w", err)
	}
	return dpop.Thumbprint(public.Proof) //nolint:wrapcheck // it names what failed
}

// indexKey is the key that names sessions in the cache. Every instance of the
// deployment is the same runtime, so each derives the same key from the
// agreement key, and nobody without that key can: the secret is the one the
// agreement key has with itself.
func (r *serverRuntime) indexKey(ctx context.Context) ([]byte, error) {
	public, err := r.keys.PublicKeys(ctx)
	if err != nil {
		return nil, fmt.Errorf("server: ussd: the keys of the server runtime: %w", err)
	}
	secret, err := r.keys.Agree(ctx, public.Agreement)
	if err != nil {
		return nil, fmt.Errorf("server: ussd: the keys of the server runtime: %w", err)
	}
	defer clear(secret)
	key, err := hkdf.Key(sha256.New, secret, nil, sessionIndexInfo, sha256.Size)
	if err != nil {
		return nil, fmt.Errorf("server: ussd: derive the key of the session index: %w", err)
	}
	return key, nil
}

// syncProver proves the calls to the sync service.
type syncProver struct{ r *serverRuntime }

// Proof returns the proof of one call.
func (p syncProver) Proof(ctx context.Context, procedure string) (string, error) {
	return runtimeproof.NewProof(ctx, p.r.keys, runtimeproof.Claims{RuntimeID: p.r.id, Procedure: procedure}, time.Now()) //nolint:wrapcheck // it names what failed
}

// sessionProver proves the calls a session makes through the gateway.
type sessionProver struct{ r *serverRuntime }

// Proof returns the proof of one call for a session, over its message.
func (p sessionProver) Proof(ctx context.Context, procedure, session string, body [sha256.Size]byte) (string, error) {
	return runtimeproof.NewProof(ctx, p.r.keys, runtimeproof.Claims{ //nolint:wrapcheck // it names what failed
		RuntimeID: p.r.id, Procedure: procedure, Session: session, BodyHash: body[:],
	}, time.Now())
}

// beside is a transport that reaches the roles of this process without a
// listener and every other address through next. The services of the api role
// are registered after the role is built, so they are looked up at the first
// call.
func (s *Server) beside(certificate *x509.Certificate, next http.RoundTripper) http.RoundTripper {
	return besideTransport{
		next: next,
		sync: sync.OnceValues(func() (*http.Client, error) { return s.runtimeSyncClient(certificate) }),
		gateway: sync.OnceValues(func() (*http.Client, error) {
			if s.runtimeGateway == nil {
				return nil, errors.New("server: this process does not serve the calls of server runtimes")
			}
			return &http.Client{Transport: inProcess{s.wrap(s.runtimeGateway.InProcess(certificate))}}, nil
		}),
	}
}

type besideTransport struct {
	next          http.RoundTripper
	sync, gateway func() (*http.Client, error)
}

// RoundTrip hands a request to the service of this process it is for.
func (t besideTransport) RoundTrip(r *http.Request) (*http.Response, error) {
	if r.URL.Scheme+"://"+r.URL.Host != inProcessURL {
		return t.next.RoundTrip(r) //nolint:wrapcheck // the RPC client tells transport errors apart
	}
	to := t.gateway
	if strings.HasPrefix(r.URL.Path, "/"+runtimepbconnect.RuntimeSyncServiceName+"/") {
		to = t.sync
	}
	client, err := to()
	if err != nil {
		return nil, err
	}
	return client.Transport.RoundTrip(r) //nolint:wrapcheck // as above
}

// runtimeFeatures are the features a bundle may require of this build: all the
// compiler of the same build knows (BND-008). A release that an older or a newer
// one compiled for more is refused (CHN-010).
func runtimeFeatures() []string {
	var out []string
	for _, f := range compiler.EngineFeatures() {
		out = append(out, f.Name)
	}
	revisions := func(name string, last uint16) {
		for i := range last {
			out = append(out, name+".v"+strconv.Itoa(int(i)+1))
		}
	}
	for _, w := range registry.Widgets() {
		revisions("widget."+w.Type, w.Revision)
	}
	for _, t := range registry.ValueTypes() {
		revisions("type."+t.Name, t.Revision)
	}
	for _, e := range registry.Enums() {
		revisions("enum."+e.Name, e.Revision)
	}
	slices.Sort(out)
	return slices.Compact(out)
}

// trustedRoots are the pinned roots of ussd.trustedRoots.
func trustedRoots(hexadecimal map[string]string) (map[string][sha256.Size]byte, error) {
	out := make(map[string][sha256.Size]byte, len(hexadecimal))
	for environment, value := range hexadecimal {
		sum, err := hex.DecodeString(value)
		if err != nil || len(sum) != sha256.Size {
			return nil, errors.New("server: ussd.trustedRoots holds a value that is not a SHA-256")
		}
		out[environment] = [sha256.Size]byte(sum)
	}
	return out, nil
}

// runtimeWatch asks the api role whether it accepts the runtime, more often
// while it does not.
type runtimeWatch struct {
	client  *release.Client
	runtime *serverRuntime
	log     *slog.Logger

	background
}

const (
	// refusedPoll and acceptedPoll are how often the api role is asked. An
	// administrator who enrols the runtime waits for the first.
	refusedPoll  = 6 * time.Second
	acceptedPoll = time.Minute
)

// Name identifies the component.
func (*runtimeWatch) Name() string { return "ussd-runtime" }

// Start begins to ask.
func (w *runtimeWatch) Start(ctx context.Context) error {
	w.run(ctx, w.watch)
	return nil
}

// Stop ends it.
func (w *runtimeWatch) Stop(ctx context.Context) error { return w.stop(ctx) }

func (w *runtimeWatch) watch(ctx context.Context) {
	told := false
	for {
		err := w.client.Check(ctx)
		switch {
		case err == nil:
			told = false
		case errors.Is(err, release.ErrRefused) && !told:
			w.log.ErrorContext(ctx, "the api role refuses this server runtime: it is not enrolled, was revoked, or its keys or certificate changed; no session is answered until it is enrolled (USSD-031)")
			logEnrolment(ctx, w.log, w.runtime)
			told = true
		case !errors.Is(err, release.ErrRefused) && ctx.Err() == nil:
			w.log.WarnContext(ctx, "the api role cannot be asked about this server runtime", slog.String("error", err.Error()))
		}
		wait := refusedPoll
		if w.client.Accepted() {
			wait = acceptedPoll
		}
		select {
		case <-ctx.Done():
			return
		case <-time.After(wait):
		}
	}
}

// Ready is the readiness check: an operator's traffic reaches the process only
// when it can answer it.
func (w *runtimeWatch) Ready(context.Context) error {
	if !w.client.Accepted() {
		return errNotEnrolled
	}
	return nil
}

// errNotEnrolled is what the readiness check says.
var errNotEnrolled = errors.New("server: the api role has not accepted this server runtime (USSD-031)")

// logEnrolment writes the enrolment request, which is public data.
func logEnrolment(ctx context.Context, log *slog.Logger, r *serverRuntime) {
	ctx, cancel := context.WithTimeout(ctx, runtimeKeysTimeout)
	defer cancel()
	request, err := r.enrolment(ctx)
	if err != nil {
		log.ErrorContext(ctx, "the enrolment request cannot be made", slog.String("error", err.Error()))
		return
	}
	log.WarnContext(ctx, "enrol this server runtime with EnrolServerRuntime, or rotate its keys with RotateServerRuntime, and set ussd.runtimeID",
		slog.String("enrolmentRequest", request))
}

// enrolmentNotice is the component of a role that has no identifier yet: it
// writes the request at start and does nothing else.
type enrolmentNotice struct {
	runtime *serverRuntime
	log     *slog.Logger
}

// Name identifies the component.
func (enrolmentNotice) Name() string { return "ussd-runtime" }

// Start writes the request.
func (n enrolmentNotice) Start(ctx context.Context) error {
	n.log.ErrorContext(ctx, "ussd.runtimeID is not set: this server runtime is not enrolled and answers no session (USSD-031)")
	logEnrolment(ctx, n.log, n.runtime)
	return nil
}

// Stop does nothing.
func (enrolmentNotice) Stop(context.Context) error { return nil }

// background runs the work of a component until it stops.
type background struct {
	cancel context.CancelFunc
	done   sync.WaitGroup
}

func (b *background) run(ctx context.Context, work ...func(context.Context)) {
	// The context of Start ends with it.
	ctx, b.cancel = context.WithCancel(context.WithoutCancel(ctx))
	for _, f := range work {
		b.done.Go(func() { f(ctx) })
	}
}

func (b *background) stop(ctx context.Context) error {
	if b.cancel == nil {
		return nil
	}
	b.cancel()
	done := make(chan struct{})
	go func() { b.done.Wait(); close(done) }()
	select {
	case <-done:
		return nil
	case <-ctx.Done():
		return fmt.Errorf("server: ussd: %w", ctx.Err())
	}
}
