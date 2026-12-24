// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import "testing"

// Verifies: CHN-001.
// One project compiled once gives one bundle per plugin, which holds both the
// pages a device draws and what a text channel needs; there is no bundle of a
// channel.
func TestOneCompilationServesBothChannels_CHN_001(t *testing.T) {
	t.Parallel()
	res := compileOK(t, channelProject(t, true, true))
	read := readAll(t, res)
	if len(res.Plugins) != 1 || len(read) != 2 {
		t.Fatalf("%d plugin bundles", len(res.Plugins))
	}
	meta := metaOf(t, read[1])
	if meta.PagesLength() == 0 || meta.ChannelsLength() != 1 {
		t.Errorf("device pages %d, channel settings %d", meta.PagesLength(), meta.ChannelsLength())
	}
	if pg := homePage(t, read[1]); pg.NodesLength() == 0 {
		t.Error("the device page is empty")
	}
}
