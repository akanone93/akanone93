// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/bundle"
	"github.com/nightCode42/plux3/backend/internal/compiler"
	"github.com/nightCode42/plux3/backend/internal/confirm"
	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema/limits"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
	"github.com/nightCode42/plux3/backend/internal/textpack"
)

// The text pack of a release is made when the release is, from the very bytes of
// its app bundle, and signed by the worker with each environment's key when the
// release is (ADR-0146). The institution's own gateway takes no other words.

// textPackReport makes the pack of a compilation; nil for an app without words
// for the page of a secret.
func textPackReport(res *compiler.Result) (any, error) {
	if res.App == nil {
		return nil, nil
	}
	b, err := bundle.Read(res.App.Data, bundle.ReadOptions{Limits: limits.Defaults(), Supports: func(string) bool { return true }})
	if err != nil {
		return nil, err //nolint:wrapcheck // wrapped by the caller
	}
	pack, err := textpack.Of(b)
	if errors.Is(err, textpack.ErrNone) {
		return nil, nil
	}
	return pack, err //nolint:wrapcheck // wrapped by the caller
}

// packSignatureKind names the signature of a pack for an environment.
func packSignatureKind(environmentID string) string { return "text-pack-signature:" + environmentID }

// signTextPack signs the pack of a release for an environment, unless the key of
// the environment has signed it already.
func (s *Service) signTextPack(ctx context.Context, q *dbgen.Queries, env dbgen.Environment, rel dbgen.Release) error {
	pack, err := q.GetReleaseReport(ctx, dbgen.GetReleaseReportParams{ReleaseID: rel.ID, Kind: string(ReportTextPack)})
	if errors.Is(err, pgx.ErrNoRows) {
		return nil
	}
	if err != nil {
		return failure(err, "text pack")
	}
	sigs, err := s.SignDocument(ctx, q, env, confirm.SignedPack(pack))
	if err != nil {
		return err
	}
	content, err := json.Marshal(sigs[0])
	if err != nil {
		return fmt.Errorf("release: %w", err)
	}
	if err := q.PutReleaseReport(ctx, dbgen.PutReleaseReportParams{
		ReleaseID: rel.ID, Kind: packSignatureKind(storage.ID(env.ID)), OrganizationID: rel.OrganizationID, Content: content,
	}); err != nil {
		return failure(err, "signature of the text pack")
	}
	return nil
}

// TextPack returns the text pack of a release with the signature of an
// environment the release was signed for.
func (s *Service) TextPack(ctx context.Context, p auth.Principal, appID string, sequence int64, environmentID string) (pack, signature []byte, err error) {
	if err := authorize(p, auth.PluginRead, appID); err != nil {
		return nil, nil, err
	}
	if environmentID == "" {
		return nil, nil, plxerr.New(plxerr.InvalidFormat, "the environment whose key signed the text pack is required")
	}
	err = s.inOrg(ctx, p, func(ctx context.Context, tx pgx.Tx) error {
		q := dbgen.New(tx)
		row, _, err := s.releaseRow(ctx, q, appID, sequence)
		if err != nil {
			return err
		}
		read := func(kind, what string) (out []byte) {
			if err == nil {
				out, err = q.GetReleaseReport(ctx, dbgen.GetReleaseReportParams{ReleaseID: row.ID, Kind: kind})
				if err != nil {
					err = failure(err, what)
				}
			}
			return out
		}
		pack = read(string(ReportTextPack), "text pack")
		signature = read(packSignatureKind(environmentID), "signature of the text pack for this environment")
		return err
	})
	if err != nil {
		return nil, nil, err
	}
	return pack, signature, nil
}
