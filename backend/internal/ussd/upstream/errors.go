// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package upstream

import (
	"context"
	"errors"
	"fmt"

	"connectrpc.com/connect"
	"google.golang.org/genproto/googleapis/rpc/errdetails"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// failure turns the error of a call into one the text runtime understands: the
// code the gateway gave, the end of the context, or an error without a code for
// a role that did not answer. The text the other role sent is left out: a
// session's error can end up on a screen or in telemetry.
func failure(ctx context.Context, err error) error {
	if end := ctx.Err(); end != nil {
		return fmt.Errorf("upstream: the call was ended: %w", end)
	}
	var ce *connect.Error
	if !errors.As(err, &ce) {
		return errors.New("upstream: the call failed before it was answered")
	}
	if code, ok := codeOf(ce); ok {
		title := "the call was refused"
		if d, found := plxerr.Lookup(code); found {
			title = d.Title
		}
		return plxerr.New(code, "%s", title)
	}
	switch ce.Code() {
	case connect.CodeDeadlineExceeded:
		return fmt.Errorf("upstream: the call was ended: %w", context.DeadlineExceeded)
	case connect.CodeCanceled:
		return fmt.Errorf("upstream: the call was ended: %w", context.Canceled)
	default:
		return fmt.Errorf("upstream: the role gave no answer: %s", ce.Code())
	}
}

// codeOf reads the Plux code of an error from its google.rpc.ErrorInfo.
func codeOf(ce *connect.Error) (plxerr.Code, bool) {
	for _, d := range ce.Details() {
		v, err := d.Value()
		if err != nil {
			continue
		}
		info, ok := v.(*errdetails.ErrorInfo)
		if !ok {
			continue
		}
		if code, err := plxerr.ParseCode(info.GetMetadata()["code"]); err == nil {
			return code, true
		}
	}
	return 0, false
}
