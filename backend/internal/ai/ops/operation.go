// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package ops

import (
	"encoding/json"
	"slices"
	"strings"
)

// Names of the operations (ADR-0017). There is none that deletes a page, a
// plugin or a function: that stays with a person (STU-070).
const (
	OpCreateDocument = "createDocument"
	OpInsertNode     = "insertNode"
	OpReplaceNode    = "replaceNode"
	OpMoveNode       = "moveNode"
	OpSetValue       = "setValue"
	OpUnsetValue     = "unsetValue"
	OpDeleteNode     = "deleteNode"
	OpUpsertEntry    = "upsertEntry"
	OpRemoveEntry    = "removeEntry"
)

// Operation is one edit a model asks for. Which fields are set depends on
// Op, as signatures says.
type Operation struct {
	Op string
	// Plugin is the key of the plugin a new document goes to; empty for a
	// component of the app.
	Plugin string
	// Document is a whole new document.
	Document map[string]any
	// Target names the entity to change; Parent the node that takes a
	// child, in Slot or, without one, among its children.
	Target, Parent, Slot string
	// Index is the position among siblings; nil is the end.
	Index *int
	// Node is a subtree.
	Node map[string]any
	// Path is a JSON Pointer inside the target.
	Path string
	// Value is what goes there.
	Value any
	// List is a named list of a document, Entry an entry of it and Name the
	// name of the entry to remove.
	List, Name string
	Entry      map[string]any
}

// signature is what an operation needs and may have besides `op`.
type signature struct {
	op                 string
	required, optional []string
}

// signatures is the contract of the operations. The JSON Schema in
// schema/ai/operations.schema.json says the same; a test keeps them equal.
var signatures = []signature{
	{OpCreateDocument, []string{"document"}, []string{"plugin"}},
	{OpInsertNode, []string{"parent", "node"}, []string{"slot", "index"}},
	{OpReplaceNode, []string{"target", "node"}, nil},
	{OpMoveNode, []string{"target", "parent"}, []string{"slot", "index"}},
	{OpSetValue, []string{"target", "path", "value"}, nil},
	{OpUnsetValue, []string{"target", "path"}, nil},
	{OpDeleteNode, []string{"target"}, nil},
	{OpUpsertEntry, []string{"target", "list", "entry"}, []string{"index"}},
	{OpRemoveEntry, []string{"target", "list", "name"}, nil},
}

// ParseOperation reads one operation of an answer. The error is worded for
// the model that wrote it.
func ParseOperation(v any) (Operation, error) {
	obj, ok := v.(map[string]any)
	if !ok {
		return Operation{}, refusef("an operation is an object, not %s", jsonType(v))
	}
	name, _ := obj["op"].(string)
	i := slices.IndexFunc(signatures, func(s signature) bool { return s.op == name })
	if i < 0 {
		known := make([]string, len(signatures))
		for i, s := range signatures {
			known[i] = s.op
		}
		return Operation{}, refusef("there is no operation %q; use one of %s", name, strings.Join(known, ", "))
	}
	sig := signatures[i]
	for _, field := range sig.required {
		if _, ok := obj[field]; !ok {
			return Operation{}, refusef("%s needs %q", name, field)
		}
	}
	for _, field := range sortedKeys(obj) {
		if field != "op" && !slices.Contains(sig.required, field) && !slices.Contains(sig.optional, field) {
			return Operation{}, refusef("%s takes no %q", name, field)
		}
	}
	return decodeOperation(name, obj)
}

// decodeOperation reads the fields, checking their JSON types.
func decodeOperation(name string, obj map[string]any) (Operation, error) {
	op := Operation{Op: name, Value: obj["value"]}
	for field, into := range map[string]*string{
		"plugin": &op.Plugin, "target": &op.Target, "parent": &op.Parent, "slot": &op.Slot, "path": &op.Path, "list": &op.List, "name": &op.Name,
	} {
		v, has := obj[field]
		if !has || v == nil {
			continue
		}
		s, ok := v.(string)
		if !ok {
			return Operation{}, refusef("%s: %q must be a string, not %s", name, field, jsonType(v))
		}
		*into = s
	}
	for field, into := range map[string]*map[string]any{"document": &op.Document, "node": &op.Node, "entry": &op.Entry} {
		v, has := obj[field]
		if !has {
			continue
		}
		m, ok := v.(map[string]any)
		if !ok {
			return Operation{}, refusef("%s: %q must be an object, not %s", name, field, jsonType(v))
		}
		*into = m
	}
	if v, has := obj["index"]; has && v != nil {
		n, ok := v.(json.Number)
		i, err := n.Int64()
		if !ok || err != nil || i < 0 {
			return Operation{}, refusef(`%s: "index" must be a whole number from 0`, name)
		}
		index := int(i)
		op.Index = &index
	}
	return op, nil
}

// jsonType names the JSON type of a value.
func jsonType(v any) string {
	switch v.(type) {
	case nil:
		return "null"
	case bool:
		return "a boolean"
	case string:
		return "a string"
	case json.Number:
		return "a number"
	case []any:
		return "a list"
	case map[string]any:
		return "an object"
	}
	return "an unknown value"
}
