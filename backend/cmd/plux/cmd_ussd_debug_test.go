// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package main

import (
	"context"
	"strings"
	"testing"

	"connectrpc.com/connect"

	"github.com/nightCode42/plux3/backend/internal/pluxv1"
)

func (f fakeUssd) GetUssdUsage(_ context.Context, r *connect.Request[pluxv1.GetUssdUsageRequest]) (*connect.Response[pluxv1.GetUssdUsageResponse], error) {
	f.record("usage %s %s", r.Msg.GetFrom(), r.Msg.GetTo())
	return connect.NewResponse(&pluxv1.GetUssdUsageResponse{Usage: []*pluxv1.UssdUsage{{Day: "2026-01-02", AppId: "a1", Sessions: 7, SmsSegments: 3}}}), nil
}

func (fakeUssd) ReadUssdDebugEvents(_ context.Context, r *connect.Request[pluxv1.ReadUssdDebugEventsRequest]) (*connect.Response[pluxv1.ReadUssdDebugEventsResponse], error) {
	res := &pluxv1.ReadUssdDebugEventsResponse{}
	if r.Msg.GetAfter() == 0 {
		res.Events = []*pluxv1.DevEvent{{Sequence: 1, DeviceId: "ussd:s", Payload: &pluxv1.DevEvent_Log{Log: &pluxv1.LogEvent{Message: "screen shown", NodePath: "bank:pay"}}}}
	}
	return connect.NewResponse(res), nil
}

// Verifies: CHN-030, CLI-013.
func TestUssdUsageAndDebugPrintWhatTheServerSends_CHN_030_CLI_013(t *testing.T) { //nolint:paralleltest // the environment is process-wide
	rig := newUssdRig(t)
	for _, c := range []struct {
		args []string
		want []string
	}{
		{[]string{"usage", "--from", "2026-01-01", "--to", "2026-01-31"}, []string{"2026-01-02\ta1", "\t7\t"}},
		{[]string{"debug", "--app", "a1", "--environment", "development", "--once"}, []string{"ussd:s", "screen shown"}},
	} {
		code, out, errOut := rig.run("", c.args...)
		if code != exitOK {
			t.Errorf("%s: %d %q", c.args[0], code, errOut)
		}
		for _, w := range c.want {
			if !strings.Contains(out, w) {
				t.Errorf("%s: %q is not in %q", c.args[0], w, out)
			}
		}
	}
}
