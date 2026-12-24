// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package preview opens simulated USSD sessions for the people who edit an
// app (STU-135). It decides who may, reads the draft or a release from the
// database and compiles it as a development preview, whose bundles carry the
// design-time values and are signed by nobody. The session itself is the
// simulator's and reaches neither the database nor a credential.
package preview

import (
	"context"
	"errors"
	"fmt"
	"slices"
	"testing/fstest"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/simulator"
)

// Drafts reads an app's draft as files.
type Drafts interface {
	DraftFiles(ctx context.Context, tx pgx.Tx, appID string) (fstest.MapFS, error)
}

// Releases reads a release as files and gives the options an app is compiled
// with.
type Releases interface {
	ReleaseFiles(ctx context.Context, tx pgx.Tx, appID string, sequence int64) (fstest.MapFS, error)
	CompileOptions(ctx context.Context, tx pgx.Tx, organizationID, appID, environmentID string) (compiler.Options, error)
}

// Options are the service's dependencies; all but Now are required.
type Options struct {
	DB       *storage.DB
	Drafts   Drafts
	Releases Releases
	// Now is the clock; nil for the real one.
	Now func() time.Time
}

// Service opens the sessions of one process.
type Service struct {
	o        Options
	sessions *simulator.Sessions
}

// New returns a service.
func New(o Options) (*Service, error) {
	if o.DB == nil || o.Drafts == nil || o.Releases == nil {
		return nil, errors.New("preview: a dependency is missing")
	}
	return &Service{o: o, sessions: simulator.NewSessions(o.Now)}, nil
}

// Request says what to dial.
type Request struct {
	AppID, EnvironmentID string
	// Sequence is the release to play, zero for the draft.
	Sequence int64
	// Profile, Locale and Dial are those of simulator.Project and Play.
	Profile, Locale, Dial string
}

// Start compiles an app and dials it. When it does not compile there is no
// session and the errors come back.
func (s *Service) Start(ctx context.Context, p auth.Principal, r Request) (simulator.Started, plxerr.Diagnostics, error) {
	if err := p.AuthorizeSomeEnvironment(auth.USSDSimulate, r.AppID); err != nil {
		return simulator.Started{}, nil, fmt.Errorf("preview: %w", err)
	}
	profile, err := simulator.ProfileOf(r.Profile)
	if err != nil {
		return simulator.Started{}, nil, err //nolint:wrapcheck // a domain error
	}
	project := simulator.Project{ID: r.AppID, Sequence: r.Sequence, Profile: profile, Locale: r.Locale, Now: s.o.Now}
	files, opts, err := s.read(ctx, p, r, &project)
	if err != nil {
		return simulator.Started{}, nil, err
	}
	project.Limits = opts.Limits
	project.Result = compiler.Compile(files, opts)
	if project.Result.Diagnostics.HasErrors() {
		return simulator.Started{}, slices.DeleteFunc(slices.Clone(project.Result.Diagnostics), func(d plxerr.Diagnostic) bool {
			return d.Severity != plxerr.SeverityError
		}), nil
	}
	started, err := s.sessions.Start(ctx, ownerOf(p), project, r.Dial)
	return started, nil, err //nolint:wrapcheck // a domain error
}

// read authorises the principal on the environment, puts its key into the
// project and returns the files to compile and how.
func (s *Service) read(ctx context.Context, p auth.Principal, r Request, project *simulator.Project) (files fstest.MapFS, opts compiler.Options, err error) {
	env, err := storage.UUID(r.EnvironmentID)
	if err != nil {
		return nil, opts, plxerr.New(plxerr.InvalidFormat, "the environment identifier is not valid")
	}
	err = s.o.DB.InTx(ctx, storage.Tenant{OrganizationID: p.OrganizationID, UserID: p.UserID}, func(ctx context.Context, tx pgx.Tx) error {
		row, err := dbgen.New(tx).GetEnvironment(ctx, env)
		if errors.Is(err, pgx.ErrNoRows) || (err == nil && storage.ID(row.AppID) != r.AppID) {
			return plxerr.New(plxerr.ResourceNotFound, "no such environment")
		}
		if err != nil {
			return fmt.Errorf("preview: find the environment: %w", err)
		}
		if err := p.AuthorizeEnvironment(auth.USSDSimulate, r.AppID, row.Key); err != nil {
			return fmt.Errorf("preview: %w", err)
		}
		project.Environment = row.Key
		if opts, err = s.o.Releases.CompileOptions(ctx, tx, p.OrganizationID, r.AppID, r.EnvironmentID); err != nil {
			return fmt.Errorf("preview: compiler options: %w", err)
		}
		if r.Sequence > 0 {
			files, err = s.o.Releases.ReleaseFiles(ctx, tx, r.AppID, r.Sequence)
		} else {
			files, err = s.o.Drafts.DraftFiles(ctx, tx, r.AppID)
		}
		if err != nil {
			return fmt.Errorf("preview: read the app: %w", err)
		}
		return nil
	})
	// The simulator runs no function, so that no module is linked.
	opts.Mode, opts.ValidateOnly = compiler.Development, true
	return files, opts, err //nolint:wrapcheck // wrapped above
}

// Step answers the last screen of the principal's session. The permission is
// checked again: it may have been taken away meanwhile.
func (s *Service) Step(ctx context.Context, p auth.Principal, id, reply string) (simulator.Screen, time.Time, error) {
	if err := authorizeAnywhere(p); err != nil {
		return simulator.Screen{}, time.Time{}, err
	}
	project, err := s.sessions.Project(ownerOf(p), id)
	if err != nil {
		return simulator.Screen{}, time.Time{}, err //nolint:wrapcheck // a domain error
	}
	if err := p.AuthorizeEnvironment(auth.USSDSimulate, project.ID, project.Environment); err != nil {
		return simulator.Screen{}, time.Time{}, fmt.Errorf("preview: %w", err)
	}
	return s.sessions.Step(ctx, ownerOf(p), id, reply) //nolint:wrapcheck // a domain error
}

// End hangs up the principal's session.
func (s *Service) End(p auth.Principal, id string) error {
	if err := authorizeAnywhere(p); err != nil {
		return err
	}
	s.sessions.End(ownerOf(p), id)
	return nil
}

// authorizeAnywhere is the first check of a call that names a session: the
// permission somewhere in the organisation. It comes before the session is
// looked for, so that its answer tells nobody else that there is one.
func authorizeAnywhere(p auth.Principal) error {
	held := p.Holds(auth.USSDSimulate)
	for _, perms := range p.AppPermissions {
		held = held || slices.Contains(perms, auth.USSDSimulate)
	}
	for _, perms := range p.EnvPermissions {
		held = held || slices.Contains(perms, auth.USSDSimulate)
	}
	if held && p.OrganizationID != "" {
		return nil
	}
	return p.Authorize(auth.USSDSimulate) //nolint:wrapcheck // the refusal
}

// ownerOf names the person behind a principal in an organisation, also when
// they act through an access token.
func ownerOf(p auth.Principal) string {
	if p.UserID != "" {
		return p.OrganizationID + "/" + p.UserID
	}
	return p.OrganizationID + "/" + p.Kind + ":" + p.ID
}
