// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package render

import (
	"bytes"
	"encoding/json"
	"flag"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/schema/registry"
	"github.com/nightCode42/plux3/backend/internal/textchan"
	"github.com/nightCode42/plux3/backend/internal/textrt/screen"
)

var update = flag.Bool("update", false, "rewrite the parts of the render vectors")

func ussd(t testing.TB) *Channel {
	t.Helper()
	ch, ok := registry.LookupChannel(registry.ChannelUSSD)
	if !ok {
		t.Fatal("the USSD channel is not registered")
	}
	return New(ch)
}

func budget(gsm, ucs, items int) textchan.Budget {
	return textchan.Budget{Chars: map[string]int{encodingGSM: gsm, encodingUCS: ucs}, Items: items}
}

type vectorScreen struct {
	Title string `json:"title,omitempty"`
	Error string `json:"error,omitempty"`
	Body  []struct {
		Kind string `json:"kind"`
		Text string `json:"text"`
	} `json:"body,omitempty"`
	Prompt *struct {
		Kind     string `json:"kind"`
		Label    string `json:"label,omitempty"`
		Input    string `json:"input,omitempty"`
		Hint     string `json:"hint,omitempty"`
		Optional bool   `json:"optional,omitempty"`
		Choices  []struct {
			Label    string `json:"label"`
			Selected bool   `json:"selected,omitempty"`
		} `json:"choices,omitempty"`
	} `json:"prompt,omitempty"`
	Locale  string            `json:"locale,omitempty"`
	CanBack bool              `json:"canBack,omitempty"`
	CanHome bool              `json:"canHome,omitempty"`
	End     bool              `json:"end,omitempty"`
	Labels  map[string]string `json:"labels,omitempty"`
}

func (v vectorScreen) screen() screen.Screen {
	s := screen.Screen{
		Title: v.Title, Error: v.Error, Locale: v.Locale, CanBack: v.CanBack,
		CanHome: v.CanHome, End: v.End, Labels: v.Labels,
	}
	blocks := map[string]screen.BlockKind{
		"text": screen.BlockText, "heading": screen.BlockHeading,
		"item": screen.BlockItem, "notice": screen.BlockNotice,
	}
	for _, b := range v.Body {
		s.Body = append(s.Body, screen.Block{Kind: blocks[b.Kind], Text: b.Text})
	}
	if p := v.Prompt; p != nil {
		kinds := map[string]screen.PromptKind{
			"choice": screen.PromptChoice, "input": screen.PromptInput, "secret": screen.PromptSecret,
		}
		s.Prompt = &screen.Prompt{Kind: kinds[p.Kind], Label: p.Label, Input: p.Input, Hint: p.Hint, Optional: p.Optional}
		for _, c := range p.Choices {
			s.Prompt.Choices = append(s.Prompt.Choices, screen.Choice{Label: c.Label, Selected: c.Selected})
		}
	}
	return s
}

type vectorPart struct {
	Body     string `json:"body"`
	Encoding string `json:"encoding"`
	End      bool   `json:"end,omitempty"`
}

type vectorExpect struct {
	Reply   string `json:"reply,omitempty"`
	Index   int    `json:"index,omitempty"`
	Text    string `json:"text,omitempty"`
	Part    int    `json:"part"`
	Invalid bool   `json:"invalid,omitempty"`
}

type vector struct {
	Description string       `json:"description"`
	Screen      vectorScreen `json:"screen"`
	Budget      struct {
		GSM   int `json:"gsm7"`
		UCS   int `json:"ucs2"`
		Items int `json:"items"`
	} `json:"budget"`
	Parts   []vectorPart `json:"parts"`
	Replies []struct {
		Part   int          `json:"part"`
		Sent   string       `json:"sent"`
		Expect vectorExpect `json:"expect"`
	} `json:"replies"`
}

func renderAll(t testing.TB, c *Channel, s screen.Screen, b textchan.Budget) []textchan.Text {
	t.Helper()
	var out []textchan.Text
	for part := 0; ; part++ {
		text, err := c.Render(s, part, b)
		if err != nil {
			t.Fatalf("Render part %d: %v", part, err)
		}
		out = append(out, text)
		if !text.More {
			return out
		}
	}
}

// Verifies: USSD-015, USSD-016, CHN-003.
func TestRenderVectors_USSD_016(t *testing.T) {
	t.Parallel()
	files, err := filepath.Glob("../../../../schema/testdata/ussd/render/*.json")
	if err != nil || len(files) == 0 {
		t.Fatalf("no vectors: %v", err)
	}
	for _, file := range files {
		t.Run(strings.TrimSuffix(filepath.Base(file), ".json"), func(t *testing.T) {
			t.Parallel()
			raw, err := os.ReadFile(file)
			if err != nil {
				t.Fatal(err)
			}
			var v vector
			if err := json.Unmarshal(raw, &v); err != nil {
				t.Fatal(err)
			}
			c, s, b := ussd(t), v.Screen.screen(), budget(v.Budget.GSM, v.Budget.UCS, v.Budget.Items)
			var parts []vectorPart
			for _, text := range renderAll(t, c, s, b) {
				parts = append(parts, vectorPart{Body: text.Body, Encoding: text.Encoding, End: text.End})
			}
			if *update {
				v.Parts = parts
				var out bytes.Buffer
				enc := json.NewEncoder(&out)
				enc.SetEscapeHTML(false)
				enc.SetIndent("", "  ")
				if err := enc.Encode(v); err != nil {
					t.Fatal(err)
				}
				if err := os.WriteFile(file, out.Bytes(), 0o600); err != nil {
					t.Fatal(err)
				}
			}
			if !reflect.DeepEqual(parts, v.Parts) {
				t.Errorf("parts = %+v, want %+v", parts, v.Parts)
			}
			for i, r := range v.Replies {
				in := c.Parse(s, r.Part, b, r.Sent)
				got := vectorExpect{Part: in.Part, Invalid: in.Invalid}
				if in.Reply != nil {
					got.Reply, got.Index, got.Text = in.Reply.String(), in.Reply.Index, in.Reply.Text
				}
				if got != r.Expect {
					t.Errorf("reply %d = %+v, want %+v", i, got, r.Expect)
				}
			}
		})
	}
}
