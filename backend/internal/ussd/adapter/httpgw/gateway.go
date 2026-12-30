// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package httpgw is the adapter of operators that call the server over HTTP.
// A profile says where an event's parts are and how a screen is written
// (USSD-004, ADR-0129); every request is authenticated before it is read
// (USSD-011). The adapter keeps no session (USSD-010).
package httpgw

import (
	"context"
	"errors"
	"log/slog"
	"net/http"
	"strconv"
	"strings"
	"time"

	"github.com/nightCode42/plux3/backend/internal/httpx"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl/phone"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
)

// failureText ends a session that the server could not answer. It says
// nothing about the cause.
const failureText = "Service unavailable. Please try again later."

// Options are what a gateway needs besides its configuration.
type Options struct {
	Profile profile.Profile
	// Limits are the registry's; the zero set means the defaults.
	Limits limits.Set
	// PathSecret is a secret last path segment, for a provider that signs
	// nothing. It stands in for a certificate or signature.
	PathSecret string
}

// Gateway is a configured HTTP connection.
type Gateway struct {
	adapter.Unsupported

	id       string
	country  string
	mapping  profile.HTTPMapping
	caps     adapter.Capability
	limits   adapter.Limits
	maxBytes int64
	budget   time.Duration
	auth     authenticator
	logger   *slog.Logger
	now      func() time.Time
}

var _ adapter.Served = (*Gateway)(nil)

// New checks the configuration and returns the gateway. It fails when
// nothing would prove who calls: no certificate, no signature and no path
// secret.
func New(cfg adapter.Config, opts Options) (*Gateway, error) {
	p := opts.Profile
	if err := profile.Validate(p, cfg.Values, cfg.Secrets); err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	mapping, err := p.Mapping(cfg.Values)
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	if err := check(mapping); err != nil {
		return nil, err
	}
	set := opts.Limits
	if set.IsZero() {
		set = limits.Defaults()
	}
	g := &Gateway{
		id: cfg.ID, country: p.CountryOf(cfg.Values), mapping: mapping,
		maxBytes: set.Get(limits.UssdGatewayRequestBytes),
		// The upstream's share comes on top of Plux's own (USSD-019).
		budget: time.Duration(set.Get(limits.UssdResponseBudget)+set.Get(limits.UssdAPIBudget)) * time.Millisecond,
		logger: cfg.Logger, now: cfg.Now,
	}
	if g.logger == nil {
		g.logger = slog.New(slog.DiscardHandler)
	}
	if g.now == nil {
		g.now = time.Now
	}
	g.auth = authenticator{
		networks:        cfg.Networks,
		certFingerprint: strings.ToLower(strings.ReplaceAll(p.Value(cfg.Values, "clientCertFingerprint"), ":", "")),
		certSubject:     p.Value(cfg.Values, "clientCertSubject"),
		hmacKey:         []byte(cfg.Secrets["hmacSecret"]),
		hmacHeader:      p.Value(cfg.Values, "hmacHeader"),
		timeHeader:      p.Value(cfg.Values, "hmacTimestampHeader"),
		bearer:          cfg.Secrets["bearerToken"],
		basicUser:       p.Value(cfg.Values, "basicUser"),
		basicPass:       cfg.Secrets["basicPassword"],
		pathSecret:      opts.PathSecret,
		now:             g.now,
	}
	a := &g.auth
	if a.pathSecret != "" && len(a.pathSecret) < minPathSecret {
		return nil, plxerr.New(plxerr.GatewayNotAuthenticated, "the path secret is shorter than %d characters", minPathSecret)
	}
	if a.pathSecret == "" && len(a.hmacKey) == 0 && a.certFingerprint == "" && a.certSubject == "" {
		return nil, plxerr.New(plxerr.GatewayNotAuthenticated, "the connection needs a client certificate or an HMAC secret")
	}
	g.caps, g.limits = capabilities(p, cfg.Values), profileLimits(p, cfg.Values)
	if r := g.limits.Response; r > 0 && r < g.budget {
		g.budget = r
	}
	return g, nil
}

// check refuses a mapping that could not read a request or write a reply.
func check(m profile.HTTPMapping) error {
	r, a := m.Request, m.Reply
	ok := false
	switch r.Format {
	case "json", "xml", "form", "query":
		ok = r.Session != "" && r.MSISDN != "" && r.Text != ""
	}
	if !ok {
		return plxerr.New(plxerr.InvalidFormat, "the request mapping needs a format and the session, number and text fields")
	}
	if m.TextMode != "last" && m.TextMode != "cumulative" {
		return plxerr.New(plxerr.InvalidFormat, "the text mode is last or cumulative")
	}
	switch e := m.Events; {
	case r.Type != "" && e.Begin != "":
	case e.FirstRequest == "emptyText":
	case e.FirstRequest == "flag" && e.Flag != "":
	default:
		return plxerr.New(plxerr.InvalidFormat, "the mapping does not say how a new session is told")
	}
	switch a.Format {
	case "text":
		ok = a.ContinuePrefix != a.EndPrefix
	case "json", "form":
		ok = a.TextField != "" && a.ActionField != "" && a.ContinueValue != a.EndValue
	case "xml":
		ok = a.Root != "" && a.TextField != "" && a.ActionField != "" && a.ContinueValue != a.EndValue
	default:
		ok = false
	}
	if !ok {
		return plxerr.New(plxerr.InvalidFormat, "the reply mapping does not tell a continuing screen from a last one")
	}
	return nil
}

// capabilities are those this adapter can serve: a profile's list, and UCS-2
// where the administrator says the operator shows it.
func capabilities(p profile.Profile, values map[string]string) adapter.Capability {
	var c adapter.Capability
	for _, name := range p.Capabilities {
		switch name {
		case "deliveryReports":
			c |= adapter.CapabilityDeliveryReports
		case "ucs2":
			c |= adapter.CapabilityUCS2
		}
	}
	if p.Value(values, "ucs2") == "true" {
		c |= adapter.CapabilityUCS2
	}
	return c
}

// profileLimits are the profile's budgets, which a configured value replaces.
func profileLimits(p profile.Profile, values map[string]string) adapter.Limits {
	pick := func(name string, fallback int) int {
		if n, err := strconv.Atoi(p.Value(values, name)); err == nil {
			return n
		}
		return fallback
	}
	l := p.Limits
	return adapter.Limits{
		CharsGSM7: pick("charsGsm", l.CharsGsm),
		CharsUCS2: pick("charsUcs2", l.CharsUcs2),
		Response:  time.Duration(pick("responseMs", l.ResponseMs)) * time.Millisecond,
		Session:   time.Duration(pick("sessionMs", l.SessionMs)) * time.Millisecond,
	}
}

// Capabilities are those of the configured connection.
func (g *Gateway) Capabilities() adapter.Capability { return g.caps }

// Limits are those of the operator's profile.
func (g *Gateway) Limits() adapter.Limits { return g.limits }

// Run waits for ctx to end: the operator does the calling.
func (*Gateway) Run(ctx context.Context, _ adapter.Handler) error {
	<-ctx.Done()
	return nil
}

// Ready reports that the connection can serve; it holds no link of its own.
func (*Gateway) Ready() error { return nil }

// HTTPHandler answers the operator's requests.
func (g *Gateway) HTTPHandler(h adapter.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) { g.serve(w, r, h) })
}

// refuse answers a caller that is not let in. Nothing of the request is
// logged: its body and path hold numbers and secrets.
func (g *Gateway) refuse(w http.ResponseWriter, status int, reason string) {
	g.logger.Warn("gateway request refused", "adapter", g.id,
		"code", plxerr.GatewayNotAuthenticated, "reason", reason)
	w.WriteHeader(status)
}

// route splits the path into the callback it names and the segment that may
// carry the secret.
func (g *Gateway) route(path string) (callback, segment string) {
	parts := strings.Split(strings.Trim(path, "/"), "/")
	last := parts[len(parts)-1]
	d := g.mapping.Delivery
	if (g.mapping.EndPath != "" && last == g.mapping.EndPath) || (d != nil && last == d.Path) {
		callback, parts = last, parts[:len(parts)-1]
	}
	if len(parts) > 0 {
		segment = parts[len(parts)-1]
	}
	return callback, segment
}

func (g *Gateway) serve(w http.ResponseWriter, r *http.Request, h adapter.Handler) {
	if !g.auth.fromNetwork(r) {
		g.refuse(w, http.StatusForbidden, "network")
		return
	}
	body, err := httpx.ReadAll(r.Body, g.maxBytes)
	if err != nil || int64(len(r.URL.RawQuery)) > g.maxBytes {
		w.WriteHeader(http.StatusRequestEntityTooLarge)
		return
	}
	format := g.mapping.Request.Format
	callback, segment := g.route(r.URL.Path)
	isDelivery := g.mapping.Delivery != nil && callback == g.mapping.Delivery.Path
	signed := body
	if format == "query" && !isDelivery {
		signed = []byte(r.URL.RawQuery)
	}
	if !g.auth.proven(r, segment, signed) {
		g.refuse(w, http.StatusUnauthorized, "credentials")
		return
	}
	method := http.MethodPost
	if format == "query" && !isDelivery {
		method, body = http.MethodGet, signed
	}
	if r.Method != method {
		w.Header().Set("Allow", method)
		w.WriteHeader(http.StatusMethodNotAllowed)
		return
	}
	if isDelivery {
		g.delivery(r.Context(), w, h, body)
		return
	}
	values, err := parseBody(format, body)
	if err != nil {
		w.WriteHeader(http.StatusBadRequest)
		return
	}
	event, err := g.event(values, g.mapping.EndPath != "" && callback == g.mapping.EndPath)
	if err != nil {
		g.logger.Warn("gateway request not understood", "adapter", g.id)
		w.WriteHeader(http.StatusBadRequest)
		return
	}
	g.answer(r.Context(), w, h, event)
}

// answer asks the handler within the response budget and ends the session in
// the operator's own form when there is no answer in time.
func (g *Gateway) answer(ctx context.Context, w http.ResponseWriter, h adapter.Handler, e adapter.Event) {
	ctx, cancel := context.WithTimeout(ctx, g.budget)
	defer cancel()
	type result struct {
		reply adapter.Reply
		err   error
	}
	done := make(chan result, 1)
	go func() {
		res := result{err: errors.New("the handler panicked")}
		defer func() {
			_ = recover() // the session is ended below instead
			done <- res
		}()
		res.reply, res.err = h.HandleUSSD(ctx, e)
	}()
	var res result
	select {
	case res = <-done:
	case <-ctx.Done():
		res.err = ctx.Err()
	}
	if res.err != nil {
		g.logger.Error("gateway session not answered", "adapter", g.id)
		res.reply = adapter.Reply{Text: failureText, End: true}
	}
	if e.Kind == adapter.EventEnd || e.Kind == adapter.EventAbort {
		// The session is over: there is no screen to show.
		w.WriteHeader(http.StatusOK)
		return
	}
	g.write(w, res.reply)
}

// event builds the event of a request.
func (g *Gateway) event(v fields, endCallback bool) (adapter.Event, error) {
	m := g.mapping.Request
	text := v[m.Text]
	e := adapter.Event{
		Adapter: g.id, Session: v[m.Session], Text: text,
		Kind: g.kind(v, endCallback), ReceivedAt: g.now(),
	}
	if m.Network != "" {
		e.Network = v[m.Network]
	}
	if e.Session == "" || e.Kind == 0 {
		return adapter.Event{}, errMalformed
	}
	over := e.Kind == adapter.EventEnd || e.Kind == adapter.EventAbort
	if number := v[m.MSISDN]; number != "" || !over {
		msisdn, ok := g.msisdn(number)
		if !ok {
			return adapter.Event{}, errMalformed
		}
		e.MSISDN = msisdn
	}
	var err error
	if e.Sequence, err = sequence(v, m.Sequence); err != nil {
		return adapter.Event{}, err
	}
	switch {
	case e.Kind == adapter.EventBegin:
		if m.Code != "" && v[m.Code] != "" {
			e.Text = v[m.Code]
		}
		e.ShortCode, e.SubCode = codeOf(e.Text)
	case g.mapping.TextMode == "cumulative" && text != "":
		parts := strings.Split(text, "*")
		e.Text, e.History = parts[len(parts)-1], text
		if m.Code != "" {
			e.ShortCode, _ = codeOf(v[m.Code])
		}
		// The count tells "1" then "1" from one reply delivered twice.
		if e.Sequence == 0 {
			e.Sequence = uint64(len(parts))
		}
	}
	return e, nil
}

// msisdn returns a number in its international form. Some gateways send that
// form without its plus.
func (g *Gateway) msisdn(number string) (string, bool) {
	if out, ok := phone.E164(number, g.country); ok {
		return out, true
	}
	return phone.E164("+"+number, g.country)
}

// sequence reads the number of an event from a field; 0 when the gateway
// sends none.
func sequence(v fields, name string) (uint64, error) {
	if name == "" || v[name] == "" {
		return 0, nil
	}
	n, err := strconv.ParseUint(v[name], 10, 64)
	if err != nil {
		return 0, errMalformed
	}
	return n, nil
}

// codeOf splits what was dialled into the short code and what follows it.
func codeOf(dialled string) (code, sub string) {
	code, sub, _ = strings.Cut(strings.TrimSuffix(strings.TrimPrefix(dialled, "*"), "#"), "*")
	return code, sub
}

// kind tells what happened; zero when the request does not say.
func (g *Gateway) kind(v fields, endCallback bool) adapter.EventKind {
	if endCallback {
		return adapter.EventEnd
	}
	m, events := g.mapping.Request, g.mapping.Events
	if m.Type != "" && events.Begin != "" {
		switch value := v[m.Type]; value {
		case "":
		case events.Begin:
			return adapter.EventBegin
		case events.Continue:
			return adapter.EventContinue
		case events.End:
			return adapter.EventEnd
		case events.Abort:
			return adapter.EventAbort
		default:
			return 0
		}
	}
	switch events.FirstRequest {
	case "emptyText":
		if v[m.Text] == "" {
			return adapter.EventBegin
		}
		return adapter.EventContinue
	case "flag":
		if v[events.Flag] == events.FlagValue {
			return adapter.EventBegin
		}
		return adapter.EventContinue
	}
	return 0
}

// delivery passes a delivery report on (USSD-030).
func (g *Gateway) delivery(ctx context.Context, w http.ResponseWriter, h adapter.Handler, body []byte) {
	m := g.mapping.Delivery
	v, err := parseForm(string(body))
	if err != nil || v[m.ID] == "" {
		w.WriteHeader(http.StatusBadRequest)
		return
	}
	states := map[string]adapter.DeliveryState{
		"pending": adapter.DeliveryPending, "delivered": adapter.DeliveryDelivered, "failed": adapter.DeliveryFailed,
	}
	state, ok := states[m.States[v[m.Status]]]
	if !ok {
		w.WriteHeader(http.StatusBadRequest)
		return
	}
	ctx, cancel := context.WithTimeout(ctx, g.budget)
	defer cancel()
	report := adapter.DeliveryReport{Adapter: g.id, ProviderID: v[m.ID], State: state, Reason: v[m.Reason], At: g.now()}
	if err := h.HandleDelivery(ctx, report); err != nil {
		// The operator sends the report again.
		g.logger.Error("delivery report not recorded", "adapter", g.id)
		w.WriteHeader(http.StatusServiceUnavailable)
	}
}
