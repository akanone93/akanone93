// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package parts fits the services of Plux to what a text session needs of
// them: SMS through the outbox, the user data of a person in the mode of
// their app, and the audit log.
package parts

import (
	"context"
	"errors"
	"fmt"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/messaging"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/textrt"
	"github.com/nightCode42/plux3/backend/internal/userdata"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/session"
	"github.com/nightCode42/plux3/backend/internal/ussd/sessions"
)

// Messages sends the SMS of the sessions through the outbox (CHN-027).
type Messages struct{ service *messaging.Service }

var _ sessions.Messages = Messages{}

// NewMessages returns the messages of the sessions.
func NewMessages(s *messaging.Service) Messages { return Messages{service: s} }

func (m Messages) of(s sessions.Step) *messaging.SessionMessages {
	x := messaging.Session{
		Scope:   messaging.Scope{Organization: s.Organization, App: s.App, Environment: s.Environment},
		Channel: registry.ChannelUSSD, Number: s.Number,
	}
	if s.Serving != nil {
		x.Capabilities = func(plugin string) []schema.MessagingCapability {
			var out []schema.MessagingCapability
			for _, c := range s.Serving.Release.Messaging(plugin) {
				out = append(out, schema.MessagingCapability(c))
			}
			return out
		}
	}
	return messaging.ForSession(m.service, x)
}

// SendTemplate queues a template of a plugin.
func (m Messages) SendTemplate(ctx context.Context, s sessions.Step, t textrt.TemplateSMS) error {
	return m.of(s).SendSMS(ctx, t) //nolint:wrapcheck // a domain error
}

// SendText queues a text of the session itself for the caller.
func (m Messages) SendText(ctx context.Context, s sessions.Step, text, key string) error {
	return m.of(s).SendSMS(ctx, textrt.TemplateSMS{Text: text, IdempotencyKey: key}) //nolint:wrapcheck // a domain error
}

// AnyRecipient reads whether a session may write to somebody else than its
// caller, from the security settings of the release it runs on. It is the
// AnyRecipient of messaging.Options; outside a session nobody may.
func AnyRecipient(ctx context.Context, _ messaging.Scope) (string, error) {
	s, ok := sessions.Current(ctx)
	if !ok || s.Serving == nil {
		return "", nil
	}
	v, ok := s.Serving.Settings.Get(settings.SmsAnyRecipient)
	if !ok {
		return "", nil
	}
	return v.Text(), nil
}

// Limits returns the limits in force for the app of the step that is running
// (LIM-002). It is the Limits of the user data; outside a session they are
// those of the installation.
func Limits(installation limits.Set) userdata.LimitsFunc {
	return func(ctx context.Context, _, _ string) (limits.Set, error) {
		if s, ok := sessions.Current(ctx); ok && !s.Limits.IsZero() {
			return s.Limits, nil
		}
		return installation, nil
	}
}

// StorageOf returns the storage delegate of the app of a step;
// people.People.Storage is one.
type StorageOf func(ctx context.Context, s sessions.Step) (userdata.Delegate, error)

// Stores returns the user data of the people who call, with Plux or with the
// institution, as their app has chosen (CHN-015).
func Stores(hosted *userdata.Hosted, storageOf StorageOf, set userdata.LimitsFunc) (func(context.Context, sessions.Step) (textrt.Store, error), error) {
	if hosted == nil || storageOf == nil || set == nil {
		return nil, errors.New("parts: the hosted store, the storage delegates and limits are required")
	}
	return func(_ context.Context, s sessions.Step) (textrt.Store, error) {
		if s.Serving == nil {
			return nil, errors.New("parts: a step without its release")
		}
		mode := schema.UserDataMode(s.Serving.Release.UserData())
		if mode == schema.UserDataModePlux && s.User == "" {
			return nil, plxerr.New(plxerr.PreconditionFailed, "user data belongs to a person the institution knows")
		}
		delegated, err := userdata.NewDelegated(userdata.DelegatedOptions{
			Delegates: func(ctx context.Context, _, _ string) ([]userdata.Delegate, error) {
				d, err := storageOf(ctx, s)
				return []userdata.Delegate{d}, err
			},
			Limits: set,
		})
		if err != nil {
			return nil, fmt.Errorf("parts: %w", err)
		}
		both, err := userdata.NewStores(hosted, delegated)
		if err != nil {
			return nil, fmt.Errorf("parts: %w", err)
		}
		return both.For(mode, userdata.Scope{ //nolint:wrapcheck // a domain error
			Organization: s.Organization, App: s.App, Environment: s.Environment, User: s.User, Number: s.Number,
		})
	}, nil
}

// Auditor appends what a person proved, and what they were allowed or
// refused, to the audit log of the organisation (USSD-023 to USSD-026).
type Auditor struct {
	db  *storage.DB
	log *audit.Log
}

var _ session.Auditor = Auditor{}

// NewAuditor returns an auditor with the rights of the ussd role.
func NewAuditor(db *storage.DB, log *audit.Log) Auditor { return Auditor{db: db, log: log} }

// Record appends an entry. It names the person by the hash of their number.
func (a Auditor) Record(ctx context.Context, r session.Record) error {
	action := audit.Action(r.Event)
	if !audit.Registered(action) {
		return fmt.Errorf("parts: the audit log has no action %q", r.Event)
	}
	tenant := storage.Tenant{Scope: storage.ScopeUSSD, OrganizationID: r.Organization}
	err := a.db.InTx(ctx, tenant, func(ctx context.Context, tx pgx.Tx) error {
		_, err := a.log.Append(ctx, tx, audit.Entry{
			OrganizationID: r.Organization, Actor: audit.Actor{Kind: "system", Display: "ussd role"},
			Action: action, TargetKind: "text_session", TargetID: r.Session,
			Detail: fmt.Sprintf("app %s, environment %s, person %s: %s", r.App, r.Environment, r.NumberHash, r.Detail),
		})
		return err //nolint:wrapcheck // wrapped below
	})
	if err != nil {
		return fmt.Errorf("parts: append to the audit log: %w", err)
	}
	return nil
}
