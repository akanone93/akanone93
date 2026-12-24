// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package inapp lets a person approve in the registered app what they started
// on a text channel (USSD-028, ADR-0126). A USSD session cannot wait for it: the
// first time it asks, a request is kept and the answer is no; when the person
// dials again after they approved, the same action is let through once.
//
// Everything is decided here, in the api role, and in doubt the answer is no.
// The ussd role only asks. A device only answers the request of the person whose
// token it exchanged, at AL2, with the key it enrolled for strong customer
// authentication, and signs what a transaction signs (SEC-027).
package inapp

import (
	"context"
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"encoding/binary"
	"errors"
	"fmt"
	"io"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/device"
	"github.com/nightCode42/plux3/backend/internal/gateway"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/runtimes"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/signing"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textkeys"
)

const (
	// Assurance is the least level of a device that may see and answer a
	// request (ADR-0127).
	Assurance = "AL2"

	// linkLife is how long an app counts as one that asks for approvals after it
	// last did, and how long a device is notified after its person last proved
	// themselves on it.
	linkLife = 90 * 24 * time.Hour
	// noteEvery is how often it is noted that an app asks.
	noteEvery = 24 * time.Hour

	challengeBytes = 32
)

// The states of a request.
const (
	stateApproved = "approved"
	stateDeclined = "declined"
)

// answering are the levels a device may have to be notified.
var answering = []string{Assurance, "AL3"}

// Users verifies the Plux user token of a device; gateway.UserTokens is it.
type Users interface {
	Verify(ctx context.Context, token string, b gateway.BoundTo) (gateway.User, error)
}

// Notifier tells the devices of a person, in the transaction that made the
// request, that something waits in the app. It is told nothing else.
type Notifier interface {
	NotifyApproval(ctx context.Context, tx pgx.Tx, organizationID, appID, environmentID string, devices []string) error
}

// IDs generates identifiers.
type IDs interface {
	New() (string, error)
}

// Options are what a Service works with. Everything but Notifier, Now and
// Random is required.
type Options struct {
	DB *storage.DB
	// Crypter seals the summaries and opens the text-channel keys the hashes are
	// made with.
	Crypter signing.Crypter
	Audit   *audit.Log
	IDs     IDs
	// Keys finds the SCA key a device enrolled.
	Keys gateway.SCAKeys
	// Users verifies who is signed in on a device.
	Users Users
	// Production says whether an environment is a production one.
	Production func(ctx context.Context, environmentID string) (bool, error)
	// Limits returns the limits in force for an app; sca.challengeLifetime is
	// how long a request waits.
	Limits func(ctx context.Context, tx pgx.Tx, organizationID, appID string) (limits.Set, error)
	// Notifier is nil where no push is sent; the app finds the request when it
	// is opened.
	Notifier Notifier
	// Now is the clock; nil uses time.Now.
	Now func() time.Time
	// Random supplies challenges; nil uses crypto/rand.
	Random io.Reader
}

// Service keeps and decides the requests.
type Service struct{ o Options }

// New returns the service.
func New(o Options) (*Service, error) {
	if o.DB == nil || o.Crypter == nil || o.Audit == nil || o.IDs == nil || o.Keys == nil || o.Users == nil || o.Production == nil || o.Limits == nil {
		return nil, errors.New("inapp: a database, a crypter, the audit log, identifiers, the SCA keys, the user tokens, the environments and the limits are required")
	}
	if o.Now == nil {
		o.Now = time.Now
	}
	if o.Random == nil {
		o.Random = rand.Reader
	}
	return &Service{o: o}, nil
}

// Action is what a person wants to do on a text channel.
type Action struct {
	OrganizationID, AppID, EnvironmentID string
	// Runtime is the server runtime that asks, for the audit log.
	Runtime string
	// Person is the institution's identifier of the person. It is kept as a keyed
	// hash only.
	Person                string
	DataSource, Operation string
	// Summary is the canonical JSON (RFC 8785) of what the person is shown.
	Summary []byte
}

const redacted = "inapp:redacted"

// String hides the action, which names the person and what they pay (SEC-092).
func (Action) String() string { return redacted }

// GoString hides it from %#v.
func (Action) GoString() string { return redacted }

// MarshalJSON hides it from JSON.
func (Action) MarshalJSON() ([]byte, error) { return []byte(`"` + redacted + `"`), nil }

func (a Action) name() string { return a.Operation + " of " + a.DataSource }

// binding ties a sealed summary to its request, so that it opens in no other.
func binding(app, environment, id string) []byte {
	return []byte("inapp-approval:" + app + ":" + environment + ":" + id)
}

// digest is an HMAC over parts with their lengths, so that two different lists
// never have the same input.
func digest(key []byte, parts ...[]byte) []byte {
	m := hmac.New(sha256.New, key)
	var size [8]byte
	for _, p := range parts {
		binary.BigEndian.PutUint64(size[:], uint64(len(p)))
		_, _ = m.Write(size[:])
		_, _ = m.Write(p)
	}
	return m.Sum(nil)
}

// hashKeys are the keys of an app's hashes. They come from its first text-channel
// key, which is never replaced, so that a hash stays the same.
type hashKeys struct{ person, action []byte }

func (k hashKeys) clear() {
	clear(k.person)
	clear(k.action)
}

// openHashKeys opens the keys; they are nil when the app has no text-channel key
// and so has never been served on a text channel.
func openHashKeys(ctx context.Context, q *dbgen.Queries, crypter signing.Crypter, app string) (hashKeys, error) {
	var out hashKeys
	err := runtimes.OpenChannelKeys(ctx, q, crypter, app, func(_ string, channel []byte) error {
		if out.person != nil {
			return nil
		}
		var err error
		if out.person, err = textkeys.Derive(channel, textkeys.InAppPerson); err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		out.action, err = textkeys.Derive(channel, textkeys.InAppAction)
		return err //nolint:wrapcheck // wrapped below
	})
	if err != nil {
		out.clear()
		return hashKeys{}, fmt.Errorf("inapp: %w", err)
	}
	return out, nil
}

// PersonHash returns the hash a person of an app is kept as, in a transaction of
// the app's organisation. It is nil when nothing can be kept of anybody, because
// the app has no text-channel key.
func PersonHash(ctx context.Context, q *dbgen.Queries, crypter signing.Crypter, app, person string) ([]byte, error) {
	keys, err := openHashKeys(ctx, q, crypter, app)
	if err != nil || keys.person == nil {
		return nil, err
	}
	defer keys.clear()
	return digest(keys.person, []byte(person)), nil
}

func (s *Service) inOrg(ctx context.Context, organization string, f func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error) error {
	return s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: organization}, func(ctx context.Context, tx pgx.Tx) error { //nolint:wrapcheck // wrapped by f
		return f(ctx, tx, dbgen.New(tx))
	})
}

func (s *Service) record(ctx context.Context, tx pgx.Tx, organization string, actor audit.Actor, action audit.Action, id, operation string) error {
	if _, err := s.o.Audit.Append(ctx, tx, audit.Entry{
		OrganizationID: organization, Actor: actor, Action: action,
		TargetKind: "inapp_approval", TargetID: id, Detail: operation,
	}); err != nil {
		return fmt.Errorf("inapp: %w", err)
	}
	return nil
}

func deviceActor(d device.Identity) audit.Actor {
	return audit.Actor{Kind: "device", ID: d.DeviceID, Display: "device " + d.DeviceID}
}

// Approved says whether the person has approved exactly this action in the
// registered app, and uses the approval up. When they have not, the request is
// there for them afterwards; one for another action gives way to it.
func (s *Service) Approved(ctx context.Context, a Action) (bool, error) {
	if a.Person == "" || a.DataSource == "" || a.Operation == "" || len(a.Summary) == 0 {
		return false, nil
	}
	app, err := storage.UUID(a.AppID)
	if err != nil {
		return false, plxerr.New(plxerr.InvalidFormat, "the app is not an identifier")
	}
	env, err := storage.UUID(a.EnvironmentID)
	if err != nil {
		return false, plxerr.New(plxerr.InvalidFormat, "the environment is not an identifier")
	}
	actor := audit.Actor{Kind: "system", ID: a.Runtime, Display: "server runtime " + a.Runtime}
	now, approved := s.o.Now(), false
	err = s.inOrg(ctx, a.OrganizationID, func(ctx context.Context, tx pgx.Tx, q *dbgen.Queries) error {
		if err := q.NoteInAppAsked(ctx, dbgen.NoteInAppAskedParams{
			AppID: app, EnvironmentID: env, OrganizationID: storage.MustUUID(a.OrganizationID),
			AskedAt: storage.Timestamp(now), NotedSince: storage.Timestamp(now.Add(-noteEvery)),
		}); err != nil {
			return fmt.Errorf("inapp: note that the app asks: %w", err)
		}
		keys, err := openHashKeys(ctx, q, s.o.Crypter, a.AppID)
		if err != nil {
			return err
		}
		if keys.person == nil {
			return plxerr.New(plxerr.PreconditionFailed, "the app has no text-channel key yet")
		}
		defer keys.clear()
		person := digest(keys.person, []byte(a.Person))
		action := digest(keys.action, []byte(a.DataSource), []byte(a.Operation), a.Summary)
		id, err := q.SpendInAppApproval(ctx, dbgen.SpendInAppApprovalParams{
			AppID: app, EnvironmentID: env, PersonHash: person, ActionHash: action, Now: storage.Timestamp(now),
		})
		switch {
		case err == nil:
			approved = true
			return s.record(ctx, tx, a.OrganizationID, actor, audit.InAppUsed, storage.ID(id), a.name())
		case !errors.Is(err, pgx.ErrNoRows):
			return fmt.Errorf("inapp: use an approval: %w", err)
		}
		return s.ask(ctx, tx, q, a, actor, person, action, now)
	})
	return approved && err == nil, err
}

// ask keeps the request and notifies the person's devices.
func (s *Service) ask(ctx context.Context, tx pgx.Tx, q *dbgen.Queries, a Action, actor audit.Actor, person, action []byte, now time.Time) error {
	lim, err := s.o.Limits(ctx, tx, a.OrganizationID, a.AppID)
	if err != nil {
		return fmt.Errorf("inapp: read the limits: %w", err)
	}
	life := time.Duration(lim.Get(limits.ScaChallengeLifetime)) * time.Millisecond
	id, err := s.o.IDs.New()
	if err != nil {
		return fmt.Errorf("inapp: %w", err)
	}
	challenge := make([]byte, challengeBytes)
	if _, err := io.ReadFull(s.o.Random, challenge); err != nil {
		return fmt.Errorf("inapp: draw a challenge: %w", err)
	}
	sealed, err := signing.Seal(ctx, s.o.Crypter, a.Summary, binding(a.AppID, a.EnvironmentID, id))
	if err != nil {
		return fmt.Errorf("inapp: seal the summary: %w", err)
	}
	app, env := storage.MustUUID(a.AppID), storage.MustUUID(a.EnvironmentID)
	_, err = q.PutInAppApproval(ctx, dbgen.PutInAppApprovalParams{
		ID: storage.MustUUID(id), OrganizationID: storage.MustUUID(a.OrganizationID), AppID: app, EnvironmentID: env,
		PersonHash: person, ActionHash: action, DataSource: a.DataSource, Operation: a.Operation,
		Sealed: sealed.Encode(), Challenge: challenge,
		Now: storage.Timestamp(now), ExpiresAt: storage.Timestamp(now.Add(life)),
	})
	if errors.Is(err, pgx.ErrNoRows) {
		// The same action waits already, or was declined a moment ago.
		return nil
	}
	if err != nil {
		return fmt.Errorf("inapp: keep the request: %w", err)
	}
	if err := s.record(ctx, tx, a.OrganizationID, actor, audit.InAppRequested, id, a.name()); err != nil {
		return err
	}
	if s.o.Notifier == nil {
		return nil
	}
	return s.notify(ctx, tx, q, a, id, person, now, lim)
}

// notify tells the person's devices that something waits, at most once in the
// lifetime of a request, so that nobody can be worn down with notifications.
func (s *Service) notify(ctx context.Context, tx pgx.Tx, q *dbgen.Queries, a Action, id string, person []byte, now time.Time, lim limits.Set) error {
	rows, err := q.ListInAppDevices(ctx, dbgen.ListInAppDevicesParams{
		AppID: storage.MustUUID(a.AppID), EnvironmentID: storage.MustUUID(a.EnvironmentID), PersonHash: person,
		Levels: answering, Most: int32(lim.Get(limits.PushBatchSize)), //nolint:gosec // bounded by the registry
	})
	if err != nil {
		return fmt.Errorf("inapp: list the devices of the person: %w", err)
	}
	if len(rows) == 0 {
		return nil
	}
	life := time.Duration(lim.Get(limits.ScaChallengeLifetime)) * time.Millisecond
	first, err := q.ClaimInAppNotification(ctx, dbgen.ClaimInAppNotificationParams{
		ID: storage.MustUUID(id), Now: storage.Timestamp(now), NotifiedSince: storage.Timestamp(now.Add(-life)),
	})
	if err != nil {
		return fmt.Errorf("inapp: note the notification: %w", err)
	}
	if first == 0 {
		return nil
	}
	devices := make([]string, len(rows))
	for i, r := range rows {
		devices[i] = storage.ID(r)
	}
	if err := s.o.Notifier.NotifyApproval(ctx, tx, a.OrganizationID, a.AppID, a.EnvironmentID, devices); err != nil {
		return fmt.Errorf("inapp: notify the person: %w", err)
	}
	return nil
}

// Sweep deletes what an organisation's requests and devices no longer need: the
// requests that ended, and who was signed in where after linkLife. It returns how
// many rows it deleted.
func (s *Service) Sweep(ctx context.Context, organization string) (int64, error) {
	now, total := s.o.Now(), int64(0)
	err := s.inOrg(ctx, organization, func(ctx context.Context, _ pgx.Tx, q *dbgen.Queries) error {
		n, err := q.PurgeInAppApprovals(ctx, dbgen.PurgeInAppApprovalsParams{OrganizationID: storage.MustUUID(organization), Now: storage.Timestamp(now)})
		if err != nil {
			return fmt.Errorf("inapp: delete the requests that ended: %w", err)
		}
		total += n
		apps, err := q.ListInAppApps(ctx, storage.MustUUID(organization))
		if err != nil {
			return fmt.Errorf("inapp: list the apps that ask: %w", err)
		}
		before := storage.Timestamp(now.Add(-linkLife))
		for _, app := range apps {
			if n, err = q.PurgeDeviceEndUsers(ctx, dbgen.PurgeDeviceEndUsersParams{AppID: app, Before: before}); err != nil {
				return fmt.Errorf("inapp: forget who was signed in: %w", err)
			}
			total += n
			if err := q.PurgeInAppApps(ctx, dbgen.PurgeInAppAppsParams{AppID: app, Before: before}); err != nil {
				return fmt.Errorf("inapp: forget the apps that ask no more: %w", err)
			}
		}
		return nil
	})
	return total, err
}
