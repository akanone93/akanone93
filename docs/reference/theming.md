# Theming Reference

An app's theme is a W3C Design Tokens document (`theme.json`, `THM-001`) compiled into the app bundle's `styles` section. This page fixes which token paths mean what to the runtime; the design is [ADR-0032](../adr/0032-design-tokens-to-material-and-cupertino.md).

## 1. Theme sources

`PluxConfig.themeSource` chooses the themes of Plux pages (`HST-012`, `THM-003`):

| Source | Material theme | Cupertino theme |
|---|---|---|
| `host` (default) | the host's `Theme.of(context)` | the host's |
| `pluxOverHost` | the host's, with every role the tokens set replaced | derived from the Material theme (§4) |
| `plux` | built from the tokens alone: a Material 3 scheme seeded from `color.primary` (Material's baseline primary when absent), with every role the tokens set | derived from the Material theme (§4) |

A token that names a role (§2) reads the role from the page's Material theme, so a prop bound to `color.primary` follows the host under `host` and the tokens under `plux`. Every other token reads its own value.

## 2. Roles

| Token path | Theme role |
|---|---|
| `color.<role>` | the `ColorScheme` role of that name: `primary`, `onPrimary`, `primaryContainer`, `onPrimaryContainer`, `primaryFixed`, `primaryFixedDim`, `onPrimaryFixed`, `onPrimaryFixedVariant`, the same eight for `secondary` and `tertiary`, `error`, `onError`, `errorContainer`, `onErrorContainer`, `surface`, `onSurface`, `surfaceDim`, `surfaceBright`, `surfaceContainerLowest`, `surfaceContainerLow`, `surfaceContainer`, `surfaceContainerHigh`, `surfaceContainerHighest`, `onSurfaceVariant`, `outline`, `outlineVariant`, `shadow`, `scrim`, `inverseSurface`, `onInverseSurface`, `inversePrimary`, `surfaceTint` |
| `typography.<style>` | the `TextTheme` style of that name: `displayLarge`, `displayMedium`, `displaySmall`, `headlineLarge`, `headlineMedium`, `headlineSmall`, `titleLarge`, `titleMedium`, `titleSmall`, `bodyLarge`, `bodyMedium`, `bodySmall`, `labelLarge`, `labelMedium`, `labelSmall` |

The compiler accepts a role the theme does not set, because the device's theme always has it: from the scheme seeded from `color.primary`, Material's type scale or the host. A path that is neither a role nor a token of the theme is refused (PLX-1102), and the contrast check says that it could not check a colour the theme leaves to the device (PLX-1409).

Any other path — `color.brandAccent`, `spacing.md`, `radius.card`, `elevation.*`, `motion.duration.*`, `motion.easing.*`, `breakpoint.*` — has no role and is read by the props bound to it. A `typography` token sets `fontFamily` (a list gives the fallbacks), `fontSize`, `fontWeight`, `letterSpacing` and `lineHeight`. It sets no colour: a text whose style names a typography role takes the colour around it, such as a filled button's onPrimary or the page's onSurface, unless the style sets one (build log row 465). A `cubicBezier` token (`[x1, y1, x2, y2]`, x from 0 to 1) binds a `Curve` prop, such as an `AnimatedContainer`'s `curve`, which the device draws as Flutter's `Cubic` (`anim.v2`, runtime 0.6.0; build log row 48).

A text style that changes some fields of a typography token starts from it: `{"base": {"$token": "typography.headlineSmall"}, "color": {"$token": "color.onPrimary"}}` is the headline in another colour, still following the theme's type scale (TextStyle revision 2, runtime 0.6.0, `WGT-004`). The fields it sets replace the base's, as Flutter's `TextStyle.merge` does; the compiler's contrast check and Studio's canvas read the base the same way. Studio's style editor writes this form when a field of a token-bound style is changed and the app's `minRuntimeVersion` is 0.6.0 or later; for an older app it starts a custom style from what the token resolves to.

## 3. Modes, contrast and brands

Every token has a light value and may have a dark one (`$extensions.dev.plux.dark`, `THM-002`). The mode is the one the host sets with `Plux.setThemeMode`; under `system` it is the host theme's brightness for `host` and `pluxOverHost`, and the platform's for `plux`.

A token is read, first match wins, from:

1. `brands.<brand>.<path>` when the host selected a brand with `Plux.setBrand` (`THM-003`);
2. `contrast.high.<path>` when the platform asks for high contrast (`MediaQuery.highContrast`);
3. `<path>`.

A value may be a W3C alias, `{color.primary}`: the device reads the token it names in the same way (brand, contrast
and mode), and so for an alias inside a composite value such as a `typography` or `shadow` token. A token without a
`$type` takes the type of the token it names. Aliases are followed at most 8 deep and 64 tokens per read; one that
names no token or loops reads as no token, and the compiler reports it when the app is published (`PLX-1102`).
Studio's canvas follows aliases the same way.

## 4. Cupertino

Under `pluxOverHost` and `plux`, the Cupertino theme is derived: `primary` → `primaryColor`, `onPrimary` → `primaryContrastingColor`, `surface` → `scaffoldBackgroundColor`, `surfaceContainer` → `barBackgroundColor`, and the families of `bodyLarge`, `titleLarge` and `displaySmall` → the text, navigation title and large navigation title styles, at Cupertino's sizes.

## 5. Fonts per script

`font.script.<ISO 15924 code>` (`font.script.Ethi`, `font.script.Arab`, …) is a `fontFamily` token listing the families for one script. Under every source, the families of all of them, in path order, are appended to the fallback list of every Material text style and of the Cupertino text styles, so a string in any listed script finds a glyph (`THM-004`). Families the host bundles are used by name; a font file the app uploads as an asset (TTF or OTF) is downloaded with the release, checked against its hash and registered under the family its `name` table gives, so tokens name it as its designers do ("Noto Sans Ethiopic").
