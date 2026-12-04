// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package studiolink builds the paths of Studio's pages that the server puts
// in notifications and compliance evidence, so every link names the
// organisation and reaches a page Studio has. The examples in
// schema/testdata/studio-links/links.json are checked against these functions
// here and against Studio's router in Studio's tests.
package studiolink

import (
	"net/url"
	"strconv"
)

// ApprovalRequest is the page where an approver reviews and decides a request.
func ApprovalRequest(org, request string) string {
	return organisation(org) + "/approvals/" + url.PathEscape(request)
}

// BreakGlass is the organisation's list of break-glass invocations, where each
// one's review is recorded.
func BreakGlass(org string) string {
	return organisation(org) + "/approvals/break-glass"
}

// Release is one release of an app, with its rollout controls, as seen in an
// environment when one is named.
func Release(org, app string, sequence int64, environment string) string {
	path := organisation(org) + "/apps/" + url.PathEscape(app) + "/releases/" + strconv.FormatInt(sequence, 10)
	if environment == "" {
		return path
	}
	return path + "?" + url.Values{"env": {environment}}.Encode()
}

// Function is one function of an app.
func Function(org, app, name string) string {
	return organisation(org) + "/apps/" + url.PathEscape(app) + "/functions/" + url.PathEscape(name)
}

func organisation(org string) string { return "/o/" + url.PathEscape(org) }
