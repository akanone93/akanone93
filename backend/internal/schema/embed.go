// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package schema

import (
	"bytes"
	"embed"
	"io/fs"
)

// schemaFiles holds copies of schema/json written by `make gen`, so the
// validator needs no file system access.
//
//go:embed schemas/*.schema.json
var schemaFiles embed.FS

// answerSchema is a copy of schema/ai/operations.schema.json, written by
// `make gen`.
//
//go:embed ai/operations.schema.json
var answerSchema []byte

// AnswerSchema returns the JSON Schema of what a model answers (ADR-0017).
func AnswerSchema() []byte { return bytes.Clone(answerSchema) }

// CurrentVersion is the schema version documents are migrated to.
const CurrentVersion = "1.0.0"

// schemaBase is the base URI of the schema files' $id.
const schemaBase = "https://plux.dev/schema/v1/"

// JSONSchemas returns the embedded JSON Schemas, one `<kind>.schema.json`
// file each and the shared definitions in `common.schema.json`. The AI
// frame describes the documents from them (AI-004).
func JSONSchemas() fs.FS {
	sub, err := fs.Sub(schemaFiles, "schemas")
	if err != nil {
		panic("schema: embedded JSON Schemas: " + err.Error()) // unreachable: the directory is embedded
	}
	return sub
}
