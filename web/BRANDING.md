# Vigil — Design & Branding

This document captures the design language of **Vigil**, a lightweight
system monitor. It covers three surfaces:

- the **web dashboard** ([`src/`](src)), which opens in Vigil's own
  WebView2 window or in any browser;
- Vigil's **native windows** on Windows, the compact dashboard and
  Settings ([`ui/`](../ui)), which the program draws itself with Slint
  (§13);
- the **landing page**, which is not part of this repository. Sections
  and values that apply only to it are marked *Landing surface only*.

It is framework-agnostic: the tokens, patterns, and rules below describe
*what* the system looks and feels like, not how a particular CSS
framework happens to express them. Where a value is given for the
dashboard or the native windows, it is the one the code uses: the
stylesheets in [`src/assets/`](src/assets), the components, and
[`ui/common.slint`](../ui/common.slint). For how the dashboard is built,
see [docs/the-dashboard.md](../docs/the-dashboard.md).

If a future project adopts this language — a sibling tool, a docs site,
a CLI status page — this is the source of truth.

---

## 1. Brand at a glance

> **Vigil — instrument-cluster clarity for live systems.**

The brand sits at the intersection of three sensibilities:

| Sensibility     | What it gives us                                                                                   |
|-----------------|----------------------------------------------------------------------------------------------------|
| **SOC / NOC**   | Dense numeric readouts, tabular digits, status chips, a pulsing "LIVE" dot, gridlined header chrome. |
| **Editorial**   | Generous letter-spacing on small caps, restrained type scale, lots of negative space.              |
| **Holographic** | Soft radial glows, glowing chart lines, translucent "glass" panels. (Gradient text and prismatic sheen belong to the landing surface.) |

If a single phrase had to capture the feel, it's **"glass over a dark
control room."** Surfaces are translucent, the chrome around them is
gridded and dimly lit, and accent colour appears only on the things
that matter — status, headings, primary actions, live data.

### Voice & tone

- **Plain, technical, confident.** "Live WebSocket streaming." Not
  "Power up your monitoring journey."
- **Numbers over adjectives.** "Redraws 30 times a second" beats
  "buttery smooth."
- **No exclamation marks. No emoji in product UI.**
- **Short paragraphs, declarative sentences.**
- **Operator-friendly.** Copy assumes a reader who reads logs.

---

## 2. The mark

The Vigil logo is an isometric **V** built from cubic blocks
([`SiteLogo.vue`](src/components/SiteLogo.vue)):

- The **left arm** is a single smooth prism — gradient flowing from
  pale cyan through teal into emerald along its length.
- The **right arm** is a stack of three cubes: blue/indigo at the
  bottom, purple in the middle, fuchsia/amber on top with a ~25°
  twist around the vertical axis.
- Both arms meet on a **cyan apex cube**, the brand's hero colour and
  the literal "point" of the V.
- A soft cyan→blue **radial halo** sits behind the mark.
- A subtle white **rim highlight** picks out the front bevels at small
  sizes so the cubic structure survives down to favicon scale.

**Signature drop-shadow:** `drop-shadow(0 6px 18px rgba(34, 211, 238, 0.35))`,
on the 45px mark in the browser's navbar. It intensifies on hover
(`0 8px 22px`, `0.55`) as the mark lifts 1px and turns −2°. In the
WebView2 window's bar the mark is 24px (20px in the compact layout)
with a tighter `drop-shadow(0 2px 8px rgba(34, 211, 238, 0.35))`.

The mark **never** appears single-coloured — its stack of colours is
the brand.

**Native windows:** [`ui/logo.slint`](../ui/logo.slint) draws the same
faces at 20px, without the white rim lines (at that size they would be
a fifth of a pixel wide), over a soft cyan glow in place of the
drop-shadow. Slint's software renderer fills each face with the first
colour of its gradient, so the faces are flat there; the stack of
colours still reads.

**Clear space:** at least the width of the apex cube on every side.

**Don't:**
- Don't recolour the mark to a single tint.
- Don't drop it onto a busy photographic background.
- Don't render it on a pure white surface without the halo —
  the whole composition reads as dark-first.

---

## 3. Colour system

The palette is built around a **deep navy substrate** and a small set
of **luminous accents** used like indicator LEDs.

### 3.1 Surfaces (dark, primary canvas)

The dashboard's dark tokens are defined on `body[data-theme="dark"]` in
[`dark.scss`](src/assets/dark.scss):

| Token           | Value                     | Role                                                        |
|-----------------|---------------------------|-------------------------------------------------------------|
| `--bg-page`     | `#0a0e17`                 | Page background; the loading overlay                        |
| `--bg-surface`  | `#0f172a`                 | Stat-card bodies, the service list, tables, dropdowns       |
| `--bg-elevated` | `#1e293b`                 | Hovered and active items in dropdowns and pagination; checkboxes |
| `--bg-hover`    | `rgba(255,255,255,0.04)`  | Hover wash (service rows, Settings)                         |
| `--bg-input`    | `rgba(255,255,255,0.05)`  | Form fields (Settings)                                      |
| `--header-grad` | `linear-gradient(135deg, #111827 0%, #1e293b 100%)` | Navbar, footer, section headers, stat-card headers |

Panel cards are `rgba(15, 23, 42, 0.55)` over the atmosphere (§8.2).

The **header gradient** is always `var(--header-grad)`, never a
hard-coded pair: its value changes with the theme (§3.2).

*Landing surface only:*

| Token    | Value     | Role                                   |
|----------|-----------|----------------------------------------|
| `--bg-0` | `#060a14` | Page background, deepest layer         |
| `--bg-1` | `#0b1220` | Default page surface                   |
| `--bg-2` | `#111827` | Header gradient start                  |
| `--bg-3` | `#1e293b` | Header gradient end / elevated surface |

### 3.2 Surfaces (light)

The brand is dark-first: the page ships with `data-theme="dark"`, so
new visitors get the dark theme, and their choice is remembered in the
browser. The light theme is narrower. It sits a step below white on
purpose — a cool grey page under off-white panels, slate text instead
of black — so no large area is pure white. The bars and headers stay
dark in both themes, a shade lighter in light mode.

The light values are defined on `body` in
[`main.scss`](src/assets/main.scss), as the base that `dark.scss`
overrides:

| Token             | Value                       | Role                                         |
|-------------------|-----------------------------|----------------------------------------------|
| `--page`          | `#e1e6ed`                   | Page background                              |
| `--surface`       | `#e9edf3`                   | Stat-card bodies, the service list           |
| `--surface-glass` | `rgba(240, 243, 248, 0.74)` | Panel cards, compact cards                   |
| `--surface-edge`  | `rgba(255, 255, 255, 0.55)` | Panel-card border                            |
| `--header-grad`   | `linear-gradient(135deg, #1c2638 0%, #2d3b51 100%)` | Navbar, footer, section and stat-card headers |

`dark.scss` redefines only `--header-grad` of these. Each component
that uses one of the others sets its own dark colour under
`body[data-theme="dark"]`.

In light mode the page wears a **fixed radial-glow gradient** behind
all content (see §6). Panels are translucent over it, with **no
backdrop blur**, on purpose: a blurred backdrop is worked out again for
the whole panel whenever anything inside it moves, which is every frame
of every chart, and the soft gradient behind looks the same blurred or
not.

`#eeeeee` survives only as the light loading overlay's background, and
`$brand: #f5f5f5` in `_variables.scss` is declared but not used.

### 3.3 Text scale

| Token              | Dark value | Use                                     |
|--------------------|------------|-----------------------------------------|
| `--text-primary`   | `#f1f5f9`  | Headings, values                        |
| `--text-secondary` | `#cbd5e1`  | Body copy on dark surfaces, table text  |
| `--text-muted`     | `#94a3b8`  | Labels, metadata, axis text             |
| `--text-dim`       | `#64748b`  | Eyebrows, footnotes, placeholders       |

Light mode has **no text tokens**. Body text is `#1e293b`. Components
hard-code `#111827` for large readings and titles, `#1f2937` for row
values and service names, `#6b7280` for labels and the units of large
readings, and `#9ca3af` for small row units and placeholders. They
either set a light colour and override it under
`body[data-theme="dark"]`, or use a dark token with a light fallback
(`var(--text-muted, #6b7280)`), which works because the tokens are not
defined in light mode. Text on the navbar and on section and stat-card
headers is `#f1f5f9` in both themes; the footer's is a dimmer
`#9ca3af`. The compact layout has its own text colours (§3.6).

### 3.4 Lines & dividers

| Token / value                                   | Use                                                        |
|-------------------------------------------------|------------------------------------------------------------|
| `--border-subtle` `rgba(148, 163, 184, 0.10)`   | Table and service-row dividers (dark)                      |
| `--border-default` `rgba(148, 163, 184, 0.16)`  | Table, dropdown, pagination and form borders (dark)        |
| `--border-accent` `rgba(96, 165, 250, 0.22)`    | DataTable header underline, active pagination item (dark)  |
| `rgba(96, 165, 250, 0.22)`                      | Underline of the navbar, section and stat-card headers; top edge of the footer (both themes) |
| `rgba(148, 163, 184, 0.14)`                     | Dark panel-card edge (`rgba(96, 165, 250, 0.28)` on hover) |
| `--surface-edge` `rgba(255, 255, 255, 0.55)`    | Light panel-card edge                                      |
| `rgba(255, 255, 255, 0.06–0.10)`                | Controls on the header chrome: chips, nav buttons, toggles, pills |

*Landing surface only:* `--line` `rgba(96, 165, 250, 0.14)` for default
borders, `--line-strong` `rgba(96, 165, 250, 0.22–0.32)` for header
underlines and accent edges.

**Dividers and panel edges on dark surfaces carry a faint blue or slate
cast** (`rgba(96, 165, 250, …)` or `rgba(148, 163, 184, …)`), never a
neutral grey — the tint is what keeps the dark theme from feeling grey.
Two things step outside the rule on purpose: controls sitting on the
dark header gradient take white-alpha borders, and light-theme panels
have a white edge.

### 3.5 Accent palette

These are the **indicator LEDs** of the system. Each accent has a lit
tone for icons, text and status, and a primary/secondary pair for chart
strokes; the glow is the stroke's primary at 0.55 alpha, used for
text-shadows and pulse dots.

| Name    | Icon / text | Chart primary → secondary | Glow                        | Used for |
|---------|-------------|---------------------------|-----------------------------|----------|
| Blue    | `#60a5fa`   | `#60a5fa` → `#93c5fd`     | `rgba(96, 165, 250, 0.55)`  | Default. Info, links, focus rings, Platform, `--accent-blue`. |
| Cyan    | `#22d3ee`   | `#22d3ee` → `#67e8f9`     | `rgba(34, 211, 238, 0.55)`  | **Brand colour** (apex, halo, the mark's glow). Network in. The gauge's "Active" band. |
| Green   | `#34d399`   | `#10b981` → `#34d399`     | `rgba(16, 185, 129, 0.55)`  | OK / live. Disk, Top Processes, disk read, the gauge's "Normal" band. |
| Purple  | `#c084fc`   | `#a78bfa` → `#c4b5fd`     | `rgba(167, 139, 250, 0.55)` | CPU. The lit icon of a checked toggle. |
| Pink    | `#f472b6`   | —                         | —                           | GPU. |
| Amber   | `#fbbf24`   | `#f59e0b` → `#fbbf24`     | `rgba(245, 158, 11, 0.55)`  | Warning / slow. Memory. The gauge's "Elevated" band. |
| Red     | `#f87171`   | `#ef4444` → `#f87171`     | `rgba(239, 68, 68, 0.55)`   | Critical / offline. Services. The gauge's "Critical" band. |
| Rose    | `#fb7185`   | `#f43f5e` → `#fb7185`     | `rgba(244, 63, 94, 0.55)`   | Network out. |
| Fuchsia | —           | `#d946ef` → `#e879f9`     | `rgba(217, 70, 239, 0.55)`  | Disk write. The mark's top block. |
| Slate   | `#cbd5e1`   | —                         | —                           | Neutral, unclassified; `#94a3b8` for the donut's "Other" slice and the CONNECTING chip. |

Emerald is spelled `green` in code. Note that green and amber charts
lead with the deeper 500 shade, while icons and status use the 400
shade, and that purple charts use violet (`#a78bfa`) where icons use
purple (`#c084fc`).

**Status semantics** (locked):

| State               | Dark token      | Dark      | Light text | Compact & native, light |
|---------------------|-----------------|-----------|------------|-------------------------|
| OK / live / online  | `--status-ok`   | `#34d399` | `#047857`  | `#059669`               |
| Warn / slow         | `--status-warn` | `#fbbf24` | `#b45309`  | `#d97706`               |
| Critical / offline  | `--status-crit` | `#f87171` | `#b91c1c`  | `#dc2626`               |
| Info                | `--status-info` | `#60a5fa` | —          | —                       |

Status dots, indicator bars and usage bars use the 500 shades
(`#10b981`, `#f59e0b`, `#ef4444`), bars as a gradient from the 500 to
the 400 shade. The navbar's status chip keeps the same colours in both
themes, as it sits on the dark bar: `#34d399` LIVE, `#fbbf24` STATIC,
`#f87171` RECONNECTING and OFFLINE, and slate `#94a3b8` CONNECTING
(§8.5). The thresholds:

- **Usage bars** (memory, disks): amber from 75%, red from 90%.
- **Gauges:** green under 50%, cyan from 50% ("Active"), amber from 75%
  ("Elevated"), red from 90% ("Critical"). The band's name is shown
  under the figure.
- **Services:** slow from 800 ms, offline when the check fails.
- **Temperatures** (CPU and GPU, in the web dashboard and the native
  windows alike): `#41b883` up to 50 °C, `#ff906b` above 50 °C,
  `#ff4136` above 70 °C. These are the Bootstrap theme colours set in
  `_variables.scss`, outside this palette.

Cyan is the **brand colour**. It never signals OK or failure — that's
green's and red's job — though the gauge uses it for its neutral
"Active" band, between Normal and Elevated.

### 3.6 The compact layout's palette

The compact layout (the WebView2 window below 900 CSS px wide) has its
own variables on `.compact-root` in
[`CompactDashboard.vue`](src/components/compact/CompactDashboard.vue).
The native windows carry the same values in the `Theme` global of
[`ui/common.slint`](../ui/common.slint). On light surfaces the accents
are a step deeper than in the dark theme, where the same hues are lit
up to stand out from near-black.

| Variable      | Light                     | Dark                       | Use                          |
|---------------|---------------------------|----------------------------|------------------------------|
| `--c-surface` | `var(--surface-glass)`    | `rgba(15, 23, 42, 0.6)`    | Card and panel fill          |
| `--c-border`  | `rgba(15, 23, 42, 0.08)`  | `rgba(148, 163, 184, 0.14)`| Card edge                    |
| `--c-hair`    | `rgba(15, 23, 42, 0.07)`  | `rgba(148, 163, 184, 0.09)`| Row rules                    |
| `--c-track`   | `rgba(15, 23, 42, 0.09)`  | `rgba(148, 163, 184, 0.14)`| The empty part of a bar      |
| `--c-text`    | `#1e293b`                 | `#f1f5f9`                  | Titles, values               |
| `--c-muted`   | `#64748b`                 | `#94a3b8`                  | Part names, sub-lines, units |
| `--c-dim`     | `#8492a6`                 | `#64748b`                  | Labels                       |
| `--c-accent`  | `#2563eb`                 | `#60a5fa`                  | Links, active sort, focus    |
| `--c-ok` / `--c-warn` / `--c-crit` | `#059669` / `#d97706` / `#dc2626` | `#34d399` / `#fbbf24` / `#f87171` | Status |

Tone accents, for each card's icon, sparkline and bar:

| `--t-…` | blue      | purple    | pink      | amber     | green     | cyan      | rose      | red       | slate     |
|---------|-----------|-----------|-----------|-----------|-----------|-----------|-----------|-----------|-----------|
| Light   | `#3b82f6` | `#9a5cf0` | `#db3f93` | `#d98a0b` | `#10a37a` | `#0e9bb8` | `#e5486a` | `#e0484d` | `#64748b` |
| Dark    | `#60a5fa` | `#c084fc` | `#f472b6` | `#fbbf24` | `#34d399` | `#22d3ee` | `#fb7185` | `#f87171` | `#cbd5e1` |

### 3.7 Rules

- **Never** use saturated accents as large backgrounds. They appear at
  10–15% opacity for tone backgrounds, ~22–28% opacity for accent
  borders, and at full strength only on text, icons, strokes, dots and
  thin bars. Two deliberate exceptions: the Settings save button is
  solid `#2563eb` (web and native), and the window's close button turns
  Windows' red `#c42b1c` on hover.
- **No more than two accents** in a single component. The mark, the
  landing hero gradient (cyan → blue → purple) and the per-process
  colours of Top Processes (§9) are the exceptions.
- **No large area is pure white or pure black.** The light page is
  `#e1e6ed` under `#e9edf3` or translucent panels with `#1e293b` text;
  the dark page is `#0a0e17`. Pure white appears only in small, bright
  marks: hover text on the bar's buttons, the gauge's end cap, the line
  chart's head dot, the save button's label, and hover text in
  Bootstrap's dark dropdowns and pagination. Nothing is drawn in pure
  black.

---

## 4. Typography

Vigil uses three font families by role, plus a fourth that the
dashboard names for titles but never loads.

| Role                  | Family, as named in CSS                          | Where                                                              |
|-----------------------|--------------------------------------------------|--------------------------------------------------------------------|
| **UI / body**         | `Montserrat` → `Open Sans` → sans-serif          | All body text; the big stat-card figures (`.metric-num`, with `Exo 2` as its fallback). Weights 400–700. |
| **Readings**          | `Lato`, 200–300 for figures                      | Chart readouts, gauge and donut figures, compact values, DataTable cells, disk names. |
| **Figures / data**    | `IBM Plex Mono` → `ui-monospace` → system mono   | Chips, metric labels, sub-lines, numeric cells, Settings figures. Some spots name bare `ui-monospace`. |
| **Titles** (caps)     | `IBM Plex Sans` → `Inter` → `system-ui`          | Section and stat-card titles, the navbar's eyebrow and title, DataTable headers. |

**What actually loads.** The dashboard imports its web fonts from
Google Fonts at runtime ([`main.scss`](src/assets/main.scss)): Lato and
Montserrat, which it uses; Open Sans and Exo 2, which appear only as
fallbacks; and Noto Sans, Nunito, Oxygen, Orbitron and Ubuntu, which
nothing uses. Every page load fetches them, in the WebView2 window as
in a browser; without internet access the text falls back to system
fonts. IBM Plex Sans, IBM Plex Mono and Inter are named but never
loaded, so unless the viewer has them installed, titles render in the
system UI font (Segoe UI on Windows) and mono text in the system
monospace font (Consolas on Windows).

**The native windows** embed their fonts: Montserrat 500/600/700 as
the default, IBM Plex Mono 400/600/700 for details and figures, and Lato
300 for the large readings
([ui/fonts/README.md](../ui/fonts/README.md)). Their titles are
Montserrat 700, not IBM Plex Sans.

A new surface that wants these faces should bundle them, as `ui/fonts`
does, rather than name them and depend on what the viewer has
installed.

**Tabular figures are required for any number that updates in place.**
Set `font-variant-numeric: tabular-nums; font-feature-settings: "tnum";`
on metric values, footers, and table cells so digits don't shift width.

### 4.1 Type scale

A six-step scale, defined as custom properties on `:root` in
`main.scss` so components can reference it consistently.

| Token          | Size  | Use                                                                    |
|----------------|-------|------------------------------------------------------------------------|
| `--fs-micro`   | 10 px | Chips, badges, eyebrows, metric labels, footer pills                   |
| `--fs-caption` | 12 px | URLs, mono data rows, secondary labels                                 |
| `--fs-body`    | 14 px | Body copy, list-item names; section and stat-card titles (caps)        |
| `--fs-heading` | 16 px | The navbar title, the Platform card's distro name, service latency on narrow cards |
| `--fs-display` | 24 px | Service latency figures, Settings figures                              |
| `--fs-hero`    | 30 px | Primary "instrument" numbers: the CPU, GPU, memory and disk figures    |

Chart readouts sit outside the scale and size themselves: the line
chart's readout is `1.4rem` Lato 200, the gauge figure scales with the
gauge (`clamp(1.25rem, 22cqi, 3rem)`), and the donut's centre is
`1.55rem`. The compact layout and the native windows use their own
pixel sizes: 11px titles, 10.5px mono sub-lines, 9.5px labels and 19px
Lato values.

*Landing surface only:* hero headings scale fluidly,
`clamp(2.4rem, 5.6vw, 4.4rem)` with `letter-spacing: -0.03em` and
`font-weight: 700`.

### 4.2 Letter-spacing

Letter-spacing is **expressive**, not incidental:

| Context                                        | Tracking            |
|------------------------------------------------|---------------------|
| Landing hero / large display                   | `-0.03em` (tight)   |
| Landing section titles                         | `-0.02em`           |
| Large Lato readings                            | `-0.01` to `-0.02em`|
| Body copy                                      | default (0)         |
| Footer pills, node chip                        | `+0.06em`           |
| Section / stat-card titles (caps)              | `+0.06–0.10em`      |
| Compact card titles (caps)                     | `+0.09em`           |
| Status chips, table headers (caps)             | `+0.16em`           |
| Eyebrows, metric labels, gauge status (caps)   | `+0.18–0.22em`      |

The rule of thumb: **the smaller and more upper-case the text, the
wider its tracking.** This is what gives the small mono labels their
"control panel" feel.

### 4.3 The eyebrow

The eyebrow is a recurring micro-component. In the dashboard it is the
"VIGIL" above the navbar's title in a browser:

```
font-family: IBM Plex Sans   /* renders as system-ui; see §4 */
font-size:   var(--fs-micro) /* 10px */
font-weight: 700
letter-spacing: 0.22em
text-transform: uppercase
color: #60a5fa               /* on the dark bar */
```

Its mono sibling labels a figure — `CPU LOAD`, `UTILIZATION`,
`SYSTEM` — in IBM Plex Mono 600 at 10px, `+0.18em`, `#6b7280`
(`--text-muted` in dark).

On the landing surface the eyebrow introduces a section, names a tag
(`BACKEND`, `FRONTEND`), or labels a hero pulse
(`LIVE · 1Hz STREAMING`), coloured `var(--text-dim)`, cyan or blue.

### 4.4 The accent gradient text (landing surface only)

Used **once per page**, on the hero key phrase:

```
background: linear-gradient(120deg, var(--cyan) 10%, var(--blue) 50%, var(--purple) 95%);
-webkit-background-clip: text;
background-clip: text;
-webkit-text-fill-color: transparent;
```

Don't apply this to anything other than a single short phrase.
Repetition breaks its impact.

---

## 5. Spacing, radii, elevation

### 5.1 Radii

| Value         | Use                                                                          |
|---------------|------------------------------------------------------------------------------|
| 4 px          | Footer pills                                                                 |
| 6 px          | Status and node chips; compact panel-head icon tiles; Settings buttons and inputs (web and native) |
| 7 px          | Stat-card and compact-card icon tiles                                        |
| 8 px          | Section-header icon tiles                                                    |
| 9 px          | Compact cards and panels (web and native)                                    |
| 14 px         | Panel cards                                                                  |
| 999 px (pill) | Nav buttons, toggle tracks, the Services status pill, file-system badges, bars |

*Landing surface only:* `--r-sm` 8px (status chips, icon tiles,
inputs), `--r-md` 12px (cards, terminals, feature tiles), `--r-lg` 18px
(hero browser frame, CTA cards), and 999px pills for buttons, the hero
eyebrow and stack pills.

### 5.2 Component padding

| Component          | Padding                                         |
|--------------------|-------------------------------------------------|
| Section header     | `0.6rem 1rem`                                   |
| Stat card header   | `0.55rem 0.9rem`                                |
| Stat card body     | `0.7rem 0.95rem 0.85rem`                        |
| Panel card body    | `0.85rem 1rem 0.95rem`                          |
| Chip               | `0.32rem 0.7rem` (`0.2rem 0.55rem` in the window's bar) |
| Footer pill        | `0.18rem 0.55rem`                               |
| Settings button    | `0.4rem 0.8rem`                                 |
| Compact card       | `7px 10px`                                      |

*Landing surface only:* default button `0.55rem 1rem`, pill
`0.45rem 0.9rem`, marketing section `5rem 0` vertical, hero
`6rem 0 4rem`.

Cards and chrome **tighten on mobile** (`<576px`): horizontal padding
drops by `0.1–0.15rem` (stat card body `0.6rem 0.8rem 0.7rem`, panel
body `0.7rem 0.85rem 0.8rem`) and stat-card icon tiles shrink from 26px
to 24px. Section headers also grow a little taller
(`0.75rem 0.9rem`).

### 5.3 Elevation

There are **two** shadow recipes. Use them; do not invent new ones.

**Soft glass (panels).** Light:
```
0 1px 0 rgba(255, 255, 255, 0.5) inset,
0 8px 24px -8px rgba(15, 23, 42, 0.16),
0 24px 48px -16px rgba(15, 23, 42, 0.16)
```

On hover, translate the card `-2px` on Y and deepen the outer shadows:
```
0 1px 0 rgba(255, 255, 255, 0.5) inset,
0 12px 32px -10px rgba(15, 23, 42, 0.22),
0 32px 64px -20px rgba(15, 23, 42, 0.22)
```

Dark mode keeps a fainter inset highlight, darkens the shadows and adds
a hairline blue ring:
```
0 1px 0 rgba(255, 255, 255, 0.04) inset,
0 8px 24px -8px rgba(0, 0, 0, 0.55),
0 28px 56px -18px rgba(0, 0, 0, 0.6),
0 0 0 1px rgba(96, 165, 250, 0.05)
```

On dark hover the border turns `rgba(96, 165, 250, 0.28)` and a soft
blue rim glow joins:
```
0 1px 0 rgba(255, 255, 255, 0.05) inset,
0 12px 32px -10px rgba(0, 0, 0, 0.65),
0 36px 72px -20px rgba(0, 0, 0, 0.7),
0 0 24px -4px rgba(96, 165, 250, 0.18)
```

Transform, shadow and border move together over `0.25s ease`.

**Dark drama (browser frame) — landing surface only:**
```
0 30px 80px -20px rgba(2, 6, 23, 0.7),
0 0 0 1px rgba(96, 165, 250, 0.06) inset
```

On hover, add a cyan rim glow:
```
0 0 60px -10px rgba(34, 211, 238, 0.45)
```

Compact cards have no shadow and don't lift. The native windows draw no
shadows at all: Slint's software renderer does not draw them.

---

## 6. Atmosphere

Every full-screen surface in the system carries an **atmosphere
layer** — fixed to the viewport, behind everything, pointer-events
none. It's what makes the brand feel like a place rather than a page.

### 6.1 Radial glow gradients

Light mode (`body::before` in `main.scss`):
```
radial-gradient(900px  circle at 12% 8%,   rgba(96, 165, 250, 0.16), transparent 65%),
radial-gradient(800px  circle at 88% 22%,  rgba(167, 139, 250, 0.13), transparent 65%),
radial-gradient(1000px circle at 55% 110%, rgba(34, 211, 238, 0.12), transparent 65%),
radial-gradient(700px  circle at 30% 85%,  rgba(16, 185, 129, 0.07), transparent 60%)
```

Dark mode is the same composition with stronger opacities and an
extra warm blob to break the cool palette:
```
radial-gradient(1000px circle at 10% 6%,   rgba(96, 165, 250, 0.28), transparent 60%),
radial-gradient(900px  circle at 92% 18%,  rgba(167, 139, 250, 0.22), transparent 60%),
radial-gradient(1100px circle at 55% 115%, rgba(34, 211, 238, 0.22), transparent 60%),
radial-gradient(750px  circle at 25% 80%,  rgba(245, 158, 11, 0.12), transparent 55%),
radial-gradient(700px  circle at 80% 65%,  rgba(244, 63, 94, 0.10),  transparent 55%)
```

The native windows paint the same glows on the CPU
([`src/native/backdrop.rs`](../src/native/backdrop.rs)) once per window
size and theme, at the same places and sizes, and show the result as a
single picture.

The dashboard's atmosphere is still. *Landing surface only:* it adds a
slow drift (`atmoShift 24s ease-in-out infinite alternate`) — a 2%
vertical translate, no more — and disables it under
`@media (prefers-reduced-motion: reduce)`.

### 6.2 Grid overlay

The dark header chrome — navbar, footer, section headers, stat-card
headers — is overlaid with a faint blueprint grid:

```
linear-gradient(rgba(96, 165, 250, 0.04) 1px, transparent 1px),
linear-gradient(90deg, rgba(96, 165, 250, 0.04) 1px, transparent 1px);
background-size: 32px;   /* 28px on stat-card headers */
opacity: 0.6;            /* 0.5 on the footer and stat-card headers */
```

The dashboard's atmosphere has no grid, and neither do the native
windows' bars. *Landing surface only:* CTA cards carry the grid too, and
the atmosphere carries it masked with a radial fade so it only appears
in the upper-centre band:

```
mask-image: radial-gradient(ellipse at center top, black 30%, transparent 75%);
```

### 6.3 Corner glows

The same header chrome adds a second pseudo-layer with
**corner-radial accents** — a brighter blue blob at the top-left
(`rgba(59, 130, 246, 0.08–0.16)`) and a fainter cyan blob at the
bottom-right (`rgba(34, 211, 238, 0.06–0.10)`). Stack order is:

1. Base gradient (`var(--header-grad)`: `#111827 → #1e293b` dark,
   `#1c2638 → #2d3b51` light)
2. Grid overlay (pseudo `::before`)
3. Corner glows (pseudo `::after`)
4. Content (`position: relative; z-index: 1`)

This three-layer recipe is what makes the chrome readable as a single
material. Apply it consistently — it is *the* signature.

The native windows' title bar (`BarBack` in
[`ui/common.slint`](../ui/common.slint)) keeps layers 1 and 3: the same
gradient stops, a blue glow at the top-left and a cyan one at the
bottom-right, and the `0.22` blue underline. It has no grid.

---

## 7. Iconography

Icons follow a **tone tile** pattern: the icon itself is coloured,
sitting inside a translucent tile of the same colour, ringed by a
slightly stronger inset border of the same colour.

```
.icon-tile {
  width: 20–30px;
  height: 20–30px;
  border-radius: 6–8px;   /* 20px/6px compact panel heads,
                             26px/7px stat and compact cards,
                             30px/8px section headers */
  display: inline-flex;
  align-items: center;
  justify-content: center;
}
.icon-tile.tone-blue {
  background:  rgba(59, 130, 246, 0.15);
  color:       #60a5fa;
  box-shadow:  inset 0 0 0 1px rgba(59, 130, 246, 0.25);
}
```

The tile is tinted with the tone's 500 shade (`#3b82f6`, `#a855f7`,
`#ec4899`, `#f59e0b`, `#10b981`, `#ef4444`, all at 0.15; cyan `#22d3ee`
at 0.14) and the icon takes its 400 shade (§3.5). Slate uses `#94a3b8`
at 0.12 and 0.2 with a `#cbd5e1` icon. In the compact layout the icon
takes the `--t-…` colour (§3.6). The native windows' `Tile` draws the
same 0.15 fill with a 1px border at 0.25, 7px round when wider than
22px and 6px otherwise.

Tone names differ a little by component; all of them spell emerald
`green`:

| Component           | Tones                                                   |
|---------------------|---------------------------------------------------------|
| `SectionHeader`     | blue, purple, amber, green, red, slate                  |
| `StatCard`          | the same, plus pink                                     |
| `CompactCard`       | blue, purple, pink, amber, green, cyan, red, slate      |
| `RealtimeLineChart` | blue, purple, amber, green, cyan, rose                  |

Icon tiles use `red`; `rose` marks network out only (its chart line,
and its figure and sparkline in the compact card).
Toggle thumbs take no tone: they are always `#f9fafb`.

Each metric keeps its tone everywhere — stat cards, compact cards and
the native windows: Platform blue, CPU purple, GPU pink, Memory amber,
Disk green, Network cyan. Of the panels, Services is red and Top
Processes and Storage green; the System Resources and Network Traffic
headers are blue.

The dashboard draws its icons from **Font Awesome Free 7.2's solid
set** (filled glyphs) through `fontawesome-svg-core`
([`src/utilities/icons.ts`](src/utilities/icons.ts)); the native windows
carry the same outlines as paths in [`ui/icons.slint`](../ui/icons.slint).
Font Awesome Free has no graphics-card glyph, so Vigil registers its
own, `fa-solid fa-gpu-card`: a card seen from its fan side, with its
bracket on the left and its connector below. The same outline is
`Icons.gpu-card` in `ui/icons.slint`.

*Landing surface only:* icons are inline outline SVGs (stroke 2,
rounded line caps and joins). Avoid filled glyphs there except for
chevrons, dots, and small UI affordances.

---

## 8. Components

Every component below is described as a **recipe** — what it's made
of, not what library renders it.

### 8.1 Section header

The dashboard's most recurring chrome element.

- Header gradient (`var(--header-grad)`)
- Grid overlay + corner glows (the §6 recipe)
- Bottom border: `1px solid rgba(96, 165, 250, 0.22)`
- Left side: 30px tone-tile icon + title (14px caps, weight 600,
  `+0.06em`) + optional mono subtitle (10px caps, `+0.08em`, `#9ca3af`)
- Right side: optional slot for actions (Top Processes' view toggle,
  the Services status pill)

### 8.2 Panel card

A glassy card used for every dashboard section body:

- Radius `14px`, overflow hidden
- Light: `background: var(--surface-glass)` (`rgba(240, 243, 248, 0.74)`),
  border `var(--surface-edge)` (`rgba(255, 255, 255, 0.55)`)
- Dark: `background: rgba(15, 23, 42, 0.55)`,
  border `rgba(148, 163, 184, 0.14)`
- No `backdrop-filter`, on purpose (§3.2)
- Soft-glass shadow recipe (§5.3)
- Hover: lift `-2px`, deepen shadow; on dark, the blue rim (border
  `rgba(96, 165, 250, 0.28)` and a `rgba(96, 165, 250, 0.18)` glow)
- Children: typically a section header on top, body padding
  `0.85rem 1rem 0.95rem`

### 8.3 Stat card

A **panel card** specialised for a single metric:

- Header gradient + grid overlay (28px) + corner glows
- 26px tone-tile icon + caps title (14px, `+0.10em` tracking)
- Body is `var(--surface)` (`#e9edf3`) in light and `--bg-surface`
  (`#0f172a`) in dark, padded `0.7rem 0.95rem 0.85rem`
- The headline number uses the `metric-num` recipe at `--fs-hero`,
  weight 400, with a mono eyebrow label under it (`CPU LOAD`):
  ```
  font-family: Montserrat / Exo 2 / monospace;
  font-feature-settings: "tnum";
  font-variant-numeric: tabular-nums;
  letter-spacing: 0.01em;
  ```

### 8.4 Compact card

One row of the compact layout
([`CompactCard.vue`](src/components/compact/CompactCard.vue)); the native
compact window draws the same card ([`ui/compact.slint`](../ui/compact.slint)).

- Radius `9px`, padding `7px 10px`, fill `--c-surface`, 1px
  `--c-border`; no shadow, no hover lift
- One 30px row: tone tile · text · sparkline · reading
- Tone tile: 26px, 7px radius, 12px icon
- Title: 11px, weight 700, caps, `+0.09em`, `--c-text`; the part's
  name follows in 10px/500 `--c-muted` and is cut short first
- Sub-line: IBM Plex Mono 10.5px, `--c-muted`, tabular figures
- Sparkline: 26px tall, 26% of the row (96–320px), the first thing to
  give way in a narrow window
- Reading: Lato 300 at 19px, `-0.01em`, tabular, with a 10px/500 unit
  in `--c-muted`; at least 62px wide
- Optional 3px bar along the bottom, in the card's tone over `--c-track`

The Services and Top Processes panels share the card's fill and edge,
with a 32px head: a 20px/6px tone tile and an 11px/700 caps title.

### 8.5 Chips

Tight, mono, all-caps, semantic-colour blocks: padding
`0.32rem 0.7rem`, radius 6px, 10px type.

| Variant       | Background                | Border                    | Colour                    | Type                               |
|---------------|---------------------------|---------------------------|---------------------------|------------------------------------|
| Status        | `rgba(255,255,255,0.04)`  | `rgba(255,255,255,0.08)`  | currentColor, by state    | IBM Plex Mono 700, `+0.16em`       |
| Node id       | `rgba(255,255,255,0.03)`  | `rgba(255,255,255,0.06)`  | `#cbd5e1`                 | system mono 600, `+0.06em`         |

Status chips include a **dot**: 7px round, `background: currentColor`,
`box-shadow: 0 0 10px currentColor`. The status chip says where the
dashboard's data stands, not only the mode chosen with the live switch:

| State          | Colour            | Dot    | When                                                      |
|----------------|-------------------|--------|-----------------------------------------------------------|
| `LIVE`         | `#34d399` green   | pulses | Live readings are arriving                                |
| `CONNECTING`   | `#94a3b8` slate   | pulses | The live feed is opening, before its first reading        |
| `RECONNECTING` | `#f87171` red     | pulses | The live feed failed or was lost; it is being tried again |
| `STATIC`       | `#fbbf24` amber   | steady | Static mode: a snapshot, read again every 30 seconds      |
| `OFFLINE`      | `#f87171` red     | steady | Static mode, and the last read failed                     |

The pulse is 1.4s of opacity, ease-in-out (`0% → 1, 50% → 0.4,
100% → 1`): the dot pulses throughout live mode and holds still in
static mode. Each state also carries a tooltip that says it in words.

In the compact layout the chip is 9px with a 6px dot, the node chip is
hidden, and below 380px wide the word goes and the dot says it alone.
The native compact window draws the same chip (6px radius, `0.04`
fill, `0.08` edge, IBM Plex Mono 700 at 9px) with a dot that neither
glows nor pulses, shows only the mode (LIVE or STATIC), and drops the
word below 380px too.

### 8.6 Pills

The dashboard's footer pills (version, region, instance):

```
padding: 0.18rem 0.55rem;   /* 0.15rem 0.45rem below 576px */
border-radius: 4px;
background: rgba(255, 255, 255, 0.04);
border: 1px solid rgba(255, 255, 255, 0.08);
color: #94a3b8;
font-family: system mono, with tabular figures;
font-size: var(--fs-micro);
font-weight: 600;
letter-spacing: 0.06em;
```

The Services status pill in its section header is the round one:
999px radius, padding `0.4rem 0.85rem`, background
`rgba(255, 255, 255, 0.06)`, border `rgba(255, 255, 255, 0.08)`,
10px/700 caps at `+0.12em`, with an 8px glowing dot in the status
colour.

*Landing surface only* — stack lists and version badges:

```
padding: 0.45rem 0.9rem;
border-radius: 999px;
background: rgba(255, 255, 255, 0.04);
border: 1px solid var(--line);
font-family: mono;
font-size: 0.74rem;
letter-spacing: 0.06em;
```

### 8.7 Buttons

The dashboard has these kinds of button:

| Kind               | Where                                   | Recipe |
|--------------------|-----------------------------------------|--------|
| **Nav button**     | The gear in the bar                     | 30×24px pill, `rgba(255,255,255,0.06)` fill, `0.1` white edge, `#cbd5e1` icon; on hover or focus `0.1` / `0.18` and a white icon. |
| **Caption buttons**| The WebView2 window's bar               | 46px wide (40px in the compact layout), the bar's full height, transparent, `#cbd5e1` glyph; hover `rgba(255,255,255,0.1)` with a white glyph, pressed `0.16`; Close turns `#c42b1c` on hover and `#b3271a` pressed. |
| **Segmented toggle** | Top Processes' charts/table view      | `rgba(148,163,184,0.08)` fill, `rgba(96,165,250,0.22)` edge, `#cbd5e1` icon; active is green: `rgba(16,185,129,0.18)` fill, `rgba(16,185,129,0.4)` edge, `#34d399` icon. |
| **Text buttons**   | Compact sort headings, "View all"       | Bare text. The active sort is `--c-accent` with a `↓`; links underline on hover. |
| **Settings buttons** | The Settings page and window          | 6px radius, `0.4rem 0.8rem`. Default: input fill and border. Primary (save): solid `#2563eb`, `#1d4ed8` on hover, white text. Danger: critical-colour text and a 45% critical edge on a transparent fill. Quiet: no fill, no edge. |

Keep to these kinds: a new control should reuse one rather than add a
variant. The only recoloured buttons are the save button and the danger
kind, which stays outlined, never filled red. If something else needs to
feel more critical, change the iconography or add a status dot — don't
recolour the button.

The native windows use the same kinds: Settings' `Button` has the
ordinary, save, danger and quiet forms, and the caption buttons are
40px with the same close red.

*Landing surface only* — two variants:

**Default (ghost)**
```
padding: 0.55rem 1rem;
border-radius: 999px;
border: 1px solid var(--line-strong);
background: rgba(255, 255, 255, 0.03);
color: var(--text);
font-family: IBM Plex Sans;
font-weight: 600;
letter-spacing: 0.02em;
```
On hover: lift `-1px`, brighten background, border → blue.

**Primary**
```
background: linear-gradient(135deg, #60a5fa, #22d3ee);  /* blue → cyan */
color: #0b1220;                                          /* dark text on bright button */
border-color: transparent;
box-shadow:
  0 12px 30px -12px rgba(34, 211, 238, 0.55),
  inset 0 0 0 1px rgba(255, 255, 255, 0.25);
```

**Don't** use a third variant on the landing surface.

### 8.8 Toggle switch

Pill-shaped track, `50px × 24px` (`40px × 20px` in the compact layout),
with **icons baked in at both ends**: sun and moon for the theme, bolt
and pause for live data. The thumb is an 18px `#f9fafb` circle (14px
compact) with a `0 2px 6px rgba(0, 0, 0, 0.45)` shadow; it sits 2px
in and slides 26px (20px compact) when checked. The icons sit above
the thumb and **change colour** to show the state:

- Unchecked: left icon amber `#fbbf24`, right icon slate `#94a3b8`
- Checked: left icon dims to `#6b7280`, right icon lights purple `#c084fc`

The theme switch is checked in dark mode; the live switch is checked
while streaming.

Track background: `rgba(255, 255, 255, 0.06)` ↑ to `0.10` on hover,
with its `0.1` border ↑ to `0.18`. Thumb transition:
`transform 0.25s cubic-bezier(0.34, 1.56, 0.64, 1)` — a slight
overshoot is part of the brand.

The native compact window has a moon button in place of the theme
switch (a 26×20px pill, its moon lit `#c084fc` while dark). The native
Settings window's switches are smaller and quieter: a 28×16px track
that fills with the save blue when on, and a 12px `#f9fafb` thumb that
slides over 150ms ease-out.

### 8.9 Hero eyebrow (landing surface only)

A pulsing live badge: pill-shaped, emerald-tinted, with a glowing dot.

```
padding: 0.35rem 0.75rem;
border-radius: 999px;
background: rgba(52, 211, 153, 0.08);
border: 1px solid rgba(52, 211, 153, 0.28);
color: #34d399;
font-family: IBM Plex Mono;
font-size: 0.7rem;
letter-spacing: 0.18em;
```

### 8.10 Browser frame (landing surface only)

Used to present screenshots:

- Outer radius `--r-lg`, border `--line-strong`, dark drama shadow
- Header bar `0.7rem 1rem` with three coloured dots
  (rose, amber, emerald, all 50% opacity) and a faux URL bar with a
  green lock dot
- On hover: `perspective(1400px)` + cursor-tracked `rotateX/rotateY`
  (max ~10°), holographic diagonal sheen tracks the cursor, plus a
  ~210px white-radial spotlight glare. All pointer effects are
  disabled under `prefers-reduced-motion: reduce`.

### 8.11 Terminal block (landing surface only)

Used to present commands. Same radius / shadow as the browser frame,
slightly darker background (`#0a0e18`), header bar with three dots
plus a mono label (`~/path — bash`).

Code colouring (consistent across the brand):

| Class          | Colour            | Use                        |
|----------------|-------------------|----------------------------|
| `term-prompt`  | cyan `#22d3ee`    | `$`                        |
| `term-cmd`     | `#f1f5f9`         | the command                |
| `term-flag`    | amber `#fbbf24`   | `--flag` / inline literals |
| `term-string`  | emerald `#34d399` | quoted strings, URLs       |
| `term-comment` | dim slate, italic | `# comments`               |

### 8.12 Architecture node (landing surface only)

Two boxes connected by a glowing arrow (used to depict a system
topology):

- Each node: `panel-card` styling + an `arch-tag` eyebrow
  (mono, +0.18em, dim) + a heading + a bulleted list with **5px round
  bullets** in the tone colour
- The connector: an inline SVG arrow in cyan with
  `filter: drop-shadow(0 0 8px var(--cyan))`, plus a tiny mono caption
  beneath (`JSON · 1 Hz`)

This pattern generalises — anywhere you need to show "A talks to B."

---

## 9. Data visualisation

Charts are first-class brand surfaces. The rules:

1. **One tone per series.** A single-series chart picks one tone
   (CPU purple, memory amber); a two-series chart gives each its own
   (network: cyan in, rose out; disk I/O: green read, fuchsia write).
   Each series uses its tone's primary, secondary and glow only. The
   gauge changes tone with its band and names the band (§3.5).
2. **Glow lines, not flat lines.** Strokes are 2.25px with round caps
   and joins. The glow is one SVG filter on the line itself:
   `feGaussianBlur` (`stdDeviation 3`) merged under the
   `SourceGraphic`. The tone's `glow` colour is for the readout's
   text-shadow (and, on the CPU and memory charts, its pulse dot). The
   line's head there is a white dot ringed in the tone, over a faint halo
   twice its size.
3. **Stroke gradients along the X axis.** Lines run from the secondary
   at the left (oldest) to the primary at the right (newest),
   suggesting movement. The area beneath fades from the primary at 0.32
   (0.28 on two-series charts) to nothing.
4. **Subtle axes.** No domain line. Grid and tick lines are dashed
   `2 4`: `rgba(15, 23, 42, 0.18)` in light, `rgba(148, 163, 184, 0.28)`
   in dark, both dimmed further to 0.2 opacity by the global `.axis line`
   rule in `main.scss` and `dark.scss`. Tick text is Lato 10px at
   `+0.04em`, `#94a3b8` (`--text-muted` in dark). Time ticks fall every 5s (10s on charts
   under 320px wide) and fade out over the last 32px at either edge.
   Never bold the axis.
5. **Tabular numerics on every label.** No exceptions for tick text,
   tooltips, or legends. Where the code stands: the readouts set them;
   the axis tick text and the gauge figure do not.
6. **Rolling windows have a fixed range.** Each live chart shows a
   30-second window, sampled every 500 ms and drawn on the shared 30
   frames-a-second clock (§10). Network and disk I/O scale their Y axis
   smoothly, easing toward 1.2× the largest visible value with a
   64 KiB/s floor; CPU is fixed at 0–100% and memory at 0 to the total
   GiB, rounded up. A change of range or size redraws the chart from
   scratch and starts its history again.

The tone palette for single-series line charts is `TONES` in
[`RealtimeLineChart.vue`](src/components/charts/RealtimeLineChart.vue);
the network, disk I/O and gauge charts set their pairs in their own
files, with the values in §3.5's chart column:

```ts
{
  blue:   { primary: "#60a5fa", secondary: "#93c5fd", glow: "rgba(96, 165, 250, 0.55)" },
  purple: { primary: "#a78bfa", secondary: "#c4b5fd", glow: "rgba(167, 139, 250, 0.55)" },
  amber:  { primary: "#f59e0b", secondary: "#fbbf24", glow: "rgba(245, 158, 11, 0.55)" },
  green:  { primary: "#10b981", secondary: "#34d399", glow: "rgba(16, 185, 129, 0.55)" },
  cyan:   { primary: "#22d3ee", secondary: "#67e8f9", glow: "rgba(34, 211, 238, 0.55)" },
  rose:   { primary: "#f43f5e", secondary: "#fb7185", glow: "rgba(244, 63, 94, 0.55)" },
}
```

**Per-process colours.** The bar chart and donut of Top Processes
colour each process with `seriesToColor` in
[`src/stores/system.ts`](src/stores/system.ts): a fixed colour for a few
known names (`mysqld` `#00758f`, `node` `#5cb85c`, …), otherwise one
hashed from the name. The donut folds everything past six slices into
"Other" (`#94a3b8`). This is the one place colour does not come from
the palette.

**Sparklines.** The compact cards' sparklines keep the last 60
readings, drawn as a 1.5px line with no glow over a fill of the tone
fading from 0.28 to nothing. They redraw only when a new reading
arrives, not on the frame clock. The native compact window draws the
same sparklines ([`src/compact/spark.rs`](../src/compact/spark.rs)).

---

## 10. Motion

Motion in Vigil is **slow, soft, and informative.** These patterns
recur:

| Pattern              | Use                                     | Recipe |
|----------------------|-----------------------------------------|--------|
| **Live pulse**       | The status chip's dot in live mode (LIVE, CONNECTING, RECONNECTING); the readout dot of the CPU and memory charts | 1.4s opacity `1 → 0.4 → 1` (chip); 1.6s opacity to 0.55 and scale to 0.7 (readout) |
| **Status pulse**     | Service dots                            | Online: a ring that grows to 3× and fades, 2.2s. Slow: 1.6s, opacity to 0.55, scale to 0.85 |
| **Lift on hover**    | Panel cards; the mark                   | Cards `-2px` over 0.25s ease with a deeper shadow; the mark `-1px` and `-2°` over 320ms `cubic-bezier(.2,.8,.2,1)` |
| **Tween on data**    | The gauge arc on each new value; the bar chart's and donut's intros | 700ms (gauge), 800ms (bars), 900ms (donut), ease-out cubic, on the shared clock |
| **Reveal-on-scroll** | Landing surface only: sections          | `opacity 0 → 1`, `translateY 18px → 0`, 700ms `cubic-bezier(.2,.8,.2,1)`, fired by IntersectionObserver |

Plus:

- **One clock for charts.** Every moving chart draws on a shared clock
  at 30 frames a second (`DRAW_EVERY_MS` in
  [`frame-loop.ts`](src/utilities/frame-loop.ts)). It asks for no
  frames while the page is hidden or a chart is scrolled out of view,
  and none when nothing is moving.
- **Toggle thumb overshoot**: 0.25s `cubic-bezier(0.34, 1.56, 0.64, 1)`.
- **Colour changes** (gauge bands, hovers) ease over 0.12–0.3s.
- **Layout switch**: the change between the compact and full layouts
  fades over 1s.
- **Loader**: three rings spin at 1.4s, 1.8s (reversed) and 2.2s.
- *Landing surface only:* **atmosphere drift** (24s); **heartbeat**,
  2.4s ease-in-out, scale `1 → 1.18 → 0.95 → 1` on the rose heart in the
  footer signature line (the dashboard's footer has no heart);
  **holographic sheen + spotlight**, on hover-capable inputs,
  cursor-tracked.

The native windows barely move. Their only animation is the Settings
switch's 150ms slide: the LIVE dot does not pulse, cards don't lift,
and a window draws only when something on it changes.

**Gate every animation behind
`@media (prefers-reduced-motion: reduce)`.** The landing surface does:
the browser-frame tilt and atmosphere drift are disabled there, the
heart stops, and reveal elements skip the transition (visible
immediately, no transform). The dashboard has no reduced-motion rules of
its own — its pulses, spinners and tweens run regardless, and only
Bootstrap's own rules respond to the setting. A reduced-motion block
should stop the pulses and spinners and take tweens straight to their
end.

---

## 11. Layout

- *Landing surface only:* the wrap is `width: min(1180px, 92%)`,
  centred, and a section is `5rem 0` vertical with an eyebrow, title,
  and lede stack as the opener.
- App layout: full-bleed, `container-fluid`-style with horizontal
  gutters of `0.75rem` on mobile.
- Dashboard sections are flexbox rows of equal-height
  `panel-card`s (`flex-fill`).
- **In a browser** the navbar is sticky at the top, and the page is a
  `min-height: 100vh` flex column whose body grows, so the footer sits
  at the bottom.
- **In the WebView2 window** (`html.vigil-window`) the navbar is the
  title bar. The page itself does not scroll: it is exactly `100vh`, the
  bar stays put (40px; 32px in the compact layout), and the page and
  footer scroll beneath it. The bar never folds into a menu.
- **Below 900 CSS px wide** the window shows the compact layout
  (`html.vigil-compact`): one column with 8px padding and 6px gaps, and
  no footer. A browser always gets the full layout, at any width.
- The native compact window is the same column: 420 × 580px to start
  (taller with a GPU or more disks), 360 × 300px at the least.

Breakpoints follow a standard 4-tier scale:
`576px / 768px / 992px / 1200px`. The two we actually customise for
are `<576px` (chrome shrinks, gutters tighten) and `<992px` (in a
browser, the navbar collapses into a menu and the controls
left-justify).

---

## 12. Accessibility

- **Colour contrast.** Body text on dark surfaces (`#cbd5e1` on
  `#0f172a`, about 12:1) clears WCAG AA. Dim text (`#64748b` on
  `#0f172a`, about 3.75:1) clears AA Large only — reserve it for
  non-essential metadata. In light mode the hard-coded label grey
  `#6b7280` on the `#e9edf3` stat-card body comes to about 4.1:1, under
  AA for small text, and the `#9ca3af` units and placeholders to about
  2.2:1.
- **Status is never colour alone.** The status chip pairs the dot
  colour with a word (`LIVE`, `CONNECTING`, `RECONNECTING`, `STATIC`,
  `OFFLINE`) and a tooltip; the gauge names its band;
  service rows carry a status label and their latency; the network
  readout labels `IN` and `OUT`. The exception: in the compact layout
  and the native compact window below 380px wide, the chip drops the
  word and the dot says it alone. Charts that swap tones to signal
  change always also change shape, label, or value.
- **`prefers-reduced-motion: reduce`** disables, on the landing
  surface, the atmosphere drift, browser-frame tilt + sheen + spotlight,
  the live pulse, the heartbeat, and reveal-on-scroll. The dashboard
  responds to it only through Bootstrap's own rules (§10).
- **Focus.** Buttons, toggles, and links must show a visible focus
  ring; the browser's default outline is acceptable. Custom rings are
  2px solid in the accent blue at full opacity, offset `2px` — or
  `-2px`, inside the control, where it sits flush against an edge, as
  the window's caption buttons and the compact Services header do.
  Where the code stands: the Settings page offsets its ring 1px; the Top
  Processes toggle draws a 2px ring at 0.35 opacity as a box-shadow; the
  nav button shows its hover look on focus; and the navbar's two
  toggles show no focus at all, since their checkbox is hidden and
  nothing styles the track when it has focus.
- **Aria.** The mark carries `role="img" aria-label="Vigil"`.
  Decorative marks carry `aria-hidden="true"`: the caption buttons'
  glyphs, the divider in the bar, the arrows in the network and disk
  I/O readouts. The status chip is `role="status"`, so a change of
  state is read out. The atmosphere and the header grids and glows are
  CSS pseudo-elements and never reach the accessibility tree. Sparklines
  are `role="img"` with an `aria-label` and a `<title>`. The gear and
  the caption buttons carry `aria-label` and `title`; the Top Processes
  view buttons carry `title` and `aria-pressed`. Toggles are
  `<input type="checkbox">` with an accessible name on the input itself;
  the navbar's two toggles put `aria-label` and `title` on the wrapping
  `<label>` and leave the input without one.

---

## 13. The native windows

On Windows, Vigil's own windows — the compact dashboard and Settings —
are drawn by the program with Slint's software renderer, not by a
browser. They follow this language closely, and
[`ui/common.slint`](../ui/common.slint) holds what the two share, so
they look like one program and like the web dashboard's compact layout.

What carries over:

- **Palette:** the `Theme` global mirrors the compact layout's
  variables in each theme (§3.6), adds Settings' field and button
  colours, and keeps the save blue `#2563eb`.
- **Atmosphere:** the same glows, painted once per size and theme
  (§6.1).
- **Bar:** the header gradient's stops, the corner glows, the `0.22`
  blue underline and the 20px mark (§2, §6.3).
- **Type:** Montserrat, IBM Plex Mono and Lato Light, embedded in the
  program (§4).
- **Components:** the compact card, tone tiles, the status chip,
  caption buttons and Settings buttons, at the web version's sizes
  (§7, §8.4, §8.5, §8.7). Where Windows would put Maximise, the compact
  window's middle caption button opens the full dashboard.
- **Status and temperature colours and thresholds** (§3.5), and the
  sparklines (§9).

What is left out:

- **Shadows:** the software renderer draws no box shadows, so there is
  no soft-glass elevation, and cards don't lift on hover.
- **Gradient fills on paths:** the renderer fills a path with the first
  colour of its gradient, so the mark's faces are flat (§2).
- **The grid overlay, chart glow and pulses.** The only animation is the
  Settings switch (§10).

---

## 14. Adapting to a new surface

If you're applying this language to a fresh project, the minimum
viable identity is:

1. **The mark** — or a derivative cube-stack mark in the same
   palette, with its cyan glow.
2. **The atmosphere** — a fixed multi-radial glow (the landing surface
   adds a masked grid).
3. **The header gradient** + grid overlay + corner glows recipe on
   any dark chrome.
4. **The type trio** — Montserrat for the UI, Lato light for readings,
   IBM Plex Mono for figures — used by role, and bundled with the
   surface rather than assumed.
5. **The accent palette as LEDs**, never as backgrounds.
6. **Tabular figures everywhere a number can change.**

Skip any of those and the brand starts to feel like something else.
Get all six and a reader will recognise it as Vigil before they
read a single word.
