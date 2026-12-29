// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package session

import (
	"context"
	"fmt"
)

// Event is something the audit log keeps. Its values are the actions of package
// audit, which this one does not import: that package signs checkpoints, and the
// ussd role has no signing capability (L-8).
type Event string

// The events.
const (
	EventPINVerified     Event = "ussd.pin_verified"
	EventPINFailed       Event = "ussd.pin_failed"
	EventPINLocked       Event = "ussd.pin_locked"
	EventActionApproved  Event = "ussd.sensitive_action_approved"
	EventActionRefused   Event = "ussd.sensitive_action_refused"
	EventActionWithdrawn Event = "ussd.sensitive_action_withdrawn"
	EventExceptionUsed   Event = "ussd.exception_used"
)

// Events returns every event, for the wiring to check against the log's actions.
func Events() []Event {
	return []Event{
		EventPINVerified, EventPINFailed, EventPINLocked,
		EventActionApproved, EventActionRefused, EventActionWithdrawn, EventExceptionUsed,
	}
}

// Record is one entry for the audit log. The person is the hash of the number.
type Record struct {
	Event                          Event
	Organization, App, Environment string
	Channel, Session, NumberHash   string
	// Detail says what the event does not, such as an operation or a code.
	Detail string
}

// Auditor appends to the audit log of the organisation, durably.
type Auditor interface {
	Record(ctx context.Context, r Record) error
}

// record writes an entry, also when the person's time is over.
func (i *Identity) record(ctx context.Context, e Event, detail string) error {
	ctx, cancel := detached(ctx)
	defer cancel()
	err := i.deps.Auditor.Record(ctx, Record{
		Event: e, Organization: i.scope.Organization, App: i.scope.App, Environment: i.scope.Environment,
		Channel: i.scope.Channel, Session: i.scope.Session, NumberHash: i.scope.NumberHash, Detail: detail,
	})
	if err != nil {
		return fmt.Errorf("session: record %s: %w", e, err)
	}
	return nil
}
