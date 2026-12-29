// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package profile

import (
	"bytes"
	"os"
	"path/filepath"
	"testing"
	"testing/fstest"
)

// The embedded copies are the profiles of schema/ussd/profiles, and each
// operator's connection has one.
//
// Verifies: USSD-003.
func TestLoad_USSD_003(t *testing.T) {
	t.Parallel()
	all, err := Load()
	if err != nil {
		t.Fatal(err)
	}
	const source = "../../../../../schema/ussd/profiles"
	entries, err := filepath.Glob(source + "/*.json")
	if err != nil || len(entries) != len(all) {
		t.Fatalf("%d sources, %d embedded: %v", len(entries), len(all), err)
	}
	for _, path := range entries {
		want, _ := os.ReadFile(path)
		got, err := files.ReadFile("profiles/" + filepath.Base(path))
		if err != nil || !bytes.Equal(got, want) {
			t.Errorf("%s differs from its source; run make gen", filepath.Base(path))
		}
	}
	for _, id := range []string{"simulator", "africastalking", "http-generic", "ethio-telecom-http", "safaricom-et-http"} {
		if _, err := Lookup(id); err != nil {
			t.Errorf("%s: %v", id, err)
		}
	}
	if _, err := Lookup("nobody"); err == nil {
		t.Error("an unknown profile was found")
	}
}

func TestLoad_strict(t *testing.T) {
	t.Parallel()
	for name, data := range map[string]string{
		"unknown key": `{"id":"a","colour":"red"}`,
		"trailing":    `{"id":"a"} {}`,
		"not json":    `{`,
		"other id":    `{"id":"b"}`,
	} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			if _, err := load(fstest.MapFS{"profiles/a.json": {Data: []byte(data)}}); err == nil {
				t.Error("accepted")
			}
		})
	}
}

func TestValidate(t *testing.T) {
	t.Parallel()
	p := Profile{ID: "p", Fields: []Field{
		{Name: "host", Type: TypeString, Required: true},
		{Name: "n", Type: TypeInteger},
		{Name: "b", Type: TypeBoolean},
		{Name: "d", Type: TypeDuration},
		{Name: "key", Type: TypeSecret},
	}}
	cases := map[string]struct {
		values, secrets map[string]string
		ok              bool
	}{
		"all":                   {map[string]string{"host": "h", "n": "3", "b": "true", "d": "2s"}, map[string]string{"key": "k"}, true},
		"empty optional":        {map[string]string{"host": "h", "n": ""}, nil, true},
		"missing":               {nil, nil, false},
		"unknown":               {map[string]string{"host": "h", "x": "1"}, nil, false},
		"secret in values":      {map[string]string{"host": "h", "key": "k"}, nil, false},
		"value among secrets":   {map[string]string{"host": "h"}, map[string]string{"n": "1"}, false},
		"not an integer":        {map[string]string{"host": "h", "n": "x"}, nil, false},
		"not a boolean":         {map[string]string{"host": "h", "b": "yes"}, nil, false},
		"not a duration":        {map[string]string{"host": "h", "d": "2"}, nil, false},
		"a negative is no time": {map[string]string{"host": "h", "d": "-1s"}, nil, false},
	}
	for name, c := range cases {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			if err := Validate(p, c.values, c.secrets); (err == nil) != c.ok {
				t.Errorf("got %v", err)
			}
		})
	}
}

func TestMapping(t *testing.T) {
	t.Parallel()
	p, err := Lookup("http-generic")
	if err != nil {
		t.Fatal(err)
	}
	m, err := p.Mapping(map[string]string{"sessionField": "sid"})
	if err != nil || m.Request.Session != "sid" || m.Request.Format != "json" || m.Reply.EndValue != "end" || m.Events.Flag != "" {
		t.Fatalf("%+v %v", m, err)
	}
	if p.HTTP.Request.Session != "${sessionField}" {
		t.Error("the profile was changed")
	}
	if _, err := (Profile{ID: "x"}).Mapping(nil); err == nil {
		t.Error("a profile without a mapping gave one")
	}
}
