// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package provider

import (
	"context"
	"encoding/base64"
	"encoding/json"
	"errors"
	"fmt"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// Profile is what a model was measured to do. Its zero value is a model of
// which nothing is known: nothing is assumed then.
type Profile struct {
	// Format is the firmest format the model followed; empty before a test.
	Format Format `json:"format,omitempty"`
	// Images is true when the model read a test image.
	Images bool `json:"images,omitempty"`
	// CompletionTokens is true when the model takes the output limit as
	// `max_completion_tokens` instead of `max_tokens`.
	CompletionTokens bool `json:"completionTokens,omitempty"`
	// NoStreamUsage is true when the server refuses to report usage in a
	// stream.
	NoStreamUsage bool `json:"noStreamUsage,omitempty"`
	// Reports is true when the provider reports the tokens it counted.
	Reports bool `json:"reports,omitempty"`
}

// probeTokens is the output limit of a test question. Models that think
// before they answer need far more than the few tokens of the answer.
const probeTokens = 2000

// probeText asks for an answer in the form every task uses, so that what is
// measured is what is needed.
const probeText = `Answer with one JSON object and nothing else: {"kind":"need","items":["Text"]}`

// probeImage is a red square of 8 by 8 pixels, as PNG.
const probeImage = "iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAIAAABLbSncAAAAEUlEQVR42mP4z8CAFTEMLQkAKP8/wc53yE8AAAAASUVORK5CYII="

// Probe measures a model with a few small calls (ADR-0017). It returns an
// error only when the model cannot be used at all: not reachable, the
// credential refused, or no format works.
func Probe(ctx context.Context, c *Client, model string, schema json.RawMessage) (Profile, error) {
	p, usage, err := settle(ctx, c, model)
	if err != nil {
		return Profile{}, err
	}
	p.Reports = !usage.Estimated
	for _, format := range []Format{FormatStrict, FormatSchema, FormatJSON, FormatText} {
		followed, err := follows(ctx, c, model, p, format, schema)
		if err != nil {
			return Profile{}, err
		}
		if followed {
			p.Format = format
			break
		}
	}
	if p.Format == "" {
		return Profile{}, plxerr.New(plxerr.AIModelAbilityMissing, "the model does not answer in JSON, not even when told to")
	}
	if p.Images, err = readsImages(ctx, c, model, p); err != nil {
		return Profile{}, err
	}
	return p, nil
}

// settle finds the spelling of the request the server takes.
func settle(ctx context.Context, c *Client, model string) (Profile, Usage, error) {
	var last error
	for _, spelling := range []Profile{{}, {CompletionTokens: true}, {NoStreamUsage: true}, {CompletionTokens: true, NoStreamUsage: true}} {
		out, err := c.Complete(ctx, Request{
			Model: model, MaxTokens: probeTokens, Profile: spelling,
			Messages: []Message{{Role: RoleUser, Text: "Answer with the word yes."}},
		}, nil)
		if err == nil {
			return spelling, out.Usage, nil
		}
		if !refusedForm(err) {
			return Profile{}, Usage{}, err
		}
		last = err
	}
	return Profile{}, Usage{}, last
}

// refusedForm reports whether an error means that the server does not take
// the form of the request, so that another form may work.
func refusedForm(err error) bool {
	return errors.Is(err, plxerr.Sentinel(plxerr.AIProviderAnswerInvalid))
}

// follows reports whether the model answers in a format.
func follows(ctx context.Context, c *Client, model string, p Profile, format Format, schema json.RawMessage) (bool, error) {
	out, err := c.Complete(ctx, Request{
		Model: model, Format: format, Schema: schema, MaxTokens: probeTokens, Profile: p,
		Messages: []Message{{Role: RoleUser, Text: probeText}},
	}, nil)
	switch {
	case err != nil && refusedForm(err):
		return false, nil
	case err != nil:
		return false, fmt.Errorf("provider.Probe: format %s: %w", format, err)
	}
	text := out.Text
	if format == FormatText {
		// Without any format a model may think aloud or add a code fence;
		// the reader of answers copes with both.
		start, end := strings.LastIndex(text, `{"kind`), strings.LastIndex(text, "}")
		if start < 0 || end < start {
			return false, nil
		}
		text = text[start : end+1]
	}
	var answer struct {
		Kind  string   `json:"kind"`
		Items []string `json:"items"`
	}
	return json.Unmarshal([]byte(text), &answer) == nil && answer.Kind == "need" && len(answer.Items) > 0, nil
}

// readsImages reports whether the model names the colour of an image.
func readsImages(ctx context.Context, c *Client, model string, p Profile) (bool, error) {
	data, err := base64.StdEncoding.DecodeString(probeImage)
	if err != nil {
		return false, fmt.Errorf("provider.Probe: %w", err)
	}
	out, err := c.Complete(ctx, Request{
		Model: model, MaxTokens: probeTokens, Profile: p,
		Messages: []Message{{
			Role: RoleUser, Text: "What colour is this square? Answer with one English word.",
			Images: []Image{{MediaType: "image/png", Data: data}},
		}},
	}, nil)
	var known *plxerr.Error
	switch {
	case err == nil:
		return strings.Contains(strings.ToLower(out.Text), "red"), nil
	case ctx.Err() != nil:
		return false, fmt.Errorf("provider.Probe: images: %w", err)
	case errors.As(err, &known):
		return false, nil // some servers fail with a 500 on an image they cannot read
	}
	return false, fmt.Errorf("provider.Probe: images: %w", err)
}
