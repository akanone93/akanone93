// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package push

import (
	"context"
	"encoding/hex"
	"errors"
	"fmt"
	"log/slog"
	"strings"
	"sync"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter"
	"github.com/nightCode42/plux3/backend/internal/ussd/gsm7"
)

const (
	// passEvery is how often a sender looks for pushes.
	passEvery = time.Second
	// claimBatch is how many pushes one pass sends at a time.
	claimBatch = 20
	// sendTimeout is how long the hand-over of one push may take, and lease
	// how long a push stays with the sender that took it. The lease is the
	// longer one, so a push whose lease ended belongs to a sender that died.
	sendTimeout   = 30 * time.Second
	recordTimeout = 10 * time.Second
	lease         = 2 * time.Minute
	// maxAttempts is how often a push is offered to the operator, and
	// backoffBase the wait after the first failure; each further one waits
	// twice as long. Together they stay within expiry.
	maxAttempts = 5
	backoffBase = 5 * time.Second
	// keysEvery is how often a sender asks for the keys of new apps.
	keysEvery = 5 * time.Minute
)

// Plux's own words for why a push failed. Every other reason is a stable code
// or a reason of a refusal.
const (
	// wordUnclear: nobody knows whether the person saw it, so it is not sent
	// again. The statement SettleUssdPushes writes the same word.
	wordUnclear = "unclear"
	// wordNotSent: the operator certainly does not have it.
	wordNotSent = "not-sent"
	// wordUnreadable: the body does not open.
	wordUnreadable = "unreadable"
	// wordSession: the person saw the screen, but its session could not be
	// kept, so that an answer leads nowhere.
	wordSession = "session"
)

// ErrNotSent says that the operator certainly does not have a push, because
// no connection was ready for it or the operator refused it for now. An
// Adapters wraps it into such an error, and the push is tried again. Any
// other error leaves that open.
var ErrNotSent = errors.New("push: the operator does not have the push")

// Adapters pushes through the running connections to the operators.
type Adapters interface {
	// Push shows a screen and returns the operator's ID of its session.
	Push(ctx context.Context, adapterID string, p adapter.Push) (session string, err error)
}

// Opening is the session a push starts.
type Opening struct {
	Scope

	// Adapter is the connection and ShortCode the code the session runs on.
	Adapter, ShortCode string
	// Number is the person's number in E.164. It appears in no log.
	Number string
	// Plugin, Page and Params are what opens, as textrt.Entry has them.
	Plugin, Page string
	Params       map[string]string
	// Heading stands above the first screen, on lines of its own. The session
	// leaves room for it and a line break in the operator's budget.
	Heading string
	// PINUntil is until when the session may ask for the PIN; a zero time
	// allows none. It holds for the whole session: a person did not dial it,
	// so they cannot know who asks.
	PINUntil time.Time
}

// Screen is the first screen of a session.
type Screen struct {
	// Text is the screen without the heading.
	Text string
	// AsksPIN says that the answer is a PIN.
	AsksPIN bool
	// End says that the session is over after it, so that nobody can answer.
	End bool
}

// Sessions starts ordinary sessions. The package that answers the operators
// implements it.
type Sessions interface {
	// Open starts a session at a page, on the release the environment serves
	// now, and gives its first screen to show. It keeps the session under the
	// operator's ID that show returns, so that the person's answer goes on
	// with it like any other. When show fails, Open returns that error and
	// keeps nothing. It calls show at most once.
	Open(ctx context.Context, o Opening, show func(ctx context.Context, first Screen) (session string, err error)) error
}

// SenderOptions configures a Sender.
type SenderOptions struct {
	DB *storage.DB
	// Keys, Consents, Adapters and Sessions are what pushing needs. Without
	// one of them the sender expires pushes and sends none.
	Keys     Keys
	Consents Consents
	Adapters Adapters
	Sessions Sessions
	Log      *slog.Logger
	// Sent is told of every push an operator took (CHN-030); nil for nobody.
	Sent func(at Scope)
	// Now is the clock; nil uses time.Now.
	Now func() time.Time
}

// Sender hands waiting pushes to the operators, in the ussd role. Any number
// of them share the outbox. It is safe for concurrent use.
type Sender struct {
	o   SenderOptions
	now func() time.Time
	log *slog.Logger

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
		return nil, errors.New("push: the sender needs a database")
	}
	s := &Sender{o: o, now: o.Now, log: o.Log, ready: map[string]bool{}}
	if s.now == nil {
		s.now = time.Now
	}
	if s.log == nil {
		s.log = slog.New(slog.DiscardHandler)
	}
	return s, nil
}

// Name identifies the sender among the components of the process.
func (*Sender) Name() string { return "ussd-push" }

// Start begins to send.
func (s *Sender) Start(ctx context.Context) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.cancel != nil {
		return errors.New("push: the sender is already started")
	}
	// The context of Start ends when the process is asked to stop, and the
	// pushes that are being sent still have to be recorded.
	ctx, s.cancel = context.WithCancel(context.WithoutCancel(ctx))
	s.done = make(chan struct{})
	go s.run(ctx, s.done)
	return nil
}

// Stop takes no more pushes and waits for those that are being sent.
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
		return fmt.Errorf("push: stop the sender: %w", ctx.Err())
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
				s.log.WarnContext(ctx, "ussd push: a pass failed", slog.String("code", codeOf(err, "database")))
			}
		}
		select {
		case <-ctx.Done():
			return
		case <-tick.C:
		}
	}
}

// Pass does the work that is due once: it ends the wait of expired pushes and
// of those whose sender died, and sends one batch. It returns how many pushes
// it took to send.
func (s *Sender) Pass(ctx context.Context) (int, error) {
	err := s.inRole(ctx, func(ctx context.Context, tx pgx.Tx) error {
		if _, err := dbgen.New(tx).SettleUssdPushes(ctx, storage.Timestamp(s.now())); err != nil {
			return fmt.Errorf("push: expire pushes: %w", err)
		}
		return nil
	})
	if err != nil {
		return 0, err
	}
	if s.o.Keys == nil || s.o.Consents == nil || s.o.Adapters == nil || s.o.Sessions == nil {
		return 0, nil
	}
	s.prepareKeys(ctx)
	var rows []dbgen.UssdPush
	err = s.inRole(ctx, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		now := s.now()
		rows, err = dbgen.New(tx).ClaimUssdPushes(ctx, dbgen.ClaimUssdPushesParams{
			LeaseUntil: storage.Timestamp(now.Add(lease)), At: storage.Timestamp(now), BatchSize: claimBatch,
		})
		if err != nil {
			return fmt.Errorf("push: take pushes: %w", err)
		}
		return nil
	})
	if err != nil {
		return 0, err
	}
	// A push that was taken is finished also when the sender is asked to stop,
	// because an interrupted hand-over would leave its end unclear.
	work := context.WithoutCancel(ctx)
	errs := make([]error, len(rows))
	var wg sync.WaitGroup
	for i, row := range rows {
		wg.Go(func() { errs[i] = s.deliver(work, row) })
	}
	wg.Wait()
	return len(rows), errors.Join(errs...)
}

// prepareKeys asks for the keys of the apps that may push. The first server
// runtime that asks for the key of an app has it made, and until then the api
// role cannot queue a push of the app.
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
	var rows []dbgen.ListUssdPushSenderAppsRow
	err := s.inRole(ctx, func(ctx context.Context, tx pgx.Tx) error {
		var err error
		rows, err = dbgen.New(tx).ListUssdPushSenderApps(ctx)
		return err //nolint:wrapcheck // only its presence is logged
	})
	if err != nil {
		s.log.WarnContext(ctx, "ussd push: the apps that push could not be read")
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
		key, _, err := s.o.Keys.PushKey(ctx, storage.ID(r.OrganizationID), app)
		if err != nil {
			s.log.WarnContext(ctx, "ussd push: the key of an app is not available", slog.String("app", app), slog.String("code", codeOf(err, "unknown")))
			continue
		}
		clear(key)
		s.mu.Lock()
		s.ready[app] = true
		s.mu.Unlock()
	}
}

// outcome is what became of an attempt.
type outcome struct{ state, reason string }

// deliver hands one push over and records the outcome, unless another sender
// has settled the push since.
func (s *Sender) deliver(ctx context.Context, row dbgen.UssdPush) error {
	end := s.attempt(ctx, row)
	ctx, cancel := context.WithTimeout(ctx, recordTimeout)
	defer cancel()
	s.log.InfoContext(ctx, "ussd push", slog.String("push", storage.ID(row.ID)), slog.String("adapter", storage.ID(row.AdapterID)),
		slog.String("state", end.state), slog.String("reason", end.reason), slog.Int("attempt", int(row.Attempts)))
	if end.state == StateSent && s.o.Sent != nil {
		s.o.Sent(scopeOf(row))
	}
	return s.inRole(ctx, func(ctx context.Context, tx pgx.Tx) error {
		q, now := dbgen.New(tx), s.now()
		var err error
		if end.state == StateQueued {
			due := now.Add(backoffBase << (row.Attempts - 1))
			_, err = q.RequeueUssdPush(ctx, dbgen.RequeueUssdPushParams{
				ID: row.ID, Reason: end.reason, Due: storage.Timestamp(due), At: storage.Timestamp(now), Attempt: row.Attempts,
			})
		} else {
			_, err = q.EndUssdPush(ctx, dbgen.EndUssdPushParams{
				ID: row.ID, State: end.state, Reason: end.reason, At: storage.Timestamp(now), Attempt: row.Attempts,
			})
		}
		if err != nil {
			return fmt.Errorf("push: record the outcome of push %s: %w", storage.ID(row.ID), err)
		}
		return nil
	})
}

func scopeOf(row dbgen.UssdPush) Scope {
	return Scope{Organization: storage.ID(row.OrganizationID), App: storage.ID(row.AppID), Environment: storage.ID(row.EnvironmentID)}
}

// attempt decides on a push once more and starts its session.
func (s *Sender) attempt(ctx context.Context, row dbgen.UssdPush) outcome {
	ctx, cancel := context.WithTimeout(ctx, sendTimeout)
	defer cancel()
	scope := scopeOf(row)
	b, err := s.openRow(ctx, scope, row)
	switch {
	case errors.Is(err, errSealed):
		return outcome{StateFailed, wordUnreadable}
	case err != nil:
		return again(row, err)
	}
	var name string
	err = s.inRole(ctx, func(ctx context.Context, tx pgx.Tx) error {
		name, err = allowed(ctx, tx, s.o.Consents, s.now(), scope, place{app: row.AppID, environment: row.EnvironmentID},
			Use(row.PushUse), row.PinUntil.Valid, hex.EncodeToString(row.NumberHash))
		return err
	})
	if err != nil {
		return again(row, err)
	}
	o := Opening{
		Scope: scope, Adapter: storage.ID(row.AdapterID), ShortCode: row.ShortCode, Number: b.To,
		Plugin: row.Plugin, Page: row.Page, Params: b.Params, Heading: name, PINUntil: storage.Time(row.PinUntil),
	}
	shown := false
	err = s.o.Sessions.Open(ctx, o, func(ctx context.Context, first Screen) (string, error) {
		if shown {
			return "", errors.New("push: a session shows its first screen once")
		}
		if first.AsksPIN && !s.now().Before(o.PINUntil) {
			return "", refused(reasonPINWindow, "the page asks for a PIN, which this push may not")
		}
		session, err := s.o.Adapters.Push(ctx, o.Adapter, screenOf(o, first))
		shown = err == nil || !certainlyNotShown(err)
		if err != nil && shown {
			err = fmt.Errorf("%w: %w", errUnclear, err)
		}
		return session, err //nolint:wrapcheck // read below and never shown
	})
	switch {
	case errors.Is(err, errUnclear):
		return outcome{StateFailed, wordUnclear}
	case shown && err != nil:
		return outcome{StateFailed, wordSession}
	case shown:
		return outcome{state: StateSent}
	default:
		return again(row, err)
	}
}

// errUnclear marks a hand-over whose end nobody knows.
var errUnclear = errors.New("push: it is not known whether the push was shown")

// certainlyNotShown reports whether an error of a connection says that the
// operator has nothing: it was not ready, or the adapter refused the push
// before it left.
func certainlyNotShown(err error) bool {
	code, _ := plxerr.CodeOf(err)
	return errors.Is(err, ErrNotSent) || code == plxerr.AdapterCapabilityMissing || code == plxerr.InvalidFormat
}

// screenOf is what the operator is given: the app's registered name and below
// it the page's screen.
func screenOf(o Opening, first Screen) adapter.Push {
	text := first.Text
	if line, _, _ := strings.Cut(text, "\n"); line != o.Heading {
		text = o.Heading + "\n" + text
	}
	encoding := adapter.EncodingUCS2
	if _, ok := gsm7.Units(text); ok {
		encoding = adapter.EncodingGSM7
	}
	return adapter.Push{MSISDN: o.Number, ShortCode: o.ShortCode, Text: text, Encoding: encoding, Reply: !first.End}
}

// again puts a push nobody has seen back, until it had its attempts. One that
// is not allowed, or that the connection can never send, ends at once.
func again(row dbgen.UssdPush, err error) outcome {
	var plx *plxerr.Error
	if errors.As(err, &plx) {
		switch plx.Code {
		case plxerr.PushNotAllowed:
			return outcome{StateFailed, plx.Details["reason"]}
		case plxerr.AdapterCapabilityMissing, plxerr.InvalidFormat:
			return outcome{StateFailed, plx.Code.String()}
		}
	}
	reason := codeOf(err, wordNotSent)
	if row.Attempts >= maxAttempts {
		return outcome{StateFailed, reason}
	}
	return outcome{StateQueued, reason}
}

// openRow opens the body of a stored push with the key it names.
func (s *Sender) openRow(ctx context.Context, scope Scope, row dbgen.UssdPush) (body, error) {
	key, err := s.o.Keys.OpenPushKey(ctx, scope.Organization, scope.App, storage.ID(row.KeyID))
	if err != nil {
		return body{}, fmt.Errorf("push: the push key: %w", err)
	}
	defer clear(key)
	return open(key, scope, storage.ID(row.ID), row.Sealed)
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
