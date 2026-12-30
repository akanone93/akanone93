// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package smpp connects the USSD channel to operators over SMPP 3.4 and 5.0
// (USSD-005, ADR-0129). It is a client for the few PDUs USSD and SMS need. It
// keeps no session of its own: a reply is built from the message it answers,
// so that any instance can serve any step (USSD-010).
package smpp

import (
	"context"
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"log/slog"
	mathrand "math/rand/v2"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/pxl/phone"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/gsm7"
)

const (
	busyText    = "The service is busy. Please try again later."
	failureText = "Service unavailable. Please try again later."
	// The bounds of the pause the operator's throttling imposes.
	minPenalty, maxPenalty = 100 * time.Millisecond, 5 * time.Second
	sendAttempts           = 4
)

var errNotBound = errors.New("smpp: no connection to the operator is bound")

// Adapter is the SMPP connections to one operator.
type Adapter struct {
	adapter.Unsupported

	id     string
	p      Params
	logger *slog.Logger
	now    func() time.Time
	budget time.Duration

	mu       sync.Mutex
	links    []*link
	turn     int
	handler  adapter.Handler
	active   int
	max      int
	draining bool
	idle     chan struct{}

	paceMu  sync.Mutex
	next    time.Time
	penalty time.Duration

	work sync.WaitGroup
}

var _ adapter.Adapter = (*Adapter)(nil)

// New returns the adapter of a configured connection. It connects when Run is
// called.
func New(cfg adapter.Config, p Params, lim limits.Set) (*Adapter, error) {
	p.Connections = int(min(int64(max(p.Connections, 1)), lim.Get(limits.UssdConnectionsPerAdapter)))
	p.Window = max(p.Window, 1)
	for d, fallback := range map[*time.Duration]time.Duration{
		&p.EnquireInterval: 30 * time.Second, &p.ReplyTimeout: 10 * time.Second,
		&p.ReconnectMin: time.Second, &p.ReconnectMax: time.Minute,
	} {
		if *d <= 0 {
			*d = fallback
		}
	}
	if p.BindMode == "" {
		p.BindMode = BindModeTransceiver
	}
	if p.SessionBy == "" {
		p.SessionBy = SessionByITS
	}
	if p.Version == 0 {
		p.Version = 0x34
	}
	p.Networks = cfg.Networks
	if err := p.check(); err != nil {
		return nil, err
	}
	a := &Adapter{
		id: cfg.ID, p: p, logger: cfg.Logger, now: cfg.Now, max: p.MaxHandlers,
		budget: time.Duration(lim.Get(limits.UssdResponseBudget)+lim.Get(limits.UssdAPIBudget)) * time.Millisecond,
	}
	if a.max <= 0 {
		a.max = p.Window * p.Connections
	}
	if p.Limits.Response > 0 {
		a.budget = min(a.budget, p.Limits.Response)
	}
	if a.logger == nil {
		a.logger = slog.New(slog.DiscardHandler)
	}
	if a.now == nil {
		a.now = time.Now
	}
	return a, nil
}

// Capabilities are those of the configured connection.
func (a *Adapter) Capabilities() adapter.Capability { return a.p.Capabilities }

// Limits are those of the operator's profile.
func (a *Adapter) Limits() adapter.Limits { return a.p.Limits }

// Ready is nil while at least one connection is bound.
func (a *Adapter) Ready() error {
	a.mu.Lock()
	defer a.mu.Unlock()
	if len(a.links) == 0 {
		return errNotBound
	}
	return nil
}

// Run keeps the connections bound until ctx ends, then answers what is in
// flight and unbinds.
func (a *Adapter) Run(ctx context.Context, h adapter.Handler) error {
	a.mu.Lock()
	a.handler, a.draining = h, false
	a.mu.Unlock()

	modes := []BindMode{a.p.BindMode}
	if a.p.BindMode == BindModeTransmitterReceiver {
		modes = []BindMode{BindModeTransmitter, BindModeReceiver}
	}
	stop := make(chan struct{})
	var conns sync.WaitGroup
	for i := range a.p.Connections * len(modes) {
		conns.Add(1)
		go func() {
			defer conns.Done()
			a.keep(ctx, stop, modes[i%len(modes)])
		}()
	}
	<-ctx.Done()
	a.drain()
	close(stop)
	conns.Wait()
	a.work.Wait()
	return nil
}

// drain waits for the handlers in flight, which end within their budget.
func (a *Adapter) drain() {
	a.mu.Lock()
	a.draining = true
	if a.active == 0 {
		a.mu.Unlock()
		return
	}
	a.idle = make(chan struct{})
	idle := a.idle
	a.mu.Unlock()
	select {
	case <-idle:
	case <-time.After(a.budget + a.p.ReplyTimeout):
	}
}

// keep holds one connection: it binds, serves until the link fails and tries
// again with exponential back-off and full jitter, so that a refused password
// does not hammer the operator and instances do not return all at once.
func (a *Adapter) keep(ctx context.Context, stop <-chan struct{}, mode BindMode) {
	dialCtx, cancel := context.WithCancel(ctx)
	defer cancel()
	for attempt := 0; ctx.Err() == nil; attempt++ {
		l, err := dial(dialCtx, a.p, mode, a.receive)
		if err != nil {
			if ctx.Err() == nil {
				a.logger.Warn("SMPP bind failed", "adapter", a.id, "attempt", attempt, "error", err)
			}
		} else {
			since := time.Now()
			a.add(l)
			select {
			case <-l.done:
				a.logger.Warn("SMPP connection lost", "adapter", a.id)
			case <-stop:
				l.unbind() //nolint:contextcheck // it is sent when the context has ended
			}
			a.remove(l)
			l.wg.Wait()
			// A link that held is not a failure to count against the next.
			if time.Since(since) > a.p.ReconnectMax {
				attempt = 0
			}
		}
		ceiling := a.p.ReconnectMax
		if attempt < 30 {
			ceiling = min(ceiling, a.p.ReconnectMin<<attempt)
		}
		wait := a.p.ReconnectMin
		if ceiling > wait {
			wait += mathrand.N(ceiling - wait) //nolint:gosec // G404: a spread of retries, no secret
		}
		select {
		case <-ctx.Done():
		case <-time.After(wait):
		}
	}
}

func (a *Adapter) add(l *link) {
	a.mu.Lock()
	defer a.mu.Unlock()
	a.links = append(a.links, l)
}

func (a *Adapter) remove(l *link) {
	a.mu.Lock()
	defer a.mu.Unlock()
	a.links = slices.DeleteFunc(a.links, func(o *link) bool { return o == l })
}

// pick returns a link that can send: prefer while it lives, else the next in
// turn.
func (a *Adapter) pick(prefer *link) (*link, error) {
	a.mu.Lock()
	defer a.mu.Unlock()
	if prefer != nil && prefer.mode != BindModeReceiver && slices.Contains(a.links, prefer) {
		return prefer, nil
	}
	for range a.links {
		a.turn++
		if l := a.links[a.turn%len(a.links)]; l.mode != BindModeReceiver {
			return l, nil
		}
	}
	return nil, errNotBound
}

// pace waits for the next free slot of the throughput, later when the
// operator has asked to slow down.
func (a *Adapter) pace(ctx context.Context) error {
	a.paceMu.Lock()
	gap := a.penalty
	if a.p.Throughput > 0 {
		gap = max(gap, time.Second/time.Duration(a.p.Throughput))
	}
	at := a.next
	if now := time.Now(); at.Before(now) {
		at = now
	}
	a.next = at.Add(gap)
	a.paceMu.Unlock()
	select {
	case <-time.After(time.Until(at)):
		return nil
	case <-ctx.Done():
		return fmt.Errorf("smpp: waiting for the throughput: %w", ctx.Err())
	}
}

func (a *Adapter) throttled(yes bool) {
	a.paceMu.Lock()
	defer a.paceMu.Unlock()
	switch {
	case yes:
		a.penalty = min(max(2*a.penalty, minPenalty), maxPenalty)
		a.next = time.Now().Add(a.penalty)
	case a.penalty > minPenalty:
		a.penalty /= 2
	default:
		a.penalty = 0
	}
}

// submit sends a message and returns the operator's ID of it. A throttled or
// full operator is asked again, more slowly.
func (a *Adapter) submit(ctx context.Context, prefer *link, p *PDU) (string, error) {
	for attempt := 1; ; attempt++ {
		if err := a.pace(ctx); err != nil {
			return "", err
		}
		l, err := a.pick(prefer)
		if err != nil {
			return "", err
		}
		resp, err := l.request(ctx, p)
		if err != nil {
			return "", err
		}
		busy := resp.Status == StatusThrottled || resp.Status == StatusQueueFull
		a.throttled(busy)
		switch {
		case resp.Status == StatusOK && resp.ID != GenericNack:
			return resp.MessageID, nil
		case !busy || attempt == sendAttempts:
			return "", fmt.Errorf("smpp: the operator refused the message with status %#x", uint32(resp.Status))
		}
	}
}

// admit reserves a place for one message. New sessions are admitted up to the
// bound; what belongs to running ones up to twice the bound.
func (a *Adapter) admit(begin bool) (admitted, over bool) {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.active >= 2*a.max {
		return false, true
	}
	a.active++
	a.work.Add(1)
	return true, begin && (a.draining || a.active > a.max)
}

func (a *Adapter) release() {
	a.mu.Lock()
	defer a.mu.Unlock()
	a.active--
	if a.active == 0 && a.idle != nil {
		close(a.idle)
		a.idle = nil
	}
	a.work.Done()
}

func answer(l *link, p *PDU, status Status) {
	_ = l.send(&PDU{ID: p.ID | responseBit, Sequence: p.Sequence, Status: status})
}

// receive is called by a link's reader for deliver_sm and data_sm; it must
// not block it.
func (a *Adapter) receive(l *link, p *PDU) {
	op, isUSSD := p.TLV(TagUSSDServiceOp)
	var work func(context.Context, bool)
	begin := false
	if isUSSD && len(op) == 1 {
		m, ok := a.inbound(p, int(op[0]))
		if !ok {
			answer(l, p, StatusSysErr)
			return
		}
		begin = m.event.Kind == adapter.EventBegin
		work = func(ctx context.Context, busy bool) {
			answer(l, p, StatusOK)
			a.serve(ctx, l, m, busy)
		}
	} else if r, ok := receipt(p); ok {
		r.Adapter, r.At = a.id, a.now()
		work = func(ctx context.Context, _ bool) {
			// A report that could not be recorded is sent again.
			status := StatusOK
			if err := a.handler.HandleDelivery(ctx, r); err != nil {
				status = StatusSysErr
			}
			answer(l, p, status)
		}
	} else {
		// A plain message from a phone is nothing a session takes.
		answer(l, p, StatusOK)
		return
	}
	admitted, busy := a.admit(begin)
	if !admitted {
		answer(l, p, StatusThrottled)
		return
	}
	go func() {
		defer a.release()
		ctx, cancel := context.WithTimeout(context.Background(), a.budget)
		defer cancel()
		work(ctx, busy)
	}()
}

// message is an event and what the reply to it needs.
type message struct {
	event adapter.Event
	in    *PDU
}

// inbound reads a USSD message as an event.
func (a *Adapter) inbound(p *PDU, op int) (message, bool) {
	e := adapter.Event{Adapter: a.id, ReceivedAt: a.now()}
	info, hasInfo := p.TLV(TagITSSessionInfo)
	hasInfo = hasInfo && len(info) == 2
	o := a.p.Ops
	switch {
	case hasInfo && info[1]&1 != 0 || op == o.End:
		e.Kind = adapter.EventEnd
	case op == o.Abort:
		e.Kind = adapter.EventAbort
	case op == o.Begin || op == o.BeginAlt:
		e.Kind = adapter.EventBegin
	case op == o.Continue:
		e.Kind = adapter.EventContinue
	default:
		return message{}, false
	}
	number := p.Source.Addr
	if p.Source.TON == 1 && !strings.HasPrefix(number, "+") {
		number = "+" + number
	}
	msisdn, ok := phone.E164(number, a.p.Country)
	if !ok {
		msisdn, ok = phone.E164("+"+number, a.p.Country)
	}
	if !ok {
		return message{}, false
	}
	e.MSISDN = msisdn
	var num []byte
	if a.p.SessionBy == SessionByITS {
		if !hasInfo {
			return message{}, false
		}
		num = info[:1]
	}
	e.Session = a.sessionID(msisdn, num)
	if hasInfo {
		e.Sequence = uint64(info[1] >> 1)
	}
	e.Text = a.decode(p)
	if e.Kind == adapter.EventBegin {
		// Some operators send what was dialled, others put the code in the
		// destination address.
		if !strings.HasPrefix(e.Text, "*") {
			dialled := "*" + strings.Trim(p.Dest.Addr, "*#")
			if e.Text != "" {
				dialled += "*" + strings.Trim(e.Text, "*#")
			}
			e.Text = dialled + "#"
		}
		e.ShortCode, e.SubCode, _ = strings.Cut(strings.TrimSuffix(strings.TrimPrefix(e.Text, "*"), "#"), "*")
	}
	return message{event: e, in: p}, true
}

// sessionID is the same on every instance and does not reveal the number.
func (a *Adapter) sessionID(msisdn string, num []byte) string {
	mac := hmac.New(sha256.New, []byte(a.p.Password))
	fmt.Fprintf(mac, "%s\x00%s\x00%x", a.id, msisdn, num)
	return hex.EncodeToString(mac.Sum(nil)[:16])
}

func (a *Adapter) decode(p *PDU) string {
	b := p.ShortMessage
	if v, ok := p.TLV(TagMessagePayload); ok && len(b) == 0 {
		b = v
	}
	switch p.DataCoding {
	case a.p.DCSUCS2:
		return ucs2Decode(b)
	case a.p.DCSGSM, 0:
		if a.p.Packed {
			b = unpack(b)
		}
		return gsm7.Decode(b)
	}
	// Anything else is read as Latin-1, which holds ASCII.
	runes := make([]rune, len(b))
	for i, c := range b {
		runes[i] = rune(c)
	}
	return string(runes)
}

// encode writes a screen's text in the asked alphabet, in UCS-2 when GSM-7
// cannot hold it.
func (a *Adapter) encode(text string, enc adapter.Encoding) ([]byte, byte) {
	if enc == adapter.EncodingGSM7 {
		if septets, ok := gsm7.Encode(text); ok {
			if a.p.Packed {
				septets = pack(septets, 0)
			}
			return septets, a.p.DCSGSM
		}
	}
	return ucs2Encode(text), a.p.DCSUCS2
}

// setText puts a screen into short_message, or into message_payload when it
// is too long for that.
func setText(p *PDU, b []byte) {
	if len(b) > 254 {
		p.TLVs = append(p.TLVs, TLV{Tag: TagMessagePayload, Value: b})
		return
	}
	p.ShortMessage = b
}

// serve asks the handler and submits its screen.
func (a *Adapter) serve(ctx context.Context, l *link, m message, busy bool) {
	var reply adapter.Reply
	if busy {
		reply = adapter.Reply{Text: busyText, End: true}
	} else {
		var err error
		if reply, err = a.ask(ctx, m.event); err != nil {
			a.logger.Error("gateway session not answered", "adapter", a.id)
			reply = adapter.Reply{Text: failureText, End: true}
		}
	}
	if m.event.Kind == adapter.EventEnd || m.event.Kind == adapter.EventAbort {
		return
	}
	op := a.p.Ops.Request
	if reply.End {
		op = a.p.Ops.Response
	}
	out := &PDU{
		ID: SubmitSM, ServiceType: a.p.ServiceType, Source: m.in.Dest, Dest: m.in.Source,
		TLVs: []TLV{{Tag: TagUSSDServiceOp, Value: []byte{byte(op)}}}, //nolint:gosec // G115: one octet (settings.op)
	}
	if info, ok := m.in.TLV(TagITSSessionInfo); ok && len(info) == 2 {
		last := info[1] &^ 1
		if reply.End {
			last |= 1
		}
		out.TLVs = append(out.TLVs, TLV{Tag: TagITSSessionInfo, Value: []byte{info[0], last}})
	}
	text, coding := a.encode(reply.Text, reply.Encoding)
	out.DataCoding = coding
	setText(out, text)
	// The budget may be spent; the screen that says so must still go out.
	sending, cancel := context.WithTimeout(context.Background(), a.p.ReplyTimeout)
	defer cancel()
	if _, err := a.submit(sending, l, out); err != nil { //nolint:contextcheck // see above
		a.logger.Error("gateway screen not sent", "adapter", a.id, "error", err)
	}
}

// ask runs the handler within the budget, also one that ignores its context
// or panics.
func (a *Adapter) ask(ctx context.Context, e adapter.Event) (adapter.Reply, error) {
	type result struct {
		reply adapter.Reply
		err   error
	}
	done := make(chan result, 1)
	go func() {
		res := result{err: errors.New("smpp: the handler panicked")}
		defer func() {
			_ = recover() // the session is ended by the caller
			done <- res
		}()
		res.reply, res.err = a.handler.HandleUSSD(ctx, e)
	}()
	select {
	case res := <-done:
		return res.reply, res.err
	case <-ctx.Done():
		return adapter.Reply{}, ctx.Err() //nolint:wrapcheck // the end of the context
	}
}

// Push starts a session from the network's side.
func (a *Adapter) Push(ctx context.Context, p adapter.Push) (string, error) {
	if !a.p.Capabilities.Has(adapter.CapabilityPush) {
		return "", adapter.Missing("push") //nolint:wrapcheck // a domain error
	}
	op, last := a.p.Ops.Push, byte(0)
	if !p.Reply {
		op, last = a.p.Ops.Notify, 1
	}
	var num [1]byte
	_, _ = rand.Read(num[:]) // never fails
	out := &PDU{
		ID: SubmitSM, ServiceType: a.p.ServiceType,
		Source: Address{Addr: p.ShortCode}, Dest: a.destination(p.MSISDN),
		TLVs: []TLV{{Tag: TagUSSDServiceOp, Value: []byte{byte(op)}}}, //nolint:gosec // G115: one octet (settings.op)
	}
	session := a.sessionID(p.MSISDN, nil)
	if a.p.SessionBy == SessionByITS {
		out.TLVs = append(out.TLVs, TLV{Tag: TagITSSessionInfo, Value: []byte{num[0], last}})
		session = a.sessionID(p.MSISDN, num[:])
	}
	text, coding := a.encode(p.Text, p.Encoding)
	out.DataCoding = coding
	setText(out, text)
	if _, err := a.submit(ctx, nil, out); err != nil {
		return "", plxerr.New(plxerr.GatewayUpstreamFailed, "the push was not accepted: %s", err)
	}
	return session, nil
}

// destination writes a number the way the operator's addresses are typed.
func (a *Adapter) destination(msisdn string) Address {
	return Address{TON: a.p.TON, NPI: a.p.NPI, Addr: strings.TrimPrefix(msisdn, "+")}
}
