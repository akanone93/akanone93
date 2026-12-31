// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package program

import (
	"cmp"
	"context"
	"crypto/sha256"
	"crypto/subtle"
	"crypto/tls"
	"crypto/x509"
	"errors"
	"fmt"
	"log/slog"
	"net"
	"net/http"
	"os"
	"strings"
	"time"

	"github.com/prometheus/client_golang/prometheus"
	"github.com/prometheus/client_golang/prometheus/promhttp"

	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/africastalking"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/httpgw"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/smpp"
	"github.com/nightCode42/plux3/backend/internal/ussd/link"
	"github.com/nightCode42/plux3/backend/internal/ussd/securegw"
)

// reloadEvery is how often the folder of the text packs is read again.
const reloadEvery = 30 * time.Second

// drain is how long a stopping gateway waits for the sessions that are being
// answered.
const drain = 15 * time.Second

// Program is a configured gateway.
type Program struct {
	role   *ussd.Role
	shelf  *securegw.Shelf
	health *http.Server
	log    *slog.Logger
}

// operators is the fixed list of the configuration.
type operators []ussd.Configured

// Adapters returns them.
func (o operators) Adapters(context.Context) ([]ussd.Configured, error) { return o, nil }

// New reads every file that the configuration names and builds the gateway. It
// opens no socket.
func New(c Config, log *slog.Logger) (*Program, error) {
	set, reg := limits.Defaults(), prometheus.NewRegistry()
	keys, err := c.Packs.keys()
	if err != nil {
		return nil, err
	}
	p := &Program{log: log}
	if p.shelf, err = securegw.NewShelf(os.DirFS(c.Packs.Directory), keys, int(set.Get(limits.UssdTextPackBytes))); err != nil {
		return nil, err //nolint:wrapcheck // named by the package
	}
	list, err := connect(c.Operators, set, log)
	if err != nil {
		return nil, err
	}
	client, err := c.Role.client()
	if err != nil {
		return nil, err
	}
	o := securegw.Options{
		Role: client, Shelf: p.shelf, Application: c.Application.Name, KeyID: c.Application.KeyID,
		Content:  confirm.Limits{Rows: int(set.Get(limits.ScaContentRows)), Bytes: int(set.Get(limits.ScaContentBytes))},
		Shortest: c.Secret.Shortest, Longest: c.Secret.Longest,
		Lifetime: c.Sessions.Lifetime, Sessions: cmp.Or(c.Sessions.Most, int(set.Get(limits.UssdGatewaySessions))), Failure: c.FailureText, Log: log, Registry: reg,
		GSMOnly: map[string]bool{},
	}
	for _, a := range list {
		o.GSMOnly[a.ID] = !a.Adapter.Capabilities().Has(adapter.CapabilityUCS2)
	}
	if o.Key, err = c.Application.key(); err != nil {
		return nil, err
	}
	if o.Signer, err = c.Statement.signer(); err != nil {
		return nil, err
	}
	gate, err := securegw.New(o)
	if err != nil {
		return nil, err //nolint:wrapcheck // named by the package
	}
	listener, err := c.TLS.config()
	if err != nil {
		return nil, err
	}
	p.role, err = ussd.New(ussd.Options{
		Listen: c.Listen, TLS: listener, Handler: gate, Adapters: list, DrainTimeout: drain,
		ResponseBudget: c.Role.Timeout + time.Second, MaxBody: set.Get(limits.UssdGatewayRequestBytes), Log: log, Registerer: reg,
	})
	if err != nil {
		return nil, err //nolint:wrapcheck // named by the package
	}
	if c.Health != "" {
		p.health = &http.Server{Addr: c.Health, Handler: p.probes(reg), ReadHeaderTimeout: 5 * time.Second}
	}
	return p, nil
}

func (p *Program) probes(reg *prometheus.Registry) http.Handler {
	mux := http.NewServeMux()
	mux.HandleFunc("GET /livez", func(http.ResponseWriter, *http.Request) {})
	mux.HandleFunc("GET /readyz", func(w http.ResponseWriter, r *http.Request) {
		if p.role.Ready(r.Context()) != nil {
			w.WriteHeader(http.StatusServiceUnavailable)
		}
	})
	mux.Handle("GET /metrics", promhttp.HandlerFor(reg, promhttp.HandlerOpts{}))
	return mux
}

// Addr is the address of the operators' listener once the program runs.
func (p *Program) Addr() net.Addr { return p.role.Addr() }

// Run serves until ctx ends, and reads the text packs again from time to time.
func (p *Program) Run(ctx context.Context) error {
	if err := p.role.Start(ctx); err != nil {
		return err //nolint:wrapcheck // named by the package
	}
	failed := make(chan error, 1)
	if p.health != nil {
		go func() {
			if err := p.health.ListenAndServe(); !errors.Is(err, http.ErrServerClosed) {
				failed <- fmt.Errorf("the probes: %w", err)
			}
		}()
	}
	tick := time.NewTicker(reloadEvery)
	defer tick.Stop()
	var err error
	for wait := true; wait; {
		select {
		case <-ctx.Done():
			wait = false
		case err = <-failed:
			wait = false
		case <-tick.C:
			if err := p.shelf.Reload(); err != nil {
				p.log.ErrorContext(ctx, "the text packs were not read again; those in force stay", "err", err)
			}
		}
	}
	stopping, cancel := context.WithTimeout(context.WithoutCancel(ctx), drain)
	defer cancel()
	if p.health != nil {
		_ = p.health.Shutdown(stopping)
	}
	return errors.Join(err, p.role.Stop(stopping))
}

func (r RoleLink) client() (*link.Client, error) {
	cert, err := tls.LoadX509KeyPair(r.CertFile, r.KeyFile)
	if err != nil {
		return nil, fmt.Errorf("the gateway's certificate for the ussd role: %w", err)
	}
	roots, err := pool(r.CAFile)
	if err != nil {
		return nil, err
	}
	return link.NewClient(r.URL, &tls.Config{RootCAs: roots, Certificates: []tls.Certificate{cert}, MinVersion: tls.VersionTLS13}, r.Timeout) //nolint:wrapcheck // named by the package
}

func pool(path string) (*x509.CertPool, error) {
	data, err := readFile(path)
	if err != nil {
		return nil, err
	}
	out := x509.NewCertPool()
	if !out.AppendCertsFromPEM(data) {
		return nil, errors.New("a file of certificate authorities holds none")
	}
	return out, nil
}

func (t ServerTLS) config() (*tls.Config, error) {
	c, err := httpx.ServerTLS(httpx.ServerTLSOptions{CertFile: t.CertFile, KeyFile: t.KeyFile})
	if err != nil || t.ClientCAFile == "" {
		return c, err //nolint:wrapcheck // named by the package
	}
	if c.ClientCAs, err = pool(t.ClientCAFile); err != nil {
		return nil, err
	}
	// The adapter decides whether its operator needs one (USSD-011).
	c.ClientAuth = tls.VerifyClientCertIfGiven
	return c, nil
}

// connect builds the connections of the operators.
func connect(list []Operator, set limits.Set, log *slog.Logger) (operators, error) {
	var out operators
	for _, o := range list {
		a, kind, err := o.adapter(set, log)
		if err != nil {
			return nil, fmt.Errorf("the operator %s: %w", o.ID, err)
		}
		// The pages of a secret are divided by one rule, so an operator that
		// takes less would cut them.
		if l := a.Limits(); l.CharsGSM7 != 0 && l.CharsGSM7 < confirm.PageGSM7 || l.CharsUCS2 != 0 && l.CharsUCS2 < confirm.PageUCS2 {
			return nil, fmt.Errorf("the operator %s takes shorter pages than %d characters or %d outside GSM-7", o.ID, confirm.PageGSM7, confirm.PageUCS2)
		}
		out = append(out, ussd.Configured{ID: o.ID, Kind: kind, Adapter: a})
	}
	return out, nil
}

func (o Operator) adapter(set limits.Set, log *slog.Logger) (adapter.Adapter, string, error) {
	p, err := profile.Lookup(o.Profile)
	if err != nil {
		return nil, "", err //nolint:wrapcheck // named by the caller
	}
	cfg := adapter.Config{ID: o.ID, Values: o.Values, Logger: log}
	if cfg.Networks, err = o.networks(); err != nil {
		return nil, "", err
	}
	if cfg.Secrets, err = o.secrets(); err != nil {
		return nil, "", err
	}
	path, err := o.pathSecret()
	if err != nil {
		return nil, "", err
	}
	if err := profile.Validate(p, cfg.Values, cfg.Secrets); err != nil {
		return nil, "", err //nolint:wrapcheck // named by the caller
	}
	// The institution names the networks of its operators itself.
	policy := httpx.Policy{Allow: cfg.Networks}
	var a adapter.Adapter
	switch p.Kind {
	case "http":
		a, err = httpgw.New(cfg, httpgw.Options{Profile: p, Limits: set, PathSecret: path})
	case "africastalking":
		cfg.Client, err = httpx.NewClient(httpx.Options{Destination: httpx.KindUSSDProvider, Policy: policy, Timeout: time.Duration(set.Get(limits.UssdAPIBudget)) * time.Millisecond})
		if err == nil {
			a, err = byAddress(cfg, set, path)
		}
	case "smpp":
		a, err = message(cfg, p, policy, set)
	default:
		err = errors.New("the gateway has no connection of the profile's kind")
	}
	return a, p.Kind, err //nolint:wrapcheck // named by the caller
}

// byAddress is a provider that proves itself by a secret in the address alone.
func byAddress(cfg adapter.Config, set limits.Set, path string) (adapter.Adapter, error) {
	if len(path) < minPathSecret {
		return nil, fmt.Errorf("the provider signs nothing, so its address needs a secret of at least %d characters", minPathSecret)
	}
	a, err := africastalking.New(cfg, africastalking.Options{Limits: set})
	if err != nil {
		return nil, err //nolint:wrapcheck // named by the caller
	}
	return &addressed{Served: a, hash: sha256.Sum256([]byte(path))}, nil
}

// minPathSecret is 128 bits written in unpadded base64.
const minPathSecret = 22

type addressed struct {
	adapter.Served

	hash [sha256.Size]byte
}

// HTTPHandler compares the secret of the address before anything else is read.
func (a *addressed) HTTPHandler(h adapter.Handler) http.Handler {
	inner := a.Served.HTTPHandler(h)
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		secret, _, _ := strings.Cut(strings.TrimPrefix(r.URL.Path, "/"), "/")
		sum := sha256.Sum256([]byte(secret))
		if subtle.ConstantTimeCompare(sum[:], a.hash[:]) != 1 {
			w.WriteHeader(http.StatusNotFound)
			return
		}
		inner.ServeHTTP(w, r)
	})
}

func message(cfg adapter.Config, p profile.Profile, policy httpx.Policy, set limits.Set) (adapter.Adapter, error) {
	dialer, err := httpx.GuardedDialer(httpx.KindUSSDOperator, policy)
	if err != nil {
		return nil, err //nolint:wrapcheck // named by the caller
	}
	params, err := smpp.ParamsFromProfile(p, cfg.Values, cfg.Secrets)
	if err != nil {
		return nil, err //nolint:wrapcheck // named by the caller
	}
	params.Dial = dialer.DialContext
	return smpp.New(cfg, params, set) //nolint:wrapcheck // named by the caller
}
