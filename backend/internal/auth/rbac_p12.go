// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

package auth

// The permissions of AI generation (P12, plan §4.2).
const (
	// AIUse asks a model to change an app. Accepting what it proposes needs
	// the permission of the edit itself, so AI widens nobody's rights
	// (AI-005).
	AIUse Permission = "ai.use"
	// AIManage manages the organisation's AI providers and models and what
	// the organisation allows (AI-001, AI-040).
	AIManage Permission = "ai.manage"
)
