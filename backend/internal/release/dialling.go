// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"cmp"
	"context"
	"fmt"
	"regexp"
	"slices"
	"strconv"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/bundle/fbs"
	"github.com/nightCode42/plux3/backend/internal/storage/dbgen"
)

// SignedUssd says what a device dials to reach the app over USSD
// (USSD-036). Every string is only digits, stars and one closing hash.
type SignedUssd struct {
	// Dial reaches the app itself; it is absent when a code opens only
	// parts of it.
	Dial  string           `json:"dial,omitempty"`
	Pages []SignedDialPage `json:"pages"`
}

// SignedDialPage is the dial string of one plugin's entry page, or of one
// page by its route; the other member is empty.
type SignedDialPage struct {
	Plugin string `json:"plugin"`
	Page   string `json:"page"`
	Dial   string `json:"dial"`
}

// dialForm is what a dial string may be. Anything else could make a phone
// do something other than open a USSD session.
var dialForm = regexp.MustCompile(`^\*[0-9]+(\*[0-9]+)*#$`)

// The kinds of a stored route that matter here.
const routeSub = "sub"

// dialling returns the manifest's ussd member for an app's release in an
// environment, or nil when it has none. The app bundle is read only when a
// code leads to the app.
func (s *Service) dialling(ctx context.Context, q *dbgen.Queries, env dbgen.Environment, rel dbgen.Release, app dbgen.PluginVersion) (*SignedUssd, error) {
	rows, err := q.ListAppDialRoutes(ctx, dbgen.ListAppDialRoutesParams{AppID: env.AppID, EnvironmentID: env.ID})
	if err != nil {
		return nil, failure(err, "short code route")
	}
	if len(rows) == 0 {
		return nil, nil //nolint:nilnil // no code, no member
	}
	handoff, err := s.handsOff(ctx, rel, app)
	if err != nil || !handoff {
		return nil, err
	}
	return dialMember(rows)
}

// handsOff reports whether the app's bundle lets the app offer USSD.
func (s *Service) handsOff(ctx context.Context, rel dbgen.Release, app dbgen.PluginVersion) (bool, error) {
	meta, err := s.appMeta(ctx, rel, []dbgen.PluginVersion{app})
	if err != nil {
		return false, err
	}
	for i := range meta.ChannelsLength() {
		var settings fbs.ChannelSettings
		if meta.Channels(&settings, i) && settings.Channel() == fbs.TextChannelUssd {
			return settings.Handoff(), nil
		}
	}
	return false, nil
}

// dialTarget is what a sub-code opens; the zero one is the app itself.
type dialTarget struct{ plugin, page string }

// bestSubCodes returns the lowest sub-code of a code for each page, and
// whether the code alone opens the app.
func bestSubCodes(rows []dbgen.ListAppDialRoutesRow, code string) (best map[dialTarget]string, opensApp bool) {
	best = map[dialTarget]string{}
	for _, r := range rows {
		if r.Code != code {
			continue
		}
		if r.Kind != routeSub {
			opensApp = true
			continue
		}
		t := dialTarget{r.PluginKey, r.Route}
		if have, ok := best[t]; !ok || compareSubCodes(r.SubCode, have) < 0 {
			best[t] = r.SubCode
		}
	}
	return best, opensApp
}

// dialMember builds the member from the routes to one app. The lowest code
// wins; a page with several sub-codes takes the shortest, then the lowest.
func dialMember(rows []dbgen.ListAppDialRoutesRow) (*SignedUssd, error) {
	lowest := slices.MinFunc(rows, func(a, b dbgen.ListAppDialRoutesRow) int { return compareDigits(a.Code, b.Code) }).Code
	out := &SignedUssd{Pages: []SignedDialPage{}}
	best, opensApp := bestSubCodes(rows, lowest)
	dial := func(sub string) string {
		if sub == "" {
			return "*" + lowest + "#"
		}
		return "*" + lowest + "*" + sub + "#"
	}
	if opensApp {
		out.Dial = dial("")
	}
	for t, sub := range best {
		if t == (dialTarget{}) {
			if !opensApp {
				out.Dial = dial(sub)
			}
			continue
		}
		out.Pages = append(out.Pages, SignedDialPage{Plugin: t.plugin, Page: t.page, Dial: dial(sub)})
	}
	slices.SortFunc(out.Pages, func(a, b SignedDialPage) int {
		return cmp.Or(strings.Compare(a.Plugin, b.Plugin), strings.Compare(a.Page, b.Page))
	})
	for _, d := range append([]SignedDialPage{{Dial: out.Dial}}, out.Pages...) {
		if d.Dial != "" && !dialForm.MatchString(d.Dial) {
			// The string is not named: it is not what it should be.
			return nil, fmt.Errorf("release: a short code route does not make a dial string")
		}
	}
	return out, nil
}

// compareSubCodes orders sub-codes by levels, then digits, then value.
func compareSubCodes(a, b string) int {
	return cmp.Or(cmp.Compare(len(a), len(b)), strings.Compare(a, b))
}

// compareDigits orders short codes by their number.
func compareDigits(a, b string) int {
	x, _ := strconv.ParseUint(a, 10, 64)
	y, _ := strconv.ParseUint(b, 10, 64)
	return cmp.Or(cmp.Compare(x, y), strings.Compare(a, b))
}
