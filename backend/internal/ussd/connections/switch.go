// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package connections

import (
	"context"
	"encoding/json"
	"fmt"
	"strconv"
	"strings"
	"unicode"
	"unicode/utf8"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgtype"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/adapter/profile"
	"github.com/nightCode42/plux3/backend/internal/ussd/routing"
)

// ActionSwitchAdapter is what a policy names to guard the replacement of a
// short code's connection. The change counts as one of the security
// configuration: it decides who carries what people type.
const ActionSwitchAdapter = "switchAdapter"

// targetCode is the audit log's name for a short code.
const targetCode = "short_code"

// Switched is the result of a switch.
type Switched struct {
	ShortCode routing.ShortCode
	// PendingApproval names the approval the change waits for, or is "" when
	// it took effect. The same call does it once the approval is given.
	PendingApproval string
}

// change is a switch about to happen.
type change struct {
	code dbgen.ShortCode
	// from is the zero value for a code without a connection.
	from, to dbgen.UssdAdapter
	reason   string
}

// replaces reports whether the change takes a connection away from a code,
// and not only gives one its first.
func (c change) replaces() bool { return c.code.AdapterID.Valid }

// Switch makes a connection the active one of a short code (USSD-010). The
// first connection of a code takes effect at once; replacing the one of a
// code in service needs an approval where a policy of the organisation asks
// for it. The connection that is replaced stands by, so that going back is
// one more call. It needs ussd.adapters.manage, and with it a fresh step-up.
func (s *Service) Switch(ctx context.Context, p auth.Principal, codeID, adapterID, reason string) (Switched, error) {
	if err := p.Authorize(auth.USSDAdaptersManage); err != nil {
		return Switched{}, fmt.Errorf("connections: %w", err)
	}
	code, err := storage.UUID(codeID)
	if err != nil {
		return Switched{}, invalidID("short code")
	}
	to, err := storage.UUID(adapterID)
	if err != nil {
		return Switched{}, invalidID("connection")
	}
	reason = strings.TrimSpace(reason)
	if !utf8.ValidString(reason) || utf8.RuneCountInString(reason) > maxReason || strings.IndexFunc(reason, unicode.IsControl) >= 0 {
		return Switched{}, plxerr.New(plxerr.InvalidFormat, "a reason is at most %d characters without control characters", maxReason)
	}
	var out Switched
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		c, err := readChange(ctx, tx, code, to)
		if err != nil {
			return err
		}
		c.reason = reason
		out.ShortCode = routing.ShortCodeOf(c.code)
		if c.code.AdapterID == to {
			return nil
		}
		if err := s.checkSwitch(c); err != nil {
			return err
		}
		if err := s.approve(ctx, tx, p, c); err != nil {
			return err
		}
		row, err := c.apply(ctx, tx)
		if err != nil {
			return err
		}
		out.ShortCode = routing.ShortCodeOf(row)
		return s.audit(ctx, tx, p, audit.USSDAdapterSwitched, targetCode, codeID, c.detail())
	})
	if request, ok := pending(err); ok {
		out.PendingApproval = request
		return out, nil
	}
	if err != nil {
		return Switched{}, err
	}
	return out, nil
}

// readChange reads a code and both connections without a lock, because the
// approval engine may write in a transaction of its own (approval.Require).
func readChange(ctx context.Context, tx pgx.Tx, code, to pgtype.UUID) (change, error) {
	q := dbgen.New(tx)
	var c change
	var err error
	if c.code, err = q.GetShortCode(ctx, code); err != nil {
		return c, readFailure(err, plxerr.New(plxerr.ResourceNotFound, "no such short code"))
	}
	if c.to, err = q.GetUssdAdapter(ctx, to); err != nil {
		return c, readFailure(err, noAdapter())
	}
	if c.replaces() {
		if c.from, err = q.GetUssdAdapter(ctx, c.code.AdapterID); err != nil {
			return c, readFailure(err, noAdapter())
		}
	}
	return c, nil
}

// checkSwitch refuses a connection that could not serve the code.
func (s *Service) checkSwitch(c change) error {
	if routing.State(c.code.State) == routing.StateRefused {
		return plxerr.New(plxerr.PreconditionFailed, "the short code was refused and serves nothing")
	}
	if !c.to.Enabled {
		return plxerr.New(plxerr.PreconditionFailed, "the connection is disabled; enable it first")
	}
	prof, err := s.profileOf(c.to.Profile)
	if err != nil {
		return err
	}
	if err := s.checkSimulator(prof); err != nil {
		return err
	}
	values, err := valuesOf(c.to)
	if err != nil {
		return err
	}
	if country := prof.CountryOf(values); country != "" && country != c.code.Country {
		return plxerr.New(plxerr.PreconditionFailed, "the connection is for the country %s and the short code is one of %s", country, c.code.Country)
	}
	if c.replaces() && c.reason == "" {
		return plxerr.New(plxerr.InvalidFormat, "replacing the connection of a short code needs a reason")
	}
	return nil
}

// checkSimulator refuses a connection to the simulator where the installation
// does not permit one: its callers prove nothing about their number, and a
// dial through it would prove the ownership of any code (USSD-011, USSD-012).
func (s *Service) checkSimulator(p profile.Profile) error {
	if p.Kind == kindSimulator && !s.o.AllowSimulator {
		return plxerr.New(plxerr.PreconditionFailed, "this installation permits no connection to the simulator; a test installation permits it with ussd.allowSimulator")
	}
	return nil
}

// end is a connection as an approver sees it: with its address and the other
// plain fields, because the address decides who carries what people type, and
// with no secret.
type end struct {
	ID       string            `json:"id"`
	Name     string            `json:"name"`
	Profile  string            `json:"profile"`
	Enabled  bool              `json:"enabled"`
	Values   map[string]string `json:"values"`
	Networks []string          `json:"networks"`
}

// endOf describes a connection to an approver.
func endOf(a dbgen.UssdAdapter) (end, error) {
	values, err := valuesOf(a)
	if err != nil {
		return end{}, err
	}
	return end{ID: storage.ID(a.ID), Name: a.Name, Profile: a.Profile, Enabled: a.Enabled, Values: values, Networks: texts(a.AllowedNetworks)}, nil
}

// approve asks the approval engine about replacing the connection of a code
// in service. The approval is bound to the version of the new connection:
// its host may not change between the approval and the switch.
func (s *Service) approve(ctx context.Context, tx pgx.Tx, p auth.Principal, c change) error {
	if s.o.Approvals == nil || !c.replaces() || routing.State(c.code.State) != routing.StateActive {
		return nil
	}
	from, err := endOf(c.from)
	if err != nil {
		return err
	}
	to, err := endOf(c.to)
	if err != nil {
		return err
	}
	payload, err := json.Marshal(struct {
		Code    string `json:"code"`
		Country string `json:"country"`
		From    end    `json:"from"`
		To      end    `json:"to"`
		Reason  string `json:"reason"`
	}{c.code.Code, c.code.Country, from, to, c.reason})
	if err != nil {
		return fmt.Errorf("connections: %w", err)
	}
	id := storage.ID(c.code.ID)
	return approval.Require(ctx, s.o.Approvals, tx, approval.Artifact{ //nolint:wrapcheck // a refusal for the caller
		Resource: schema.PolicyResourceSecurityConfiguration, OrganizationID: p.OrganizationID,
		Action: ActionSwitchAdapter, Subject: "shortCode:" + id,
		Hash: approval.HashOf([]byte(id), []byte(storage.ID(c.from.ID)), []byte(storage.ID(c.to.ID)),
			[]byte(strconv.FormatInt(c.to.Version, 10)), []byte(c.reason)),
		Summary: fmt.Sprintf("the short code %s in %s moves from %s to %s", c.code.Code, c.code.Country, c.from.Name, c.to.Name),
		Payload: payload, Requester: p.Actor(), RequesterUser: p.UserID,
	})
}

// apply writes the change, unless what it was decided on has changed since.
// It locks the connection before the code, as Delete does.
func (c change) apply(ctx context.Context, tx pgx.Tx) (dbgen.ShortCode, error) {
	q := dbgen.New(tx)
	to, err := q.LockUssdAdapter(ctx, c.to.ID)
	if err != nil {
		return dbgen.ShortCode{}, readFailure(err, noAdapter())
	}
	code, err := q.LockShortCode(ctx, c.code.ID)
	if err != nil {
		return dbgen.ShortCode{}, readFailure(err, plxerr.New(plxerr.ResourceNotFound, "no such short code"))
	}
	if to.Version != c.to.Version || code.AdapterID != c.code.AdapterID || code.State != c.code.State {
		return dbgen.ShortCode{}, plxerr.New(plxerr.RevisionConflict, "the short code or the connection was changed at the same time; read them again")
	}
	row, err := q.SetShortCodeAdapter(ctx, dbgen.SetShortCodeAdapterParams{ID: code.ID, AdapterID: to.ID})
	if violates(err, uniqueViolation) {
		return dbgen.ShortCode{}, plxerr.New(plxerr.ShortCodeConflict, "the connection already serves the same number in another country")
	}
	if err != nil {
		return dbgen.ShortCode{}, fmt.Errorf("connections: switch the short code: %w", err)
	}
	if !c.replaces() {
		return row, nil
	}
	if err := q.PutShortCodeStandby(ctx, dbgen.PutShortCodeStandbyParams{
		ShortCodeID: code.ID, OrganizationID: code.OrganizationID, AdapterID: c.from.ID,
	}); err != nil {
		return dbgen.ShortCode{}, fmt.Errorf("connections: store the standby: %w", err)
	}
	return row, nil
}

// detail is what the audit log keeps of a switch.
func (c change) detail() string {
	from := "no connection"
	if c.replaces() {
		from = storage.ID(c.from.ID)
	}
	out := fmt.Sprintf("%s in %s from %s to %s", c.code.Code, c.code.Country, from, storage.ID(c.to.ID))
	if c.reason != "" {
		out += ": " + c.reason
	}
	return out
}
