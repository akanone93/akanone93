// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release_test

import (
	"context"
	"crypto/rand"
	"testing"
	"time"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/audit"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/releasereq"
	"github.com/nightCode42/plux3/backend/internal/rollout"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/schema/uuid7"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/tenancy"
)

// staged is a plan of two stages that starts at once.
const staged = `{"stages":[{"basisPoints":1000,"durationSeconds":36000},{"basisPoints":10000,"durationSeconds":0}]}`

// requestsToRelease is the release request service of a fixture with the real
// release and rollout services behind it.
func (w *rolloutWorld) requestsToRelease(gate approval.Gate) *releasereq.Service {
	return releasereq.New(releasereq.Options{
		DB: w.db, Audit: audit.NewLog(w.gen, nil), IDs: w.gen, Builds: releasereq.ReleaseBuilds{Releases: w.rel}, Approvals: gate,
		Releaser: releasereq.ReleaseMaker{Releases: w.rel, Rollouts: w.svc},
	})
}

// toApproval takes a new release request for a changed plugin and the app
// bundle to its approval step on a production channel.
func (w *rolloutWorld) toApproval(t *testing.T, svc *releasereq.Service, channel string) releasereq.Request {
	t.Helper()
	ctx := context.Background()
	chosen := []releasereq.Selected{{PluginKey: "", Reason: "changed"}, {PluginKey: "loans", Reason: "changed"}}
	builds := []releasereq.BuildRef{{PluginKey: "", JobID: w.publish(t, "", false).ID}, {PluginKey: "loans", JobID: w.publish(t, w.loans, false).ID}}
	r, _, err := svc.Create(ctx, w.owner, releasereq.CreateInput{AppID: w.app, EnvironmentID: w.prod.ID, Channel: channel, Plugins: chosen})
	if err != nil {
		t.Fatal(err)
	}
	for _, step := range []releasereq.Step{
		{Kind: releasereq.StateSelect, Selection: chosen},
		{Kind: releasereq.StateBuild, Builds: builds},
		{Kind: releasereq.StateReports},
		{Kind: releasereq.StateDiffs},
		{Kind: releasereq.StateChangelog},
		{Kind: releasereq.StateTarget},
	} {
		if r, err = svc.Advance(ctx, w.owner, w.app, r.ID, step); err != nil {
			t.Fatalf("%s: %v", step.Kind, err)
		}
	}
	return r
}

// planned takes a release request to its rollout step without an approval.
func (w *rolloutWorld) planned(t *testing.T, channel string) (*releasereq.Service, releasereq.Request) {
	t.Helper()
	svc := w.requestsToRelease(&stubGate{approved: true})
	r, err := svc.RequestApproval(context.Background(), w.owner, w.app, w.toApproval(t, svc, channel).ID)
	if err != nil || r.State != releasereq.StateRollout {
		t.Fatalf("approval = %+v, %v", r, err)
	}
	return svc, r
}

// serving is the release a production channel points at.
func (w *rolloutWorld) serving(t *testing.T, environment string) int64 {
	t.Helper()
	channels, err := w.tenancy.ListChannels(context.Background(), w.owner, environment, tenancy.Page{Size: 10})
	if err != nil {
		t.Fatal(err)
	}
	for _, c := range channels {
		if c.Key == "production" {
			return c.ReleaseSequence
		}
	}
	t.Fatal("the environment has no production channel")
	return 0
}

// Verifies: STU-100, REL-050, REL-052, REL-053.
// The rollout plan of a release request is carried out: a staged plan starts
// a rollout of the new release with its stages, schedule and gate, and the
// channel keeps the release it serves. It is not promoted to every device.
func TestReleaseRequestCarriesOutItsRolloutPlan_STU_100(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newRolloutWorld(t)
	svc, r := w.planned(t, "")
	plan := func(raw string) (releasereq.Request, error) {
		return svc.Advance(ctx, w.owner, w.app, r.ID, releasereq.Step{Kind: releasereq.StateRollout, Plan: []byte(raw)})
	}
	// What the rollout service would refuse is said at this step, where it can
	// still be changed.
	for raw, want := range map[string]plxerr.Code{
		`{"stages":[{"basisPoints":5000,"durationSeconds":60},{"basisPoints":1000,"durationSeconds":0}]}`:   plxerr.OutOfRange,
		`{"stages":[{"basisPoints":1000,"durationSeconds":0}],"endAt":"2020-01-01T00:00:00Z"}`:              plxerr.OutOfRange,
		`{"stages":[{"basisPoints":1000,"durationSeconds":0}],"mandatory":true}`:                            plxerr.InvalidJSON,
		`{"stages":[{"basisPoints":1000,"durationSeconds":0}],"health":{"action":"HEALTH_ACTION_EXPLODE"}}`: plxerr.InvalidEnumValue,
	} {
		if _, err := plan(raw); code(err) != want {
			t.Errorf("the plan %s: %v, want %v", raw, err, want)
		}
	}
	end := w.now.Add(72 * time.Hour).UTC().Truncate(time.Second)
	r, err := plan(`{"stages":[{"basisPoints":1000,"durationSeconds":36000},{"basisPoints":10000,"durationSeconds":0}],"endAt":"` + end.Format(time.RFC3339) +
		`","health":{"minSample":20,"maxCrashFreeDropBasisPoints":150,"action":"HEALTH_ACTION_ROLLBACK"}}`)
	if err != nil || r.State != releasereq.StateRelease {
		t.Fatalf("the plan = %+v, %v", r, err)
	}
	done, err := svc.Complete(ctx, w.owner, w.app, r.ID)
	if err != nil || done.State != releasereq.StateReleased {
		t.Fatalf("Complete = %+v, %v", done, err)
	}
	all, err := w.svc.List(ctx, w.owner, w.app, false, "", 10)
	if err != nil || len(all) != 1 {
		t.Fatalf("rollouts = %+v, %v; want the planned one", all, err)
	}
	got := all[0]
	if got.CandidateSequence != done.ReleaseSequence || got.State != rollout.StateActive || got.BasisPoints != 1000 || len(got.Stages) != 2 || !got.EndAt.Equal(end) ||
		got.Health.MinSample != 20 || got.Health.MaxCrashFreeDrop != 150 || got.Health.Action != rollout.ActionRollback {
		t.Errorf("the rollout = %+v", got)
	}
	if serving := w.serving(t, w.prod.ID); serving != w.first.Sequence {
		t.Errorf("the channel serves release %d, want the previous one, %d", serving, w.first.Sequence)
	}
	// A repeated call makes nothing new.
	if _, err := svc.Complete(ctx, w.owner, w.app, r.ID); err != nil {
		t.Errorf("a repeated Complete: %v", err)
	}
	if again, err := w.svc.List(ctx, w.owner, w.app, false, "", 10); err != nil || len(again) != 1 {
		t.Errorf("rollouts after a repeated Complete = %d, %v", len(again), err)
	}
}

// Verifies: STU-100, REL-050.
// A plan of every device at once promotes the release, as before; and the
// first release of a channel cannot be staged, since devices outside the
// rollout would have no release to keep.
func TestReleaseRequestAtOnce_STU_100(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	w := newRolloutWorld(t)
	svc, r := w.planned(t, "")
	r, err := svc.Advance(ctx, w.owner, w.app, r.ID, releasereq.Step{Kind: releasereq.StateRollout, Plan: []byte(`{"stages":[{"basisPoints":10000,"durationSeconds":0}]}`)})
	if err != nil {
		t.Fatal(err)
	}
	done, err := svc.Complete(ctx, w.owner, w.app, r.ID)
	if err != nil || done.State != releasereq.StateReleased {
		t.Fatalf("Complete = %+v, %v", done, err)
	}
	if serving := w.serving(t, w.prod.ID); serving != done.ReleaseSequence {
		t.Errorf("the channel serves release %d, want %d", serving, done.ReleaseSequence)
	}
	if all, err := w.svc.List(ctx, w.owner, w.app, false, "", 10); err != nil || len(all) != 0 {
		t.Errorf("rollouts = %+v, %v; want none", all, err)
	}

	svc, r = w.planned(t, "beta")
	if _, err := svc.Advance(ctx, w.owner, w.app, r.ID, releasereq.Step{Kind: releasereq.StateRollout, Plan: []byte(`{"stages":[{"basisPoints":1000,"durationSeconds":0}]}`)}); code(err) != plxerr.OutOfRange {
		t.Errorf("a staged first release: %v, want PLX-1006", err)
	}
}

// Verifies: GOV-020, STU-100, REL-050.
// A staged plan loosens no approval. The approval of a release request does
// not start its rollout: the rollout asks for its own, as every rollout does,
// and waits for it. The approval of one request's rollout starts no rollout
// of another request, even of the same content on the same channel.
func TestStagedReleaseRequestStillNeedsApproval_GOV_020(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	g := newGuarded(t, settings.Standard)
	reviewer := g.reviewer(t, "r@example.com")
	approve := func(err error) string {
		t.Helper()
		id := requestNamed(t, err)
		if _, err := g.engine.Decide(ctx, reviewer, g.app, id, approval.DecisionApprove, "reviewed"); err != nil {
			t.Fatal(err)
		}
		return id
	}
	w := &rolloutWorld{fixture: g.fixture, prod: g.envs["production"], signals: &fakeSignals{counts: map[int64]rollout.Counts{}}, notes: &recorder{}}
	w.gen = ids{g: uuid7.NewGenerator(time.Now, rand.Reader)}
	w.svc = w.newService(t, limits.Defaults(), time.Second)
	g.rel.UseRollouts(w.svc)
	first := g.releaseOfDevelopment(t)
	_, err := g.rel.PromoteRelease(ctx, g.owner, g.app, first.Sequence, w.prod.ID, "")
	approve(err)
	if _, err := g.rel.PromoteRelease(ctx, g.owner, g.app, first.Sequence, w.prod.ID, ""); err != nil {
		t.Fatal(err)
	}

	svc := w.requestsToRelease(g.engine)
	open := func() []rollout.Rollout {
		t.Helper()
		all, err := w.svc.List(ctx, g.owner, g.app, false, "", 10)
		if err != nil {
			t.Fatal(err)
		}
		return all
	}
	// approvedRequest is a request with a staged plan whose content a
	// reviewer approved, at its release step.
	approvedRequest := func() releasereq.Request {
		t.Helper()
		r := w.toApproval(t, svc, "") //nolint:contextcheck // the fixture's helpers use their own background context.
		r, err := svc.RequestApproval(ctx, g.owner, g.app, r.ID)
		if err != nil || r.State != releasereq.StateApproval || r.ApprovalRequestID == "" {
			t.Fatalf("the approval step = %+v, %v; want it waiting", r, err)
		}
		if _, err := g.engine.Decide(ctx, reviewer, g.app, r.ApprovalRequestID, approval.DecisionApprove, "reviewed"); err != nil {
			t.Fatal(err)
		}
		if r, err = svc.RequestApproval(ctx, g.owner, g.app, r.ID); err != nil || r.State != releasereq.StateRollout {
			t.Fatalf("the approved request = %+v, %v", r, err)
		}
		if r, err = svc.Advance(ctx, g.owner, g.app, r.ID, releasereq.Step{Kind: releasereq.StateRollout, Plan: []byte(staged)}); err != nil {
			t.Fatal(err)
		}
		return r
	}

	one := approvedRequest()
	_, err = svc.Complete(ctx, g.owner, g.app, one.ID)
	if id := requestNamed(t, err); id == one.ApprovalRequestID {
		t.Error("the rollout named the request's own approval")
	}
	if n := len(open()); n != 0 || w.serving(t, w.prod.ID) != first.Sequence {
		t.Fatalf("unapproved: %d rollouts, the channel serves %d", n, w.serving(t, w.prod.ID))
	}
	forOne := approve(err)

	// The first request ends with its rollout approved but not started.
	if _, err := svc.Cancel(ctx, g.owner, g.app, one.ID); err != nil {
		t.Fatal(err)
	}
	two := approvedRequest()
	_, err = svc.Complete(ctx, g.owner, g.app, two.ID)
	if id := requestNamed(t, err); id == forOne {
		t.Error("the approval of another request's rollout was named")
	}
	if n := len(open()); n != 0 {
		t.Fatalf("the approval of one request started the rollout of another: %d rollouts", n)
	}
	approve(err)
	done, err := svc.Complete(ctx, g.owner, g.app, two.ID)
	if err != nil || done.State != releasereq.StateReleased {
		t.Fatalf("the approved rollout = %+v, %v", done, err)
	}
	if all := open(); len(all) != 1 || all[0].CandidateSequence != done.ReleaseSequence || w.serving(t, w.prod.ID) != first.Sequence {
		t.Errorf("rollouts = %+v, the channel serves %d", all, w.serving(t, w.prod.ID))
	}
}
