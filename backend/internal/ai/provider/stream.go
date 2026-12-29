// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package provider

import (
	"bufio"
	"bytes"
	"encoding/json"
	"errors"
	"io"
	"mime"
	"net/http"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/plxerr"
)

// wireChunk is one event of a stream, or the whole answer of a server that
// does not stream.
type wireChunk struct {
	Choices []struct {
		Delta   wireText `json:"delta"`
		Message wireText `json:"message"`
		Finish  string   `json:"finish_reason"`
	} `json:"choices"`
	Usage *struct {
		Prompt     int `json:"prompt_tokens"`
		Completion int `json:"completion_tokens"`
		Details    struct {
			Cached int `json:"cached_tokens"`
		} `json:"prompt_tokens_details"`
		CacheHit int `json:"prompt_cache_hit_tokens"`
	} `json:"usage"`
	Error json.RawMessage `json:"error"`
}

// wireText is the text of an answer or a piece of it.
type wireText struct {
	Content string `json:"content"`
}

// errTooLarge ends an answer that is larger than allowed.
var errTooLarge = errors.New("the answer is larger than allowed")

// limited reads at most a number of bytes and then fails, so that a cut
// answer never looks finished.
type limited struct {
	r    io.Reader
	left int64
	// alive is called for everything that arrives.
	alive func()
	// failed is the error that ended the reading, other than the end.
	failed error
}

// Read implements io.Reader.
func (l *limited) Read(p []byte) (int, error) {
	n, err := l.r.Read(p)
	if n > 0 {
		l.alive()
	}
	if l.left -= int64(n); l.left < 0 {
		n, err = 0, errTooLarge
	}
	if err != nil && !errors.Is(err, io.EOF) {
		l.failed = err
	}
	return n, err //nolint:wrapcheck // io.EOF has to stay as it is
}

// read reads the answer, streamed or whole.
func read(resp *http.Response, limit int64, alive func(), onText func(string)) (Response, error) {
	body := &limited{r: resp.Body, left: limit, alive: alive}
	a := &answer{onText: onText}
	media, _, _ := mime.ParseMediaType(resp.Header.Get("Content-Type"))
	var err error
	if media == "text/event-stream" {
		err = a.stream(body)
	} else {
		var data []byte
		if data, err = io.ReadAll(body); err == nil {
			err = a.chunk(data)
		}
	}
	if body.failed != nil {
		err = body.failed // the last line is cut then, and says nothing
	}
	return a.response(), a.verdict(err)
}

// answer collects what arrives.
type answer struct {
	onText func(string)
	text   strings.Builder
	usage  Usage
	finish string
}

// maxEventBytes bounds one line of a stream.
const maxEventBytes = 4 << 20

// stream reads server-sent events up to `[DONE]` or the end.
func (a *answer) stream(r io.Reader) error {
	lines := bufio.NewScanner(r)
	lines.Buffer(nil, maxEventBytes)
	for lines.Scan() {
		data, ok := bytes.CutPrefix(lines.Bytes(), []byte("data:"))
		if !ok {
			continue // a comment, an event name or a blank line
		}
		data = bytes.TrimSpace(data)
		if string(data) == "[DONE]" {
			return nil
		}
		if err := a.chunk(data); err != nil {
			return err
		}
	}
	return lines.Err() //nolint:wrapcheck // verdict wraps it
}

// chunk takes one event.
func (a *answer) chunk(data []byte) error {
	var c wireChunk
	if err := json.Unmarshal(data, &c); err != nil {
		return plxerr.New(plxerr.AIProviderAnswerInvalid, "the provider's answer is not in the expected format")
	}
	if len(c.Error) > 0 && string(c.Error) != "null" {
		kind := errorKind(data)
		if kind == "" {
			kind = "no reason given"
		}
		return &failure{passing: true, err: plxerr.New(plxerr.AIProviderUnreachable, "the provider failed while answering (%s)", kind)}
	}
	if u := c.Usage; u != nil {
		a.usage = Usage{InputTokens: u.Prompt, OutputTokens: u.Completion, CachedTokens: max(u.Details.Cached, u.CacheHit)}
	}
	if len(c.Choices) == 0 {
		return nil
	}
	first := c.Choices[0]
	if text := first.Delta.Content + first.Message.Content; text != "" {
		a.text.WriteString(text)
		if a.onText != nil {
			a.onText(text)
		}
	}
	if first.Finish != "" {
		a.finish = first.Finish
	}
	return nil
}

// response returns what arrived.
func (a *answer) response() Response {
	return Response{Text: a.text.String(), Truncated: a.finish == "length", Usage: a.usage}
}

// verdict decides whether what arrived is an answer.
func (a *answer) verdict(err error) error {
	var known *plxerr.Error
	switch {
	case errors.As(err, &known):
		return err
	case errors.Is(err, errTooLarge), errors.Is(err, bufio.ErrTooLong):
		return plxerr.Wrap(plxerr.AIProviderAnswerInvalid, err, "the provider's answer is larger than allowed")
	case err != nil:
		return &failure{passing: true, err: plxerr.Wrap(plxerr.AIProviderUnreachable, err, "the connection to the provider broke")}
	case a.finish == "content_filter":
		return plxerr.New(plxerr.AIProviderAnswerInvalid, "the provider's content filter stopped the answer")
	case a.text.Len() == 0:
		return &failure{passing: true, err: plxerr.New(plxerr.AIProviderAnswerInvalid, "the provider sent an empty answer")}
	case a.finish == "":
		return &failure{passing: true, err: plxerr.New(plxerr.AIProviderUnreachable, "the provider ended the answer early")}
	}
	return nil
}
