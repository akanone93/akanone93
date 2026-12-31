// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package securegw

import (
	"context"
	"crypto/ecdh"
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"encoding/base64"
	"errors"
	"fmt"
	"log/slog"
	"maps"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"github.com/prometheus/client_golang/prometheus"

	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/link"
	"github.com/nightCode42/plux3/backend/internal/ussd/sealed"
)

// Role answers the events of the gateway: the ussd role behind the link.
type Role interface {
	Ask(ctx context.Context, e link.Event) (link.Reply, error)
}

// Options are what a gateway needs.
type Options struct {
	Role  Role
	Shelf *Shelf
	// Application is the name the envelopes are sealed for, and Key its public
	// P-256 key under KeyID.
	Application string
	Key         *ecdh.PublicKey
	KeyID       string
	Signer      *sealed.Signer
	// Content bounds a content.
	Content confirm.Limits
	// Shortest and Longest bound the digits of a secret; 4 and 12 when zero.
	Shortest, Longest int
	// Lifetime is how long a session without an event is kept, and Sessions
	// how many there may be at a time.
	Lifetime time.Duration
	Sessions int
	// GSMOnly are the connections whose operator shows no letter outside GSM-7. A
	// secret is not asked for with a page that the phone would garble.
	GSMOnly map[string]bool
	// Failure is the neutral text that ends a session.
	Failure  string
	Log      *slog.Logger
	Registry prometheus.Registerer
	Now      func() time.Time
}

// session is one session of an operator.
type session struct {
	mu sync.Mutex
	// id is the gateway's own; the operator's could be guessed or used again.
	id       string
	sequence uint64
	secret   *pending
	// last is the last answer, and theirs and typed tell its event from a new
	// one. typed is a keyed hash: it may be of a secret.
	last   adapter.Reply
	theirs uint64
	typed  [sha256.Size]byte
	// at is the time of the last event in milliseconds, and over that the
	// session has ended. Both are read without mu.
	at   atomic.Int64
	over atomic.Bool
}

// Gate stands between the operators and the role.
type Gate struct {
	o   Options
	key [32]byte

	mu       sync.Mutex
	sessions map[string]*session
	swept    time.Time

	events  *prometheus.CounterVec
	refused *prometheus.CounterVec
}

// New checks the options and returns the gate.
func New(o Options) (*Gate, error) {
	if o.Role == nil || o.Shelf == nil || o.Signer == nil || o.Key == nil || o.Key.Curve() != ecdh.P256() ||
		o.Application == "" || o.KeyID == "" || o.Lifetime <= 0 || o.Sessions <= 0 || o.Failure == "" || o.Log == nil || o.Registry == nil {
		return nil, errors.New("securegw: the gateway lacks a part of its configuration")
	}
	if o.Shortest == 0 && o.Longest == 0 {
		o.Shortest, o.Longest = 4, 12
	}
	if o.Shortest < 2 || o.Longest < o.Shortest || o.Longest > sealed.MaxSecret {
		return nil, fmt.Errorf("securegw: a secret has 2 to %d digits", sealed.MaxSecret)
	}
	if o.Now == nil {
		o.Now = time.Now
	}
	if o.Shelf.asks(o.Failure) {
		return nil, errors.New("securegw: the text of a failure names a secret")
	}
	g := &Gate{
		o: o, sessions: map[string]*session{},
		events: prometheus.NewCounterVec(prometheus.CounterOpts{
			Name: "plux_ussd_gateway_events_total", Help: "Events of operators by their kind and outcome.",
		}, []string{"kind", "outcome"}),
		refused: prometheus.NewCounterVec(prometheus.CounterOpts{
			Name: "plux_ussd_gateway_refused_pages_total", Help: "Pages of the ussd role that were not sent, by reason. Any of them deserves a look.",
		}, []string{"reason"}),
	}
	if _, err := rand.Read(g.key[:]); err != nil {
		return nil, fmt.Errorf("securegw: %w", err)
	}
	for _, c := range []prometheus.Collector{g.events, g.refused} {
		if err := o.Registry.Register(c); err != nil {
			return nil, fmt.Errorf("securegw: register the metrics: %w", err)
		}
	}
	return g, nil
}

// HandleDelivery drops a delivery report: the gateway sends no messages.
func (*Gate) HandleDelivery(context.Context, adapter.DeliveryReport) error { return nil }

// HandleUSSD answers an event of an operator. It returns no error: a person on
// the line always gets a text.
func (g *Gate) HandleUSSD(ctx context.Context, e adapter.Event) (adapter.Reply, error) {
	name := e.Adapter + "/" + e.Session
	if e.Kind == adapter.EventContinue && e.History != "" && e.ShortCode != "" && !g.known(name) {
		// A gateway that sends the whole history reports a dial with extra digits
		// as a reply. The history may as well be that of a session which this
		// process has lost, with a secret in it, so none of it is passed on.
		e.Kind, e.SubCode = adapter.EventBegin, ""
	}
	e.History = ""
	s, fresh := g.session(name, e.Kind == adapter.EventBegin)
	if s == nil {
		g.events.WithLabelValues(kindName(e.Kind), "unknown").Inc()
		return g.failure(), nil
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	if !fresh && g.repeated(s, e) {
		g.events.WithLabelValues(kindName(e.Kind), "repeated").Inc()
		return s.last, nil
	}
	if s.over.Load() {
		return g.failure(), nil
	}
	reply, outcome := g.answer(ctx, s, e)
	s.last, s.theirs, s.typed = reply, e.Sequence, g.hash(s, e.Text)
	s.at.Store(g.o.Now().UnixMilli())
	if reply.End || e.Kind == adapter.EventEnd || e.Kind == adapter.EventAbort {
		// The last answer stays for a second delivery for a moment; its
		// text is all that is kept.
		s.secret = nil
		s.over.Store(true)
	}
	g.events.WithLabelValues(kindName(e.Kind), outcome).Inc()
	return reply, nil
}

func (g *Gate) failure() adapter.Reply { return replyOf(g.o.Failure, true) }

func replyOf(text string, end bool) adapter.Reply {
	r := adapter.Reply{Text: text, End: end, Encoding: adapter.EncodingUCS2}
	if confirm.IsGSM7(text) {
		r.Encoding = adapter.EncodingGSM7
	}
	return r
}

// answer runs one new event of a session.
func (g *Gate) answer(ctx context.Context, s *session, e adapter.Event) (reply adapter.Reply, outcome string) {
	out := link.Event{V: link.Version, Session: s.id, MSISDN: e.MSISDN, Network: e.Network, At: g.o.Now().UTC()}
	switch e.Kind {
	case adapter.EventBegin:
		statement, err := g.state(sealed.KindStart, s.id, sha256.Sum256([]byte(e.MSISDN)), e.Network)
		if err != nil || e.MSISDN == "" {
			g.o.Log.ErrorContext(ctx, "a session could not be stated", "err", err)
			return g.failure(), "failed"
		}
		out.Kind, out.ShortCode, out.SubCode, out.Start = link.Begin, e.ShortCode, e.SubCode, statement
	case adapter.EventContinue:
		out.Kind = link.Continue
		if s.secret == nil {
			out.Text = e.Text
			break
		}
		if again, done := g.typed(ctx, s, e.Text, &out); done {
			return again, "secret"
		}
	case adapter.EventEnd:
		out.Kind = link.End
	case adapter.EventAbort:
		out.Kind = link.Abort
	}
	s.sequence++
	out.Sequence = s.sequence
	in, err := g.o.Role.Ask(ctx, out)
	if out.Kind == link.End || out.Kind == link.Abort {
		return adapter.Reply{End: true}, "closed"
	}
	if err != nil {
		g.o.Log.WarnContext(ctx, "the ussd role did not answer", "err", err)
		return g.failure(), "failed"
	}
	return g.show(ctx, s, in, g.o.GSMOnly[e.Adapter])
}

// typed takes a reply to a page with a secret. It is done when the page is shown
// again or the session ends; otherwise out holds what goes to the role.
func (g *Gate) typed(ctx context.Context, s *session, text string, out *link.Event) (adapter.Reply, bool) {
	p := s.secret
	switch p.read(text, g.o.Shortest, g.o.Longest) {
	case answerBack:
		s.secret, out.Text = nil, replyBack
		return adapter.Reply{}, false
	case answerSecret:
		s.secret = nil
		sent, err := g.seal(s.id, strings.TrimSpace(text), p.binding)
		if err != nil {
			g.refuse(ctx, refusedUnsealed)
			return g.failure(), true
		}
		out.Kind, out.Sealed = link.Secret, sent
		return adapter.Reply{}, false
	case answerAgain:
	}
	if p.tries > maxTries {
		g.refuse(ctx, refusedTries)
		return g.failure(), true
	}
	return replyOf(p.pages[p.at], false), true
}

// seal closes the digits to the application and signs the envelope. The string
// they came in belongs to the adapter and cannot be cleared; its memory is free
// once the event is answered.
func (g *Gate) seal(id, text string, b sealed.Binding) (*link.Sealed, error) {
	secret := []byte(text)
	defer clear(secret)
	e, err := sealed.Seal(secret, g.o.Key, g.o.KeyID, b)
	if err != nil {
		return nil, err //nolint:wrapcheck // it is only counted
	}
	raw, err := e.Canonical()
	if err != nil {
		return nil, err //nolint:wrapcheck // it is only counted
	}
	statement, err := g.state(sealed.KindSecret, id, sha256.Sum256(raw), "")
	if err != nil {
		return nil, err
	}
	return &link.Sealed{Envelope: string(raw), Statement: statement}, nil
}

func (g *Gate) state(k sealed.Kind, id string, hash [sha256.Size]byte, network string) (string, error) {
	return g.o.Signer.Sign(sealed.Claim{Kind: k, Session: id, Hash: hash, Network: network, ID: rand.Text(), At: g.o.Now()}) //nolint:wrapcheck // named by the package
}

// show checks a page of the role before it goes to the phone.
func (g *Gate) show(ctx context.Context, s *session, in link.Reply, gsmOnly bool) (adapter.Reply, string) {
	if in.Step == nil {
		if in.Text != "" && g.o.Shelf.asks(in.Text) {
			return g.deny(ctx, s, refusedWord)
		}
		return replyOf(in.Text, in.End), "page"
	}
	p, why := g.secretPage(s.id, in.Text, in.Step)
	if why != "" {
		return g.deny(ctx, s, why)
	}
	if gsmOnly && !confirm.IsGSM7(in.Text) {
		return g.deny(ctx, s, refusedLetters)
	}
	s.secret = p
	return replyOf(p.pages[0], false), "secret_page"
}

// deny ends a session whose page may not be shown, also at the role.
func (g *Gate) deny(ctx context.Context, s *session, why refusal) (adapter.Reply, string) {
	g.refuse(ctx, why)
	s.sequence++
	_, _ = g.o.Role.Ask(ctx, link.Event{V: link.Version, Kind: link.Abort, Session: s.id, Sequence: s.sequence, At: g.o.Now().UTC()})
	return g.failure(), "refused"
}

func (g *Gate) refuse(ctx context.Context, why refusal) {
	g.refused.WithLabelValues(string(why)).Inc()
	g.o.Log.ErrorContext(ctx, "a page of the ussd role was not sent", "reason", string(why))
}

// repeated reports whether the operator delivers an event again.
func (g *Gate) repeated(s *session, e adapter.Event) bool {
	if e.Kind == adapter.EventEnd || e.Kind == adapter.EventAbort {
		return s.over.Load()
	}
	if e.Kind == adapter.EventBegin {
		return true
	}
	if e.Sequence != 0 {
		return e.Sequence <= s.theirs
	}
	typed := g.hash(s, e.Text)
	return hmac.Equal(typed[:], s.typed[:]) && g.idle(s) < repeatWindow
}

func (g *Gate) hash(s *session, text string) [sha256.Size]byte {
	m := hmac.New(sha256.New, g.key[:])
	m.Write([]byte(s.id + "\x00" + text))
	return [sha256.Size]byte(m.Sum(nil))
}

func (g *Gate) known(name string) bool {
	g.mu.Lock()
	defer g.mu.Unlock()
	s := g.sessions[name]
	return s != nil && !g.gone(s)
}

func (g *Gate) idle(s *session) time.Duration { return g.o.Now().Sub(time.UnixMilli(s.at.Load())) }

// gone reports a session that nothing can belong to any more: its time is over, or
// it has ended and its last answer has been delivered again if it had to be.
func (g *Gate) gone(s *session) bool {
	idle := g.idle(s)
	return idle > g.o.Lifetime || s.over.Load() && idle > repeatWindow
}

// session finds the session of an event; begins makes one where there is none.
// It returns nil when there is no session or no room for one.
func (g *Gate) session(name string, begins bool) (s *session, fresh bool) {
	g.mu.Lock()
	defer g.mu.Unlock()
	now := g.o.Now()
	if now.Sub(g.swept) > g.o.Lifetime/4 || begins && len(g.sessions) >= g.o.Sessions && now.Sub(g.swept) > time.Second {
		g.swept = now
		maps.DeleteFunc(g.sessions, func(_ string, old *session) bool { return g.gone(old) })
	}
	if s = g.sessions[name]; s != nil && !g.gone(s) {
		return s, false
	}
	delete(g.sessions, name)
	if !begins || len(g.sessions) >= g.o.Sessions {
		return nil, false
	}
	s = &session{id: "gws_" + newID()}
	s.at.Store(now.UnixMilli())
	g.sessions[name] = s
	return s, true
}

func newID() string {
	var b [24]byte
	_, _ = rand.Read(b[:]) // never fails (crypto/rand)
	return base64.RawURLEncoding.EncodeToString(b[:])
}

func kindName(k adapter.EventKind) string {
	switch k {
	case adapter.EventBegin:
		return "begin"
	case adapter.EventContinue:
		return "continue"
	case adapter.EventEnd:
		return "end"
	case adapter.EventAbort:
		return "abort"
	}
	return "unknown"
}
