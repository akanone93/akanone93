// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"encoding/json"
	"fmt"
	"testing/fstest"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/approval"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/ussd/simulator"
)

// channelsReport is the kind of the report with what a release changes on
// the text channels: a list of simulator.ChannelDiff.
const channelsReport = "channels"

// ReleaseFiles reads the sources of a release as one file set in the Git
// layout, for a preview of it (STU-135).
func (s *Service) ReleaseFiles(ctx context.Context, tx pgx.Tx, appID string, sequence int64) (fstest.MapFS, error) {
	_, versions, err := s.releaseRow(ctx, dbgen.New(tx), appID, sequence)
	if err != nil {
		return nil, err
	}
	return s.o.Documents.SourceFiles(ctx, tx, appID, sourcesOf(versions)) //nolint:wrapcheck // a domain error
}

// channelReports lists the screens a person reaches on each enabled text
// channel, those of the release a channel of devices holds now, whose
// sequence is before, beside those of the versions under review (CHN-029).
// There is no report for an app that is on no text channel in either. What
// cannot be shown is a problem in the report and never stops a review.
func (s *Service) channelReports(ctx context.Context, tx pgx.Tx, organizationID, appID string, env dbgen.Environment, before int64, after []dbgen.PluginVersion) ([]approval.Report, error) {
	var was fstest.MapFS
	if before > 0 {
		files, err := s.ReleaseFiles(ctx, tx, appID, before)
		if err != nil {
			return nil, err
		}
		was = files
	}
	is, err := s.o.Documents.SourceFiles(ctx, tx, appID, sourcesOf(after))
	if err != nil {
		return nil, err //nolint:wrapcheck // a domain error
	}
	if !onTextChannel(was) && !onTextChannel(is) {
		return nil, nil
	}
	opts, err := s.compileOptions(ctx, tx, organizationID, appID, storage.ID(env.ID), "")
	if err != nil {
		return nil, err
	}
	diff, ok, err := compareChannel(ctx, was, is, env.Key, opts)
	if err != nil {
		return nil, err
	}
	if !ok {
		return nil, nil
	}
	content, err := json.Marshal([]simulator.ChannelDiff{diff})
	if err != nil {
		return nil, fmt.Errorf("release: encode the screens: %w", err)
	}
	return []approval.Report{{Kind: channelsReport, Content: content}}, nil
}

// compareChannel compiles both versions as previews and compares their
// screens; ok is false when neither has any.
func compareChannel(ctx context.Context, was, is fstest.MapFS, environment string, opts compiler.Options) (diff simulator.ChannelDiff, ok bool, err error) {
	opts.Mode, opts.ValidateOnly = compiler.Development, true
	profile, err := simulator.ProfileOf("")
	if err != nil {
		return diff, false, fmt.Errorf("release: %w", err)
	}
	var sides [2]*simulator.Project
	for i, files := range []fstest.MapFS{was, is} {
		if !onTextChannel(files) {
			continue
		}
		res := compiler.Compile(files, opts)
		for _, d := range res.Diagnostics {
			if d.Severity == plxerr.SeverityError {
				return problem(d.Code), true, nil
			}
		}
		sides[i] = &simulator.Project{Result: res, Environment: environment, Profile: profile, Limits: opts.Limits}
	}
	diff, ok, err = simulator.Compare(ctx, sides[0], sides[1])
	if err == nil {
		return diff, ok, nil
	}
	if ctx.Err() != nil {
		return diff, false, err //nolint:wrapcheck // the caller gave up
	}
	code, coded := plxerr.CodeOf(err)
	if !coded {
		code = plxerr.TextReleaseUnavailable
	}
	return problem(code), true, nil
}

func problem(code plxerr.Code) simulator.ChannelDiff {
	return simulator.ChannelDiff{Channel: registry.ChannelUSSD, Pages: []simulator.PageDiff{}, Problem: code.String()}
}

// onTextChannel reports whether an app's document names a text channel,
// which saves the compilation of the many apps that are on none.
func onTextChannel(files fstest.MapFS) bool {
	app, ok := files["app.json"]
	if !ok {
		return false
	}
	var doc struct {
		Channels map[string]json.RawMessage `json:"channels"`
	}
	return json.Unmarshal(app.Data, &doc) == nil && len(doc.Channels) > 0
}
