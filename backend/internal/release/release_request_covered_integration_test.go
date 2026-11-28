// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release_test

import (
	"context"
	"testing"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/release"
	"github.com/nightCode42/plux3/backend/internal/releasereq"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/security/settings"
	"github.com/nightCode42/plux3/backend/internal/storage"
)

// askAsARequest asks the engine as a release request's Approval step does
// (releasereq.askEngine): resource release, action release, the request as
// the subject.
func (g *guarded) askAsARequest(subject string) error {
	prod := g.envs["production"]
	art := approval.Artifact{
		Resource: schema.PolicyResourceRelease, OrganizationID: g.org, AppID: g.app,
		Environment: approval.Environment{ID: prod.ID, Key: prod.Key, Production: true},
		Action:      releasereq.ActionRelease, Subject: release.RequestSubjectPrefix + subject, Hash: approval.HashOf([]byte(subject)),
		Summary: "Release 2 plugin(s) to production/production", Requester: g.owner.Actor(), RequesterUser: g.owner.UserID,
	}
	return g.db.InTx(context.Background(), storage.Tenant{OrganizationID: g.org, UserID: g.owner.UserID}, func(ctx context.Context, tx pgx.Tx) error {
		return approval.Require(ctx, g.engine, tx, art) //nolint:wrapcheck // the refusal is what the test reads
	})
}

// Verifies: GOV-020, GOV-021, REL-004.
// A release request is approved once (build log row 331): its release step
// promotes with the request's approval standing for the promotion when the
// request's decisions satisfy every policy that matches the promotion, so
// the engine opens no second request. A policy they do not satisfy is still
// asked, and a request that is not approved, or no request, covers nothing.
func TestReleaseRequestIsApprovedOnce_GOV_020(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	g := newGuarded(t, settings.Standard)
	reviewer := g.reviewer(t, "r@example.com")
	prod := g.envs["production"].ID
	rel := g.releaseOfDevelopment(t)

	// The request's own approval: asked, approved by another person, spent.
	id := requestNamed(t, g.askAsARequest("r1"))
	if _, err := g.engine.Decide(ctx, reviewer, g.app, id, approval.DecisionApprove, "reviewed"); err != nil {
		t.Fatal(err)
	}
	if err := g.askAsARequest("r1"); err != nil {
		t.Fatalf("the approved request: %v", err)
	}

	// Not approved, or unknown: nothing covers the promotion.
	open := requestNamed(t, g.askAsARequest("r2"))
	for _, by := range []string{open, "01b0c450-6c00-7000-8000-0000000000ff", "not-an-id"} {
		_, err := g.rel.PromoteRelease(ctx, g.owner, g.app, rel.Sequence, prod, "", release.CoveredBy(by))
		requestNamed(t, err)
	}

	// The approved request stands for the promotion: no second request.
	if _, err := g.rel.PromoteRelease(ctx, g.owner, g.app, rel.Sequence, prod, "", release.CoveredBy(id)); err != nil {
		t.Fatalf("the release step of the approved request: %v", err)
	}

	// A policy the request's single approval does not satisfy is still asked.
	policy := `{"schemaVersion":"1.0.0","kind":"policy","id":"01b0c450-6c00-7000-8000-0000000000b2","key":"promote-two","name":"Two for a promotion","match":{"resources":["release"],"actions":["promote"],"production":true},"require":{"approvers":2}}`
	if _, err := g.engine.PutPolicy(ctx, g.owner, g.app, []byte(policy)); err != nil {
		t.Fatal(err)
	}
	_, err := g.rel.PromoteRelease(ctx, g.owner, g.app, rel.Sequence, prod, "", release.CoveredBy(id))
	if code(err) != plxerr.ApprovalRequired {
		t.Fatalf("a stricter policy of the promotion: %v, want PLX-8001", err)
	}
}
