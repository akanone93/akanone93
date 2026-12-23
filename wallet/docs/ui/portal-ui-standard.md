# Portal UI Standard

**Dark, square, layered, lit by flares.** This is the standard for building web portals that look and behave exactly like the APN (African Payment Network) demo: public landing page, guided demo, live map, operator back office, settings, and owner admin pages.

The document is self-contained. Every value here is copied from the working code. The appendices hold complete source files that can be pasted into a new project unchanged.

---

## 0. How to use this document

This is for the person or AI session building a new portal.

1. **It is the source of truth.** *MUST* means required, *SHOULD* means the default unless there is a stated reason, *MAY* means allowed.
2. **Set up the stack first** (§2). Then copy the appendix files into the project as named (§2.4). Do not retype them from memory: the class strings are the design.
3. **Build pages from the archetypes** (§13), using only the components in §14 and the patterns in Appendix D. Do not invent colours, radii, shadows, fonts, easings or icon sets.
4. **Replace content, keep structure.** Product name, mark, navigation labels, figures and copy change from project to project. Header anatomy, page anatomy, spacing, states and the flare rules do not.
5. **When something is not covered,** compose it from existing parts first. If a new part is unavoidable, follow §20 (Extending the system) and run the checklist in §21.

---

## 1. The character, in seven rules

1. **Dark, flat, layered.** IBM Carbon's Gray 100 theme. Depth comes from stepping the layer colour (`#161616` page → `#262626` card → `#393939` inner layer), never from shadows on resting surfaces.
2. **Square.** No rounded corners. Round shapes exist only as *pills* (tags, chips, badges, toggles, status dots) and as 4px rounded *data ends* on bars and columns.
3. **One blue.** `#0f62fe` fills the one primary action in a view. `#4589ff` marks state: active tab, selected row bar, data. `#78a9ff` is for text links. Other hues are for data and status only.
4. **Light is the only ornament.** Decoration comes from *flares*: a lens-flare point on the main call to action, a thin line of light along the top edge of floating panels, a burst when a result lands. Surfaces carry no gradients, illustrations, textures, emoji or decorative icons.
5. **Numbers are the heroes.** Key figures are large, set in IBM Plex Sans **Light** (300) with tabular numerals, and say where they come from.
6. **Hairline grids.** Tiles that sit side by side are split by 1px gaps that show the layer underneath (`gap-px bg-ink-750`), not by borders, margins or shadows.
7. **Plain, neutral words.** Sentence case, short, verb first on actions, no internal jargon or requirement IDs, and no arguing with alternatives. Every figure has a source or a "simulated" mark.

---

## 2. Stack and setup

### 2.1 Packages (all free and open source)

| Package | Version used | Role |
|---|---|---|
| `react`, `react-dom` | 19.3.1 | UI |
| `vite` + `@vitejs/plugin-react` | 8.4.4 | Build and dev server |
| `typescript` | 7.x | Types (`strict`) |
| `tailwindcss` + `@tailwindcss/vite` | 4.3.5 | Styling. v4: the theme lives in CSS (`@theme`), there is no `tailwind.config.js` |
| `@base-ui/react` | 1.10.0 | Headless, accessible parts (dialog, drawer, popover, select, tabs, toast, tooltip, slider…) |
| `lucide-react` | 1.94.0 | The only icon set |
| `framer-motion` | 15.0.3 | Entrances and the tour spotlight only |
| `react-router` | 7.18.8 | Routing (`NavLink` drives active states) |
| `@tanstack/react-query` | 5.x | Server data, `keepPreviousData` for live figures |
| `zustand` | 5.x | Small shared UI state (filters, tour step, welcome card) |
| `@fontsource/ibm-plex-sans` | 5.x | Weights 300, 400, 500, 600 |
| `@fontsource/ibm-plex-mono` | 5.x | Weights 400, 500 |
| `@fontsource-variable/inter` | 5.x | Only inside device mock-ups (§14.6) |

```bash
npm create vite@latest my-portal -- --template react-ts
```

```bash
cd my-portal && npm install react-router @base-ui/react lucide-react framer-motion @tanstack/react-query zustand @fontsource/ibm-plex-sans @fontsource/ibm-plex-mono @fontsource-variable/inter
```

```bash
npm install -D tailwindcss @tailwindcss/vite
```

### 2.2 `vite.config.ts`

```ts
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import tailwindcss from '@tailwindcss/vite';

export default defineConfig({
  plugins: [react(), tailwindcss()],
  build: { target: 'es2022' },
});
```

### 2.3 `src/main.tsx` (font and style imports, in this order)

```tsx
import '@fontsource/ibm-plex-sans/300.css';
import '@fontsource/ibm-plex-sans/400.css';
import '@fontsource/ibm-plex-sans/500.css';
import '@fontsource/ibm-plex-sans/600.css';
import '@fontsource/ibm-plex-mono/400.css';
import '@fontsource/ibm-plex-mono/500.css';
import '@fontsource-variable/inter'; // only if the portal shows device mock-ups
import './ui/index.css';
```

`index.html`: `<html lang="en">`, a `<title>` of the form `Name · Product line`, and a favicon built from the mark (§11).

### 2.4 Files to copy

| Appendix | Path | Contents |
|---|---|---|
| A | `src/ui/index.css` | Theme tokens, base styles, data table, flares, motion |
| B | `src/ui/primitives.tsx` | `cx`, `EnvBadge`, `SourceChip`, `SeriesChip`, `Tag`, `StatusChip`, `Card`, `Button`, `Skeleton`, `Empty`, `ErrorState`, `Check` |
| C | `src/ui/kit.tsx` | `FieldLabel`, `Segmented`, `Select`, `Tabs`, `Toggle`, `SidePanel`, `ConfirmModal`, `Tip`, `Notice`, `Toaster` + `notify`, `Accordion`, `Meter`, `TextField`, `Scroll`, `Rule`, `TableHeader`, `Fold` |
| D | `src/ui/patterns.tsx` | `Eyebrow`, `PageTitle`, `SectionTitle`, `CardHead`, `LiveStamp`, `Kpi`, `MiniStrip`/`Mini`, `Stat`, `Metric`, `Figure`, `Point`, `SettingsSection`, `SettingRow`, `Changed`, `RangeControl`, `StickyBar`, `FilterBar`, `BackOfficeLayout`, `PageTabs`, `Footnote` |
| E | `src/ui/charts.tsx` | `Legend`, `ColumnChart`, `BarList`, `Bars`, `Heatmap`, `CompareBar`, `niceTicks`, `shade` |
| F | `src/app/shell.tsx` | `Shell` (header, phone menu), `AccountMenu`, `SignOutForm`, `PageTourTab` |
| G | `src/app/welcome.tsx` | `Billboard` (first-visit card), `Flow` |
| H | `src/app/coach.tsx` | `Coach`, `CoachButton` (spotlight tour card) |
| I | `src/app/Logo.tsx` | The reference mark and wordmark (draw your own glyph, keep the construction) |

All of these were typechecked together and rendered in a browser before this document was written.

---

## 3. Colour

Tailwind's colour names are remapped onto Carbon's palette in `@theme` (Appendix A), so `bg-ink-850`, `text-mist-300`, `text-emerald-400`, `bg-rose-600`, `text-blue-400` all draw Carbon colours. **Use only these tokens.** The only raw hex values allowed in class names are the hover and press steps and the tag backgrounds listed below.

### 3.1 Layers (`ink`)

| Token | Hex | Role | Used for |
|---|---|---|---|
| `ink-950` | `#0b0b0b` | Backdrop | Dialog backdrops at 60–80% (`bg-ink-950/60`, `/70`, `/80`) |
| `ink-900` | `#161616` | **Page** | Page background, header and sticky bars (at 95% with blur), back-office side bar, tiles that sit *inside* a card (landing metric strip, billboard columns), the dark inner focus ring |
| `ink-850` | `#262626` | **Layer 01** | Cards, figure tiles, inputs and selects, side panels, modals, popovers, the active top-nav item, filter bar |
| `ink-800` | `#2c2c2c` | Hover | Hover on page and on layer 01; bar tracks in `Bars` |
| `ink-750` | `#393939` | **Layer 02** and hairlines | Table header, notices and toasts, soft buttons, gray tag, preview cards, the active side-nav item, selected list rows. Also every 1px divider and every hairline-grid gap |
| `ink-700` | `#474747` | Layer 03 | Hover on layer 02, dividers inside popovers and the billboard, chart tooltips, numbered flow squares |
| `ink-600` | `#525252` | Strong rule | Top border of principle blocks, the rule between nav groups in the header, slider track, scroll thumb |
| `ink-500` | `#6f6f6f` | Control edge | Segmented outline, input bottom border, secondary button fill, chart baseline, breadcrumb "/" separators, disabled text |

### 3.2 Text (`mist`), with contrast measured on each layer

| Token | Hex | Role | On 900 | On 850 | On 800 | On 750 |
|---|---|---|---|---|---|---|
| `white` | `#ffffff` | Text on filled buttons; emphasised amounts | 18.1 | 15.1 | 14.0 | 11.6 |
| `mist-100` | `#f4f4f4` | Primary: headings, values, selected items | 16.5 | 13.8 | 12.7 | 10.5 |
| `mist-200` | `#e0e0e0` | Strong secondary: menu rows, list labels | 13.7 | 11.5 | 10.6 | 8.8 |
| `mist-300` | `#c6c6c6` | Secondary: body copy, field labels, nav at rest, table cells | 10.6 | 8.9 | 8.2 | 6.8 |
| `mist-400` | `#a8a8a8` | Helper: notes under figures, sub-lines, timestamps | 7.6 | 6.4 | 5.9 | 4.9 |
| `mist-500` | `#8d8d8d` | Meta: placeholders, hints, muted eyebrows | 5.4 | 4.6 | **4.2** | **3.5** |
| `ink-500` | `#6f6f6f` | Disabled only | 3.6 | 3.0 | 2.8 | 2.3 |

Rules:

- `mist-500` text MUST sit only on `ink-900` or `ink-850`; it fails 4.5:1 on 800 and 750.
- `ink-500` as text is for disabled controls only. Its low contrast is intentional.
- Body copy is `mist-300`, never `mist-100`. Reserve `mist-100` for what should be read first.

### 3.3 Interactive blue

| Token | Hex | Use |
|---|---|---|
| `accent-strong` | `#0f62fe` | Fill of the primary button and the header CTA (white text 5.0:1). Hover `#0050e6`, pressed `#002d9c` |
| `accent` | `#4589ff` | Indicators: 2px tab underline, 3px top-nav underline, 3px side-nav bar, the flow strip's left border, slider fill, meter, single-hue bars, the tour spotlight outline, the base of the sequential scale. As text: eyebrows on 900 (5.4:1) |
| `link` | `#78a9ff` | Text links and text buttons ("Clear filter", "Default", "All payments →"). 7.7:1 on 900, 6.4:1 on 850 |
| `accent-soft` | `#4589ff26` | A faint blue tint (selection areas) |
| selection | `#4589ff66` | `::selection` |
| `blue-400` | `#78a9ff` | Principle icons on the landing page; info icons |
| `blue-300` | `#a6c8ff` | The current step in a progress strip; live map dots; the "kicker" of the tour card |

### 3.4 Status

| Meaning | Fill / icon | Text on dark | Icon | Always with |
|---|---|---|---|---|
| Success | `emerald-400` `#42be65` (toggle on: `emerald-500`) | `emerald-300` ("Saved") | `CheckCircle2` | A word ("Paid", "Saved") |
| Warning | `amber-400` `#f1c21b` | `amber-300` ("Saving…") | `AlertTriangle` | A word |
| Danger | `rose-500` `#fa4d56`; danger button `rose-600` `#da1e28` (hover `#b81921`) | `rose-300` (bad counts), `rose-200` (error sentences), `rose-400` (field errors) | `XCircle` | A word |
| Info | `blue-400` `#78a9ff` | `mist-300` | `Info` | A word |

Status MUST never be shown by colour alone: pair it with a word or an icon.

### 3.5 The "not real" amber

`amber-400` at 70% as a 1px border with `amber-200` text means **this data is not real** (simulated, test or staging). It is used for the environment badge and for "SIMULATED" source chips, and for nothing else.

### 3.6 Tags (dark fill, light text, all above 8.5:1)

| Colour | Background | Text | Contrast |
|---|---|---|---|
| gray | `ink-750` | `mist-200` | 8.75 |
| blue | `#002d9c` | `blue-200` | 8.63 |
| green | `#044317` | `emerald-200` | 8.69 |
| red | `#750e13` | `rose-200` | 8.74 |
| purple | `#491d8b` | `violet-200` | 8.68 |
| cyan | `#003a6d` | `sky-200` | 8.68 |
| yellow | `#483700` | `amber-200` | 8.57 |
| orange | `#5e2900` | `orange-200` | 8.88 |

### 3.7 State words map to tag colours by meaning

| Meaning | Colour | Examples |
|---|---|---|
| Waiting for someone | cyan | Waiting, Open |
| Someone is looking | purple | Reviewing, Payer reviewing |
| Money or work in motion | yellow | Paying, In progress, Debited |
| Unsure, being checked | orange | Checking |
| Done well | green | Paid, Settled, Done |
| Reversed or refused | red | Refunding, Refunded, Reversed |
| Ended without effect | gray | Expired, Cancelled |
| Changed from default | blue | Changed |

### 3.8 Data series

Four series colours, **in this fixed order**, from Carbon's dark data-visualisation palette:

| Slot | Token | Hex | APN meaning |
|---|---|---|---|
| 1 | `series-1` / `violet-400` | `#be95ff` | Own link |
| 2 | `series-2` / `sky-400` | `#33b1ff` | Wallet link |
| 3 | `series-3` / `amber-400` | `#f1c21b` | Hub |
| 4 | `series-4` | `#ff7eb6` | PAPSS |

- A series keeps its colour everywhere: chips, legends, chart segments, map comets, filters. **Colour follows the entity, never its rank.** A filter that hides series must not repaint the rest.
- A fifth or later series folds into "Other" in `mist-500`. Never generate a new hue.
- Series chips are the colour itself on a tinted pill: background `color + '1f'`, inset ring `color + '40'`, text in the colour, a 6px diamond (`rotate-45`) before the label.
- Status colours are never series colours, and series colours never mean status.

### 3.9 Sequential (one measure, light to dark)

`shade(p) = color-mix(in oklab, #4589ff (14 + 76p)%, #262626)` for `p` from 0 to 1, as used by the heatmap. Text in a cell is white above `p = 0.45`, else `mist-200`. Empty cells are `#2a2a2a` with `ink-500` text. Cells that cannot hold a value (a diagonal) are hatched: `repeating-linear-gradient(135deg,#262626 0 4px,#2e2e2e 4px 8px)`.

---

## 4. Typography

### 4.1 Families

- **IBM Plex Sans** for everything: 300 for display text and figures, 400 for body and titles, 500 for small emphasis, 600 for headers in tables and strong labels.
- **IBM Plex Mono** (400, 500) for codes, IDs, references, keys, hashes, source IDs, and anything a person might type back.
- **Inter Variable** only inside device mock-ups (`.device-ui`), so they read as another company's app.
- Root letter-spacing is `0.16px`. Labels use `tracking-[0.32px]`. Uppercase micro-labels use `tracking-[0.6px]` or `tracking-[0.12em]`.
- 700 (bold) is not used, except the ✓ glyph in a check circle.

### 4.2 Scale

| Role | Size / line (phone → desktop) | Weight | Classes | Used for |
|---|---|---|---|---|
| Display XL | 34/42 → 44/54 → **54/64** | 300 | `text-[34px] leading-[42px] sm:text-[44px] sm:leading-[54px] xl:text-[54px] xl:leading-[64px] font-light tracking-[-0.2px]` | Landing headline, max `16ch` |
| Display L | 28/36 → **34/42** | 300 | `text-[28px] leading-9 sm:text-[34px] sm:leading-[42px] font-light` | First-visit card title, max `30ch` |
| Figure XL | 28/36 → **42/50** | 300 | `tnum text-[28px] leading-[36px] sm:text-[42px] sm:leading-[50px] font-light` | Landing metrics and the figure band (32/40 on phones in the band) |
| Section display | 26/36 → **32/40** | 300 | `text-[26px] leading-9 sm:text-[32px] sm:leading-10 font-light` | Landing section headings, max `28ch` |
| Page title | 24/32 → **28/36** | 400 | `text-2xl leading-8 sm:text-[28px] sm:leading-9 font-normal` | H1 of back-office and admin pages |
| Settings title | 28/36 → **32/40** | 400 | `text-[28px] leading-9 sm:text-[32px] sm:leading-10` | H1 of settings and long forms |
| Reading section | **28/36** | 300 | `text-[28px] leading-9 font-light` | H2 on reference pages |
| Figure L | 28/36 → **32/40** | 300 | `tnum text-[28px] leading-9 sm:text-[32px] sm:leading-10 font-light` | KPI tiles (Stat: 28/36) |
| Panel title | **20/28** | 400 | `text-xl leading-7 font-normal` | Modal, side panel, settings section, table header, principle title |
| Coach title / text | 18/24 600 · 17/24 400 | | `text-lg font-semibold leading-6` · `text-[17px] leading-6` | Tour cards: larger than body so the step is easy to read |
| Lead | 16/28 → **18/28** | 300 | `text-base sm:text-lg font-light leading-7 text-mist-300` | Paragraph under the landing headline, max `54ch` |
| Card title | **16/24** | 400 | `text-base leading-6` | Heading inside a card (`CardHead`) |
| Body | **14/20** | 400 | `text-sm` | Everything by default; tables 14/18 |
| Small | 13 | 400 | `text-[13px]` | Reading-page subs, comparison labels |
| Label | **12/16** | 400 | `text-xs leading-4 tracking-[0.32px] text-mist-300` | Field labels (`FieldLabel`) |
| Helper | 12/18 | 400 | `text-xs leading-[18px] text-mist-400` | Notes under figures and settings |
| Micro | 11 | 400–600 | `text-[11px]` | Small chips, nav hints, axis labels, secondary lines in rows |
| Source chip | 10.5 | 500 mono | `font-mono text-[10.5px]` | Source IDs |
| Group label | 10–11 | 600 uppercase | `text-[10px] font-semibold uppercase tracking-[0.6px] text-mist-500` | "BACK OFFICE" in the header and menus |
| Eyebrow | 11 | 600 uppercase | `text-[11px] font-semibold uppercase tracking-[0.12em] text-accent` | Above a settings or product page title |

### 4.3 Numbers

- Every number that can change or be compared MUST use `tnum` (tabular numerals).
- Units follow a space: `41 s`, `3 min 20 s`, `1 h 05 min`, `1.42%`.
- Money: currency code first, grouped digits, the currency's own decimals: `RWF 250,000`, `ZMW 9,000.00`, `$412,880` for a converted total.
- A missing value is `—` (em dash). A value still loading is a `Skeleton` in a tile and `…` in a strip.
- Dates and times: 24-hour, en-GB order: `14:05`, `14:05:22`, `12 Mar 14:05`, `Today 14:05`. Relative: `Just now`, `4 min ago`, `2 h ago`, `3 d ago`.

---

## 5. Space, size and grid

### 5.1 Steps

Tailwind's 4px scale. Common steps: `gap-1.5` (6px, dot or icon to text in chips), `gap-2` (8px, icon to text in links and rows), `gap-3` (12px), `gap-4` (16px, button label to its icon), `gap-6` (24px, between cards), `mt-10`/`mt-12`/`mt-14` (hero rhythm).

### 5.2 Control heights

| Height | Used for |
|---|---|
| 20px `h-5` | Small chips, source chips, "Changed" tag |
| 24px `h-6` | Tags, status chips, the environment badge, toggle track |
| 28px `h-7` | The page-tour tab under the header |
| 32px `h-8` | Header CTAs, small buttons, filter-bar controls (`size="sm"`, `compact`), Mini filter button |
| 40px `h-10` | **Default** buttons, inputs, selects, segmented, popover menu rows, modal close |
| 48px `h-12` | **Header height**, large CTAs, table rows, side-nav rows, tabs, mobile menu rows, scope picker |

Hit targets MUST be at least 32px tall; on phones, rows are 44–48px.

### 5.3 Padding

Card `p-4`; side panel header `px-6 py-5`; settings row `px-4 py-4 sm:px-5`; first-visit card `px-6 pb-6 pt-7 sm:px-10 sm:pb-8 sm:pt-9`; buttons `px-4`; top-nav items `px-3 xl:px-4`; KPI tile `p-4`, `min-h-[128px]`; Stat tile `min-h-[112px]`.

### 5.4 Page containers

| Width | Used for |
|---|---|
| `max-w-[1440px]` | Landing, admin, reading pages |
| `max-w-[1680px]` | Wide working canvases: demo stage, live map |
| `max-w-[1280px]` | Settings and long forms |
| `max-w-[720px]` | Single messages ("only the owner can see this page") |

Gutters: `px-4 sm:px-6 lg:px-8` for app pages, `px-5 sm:px-8` for the landing page. Back-office content: `px-4 pb-12 pt-5 sm:px-6 lg:px-8 lg:pt-6`.

### 5.5 The hairline grid (signature)

Tiles that touch are separated by 1px lines made from the *gap*, never from borders:

```tsx
<div className="grid grid-cols-2 gap-px bg-ink-750 xl:grid-cols-4">
  <Kpi … /> <Kpi … /> <Kpi … /> <Kpi … />
</div>
```

The container's background (`ink-750`, or `ink-700` inside a card) shows through the 1px gaps. Tiles inside are `bg-ink-850` (on the page) or `bg-ink-900` (inside a card or on the hero). Strips of secondary counts continue the grid with `mt-px` (`MiniStrip`).

### 5.6 Breakpoints

| Name | Min width | What changes |
|---|---|---|
| — | 0 | One column. Header: mark, primary CTA, compact badge, menu button |
| `sm` | 640 | Secondary CTA appears; tour tab appears; two-column hero buttons |
| `md` | 768 | Full environment badge; tables replace card lists; figure band in 4 columns |
| `lg` | 1024 | Header navigation, utilities and account menu; back-office side bar; settings section nav; demo in three columns |
| `xl` | 1280 | Utility labels ("Reset demo"); KPI grid in 4 columns; dashboard cards in 3 columns |
| `2xl` | 1536 | "BACK OFFICE" group label in the header; account name |
| `min-[1800px]` | 1800 | The product line next to the name in the header |

### 5.7 Layers (z-index)

| z | Layer |
|---|---|
| 20–30 | Sticky sub-bars under the header (`top-12`) |
| 40 | Header |
| 50 | Account popover |
| 70 / 80 | Tour dim and spotlight / tour card |
| 80 / 81 | Side panel and modal: backdrop / panel |
| 90 / 91 | Select popups; first-visit card backdrop / card |
| 95 | Tooltips, preview cards |
| 100 | Toasts |

---

## 6. Shape, lines and elevation

### 6.1 Corners

The theme sets every `--radius-*` to `0`, so `rounded`, `rounded-md` and the rest draw square corners. Only `rounded-full` stays round. Round shapes are allowed only for:

- pills: tags, status chips, series chips, source chips, the environment badge, counters in buttons;
- the toggle track and thumb, the slider thumb, status dots and live dots;
- data ends: `rounded-r-[4px]` on horizontal bars, 4px top corners on columns (square at the baseline), `rounded-[2px]` on legend swatches;
- device mock-ups (`.device-ui` restores normal radii).

### 6.2 Lines

- 1px `ink-750` for structure: header bottom, section dividers, table rows, card dividers (`divide-y divide-ink-750`).
- 1px `ink-700` inside floating layers (popover sections, billboard).
- 1px `ink-600` for a strong rule (principle blocks, nav group rule).
- Inputs and selects have **only a bottom border** (`border-b border-ink-500`) on a filled `ink-850` field.
- Outline buttons use an **inset shadow**, not a border, so they keep their size: `shadow-[inset_0_0_0_1px_#ffffff]`.
- Accent edges: notices and toasts use a 3px left border in the status colour. Nothing else uses a coloured left border. The flow strip (§14.4) uses a 2px `accent` left border.

### 6.3 Elevation (only floating layers have shadows)

| Surface | Shadow |
|---|---|
| Select popup, tooltip | `0 2px 6px rgba(0,0,0,0.3)` |
| Toast | `0 2px 6px rgba(0,0,0,0.4)` |
| Chart tooltip, page-tour tab | `0 4px 12px rgba(0,0,0,0.5)` / `0.35` |
| Preview card, map popup | `0 4px 16px rgba(0,0,0,0.5)` / `0.55` |
| Account popover | `0 8px 24px rgba(0,0,0,0.5)` + `outline outline-1 outline-ink-700` |
| Modal | `0 8px 32px rgba(0,0,0,0.5)` |
| Side panel | `-8px 0 24px rgba(0,0,0,0.45)` + `border-l border-ink-750` |
| Tour card | `0 12px 48px rgba(0,0,0,0.7), 0 0 0 1px rgba(69,137,255,0.25)` + `border border-accent/60` |
| First-visit card | `0 24px 80px rgba(0,0,0,0.7)` |

Backdrops: side panel `bg-ink-950/60`, modal `bg-ink-950/70`, first-visit card `bg-ink-950/80 backdrop-blur-[2px]`. Glass: the header and sticky bars are `bg-ink-900/95 backdrop-blur-md` (or `backdrop-blur`).

---

## 7. States

### 7.1 Focus (MUST, on every interactive element)

```
outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white
```

A 2px white ring drawn *inside* the element. Variants:

- On filled blue or red buttons, add `focus-visible:shadow-[inset_0_0_0_3px_#161616]` so the ring reads as white-on-dark.
- On a selected segment (white fill): `data-checked:focus-visible:outline-accent-strong`.
- On the header CTAs: `focus-visible:outline-offset-2` (outside), and the glow animation stops.
- On the large first-visit button: `focus-visible:-outline-offset-4`.
- Inputs show the ring on any focus (`focus:`), not only keyboard focus.

### 7.2 Hover, press, selected, disabled, busy

| State | Rule |
|---|---|
| Hover | One layer lighter: page and 850 → `ink-800`; 750 → `ink-700`. Text `mist-300` → `mist-100` or white. Text links underline. Transition `duration-100` |
| Press | Primary `#002d9c`; secondary `ink-600` |
| Selected, top nav | `bg-ink-850 text-mist-100` + 3px `accent` underline at `bottom-[-1px]` (`after:` pseudo) |
| Selected, side nav | `bg-ink-750 font-semibold text-mist-100` + 3px `accent` bar on the left (`before:`) |
| Selected, tabs | `font-semibold text-mist-100` + 2px `accent` indicator that slides (`translate-x-[var(--active-tab-left)]`) |
| Selected, segmented | `bg-mist-100 text-ink-900 font-medium` (inverse) |
| Selected, header secondary CTA | `bg-mist-100 text-ink-900` |
| Selected, list row | `bg-ink-750` |
| Disabled | `bg-ink-750 text-ink-500 cursor-not-allowed`, no shadow; toggles at 50% opacity |
| Busy | A 16px spinning `Loader2` before the label; the button is disabled but still focusable (`focusableWhenDisabled`) |
| Clickable figure | Hover `bg-ink-800` and a 14px `ArrowRight` fades in at the top right |

Navigation MUST set `aria-current="page"` on the active item (`NavLink` does it).

---

## 8. The flare system (the signature)

Light is the only ornament. Every flare is pure CSS (Appendix A), `aria-hidden`, `pointer-events-none`, and placed inside a `relative` parent.

### 8.1 Parts

| Part | Class / recipe | What it looks like | Where |
|---|---|---|---|
| Lens flare | `<span aria-hidden className="flare flare-live" style={{ left: '100%', top: 0, ['--flare-size']: 0.35 }} />` | A white core with a blue halo (56px × size) and a 2px anamorphic streak (360px × size) | The top-right corner of the header's primary CTA |
| Breathing | `.flare-live` | The streak breathes: opacity 0.85 → 1, scaleX 1 → 1.15, 4s | Only on the header CTA and the tour spotlight |
| Burst | `.flare flare-burst` (size 0.7), keyed to the value so it replays when the value changes | A one-shot flash, 1.6s | The end of a bar when a measured result lands |
| Edge light | `.edge-flare` on the panel | A 1px line of light along the top edge, brightest in the middle | Every floating surface: modal, side panel, first-visit card, tour card, preview card, map popup |
| Success edge | `.edge-flare edge-flare-success` | The same line in green | A result block once an operation has succeeded (a paid payment's figures) |
| CTA glow | `.cta-glow` (+ `relative`) | A soft pulsing blue glow (2.8s) and a light sheen sweeping across every 5s | The one main call to action, in the header |
| Grid | `.grid-bg` | A 32px grid of 2% white lines | Behind the landing hero (full) and the first-visit card (60%) |
| Halo | `size-56 rounded-full bg-[radial-gradient(circle,rgba(69,137,255,0.28),transparent_65%)]` | A blue glow behind the large mark | The landing hero, right side |
| Turn glow | `bg-[radial-gradient(ellipse_at_50%_30%,rgba(69,137,255,0.16),transparent_70%)]` behind a column, plus a "Your turn" pill (`bg-accent`, `shadow-[0_0_16px_rgba(69,137,255,0.6)]`) | Shows whose move it is | Multi-pane interactive stages |
| Spotlight | `outline-2 outline-accent` + `box-shadow: 0 0 0 200vmax rgba(10,10,10,0.68), 0 0 40px 4px rgba(69,137,255,0.35)` + a lens flare (size 0.6) at its top-right corner | Dims everything except the target | Page tour and guided tour |
| Live dot | `size-2 rounded-full bg-emerald-400` + an `animate-ping` copy behind it | Data is live | "Live · updated 14:05:22", live sessions |
| Canvas light | Additive blending on a canvas: breathing flares on points, comets along paths, bursts on arrival | Activity on a map | Live maps only |

### 8.2 Placement rules

1. **One live flare at rest.** A screen at rest has exactly one breathing flare: the header CTA. The tour spotlight adds a second only while the tour runs.
2. **Edge light on everything that floats**, never on resting cards. Floating means it opens over the page: modal, side panel, popover-style preview, tour card, map popup.
3. **Edge light on a result only when it was just made.** A panel that shows a newly created thing (an invitation link) gains `.edge-flare`; a successful outcome gains `.edge-flare-success`.
4. **Bursts mark arrival,** once per new value, at the exact point where the measurement ends.
5. **Never** on text, inside tables, behind body copy, as page wallpaper, or more than two at once. No coloured flares except the success green and, on maps, a series colour (`--flare: r, g, b`).
6. **Sizes:** 0.35 on header buttons, 0.6 on the spotlight, 0.7 on bar ends, 1 on maps.
7. **Reduced motion** stops every loop; the flares stay as still light.

---

## 9. Motion

### 9.1 Easing

- `--ease-productive: cubic-bezier(0.2, 0, 0.38, 0.9)`: state changes (tabs indicator, accordion and fold height, toggle thumb, meter).
- `--ease-expressive: cubic-bezier(0.4, 0.14, 0.3, 1)`: entrances and attention (dialogs, side panel, tour card, flares, CTA glow). In framer-motion: `ease: [0.4, 0.14, 0.3, 1]`.

### 9.2 Durations

| Motion | Duration | Detail |
|---|---|---|
| Hover colour | 100ms | `transition-colors duration-100` |
| Popups (select, popover, tooltip, preview) | 100ms | Fade, plus `-translate-y-1` on enter for menus |
| Tabs indicator, accordion, fold | 200ms | Productive |
| Modal | 200ms | Fade and `translate-y-2`, expressive |
| Toast | 200ms | Fade and `translate-x-4` |
| Side panel | 240ms | Slides from the right, expressive; can be swiped closed |
| First-visit card | 300ms | Fade and `translate-y-4` |
| Tour card | 280ms | `y: 14 → 0`, `scale: 0.97 → 1`; it moves to its next place in 380ms |
| Spotlight | spring | `stiffness: 260, damping: 32` |
| Hero text | 500ms | `y: 12 → 0` with fade |
| Hero mark | 700ms | `scale: 0.85 → 1` with fade |
| Meter, bar widths | 500–700ms | Productive or `ease-out` |

### 9.3 Loops (the only ones allowed)

Flare breathing 4s, CTA glow 2.8s, CTA sheen 5s, skeleton shimmer 1.4s, live-dot ping, the "your turn" pulse, and the flow along map paths. Nothing else moves by itself: no carousels, no auto-scrolling, no animated backgrounds.

### 9.4 Reduced motion

Appendix A ends every animation and transition under `prefers-reduced-motion: reduce` **and** when `<html data-motion="reduced">` is set by the portal's own switch (Settings → Display). framer-motion entrances SHOULD also read the switch.

---

## 10. Iconography

- **lucide-react only.** No emoji in the interface (the one exception: country flags in internal admin lists). No custom icon fonts.
- Sizes: 12 (badge), 13–14 (chips, small buttons, phone nav strip), 15 (header CTAs, menu rows), 16 (buttons, nav rows, select chevron), 17–18 (large CTAs), 20 (menu button, notices), 24 (empty state, `strokeWidth={1.5}`), 32 (principles, `strokeWidth={1.25}`).
- Stroke: default 2; 1.75 in side navigation; 1.25–1.5 for large icons.
- Placement: **on the right edge of buttons** (`justify-between`, so the label sits left and the icon right), on the left of navigation and menu rows.
- Colour follows the text, except principle icons (`blue-400`), empty states (`mist-500`) and status icons (their status colour).

Vocabulary (use the same icon for the same idea everywhere):

| Idea | Icon |
|---|---|
| Watch a tour | `PlayCircle` |
| The main action / demo | `Sparkles` |
| Page tour | `Compass` |
| Go, open | `ArrowRight` |
| Reset, back to default | `RotateCcw` |
| Disclosure | `ChevronDown` (rotates 180°) |
| Close | `X` |
| Menu | `Menu` |
| Account | `UserRound` |
| Sign out | `LogOut` |
| Filters | `SlidersHorizontal` |
| Search | `Search` |
| Footnote, info | `Info` |
| Hidden or masked value | `Lock` |
| Not real data | `FlaskConical` |
| Busy | `Loader2` (`animate-spin`) |
| Empty | `Inbox` |

---

## 11. Mark and wordmark

- **Construction:** a 32 × 32 `viewBox`. A square tile filled `accent-strong` (`#0f62fe`). A white glyph made of one to three strokes (2.6px, round caps) and dots. A dashed hairline (1.6px, dash 2.2) MAY add a second idea at 35–45% white. One gradient is allowed on the main stroke, from `#a6c8ff` to `#ffffff`.
- **Sizes:** 24 in the header, 28 beside the breadcrumb on phones, 36 on the first-visit card, 104 in the hero (without the tile, on a blue halo).
- **Wordmark:** the mark, then the name in `text-[15px] font-semibold tracking-[0.2px] text-mist-100`, `gap-2.5`. The product line (`text-sm text-mist-400`) shows only from 1800px.
- **Favicon:** the mark with its tile.
- Each product draws its own glyph. Appendix I holds the reference mark: a payment arcs over a dashed border from an open ring (payer) to a solid dot (merchant). Never copy another company's mark or name.

---

## 12. The application shell (placements)

### 12.1 Header anatomy

```
48px · sticky top-0 · z-40 · bg-ink-900/95 backdrop-blur-md · border-b ink-750
┌────────────────────────────────────┬─────────────────────┬────────────────────────────────────────┐
│ [■] NAME │ Network │ BACK OFFICE    │  ( ▷ Tour ) [✦ Demo]* │ (⚗ Simulated network…)  ↺ Reset   ◯  │
│  brand   │ public  │ Portal Data    │  outline    glowing   │  environment badge    utility  account│
│          │ pages   │ Settings       │             + flare   │                                        │
└────────────────────────────────────┴─────────────────────┴────────────────────────────────────────┘
                                                                                     └─[⌖ Page tour]─┘
grid-cols-[minmax(max-content,1fr)_auto_minmax(max-content,1fr)]              hanging tab, right-3/4
```

**Left column**: the brand link (full height, `pl-3 pr-4 sm:pl-4 xl:pr-6`, hover `ink-800`), then `border-l border-ink-750`, then the public pages, then a 1px `ink-600` rule (`mx-2 my-3 w-px`), then the back-office group: a `BACK OFFICE` micro-label (from 2xl) and its pages. Nav items are full height, `px-3 xl:px-4`, 14px `mist-300`; the active one is `bg-ink-850 text-mist-100` with a 3px accent underline.

**Centre column**: the two things a visitor came for, centred in the bar, 32px tall, `gap-2`:
- secondary: an outline link (`shadow-[inset_0_0_0_1px_#8d8d8d]`, hover `bg-ink-750` and a `#f4f4f4` ring; current: `bg-mist-100 text-ink-900`), icon left, `px-3`;
- primary: `bg-accent-strong`, `font-medium`, `px-4`, `.cta-glow`, a lens flare at its top-right corner. It also takes focus once the first-visit card closes, so Enter starts the main task.

**Right column** (`justify-end gap-1 pr-1`): the environment badge (full from md, compact below), utility buttons (48px tall, icon, label from xl, each with a tooltip), the account menu (icon, name from 2xl), and below lg the 48px menu button.

**Below the header**: the page-tour tab hangs from the right edge (`absolute right-3 top-full sm:right-4`, `h-7`, `border border-t-0 border-ink-700 bg-ink-850`, `shadow-[0_4px_12px_rgba(0,0,0,0.35)]`, 12px text, `Compass` 13px). It is hidden on phones and during the guided tour.

### 12.2 Header at each width

| Width | Shows |
|---|---|
| < 640 | Mark and name · primary CTA · compact badge · menu button |
| ≥ 640 | + secondary CTA, page-tour tab |
| ≥ 768 | Full badge text |
| ≥ 1024 | + navigation, utilities, account menu; menu button goes |
| ≥ 1280 | + utility labels |
| ≥ 1536 | + "BACK OFFICE" label, account name |
| ≥ 1800 | + product line beside the name |

### 12.3 Phone menu

A `SidePanel` from the right, 320px wide, titled with the product name and line. Order: the primary and secondary actions, the public pages, a `BACK OFFICE` group label, its pages; each row is a 16px label with a 12px `mist-400` hint saying what is there ("Payments, codes, settlement, audit"). Then 48px rows for the page tour and the utility, the account group, sign-out, and the environment badge at the foot.

### 12.4 Account menu

A popover under the header's right edge (`align="end"`, `sideOffset={0}`), 256px wide, `bg-ink-850`, the account shadow. A head ("Signed in as" 12px `mist-400`, the name 14px `mist-100`), a group of owner-only pages, then **Sign out as a real form post** so the server can clear its cookie. Rows are 40px with a 15px icon.

### 12.5 Sticky sub-bars

Anything that sticks under the header uses `sticky top-12`, `bg-ink-900/95 backdrop-blur`, a bottom `ink-750` border, and stretches to the page gutters with negative margins (`-mx-4 sm:-mx-6 lg:-mx-8` and matching padding). Examples: the settings status bar, the back-office section strip on phones, the demo's column tabs on phones, the guided-tour bar.

---

## 13. Page archetypes

### 13.1 Landing (public home)

```
┌ hero · relative · border-b ink-750 · .grid-bg behind ──────────────────────────────────┐
│ ┌ left (px-5 sm:px-8, pt-10 sm:pt-16) ───────────┐ ┌ right ──────────────────────────┐ │
│ │ NAME / Product line            (14px)           │ │  live visual (map), masked     │ │
│ │ Display headline, 54/64 light, max 16ch         │ │  with a radial fade; links to  │ │
│ │ Lead, 18/28 light, max 54ch, mist-300           │ │  its page                      │ │
│ │ [Primary CTA ▷ 280px+] [Outline CTA → 220px+]   │ │           mark 104 + halo (lg) │ │
│ │ ┌ 3 metrics, gap-px hairline grid, max 680 ┐    │ │        floating chips ▸ bottom │ │
│ │ └ "Measured on …" 12px mist-500 note ──────┘    │ │        right, bg-ink-850/95    │ │
│ └─────────────────────────────────────────────────┘ └────────────────────────────────┘ │
└────────────────────────────────────────────────────────────────────────────────────────┘
┌ figure band · border-b · 2 → 4 columns split by border-l ink-750 ──────────────────────┐
│  42/50 light figure + 14px label (max 24ch) [+ series legend]  ×4                      │
└────────────────────────────────────────────────────────────────────────────────────────┘
┌ principles · max 1440 · pt-12 sm:pt-16 pb-20 sm:pb-24 ─────────────────────────────────┐
│  Section display 32/40 light, max 28ch                                                 │
│  3 columns, each: border-t ink-600, 32px blue-400 icon, 20/28 title, 14/20 text        │
└────────────────────────────────────────────────────────────────────────────────────────┘
```

- Hero grid: `grid-cols-1 lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]`, max 1440; the right side is `min-h-[340px] sm:min-h-[460px] lg:min-h-[640px]`.
- Hero CTAs are 48px, `justify-between gap-8`, label left and icon right; stacked on phones (`flex-col`), side by side from sm.
- The visual on the right is masked: `[mask-image:radial-gradient(ellipse_70%_75%_at_50%_50%,black_55%,transparent_100%)]`.
- Floating chips over the visual: `bg-ink-850/95`, 48px and 40px rows with a dot (`bg-blue-300 shadow-[0_0_8px_#78a9ff]` for live, a hollow `border-mist-400` dot for planned) and an arrow that nudges right on hover.
- Hero text enters with framer-motion (`y: 12 → 0`, 500ms); the mark scales in (700ms).

### 13.2 Back office (operator portal)

```
┌ side bar 264px · sticky top-12 · bg-ink-900 · border-r ─┬ content · px-8 · pt-6 ──────────────────────┐
│ Showing                                                  │ Back office / Dashboard        (12px)       │
│ [ scope picker, 48px, bottom border ink-500 ▾ ]          │ Dashboard (28/36)          ● Live · 14:05:22 │
│──────────────────────────────────────────────────────────│ One line of context, max-w-3xl              │
│ ▌▣ Dashboard            Live figures   ← active          │ ┌ filter bar · bg-ink-850 p-2 ─────────────┐ │
│  ≡ Payments             Search and filter                │ │ [search] [1h|24h|7d] [selects…] Clear     │ │
│  ⌗ Codes                Open, used, expired              │ └──────────────────────────────────────────┘ │
│  ⌂ Settlement           Who owes whom                    │ ┌ KPI │ KPI │ KPI │ KPI ┐  hairline grid    │
│  ⛨ Audit                Tamper check                     │ ├ mini · mini · mini · mini · mini ┤         │
│                                                          │ ┌ chart 2/3 ─────────────┐ ┌ list 1/3 ┐      │
│                                                          │ ┌ matrix ┐ ┌ top list ┐ ┌ table ┐           │
│ ──────────                                               │ ┌ latest activity (table, card) ─────┐      │
│ A note on where these records come from (12px)           │ ⓘ footnote: how figures were measured       │
└──────────────────────────────────────────────────────────┴─────────────────────────────────────────────┘
```

- Grid: `lg:grid-cols-[264px_minmax(0,1fr)]`, `min-h-[calc(100dvh-48px)]`. The side bar is `lg:sticky lg:top-12 lg:h-[calc(100dvh-48px)]`.
- Side-nav rows: 48px, a 16px icon (stroke 1.75), the label, and an 11px `mist-500` hint on the right.
- Below lg, the side bar becomes a sticky strip: the scope picker on top, then a horizontally scrolling row of sections (`h-11`, 3px accent underline on the active one).
- **The scope picker** ("Showing"): a 48px trigger with an icon or flag and two lines (name 14px, detail 11px `mist-400`), a chevron, and an `X` button to clear the scope. It opens a popover with a search field, "yours" first, then the busiest 50; the rest is a search away. Picking a scope filters every back-office page.
- Every figure tile and chart cell is clickable and opens the list behind it, with those filters applied.
- Dashboard order: KPIs (4) → mini strip (6) → a chart (2/3) with a breakdown (1/3) → matrix, top list, table (1/3 each) → latest activity table → footnote.

### 13.3 Record detail

A back link to the list (`← Payments`: 12px medium `mist-400`, `ArrowLeft` 13px, hover white), a 12px kind label ("Payment"), then the H1 at 28/36 light with the record's ID in mono (20px, 24px from sm) and its state chip beside it. Under it, a hairline grid of the record's key figures, which gains `.edge-flare-success` once the outcome is good. Then cards: the timeline of states, and related records (ledger lines, audit entries) in compact tables. An open record refreshes every 1.5s until it reaches a final state. Masked values show a `Lock` icon and a one-line reason.

### 13.4 Settings and long forms

```
SETTINGS (eyebrow, accent)
Shape the simulated network (32/40)
One paragraph, 14/24, mist-300, max-w-3xl
┌ sticky status bar (top-12) ─ "2 changed from the defaults"  Saved ─────── [Try it →] [Reset all ↺] ┐
┌ section nav 200px, sticky top-[112px] ┐ ┌ sections, space-y-8 ─────────────────────────────────────┐
│ ⏱ Codes                               │ │ Codes (20/28)                                             │
│ ⇄ Routes                              │ │ One line of context (14/24 mist-400)                      │
│ $ Prices                              │ │ ┌ card, divide-y ───────────────────────────────────────┐ │
│ ⚙ Display                             │ │ │ Label [Changed][↺ Default]   ───●──|────────  120 s   │ │
│                                       │ │ │ help, 12/18 mist-400                                  │ │
└───────────────────────────────────────┘ │ └───────────────────────────────────────────────────────┘ │
                                          └───────────────────────────────────────────────────────────┘
```

- Container 1280; grid `lg:grid-cols-[200px_minmax(0,1fr)]`; on phones the section nav becomes a horizontal chip rail.
- Each setting is a row: label and help on the left, the control on the right (`md:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)]`).
- A changed value shows a blue "Changed" tag and a "Default" link that resets it. Sliders mark the default with a 1px tick.
- Changes save on commit (slider release, toggle), with "Saving…" (amber-300) and "Saved" (emerald-300) in the status bar, and a toast if saving fails.
- Values that come from published sources cannot be edited; they are listed at the bottom as read-only rows.

### 13.5 Reference and reading pages

Max 1440. Section headings at 28/36 light (`SectionTitle`) with a 13px `mist-400` sub at reading width (`max-w-4xl`). Anchored sections (`scroll-mt` past the header), source lists with mono IDs, and every figure in the portal links here through its source chip.

### 13.6 Owner and admin pages

Max 1440, `px-4 pb-16 pt-5 sm:px-6`. A 12px `Admin` label, then page tabs (`PageTabs`: 40px, 2px accent underline), then `PageTitle` without a breadcrumb, a hairline grid of `Stat` tiles, single-hue `Bars` for time or counts, and compact tables. People and sessions show a `LiveDot`. Anyone who is not the owner sees a single info notice instead of the page.

### 13.7 Live canvas (map)

A full-width canvas inside max 1680. The canvas draws in layers (base geography, routes, additive light). A floating detail panel sits bottom-right (`sm:right-4 sm:bottom-4 sm:w-[300px]`, phones `inset-x-3 bottom-3`), `bg-ink-850/95`, the preview shadow, `.edge-flare`. Map popups are 290px. Paths animate with `.dash-flow`.

### 13.8 Interactive stage (multi-pane demo)

Three panes, `lg:grid-cols-[340px_minmax(0,1fr)_340px] xl:grid-cols-[360px_minmax(0,1fr)_360px] 2xl:grid-cols-[380px_minmax(0,1fr)_380px]`, the centre pane offset `lg:mt-[32px]`. The pane whose turn it is gets the turn glow and a "Your turn" pill. On phones the panes become a sticky three-tab strip with a pulsing dot on the tab whose turn it is. A results card sits under the stage. Device mock-ups (`.device-ui`) are 360px wide with rounded frames: they are the only rounded thing on the page.

### 13.9 First visit

1. **The first-visit card** (Appendix G) opens once per browser (remember it in `localStorage`, e.g. `name-welcome-v1`). It never opens on the guided tour, on recordings (`?record`), on autoplay links or under automation (`navigator.webdriver`).
   - Anatomy: 880px, `.edge-flare`, `.grid-bg` at 60%; the mark (36), the name (20px semibold), the product line, the environment badge; a 34/42 light title (max 30ch) that says what the site is in one sentence; **the flow strip** (three numbered steps, the whole job); three columns split by hairlines: *Built and running* (green square), *Simulated* (amber square), *Here you can* (blue square); then "Show me around" (primary, 48px, `Compass`) and "Skip".
   - On phones it rises from the bottom and its buttons stick to the bottom edge.
2. **The page tour** (Appendix H) follows: five steps or fewer, each pointing at real header elements through `data-tour="…"` attributes, with Next, a "Go there" button, Back and Skip. Escape closes it. The tab under the header replays it.

### 13.10 Guided tour (autoplay)

A sticky bar under the header (`top-12 bg-ink-850/95 backdrop-blur-xl`, max 1680): a `GUIDED TOUR` label (12px uppercase `blue-300`), a `3/12` counter, a step bar made of 3px segments (done `accent`, reached `mist-500`, ahead `ink-700`; reached steps can be clicked), then 32px icon buttons for play or pause and restart, and "Exit to Demo". The same tour card drives the real interface; a 2px bar fills along its foot to show when autoplay moves on. The tour plays the main task, one failure case and one refusal case, in about two minutes.

---

## 14. Components

Each entry: what it is for, how it looks, how to use it. Code: the appendix named.

### 14.1 Actions

**Button** (B). Variants and their only uses:

| Variant | Look | Use |
|---|---|---|
| `primary` | `accent-strong` fill, white | The one main action in a view |
| `secondary` | `ink-500` fill, white | A second action beside a primary |
| `tertiary` / `outline` | 1px white inset ring, white text; hover inverts | Equal-weight alternatives, actions on dark heroes |
| `ghost` | Text only, hover `ink-800` | Low-emphasis actions in toolbars |
| `soft` | `ink-750` fill | Actions in sticky bars and filter bars ("Reset all") |
| `danger` | `rose-600` fill | Destructive confirmation only |

- Sizes: `sm` 32, `md` 40 (default), `lg` 48. Padding `px-4`. Text 14px regular, `tracking-[0.16px]`.
- Layout: `justify-between gap-4`, label left, 16px icon right. Wide buttons keep the icon pinned to the right edge (`min-w-[220px]` or `[280px]` for hero CTAs).
- At most one primary per view. Labels start with a verb: "Make the link", "Show results", "Watch the 2-minute tour".

**Text actions**: `text-link hover:underline`, 12–14px, often ending in `→` for "go to" ("Open in the source list →") and `↗` for an outside link (opens in a new tab with `rel="noreferrer"`).

**Utility buttons** (header): 48px tall, `text-mist-300`, hover `bg-ink-800 text-mist-100`, an icon with a label from xl, and a tooltip saying exactly what happens ("Start a new demo session with fresh simulated accounts").

### 14.2 Inputs

**TextField** (C): a 40px field on `ink-850` with a bottom border `ink-500`; hover `ink-800`; a white focus ring; `placeholder:text-mist-500`; a 12px label above; a 12px helper or error (`rose-400`) below; an optional 14px icon inset on the left (`pl-10`). `[color-scheme:dark]` for native pickers.

**Select** (C): the same field shape, a 16px chevron that rotates when open, a popup that matches the trigger width, 40px items with hairlines between them, a check on the selected item. `compact` gives 32px for filter bars, where the label goes *into* the value ("Payer: any country").

**Segmented** (C): a single choice among 2–6 short options, shown all at once: a 1px `ink-500` frame, 1px dividers that hide beside the selected option, the selected option inverted (`mist-100` fill). Scrolls horizontally if it does not fit. Use for time windows, views and modes. `hideLabel` keeps the label for screen readers only.

**Toggle** (C): a label and description on the left; a 48×24 track that turns `emerald-500` when on, with "On"/"Off" written beside it. Use for settings that take effect at once.

**RangeControl** (D): a 4px track on `ink-600`, accent fill, a white 16px thumb with a 4px blue halo (`shadow-[0_0_0_4px_rgba(69,137,255,0.35)]`), a tick at the default value, and the value written on the right in `tnum`. Save on release, not on drag.

**Search in filter bars**: a TextField with a 14px `Search` icon, `w-full sm:w-64`, placeholder naming what can be searched ("Code, reference or merchant").

### 14.3 Navigation

- **Top navigation** and **phone menu**: §12.
- **Side navigation** (`BackOfficeLayout`, D): §13.2.
- **Page tabs** (`PageTabs`, D): tabs that are routes, 40px, 2px underline.
- **In-page tabs** (`Tabs`, C): 48px tabs with a sliding 2px accent indicator; `TabPanel` for the content.
- **Section nav** (settings): 36px anchor links with 14px icons; the current one `bg-ink-800 text-white`; sticky at `top-[112px]`.
- **Breadcrumb**: 12px `mist-400`, separators `/` in `ink-500` with `mx-2`, the current item `mist-300`. Hidden on phones.
- **Account menu**, **scope picker**: §12.4 and §13.2.

### 14.4 Containers

- **Card** (B): `bg-ink-850`, square, no border, no shadow, `p-4` by default. Cards sit on the page in grids with `gap-6`. Inside, use `CardHead` (16px title, 12px explanation of how to read it).
- **Fold** (C): one collapsible section; `tone="card"` puts it on `ink-800` with 40px trigger. Title 14px semibold, meta 12px, chevron right.
- **Accordion** (C): several collapsible rows with top hairlines, 48px triggers, meta on the right.
- **SidePanel** (C): slides from the right (420px by default; 360 for filters; 320 for the phone menu), `.edge-flare`, a 20px title and 14px description in a header with a bottom hairline, a 40px close button. Swipe right to close.
- **ConfirmModal** (C): 560px, `.edge-flare`, an optional 12px label above the 20px title, a 14px body, and **full-bleed footer buttons**: a 64px two-column row, Cancel (`ink-500`) left, the action (blue, or `rose-600` when `danger`) right, labels aligned top-left (`pb-6 pt-3 text-left`).
- **Flow strip** (G): `border-l-2 border-accent bg-ink-900/70 px-4 py-3`, a 12px uppercase label, then numbered steps (20px `ink-700` squares) joined by arrows from sm.
- **Hairline grids**: §5.5.
- **Scroll** (C): a custom thin scroll bar that appears on hover; `.scroll-thin` for native ones.
- **Rule** (C): a 1px `ink-750` separator.

### 14.5 Feedback

- **Notice** (C): an inline message on `ink-750` with a 3px left bar and a 20px icon in the status colour; a bold lead-in ("Not saved.") then the sentence; an optional action on the right. `role="alert"` for errors, `status` otherwise.
- **Toast** (C): the same look, 360px, bottom right, at most four, 5 seconds. Call `notify('success', 'Settings reset', 'Every value is back to its default.')`. Wrap the app in `Toaster` (the Shell does).
- **Tooltip** (`Tip`, C): the inverse surface (`bg-mist-100 text-ink-900`), 12px, max 288px, an arrow, 400ms delay (set on `TooltipProvider`). For icon buttons and dense cells, never for essential information.
- **EnvBadge** (B): §3.5. On every page while any data is not real, in the header and on the first-visit card.
- **Skeleton** (B): a shimmering block with the size of what will load. Use it in tiles and charts, never a spinner in place of content.
- **Empty** (B): a 24px `Inbox` icon, a 14px title saying what is missing, and a 12px hint saying what to do ("Widen the time window or clear the filters.").
- **ErrorState** (B): a 20px warning icon, a `rose-200` sentence, and "Try again".
- **LiveStamp** (D): "Live · updated 14:05:22" with a live dot that pings while fetching.
- **Check** (B): a 16px circle (green ✓, red !, gray · not run) with a label and a 12px detail. For lists of checks a system ran.
- **Meter** (C): an 8px track on `ink-750`, a colour fill, the label left and value right above it.
- **Saving state**: inline text, not a toast: "Saving…" (amber-300) then "Saved" (emerald-300).

### 14.6 Data display

- **Tag** (B) and **StatusChip** (B): §3.6–3.7. 24px pills, 12px. `raw` shows the machine state in mono.
- **SeriesChip** (B): §3.8.
- **SourceChip** (B): a 20px mono pill with the source ID (or an amber "SIMULATED" pill), placed right after the label of a figure. Hover shows a preview card: ID, kind, title, publisher and date, "Open in the source list →", "Open the source ↗".
- **Kpi**, **Mini**, **Stat** (D): §13.2. Labels 14px `mist-300` above the value; notes 12px `mist-400` below.
- **Metric**, **Figure**, **Point** (D): §13.1.
- **Data table**: `<table className="ctable">` (A): a 48px `ink-750` header with 14px semibold `mist-100` labels, 48px rows (`compact` 40, `xs` 32) with top hairlines, hover `ink-800`. Number columns are `text-right tnum`; the main amount is `font-medium text-white`; times are `mist-400`; secondary lines are 11px `mist-500` under the main line. Rows that open something are `cursor-pointer` and contain a real link for keyboard users.
- **Tables on phones**: below md, every table becomes a list of cards (`divide-y divide-ink-750`, `px-4 py-3`): the main line and a meta line of chips on the left, the amount and the state on the right. Never let a table scroll sideways as the only layout on a phone.
- **TableHeader** (C): a 20px title, a 14px description, actions on the right, on `ink-850` above a table.
- **Codes and IDs**: mono; masked ones show a 11px `Lock` and a tooltip saying why.
- **Direction**: small flag → small flag (`text-mist-500` arrow).

### 14.7 Tour and onboarding

- **Billboard** and **Flow** (G): §13.9.
- **Coach** and **CoachButton** (H): a 420px card next to its target (below, right, left or above, whichever fits; a bottom sheet under 720px), `bg-ink-850`, a 4px accent bar on the left, an uppercase `blue-300` kicker, "Step 2 of 5", an 18px title, 17px text, buttons, a segmented progress line (done `accent`, current `blue-300`, rest `ink-700`). It takes focus on every step, so the step is announced and Enter moves on.
- **PageTourTab** (F): §12.1.

---

## 15. Data visualisation

1. Draw charts by hand in SVG or HTML (Appendix E). No chart library.
2. **One axis.** Never two y-scales. Two measures of different scale are two charts.
3. Thin marks: columns at most 24px wide and 70% of their slot; 2px gaps between stacked segments; horizontal bars 6–16px tall.
4. **Data ends are rounded 4px**, square at the baseline. Legend swatches are 10px with 2px corners.
5. Gridlines `#393939` 1px; baseline `#6f6f6f`; axis labels 11px `mist-400` `tnum`. Three or four ticks from `niceTicks`.
6. A legend for two or more series, above the plot, in series order. One series: no legend.
7. Hover: dim the other columns to 45%, shade the slot with 5% white, and show a tooltip (`bg-ink-700`, 208px) with the slot, each series with its swatch and count, and a total under a hairline.
8. Every chart has `role="img"` with a sentence in `aria-label`, and a hidden table (`sr-only`) with the same numbers.
9. Clicking a mark opens the rows behind it.
10. Empty: write what is missing in the middle of the plot ("No paid payments in this window."), keep the axes.
11. Text never takes a series colour; values and labels stay in the text tokens.
12. Comparisons with an outside reference: a solid bar for our measured value (with a burst flare when it lands), a hollow bar (1.5px inset ring) for the reference, a log scale when values span seconds to days, and the reference's source under it.

---

## 16. Writing

### 16.1 Voice

- **Plain and exact.** Short sentences. Name the thing ("The merchant's wallet is credited in its own currency"), not a category ("Seamless cross-border experience").
- **Neutral and ready to be evaluated.** Describe the product as it is. Visitor-facing text never answers internal discussions or review comments, never sounds defensive, and never shows internal requirement IDs (no "GD-1", "AC-3").
- **Honest about what is real.** Say what is simulated, where figures come from, and what is an estimate ("Prices are simulated estimates, to be agreed upon with partners").
- No exclamation marks, no emoji, no superlatives, no marketing filler.

### 16.2 Mechanics

- Sentence case everywhere: titles, buttons, tabs, menu items. Uppercase only for 10–12px micro-labels and eyebrows.
- Buttons start with a verb and name the result: "Make the link", "Show results", "Reset all", "Show me around".
- Navigation labels are one word where possible: "Network", "Portal", "Data", "Settings".
- Every navigation item in the phone menu and side nav has a hint of 2–5 words: "Live figures", "Search and filter", "Who owes whom", "Tamper check".
- Page subtitles say what the page shows and how to use it: "Live figures for every merchant on the network, last 24 hours. Click any figure to see the payments behind it."
- Card subtitles say how to read the chart: "Each column is one time slot, split by the route that carried the money."
- Empty states say what to do next. Errors say what happened and offer "Try again".
- State labels are words a non-specialist understands ("Payer reviewing", "Checking", "Refunded"); machine names appear only in mono, on request.
- Figures carry their unit and their source; notes under figures say how they were measured ("In US dollars, at each central bank's buying rate").

---

## 17. Accessibility

- Contrast: §3.2 and §3.6. Body text at least 4.5:1; large text, icons, focus rings and control edges at least 3:1.
- Focus: §7.1, visible on every control; dialogs trap focus; the tour card takes focus each step; Escape closes overlays and the tour.
- Semantics: one `h1` per page; landmarks (`header`, `nav` with `aria-label`, `main`, `aside`); `aria-current="page"`; `role="alert"` only for errors; labels on every field (visible or `aria-label`); icon-only buttons have `aria-label` and a tooltip.
- Charts: §15.8.
- Status never by colour alone: §3.4.
- Motion: §9.4.
- Privacy in analytics: if the portal logs clicks or input, mark sensitive elements with `data-private="<what it is>"` (PIN keys, invitation numbers): log that a private control was used, never its value or screen position.
- Minimum width 320px; nothing may overflow sideways at 390px.

---

## 18. Responsive rules

1. Design at 390, 768, 1024, 1280 and 1536; check 1800.
2. Phones: one column; navigation goes into the menu sheet; secondary filters go into a side sheet with a count ("Filters 2"); tables become card lists; multi-pane stages become tabs; sticky strips replace side bars.
3. Rails (segmented controls, tab strips, chip rows) scroll sideways without a scroll bar (`.no-bar`) rather than wrap.
4. Grids step up: 1 → 2 (sm/md) → 3–4 (lg/xl). Hairline grids handle their own borders at each step.
5. Large type steps down at the breakpoints given in §4.2; never scale type with viewport units.
6. Dialogs rise from the bottom on phones and keep their main action stuck to the bottom edge.

---

## 19. Do and don't

| Do | Don't |
|---|---|
| Step layers (900 → 850 → 750) to show depth | Put shadows on resting cards |
| Keep every corner square | Round cards, buttons, inputs or dialogs |
| One primary button per view | Two blue buttons side by side |
| Split touching tiles with `gap-px` on a darker parent | Draw borders around each tile |
| Put the icon on the right edge of a button | Centre a short label in a wide button |
| Use flares only as §8 places them | Add gradients, glows or illustrations elsewhere |
| Light (300) weight for big type and figures | Bold headings |
| `tnum` on every changing number | Proportional digits in tables and tiles |
| Say where each figure comes from | Show a figure without a source or a "simulated" mark |
| Neutral, plain sentences | Defensive notes, jargon, requirement IDs, exclamation marks |
| Status with a word and a colour | Colour-only status |
| Series colours in fixed order | Re-colour series when a filter changes |
| Tables become cards on phones | Sideways-scrolling tables as the phone layout |
| Lucide icons at the sizes in §10 | Mix icon sets or use emoji as icons |

---

## 20. Extending the system

When a new component is unavoidable:

1. Build it on a Base UI part if one exists (accessibility comes with it).
2. Use only tokens from §3–§6. Its resting surface is a layer step; its hover is the next step; its focus is §7.1.
3. Use a height from §5.2 and a type role from §4.2.
4. If it floats, give it `.edge-flare` and the matching shadow from §6.3. If it does not float, no shadow and no flare.
5. Write its labels per §16. Add it to this document with its classes and its rules.

---

## 21. Review checklist (run before calling a page done)

**Look**
- [ ] Page background `ink-900`; cards `ink-850`; no colours outside §3.
- [ ] No rounded corners except pills, data ends and device mock-ups.
- [ ] One primary button per view; icons on the right edge of buttons.
- [ ] Touching tiles use the hairline grid.
- [ ] Big type and figures in Light (300) with `tnum`.
- [ ] Flares only where §8 places them; one breathing flare at rest.
- [ ] Floating surfaces have `.edge-flare` and their §6.3 shadow; resting surfaces have neither.

**Placement**
- [ ] Header: brand and nav left, the two main actions centred, badge, utilities and account right, page-tour tab hanging under the right edge.
- [ ] Page starts with its title block (breadcrumb, H1, one-line sub, actions right).
- [ ] Filters sit in one bar directly above what they filter.
- [ ] Back office uses the 264px side bar and the "Showing" scope picker.
- [ ] Footnote under figures says how they were measured.

**Behaviour**
- [ ] Every control has hover, focus, disabled and busy states per §7.
- [ ] Every figure and chart mark opens the rows behind it.
- [ ] Loading uses skeletons; empty and error states say what to do.
- [ ] Toasts for results of actions; inline "Saving…/Saved" for settings.
- [ ] First-visit card once per browser; page tour replayable.

**Words**
- [ ] Sentence case; verbs on buttons; hints in menus.
- [ ] Neutral, no internal IDs, nothing defensive.
- [ ] Units, sources and "simulated" marks on figures.

**Access and fit**
- [ ] Contrast per §3.2; `mist-500` only on 900 or 850.
- [ ] Keyboard: everything reachable, visible focus, Escape closes overlays.
- [ ] Charts have an `aria-label` and a hidden table.
- [ ] Reduced motion stops every loop.
- [ ] No sideways overflow at 390px; tables become cards below md.

---

## 22. Starter: wiring a new portal

```tsx
// src/main.tsx (after the imports in §2.3)
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { createBrowserRouter, RouterProvider } from 'react-router';
import { PlayCircle, RotateCcw, Sparkles, UserRound, Users } from 'lucide-react';
import { Shell, AccountMenu } from './app/shell';
import { Wordmark } from './app/Logo';
import { EnvBadge } from './ui/primitives';
import { Tip } from './ui/kit';
import Home from './pages/Home';
import Dashboard from './pages/Dashboard';

const NAME = 'ACME';
const LINE = 'Operations Portal';
document.title = `${NAME} · ${LINE}`;

const shell = (
  <Shell
    brand={<Wordmark name={NAME} sub={LINE} />}
    name={NAME}
    line={LINE}
    front={[{ to: '/network', label: 'Network', hint: 'Everything live, on a map' }]}
    back={{ label: 'Back office', items: [
      { to: '/portal', label: 'Portal', hint: 'Records, reports, audit' },
      { to: '/data', label: 'Data', hint: 'Every figure and its source' },
      { to: '/settings', label: 'Settings', hint: 'The simulated values' },
    ] }}
    secondary={{ to: '/tour', label: 'Tour', icon: PlayCircle }}
    primary={{ to: '/demo', label: 'Demo', icon: Sparkles }}
    badge={<EnvBadge />}
    badgeCompact={<EnvBadge compact />}
    utilities={
      <Tip content="Start a new session with fresh simulated data">
        <button className="flex h-12 cursor-pointer items-center gap-2 px-3 text-sm text-mist-300 outline-none hover:bg-ink-800 hover:text-mist-100 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white xl:px-4">
          <RotateCcw size={16} /> <span className="hidden xl:inline">Reset demo</span>
        </button>
      </Tip>
    }
    account={<AccountMenu name="Owner" icon={UserRound} items={[{ label: 'Visitors', icon: Users, onSelect: () => router.navigate('/admin') }]} />}
    menuFooter={<EnvBadge />}
  />
);

const router = createBrowserRouter([
  { path: '/', element: shell, children: [
    { index: true, element: <Home /> },
    { path: 'portal', element: <Dashboard /> },
  ] },
]);

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <RouterProvider router={router} />
  </StrictMode>,
);
```

```tsx
// src/pages/Dashboard.tsx: a back-office page from the patterns
import { Info, LayoutDashboard, ListOrdered } from 'lucide-react';
import { BackOfficeLayout, CardHead, FilterBar, Footnote, Kpi, LiveStamp, Mini, MiniStrip, PageTitle } from '../ui/patterns';
import { Segmented } from '../ui/kit';
import { Card } from '../ui/primitives';
import { ColumnChart } from '../ui/charts';

export default function Dashboard() {
  return (
    <BackOfficeLayout
      items={[
        { to: '/portal', label: 'Dashboard', icon: LayoutDashboard, end: true, hint: 'Live figures' },
        { to: '/portal/records', label: 'Records', icon: ListOrdered, hint: 'Search and filter' },
      ]}
      note="The back office reads the system's own records."
    >
      <PageTitle section="Back office" title="Dashboard" sub="Live figures, last 24 hours. Click any figure to see the records behind it." right={<LiveStamp at="14:05:22" />} />
      <FilterBar
        timeWindow={<Segmented hideLabel label="Time window" size="sm" value="24h" onChange={() => {}} options={[{ value: '1h', label: 'Last hour' }, { value: '24h', label: '24 hours' }, { value: '7d', label: '7 days' }]} />}
        fields={() => null}
        active={0}
        onClear={() => {}}
      />
      <div className="grid grid-cols-2 gap-px bg-ink-750 xl:grid-cols-4">
        <Kpi label="Completed" value="1,284" note="97% of finished records" onClick={() => {}} />
        <Kpi label="Value" value="$412,880" note="In US dollars" />
        <Kpi label="Median time" value="41 s" note="9 in 10 within 58 s" />
        <Kpi label="Average cost" value="1.42%" />
      </div>
      <MiniStrip>
        <Mini label="In flight" value={3} onClick={() => {}} />
        <Mini label="Reversed" value={12} tone="bad" />
      </MiniStrip>
      <Card className="mt-6 p-4">
        <CardHead title="Completed over time" sub="Each column is one time slot." />
        <ColumnChart title="Completed per slot" points={[]} series={[{ key: 'a', label: 'All', color: '#4589ff' }]} />
      </Card>
      <Footnote icon={<Info size={14} />}>Measured on the simulated network.</Footnote>
    </BackOfficeLayout>
  );
}
```

Wire the page tour with `Coach` (Appendix H): keep the step list in a small zustand store, put `data-tour="…"` on the targets in the header, show `Coach` while a step is set, and start it from the first-visit card and from the `PageTourTab`.

```tsx
const STEPS = [
  { targets: ['nav-demo'], title: 'Demo: try it yourself', text: 'One sentence on what happens there.', to: '/demo', go: 'Open the demo' },
  { targets: ['nav-backoffice'], title: 'Back office: what an operator sees', text: 'Portal, Data and Settings.', to: '/portal', go: 'Open the portal' },
  { targets: ['page-tour'], title: 'Come back any time', text: 'This tour is under the header, top right.' },
];
// <Coach targets={s.targets} stepKey={`page-${i}`} index={i} total={STEPS.length} kicker="Page tour"
//        title={s.title} text={s.text} top={0} scroll={false} onEscape={finish}
//        actions={<><CoachButton primary onClick={next}>Next</CoachButton> … </>} />
```

---

# Appendices: source files

Copy each file to the path in its heading. They depend only on the packages in §2.1.

## Appendix A · `src/ui/index.css`

Theme tokens, base styles, the data table, flares and motion.

```css
@import "tailwindcss";

/*
  Portal UI standard: the theme.
  IBM Carbon, Gray 100 (dark) theme, remapped onto Tailwind v4 colour names, so
  every utility (emerald, rose, amber, sky, violet, blue, orange) draws Carbon colours.
  Corners are square. Light (the "flare") is the only ornament.
*/
@theme {
  --font-sans: "IBM Plex Sans", ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif;
  --font-mono: "IBM Plex Mono", ui-monospace, "SFMono-Regular", Menlo, monospace;
  --font-app: "Inter Variable", ui-sans-serif, system-ui, -apple-system, sans-serif;

  /* Layers: backdrop, page, layer 01, hover, layer 02, layer 03, strong rule, control border */
  --color-ink-950: #0b0b0b;
  --color-ink-900: #161616;
  --color-ink-850: #262626;
  --color-ink-800: #2c2c2c;
  --color-ink-750: #393939;
  --color-ink-700: #474747;
  --color-ink-600: #525252;
  --color-ink-500: #6f6f6f;
  /* Text: helper, secondary, strong secondary, primary */
  --color-mist-500: #8d8d8d;
  --color-mist-400: #a8a8a8;
  --color-mist-300: #c6c6c6;
  --color-mist-200: #e0e0e0;
  --color-mist-100: #f4f4f4;

  /* Interactive (Carbon blue) */
  --color-accent: #4589ff;
  --color-accent-strong: #0f62fe;
  --color-accent-soft: #4589ff26;
  --color-link: #78a9ff;

  /* Data series, in this order (Carbon data-visualisation palette, dark theme) */
  --color-series-1: #be95ff;
  --color-series-2: #33b1ff;
  --color-series-3: #f1c21b;
  --color-series-4: #ff7eb6;

  --color-success: #42be65;
  --color-warn: #f1c21b;
  --color-danger: #fa4d56;

  /* Carbon palettes behind Tailwind's names */
  --color-emerald-100: #defbe6;
  --color-emerald-200: #a7f0ba;
  --color-emerald-300: #6fdc8c;
  --color-emerald-400: #42be65;
  --color-emerald-500: #24a148;
  --color-emerald-600: #198038;
  --color-emerald-700: #0e6027;
  --color-rose-100: #fff1f1;
  --color-rose-200: #ffd7d9;
  --color-rose-300: #ffb3b8;
  --color-rose-400: #ff8389;
  --color-rose-500: #fa4d56;
  --color-rose-600: #da1e28;
  --color-amber-100: #fcf4d6;
  --color-amber-200: #fddc69;
  --color-amber-300: #f1c21b;
  --color-amber-400: #f1c21b;
  --color-amber-500: #d2a106;
  --color-sky-100: #e5f6ff;
  --color-sky-200: #bae6ff;
  --color-sky-300: #82cfff;
  --color-sky-400: #33b1ff;
  --color-sky-500: #1192e8;
  --color-violet-100: #f6f2ff;
  --color-violet-200: #e8daff;
  --color-violet-300: #d4bbff;
  --color-violet-400: #be95ff;
  --color-violet-500: #a56eff;
  --color-orange-200: #ffd9be;
  --color-orange-300: #ffb784;
  --color-orange-400: #ff832b;
  --color-blue-200: #d0e2ff;
  --color-blue-300: #a6c8ff;
  --color-blue-400: #78a9ff;
  --color-blue-500: #4589ff;
  --color-blue-600: #0f62fe;

  /* Square corners everywhere (rounded-full still makes pills and dots) */
  --radius-xs: 0px;
  --radius-sm: 0px;
  --radius-md: 0px;
  --radius-lg: 0px;
  --radius-xl: 0px;
  --radius-2xl: 0px;
  --radius-3xl: 0px;

  --ease-productive: cubic-bezier(0.2, 0, 0.38, 0.9);
  --ease-expressive: cubic-bezier(0.4, 0.14, 0.3, 1);
}

:root {
  color-scheme: dark;
  background: var(--color-ink-900);
  color: var(--color-mist-100);
  font-family: var(--font-sans);
  letter-spacing: 0.16px;
  -webkit-font-smoothing: antialiased;
  -moz-osx-font-smoothing: grayscale;
}

body { margin: 0; min-width: 320px; overflow-x: hidden; }

.tnum { font-variant-numeric: tabular-nums; }

/* Focus: a 2px inset white ring on dark. */
:focus-visible { outline: 2px solid #ffffff; outline-offset: -2px; }

::selection { background: #4589ff66; }

.scroll-thin { scrollbar-width: thin; scrollbar-color: #525252 transparent; }

/* Data table. In the components layer, so a cell's own utilities still win. */
@layer components {
  .ctable { width: 100%; border-collapse: collapse; font-size: 14px; line-height: 18px; }
  .ctable > thead > tr { background: var(--color-ink-750); }
  .ctable > thead > tr > th { height: 48px; padding: 0 16px; text-align: left; font-weight: 600; color: var(--color-mist-100); white-space: nowrap; }
  .ctable > tbody > tr > td { height: 48px; padding: 0 16px; border-top: 1px solid var(--color-ink-750); color: var(--color-mist-300); }
  .ctable > tbody > tr:hover > td { background: var(--color-ink-800); }
  .ctable.compact > thead > tr > th, .ctable.compact > tbody > tr > td { height: 40px; }
  .ctable.xs > thead > tr > th, .ctable.xs > tbody > tr > td { height: 32px; }
}

/* A device mock-up (another company's app shown inside the portal): its own font and rounded corners. */
.device-ui {
  font-family: var(--font-app);
  letter-spacing: 0;
  font-feature-settings: "cv11", "ss01";
  --radius-xs: 0.125rem;
  --radius-sm: 0.25rem;
  --radius-md: 0.375rem;
  --radius-lg: 0.5rem;
  --radius-xl: 0.75rem;
  --radius-2xl: 1rem;
  --radius-3xl: 1.5rem;
}

/* Page background for heroes and dialogs: flat gray with a faint 32px grid. */
.grid-bg {
  background-image:
    linear-gradient(#ffffff05 1px, transparent 1px),
    linear-gradient(90deg, #ffffff05 1px, transparent 1px);
  background-size: 32px 32px, 32px 32px;
}

@keyframes shimmer { 0% { background-position: -200% 0 } 100% { background-position: 200% 0 } }
.skeleton {
  background: linear-gradient(90deg, #262626 25%, #333333 37%, #262626 63%);
  background-size: 400% 100%;
  animation: shimmer 1.4s ease infinite;
}

@keyframes pulse-ring { 0% { transform: scale(.8); opacity: .7 } 100% { transform: scale(2.4); opacity: 0 } }
.pulse-ring::after {
  content: ""; position: absolute; inset: 0; border-radius: 9999px; background: currentColor;
  animation: pulse-ring 1.6s cubic-bezier(.2,.6,.3,1) infinite;
}

/* ---- Flares: the one decorative accent ---------------------------------- */

/* A lens flare: bright core, anamorphic streak. Place it on a point with left/top. */
.flare {
  position: absolute;
  pointer-events: none;
  width: 0;
  height: 0;
  --flare: 120, 169, 255;
  --flare-size: 1;
}
.flare::before {
  content: "";
  position: absolute;
  left: calc(-180px * var(--flare-size));
  top: -1px;
  width: calc(360px * var(--flare-size));
  height: 2px;
  background: linear-gradient(90deg, transparent, rgba(var(--flare), 0.15) 20%, rgba(255, 255, 255, 0.9) 50%, rgba(var(--flare), 0.15) 80%, transparent);
  filter: blur(0.6px);
}
.flare::after {
  content: "";
  position: absolute;
  left: calc(-28px * var(--flare-size));
  top: calc(-28px * var(--flare-size));
  width: calc(56px * var(--flare-size));
  height: calc(56px * var(--flare-size));
  border-radius: 9999px;
  background: radial-gradient(circle, rgba(255, 255, 255, 0.95) 0 6%, rgba(var(--flare), 0.55) 14%, rgba(var(--flare), 0.12) 38%, transparent 70%);
}
@keyframes flare-breathe { 0%, 100% { opacity: .85; transform: scaleX(1) } 50% { opacity: 1; transform: scaleX(1.15) } }
.flare-live::before { animation: flare-breathe 4s var(--ease-expressive) infinite; }

/* A thin light line along the top edge, like light catching a panel. */
.edge-flare { position: relative; }
.edge-flare::after {
  content: "";
  position: absolute;
  left: 0;
  right: 0;
  top: -1px;
  height: 1px;
  background: linear-gradient(90deg, transparent, rgba(120, 169, 255, 0.0) 10%, rgba(166, 200, 255, 0.85) 50%, rgba(120, 169, 255, 0.0) 90%, transparent);
  pointer-events: none;
}
.edge-flare-success::after {
  background: linear-gradient(90deg, transparent, rgba(66, 190, 101, 0) 10%, rgba(167, 240, 186, 0.9) 50%, rgba(66, 190, 101, 0) 90%, transparent);
}

/* Direction of flow along a dashed line (maps, diagrams). */
@keyframes dash-flow { to { stroke-dashoffset: -24 } }
.dash-flow { animation: dash-flow 2.2s linear infinite; }

/* A one-shot burst for success moments. */
@keyframes flare-burst {
  0% { opacity: 0; transform: scaleX(0.2) }
  18% { opacity: 1; transform: scaleX(1) }
  100% { opacity: 0; transform: scaleX(1.6) }
}
.flare-burst::before, .flare-burst::after { animation: flare-burst 1.6s var(--ease-expressive) forwards; }

/* ---- The one main call to action in the header -------------------------- */
@keyframes cta-glow {
  0%, 100% { box-shadow: 0 0 0 0 rgba(69, 137, 255, 0.0), 0 0 14px 0 rgba(69, 137, 255, 0.35); }
  50% { box-shadow: 0 0 0 4px rgba(69, 137, 255, 0.18), 0 0 22px 2px rgba(69, 137, 255, 0.55); }
}
.cta-glow { animation: cta-glow 2.8s var(--ease-expressive) infinite; }
.cta-glow:focus-visible { animation: none; box-shadow: 0 0 0 2px #161616, 0 0 0 4px #ffffff; }
.cta-glow::before {
  content: ""; position: absolute; inset: 0; pointer-events: none;
  background: linear-gradient(110deg, transparent 30%, rgba(255,255,255,0.28) 50%, transparent 70%);
  background-size: 250% 100%; background-position: 150% 0;
  animation: cta-sheen 5s var(--ease-expressive) infinite;
}
@keyframes cta-sheen { 0%, 70% { background-position: 150% 0 } 100% { background-position: -100% 0 } }

/* A short pulse when a step is reached. */
@keyframes step-hit { 0% { transform: scale(1) } 40% { transform: scale(1.12) } 100% { transform: scale(1) } }
.step-hit { animation: step-hit 0.5s var(--ease-expressive); }

/* No scroll bar on horizontal chip rails and tab strips. */
.no-bar { scrollbar-width: none; }
.no-bar::-webkit-scrollbar { display: none; }

/* Reduced motion: the system setting, and the site's own switch (<html data-motion="reduced">). */
@media (prefers-reduced-motion: reduce) {
  *, *::before, *::after { animation-duration: 0.01ms !important; animation-iteration-count: 1 !important; transition-duration: 0.01ms !important; scroll-behavior: auto !important; }
}
:root[data-motion="reduced"] *, :root[data-motion="reduced"] *::before, :root[data-motion="reduced"] *::after {
  animation-duration: 0.01ms !important; animation-iteration-count: 1 !important; transition-duration: 0.01ms !important; scroll-behavior: auto !important;
}
```

## Appendix B · `src/ui/primitives.tsx`

Small building blocks.

```tsx
/**
 * Small building blocks: class joiner, environment badge, chips, tags, status, card,
 * button, skeleton, empty and error states, check row.
 */
import type { ReactNode, ButtonHTMLAttributes, HTMLAttributes } from 'react';
import { AlertTriangle, FlaskConical, Inbox, Loader2 } from 'lucide-react';
import { Button as BaseButton } from '@base-ui/react/button';
import { PreviewCard } from '@base-ui/react/preview-card';

export function cx(...c: (string | false | null | undefined)[]) {
  return c.filter(Boolean).join(' ');
}

/** The environment badge (amber outline pill), on every page while the data is not real. */
export function EnvBadge({
  text = 'Simulated network, no real money',
  short = 'Simulated',
  compact = false,
  title = 'Every account, balance and record here is simulated.',
}: {
  text?: string;
  short?: string;
  compact?: boolean;
  title?: string;
}) {
  return (
    <span
      className="inline-flex h-6 items-center gap-1.5 rounded-full border border-amber-400/70 px-2.5 text-xs font-medium tracking-[0.32px] text-amber-200"
      title={title}
    >
      <FlaskConical size={12} aria-hidden />
      {compact ? short : text}
    </span>
  );
}

/** A source ID beside a figure: previews its source on hover, links to the source list. */
export function SourceChip({
  id,
  title,
  publisher,
  published,
  kindLabel = 'Source',
  listHref,
  url,
  simulated = false,
  className = '',
}: {
  id: string;
  title: string;
  publisher?: string;
  published?: string;
  kindLabel?: string;
  listHref: string;
  url?: string;
  simulated?: boolean;
  className?: string;
}) {
  const chip = simulated ? (
    <a
      href={listHref}
      className={cx('inline-flex h-5 items-center whitespace-nowrap rounded-full border border-amber-400/60 px-2 text-[10.5px] font-semibold tracking-[0.32px] text-amber-200 hover:bg-amber-400/15', className)}
    />
  ) : (
    <a href={listHref} className={cx('inline-flex h-5 items-center rounded-full bg-ink-750 px-2 font-mono text-[10.5px] font-medium text-mist-200 hover:bg-ink-700 hover:text-white', className)} />
  );
  return (
    <PreviewCard.Root>
      <PreviewCard.Trigger render={chip} delay={250}>
        {simulated ? 'SIMULATED' : id}
      </PreviewCard.Trigger>
      <PreviewCard.Portal>
        <PreviewCard.Positioner sideOffset={8} className="z-[95]">
          <PreviewCard.Popup className="edge-flare w-80 bg-ink-750 p-4 text-left shadow-[0_4px_16px_rgba(0,0,0,0.5)] transition-opacity duration-100 data-ending-style:opacity-0 data-starting-style:opacity-0">
            <div className="mb-1 flex items-center gap-2 text-xs text-mist-400">
              <span className="font-mono text-mist-200">{id}</span>
              <span>·</span>
              <span>{simulated ? 'Simulated' : kindLabel}</span>
            </div>
            <div className="text-sm font-semibold leading-5 text-mist-100">{title}</div>
            {publisher && (
              <div className="mt-1 text-xs leading-4 text-mist-300">
                {publisher}
                {published ? `, ${published}` : ''}
              </div>
            )}
            <div className="mt-3 flex flex-wrap gap-x-4 gap-y-1 text-xs">
              <a href={listHref} className="text-link hover:underline">
                Open in the source list →
              </a>
              {url && (
                <a href={url} target="_blank" rel="noreferrer" className="text-link hover:underline">
                  Open the source ↗
                </a>
              )}
            </div>
          </PreviewCard.Popup>
        </PreviewCard.Positioner>
      </PreviewCard.Portal>
    </PreviewCard.Root>
  );
}

/** Series colours, in their fixed order. A series keeps its colour wherever it appears. */
export const SERIES = ['#be95ff', '#33b1ff', '#f1c21b', '#ff7eb6'] as const;

/** A pill naming one series (a route, a channel, a product): its colour, tinted. */
export function SeriesChip({ color, label, size = 'md' }: { color: string; label: ReactNode; size?: 'sm' | 'md' }) {
  return (
    <span
      className={cx('inline-flex items-center gap-1.5 whitespace-nowrap rounded-full font-medium tracking-[0.16px]', size === 'sm' ? 'h-5 px-2 text-[11px]' : 'h-6 px-2.5 text-xs')}
      style={{ color, background: color + '1f', boxShadow: `inset 0 0 0 1px ${color}40` }}
    >
      <span className="h-1.5 w-1.5 rotate-45" style={{ background: color }} />
      {label}
    </span>
  );
}

/* Tag colours: [background, text]. Every pair is above 8.5:1. */
const TAG = {
  gray: 'bg-ink-750 text-mist-200',
  blue: 'bg-[#002d9c] text-blue-200',
  green: 'bg-[#044317] text-emerald-200',
  red: 'bg-[#750e13] text-rose-200',
  purple: 'bg-[#491d8b] text-violet-200',
  cyan: 'bg-[#003a6d] text-sky-200',
  yellow: 'bg-[#483700] text-amber-200',
  orange: 'bg-[#5e2900] text-orange-200',
} as const;
export type TagColor = keyof typeof TAG;

export function Tag({ color = 'gray', children, className = '', title }: { color?: TagColor; children: ReactNode; className?: string; title?: string }) {
  return (
    <span title={title} className={cx('inline-flex h-6 items-center gap-1 whitespace-nowrap rounded-full px-2.5 text-xs font-normal tracking-[0.32px]', TAG[color], className)}>
      {children}
    </span>
  );
}

/**
 * One word per state, one colour per meaning. Waiting = cyan, someone is looking = purple,
 * in progress = yellow, checking = orange, done = green, reversed = red, ended = gray.
 */
export type StatusMap = Record<string, { label: string; color: TagColor }>;
export const STATUS: StatusMap = {
  CREATED: { label: 'Waiting', color: 'cyan' },
  REVIEWING: { label: 'Reviewing', color: 'purple' },
  IN_PROGRESS: { label: 'In progress', color: 'yellow' },
  UNKNOWN: { label: 'Checking', color: 'orange' },
  DONE: { label: 'Done', color: 'green' },
  REVERSED: { label: 'Reversed', color: 'red' },
  EXPIRED: { label: 'Expired', color: 'gray' },
  CANCELLED: { label: 'Cancelled', color: 'gray' },
};

export function StatusChip({ state, map = STATUS, raw = false }: { state?: string | null; map?: StatusMap; raw?: boolean }) {
  if (!state) return null;
  const s = map[state] ?? { label: state, color: 'gray' as TagColor };
  return (
    <Tag color={s.color} className={raw ? 'font-mono text-[11px]' : ''}>
      {raw ? state : s.label}
    </Tag>
  );
}

/** A tile: one layer up from the page, square, no border, no shadow. */
export function Card({ children, className = '', ...rest }: { children: ReactNode; className?: string } & HTMLAttributes<HTMLDivElement>) {
  return (
    <div className={cx('bg-ink-850', className)} {...rest}>
      {children}
    </div>
  );
}

export type ButtonVariant = 'primary' | 'secondary' | 'tertiary' | 'ghost' | 'outline' | 'danger' | 'soft';

/** Buttons. Label on the left, icon on the right edge (justify-between). */
export function Button({
  children,
  variant = 'primary',
  size = 'md',
  className = '',
  busy = false,
  ...rest
}: { children: ReactNode; variant?: ButtonVariant; size?: 'sm' | 'md' | 'lg'; busy?: boolean } & ButtonHTMLAttributes<HTMLButtonElement>) {
  const v = {
    primary: 'bg-accent-strong text-white hover:bg-[#0050e6] active:bg-[#002d9c]',
    secondary: 'bg-ink-500 text-white hover:bg-[#5e5e5e] active:bg-ink-600',
    tertiary: 'text-white shadow-[inset_0_0_0_1px_#ffffff] hover:bg-mist-100 hover:text-ink-900',
    outline: 'text-white shadow-[inset_0_0_0_1px_#ffffff] hover:bg-mist-100 hover:text-ink-900',
    ghost: 'text-mist-100 hover:bg-ink-800',
    soft: 'bg-ink-750 text-mist-100 hover:bg-ink-700',
    danger: 'bg-rose-600 text-white hover:bg-[#b81921]',
  }[variant];
  const h = { sm: 'h-8 px-4', md: 'h-10 px-4', lg: 'h-12 px-4' }[size];
  return (
    <BaseButton
      className={cx(
        'inline-flex cursor-pointer items-center justify-between gap-4 whitespace-nowrap text-sm font-normal tracking-[0.16px] outline-none transition-colors duration-100',
        'focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white focus-visible:shadow-[inset_0_0_0_3px_#161616]',
        'disabled:cursor-not-allowed disabled:bg-ink-750 disabled:text-ink-500 disabled:shadow-none',
        h,
        v,
        className,
      )}
      disabled={busy || rest.disabled}
      focusableWhenDisabled={busy}
      {...(rest as Record<string, unknown>)}
    >
      {busy && <Loader2 size={16} className="animate-spin" />}
      {children}
    </BaseButton>
  );
}

export function Skeleton({ className = '' }: { className?: string }) {
  return <div className={cx('skeleton', className)} />;
}

export function Empty({ title, hint, icon }: { title: string; hint?: string; icon?: ReactNode }) {
  return (
    <div className="flex flex-col items-center justify-center gap-2 py-10 text-center">
      <div className="text-mist-500">{icon ?? <Inbox size={24} strokeWidth={1.5} />}</div>
      <div className="text-sm font-medium text-mist-300">{title}</div>
      {hint && <div className="max-w-sm text-xs text-mist-500">{hint}</div>}
    </div>
  );
}

export function ErrorState({ message, onRetry }: { message?: string; onRetry?: () => void }) {
  return (
    <div className="flex flex-col items-center justify-center gap-2 py-8 text-center">
      <AlertTriangle size={20} className="text-rose-500" />
      <div className="text-sm text-rose-200">{message ?? 'This could not be loaded.'}</div>
      {onRetry && (
        <button onClick={onRetry} className="text-xs font-medium text-mist-300 underline underline-offset-4 hover:text-white">
          Try again
        </button>
      )}
    </div>
  );
}

/** One check in a list of checks: passed, failed or not run yet. */
export function Check({ ok, label, detail }: { ok: boolean | null | undefined; label: string; detail?: ReactNode }) {
  return (
    <div className="flex items-start gap-2.5">
      <span
        className={cx(
          'mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center rounded-full text-[10px] font-bold',
          ok == null ? 'bg-ink-750 text-mist-500' : ok ? 'bg-emerald-400 text-ink-900' : 'bg-rose-500 text-white',
        )}
      >
        {ok == null ? '·' : ok ? '✓' : '!'}
      </span>
      <div>
        <div className="text-sm text-mist-100">{label}</div>
        {detail && <div className="text-xs text-mist-500">{detail}</div>}
      </div>
    </div>
  );
}
```

## Appendix C · `src/ui/kit.tsx`

Controls, overlays and feedback, on Base UI.

```tsx
/**
 * The component kit: Base UI (headless, accessible) parts styled after the
 * IBM Carbon Design System, Gray 100 theme. Pages use these, not native controls.
 */
import { type ReactNode, type ReactElement, useId } from 'react';
import { Accordion as BAccordion } from '@base-ui/react/accordion';
import { Collapsible } from '@base-ui/react/collapsible';
import { AlertDialog } from '@base-ui/react/alert-dialog';
import { Drawer } from '@base-ui/react/drawer';
import { Field } from '@base-ui/react/field';
import { Input } from '@base-ui/react/input';
import { Meter as BMeter } from '@base-ui/react/meter';
import { Radio } from '@base-ui/react/radio';
import { RadioGroup } from '@base-ui/react/radio-group';
import { ScrollArea } from '@base-ui/react/scroll-area';
import { Select as BSelect } from '@base-ui/react/select';
import { Separator } from '@base-ui/react/separator';
import { Switch } from '@base-ui/react/switch';
import { Tabs as BTabs } from '@base-ui/react/tabs';
import { Toast } from '@base-ui/react/toast';
import { Tooltip } from '@base-ui/react/tooltip';
import { Check, ChevronDown, X, CheckCircle2, AlertTriangle, Info, XCircle } from 'lucide-react';

function cx(...c: (string | false | null | undefined)[]) {
  return c.filter(Boolean).join(' ');
}

/* ---- Field label (Carbon label-01) ----------------------------------------- */

export function FieldLabel({ children, id, className }: { children: ReactNode; id?: string; className?: string }) {
  return (
    <div id={id} className={cx('mb-2 text-xs leading-4 tracking-[0.32px] text-mist-300', className)}>
      {children}
    </div>
  );
}

/* ---- Content switcher: single choice, radio semantics ---------------------- */

export type SegOption = { value: string; label: ReactNode; ariaLabel?: string; title?: string; dim?: boolean; disabled?: boolean; attrs?: Record<string, string> };

export function Segmented({
  label,
  value,
  onChange,
  options,
  size = 'md',
  testId,
  className,
  hideLabel,
}: {
  label: string;
  value: string | null;
  onChange: (v: string) => void;
  options: SegOption[];
  size?: 'sm' | 'md';
  testId?: string;
  className?: string;
  hideLabel?: boolean;
}) {
  const id = useId();
  return (
    <div data-testid={testId} className={cx('min-w-0 max-w-full', className)}>
      {!hideLabel && <FieldLabel id={id}>{label}</FieldLabel>}
      <RadioGroup
        aria-labelledby={hideLabel ? undefined : id}
        aria-label={hideLabel ? label : undefined}
        value={value ?? ''}
        onValueChange={(v) => onChange(String(v))}
        className="no-bar inline-flex max-w-full overflow-x-auto border border-ink-500"
      >
        {options.map((o, i) => (
          <Radio.Root
            key={o.value}
            value={o.value}
            disabled={o.disabled}
            aria-label={o.ariaLabel}
            title={o.title}
            {...(o.attrs ?? {})}
            className={cx(
              'relative flex cursor-pointer select-none items-center gap-1.5 whitespace-nowrap text-sm text-mist-300 outline-none transition-colors duration-100',
              size === 'sm' ? 'h-8 shrink-0 px-3' : 'h-10 shrink-0 px-3 sm:px-4',
              i > 0 && 'before:absolute before:left-0 before:top-2 before:bottom-2 before:w-px before:bg-ink-500 data-checked:before:hidden',
              'hover:bg-ink-800 hover:text-mist-100',
              'data-checked:bg-mist-100 data-checked:text-ink-900 data-checked:font-medium',
              'focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white data-checked:focus-visible:outline-accent-strong',
              'data-disabled:cursor-not-allowed data-disabled:text-ink-500',
              o.dim && 'opacity-50',
            )}
          >
            {o.label}
          </Radio.Root>
        ))}
      </RadioGroup>
    </div>
  );
}

/* ---- Dropdown --------------------------------------------------------------- */

export function Select<T extends string>({
  label,
  value,
  onChange,
  items,
  placeholder,
  className,
  testId,
  compact,
}: {
  label?: string;
  value: T | null;
  onChange: (v: T) => void;
  items: { value: T; label: ReactNode }[];
  placeholder?: string;
  className?: string;
  testId?: string;
  compact?: boolean;
}) {
  return (
    <BSelect.Root items={items} value={value} onValueChange={(v) => v != null && onChange(v as T)}>
      <div className={cx('flex flex-col', className)} data-testid={testId}>
        {label && <BSelect.Label className="mb-2 text-xs leading-4 tracking-[0.32px] text-mist-300">{label}</BSelect.Label>}
        <BSelect.Trigger className={cx(compact ? 'h-8 min-w-0 pl-3' : 'h-10 min-w-48 pl-4', 'flex cursor-pointer items-center justify-between gap-3 border-b border-ink-500 bg-ink-850 pr-3 text-left text-sm text-mist-100 outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white data-popup-open:bg-ink-800')}>
          <BSelect.Value className="truncate data-placeholder:text-mist-500" placeholder={placeholder} />
          <BSelect.Icon className="text-mist-100 transition-transform data-popup-open:rotate-180">
            <ChevronDown size={16} />
          </BSelect.Icon>
        </BSelect.Trigger>
      </div>
      <BSelect.Portal>
        <BSelect.Positioner className="z-[90] outline-none" sideOffset={0} alignItemWithTrigger={false}>
          <BSelect.Popup className="min-w-[var(--anchor-width)] origin-[var(--transform-origin)] bg-ink-850 shadow-[0_2px_6px_rgba(0,0,0,0.3)] outline-none transition-[opacity,transform] duration-100 data-ending-style:opacity-0 data-starting-style:-translate-y-1 data-starting-style:opacity-0">
            <BSelect.List className="max-h-[var(--available-height)] overflow-y-auto">
              {items.map((it) => (
                <BSelect.Item
                  key={it.value}
                  value={it.value}
                  className="group relative grid h-10 cursor-pointer grid-cols-[1fr_16px] items-center gap-3 px-4 text-sm text-mist-300 outline-none select-none data-highlighted:bg-ink-800 data-highlighted:text-mist-100 data-selected:bg-ink-750 data-selected:text-mist-100 [&+&]:before:absolute [&+&]:before:inset-x-4 [&+&]:before:top-0 [&+&]:before:h-px [&+&]:before:bg-ink-750 data-highlighted:before:hidden"
                >
                  <BSelect.ItemText className="truncate">{it.label}</BSelect.ItemText>
                  <BSelect.ItemIndicator>
                    <Check size={16} />
                  </BSelect.ItemIndicator>
                </BSelect.Item>
              ))}
            </BSelect.List>
          </BSelect.Popup>
        </BSelect.Positioner>
      </BSelect.Portal>
    </BSelect.Root>
  );
}

/* ---- Tabs (Carbon line tabs) ------------------------------------------------- */

export function Tabs({
  value,
  onChange,
  tabs,
  className,
  children,
  label,
}: {
  value: string;
  onChange?: (v: string) => void;
  tabs: { value: string; label: ReactNode; testId?: string }[];
  className?: string;
  children?: ReactNode;
  label: string;
}) {
  return (
    <BTabs.Root value={value} onValueChange={(v) => onChange?.(String(v))} className={className}>
      <BTabs.List aria-label={label} className="no-bar relative flex overflow-x-auto border-b border-ink-750">
        {tabs.map((t) => (
          <BTabs.Tab
            key={t.value}
            value={t.value}
            data-testid={t.testId}
            className="relative h-12 shrink-0 cursor-pointer whitespace-nowrap px-4 text-sm text-mist-300 outline-none transition-colors hover:text-mist-100 data-active:font-semibold data-active:text-mist-100 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white"
          >
            {t.label}
          </BTabs.Tab>
        ))}
        <BTabs.Indicator className="absolute bottom-[-1px] left-0 h-[2px] w-[var(--active-tab-width)] translate-x-[var(--active-tab-left)] bg-accent transition-[translate,width] duration-200 ease-[var(--ease-productive)]" />
      </BTabs.List>
      {children}
    </BTabs.Root>
  );
}
export const TabPanel = BTabs.Panel;

/* ---- Toggle (Carbon toggle: green when on) ----------------------------------- */

export function Toggle({
  checked,
  onChange,
  label,
  description,
  testId,
  disabled,
  stateText = true,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: ReactNode;
  description?: ReactNode;
  testId?: string;
  disabled?: boolean;
  stateText?: boolean;
}) {
  return (
    <label className={cx('flex cursor-pointer items-start justify-between gap-4', disabled && 'cursor-not-allowed opacity-50')}>
      <span className="min-w-0">
        <span className="block text-sm text-mist-100">{label}</span>
        {description && <span className="mt-0.5 block text-xs leading-4 text-mist-400">{description}</span>}
      </span>
      <span className="flex shrink-0 items-center gap-2">
        <Switch.Root
          checked={checked}
          onCheckedChange={(v) => onChange(v)}
          disabled={disabled}
          data-testid={testId}
          className="relative h-6 w-12 shrink-0 cursor-pointer rounded-full bg-ink-500 outline-none transition-colors duration-100 data-checked:bg-emerald-500 focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-white"
        >
          <Switch.Thumb className="absolute left-[3px] top-[3px] h-[18px] w-[18px] rounded-full bg-mist-100 transition-transform duration-100 ease-[var(--ease-productive)] data-checked:translate-x-6" />
        </Switch.Root>
        {stateText && <span className="w-6 text-sm text-mist-300">{checked ? 'On' : 'Off'}</span>}
      </span>
    </label>
  );
}

/* ---- Side panel (Drawer from the right) -------------------------------------- */

export function SidePanel({
  open,
  onOpenChange,
  title,
  description,
  children,
  testId,
  width = 420,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  title: ReactNode;
  description?: ReactNode;
  children: ReactNode;
  testId?: string;
  width?: number;
}) {
  return (
    <Drawer.Root open={open} onOpenChange={onOpenChange} swipeDirection="right">
      <Drawer.Portal>
        <Drawer.Backdrop className="fixed inset-0 z-[80] bg-ink-950/60 transition-opacity duration-200 data-ending-style:opacity-0 data-starting-style:opacity-0" />
        <Drawer.Viewport className="fixed inset-0 z-[81] flex items-stretch justify-end">
          <Drawer.Popup
            data-testid={testId}
            style={{ width }}
            className="edge-flare flex h-full max-w-full flex-col border-l border-ink-750 bg-ink-850 text-mist-100 outline-none shadow-[-8px_0_24px_rgba(0,0,0,0.45)] [transform:translateX(var(--drawer-swipe-movement-x))] transition-transform duration-[240ms] ease-[var(--ease-expressive)] data-ending-style:[transform:translateX(100%)] data-starting-style:[transform:translateX(100%)]"
          >
            <div className="flex items-start justify-between gap-4 border-b border-ink-750 px-6 py-5">
              <div>
                <Drawer.Title className="text-xl font-normal leading-7 text-mist-100">{title}</Drawer.Title>
                {description && <Drawer.Description className="mt-1 text-sm text-mist-400">{description}</Drawer.Description>}
              </div>
              <Drawer.Close aria-label="Close" className="-mr-3 -mt-2 flex h-10 w-10 cursor-pointer items-center justify-center text-mist-100 hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
                <X size={18} />
              </Drawer.Close>
            </div>
            <Drawer.Content className="scroll-thin flex-1 overflow-y-auto">{children}</Drawer.Content>
          </Drawer.Popup>
        </Drawer.Viewport>
      </Drawer.Portal>
    </Drawer.Root>
  );
}

/* ---- Modal (Carbon modal with full-bleed footer buttons) --------------------- */

export function ConfirmModal({
  open,
  onOpenChange,
  label,
  title,
  children,
  confirm,
  onConfirm,
  busy,
  danger,
  confirmTestId,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  label?: string;
  title: ReactNode;
  children: ReactNode;
  confirm: string;
  onConfirm: () => void;
  busy?: boolean;
  danger?: boolean;
  confirmTestId?: string;
}) {
  return (
    <AlertDialog.Root open={open} onOpenChange={onOpenChange}>
      <AlertDialog.Portal>
        <AlertDialog.Backdrop className="fixed inset-0 z-[80] bg-ink-950/70 transition-opacity duration-200 data-ending-style:opacity-0 data-starting-style:opacity-0" />
        <AlertDialog.Viewport className="fixed inset-0 z-[81] flex items-center justify-center p-6">
          <AlertDialog.Popup className="edge-flare w-full max-w-[560px] bg-ink-850 text-mist-100 outline-none shadow-[0_8px_32px_rgba(0,0,0,0.5)] transition-[opacity,transform] duration-200 ease-[var(--ease-expressive)] data-ending-style:translate-y-2 data-ending-style:opacity-0 data-starting-style:translate-y-2 data-starting-style:opacity-0">
            <div className="px-6 pb-8 pt-5">
              {label && <div className="mb-1 text-xs text-mist-400">{label}</div>}
              <AlertDialog.Title className="text-xl font-normal leading-7">{title}</AlertDialog.Title>
              <AlertDialog.Description render={<div />} className="mt-4 text-sm leading-5 text-mist-300">
                {children}
              </AlertDialog.Description>
            </div>
            <div className="grid h-16 grid-cols-2">
              <AlertDialog.Close className="cursor-pointer bg-ink-500 px-4 pb-6 pt-3 text-left text-sm text-white hover:bg-ink-600 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
                Cancel
              </AlertDialog.Close>
              <button
                onClick={onConfirm}
                disabled={busy}
                data-testid={confirmTestId}
                className={cx(
                  'cursor-pointer px-4 pb-6 pt-3 text-left text-sm text-white disabled:cursor-wait disabled:opacity-70 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white',
                  danger ? 'bg-rose-600 hover:bg-[#b81921]' : 'bg-accent-strong hover:bg-[#0050e6]',
                )}
              >
                {busy ? 'Working…' : confirm}
              </button>
            </div>
          </AlertDialog.Popup>
        </AlertDialog.Viewport>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}

/* ---- Tooltip (Carbon: inverse surface) ---------------------------------------- */

export const TooltipProvider = Tooltip.Provider;

export function Tip({ content, children, side = 'bottom' }: { content: ReactNode; children: ReactElement; side?: 'top' | 'bottom' | 'left' | 'right' }) {
  return (
    <Tooltip.Root>
      <Tooltip.Trigger render={children} />
      <Tooltip.Portal>
        <Tooltip.Positioner side={side} sideOffset={8} className="z-[95]">
          <Tooltip.Popup className="max-w-72 bg-mist-100 px-4 py-2 text-xs leading-4 tracking-[0.32px] text-ink-900 shadow-[0_2px_6px_rgba(0,0,0,0.3)] transition-opacity duration-100 data-ending-style:opacity-0 data-starting-style:opacity-0">
            {content}
            <Tooltip.Arrow className="data-[side=bottom]:-top-1.5 data-[side=top]:-bottom-1.5 data-[side=left]:-right-1.5 data-[side=right]:-left-1.5">
              <span className="block h-2 w-2 rotate-45 bg-mist-100" />
            </Tooltip.Arrow>
          </Tooltip.Popup>
        </Tooltip.Positioner>
      </Tooltip.Portal>
    </Tooltip.Root>
  );
}

/* ---- Notifications: inline and toast ------------------------------------------ */

type Kind = 'success' | 'error' | 'warning' | 'info';
const KIND: Record<Kind, { bar: string; icon: ReactNode }> = {
  success: { bar: 'border-l-emerald-400', icon: <CheckCircle2 size={20} className="text-emerald-400" /> },
  error: { bar: 'border-l-rose-500', icon: <XCircle size={20} className="text-rose-500" /> },
  warning: { bar: 'border-l-amber-400', icon: <AlertTriangle size={20} className="text-amber-400" /> },
  info: { bar: 'border-l-blue-400', icon: <Info size={20} className="text-blue-400" /> },
};

export function Notice({ kind = 'info', title, children, className, action }: { kind?: Kind; title?: ReactNode; children?: ReactNode; className?: string; action?: ReactNode }) {
  return (
    <div role={kind === 'error' ? 'alert' : 'status'} className={cx('flex items-start gap-3 border-l-[3px] bg-ink-750 py-3 pl-3.5 pr-4 text-sm', KIND[kind].bar, className)}>
      <span className="mt-px shrink-0">{KIND[kind].icon}</span>
      <div className="min-w-0 flex-1 leading-5">
        {title && <span className="font-semibold text-mist-100">{title} </span>}
        <span className="text-mist-300">{children}</span>
      </div>
      {action}
    </div>
  );
}

export const toasts = Toast.createToastManager();

export function notify(kind: Kind, title: string, description?: string) {
  toasts.add({ title, description, type: kind, timeout: 5000 });
}

function ToastList() {
  const { toasts: list } = Toast.useToastManager();
  return list.map((t) => {
    const k = (t.type as Kind) ?? 'info';
    return (
      <Toast.Root
        key={t.id}
        toast={t}
        className={cx(
          'pointer-events-auto flex w-[360px] items-start gap-3 border-l-[3px] bg-ink-750 py-3.5 pl-3.5 pr-2 shadow-[0_2px_6px_rgba(0,0,0,0.4)] transition-[opacity,transform] duration-200 ease-[var(--ease-expressive)] data-ending-style:translate-x-4 data-ending-style:opacity-0 data-starting-style:translate-x-4 data-starting-style:opacity-0',
          KIND[k].bar,
        )}
      >
        <span className="mt-px shrink-0">{KIND[k].icon}</span>
        <Toast.Content className="min-w-0 flex-1">
          <Toast.Title className="text-sm font-semibold text-mist-100" />
          <Toast.Description className="mt-0.5 text-sm leading-5 text-mist-300" />
        </Toast.Content>
        <Toast.Close aria-label="Dismiss" className="flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center text-mist-100 hover:bg-ink-700">
          <X size={16} />
        </Toast.Close>
      </Toast.Root>
    );
  });
}

export function Toaster({ children }: { children: ReactNode }) {
  return (
    <Toast.Provider toastManager={toasts} limit={4}>
      {children}
      <Toast.Portal>
        <Toast.Viewport className="pointer-events-none fixed bottom-6 right-6 z-[100] flex flex-col items-end gap-2 outline-none">
          <ToastList />
        </Toast.Viewport>
      </Toast.Portal>
    </Toast.Provider>
  );
}

/* ---- Accordion ------------------------------------------------------------------ */

export function Accordion({
  items,
  defaultOpen,
  className,
}: {
  items: { value: string; title: ReactNode; meta?: ReactNode; body: ReactNode }[];
  defaultOpen?: string[];
  className?: string;
}) {
  return (
    <BAccordion.Root defaultValue={defaultOpen} multiple className={cx('border-b border-ink-750', className)}>
      {items.map((it) => (
        <BAccordion.Item key={it.value} value={it.value} className="border-t border-ink-750">
          <BAccordion.Header>
            <BAccordion.Trigger className="group flex min-h-12 w-full cursor-pointer items-center gap-4 px-4 py-2.5 text-left text-sm text-mist-100 outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
              <span className="min-w-0 flex-1">{it.title}</span>
              {it.meta && <span className="shrink-0 text-xs text-mist-400">{it.meta}</span>}
              <ChevronDown size={16} className="shrink-0 transition-transform duration-200 group-data-[panel-open]:rotate-180" />
            </BAccordion.Trigger>
          </BAccordion.Header>
          <BAccordion.Panel className="h-[var(--accordion-panel-height)] overflow-hidden transition-[height] duration-200 ease-[var(--ease-productive)] data-ending-style:h-0 data-starting-style:h-0">
            <div className="px-4 pb-5 pt-1">{it.body}</div>
          </BAccordion.Panel>
        </BAccordion.Item>
      ))}
    </BAccordion.Root>
  );
}

/* ---- Meter ---------------------------------------------------------------------- */

export function Meter({ value, max = 100, label, valueText, color = '#4589ff', className }: { value: number; max?: number; label?: ReactNode; valueText?: ReactNode; color?: string; className?: string }) {
  return (
    <BMeter.Root value={Math.min(value, max)} max={max} className={cx('w-full', className)}>
      {(label || valueText) && (
        <div className="mb-2 flex items-baseline justify-between gap-3 text-sm">
          {label && <BMeter.Label className="text-mist-300">{label}</BMeter.Label>}
          {valueText && <span className="tnum text-mist-100">{valueText}</span>}
        </div>
      )}
      <BMeter.Track className="h-2 w-full overflow-hidden bg-ink-750">
        <BMeter.Indicator className="h-full transition-[width] duration-500 ease-[var(--ease-productive)]" style={{ background: color }} />
      </BMeter.Track>
    </BMeter.Root>
  );
}

/* ---- Text input ------------------------------------------------------------------ */

export function TextField({
  label,
  value,
  onChange,
  placeholder,
  helper,
  error,
  inputMode,
  type = 'text',
  testId,
  className,
  icon,
  ariaLabel,
}: {
  label?: string;
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  helper?: ReactNode;
  error?: string | null;
  inputMode?: 'text' | 'numeric' | 'decimal' | 'search';
  type?: string;
  testId?: string;
  className?: string;
  icon?: ReactNode;
  ariaLabel?: string;
}) {
  return (
    <Field.Root invalid={!!error} className={cx('flex flex-col', className)}>
      {label && <Field.Label className="mb-2 text-xs leading-4 tracking-[0.32px] text-mist-300">{label}</Field.Label>}
      <div className="relative">
        {icon && <span className="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-mist-400">{icon}</span>}
        <Input
          type={type}
          value={value}
          aria-label={ariaLabel}
          onValueChange={(v) => onChange(String(v))}
          placeholder={placeholder}
          inputMode={inputMode}
          data-testid={testId}
          className={cx(
            'h-10 w-full border-b border-ink-500 bg-ink-850 pr-4 text-sm text-mist-100 outline-none placeholder:text-mist-500 hover:bg-ink-800 focus:outline-2 focus:-outline-offset-2 focus:outline-white data-invalid:outline-2 data-invalid:-outline-offset-2 data-invalid:outline-rose-500 [color-scheme:dark]',
            icon ? 'pl-10' : 'pl-4',
          )}
        />
      </div>
      {error ? <Field.Error match className="mt-1 text-xs text-rose-400">{error}</Field.Error> : helper ? <Field.Description className="mt-1 text-xs text-mist-400">{helper}</Field.Description> : null}
    </Field.Root>
  );
}

/* ---- Scroll area, separator ---------------------------------------------------- */

export function Scroll({ children, className, maxHeight }: { children: ReactNode; className?: string; maxHeight?: number | string }) {
  return (
    <ScrollArea.Root className={cx('relative overflow-hidden', className)}>
      <ScrollArea.Viewport className="h-full overscroll-contain outline-none" style={{ maxHeight }}>
        {children}
      </ScrollArea.Viewport>
      <ScrollArea.Scrollbar orientation="vertical" className="flex w-1.5 justify-center opacity-0 transition-opacity data-hovering:opacity-100 data-scrolling:opacity-100">
        <ScrollArea.Thumb className="w-full bg-ink-500" />
      </ScrollArea.Scrollbar>
    </ScrollArea.Root>
  );
}

export function Rule({ className, vertical }: { className?: string; vertical?: boolean }) {
  return <Separator orientation={vertical ? 'vertical' : 'horizontal'} className={cx(vertical ? 'w-px self-stretch bg-ink-750' : 'h-px w-full bg-ink-750', className)} />;
}

/* ---- Data table classes (Carbon data table) ------------------------------------- */

export const T = {
  wrap: 'w-full overflow-x-auto bg-ink-850',
  table: 'w-full border-collapse text-left text-sm',
  thead: 'bg-ink-750',
  th: 'h-12 px-4 text-left text-sm font-semibold text-mist-100 whitespace-nowrap',
  tr: 'border-b border-ink-750 transition-colors hover:bg-ink-800',
  td: 'h-12 px-4 text-mist-300',
  tdStrong: 'h-12 px-4 text-mist-100',
};

export function TableHeader({ title, description, children }: { title: ReactNode; description?: ReactNode; children?: ReactNode }) {
  return (
    <div className="bg-ink-850 px-4 pb-6 pt-4">
      <div className="flex items-start justify-between gap-6">
        <div>
          <h2 className="text-xl font-normal leading-7 text-mist-100">{title}</h2>
          {description && <p className="mt-0.5 text-sm text-mist-400">{description}</p>}
        </div>
        {children && <div className="flex items-center gap-2">{children}</div>}
      </div>
    </div>
  );
}

/* ---- Fold: one collapsible section ------------------------------------------------- */

export function Fold({
  title,
  meta,
  children,
  defaultOpen = false,
  open,
  onOpenChange,
  className,
  icon,
  testId,
  tone = 'plain',
}: {
  title: ReactNode;
  meta?: ReactNode;
  children: ReactNode;
  defaultOpen?: boolean;
  open?: boolean;
  onOpenChange?: (o: boolean) => void;
  className?: string;
  icon?: ReactNode;
  testId?: string;
  tone?: 'plain' | 'card';
}) {
  return (
    <Collapsible.Root defaultOpen={defaultOpen} open={open} onOpenChange={onOpenChange} className={cx(tone === 'card' && 'bg-ink-800', className)} data-testid={testId}>
      <Collapsible.Trigger className={cx('group flex w-full cursor-pointer items-center gap-2 text-left outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white', tone === 'card' ? 'min-h-10 px-3 py-2 hover:bg-ink-750' : 'min-h-8 py-1 hover:text-white')}>
        {icon && <span className="shrink-0 text-mist-500">{icon}</span>}
        <span className="min-w-0 flex-1 text-sm font-semibold text-mist-100">{title}</span>
        {meta && <span className="shrink-0 text-xs text-mist-400">{meta}</span>}
        <ChevronDown size={15} className="shrink-0 text-mist-400 transition-transform duration-200 group-data-[panel-open]:rotate-180" />
      </Collapsible.Trigger>
      <Collapsible.Panel className="h-[var(--collapsible-panel-height)] overflow-hidden transition-[height] duration-200 ease-[var(--ease-productive)] data-ending-style:h-0 data-starting-style:h-0">
        <div className={cx(tone === 'card' ? 'px-3 pb-3 pt-1' : 'pb-1 pt-2')}>{children}</div>
      </Collapsible.Panel>
    </Collapsible.Root>
  );
}
```

## Appendix D · `src/ui/patterns.tsx`

Page patterns: titles, figures, settings rows, filter bar, back-office layout.

```tsx
/**
 * Page patterns: titles, figure tiles, live stamp, landing blocks, settings rows,
 * sticky status bar, filter bar, back-office side navigation.
 */
import { useState, type ReactNode } from 'react';
import { NavLink } from 'react-router';
import { Slider } from '@base-ui/react/slider';
import { ArrowRight, RotateCcw, Search, SlidersHorizontal, type LucideIcon } from 'lucide-react';
import { Card, Skeleton, Tag, cx } from './primitives';
import { SidePanel } from './kit';

/* ---- Titles ------------------------------------------------------------------ */

/** Small uppercase label above a page title (settings, product pages). */
export function Eyebrow({ children, tone = 'accent' }: { children: ReactNode; tone?: 'accent' | 'muted' }) {
  return <div className={cx('text-[11px] font-semibold uppercase tracking-[0.12em]', tone === 'accent' ? 'text-accent' : 'text-mist-500')}>{children}</div>;
}

/** The title of a back-office page: breadcrumb, H1, one line of context, actions on the right. */
export function PageTitle({ section, title, sub, right }: { section?: string; title: string; sub?: ReactNode; right?: ReactNode }) {
  return (
    <div className="mb-5 flex flex-wrap items-end gap-3">
      <div className="min-w-0">
        {section && (
          <div className="mb-1.5 hidden text-xs text-mist-400 sm:block">
            <span>{section}</span>
            <span className="mx-2 text-ink-500">/</span>
            <span className="text-mist-300">{title}</span>
          </div>
        )}
        <h1 className="text-2xl font-normal leading-8 text-mist-100 sm:text-[28px] sm:leading-9">{title}</h1>
        {sub && <p className="mt-1 max-w-3xl text-sm text-mist-300">{sub}</p>}
      </div>
      {right && <div className="ml-auto flex items-center gap-2">{right}</div>}
    </div>
  );
}

/** A section heading on a long reading page (reference data, sources). */
export function SectionTitle({ title, sub, right }: { title: string; sub?: string; right?: ReactNode }) {
  return (
    <div className="mb-3 flex items-end gap-3">
      <div>
        <h2 className="text-[28px] font-light leading-9 text-mist-100">{title}</h2>
        {sub && <p className="mt-0.5 max-w-4xl text-[13px] leading-relaxed text-mist-400">{sub}</p>}
      </div>
      <div className="ml-auto">{right}</div>
    </div>
  );
}

/** The heading inside a card: 16px title, 12px explanation of how to read it. */
export function CardHead({ title, sub, right }: { title: string; sub?: string; right?: ReactNode }) {
  return (
    <div className="mb-4 flex items-start gap-3">
      <div className="min-w-0">
        <h2 className="text-base font-normal leading-6 text-mist-100">{title}</h2>
        {sub && <p className="mt-0.5 text-xs leading-[18px] text-mist-400">{sub}</p>}
      </div>
      {right && <div className="ml-auto">{right}</div>}
    </div>
  );
}

/* ---- Figures ----------------------------------------------------------------- */

/** "Live · updated 14:05:22", with a green dot that pings while fetching. */
export function LiveStamp({ at, fetching }: { at?: string; fetching?: boolean }) {
  return (
    <span className="flex items-center gap-2 text-xs text-mist-400">
      <span className="relative flex size-2">
        <span className={cx('absolute inline-flex size-full rounded-full bg-emerald-400 opacity-60', fetching && 'animate-ping')} />
        <span className="relative inline-flex size-2 rounded-full bg-emerald-400" />
      </span>
      Live{at ? ` · updated ${at}` : ''}
    </span>
  );
}

/**
 * A key figure. Put four in `grid grid-cols-2 gap-px bg-ink-750 xl:grid-cols-4`:
 * the 1px gap shows the background as hairlines. Clickable tiles open the rows behind the figure.
 */
export function Kpi({ label, value, note, onClick }: { label: string; value: string | null; note?: ReactNode; onClick?: () => void }) {
  const body = (
    <>
      <div className="text-sm text-mist-300">{label}</div>
      {value == null ? <Skeleton className="mt-3 h-9 w-28" /> : <div className="tnum mt-2 text-[28px] font-light leading-9 text-mist-100 sm:text-[32px] sm:leading-10">{value}</div>}
      {note && <div className="mt-2 text-xs leading-[18px] text-mist-400">{note}</div>}
    </>
  );
  return onClick ? (
    <button type="button" onClick={onClick} className="group relative min-h-[128px] cursor-pointer bg-ink-850 p-4 text-left outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
      {body}
      <ArrowRight size={14} className="absolute right-4 top-4 text-mist-500 opacity-0 transition-opacity group-hover:opacity-100" />
    </button>
  ) : (
    <div className="min-h-[128px] bg-ink-850 p-4">{body}</div>
  );
}

/** Secondary counts, in one strip under the key figures: `<MiniStrip><Mini …/>…</MiniStrip>`. */
export function MiniStrip({ children }: { children: ReactNode }) {
  return <div className="no-bar mt-px flex overflow-x-auto bg-ink-750">{children}</div>;
}

export function Mini({ label, value, onClick, hint, tone }: { label: string; value?: number; onClick?: () => void; hint?: string; tone?: 'bad' }) {
  const inner = (
    <>
      <span className={cx('tnum text-lg font-light', tone === 'bad' ? 'text-rose-300' : 'text-mist-100')}>{value == null ? '…' : value.toLocaleString('en-US')}</span>
      <span className="text-xs text-mist-400">{label}</span>
    </>
  );
  const cls = 'flex min-w-[132px] flex-1 flex-col items-start gap-0.5 bg-ink-850 px-4 py-2.5 text-left';
  return onClick ? (
    <button type="button" onClick={onClick} title={hint} className={cx(cls, 'cursor-pointer outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white [&+*]:ml-px')}>
      {inner}
    </button>
  ) : (
    <div className={cx(cls, '[&+*]:ml-px')}>{inner}</div>
  );
}

/** A smaller figure tile for admin pages. */
export function Stat({ label, value, note }: { label: string; value: ReactNode; note?: ReactNode }) {
  return (
    <div className="min-h-[112px] bg-ink-850 p-4">
      <div className="text-sm text-mist-300">{label}</div>
      <div className="tnum mt-2 text-[28px] font-light leading-9 text-mist-100">{value}</div>
      {note && <div className="mt-1.5 text-xs leading-[18px] text-mist-400">{note}</div>}
    </div>
  );
}

/* ---- Landing blocks ------------------------------------------------------------ */

/** A live figure under the hero. Three in `grid grid-cols-3 gap-px bg-ink-750`. */
export function Metric({ label, value, chip }: { label: string; value: string; chip?: ReactNode }) {
  return (
    <div className="bg-ink-900 px-3 pb-4 pt-3 sm:px-4">
      <div className="tnum text-[28px] font-light leading-[36px] text-mist-100 sm:text-[42px] sm:leading-[50px]">{value}</div>
      <div className="mt-1 flex flex-wrap items-center gap-1.5 text-xs text-mist-400">
        {label} {chip}
      </div>
    </div>
  );
}

/** One figure in the full-width band: `grid grid-cols-2 md:grid-cols-4` inside a section with border-b. */
export function Figure({ value, label, legend }: { value: string; label: string; legend?: { label: string; color: string }[] }) {
  return (
    <div className="border-l border-t border-ink-750 px-5 py-6 sm:px-8 sm:py-8 md:border-t-0 [&:nth-child(odd)]:border-l-0 md:[&:nth-child(odd)]:border-l md:first:border-l-0">
      <div className="tnum text-[32px] font-light leading-[40px] text-mist-100 sm:text-[42px] sm:leading-[50px]">{value}</div>
      <div className="mt-2 max-w-[24ch] text-sm text-mist-300">{label}</div>
      {legend && (
        <div className="mt-3 flex flex-wrap gap-x-3 gap-y-1">
          {legend.map((l) => (
            <span key={l.label} className="flex items-center gap-1.5 text-xs text-mist-400">
              <span className="h-[3px] w-3" style={{ background: l.color }} />
              {l.label}
            </span>
          ))}
        </div>
      )}
    </div>
  );
}

/** A principle or promise. Three in `grid grid-cols-1 md:grid-cols-3`. Icon: 32px, strokeWidth 1.25. */
export function Point({ icon, title, text }: { icon: ReactNode; title: string; text: string }) {
  return (
    <div className="border-t border-ink-600 pb-6 pr-4 pt-6 md:pr-10 md:[&+&]:border-l md:[&+&]:border-l-ink-750 md:[&+&]:pl-8">
      <div className="text-blue-400">{icon}</div>
      <div className="mt-6 text-xl font-normal leading-7 text-mist-100 md:mt-10">{title}</div>
      <p className="mt-2 text-sm leading-5 text-mist-300">{text}</p>
    </div>
  );
}

/* ---- Settings ------------------------------------------------------------------- */

/** A settings section: H2, one line of context, then a card whose rows are split by hairlines. */
export function SettingsSection({ id, title, sub, children }: { id: string; title: string; sub?: string; children: ReactNode }) {
  return (
    <section id={id} className="scroll-mt-[120px]">
      <h2 className="text-xl font-normal leading-7 text-mist-100">{title}</h2>
      {sub && <p className="mt-1 max-w-3xl text-sm leading-6 text-mist-400">{sub}</p>}
      <Card className="mt-4 divide-y divide-ink-750">{children}</Card>
    </section>
  );
}

/** "Changed" tag and a link back to the default, beside a setting's label. */
export function Changed({ on, onReset }: { on: boolean; onReset: () => void }) {
  if (!on) return null;
  return (
    <span className="inline-flex items-center gap-1">
      <Tag color="blue" className="h-5 px-2 text-[11px]">
        Changed
      </Tag>
      <button type="button" onClick={onReset} className="flex h-6 cursor-pointer items-center gap-1 px-1.5 text-xs text-link hover:underline">
        <RotateCcw size={11} /> Default
      </button>
    </span>
  );
}

/** One setting: label and help on the left, the control on the right (stacked on phones). */
export function SettingRow({ label, help, changed, onReset, children }: { label: ReactNode; help?: string; changed?: boolean; onReset?: () => void; children: ReactNode }) {
  return (
    <div className="grid grid-cols-1 gap-3 px-4 py-4 sm:px-5 md:grid-cols-[minmax(0,1fr)_minmax(0,1.1fr)] md:items-center">
      <div className="min-w-0">
        <div className="flex flex-wrap items-center gap-2 text-sm text-mist-100">
          {label}
          {onReset && <Changed on={!!changed} onReset={onReset} />}
        </div>
        {help && <p className="mt-0.5 text-xs leading-[18px] text-mist-400">{help}</p>}
      </div>
      <div className="flex items-center gap-4">{children}</div>
    </div>
  );
}

/** A slider with a tick at the default value and the value written on the right. */
export function RangeControl({
  value,
  min,
  max,
  step,
  defaultValue,
  label,
  format,
  onChange,
  onCommit,
}: {
  value: number;
  min: number;
  max: number;
  step: number;
  defaultValue?: number;
  label: string;
  format: (v: number) => string;
  onChange: (v: number) => void;
  onCommit?: (v: number) => void;
}) {
  return (
    <>
      <Slider.Root value={value} min={min} max={max} step={step} onValueChange={(n) => onChange(n as number)} onValueCommitted={(n) => onCommit?.(n as number)} className="min-w-0 flex-1">
        <Slider.Control className="flex h-8 w-full touch-none items-center">
          <Slider.Track className="relative h-1 w-full rounded-full bg-ink-600">
            <Slider.Indicator className="rounded-full bg-accent" />
            {defaultValue != null && (
              <span className="absolute top-1/2 h-3 w-px -translate-y-1/2 bg-mist-400" style={{ left: `${((defaultValue - min) / (max - min)) * 100}%` }} title={`Default: ${format(defaultValue)}`} />
            )}
            <Slider.Thumb aria-label={label} className="size-4 rounded-full bg-white shadow-[0_0_0_4px_rgba(69,137,255,0.35)] outline-none focus-visible:shadow-[0_0_0_4px_#ffffff]" />
          </Slider.Track>
        </Slider.Control>
      </Slider.Root>
      <span className="tnum w-24 shrink-0 text-right text-sm text-mist-100">{format(value)}</span>
    </>
  );
}

/**
 * A bar that sticks under the header (top-12) and spans the page gutters:
 * what changed, whether it is saved, and the page's actions on the right.
 */
export function StickyBar({ children, right }: { children: ReactNode; right?: ReactNode }) {
  return (
    <div className="sticky top-12 z-20 -mx-4 mb-6 flex flex-wrap items-center gap-3 border-b border-ink-750 bg-ink-900/95 px-4 py-2.5 backdrop-blur sm:-mx-6 sm:px-6 lg:-mx-8 lg:px-8">
      {children}
      {right && <div className="ml-auto flex items-center gap-2">{right}</div>}
    </div>
  );
}

/* ---- Filter bar --------------------------------------------------------------------- */

/**
 * One row of filters above the figures they filter. On a phone, search and the time window stay
 * in the row and the rest open in a side sheet, with a count of how many are on.
 * `fields(stacked)` renders the filters: compact selects in the row, labelled ones in the sheet.
 */
export function FilterBar({
  search,
  timeWindow,
  fields,
  active,
  onClear,
  right,
}: {
  search?: ReactNode;
  timeWindow?: ReactNode;
  fields: (stacked: boolean) => ReactNode;
  active: number;
  onClear: () => void;
  right?: ReactNode;
}) {
  const [sheet, setSheet] = useState(false);
  return (
    <div className="mb-5">
      <div className="flex flex-wrap items-center gap-2 bg-ink-850 p-2">
        {search}
        {timeWindow}
        <div className="hidden flex-wrap items-center gap-2 lg:flex">{fields(false)}</div>
        <button type="button" onClick={() => setSheet(true)} className="flex h-8 cursor-pointer items-center gap-2 bg-ink-750 px-3 text-sm text-mist-100 hover:bg-ink-700 lg:hidden">
          <SlidersHorizontal size={14} /> Filters{active > 0 && <span className="tnum rounded-full bg-accent px-1.5 text-[11px] font-semibold text-white">{active}</span>}
        </button>
        {active > 0 && (
          <button type="button" onClick={onClear} className="h-8 cursor-pointer px-2 text-sm text-link hover:underline">
            Clear{active > 1 ? ` ${active} filters` : ' filter'}
          </button>
        )}
        {right && <div className="ml-auto flex items-center gap-2">{right}</div>}
      </div>
      <SidePanel open={sheet} onOpenChange={setSheet} title="Filters" description="They apply to everything on this page." width={360}>
        <div className="flex flex-col gap-5 p-5">
          {fields(true)}
          <div className="flex gap-2 pt-2">
            <button type="button" onClick={() => setSheet(false)} className="h-10 flex-1 cursor-pointer bg-accent-strong text-sm text-white">
              Show results
            </button>
            {active > 0 && (
              <button type="button" onClick={onClear} className="h-10 cursor-pointer px-4 text-sm text-link">
                Clear all
              </button>
            )}
          </div>
        </div>
      </SidePanel>
    </div>
  );
}

export const SearchIcon = () => <Search size={14} />;

/* ---- Back-office side navigation ---------------------------------------------------- */

export type SideItem = { to: string; label: string; icon: LucideIcon; hint?: string; end?: boolean };

/**
 * The back office: a 264px side bar on desktop (scope picker, sections, a note at the foot),
 * a sticky strip of sections on phones and tablets. Use as the layout of the back-office routes.
 */
export function BackOfficeLayout({ items, scope, note, label = 'Back office', children }: { items: SideItem[]; scope?: ReactNode; note?: ReactNode; label?: string; children: ReactNode }) {
  return (
    <div className="grid min-h-[calc(100dvh-48px)] grid-cols-1 lg:grid-cols-[264px_minmax(0,1fr)]">
      <aside className="hidden border-r border-ink-750 bg-ink-900 lg:sticky lg:top-12 lg:flex lg:h-[calc(100dvh-48px)] lg:flex-col">
        {scope && (
          <div className="border-b border-ink-750 px-4 pb-4 pt-5">
            <div className="mb-2 text-xs leading-4 tracking-[0.32px] text-mist-300">Showing</div>
            {scope}
          </div>
        )}
        <nav className="py-2" aria-label={label}>
          {items.map((n) => (
            <NavLink
              key={n.to}
              to={n.to}
              end={n.end}
              className={({ isActive }) =>
                cx(
                  'relative flex h-12 items-center gap-3 px-4 text-sm outline-none transition-colors focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white',
                  isActive ? 'bg-ink-750 font-semibold text-mist-100 before:absolute before:inset-y-0 before:left-0 before:w-[3px] before:bg-accent' : 'text-mist-300 hover:bg-ink-800 hover:text-mist-100',
                )
              }
            >
              <n.icon size={16} strokeWidth={1.75} />
              <span className="flex-1">{n.label}</span>
              {n.hint && <span className="text-[11px] font-normal text-mist-500">{n.hint}</span>}
            </NavLink>
          ))}
        </nav>
        {note && <div className="mx-4 mb-5 mt-auto border-t border-ink-750 pt-4 text-xs leading-[18px] text-mist-400">{note}</div>}
      </aside>

      <div className="sticky top-12 z-30 border-b border-ink-750 bg-ink-900/95 backdrop-blur lg:hidden">
        {scope && <div className="px-4 pt-3">{scope}</div>}
        <nav className="no-bar flex overflow-x-auto px-2" aria-label={label}>
          {items.map((n) => (
            <NavLink
              key={n.to}
              to={n.to}
              end={n.end}
              className={({ isActive }) =>
                cx(
                  'relative flex h-11 shrink-0 items-center gap-2 px-3 text-sm outline-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white',
                  isActive ? 'font-semibold text-mist-100 after:absolute after:inset-x-2 after:bottom-0 after:h-[3px] after:bg-accent' : 'text-mist-400',
                )
              }
            >
              <n.icon size={15} strokeWidth={1.75} />
              {n.label}
            </NavLink>
          ))}
        </nav>
      </div>

      <section className="min-w-0 px-4 pb-12 pt-5 sm:px-6 lg:px-8 lg:pt-6">{children}</section>
    </div>
  );
}

/** Tabs that are pages (admin): a row of links with a 2px accent underline on the open one. */
export function PageTabs({ items, label }: { items: { to: string; label: string; end?: boolean }[]; label: string }) {
  return (
    <nav aria-label={label} className="no-bar mb-6 flex overflow-x-auto border-b border-ink-750">
      {items.map((t) => (
        <NavLink
          key={t.to}
          to={t.to}
          end={t.end}
          className={({ isActive }) =>
            cx(
              'relative flex h-10 shrink-0 items-center px-4 text-sm outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white',
              isActive ? 'text-mist-100 after:absolute after:inset-x-0 after:bottom-[-1px] after:h-[2px] after:bg-accent' : 'text-mist-400',
            )
          }
        >
          {t.label}
        </NavLink>
      ))}
    </nav>
  );
}

/** A footnote under figures: where they come from. */
export function Footnote({ icon, children }: { icon?: ReactNode; children: ReactNode }) {
  return (
    <p className="mt-4 flex items-start gap-2 text-xs leading-5 text-mist-400">
      {icon && <span className="mt-0.5 shrink-0">{icon}</span>}
      <span>{children}</span>
    </p>
  );
}
```

## Appendix E · `src/ui/charts.tsx`

Hand-drawn charts.

```tsx
/**
 * Charts, drawn by hand in SVG and HTML: no chart library. One axis, thin marks, 2px gaps,
 * 4px rounded data ends, a legend for two or more series, a hover tooltip, and a hidden table.
 */
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { Tip } from './kit';
import { cx } from './primitives';

export type Series = { key: string; label: string; short?: string; color: string };

function useWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [w, setW] = useState(0);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => setW(Math.round(e.contentRect.width)));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return [ref, w] as const;
}

/** Three or four round steps from zero to a little above the maximum. */
export function niceTicks(max: number): number[] {
  const raw = max / 3;
  const mag = 10 ** Math.floor(Math.log10(Math.max(raw, 1)));
  const step = [1, 2, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? mag * 10;
  const top = Math.max(step, Math.ceil(max / step) * step);
  const out: number[] = [];
  for (let v = 0; v <= top + 1e-9; v += step) out.push(v);
  return out;
}

/** A column with only its top corners rounded: square at the baseline. */
function topRounded(x: number, y: number, w: number, h: number, r: number) {
  const rr = Math.min(r, w / 2, h);
  return `M${x},${y + h}V${y + rr}Q${x},${y} ${x + rr},${y}H${x + w - rr}Q${x + w},${y} ${x + w},${y + rr}V${y + h}Z`;
}

export function Legend({ series }: { series: Series[] }) {
  return (
    <div className="mb-3 flex flex-wrap gap-x-4 gap-y-1" aria-label="Legend">
      {series.map((s) => (
        <span key={s.key} className="flex items-center gap-1.5 text-xs text-mist-300">
          <span className="size-2.5 rounded-[2px]" style={{ background: s.color }} />
          {s.label}
        </span>
      ))}
    </div>
  );
}

export type ColumnPoint = { label: string; longLabel?: string; values: Record<string, number> };

/** Stacked columns over time: one slot per point, series stacked in their fixed order. */
export function ColumnChart({ points, series, height = 230, title, emptyText = 'Nothing in this window.' }: { points: ColumnPoint[]; series: Series[]; height?: number; title: string; emptyText?: string }) {
  const [ref, w] = useWidth<HTMLDivElement>();
  const [hover, setHover] = useState<number | null>(null);
  const H = height;
  const pad = { top: 10, bottom: 24, left: 34, right: 4 };
  const plotH = H - pad.top - pad.bottom;
  const total = (p: ColumnPoint) => series.reduce((a, s) => a + (p.values[s.key] ?? 0), 0);
  const max = Math.max(1, ...points.map(total));
  const ticks = niceTicks(max);
  const ymax = ticks[ticks.length - 1];
  const plotW = Math.max(0, w - pad.left - pad.right);
  const slot = points.length ? plotW / points.length : 0;
  const bw = Math.max(2, Math.min(24, slot * 0.7));
  const y = (v: number) => pad.top + plotH * (1 - v / ymax);
  const used = series.filter((s) => points.some((p) => (p.values[s.key] ?? 0) > 0));
  const empty = points.every((p) => total(p) === 0);
  const labelEvery = Math.max(1, Math.ceil(points.length / Math.max(2, Math.floor(plotW / 70))));
  const h = hover != null ? points[hover] : null;

  return (
    <div>
      {series.length > 1 && <Legend series={used.length ? used : series} />}
      <div ref={ref} className="relative" onMouseLeave={() => setHover(null)}>
        {w > 0 && (
          <svg width={w} height={H} role="img" aria-label={`${title}, ${points.reduce((a, p) => a + total(p), 0)} in total`}>
            {ticks.map((t) => (
              <g key={t}>
                <line x1={pad.left} x2={w - pad.right} y1={y(t)} y2={y(t)} stroke="#393939" strokeWidth={1} />
                <text x={pad.left - 8} y={y(t)} dy="0.32em" textAnchor="end" className="fill-mist-400 text-[11px]" style={{ fontVariantNumeric: 'tabular-nums' }}>
                  {t}
                </text>
              </g>
            ))}
            {hover != null && <rect x={pad.left + hover * slot} y={pad.top} width={slot} height={plotH} fill="#ffffff" opacity={0.05} />}
            {points.map((p, i) => {
              const x = pad.left + i * slot + (slot - bw) / 2;
              let cum = 0;
              const segs = series.map((s) => ({ s, c: p.values[s.key] ?? 0 })).filter((x) => x.c > 0);
              return (
                <g key={p.label + i} opacity={hover == null || hover === i ? 1 : 0.45}>
                  {segs.map(({ s, c }, j) => {
                    const y0 = y(cum);
                    cum += c;
                    const y1 = y(cum);
                    const gap = j > 0 ? 2 : 0;
                    const hh = Math.max(1, y0 - y1 - gap);
                    return j === segs.length - 1 ? <path key={s.key} d={topRounded(x, y1, bw, hh, 4)} fill={s.color} /> : <rect key={s.key} x={x} y={y1} width={bw} height={hh} fill={s.color} />;
                  })}
                </g>
              );
            })}
            <line x1={pad.left} x2={w - pad.right} y1={y(0)} y2={y(0)} stroke="#6f6f6f" strokeWidth={1} />
            {points.map((p, i) =>
              i % labelEvery === 0 ? (
                <text key={p.label + i} x={pad.left + i * slot + slot / 2} y={H - 6} textAnchor="middle" className="fill-mist-400 text-[11px]">
                  {p.label}
                </text>
              ) : null,
            )}
            {points.map((p, i) => (
              <rect key={'hit' + p.label + i} x={pad.left + i * slot} y={pad.top} width={slot} height={plotH} fill="transparent" onMouseEnter={() => setHover(i)} onClick={() => setHover(i)} />
            ))}
          </svg>
        )}
        {empty && w > 0 && <div className="pointer-events-none absolute inset-0 flex items-center justify-center pb-6 text-sm text-mist-400">{emptyText}</div>}
        {h && hover != null && (
          <div className="pointer-events-none absolute top-2 z-10 w-52 bg-ink-700 p-3 text-xs shadow-[0_4px_12px_rgba(0,0,0,0.5)]" style={{ left: Math.min(Math.max(0, pad.left + hover * slot + slot / 2 - 104), Math.max(0, w - 208)) }}>
            <div className="mb-2 font-semibold text-mist-100">{h.longLabel ?? h.label}</div>
            {series
              .filter((s) => (h.values[s.key] ?? 0) > 0)
              .map((s) => (
                <div key={s.key} className="flex items-center gap-2 py-0.5 text-mist-200">
                  <span className="size-2 rounded-[2px]" style={{ background: s.color }} />
                  <span className="flex-1">{s.short ?? s.label}</span>
                  <span className="tnum">{h.values[s.key]}</span>
                </div>
              ))}
            <div className="mt-1.5 flex border-t border-ink-600 pt-1.5 text-mist-100">
              <span className="flex-1">Total</span>
              <span className="tnum font-semibold">{total(h)}</span>
            </div>
          </div>
        )}
      </div>
      <div className="sr-only">
        <table>
          <caption>{title}</caption>
          <tbody>
            {points
              .filter((p) => total(p) > 0)
              .map((p, i) => (
                <tr key={p.label + i}>
                  <td>{p.longLabel ?? p.label}</td>
                  <td>{total(p)}</td>
                  <td>{series.filter((s) => p.values[s.key]).map((s) => `${s.short ?? s.label} ${p.values[s.key]}`).join(', ')}</td>
                </tr>
              ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

/** A ranked list: label, count, share, a thin bar in the series colour, one line of detail. Rows open the data behind them. */
export function BarList({ rows, onPick }: { rows: { key: string; label: string; color: string; value: number; detail?: string }[]; onPick?: (key: string) => void }) {
  const total = rows.reduce((a, r) => a + r.value, 0);
  const max = Math.max(1, ...rows.map((r) => r.value));
  return (
    <ul className="space-y-1">
      {rows.map((r) => (
        <li key={r.key}>
          <button type="button" disabled={!r.value || !onPick} onClick={() => onPick?.(r.key)} className="w-full cursor-pointer px-2 py-2 text-left outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:outline-white disabled:cursor-default disabled:hover:bg-transparent">
            <div className="flex items-baseline gap-2 text-sm">
              <span className="size-2.5 shrink-0 self-center rounded-[2px]" style={{ background: r.color }} />
              <span className={cx('flex-1 truncate', r.value ? 'text-mist-100' : 'text-mist-500')}>{r.label}</span>
              <span className="tnum text-mist-100">{r.value}</span>
              <span className="tnum w-10 text-right text-xs text-mist-400">{total ? `${Math.round((r.value / total) * 100)}%` : ''}</span>
            </div>
            <div className="mt-1.5 h-2 bg-ink-750">
              <div className="h-full rounded-r-[4px] transition-[width] duration-500" style={{ width: `${(r.value / max) * 100}%`, background: r.color }} />
            </div>
            {r.detail && <div className="mt-1 text-[11px] text-mist-400">{r.detail}</div>}
          </button>
        </li>
      ))}
    </ul>
  );
}

/** One bar per row, one hue, the value written at the end. For time spent, counts, shares. */
export function Bars({ rows, format = String, empty = 'Nothing recorded yet.' }: { rows: { label: string; value: number; note?: string }[]; format?: (v: number) => string; empty?: string }) {
  const max = Math.max(1, ...rows.map((r) => r.value));
  if (!rows.length) return <p className="py-6 text-sm text-mist-400">{empty}</p>;
  return (
    <div className="flex flex-col gap-2.5">
      {rows.map((r) => (
        <div key={r.label} className="grid grid-cols-[minmax(84px,120px)_1fr_auto] items-center gap-3 text-sm">
          <span className="truncate text-mist-200">{r.label}</span>
          <span className="h-4 bg-ink-800">
            <span className="block h-full rounded-r-[4px] bg-accent" style={{ width: `${Math.max(2, (r.value / max) * 100)}%` }} />
          </span>
          <span className="tnum min-w-[88px] text-right text-mist-300">
            {format(r.value)}
            {r.note && <span className="ml-1 text-xs text-mist-500">{r.note}</span>}
          </span>
        </div>
      ))}
    </div>
  );
}

/** Sequential shade of the accent blue over the card colour: p from 0 to 1. */
export function shade(p: number) {
  return `color-mix(in oklab, #4589ff ${Math.round(14 + p * 76)}%, #262626)`;
}

/** A from-by-to matrix: one cell per pair, shaded by count, the diagonal hatched. Cells open the rows behind them. */
export function Heatmap({
  keys,
  head,
  count,
  tip,
  onPick,
  legend = ['Fewer', 'More'],
}: {
  keys: string[];
  head: (k: string) => ReactNode;
  count: (from: string, to: string) => number;
  tip: (from: string, to: string, n: number) => ReactNode;
  onPick?: (from: string, to: string) => void;
  legend?: [string, string];
}) {
  const max = Math.max(1, ...keys.flatMap((f) => keys.map((t) => (f === t ? 0 : count(f, t)))));
  return (
    <div>
      <div className="grid gap-[2px] text-xs" style={{ gridTemplateColumns: `52px repeat(${keys.length}, minmax(0, 1fr))` }}>
        <div className="flex items-end justify-start pb-1 text-[10px] leading-3 text-mist-500">
          from ↓<br />to →
        </div>
        {keys.map((t) => (
          <div key={t} className="flex flex-col items-center gap-1 pb-1 text-[10px] text-mist-400">
            {head(t)}
          </div>
        ))}
        {keys.map((f) => (
          <Row key={f} f={f} keys={keys} head={head} count={count} tip={tip} max={max} onPick={onPick} />
        ))}
      </div>
      <div className="mt-3 flex items-center gap-2 text-[11px] text-mist-400">
        <span>{legend[0]}</span>
        <span className="h-2 w-24" style={{ background: `linear-gradient(90deg, ${shade(0.08)}, ${shade(1)})` }} />
        <span>{legend[1]}</span>
      </div>
    </div>
  );
}

function Row({ f, keys, head, count, tip, max, onPick }: { f: string; keys: string[]; head: (k: string) => ReactNode; count: (a: string, b: string) => number; tip: (a: string, b: string, n: number) => ReactNode; max: number; onPick?: (a: string, b: string) => void }) {
  return (
    <>
      <div className="flex items-center gap-1.5 text-[10px] text-mist-400">{head(f)}</div>
      {keys.map((t) => {
        if (f === t)
          return (
            <div key={t} className="flex aspect-[4/3] items-center justify-center bg-[repeating-linear-gradient(135deg,#262626_0_4px,#2e2e2e_4px_8px)] text-mist-600">
              ·
            </div>
          );
        const n = count(f, t);
        const p = n / max;
        return (
          <Tip key={t} side="top" content={tip(f, t, n)}>
            <button
              type="button"
              onClick={() => onPick?.(f, t)}
              aria-label={`${f} to ${t}: ${n}`}
              className="tnum flex aspect-[4/3] cursor-pointer items-center justify-center text-sm outline-none transition-[filter] hover:brightness-125 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white"
              style={{ background: n ? shade(p) : '#2a2a2a', color: n ? (p > 0.45 ? '#ffffff' : '#e0e0e0') : '#6f6f6f', fontWeight: n ? 600 : 400 }}
            >
              {n || '0'}
            </button>
          </Tip>
        );
      })}
    </>
  );
}

/** A measured value against a reference, as one bar; `flare` bursts at its end when it lands. */
export function CompareBar({ label, value, width, color, strong, hollow, flare, sub }: { label: string; value: string; width: number; color: string; strong?: boolean; hollow?: boolean; flare?: boolean; sub?: string }) {
  return (
    <div>
      <div className="flex items-baseline gap-2">
        <span className={cx('text-[13px]', strong ? 'font-semibold text-white' : 'text-mist-200')}>{label}</span>
        <span className={cx('tnum ml-auto text-[13px]', strong ? 'font-semibold text-accent' : 'font-medium text-mist-100')}>{value}</span>
      </div>
      <div className="relative mt-1 h-2 bg-ink-750">
        <div
          className="h-full transition-[width] duration-700 ease-out"
          style={{ width: `${Math.max(width, width > 0 ? 1.5 : 0)}%`, background: hollow ? 'transparent' : color, boxShadow: hollow ? `inset 0 0 0 1.5px ${color}` : undefined }}
        />
        {flare && width > 0 && <span key={width} aria-hidden className="flare flare-burst top-1" style={{ left: `${Math.max(width, 1.5)}%`, ['--flare-size' as string]: 0.7 }} />}
      </div>
      {sub && <div className="mt-0.5 text-[11px] text-mist-500">{sub}</div>}
    </div>
  );
}
```

## Appendix F · `src/app/shell.tsx`

The header, phone menu, account menu and page-tour tab.

```tsx
/**
 * The app shell: a 48px sticky header in three columns (brand and navigation | the two main
 * actions | status, utilities, account), the tab that replays the page tour, and the phone menu.
 */
import { useState, type ReactNode } from 'react';
import { NavLink, Outlet, useLocation, useNavigate } from 'react-router';
import { Popover } from '@base-ui/react/popover';
import { Compass, LogOut, Menu, type LucideIcon } from 'lucide-react';
import { cx } from '../ui/primitives';
import { SidePanel, Toaster, TooltipProvider } from '../ui/kit';

export type NavItem = { to: string; label: string; hint?: string };
export type Cta = { to: string; label: string; icon: LucideIcon };
export type AccountItem = { label: string; icon: LucideIcon; onSelect: () => void };

const isActive = (path: string, to: string) => path === to || path.startsWith(to + '/');

function TopLink({ to, label }: NavItem) {
  const loc = useLocation();
  const active = isActive(loc.pathname, to);
  return (
    <NavLink
      to={to}
      aria-current={active ? 'page' : undefined}
      className={cx(
        'relative flex items-center px-3 text-sm outline-none transition-colors hover:bg-ink-800 hover:text-mist-100 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white xl:px-4',
        active ? 'bg-ink-850 text-mist-100 after:absolute after:inset-x-0 after:bottom-[-1px] after:h-[3px] after:bg-accent' : 'text-mist-300',
      )}
    >
      {label}
    </NavLink>
  );
}

/** The two things a visitor came for, in the middle of the bar: an outline action and the glowing one. */
function CenterActions({ secondary, primary, compact = false }: { secondary?: Cta; primary: Cta; compact?: boolean }) {
  const loc = useLocation();
  const onSecondary = secondary && isActive(loc.pathname, secondary.to.split('?')[0]);
  const onPrimary = isActive(loc.pathname, primary.to.split('?')[0]);
  return (
    <div className="flex items-center gap-2">
      {secondary && !compact && (
        <NavLink
          to={secondary.to}
          aria-current={onSecondary ? 'page' : undefined}
          className={cx(
            'flex h-8 items-center gap-2 px-3 text-sm outline-none transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white',
            onSecondary ? 'bg-mist-100 text-ink-900' : 'text-mist-100 shadow-[inset_0_0_0_1px_#8d8d8d] hover:bg-ink-750 hover:shadow-[inset_0_0_0_1px_#f4f4f4]',
          )}
        >
          <secondary.icon size={15} /> {secondary.label}
        </NavLink>
      )}
      <NavLink
        to={primary.to}
        data-nav="primary"
        aria-current={onPrimary ? 'page' : undefined}
        className="cta-glow relative flex h-8 items-center gap-2 bg-accent-strong px-4 text-sm font-medium text-white outline-none transition-colors hover:bg-[#0050e6] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-white"
      >
        <primary.icon size={15} /> {primary.label}
        <span aria-hidden className="flare flare-live" style={{ left: '100%', top: 0, ['--flare-size' as string]: 0.35 }} />
      </NavLink>
    </div>
  );
}

/** Sign-out is a real form post, so the server can clear its cookie. */
export function SignOutForm({ action = '/logout', children, className }: { action?: string; children: ReactNode; className: string }) {
  return (
    <form method="post" action={action} className="contents">
      <button type="submit" className={className}>
        {children}
      </button>
    </form>
  );
}

/** Who is signed in, with their pages and sign-out. Opens under the header's right edge. */
export function AccountMenu({ name, icon: Icon, items = [] }: { name: string; icon: LucideIcon; items?: AccountItem[] }) {
  const [open, setOpen] = useState(false);
  const row = 'flex h-10 w-full cursor-pointer items-center gap-2.5 px-4 text-left text-sm text-mist-200 outline-none hover:bg-ink-750 focus-visible:bg-ink-750';
  return (
    <Popover.Root open={open} onOpenChange={setOpen}>
      <Popover.Trigger
        aria-label={`Signed in as ${name}`}
        className="flex h-12 max-w-[190px] cursor-pointer items-center gap-2 px-3 text-sm text-mist-300 outline-none hover:bg-ink-800 hover:text-mist-100 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white data-[popup-open]:bg-ink-800"
      >
        <Icon size={16} className="shrink-0" />
        <span className="hidden truncate 2xl:inline">{name}</span>
      </Popover.Trigger>
      <Popover.Portal>
        <Popover.Positioner side="bottom" align="end" sideOffset={0} className="z-50">
          <Popover.Popup className="w-64 origin-[var(--transform-origin)] bg-ink-850 py-1 shadow-[0_8px_24px_rgba(0,0,0,0.5)] outline outline-1 outline-ink-700 transition-[opacity,transform] duration-100 data-ending-style:opacity-0 data-starting-style:-translate-y-1 data-starting-style:opacity-0">
            <div className="border-b border-ink-700 px-4 pb-2.5 pt-2">
              <div className="text-xs text-mist-400">Signed in as</div>
              <div className="truncate text-sm text-mist-100">{name}</div>
            </div>
            {items.length > 0 && (
              <div className="border-b border-ink-700 py-1">
                {items.map((it) => (
                  <button
                    key={it.label}
                    className={row}
                    onClick={() => {
                      setOpen(false);
                      it.onSelect();
                    }}
                  >
                    <it.icon size={15} /> {it.label}
                  </button>
                ))}
              </div>
            )}
            <div className="py-1">
              <SignOutForm className={row}>
                <LogOut size={15} /> Sign out
              </SignOutForm>
            </div>
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}

/** The tab that hangs under the header, top right, and replays the page tour. */
export function PageTourTab({ onStart, label = 'Page tour' }: { onStart: () => void; label?: string }) {
  return (
    <button
      onClick={onStart}
      className="absolute right-3 top-full z-30 hidden h-7 cursor-pointer items-center gap-1.5 border border-t-0 border-ink-700 bg-ink-850 px-3 text-xs text-mist-300 shadow-[0_4px_12px_rgba(0,0,0,0.35)] outline-none transition-colors hover:bg-ink-750 hover:text-white focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white sm:right-4 sm:flex"
    >
      <Compass size={13} /> {label}
    </button>
  );
}

/** Below lg: a side sheet with every destination, each with one line saying what is there. */
function MobileMenu({
  open,
  onOpenChange,
  title,
  description,
  primary,
  front,
  back,
  footer,
}: {
  open: boolean;
  onOpenChange: (o: boolean) => void;
  title: string;
  description?: string;
  primary: NavItem[];
  front: NavItem[];
  back?: { label: string; items: NavItem[] };
  footer?: ReactNode;
}) {
  const nav = useNavigate();
  const item = (n: NavItem) => (
    <button
      key={n.to}
      onClick={() => {
        onOpenChange(false);
        nav(n.to);
      }}
      className="flex w-full cursor-pointer flex-col items-start px-6 py-3 text-left hover:bg-ink-800"
    >
      <span className="text-base text-mist-100">{n.label}</span>
      {n.hint && <span className="text-xs text-mist-400">{n.hint}</span>}
    </button>
  );
  return (
    <SidePanel open={open} onOpenChange={onOpenChange} title={title} description={description} width={320}>
      <div className="py-2">
        {primary.map(item)}
        {front.map(item)}
        {back && (
          <>
            <div className="mx-6 my-2 border-t border-ink-700 pt-3 text-[11px] font-semibold uppercase tracking-[0.6px] text-mist-500">{back.label}</div>
            {back.items.map(item)}
          </>
        )}
        {footer && <div className="mt-2 border-t border-ink-700 px-6 pt-3">{footer}</div>}
      </div>
    </SidePanel>
  );
}

export type ShellProps = {
  /** Mark and name; links home. */
  brand: ReactNode;
  name: string;
  line?: string;
  front: NavItem[];
  back?: { label: string; items: NavItem[] };
  secondary?: Cta;
  primary: Cta;
  /** Right side, from the left: status badge, utilities (icon buttons with tooltips), account menu. */
  badge?: ReactNode;
  badgeCompact?: ReactNode;
  utilities?: ReactNode;
  account?: ReactNode;
  onPageTour?: () => void;
  menuFooter?: ReactNode;
  /** Dialogs and overlays that belong to the whole site (welcome card, page tour). */
  overlays?: ReactNode;
};

export function Shell({ brand, name, line, front, back, secondary, primary, badge, badgeCompact, utilities, account, onPageTour, menuFooter, overlays }: ShellProps) {
  const [menu, setMenu] = useState(false);
  return (
    <TooltipProvider delay={400}>
      <Toaster>
        <div className="min-h-dvh">
          <header className="sticky top-0 z-40 h-12 border-b border-ink-750 bg-ink-900/95 backdrop-blur-md">
            <div className="relative grid h-full grid-cols-[minmax(max-content,1fr)_auto_minmax(max-content,1fr)] items-stretch">
              {/* Left: brand, the public pages, then the back office behind a rule */}
              <div className="flex min-w-0 items-stretch">
                <NavLink to="/" aria-label={`${name} home`} className="flex shrink-0 items-center pl-3 pr-4 outline-none hover:bg-ink-800 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white sm:pl-4 xl:pr-6">
                  {brand}
                </NavLink>
                <nav aria-label="Main" className="hidden items-stretch border-l border-ink-750 lg:flex">
                  {front.map((n) => (
                    <TopLink key={n.to} {...n} />
                  ))}
                  {back && (
                    <>
                      <span className="mx-2 my-3 w-px bg-ink-600" aria-hidden />
                      <div className="flex items-stretch" role="group" aria-label={back.label}>
                        <span className="hidden items-center pr-1 text-[10px] font-semibold uppercase tracking-[0.6px] text-mist-500 2xl:flex">{back.label}</span>
                        {back.items.map((n) => (
                          <TopLink key={n.to} {...n} />
                        ))}
                      </div>
                    </>
                  )}
                </nav>
              </div>
              {/* Centre: the two main actions */}
              <div className="flex items-center justify-center px-2">
                <span className="hidden sm:block">
                  <CenterActions secondary={secondary} primary={primary} />
                </span>
                <span className="sm:hidden">
                  <CenterActions primary={primary} compact />
                </span>
              </div>
              {/* Right: what this is, utilities, who is signed in */}
              <div className="flex items-center justify-end gap-1 pr-1">
                {badge && <span className="hidden md:inline-flex">{badge}</span>}
                {badgeCompact && <span className="md:hidden">{badgeCompact}</span>}
                {utilities && <span className="hidden lg:flex">{utilities}</span>}
                {account && <span className="hidden lg:flex">{account}</span>}
                <button onClick={() => setMenu(true)} aria-label="Menu" className="flex size-12 cursor-pointer items-center justify-center text-mist-100 hover:bg-ink-800 lg:hidden">
                  <Menu size={20} />
                </button>
              </div>
            </div>
            {onPageTour && <PageTourTab onStart={onPageTour} />}
          </header>
          <main>
            <Outlet />
          </main>
          <MobileMenu
            open={menu}
            onOpenChange={setMenu}
            title={name}
            description={line}
            primary={[primary, ...(secondary ? [secondary] : [])].map((c) => ({ to: c.to, label: c.label }))}
            front={front}
            back={back}
            footer={menuFooter}
          />
          {overlays}
        </div>
      </Toaster>
    </TooltipProvider>
  );
}
```

## Appendix G · `src/app/welcome.tsx`

The first-visit card and the flow strip.

```tsx
/**
 * The first-visit card ("billboard"): what the site is, what is real and what is not, and one
 * button into the page tour. Shown once (remember it in localStorage); never on recordings.
 */
import type { ReactNode } from 'react';
import { Dialog } from '@base-ui/react/dialog';
import { ArrowRight, Compass, X } from 'lucide-react';

export type BillboardColumn = { tone: 'real' | 'sim' | 'you'; head: string; body: string };

export function Billboard({
  open,
  onStart,
  onClose,
  mark,
  name,
  line,
  badge,
  title,
  flow,
  columns,
  startLabel = 'Show me around',
}: {
  open: boolean;
  onStart: () => void;
  onClose: () => void;
  mark: ReactNode;
  name: string;
  line?: string;
  badge?: ReactNode;
  title: string;
  flow?: string[];
  columns: BillboardColumn[];
  startLabel?: string;
}) {
  return (
    <Dialog.Root open={open} onOpenChange={(o) => !o && onClose()}>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 z-[90] bg-ink-950/80 backdrop-blur-[2px] transition-opacity duration-300 data-ending-style:opacity-0 data-starting-style:opacity-0" />
        <Dialog.Viewport className="fixed inset-0 z-[91] flex items-end justify-center sm:items-center sm:p-6">
          <Dialog.Popup className="edge-flare relative max-h-[92dvh] w-full max-w-[880px] overflow-y-auto bg-ink-850 text-mist-100 outline-none shadow-[0_24px_80px_rgba(0,0,0,0.7)] transition-[opacity,transform] duration-300 ease-[var(--ease-expressive)] data-ending-style:translate-y-4 data-ending-style:opacity-0 data-starting-style:translate-y-4 data-starting-style:opacity-0">
            <div className="grid-bg pointer-events-none absolute inset-0 opacity-60" />
            <Dialog.Close aria-label="Close" className="absolute right-2 top-2 z-10 flex size-10 cursor-pointer items-center justify-center text-mist-300 hover:bg-ink-750 hover:text-white">
              <X size={18} />
            </Dialog.Close>
            <div className="relative px-6 pb-6 pt-7 sm:px-10 sm:pb-8 sm:pt-9">
              <div className="flex items-center gap-3">
                {mark}
                <span className="text-xl font-semibold tracking-[0.2px]">{name}</span>
                {line && <span className="hidden text-sm text-mist-300 sm:inline">{line}</span>}
                {badge && <span className="hidden sm:inline">{badge}</span>}
              </div>
              {badge && <div className="mt-4 sm:hidden">{badge}</div>}
              <Dialog.Title className="mt-6 max-w-[30ch] text-[28px] font-light leading-9 text-mist-100 sm:text-[34px] sm:leading-[42px]">{title}</Dialog.Title>
              {flow && <Flow steps={flow} />}
              <div className="mt-5 grid grid-cols-1 gap-px bg-ink-700 sm:grid-cols-3">
                {columns.map((c) => (
                  <Column key={c.head} {...c} />
                ))}
              </div>
              <div className="sticky bottom-0 z-10 -mx-6 mt-7 flex flex-wrap items-center gap-3 border-t border-ink-700 bg-ink-850/95 px-6 py-3 backdrop-blur sm:static sm:mx-0 sm:border-0 sm:bg-transparent sm:p-0 sm:backdrop-blur-none">
                <button
                  onClick={onStart}
                  autoFocus
                  className="inline-flex h-12 min-w-[220px] cursor-pointer items-center justify-between gap-6 bg-accent-strong px-4 text-sm text-white outline-none hover:bg-[#0050e6] focus-visible:outline-2 focus-visible:-outline-offset-4 focus-visible:outline-white"
                >
                  {startLabel} <Compass size={17} />
                </button>
                <button onClick={onClose} className="inline-flex h-12 cursor-pointer items-center px-4 text-sm text-mist-200 outline-none hover:bg-ink-750 focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white">
                  Skip
                </button>
              </div>
            </div>
          </Dialog.Popup>
        </Dialog.Viewport>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

/** The whole job in three moves, on its own strip so it reads first. */
export function Flow({ steps, label = 'The flow' }: { steps: string[]; label?: string }) {
  return (
    <div className="mt-6 border-l-2 border-accent bg-ink-900/70 px-4 py-3">
      <div className="text-xs font-semibold uppercase tracking-[0.32px] text-mist-400">{label}</div>
      <ol className="mt-2 flex flex-col gap-1.5 text-sm leading-5 text-mist-100 sm:flex-row sm:items-center sm:gap-2">
        {steps.map((t, i) => (
          <li key={t} className="flex items-center gap-2">
            {i > 0 && <ArrowRight size={14} className="hidden shrink-0 text-mist-500 sm:block" aria-hidden />}
            <span className="tnum flex size-5 shrink-0 items-center justify-center bg-ink-700 text-xs text-mist-200">{i + 1}</span>
            <span>{t}</span>
          </li>
        ))}
      </ol>
    </div>
  );
}

function Column({ tone, head, body }: BillboardColumn) {
  const dot = tone === 'real' ? 'bg-emerald-400' : tone === 'sim' ? 'bg-amber-300' : 'bg-blue-400';
  return (
    <div className="bg-ink-900 p-4 sm:p-5">
      <div className="flex items-center gap-2 text-sm font-semibold text-mist-100">
        <span className={`size-2 ${dot}`} aria-hidden />
        {head}
      </div>
      <p className="mt-2 text-sm leading-5 text-mist-300">{body}</p>
    </div>
  );
}
```

## Appendix H · `src/app/coach.tsx`

The tour card with its spotlight.

```tsx
// The tour card both tours share: it dims the page around the step's targets,
// sits next to them, animates in on every step and takes focus, so the step's
// text is the one thing to read. On narrow screens it becomes a bottom sheet.
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { AnimatePresence, motion } from 'framer-motion';
import { cx } from '../ui/primitives';

type Rect = { x: number; y: number; w: number; h: number };

function measureTargets(targets: string[]): Rect | null {
  const els = targets.flatMap((t) => Array.from(document.querySelectorAll<HTMLElement>(`[data-tour="${t}"]`))).filter((e) => e.offsetParent !== null || getComputedStyle(e).position === 'fixed');
  if (!els.length) return null;
  const rs = els.map((e) => e.getBoundingClientRect()).filter((r) => r.width > 0 && r.height > 0);
  if (!rs.length) return null;
  const x = Math.min(...rs.map((r) => r.left));
  const y = Math.min(...rs.map((r) => r.top));
  const w = Math.max(...rs.map((r) => r.right)) - x;
  const h = Math.max(...rs.map((r) => r.bottom)) - y;
  return { x: x - 8, y: y - 8, w: w + 16, h: h + 16 };
}

function useNarrow() {
  const [n, setN] = useState(() => typeof window !== 'undefined' && window.innerWidth < 720);
  useEffect(() => {
    const f = () => setN(window.innerWidth < 720);
    window.addEventListener('resize', f);
    return () => window.removeEventListener('resize', f);
  }, []);
  return n;
}

/** Follows the targets as the page moves, and scrolls them into view once per step. */
function useTargetRect(targets: string[], stepKey: string, top: number, scroll: boolean) {
  const [rect, setRect] = useState<Rect | null>(null);
  const scrolled = useRef(false);
  const measure = useCallback(() => {
    const r = measureTargets(targets);
    setRect((old) => (old && r && Math.abs(old.x - r.x) < 1 && Math.abs(old.y - r.y) < 1 && Math.abs(old.w - r.w) < 1 && Math.abs(old.h - r.h) < 1 ? old : r));
    if (r && scroll && !scrolled.current) {
      scrolled.current = true;
      const room = window.innerHeight - top;
      const absTop = r.y + window.scrollY;
      // Leave room for the card below the target when it fits; centre it otherwise.
      const want = r.h + 220 < room ? absTop - top - Math.max(16, (room - r.h - 220) / 2) : absTop - top - 12;
      if (Math.abs(want - window.scrollY) > 24) window.scrollTo({ top: Math.max(0, want), behavior: 'smooth' });
    }
  }, [targets, top, scroll]);
  useEffect(() => {
    scrolled.current = false;
    let raf = 0;
    let last = 0;
    const loop = (t: number) => {
      if (t - last > 100) {
        last = t;
        measure();
      }
      raf = requestAnimationFrame(loop);
    };
    const start = setTimeout(() => (raf = requestAnimationFrame(loop)), 180);
    return () => {
      clearTimeout(start);
      cancelAnimationFrame(raf);
    };
  }, [measure, stepKey]);
  return rect;
}

export type CoachProps = {
  targets: string[];
  stepKey: string;
  index: number;
  total: number;
  kicker?: string;
  title?: ReactNode;
  text: ReactNode;
  busy?: boolean;
  error?: string | null;
  /** Buttons under the text. The first focusable one gets focus on each step. */
  actions: ReactNode;
  /** Milliseconds until autoplay moves on; draws a filling bar. */
  autoMs?: number | null;
  /** Space taken at the top of the viewport (header and bars). */
  top?: number;
  onEscape?: () => void;
  scroll?: boolean;
  dim?: boolean;
  testId?: string;
};

export function Coach({ targets, stepKey, index, total, kicker, title, text, busy, error, actions, autoMs, top = 48, onEscape, scroll = true, dim = true, testId = 'coach' }: CoachProps) {
  const rect = useTargetRect(targets, stepKey, top, scroll);
  const narrow = useNarrow();
  const card = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 400, h: 220 });

  useLayoutEffect(() => {
    if (!card.current) return;
    const ro = new ResizeObserver(([e]) => setSize({ w: e.contentRect.width, h: e.contentRect.height }));
    ro.observe(card.current);
    return () => ro.disconnect();
  }, []);

  // Take focus on every step, so the step is announced and Enter moves on.
  useEffect(() => {
    const t = setTimeout(() => {
      const el = card.current?.querySelector<HTMLElement>('[data-coach-primary]') ?? card.current?.querySelector<HTMLElement>('button:not([disabled])');
      el?.focus({ preventScroll: true });
    }, 120);
    return () => clearTimeout(t);
  }, [stepKey]);

  useEffect(() => {
    if (!onEscape) return;
    const f = (e: KeyboardEvent) => e.key === 'Escape' && onEscape();
    window.addEventListener('keydown', f);
    return () => window.removeEventListener('keydown', f);
  }, [onEscape]);

  const vw = typeof window !== 'undefined' ? window.innerWidth : 1280;
  const vh = typeof window !== 'undefined' ? window.innerHeight : 800;
  const W = Math.min(420, vw - 32);
  let pos: { left: number; top: number } = { left: (vw - W) / 2, top: Math.max(top + 16, vh / 2 - size.h / 2) };
  if (!narrow && rect) {
    const gap = 18;
    const below = vh - (rect.y + rect.h);
    const above = rect.y - top;
    const right = vw - (rect.x + rect.w);
    const left = rect.x;
    const clampX = (x: number) => Math.max(16, Math.min(vw - W - 16, x));
    const clampY = (y: number) => Math.max(top + 12, Math.min(vh - size.h - 16, y));
    if (below >= size.h + gap + 12) pos = { left: clampX(rect.x + rect.w / 2 - W / 2), top: rect.y + rect.h + gap };
    else if (right >= W + gap + 12) pos = { left: rect.x + rect.w + gap, top: clampY(rect.y + rect.h / 2 - size.h / 2) };
    else if (left >= W + gap + 12) pos = { left: rect.x - W - gap, top: clampY(rect.y + rect.h / 2 - size.h / 2) };
    else if (above >= size.h + gap + 12) pos = { left: clampX(rect.x + rect.w / 2 - W / 2), top: rect.y - size.h - gap };
    else pos = { left: clampX(rect.x + rect.w - W - 16), top: clampY(rect.y + rect.h - size.h - 16) };
  }

  return (
    <>
      {rect && (
        <motion.div
          className="pointer-events-none fixed z-[70] outline-2 outline-accent"
          initial={{ opacity: 0 }}
          animate={{ opacity: 1, left: rect.x, top: rect.y, width: rect.w, height: rect.h }}
          transition={{ type: 'spring', stiffness: 260, damping: 32, opacity: { duration: 0.3 } }}
          style={{ boxShadow: dim ? '0 0 0 200vmax rgba(10,10,10,0.68), 0 0 40px 4px rgba(69,137,255,0.35)' : '0 0 40px 4px rgba(69,137,255,0.35)', outlineStyle: 'solid' }}
          data-testid="spotlight"
        >
          <span aria-hidden className="flare flare-live" style={{ left: '100%', top: 0, ['--flare-size' as string]: 0.6 }} />
        </motion.div>
      )}
      {!rect && dim && <div className="pointer-events-none fixed inset-0 z-[70] bg-ink-950/60" />}
      <div
        ref={card}
        role="dialog"
        aria-modal="false"
        aria-labelledby={`${testId}-text`}
        className={cx('fixed z-[80]', narrow ? 'inset-x-0 bottom-0' : '')}
        style={narrow ? undefined : { left: pos.left, top: pos.top, width: W, transition: 'left 380ms var(--ease-expressive), top 380ms var(--ease-expressive)' }}
        data-testid={testId}
      >
        <AnimatePresence mode="wait">
          <motion.div
            key={stepKey}
            initial={{ opacity: 0, y: 14, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -8, scale: 0.98 }}
            transition={{ duration: 0.28, ease: [0.4, 0.14, 0.3, 1] }}
            className="coach-card edge-flare relative overflow-hidden border border-accent/60 bg-ink-850 shadow-[0_12px_48px_rgba(0,0,0,0.7),0_0_0_1px_rgba(69,137,255,0.25)]"
          >
            <span aria-hidden className="absolute inset-y-0 left-0 w-1 bg-accent" />
            <div className="px-5 pb-4 pl-6 pt-4">
              <div className="flex items-center gap-3 text-xs text-mist-400">
                {kicker && <span className="font-semibold uppercase tracking-[0.6px] text-blue-300">{kicker}</span>}
                <span className="tnum" aria-label={`Step ${index + 1} of ${total}`}>
                  Step {index + 1} of {total}
                </span>
                {busy && (
                  <span className="flex items-center gap-1.5 text-mist-300">
                    <span className="size-1.5 animate-pulse rounded-full bg-accent" /> Running
                  </span>
                )}
              </div>
              {title && <div className="mt-2 text-lg font-semibold leading-6 text-mist-100">{title}</div>}
              <div id={`${testId}-text`} className={cx('text-[17px] leading-6 text-mist-100', title ? 'mt-1 text-mist-200' : 'mt-2')} data-testid="tour-text" aria-live="polite">
                {text}
              </div>
              {error && <div className="mt-2 text-sm text-rose-300">{error}</div>}
              <div className="mt-4 flex flex-wrap items-center gap-2">{actions}</div>
            </div>
            <div className="flex gap-0.5 px-6 pb-3" aria-hidden>
              {Array.from({ length: total }, (_, j) => (
                <span key={j} className={cx('h-[3px] flex-1 transition-colors', j < index ? 'bg-accent' : j === index ? 'bg-blue-300' : 'bg-ink-700')} />
              ))}
            </div>
            {autoMs != null && autoMs > 0 && !busy && (
              <motion.span
                key={`auto-${stepKey}`}
                aria-hidden
                className="absolute bottom-0 left-0 h-[2px] bg-mist-300/70"
                initial={{ width: '0%' }}
                animate={{ width: '100%' }}
                transition={{ duration: autoMs / 1000, ease: 'linear' }}
              />
            )}
          </motion.div>
        </AnimatePresence>
      </div>
    </>
  );
}

/** The buttons inside the card. */
export function CoachButton({ children, onClick, primary, disabled, testId, label }: { children: ReactNode; onClick: () => void; primary?: boolean; disabled?: boolean; testId?: string; label?: string }) {
  return (
    <button
      onClick={onClick}
      disabled={disabled}
      data-testid={testId}
      aria-label={label}
      title={label}
      {...(primary ? { 'data-coach-primary': '' } : {})}
      className={cx(
        'inline-flex h-10 cursor-pointer items-center gap-2 px-4 text-sm outline-none transition-colors focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-white disabled:cursor-not-allowed disabled:opacity-40',
        primary ? 'bg-accent-strong text-white hover:bg-[#0050e6]' : 'text-mist-200 shadow-[inset_0_0_0_1px_#6f6f6f] hover:bg-ink-750 hover:text-white',
      )}
    >
      {children}
    </button>
  );
}
```

## Appendix I · `src/app/Logo.tsx`

The reference mark and the wordmark.

```tsx
/**
 * The mark and the wordmark. This is the reference mark (APN: a payment arcs over a border,
 * the dashed line, from the payer's wallet, an open ring, to the merchant's, a solid dot).
 * Each product draws its own glyph on the same construction: a 32x32 accent-strong tile,
 * white strokes of 2.6px with round caps, at most one dashed hairline and one gradient.
 */
import { useId, type ReactNode } from 'react';

export function LogoMark({ size = 24, tile = true, className }: { size?: number; tile?: boolean; className?: string }) {
  const id = useId().replace(/:/g, '');
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" aria-hidden className={className}>
      <defs>
        <linearGradient id={`arc-${id}`} x1="0" x2="1">
          <stop offset="0" stopColor="#a6c8ff" />
          <stop offset="1" stopColor="#ffffff" />
        </linearGradient>
      </defs>
      {tile && <rect width="32" height="32" fill="#0f62fe" />}
      <path d="M16 6.5v19" stroke="#ffffff" strokeOpacity={tile ? 0.45 : 0.35} strokeWidth="1.6" strokeDasharray="2.2 2.2" />
      <path d="M6.5 23.5Q16 3 25.5 23.5" fill="none" stroke={`url(#arc-${id})`} strokeWidth="2.6" strokeLinecap="round" />
      <circle cx="6.5" cy="23.5" r="2.9" fill={tile ? '#0f62fe' : '#161616'} stroke="#ffffff" strokeWidth="2" />
      <circle cx="25.5" cy="23.5" r="3.4" fill="#ffffff" />
    </svg>
  );
}

/** Mark and name, for the header. The product line shows only on very wide screens. */
export function Wordmark({ name, sub, size = 24, mark }: { name: string; sub?: string; size?: number; mark?: ReactNode }) {
  return (
    <span className="flex items-center gap-2.5">
      {mark ?? <LogoMark size={size} />}
      <span className="text-[15px] font-semibold tracking-[0.2px] text-mist-100">{name}</span>
      {sub && <span className="hidden text-sm font-normal text-mist-400 min-[1800px]:inline">{sub}</span>}
    </span>
  );
}
```
