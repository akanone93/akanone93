// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package messaging

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"math/rand/v2"
	"regexp"
	"sync"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
)

const (
	// passEvery is how often a sender looks for messages.
	passEvery = time.Second
	// claimBatch is how many messages one pass sends at a time.
	claimBatch = 20
	// sendTimeout is how long the hand-over of one message may take, and
	// lease how long a message stays with the sender that took it. The lease
	// is the longer one, so a message whose lease ended belongs to a sender
	// that died.
	sendTimeout   = 30 * time.Second
	recordTimeout = 10 * time.Second
	lease         = 2 * time.Minute
	// maxAttempts is how often a message is offered to the operator.
	maxAttempts = 5
	// backoffBase is the wait after the first failure; each further one
	// waits four times as long, about 40 minutes in all.
	backoffBase = 30 * time.Second
	// keysEvery is how often a sender asks for the keys of new apps.
	keysEvery = 5 * time.Minute
)

// Plux's own words for why a message failed. Every other reason is a code of
// Plux or of the operator.
const (
	// reasonUnclear: nobody knows whether the operator has the message, so it
	// is not sent again.
	reasonUnclear = "unclear"
	// reasonNotSent: the operator certainly does not have the message.
	reasonNotSent = "not-sent"
	// reasonUnreadable: the body does not open.
	reasonUnreadable = "unreadable"
)

// ErrNotSent says that the operator certainly does not have a message,
// because no connection was ready for it or the operator refused it for now.
// An Adapters wraps it into such an error, and the message is tried again.
// Any other error leaves that open.
var ErrNotSent = errors.New("messaging: the operator does not have the message")

// Adapters sends through the running connections to the operators.
type Adapters interface {
	// SendSMS hands a message over and returns the operator's ID of it.
	SendSMS(ctx context.Context, adapterID string, m adapter.SMS) (providerID string, err error)
}

// Deduplicator is implemented by an Adapters that knows operators who
// recognise a repeated adapter.SMS.ID. Only for those is a message sent again
// after an unclear answer.
type Deduplicator interface {
	Deduplicates(adapterID string) bool
}

// SenderOptions configures a Sender.
type SenderOptions struct {
	DB *storage.DB
	// Keys and Adapters are what sending needs. Without them the sender
	// expires messages and records reports, and sends nothing.
	Keys     Keys
	Adapters Adapters
	Log      *slog.Logger
	// Sent is told of every message an operator took, with its segments
	// (CHN-030); nil for nobody.
	Sent func(at Scope, segments int)
	// Now is the clock; nil uses time.Now.
	Now func() time.Time
	// Jitter returns a number in [0, 1); nil draws one.
	Jitter func() float64
}

// Sender hands waiting messages to the operators, in the ussd role. Any
// number of them share the outbox. It is safe for concurrent use.
type Sender struct {
	o      SenderOptions
	now    func() time.Time
	jitter func() float64
	log    *slog.Logger

	mu     sync.Mutex
	cancel context.CancelFunc
	done   chan struct{}
	// ready are the apps whose keys were asked for.
	ready    map[string]bool
	keysNext time.Time
}

// NewSender returns a sender. Start runs it.
func NewSender(o SenderOptions) (*Sender, error) {
	if o.DB == nil {
		return nil, errors.New("messaging: the sender needs a database")
	}
	s := &Sender{o: o, now: o.Now, jitter: o.Jitter, log: o.Log, ready: map[string]bool{}}
	if s.now == nil {
		s.now = time.Now
	}
	if s.jitter == nil {
		s.jitter = rand.Float64 //nolint:gosec // it spreads retries and protects nothing
	}
	if s.log == nil {
		s.log = slog.New(slog.DiscardHandler)
	}
	return s, nil
}

// Name identifies the sender among the components of the process.
func (*Sender) Name() string { return "sms" }

// Start begins to send.
func (s *Sender) Start(ctx context.Context) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.cancel != nil {
		return errors.New("messaging: the sender is already started")
	}
	// The context of Start ends when the process is asked to stop, and the
	// messages that are being sent still have to be recorded.
	ctx, s.cancel = context.WithCancel(context.WithoutCancel(ctx))
	s.done = make(chan struct{})
	go s.run(ctx, s.done)
	return nil
}

// Stop takes no more messages and waits for those that are being sent.
func (s *Sender) Stop(ctx context.Context) error {
	s.mu.Lock()
	cancel, done := s.cancel, s.done
	s.mu.Unlock()
	if cancel == nil {
		return nil
	}
	cancel()
	select {
	case <-done:
		return nil
	case <-ctx.Done():
		return fmt.Errorf("messaging: stop the sender: %w", ctx.Err())
	}
}

func (s *Sender) run(ctx context.Context, done chan<- struct{}) {
	defer close(done)
	tick := time.NewTicker(passEvery)
	defer tick.Stop()
	for {
		// A full batch means that more wait.
		for n := claimBatch; n == claimBatch && ctx.Err() == nil; {
			var err error
			if n, err = s.Pass(ctx); err != nil && ctx.Err() == nil {
				s.log.WarnContext(ctx, "sms: a pass failed", slog.String("code", codeOf(err, "database")))
			}
		}
		select {
		case <-ctx.Done():
			return
		case <-tick.C:
		}
	}
}

// Pass does the work that is due once: it ends the wait of expired messages,
// settles those of a sender that died, and sends one batch. It returns how
// many messages it took to send.
func (s *Sender) Pass(ctx context.Context) (int, error) {
	if err := s.settle(ctx); err != nil {
		return 0, err
	}
	if s.o.Keys == nil || s.o.Adapters == nil {
		return 0, nil
	}
	s.prepareKeys(ctx)
	var rows []dbgen.SmsMessage
	err := s.inRole(ctx, func(ctx context.Context, tx pgx.Tx) error {
		now := s.now()
		var err error
		rows, err = dbgen.New(tx).ClaimSmsMessages(ctx, dbgen.ClaimSmsMessagesParams{
			LeaseUntil: storage.Timestamp(now.Add(lease)), At: storage.Timestamp(now), BatchSize: claimBatch,
		})
		if err != nil {
			return fmt.Errorf("messaging: take messages: %w", err)
		}
		return nil
	})
	if err != nil {
		return 0, err
	}
	// A message that was taken is finished also when the sender is asked to
	// stop, because an interrupted hand-over would leave its end unclear.
	work := context.WithoutCancel(ctx)
	errs := make([]error, len(rows))
	var wg sync.WaitGroup
	for i, row := range rows {
		wg.Go(func() { errs[i] = s.deliver(work, row) })
	}
	wg.Wait()
	return len(rows), errors.Join(errs...)
}

// settle expires messages and settles those whose sender died. Such a
// message may have been handed over, so it is not sent again unless the
// operator recognises its ID.
func (s *Sender) settle(ctx context.Context) error {
	return s.inRole(ctx, func(ctx context.Context, tx pgx.Tx) error {
		q, now := dbgen.New(tx), s.now()
		rows, err := q.ListAbandonedSms(ctx, dbgen.ListAbandonedSmsParams{At: storage.Timestamp(now), BatchSize: claimBatch})
		if err != nil {
			return fmt.Errorf("messaging: find abandoned messages: %w", err)
		}
		for _, r := range rows {
			end := outcome{state: StateFailed, reason: reasonUnclear}
			if s.deduplicates(storage.ID(r.AdapterID)) && r.Attempts < maxAttempts {
				end = outcome{state: StateQueued, reason: reasonUnclear}
			}
			if err := record(ctx, q, r.ID, r.Attempts, end, now, now); err != nil {
				return err
			}
		}
		if _, err := q.ExpireSms(ctx, storage.Timestamp(now)); err != nil {
			return fmt.Errorf("messaging: expire messages: %w", err)
		}
		return nil
	})
}

// prepareKeys asks for the keys of the apps that may send. The first server
// runtime that asks for the key of an app has it made, and until then the api
// role cannot queue a message of the app.
func (s *Sender) prepareKeys(ctx context.Context) {
	s.mu.Lock()
	due := !s.now().Before(s.keysNext)
	if due {
		s.keysNext = s.now().Add(keysEvery)
	}
	s.mu.Unlock()
	if !due {
		return
	}
	var rows []dbgen.ListSmsSenderAppsRow
	err := s.inRole(ctx, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		rows, err = dbgen.New(tx).ListSmsSenderApps(ctx)
		return err //nolint:wrapcheck // only its presence is logged
	})
	if err != nil {
		s.log.WarnContext(ctx, "sms: the apps that send could not be read")
		return
	}
	for _, r := range rows {
		app := storage.ID(r.AppID)
		s.mu.Lock()
		known := s.ready[app]
		s.mu.Unlock()
		if known {
			continue
		}
		key, _, err := s.o.Keys.MessageKey(ctx, storage.ID(r.OrganizationID), app)
		if err != nil {
			s.log.WarnContext(ctx, "sms: the message key of an app is not available", slog.String("app", app), slog.String("code", codeOf(err, "unknown")))
			continue
		}
		clear(key)
		s.mu.Lock()
		s.ready[app] = true
		s.mu.Unlock()
	}
}

// outcome is what became of an attempt.
type outcome struct{ state, reason, providerID string }

// deliver hands one message over and records the outcome.
func (s *Sender) deliver(ctx context.Context, row dbgen.SmsMessage) error {
	end := s.attempt(ctx, row)
	ctx, cancel := context.WithTimeout(ctx, recordTimeout)
	defer cancel()
	now := s.now()
	due := now
	if end.state == StateQueued {
		due = now.Add(backoff(int(row.Attempts), s.jitter()))
	}
	s.log.InfoContext(ctx, "sms", slog.String("message", storage.ID(row.ID)), slog.String("adapter", storage.ID(row.AdapterID)),
		slog.String("state", end.state), slog.String("reason", end.reason), slog.Int("attempt", int(row.Attempts)))
	if end.state == StateSent && s.o.Sent != nil {
		s.o.Sent(scopeOf(row), int(row.Segments))
	}
	return s.inRole(ctx, func(ctx context.Context, tx pgx.Tx) error {
		return record(ctx, dbgen.New(tx), row.ID, row.Attempts, end, now, due)
	})
}

// attempt offers a message to the operator.
func (s *Sender) attempt(ctx context.Context, row dbgen.SmsMessage) outcome {
	id, adapterID := storage.ID(row.ID), storage.ID(row.AdapterID)
	ctx, cancel := context.WithTimeout(ctx, sendTimeout)
	defer cancel()
	b, err := openRow(ctx, s.o.Keys, scopeOf(row), id, storage.ID(row.KeyID), row.Sealed)
	switch {
	case errors.Is(err, errSealed):
		return outcome{state: StateFailed, reason: reasonUnreadable}
	case err != nil:
		return again(row, codeOf(err, reasonNotSent))
	}
	_, encoding := segments(b.Text)
	providerID, err := s.o.Adapters.SendSMS(ctx, adapterID, adapter.SMS{ID: id, MSISDN: b.To, Sender: b.Sender, Text: b.Text, Encoding: encoding})
	code, _ := plxerr.CodeOf(err)
	switch {
	case err == nil:
		return outcome{state: StateSent, providerID: providerID}
	case errors.Is(err, ErrNotSent):
		return again(row, reasonNotSent)
	case code == plxerr.InvalidFormat, code == plxerr.AdapterCapabilityMissing:
		// The adapter refused the message before it left.
		return outcome{state: StateFailed, reason: code.String()}
	case s.deduplicates(adapterID):
		return again(row, reasonUnclear)
	default:
		return outcome{state: StateFailed, reason: reasonUnclear}
	}
}

func scopeOf(row dbgen.SmsMessage) Scope {
	return Scope{Organization: storage.ID(row.OrganizationID), App: storage.ID(row.AppID), Environment: storage.ID(row.EnvironmentID)}
}

// again puts a message back until it had its attempts.
func again(row dbgen.SmsMessage, reason string) outcome {
	if row.Attempts >= maxAttempts {
		return outcome{state: StateFailed, reason: reason}
	}
	return outcome{state: StateQueued, reason: reason}
}

func (s *Sender) deduplicates(adapterID string) bool {
	d, ok := s.o.Adapters.(Deduplicator)
	return ok && d.Deduplicates(adapterID)
}

// record writes an outcome, unless another sender has taken the message
// since. The statement of a final one clears the body.
func record(ctx context.Context, q *dbgen.Queries, id pgtype.UUID, attempt int32, end outcome, now, due time.Time) error {
	var err error
	at := storage.Timestamp(now)
	switch end.state {
	case StateSent:
		_, err = q.MarkSmsSent(ctx, dbgen.MarkSmsSentParams{ID: id, ProviderID: end.providerID, At: at, Attempt: attempt})
	case StateQueued:
		_, err = q.RequeueSms(ctx, dbgen.RequeueSmsParams{ID: id, Reason: end.reason, Due: storage.Timestamp(due), At: at, Attempt: attempt})
	default:
		_, err = q.MarkSmsFailed(ctx, dbgen.MarkSmsFailedParams{ID: id, Reason: end.reason, At: at, Attempt: attempt})
	}
	if err != nil {
		return fmt.Errorf("messaging: record the outcome of message %s: %w", storage.ID(id), err)
	}
	return nil
}

// backoff is the wait after a number of failed attempts: between half and
// all of the step, so that messages that failed together spread out.
func backoff(failed int, jitter float64) time.Duration {
	step := backoffBase
	for range failed - 1 {
		step *= 4
	}
	return step/2 + time.Duration(jitter*float64(step/2))
}

// reasonForm is what a reason may look like in the database: a code and
// neither a text nor a number of a person.
var (
	reasonForm = regexp.MustCompile(`^[A-Za-z0-9_.:-]{1,64}$`)
	longDigits = regexp.MustCompile(`[0-9]{7}`)
)

// Report records what the operator says became of a message, for the
// connection it came over. A repeated report changes nothing and a final
// state stays, so the order of reports does not matter. PLX-8031 for a
// message that is not known (yet): the operator then reports again.
func (s *Sender) Report(ctx context.Context, adapterID string, r adapter.DeliveryReport) error {
	var end outcome
	switch r.State {
	case adapter.DeliveryDelivered:
		end.state = StateDelivered
	case adapter.DeliveryFailed:
		end.state = StateFailed
		if reasonForm.MatchString(r.Reason) && !longDigits.MatchString(r.Reason) {
			end.reason = r.Reason
		}
	default:
		// The operator still tries.
		return nil
	}
	id, err := storage.UUID(adapterID)
	if err != nil {
		return fmt.Errorf("messaging: the connection of a report: %w", err)
	}
	return s.inRole(ctx, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		found, err := q.FindReportedSms(ctx, dbgen.FindReportedSmsParams{AdapterID: id, ProviderID: r.ProviderID})
		if errors.Is(err, pgx.ErrNoRows) {
			return plxerr.New(plxerr.ResourceNotFound, "no message of this connection has the reported ID") //nolint:wrapcheck // a new Plux error
		}
		if err != nil {
			return fmt.Errorf("messaging: find a reported message: %w", err)
		}
		if found.State != StateSent {
			return nil
		}
		if err := q.RecordSmsReport(ctx, dbgen.RecordSmsReportParams{ID: found.ID, State: end.state, Reason: end.reason, At: storage.Timestamp(s.now())}); err != nil {
			return fmt.Errorf("messaging: record a report: %w", err)
		}
		return nil
	})
}

// inRole runs f in a transaction of the ussd role, which serves every
// organisation.
func (s *Sender) inRole(ctx context.Context, f func(context.Context, pgx.Tx) error) error {
	return s.o.DB.InTx(ctx, storage.Tenant{Scope: storage.ScopeUSSD}, f) //nolint:wrapcheck // InTx wraps its own failures
}

// codeOf is the stable code of an error, or a word for one that has none. An
// error of an operator may quote the number, so no other part is shown.
func codeOf(err error, other string) string {
	if code, ok := plxerr.CodeOf(err); ok {
		return code.String()
	}
	return other
}
