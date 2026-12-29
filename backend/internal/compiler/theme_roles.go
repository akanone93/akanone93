// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: Apache-2.0

package compiler

import "strings"

// colourRoles are the roles of Material's ColorScheme that a color.<role>
// token names, and textRoles the styles of its TextTheme that a
// typography.<style> token names, as the runtime maps them
// (docs/reference/theming.md §2). The device has every one of them whatever
// the theme sets: a role the theme leaves out comes from the scheme seeded
// from color.primary, from Material's type scale or from the host.
var (
	colourRoles = map[string]bool{
		"primary": true, "onPrimary": true, "primaryContainer": true,
		"onPrimaryContainer": true, "primaryFixed": true, "primaryFixedDim": true,
		"onPrimaryFixed": true, "onPrimaryFixedVariant": true, "secondary": true,
		"onSecondary": true, "secondaryContainer": true, "onSecondaryContainer": true,
		"secondaryFixed": true, "secondaryFixedDim": true, "onSecondaryFixed": true,
		"onSecondaryFixedVariant": true, "tertiary": true, "onTertiary": true,
		"tertiaryContainer": true, "onTertiaryContainer": true, "tertiaryFixed": true,
		"tertiaryFixedDim": true, "onTertiaryFixed": true, "onTertiaryFixedVariant": true,
		"error": true, "onError": true, "errorContainer": true,
		"onErrorContainer": true, "surface": true, "onSurface": true,
		"surfaceDim": true, "surfaceBright": true, "surfaceContainerLowest": true,
		"surfaceContainerLow": true, "surfaceContainer": true, "surfaceContainerHigh": true,
		"surfaceContainerHighest": true, "onSurfaceVariant": true, "outline": true,
		"outlineVariant": true, "shadow": true, "scrim": true,
		"inverseSurface": true, "onInverseSurface": true, "inversePrimary": true,
		"surfaceTint": true,
	}
	textRoles = map[string]bool{
		"displayLarge": true, "displayMedium": true, "displaySmall": true,
		"headlineLarge": true, "headlineMedium": true, "headlineSmall": true,
		"titleLarge": true, "titleMedium": true, "titleSmall": true,
		"bodyLarge": true, "bodyMedium": true, "bodySmall": true,
		"labelLarge": true, "labelMedium": true, "labelSmall": true,
	}
)

// roleType is the token type of the theme role path names, or "" when it
// names none.
func roleType(path string) string {
	group, role, _ := strings.Cut(path, ".")
	switch {
	case group == "color" && colourRoles[role]:
		return "color"
	case group == "typography" && textRoles[role]:
		return "typography"
	}
	return ""
}
