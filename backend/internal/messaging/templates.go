// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package messaging

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"path"
	"slices"
	"strings"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/auth"
	"github.com/nightCode42/plux3/backend/internal/schema"
	"github.com/nightCode42/plux3/backend/internal/storage"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// Template is a template of an environment's live release, for Studio.
type Template struct {
	Plugin, Key, Description string
	// Texts are the message by language, as it was written.
	Texts   map[string]string
	Params  []string
	Enabled bool
}

// ListTemplates returns the templates of the newest release a channel of the
// environment serves, by plugin and key; none when it serves no release. It
// needs ussd.view.
func (s *Service) ListTemplates(ctx context.Context, p auth.Principal, app, environment string) ([]Template, error) {
	if s.o.Documents == nil {
		return nil, unavailable("this server reads no templates")
	}
	var out []Template
	err := s.inEnvironment(ctx, p, auth.USSDView, app, environment, func(ctx context.Context, tx pgx.Tx, e place) error {
		q := dbgen.New(tx)
		live, err := q.LiveSmsRelease(ctx, dbgen.LiveSmsReleaseParams{AppID: e.app, EnvironmentID: e.environment})
		if errors.Is(err, pgx.ErrNoRows) {
			return nil
		}
		if err != nil {
			return fmt.Errorf("messaging: find the live release: %w", err)
		}
		settings, err := q.GetSmsSettings(ctx, dbgen.GetSmsSettingsParams{AppID: e.app, EnvironmentID: e.environment})
		if err != nil && !errors.Is(err, pgx.ErrNoRows) {
			return fmt.Errorf("messaging: read the settings: %w", err)
		}
		versions, err := q.ListReleaseVersions(ctx, live.ID)
		if err != nil {
			return fmt.Errorf("messaging: list the plugins of the release: %w", err)
		}
		for _, v := range versions {
			if v.PluginKey == "" {
				continue
			}
			found, err := s.templatesIn(ctx, tx, app, v)
			if err != nil {
				return err
			}
			out = append(out, found...)
		}
		for i, t := range out {
			out[i].Enabled = !slices.Contains(settings.DisabledTemplates, templateName(t.Plugin, t.Key))
		}
		return nil
	})
	return out, err
}

// templatesIn reads the templates of a plugin version from the documents it
// was compiled from.
func (s *Service) templatesIn(ctx context.Context, tx pgx.Tx, app string, v dbgen.PluginVersion) ([]Template, error) {
	snapshots := make([]string, 0, len(v.Sources))
	for _, id := range v.Sources {
		snapshots = append(snapshots, storage.ID(id))
	}
	if len(snapshots) == 0 {
		snapshots = append(snapshots, storage.ID(v.SourceSnapshotID))
	}
	fsys, err := s.o.Documents.SourceFiles(ctx, tx, app, snapshots)
	if err != nil {
		return nil, fmt.Errorf("messaging: %w", err)
	}
	plugin, err := document[schema.PluginDocument](fsys, path.Join("plugins", v.PluginKey, "plugin.json"))
	if err != nil {
		return nil, err
	}
	if len(plugin.SmsTemplates) == 0 {
		return nil, nil
	}
	owner, err := document[schema.AppDocument](fsys, appFile)
	if err != nil {
		return nil, err
	}
	translations, err := translationsIn(fsys)
	if err != nil {
		return nil, err
	}
	var out []Template
	for _, t := range plugin.SmsTemplates {
		x := Template{Plugin: v.PluginKey, Key: t.Key, Description: t.Description, Texts: textsOf(t.Text, owner.DefaultLocale, translations)}
		for _, p := range t.Params {
			x.Params = append(x.Params, p.Name)
		}
		out = append(out, x)
	}
	slices.SortFunc(out, func(a, b Template) int { return strings.Compare(a.Key, b.Key) })
	return out, nil
}

// translationsIn reads the messages of every language.
func translationsIn(fsys fs.FS) ([]schema.TranslationsDocument, error) {
	var out []schema.TranslationsDocument
	err := fs.WalkDir(fsys, ".", func(name string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() || path.Ext(name) != ".json" || !slices.Contains(strings.Split(path.Dir(name), "/"), "translations") {
			return err
		}
		doc, err := document[schema.TranslationsDocument](fsys, name)
		if err != nil {
			return err
		}
		if doc.Kind == "translations" {
			out = append(out, doc)
		}
		return nil
	})
	if err != nil {
		return nil, fmt.Errorf("messaging: read the translations: %w", err)
	}
	return out, nil
}

// textsOf shows a template's text by language: its translations, or what is
// written in it for the app's own language.
func textsOf(raw json.RawMessage, language string, translations []schema.TranslationsDocument) map[string]string {
	var literal string
	if json.Unmarshal(raw, &literal) == nil {
		return map[string]string{language: literal}
	}
	var binding struct {
		Key        string `json:"$t"`
		Expression string `json:"$expr"`
	}
	if json.Unmarshal(raw, &binding) != nil {
		return nil
	}
	if binding.Key == "" {
		return map[string]string{language: binding.Expression}
	}
	out := map[string]string{}
	for _, doc := range translations {
		if text, ok := doc.Messages[binding.Key]; ok {
			out[doc.Locale] = text
		}
	}
	return out
}
