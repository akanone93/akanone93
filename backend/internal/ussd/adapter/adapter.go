// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package adapter is the one interface between the USSD channel and the
// gateways of the operators (USSD-002, ADR-0129). An adapter translates: it
// turns what an operator sends into an Event and a Reply into what the
// operator expects. It keeps no session, so that any instance can stand in
// for another (USSD-010).
package adapter

import (
	"context"
	"log/slog"
	"net/http"
	"net/netip"
	"time"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Capability is something an operator's connection can do beyond answering
// sessions. A capability an adapter lacks is reported with PLX-3203, never
// ignored (USSD-002).
type Capability uint8

// The capabilities.
const (
	// CapabilityPush starts a session from the network's side (USSD-029).
	CapabilityPush Capability = 1 << iota
	// CapabilitySMS sends messages (USSD-030).
	CapabilitySMS
	// CapabilityDeliveryReports tells whether a message arrived.
	CapabilityDeliveryReports
	// CapabilitySIMSwap answers when a SIM last changed (USSD-024).
	CapabilitySIMSwap
	// CapabilityUCS2 shows screens in UCS-2 (USSD-016).
	CapabilityUCS2
	// CapabilitySecrets is that of an institution's own gateway: it writes the
	// page of a secret itself and seals what is typed (CR-0007).
	CapabilitySecrets
)

// Has reports whether every capability of want is in c.
func (c Capability) Has(want Capability) bool { return c&want == want }

// EventKind is what happened to a session.
type EventKind uint8

// The kinds of events.
const (
	// EventBegin is a new session: Text is what was dialled.
	EventBegin EventKind = iota + 1
	// EventContinue is a reply: Text is what was typed.
	EventContinue
	// EventEnd is a session the person or the network ended.
	EventEnd
	// EventAbort is a session that failed or timed out at the operator.
	EventAbort
)

// Event is one message about a session. The adapter has authenticated the
// connection it came from and normalised the number (USSD-011).
type Event struct {
	Kind EventKind
	// Adapter is the ID of the configured adapter it came through.
	Adapter string
	// Session is the operator's ID of the session, unique per adapter while
	// the session lives.
	Session string
	// Sequence tells a new message from a repeated one (CHN-014). It is zero
	// when the operator sends none; the engine then compares Text.
	Sequence uint64
	// MSISDN is the caller in E.164 with the plus sign. It is personal data:
	// it appears in no log, metric or trace.
	MSISDN string
	// ShortCode is the code without its star and hash, such as "847", and
	// SubCode what followed it, such as "1*5", on EventBegin.
	ShortCode, SubCode string
	// Text is the reply to the last screen, on EventContinue.
	Text string
	// History is everything typed in the session so far, joined by stars, from
	// a gateway that sends it. Such a gateway reports a dial with extra digits
	// as a reply, so an EventContinue with a History may be the first event of
	// its session; ShortCode is then set as well. It can hold a PIN.
	History string
	// Network names the operator's network when the gateway serves several.
	Network string
	// ReceivedAt is when the server had the message.
	ReceivedAt time.Time
	// Start is the word of an institution's own gateway that the number has
	// dialled, on EventBegin (CR-0007). Every other connection sends none.
	Start string
	// Sealed is there in the place of Text when the person typed a secret at
	// such a gateway.
	Sealed *Sealed
}

// Sealed is a secret as the institution's own gateway passes it on: only the
// application can open it.
type Sealed struct {
	// Envelope is canonical, and Statement the gateway's word for it (package
	// ussd/sealed).
	Envelope, Statement string
}

// SecretPage is what the institution's own gateway needs to write a page with a
// secret itself, and to seal what is typed (package ussd/link).
type SecretPage struct {
	Content, Language, Release, Challenge, Nonce, ID string
}

// Encoding is how a screen's text travels.
type Encoding uint8

// The encodings.
const (
	EncodingGSM7 Encoding = iota
	EncodingUCS2
)

// Reply is the answer to an event.
type Reply struct {
	// Text is the screen, already within the operator's budget.
	Text     string
	Encoding Encoding
	// End closes the session after the screen.
	End bool
	// Secret is there when Text is the pages of a secret, joined by a line
	// feed. Only a connection with CapabilitySecrets gets one.
	Secret *SecretPage
}

// Handler answers the events of every adapter. It returns within the
// response budget or not at all: ctx ends with it (USSD-019).
type Handler interface {
	HandleUSSD(ctx context.Context, e Event) (Reply, error)
	// HandleDelivery records what became of a message (USSD-030).
	HandleDelivery(ctx context.Context, r DeliveryReport) error
}

// Push starts a session with a person (USSD-029).
type Push struct {
	MSISDN    string
	ShortCode string
	Text      string
	Encoding  Encoding
	// Reply says whether the person can answer.
	Reply bool
}

// SMS is a message to send.
type SMS struct {
	// ID is Plux's own ID of the message; a retry repeats it.
	ID     string
	MSISDN string
	// Sender is the name or number shown as the sender.
	Sender   string
	Text     string
	Encoding Encoding
}

// DeliveryState is what became of a message.
type DeliveryState uint8

// The states of a message.
const (
	DeliveryPending DeliveryState = iota + 1
	DeliveryDelivered
	DeliveryFailed
)

// DeliveryReport is the operator's word on a message.
type DeliveryReport struct {
	Adapter string
	// ProviderID is the ID SendSMS returned.
	ProviderID string
	State      DeliveryState
	// Reason is the operator's code for a failure.
	Reason string
	At     time.Time
}

// SIMSwap is the answer to a SIM-swap query. Known is false when the
// operator does not say; ussdSimSwapUnknown decides then (USSD-024).
type SIMSwap struct {
	Known bool
	// SwappedAt is zero when the SIM never changed as far as is known.
	SwappedAt time.Time
}

// Limits are what a profile lowers the registry's budgets to; zero keeps
// the registry's value (USSD-016).
type Limits struct {
	CharsGSM7, CharsUCS2 int
	// Response is how long the operator waits for a screen.
	Response time.Duration
	// Session is how long the operator keeps a session.
	Session time.Duration
}

// Adapter is a connection to one operator or provider.
type Adapter interface {
	// Capabilities are those of the configured connection.
	Capabilities() Capability
	// Limits are those of the operator's profile.
	Limits() Limits
	// Run connects, serves until ctx ends, and returns nil then. An adapter
	// that is called by the operator over HTTP returns when ctx ends.
	Run(ctx context.Context, h Handler) error
	// Ready reports whether the connection can serve sessions.
	Ready() error
	// Push, SendSMS and SIMSwap return PLX-3203 when the capability is
	// missing. SendSMS returns the operator's ID of the message.
	Push(ctx context.Context, p Push) (session string, err error)
	SendSMS(ctx context.Context, m SMS) (providerID string, err error)
	SIMSwap(ctx context.Context, msisdn string) (SIMSwap, error)
}

// Served is an adapter the operator calls over HTTP. The role mounts its
// handler under a path of the adapter's own, on a listener that has already
// checked the connection's client certificate and address (USSD-011).
type Served interface {
	Adapter
	// HTTPHandler returns the handler of the operator's requests, which it
	// passes to h.
	HTTPHandler(h Handler) http.Handler
}

// Config is a configured connection: what an administrator filled in for a
// profile.
type Config struct {
	// ID names the connection in events, logs and metrics.
	ID string
	// Values and Secrets are the profile's fields by name. Secrets are
	// opened for the instance that runs the connection and appear in no
	// error, log, metric or trace (SEC-092).
	Values, Secrets map[string]string
	// Networks are the ranges the operator calls from; empty refuses every
	// caller of a Served adapter (USSD-011).
	Networks []netip.Prefix
	// Client reaches the operator, under the installation's egress rules.
	Client *http.Client
	Logger *slog.Logger
	Now    func() time.Time
}

// Missing is the error for a capability a connection lacks.
func Missing(name string) error {
	return plxerr.New(plxerr.AdapterCapabilityMissing, "the operator's connection does not support %s", name)
}

// Unsupported implements the optional calls of an adapter without them; an
// adapter embeds it and overrides what it can do.
type Unsupported struct{}

// Push reports that the connection cannot start sessions.
func (Unsupported) Push(context.Context, Push) (string, error) { return "", Missing("push") }

// SendSMS reports that the connection sends no messages.
func (Unsupported) SendSMS(context.Context, SMS) (string, error) { return "", Missing("SMS") }

// SIMSwap reports that the connection does not know about SIM changes.
func (Unsupported) SIMSwap(context.Context, string) (SIMSwap, error) {
	return SIMSwap{}, Missing("SIM-swap queries")
}
