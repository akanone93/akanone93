// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package registry_test

import (
	"slices"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/ussd/identity/registry"
)

// exception is a sound request for the page guard, for thirty days.
func (f *fixture) exception() registry.ExceptionRequest {
	return registry.ExceptionRequest{
		App: f.app, Channel: registry.ChannelUSSD, Guards: []string{pageGuard, pageGuard}, Factors: []registry.Factor{registry.FactorSIM, registry.FactorPIN},
		Reason: "customers without a phone", ExpiresAt: f.Now.AddDate(0, 0, 30),
	}
}

// request asks for an exception.
func (f *fixture) request(t *testing.T, in registry.ExceptionRequest) registry.Exception {
	t.Helper()
	e, err := f.svc.RequestException(f.ctx, f.Owner, in)
	if err != nil {
		t.Fatal(err)
	}
	return e
}

// decide has a person decide on an exception.
func (f *fixture) decide(p auth.Principal, e registry.Exception, decision string) error {
	_, err := f.engine.Decide(f.ctx, p, f.App, e.ApprovalRequest, decision, "seen")
	return err //nolint:wrapcheck // a test
}

// settle runs the job and checks how many exceptions it changed.
func (f *fixture) settle(t *testing.T, want int) {
	t.Helper()
	if n, err := f.svc.Settle(f.ctx, f.Org); err != nil || n != want {
		t.Fatalf("the job changed %d exceptions, %v, want %d", n, err, want)
	}
}

// inForce are the exceptions a session sees.
func (f *fixture) inForce(t *testing.T) []registry.ActiveException {
	t.Helper()
	out, err := f.reader(t).Exceptions(f.ctx, f.App, f.env())
	if err != nil {
		t.Fatal(err)
	}
	return out
}

// listed is an exception as the app's list shows it.
func (f *fixture) listed(t *testing.T, id string) registry.Exception {
	t.Helper()
	all, err := f.svc.ListExceptions(f.ctx, f.Viewer, f.app, storage.Cursor{}, 100)
	if err != nil {
		t.Fatal(err)
	}
	i := slices.IndexFunc(all, func(e registry.Exception) bool { return e.ID == id })
	if i < 0 {
		t.Fatal("the exception is not listed")
	}
	return all[i]
}

// Verifies: USSD-026.
// An exception permits nothing until somebody else has approved it, although
// no policy of the organisation asks for that, and nothing from its
// revocation on. Every step is audited.
func TestExceptionLifeCycle_USSD_026(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	_, err := f.svc.RequestException(f.ctx, f.Viewer, f.exception())
	wantCode(t, err, plxerr.PermissionDenied, "a request by a viewer")
	_, err = f.svc.RequestException(f.ctx, f.stale(t), f.exception())
	wantCode(t, err, plxerr.StepUpRequired, "a request without a step-up")
	_, err = f.svc.RequestException(f.ctx, f.other(t), f.exception())
	wantCode(t, err, plxerr.ResourceNotFound, "a request by another organisation")

	e := f.request(t, f.exception())
	if e.State != registry.StateRequested || !slices.Equal(e.Guards, []string{pageGuard}) || e.RequestedBy != "Admin" || e.ApprovalRequest == "" {
		t.Errorf("the new exception is %+v", e)
	}
	f.settle(t, 0)
	wantCode(t, f.decide(f.Owner, e, approval.DecisionApprove), plxerr.ApproverNotEligible, "an approval by who asked")
	f.settle(t, 0)
	if n := len(f.inForce(t)); n != 0 {
		t.Fatalf("%d exceptions are in force before an approval", n)
	}
	if err := f.decide(f.Reviewer, e, approval.DecisionApprove); err != nil {
		t.Fatal(err)
	}
	f.settle(t, 1)
	f.settle(t, 0)
	if got := f.listed(t, e.ID); got.State != registry.StateActive || got.ApprovedBy != "reviewer@example.com" || !got.ApprovedAt.Equal(f.Now) || got.Version != 2 {
		t.Errorf("the approved exception is %+v", got)
	}
	active := f.inForce(t)
	if len(active) != 1 || active[0].ID != e.ID || !slices.Equal(active[0].Factors, []registry.Factor{registry.FactorPIN, registry.FactorSIM}) ||
		!active[0].Covers(registry.ChannelUSSD, pageGuard) || active[0].Covers(registry.ChannelUSSD, sourceGuard) || active[0].Covers("sms", pageGuard) {
		t.Fatalf("in force is %+v", active)
	}

	revoke := func(p auth.Principal, app registry.AppTarget, reason string) error {
		_, err := f.svc.RevokeException(f.ctx, p, app, e.ID, reason)
		return err //nolint:wrapcheck // a test
	}
	wantCode(t, revoke(f.Viewer, f.app, "x"), plxerr.PermissionDenied, "a revocation by a viewer")
	wantCode(t, revoke(f.Owner, registry.AppTarget{App: f.App, Environment: "development"}, "x"), plxerr.ResourceNotFound, "a revocation in another environment")
	wantCode(t, revoke(f.Owner, f.app, " "), plxerr.InvalidFormat, "a revocation without a reason")
	if err := revoke(f.Owner, f.app, "the app is out"); err != nil {
		t.Fatal(err)
	}
	wantCode(t, revoke(f.Owner, f.app, "again"), plxerr.PreconditionFailed, "a second revocation")
	if got := f.listed(t, e.ID); got.State != registry.StateRevoked || got.EndedReason != "the app is out" || len(f.inForce(t)) != 0 {
		t.Errorf("the revoked exception is %+v", got)
	}
	for action, detail := range map[audit.Action]string{
		audit.USSDExceptionRequested: "production on ussd with pin, sim until 2026-11-20T12:00:00Z; guards " + pageGuard + ": customers without a phone",
		audit.USSDExceptionApproved:  "production: approved by reviewer@example.com, request " + e.ApprovalRequest,
		audit.USSDExceptionRevoked:   "production: the app is out",
	} {
		if rows := f.Audit(t, action); len(rows) != 1 || rows[0].TargetID != e.ID || rows[0].Detail != detail {
			t.Errorf("%s: the audit log has %+v", action, rows)
		}
	}
}

// Verifies: USSD-026, LIM-001.
// An exception ends at its date, when its approval is refused and when nobody
// decides in time. One that was withdrawn cannot be approved any more, and one
// that has ended leaves room for another.
func TestExceptionEnds_USSD_026(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 1)
	e := f.request(t, f.exception())
	_, err := f.svc.RequestException(f.ctx, f.Owner, f.exception())
	wantCode(t, err, plxerr.LimitExceeded, "an exception beyond the limit")

	if err := f.decide(f.Reviewer, e, approval.DecisionReject); err != nil {
		t.Fatal(err)
	}
	f.settle(t, 1)
	if got := f.listed(t, e.ID); got.State != registry.StateRevoked || got.EndedReason != "the approval was refused" {
		t.Errorf("the refused exception is %+v", got)
	}

	e = f.request(t, f.exception())
	if _, err := f.svc.RevokeException(f.ctx, f.Owner, f.app, e.ID, "a mistake"); err != nil {
		t.Fatal(err)
	}
	wantCode(t, f.decide(f.Reviewer, e, approval.DecisionApprove), plxerr.PreconditionFailed, "an approval of a withdrawn exception")

	e = f.request(t, f.exception())
	if err := f.decide(f.Reviewer, e, approval.DecisionApprove); err != nil {
		t.Fatal(err)
	}
	f.settle(t, 1)
	f.Now = f.Now.AddDate(0, 0, 30)
	if n := len(f.inForce(t)); n != 0 {
		t.Errorf("%d exceptions are in force at their end, before the job ran", n)
	}
	if got := f.listed(t, e.ID); got.State != registry.StateExpired {
		t.Errorf("at its end the exception is %s", got.State)
	}
	f.settle(t, 1)
	if rows := f.Audit(t, audit.USSDExceptionExpired); len(rows) != 1 || rows[0].TargetID != e.ID {
		t.Errorf("the audit log has %+v", rows)
	}

	in := f.exception()
	in.ExpiresAt = f.Now.AddDate(0, 6, 0)
	e = f.request(t, in)
	f.Now = f.Now.AddDate(0, 0, 8)
	f.settle(t, 1)
	if got := f.listed(t, e.ID); got.State != registry.StateExpired || got.EndedReason != "nobody approved it in time" {
		t.Errorf("the forgotten exception is %+v", got)
	}
}

// Verifies: USSD-026.
// An organisation may ask for more than the one approver the product asks
// for, and both rules hold.
func TestExceptionPolicies_USSD_026(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	doc := `{"schemaVersion":"1.0.0","kind":"policy","id":"` + f.NewID(t) + `","key":"exceptions","name":"Exceptions","match":{"actions":["` +
		approval.ActionUSSDException + `"]},"require":{"approvers":2}}`
	if _, err := f.engine.PutPolicy(f.ctx, f.Owner, "", []byte(doc)); err != nil {
		t.Fatal(err)
	}
	e := f.request(t, f.exception())
	if err := f.decide(f.Reviewer, e, approval.DecisionApprove); err != nil {
		t.Fatal(err)
	}
	f.settle(t, 0)
	if err := f.decide(f.Manager, e, approval.DecisionApprove); err != nil {
		t.Fatal(err)
	}
	f.settle(t, 1)
	if got := f.listed(t, e.ID); got.State != registry.StateActive || got.ApprovedBy != "reviewer@example.com, manager@example.com" {
		t.Errorf("the exception is %+v", got)
	}
}

// Verifies: USSD-026.
// A request says what it opens, with which factors, why and until when, and
// names only guards the app has.
func TestExceptionRules_USSD_026(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	for name, tc := range map[string]struct {
		change func(*registry.ExceptionRequest)
		want   plxerr.Code
	}{
		"no factor":           {func(e *registry.ExceptionRequest) { e.Factors = nil }, plxerr.InvalidFormat},
		"an unknown factor":   {func(e *registry.ExceptionRequest) { e.Factors = []registry.Factor{"face"} }, plxerr.InvalidEnumValue},
		"another channel":     {func(e *registry.ExceptionRequest) { e.Channel = "fax" }, plxerr.InvalidEnumValue},
		"no reason":           {func(e *registry.ExceptionRequest) { e.Reason = " " }, plxerr.InvalidFormat},
		"an end in the past":  {func(e *registry.ExceptionRequest) { e.ExpiresAt = f.Now }, plxerr.InvalidFormat},
		"an end in two years": {func(e *registry.ExceptionRequest) { e.ExpiresAt = f.Now.AddDate(1, 0, 0).Add(time.Second) }, plxerr.InvalidFormat},
		"no end":              {func(e *registry.ExceptionRequest) { e.ExpiresAt = time.Time{} }, plxerr.InvalidFormat},
		"a SIM swap without the SIM": {func(e *registry.ExceptionRequest) {
			e.Factors, e.AcceptUnknownSIMSwap = []registry.Factor{registry.FactorPIN}, true
		}, plxerr.InvalidFormat},
		"a guard that is no identifier": {func(e *registry.ExceptionRequest) { e.Guards = []string{"send"} }, plxerr.InvalidFormat},
		"a page without a level":        {func(e *registry.ExceptionRequest) { e.Guards = []string{pageGuard, plainPage} }, plxerr.ResourceNotFound},
		"a page open to all":            {func(e *registry.ExceptionRequest) { e.Guards = []string{al0Page} }, plxerr.ResourceNotFound},
	} {
		in := f.exception()
		tc.change(&in)
		_, err := f.svc.RequestException(f.ctx, f.Owner, in)
		wantCode(t, err, tc.want, name)
	}
	in := f.exception()
	in.Guards = []string{pageGuard, graphGuard, sourceGuard, function}
	in.ExpiresAt, in.AcceptUnknownSIMSwap = f.Now.AddDate(1, 0, 0), true
	if e := f.request(t, in); len(e.Guards) != 4 || !e.AcceptUnknownSIMSwap {
		t.Errorf("the exception is %+v", e)
	}
	in.Guards = nil
	if err := f.decide(f.Reviewer, f.request(t, in), approval.DecisionApprove); err != nil {
		t.Fatal(err)
	}
	f.settle(t, 1)
	if active := f.inForce(t); len(active) != 1 || !active[0].Covers(registry.ChannelUSSD, plainPage) || !active[0].AcceptUnknownSIMSwap {
		t.Errorf("an exception for the whole app is %+v", active)
	}
}

// Verifies: USSD-020, USSD-026.
// A reader serves what it read for fifteen seconds, so a change reaches a
// session by then, and a delegate that is switched off is gone with its keys.
func TestReader_USSD_020(t *testing.T) {
	t.Parallel()
	f := newFixture(t, 0)
	r := f.reader(t)
	if _, ok, err := r.AuthDelegate(f.ctx, f.App, f.env()); ok || err != nil {
		t.Fatalf("an app without a delegate has one, or: %v", err)
	}
	d := f.inService(t)
	if _, ok, err := r.AuthDelegate(f.ctx, f.App, f.env()); ok || err != nil {
		t.Errorf("a new delegate is read before the time is up, or: %v", err)
	}
	f.Now = f.Now.Add(15 * time.Second)
	got, ok, err := r.AuthDelegate(f.ctx, f.App, f.env())
	if err != nil || !ok || got.ID != d.ID || got.Organization != f.Org || got.Endpoint != f.bank.Endpoint() || got.Version != d.Version {
		t.Errorf("the delegate in service is %+v, %v", got, err)
	}
	if _, ok, err := r.StorageDelegate(f.ctx, f.App, f.env()); ok || err != nil {
		t.Errorf("an auth delegate stores data, or: %v", err)
	}
	if _, ok, err := r.AuthDelegate(f.ctx, f.App, f.Envs["development"]); ok || err != nil {
		t.Errorf("the delegate serves another environment, or: %v", err)
	}
	off := f.settings(t)
	f.put(t, off, d.Version)
	f.Now = f.Now.Add(15 * time.Second)
	if _, ok, err := r.AuthDelegate(f.ctx, f.App, f.env()); ok || err != nil {
		t.Errorf("a delegate that is switched off serves, or: %v", err)
	}
	_, err = r.SealingKey(f.ctx, f.App, f.env())
	wantCode(t, err, plxerr.AuthDelegateFailed, "a key of a delegate that is switched off")
	_, err = r.Exceptions(f.ctx, "x", f.env())
	wantCode(t, err, plxerr.InvalidFormat, "an app that is none")
}
