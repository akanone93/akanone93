// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package registry

import (
	"context"
	"encoding/json"
	"fmt"
	"io/fs"
	"strings"

	"github.com/jackc/pgx/v5"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/schema"
)

// maxGuardDepth is how deep a document is searched. A document of the project
// nests less, and the search must end on one that does not.
const maxGuardDepth = 64

// guardsOf lists what a session's level of assurance can keep it out of in a
// project, by identifier: whatever asks for a level, such as a page, a data
// source or a function grant; every function, because the environment's
// setting gives one a level when it names none; and the guards of routes. A
// draft that cannot be read has none, as its author is still working on it.
func guardsOf(files fs.FS) (map[string]bool, error) {
	out := map[string]bool{}
	err := fs.WalkDir(files, ".", func(path string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() || !strings.HasSuffix(path, ".json") {
			return err //nolint:wrapcheck // wrapped below
		}
		data, err := fs.ReadFile(files, path)
		if err != nil {
			return err //nolint:wrapcheck // wrapped below
		}
		var doc any
		if json.Unmarshal(data, &doc) == nil {
			collectGuards(doc, out, maxGuardDepth)
		}
		return nil
	})
	if err != nil {
		return nil, fmt.Errorf("registry: read the app's project: %w", err)
	}
	return out, nil
}

// collectGuards adds the guards of a value and of what is in it.
func collectGuards(v any, out map[string]bool, depth int) {
	if depth == 0 {
		return
	}
	switch v := v.(type) {
	case []any:
		for _, x := range v {
			collectGuards(x, out, depth-1)
		}
	case map[string]any:
		id, _ := v["id"].(string)
		if id != "" && (v["kind"] == string(schema.KindFunction) || asksForMore(v)) {
			out[id] = true
		}
		collectRouteGuards(v, out)
		for _, x := range v {
			collectGuards(x, out, depth-1)
		}
	}
}

// collectRouteGuards adds the graphs that guard the route of a page.
func collectRouteGuards(page map[string]any, out map[string]bool) {
	options, _ := page["routeOptions"].(map[string]any)
	list, _ := options["guards"].([]any)
	for _, x := range list {
		guard, _ := x.(map[string]any)
		if graph, _ := guard["$graph"].(string); graph != "" {
			out[graph] = true
		}
	}
}

// asksForMore reports whether an object names a level of assurance above the
// one a session without a device has. A page names it in its security flags.
func asksForMore(v map[string]any) bool {
	level := func(v map[string]any, name string) bool {
		s, ok := v[name].(string)
		return ok && s != "" && s != string(schema.AssuranceLevelAL0)
	}
	security, _ := v["security"].(map[string]any)
	return level(v, "requiresAssurance") || level(v, "assurance") || level(security, "requiresAssurance")
}

// checkGuards refuses a guard the app does not have: an exception for one
// would look as if it covered something.
func (s *Service) checkGuards(ctx context.Context, tx pgx.Tx, app string, guards []string) error {
	if len(guards) == 0 {
		return nil
	}
	files, err := s.draft(ctx, tx, app)
	if err != nil {
		return err
	}
	have, err := guardsOf(files)
	if err != nil {
		return err
	}
	for _, g := range guards {
		if !have[g] {
			return plxerr.New(plxerr.ResourceNotFound, "guard %s is no page, data source, function or route guard of the app that asks for a level of assurance", g)
		}
	}
	return nil
}

// checkFunction refuses a function the app does not have or that runs on a
// device: a delegate is called by the server.
func (s *Service) checkFunction(ctx context.Context, tx pgx.Tx, app, name string) error {
	files, err := s.draft(ctx, tx, app)
	if err != nil {
		return err
	}
	paths, err := fs.Glob(files, "functions/*/function.json")
	if err != nil {
		return fmt.Errorf("registry: list the functions: %w", err)
	}
	for _, path := range paths {
		var f struct {
			Name      string           `json:"name"`
			Placement schema.Placement `json:"placement"`
		}
		data, err := fs.ReadFile(files, path)
		if err != nil || json.Unmarshal(data, &f) != nil || f.Name != name {
			continue
		}
		if f.Placement != schema.PlacementServer {
			return plxerr.New(plxerr.PreconditionFailed, "the function runs on the device, and a delegate is called by the server")
		}
		return nil
	}
	return plxerr.New(plxerr.ResourceNotFound, "the app has no function with this name")
}
