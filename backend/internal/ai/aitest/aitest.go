// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package aitest holds what the tests of AI generation share: the sample
// projects, identifiers that repeat, and a model that gives prepared
// answers.
package aitest

import (
	"context"
	"fmt"
	"io/fs"
	"os"
	"path"
	"path/filepath"
	"runtime"
	"slices"
	"testing"

	"github.com/nightCode42/plux3/backend/internal/ai/provider"
)

// samples is the folder of the sample projects, from this file's.
const samples = "../../../../schema/testdata/documents"

// Sample reads a sample project: the files of a draft by their path.
func Sample(t testing.TB, name string) map[string][]byte {
	t.Helper()
	_, self, _, _ := runtime.Caller(0)
	fsys := os.DirFS(filepath.Join(filepath.Dir(self), samples, name))
	files := map[string][]byte{}
	err := fs.WalkDir(fsys, ".", func(file string, d fs.DirEntry, err error) error {
		if err == nil && !d.IsDir() && path.Ext(file) == ".json" {
			files[file], err = fs.ReadFile(fsys, file)
		}
		return err //nolint:wrapcheck // a test shows it as it is
	})
	if err != nil {
		t.Fatal(err)
	}
	return files
}

// IDs returns a source of identifiers that counts, so that a test gives the
// same result every time.
func IDs() func() (string, error) {
	n := 0
	return func() (string, error) {
		n++
		return fmt.Sprintf("0199e000-0000-7000-8000-%012x", n), nil
	}
}

// Model is a model that gives prepared answers and records what it was
// asked.
type Model struct {
	Answers []provider.Response
	// Errors holds the error an answer ends with, by its position.
	Errors map[int]error
	Asked  []provider.Request
}

// Say returns a model that gives these answers.
func Say(answers ...string) *Model {
	m := &Model{Errors: map[int]error{}}
	for _, a := range answers {
		m.Answers = append(m.Answers, provider.Response{Text: a, Usage: provider.Usage{InputTokens: 1000, OutputTokens: 10}})
	}
	return m
}

// pieceBytes is how much of an answer arrives at once.
const pieceBytes = 7

// Complete streams the next answer in small pieces.
func (m *Model) Complete(_ context.Context, req provider.Request, onText func(string)) (provider.Response, error) {
	req.Messages = slices.Clone(req.Messages)
	n := len(m.Asked)
	m.Asked = append(m.Asked, req)
	if n >= len(m.Answers) {
		return provider.Response{}, fmt.Errorf("the model was asked %d times, but only %d answers are prepared", n+1, len(m.Answers))
	}
	for text := m.Answers[n].Text; text != ""; {
		piece := text[:min(pieceBytes, len(text))]
		text = text[len(piece):]
		onText(piece)
	}
	return m.Answers[n], m.Errors[n]
}

// Last returns the last message the model was sent.
func (m *Model) Last() string {
	messages := m.Asked[len(m.Asked)-1].Messages
	return messages[len(messages)-1].Text
}
