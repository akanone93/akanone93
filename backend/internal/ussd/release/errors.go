// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package release

import (
	"errors"
	"fmt"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
	"github.com/nightCode42/plux3/backend/internal/updatemeta"
)

// errUnverified is matched by every refusal of something the api role gave:
// what it gave is not what was signed.
var errUnverified = errors.New("release: not verified")

// unverified refuses what does not match its signature or hash. The text says
// what was wrong and never repeats a received value.
func unverified(format string, args ...any) error {
	return fmt.Errorf("%w: %s", errUnverified, fmt.Sprintf(format, args...))
}

// isUnverified reports whether an error means that something was given that
// is not genuine, or is older than what was seen before.
func isUnverified(err error) bool {
	for _, target := range []error{
		errUnverified, updatemeta.ErrFormat, updatemeta.ErrThreshold, updatemeta.ErrRollback, updatemeta.ErrMismatch,
		updatemeta.ErrDevelopmentKey,
		// A key that was wrapped for somebody else, or altered.
		plxerr.Sentinel(plxerr.ConfidentialKeyUnavailable),
	} {
		if errors.Is(err, target) {
			return true
		}
	}
	return false
}

// unavailable is the error of a caller who gets no release. The verified state
// is missing or has expired (PLX-4501), which passes when the api role answers
// again, or what the api role gives is not genuine (PLX-4502).
func unavailable(cause error, what string) error {
	if code, _ := plxerr.CodeOf(cause); code == plxerr.TextSessionStateUnavailable || code == plxerr.TextReleaseUnavailable {
		return cause
	}
	if isUnverified(cause) {
		return plxerr.Wrap(plxerr.TextReleaseUnavailable, cause, "%s", what)
	}
	return plxerr.Wrap(plxerr.TextSessionStateUnavailable, cause, "%s", what)
}
