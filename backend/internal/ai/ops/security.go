// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops

import (
	"cmp"
	"fmt"
	"maps"
	"net/url"
	"reflect"
	"regexp"
	"slices"
	"strings"

	"github.com/nightCode42/plux3/backend/internal/schema"
)

// protected are the fields of the app document that decide how an app is
// protected and watched. A proposal never changes them (AI-042).
var protected = []string{"securityProfile", "security", "capabilities", "environments", "telemetry", "push", "nativeCatalogue"}

// Forbidden returns the first change a proposal must not hold. The editor
// refuses such an operation at once; this is the check on the result.
func Forbidden(changes []Change) (Change, bool) {
	for _, c := range changes {
		place, _ := schema.PlaceOf(c.File)
		field, _, _ := strings.Cut(strings.TrimPrefix(c.Path, "/"), "/")
		if place.Kind == schema.KindApp && slices.Contains(protected, field) {
			return c, true
		}
	}
	return Change{}, false
}

// mark says on each change why it is security-relevant (AI-042).
func mark(changes []Change, base *Project) {
	known := map[string]bool{}
	guards := map[string]bool{}
	for _, file := range base.Paths() {
		tree := base.docs[file].Tree
		eachString(tree, func(s string) { addHosts(known, s) })
		capabilities, _ := tree["capabilities"].(map[string]any)
		domains, _ := capabilities["networkDomains"].([]any)
		eachString(domains, func(s string) { known[s] = true })
		options, _ := tree["routeOptions"].(map[string]any)
		eachObject(options["guards"], func(guard map[string]any) {
			id, _ := guard["$graph"].(string)
			guards[id] = true
		})
	}
	for i := range changes {
		c := &changes[i]
		var reasons []string
		place, _ := schema.PlaceOf(c.File)
		if place.Kind == schema.KindPlugin {
			reasons = append(reasons, addedCapabilities(*c)...)
		}
		for _, host := range newHosts(*c, known) {
			reasons = append(reasons, "uses the network host "+host+", which the app does not use yet")
		}
		doc := base.docs[c.File]
		if strings.HasPrefix(c.Path, "/routeOptions/guards") || (doc != nil && guards[doc.ID()]) {
			reasons = append(reasons, "changes a guard, which decides who may open a page")
		}
		if c.Before != nil && !maps.Equal(levels(c.Before, c.Path), levels(c.After, c.Path)) {
			reasons = append(reasons, "changes how strongly a person must have signed in")
		}
		if lost := flags(c.Before, c.Path, "sensitive") - flags(c.After, c.Path, "sensitive"); lost > 0 {
			reasons = append(reasons, "removes the mark that keeps a value out of logs and storage")
		}
		if flags(c.Before, c.Path, "secure") > flags(c.After, c.Path, "secure") {
			reasons = append(reasons, "allows screenshots of a page that blocks them")
		}
		c.Security = reasons
	}
}

// addedCapabilities lists what a change adds to a plugin's capabilities.
func addedCapabilities(c Change) []string {
	field, ok := strings.CutPrefix(c.Path, "/capabilities/")
	if !ok {
		return nil
	}
	words := map[string]string{
		"networkDomains": "lets the plugin reach the network host %s", "functions": "lets the plugin call the function %s",
		"deviceApis": "lets the plugin use the device's %s", "nativeRoutes": "lets the plugin open the native screen %s",
	}
	format, known := words[field]
	if !known {
		format = "adds the capability %s"
	}
	before, _ := c.Before.([]any)
	after, _ := c.After.([]any)
	var out []string
	for _, item := range after {
		if slices.ContainsFunc(before, func(old any) bool { return reflect.DeepEqual(old, item) }) {
			continue
		}
		name := fmt.Sprint(item)
		if obj, ok := item.(map[string]any); ok {
			name = fmt.Sprint(cmp.Or(obj["id"], obj["name"], obj["key"]))
		}
		out = append(out, fmt.Sprintf(format, name))
	}
	return out
}

// absoluteURL matches the start of an absolute URL inside any text, such as
// a literal, a template or an expression.
var absoluteURL = regexp.MustCompile(`(?i)\b(?:https?|wss?)://[^\s/"'<>?#\\]+`)

// addHosts adds the hosts of the URLs in a text.
func addHosts(hosts map[string]bool, text string) {
	for _, match := range absoluteURL.FindAllString(text, -1) {
		host := match[strings.Index(match, "://")+3:]
		if u, err := url.Parse(match); err == nil && u.Hostname() != "" {
			host = u.Hostname()
		}
		hosts[strings.ToLower(host)] = true
	}
}

// newHosts lists the hosts a change uses that the app did not name before.
func newHosts(c Change, known map[string]bool) []string {
	hosts := map[string]bool{}
	eachString(c.After, func(s string) { addHosts(hosts, s) })
	return slices.DeleteFunc(sortedKeys(hosts), func(host string) bool { return covered(host, known) })
}

// covered reports whether a host is known, by itself or through a wildcard
// such as `*.example.com`.
func covered(host string, known map[string]bool) bool {
	if known[host] {
		return true
	}
	for i := strings.IndexByte(host, '.'); i >= 0; {
		if known["*"+host[i:]] {
			return true
		}
		next := strings.IndexByte(host[i+1:], '.')
		if next < 0 {
			break
		}
		i += next + 1
	}
	return false
}

// levels counts the assurance levels a value requires, by level.
func levels(v any, pointer string) map[string]int {
	out := map[string]int{}
	count := func(level any) {
		if s, ok := level.(string); ok {
			out[s]++
		}
	}
	if strings.HasSuffix(pointer, "/requiresAssurance") {
		count(v)
	}
	eachObject(v, func(obj map[string]any) { count(obj["requiresAssurance"]) })
	return out
}

// flags counts how often a value sets a field to true.
func flags(v any, pointer, field string) int {
	n := 0
	if strings.HasSuffix(pointer, "/"+field) && v == true {
		n++
	}
	eachObject(v, func(obj map[string]any) {
		if obj[field] == true {
			n++
		}
	})
	return n
}

// eachObject calls f for every object inside a value, itself included.
func eachObject(v any, f func(map[string]any)) {
	switch t := v.(type) {
	case map[string]any:
		f(t)
		for _, item := range t {
			eachObject(item, f)
		}
	case []any:
		for _, item := range t {
			eachObject(item, f)
		}
	}
}

// eachString calls f for every string inside a value.
func eachString(v any, f func(string)) {
	switch t := v.(type) {
	case string:
		f(t)
	case map[string]any:
		for _, item := range t {
			eachString(item, f)
		}
	case []any:
		for _, item := range t {
			eachString(item, f)
		}
	}
}
