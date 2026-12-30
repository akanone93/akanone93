// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package messaging

import (
	"context"
	"errors"
	"fmt"
	"sync"
	"testing/fstest"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

// expiry is how long a message waits for its hand-over (USSD-030).
const expiry = 24 * time.Hour

// The audit log's names for what this package changes.
const (
	targetApp     = "app"
	targetMessage = "sms_message"
)

// Scope names the environment of an app a message belongs to, by identifiers.
type Scope struct{ Organization, App, Environment string }

// IDs generates the identifiers of messages.
type IDs interface{ New() (string, error) }

// Keys gives the keys of an app's messages. They come from the text-channel
// key of the app, so that the role that queues a message and the role that
// sends it have the same ones.
type Keys interface {
	// MessageKey returns the key messages are sealed under now, and its ID.
	MessageKey(ctx context.Context, organization, app string) (key []byte, id string, err error)
	// OpenMessageKey returns the key with an ID, which may be an older one.
	OpenMessageKey(ctx context.Context, organization, app, id string) ([]byte, error)
	// NumberHash returns the pseudonym of a number in the app, in
	// hexadecimal. It stays the same when the key is rotated (USSD-038).
	NumberHash(ctx context.Context, organization, app, number string) (string, error)
}

// Counter counts for every replica together; internal/cache is one.
type Counter interface {
	Increment(ctx context.Context, key string, ttl time.Duration) (int64, error)
}

// Documents reads the documents a version was compiled from.
type Documents interface {
	SourceFiles(ctx context.Context, tx pgx.Tx, appID string, snapshotIDs []string) (fstest.MapFS, error)
}

// Options configures a Service.
type Options struct {
	DB    *storage.DB
	Audit *audit.Log
	IDs   IDs
	// Limits reads the limits in force for an app, in the transaction.
	Limits func(ctx context.Context, tx pgx.Tx, s Scope) (limits.Set, error)
	// Counter counts the messages of an app per minute.
	Counter Counter
	// Keys seals the messages; nil refuses every message.
	Keys Keys
	// AnyRecipient reads the security setting smsAnyRecipient of an
	// environment. Without it, only a person's own number is written to.
	AnyRecipient func(ctx context.Context, s Scope) (string, error)

	// What follows serves devices and Studio; a process that has none of it
	// answers neither.

	// Claims verifies the token of the end user a device presents and returns
	// the claims the environment forwards.
	Claims func(ctx context.Context, d Device, token string) (map[string]any, error)
	// Bundle returns the bytes of a stored bundle by its hash.
	Bundle func(ctx context.Context, hash []byte) ([]byte, error)
	// Documents reads what the app approved and what a template says.
	Documents Documents
	// Now is the clock; nil uses time.Now.
	Now func() time.Time
}

// Service decides on messages and queues them. It is safe for concurrent use.
type Service struct {
	o   Options
	now func() time.Time

	mu sync.Mutex
	// opened are the templates read last, the oldest first.
	opened []openedTemplates
}

// New returns the service.
func New(o Options) (*Service, error) {
	if o.DB == nil || o.Audit == nil || o.IDs == nil || o.Limits == nil || o.Counter == nil {
		return nil, errors.New("messaging: a database, an audit log, identifiers, limits and a counter are required")
	}
	now := o.Now
	if now == nil {
		now = time.Now
	}
	return &Service{o: o, now: now}, nil
}

// inOrg runs f in a transaction of an organisation.
func (s *Service) inOrg(ctx context.Context, t storage.Tenant, f func(context.Context, pgx.Tx) error) error {
	return s.o.DB.InTx(ctx, t, f) //nolint:wrapcheck // InTx wraps its own failures
}

// audit appends the entry of a change. An entry holds metadata only.
func (s *Service) audit(ctx context.Context, tx pgx.Tx, e audit.Entry) error {
	if _, err := s.o.Audit.Append(ctx, tx, e); err != nil {
		return fmt.Errorf("messaging: %w", err)
	}
	return nil
}

func refused(format string, args ...any) error {
	return plxerr.New(plxerr.SMSNotAllowed, format, args...) //nolint:wrapcheck // a new Plux error
}

func invalid(format string, args ...any) error {
	return plxerr.New(plxerr.InvalidFormat, format, args...) //nolint:wrapcheck // a new Plux error
}

func unavailable(message string) error {
	return plxerr.New(plxerr.PreconditionFailed, "%s", message) //nolint:wrapcheck // a new Plux error
}
