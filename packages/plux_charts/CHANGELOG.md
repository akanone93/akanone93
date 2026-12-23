<!--
SPDX-FileCopyrightText: 2026 Plux contributors
SPDX-License-Identifier: Apache-2.0
-->

# Changelog

## Unreleased

- **Charts write their numbers and summaries in the locale (I18N-004, A11Y-001, build log #480):** numbers, axis ticks and table cells were plain digits ("30000", "38.9") and summaries English in every locale. They are now written as the locale in scope writes them (`formatLocalNumber`: "30.000", "38,9" in German), and a chart whose document sets no summary template reads the locale's (`plux.chart.series`, `plux.chart.slice`, `plux.chart.sparkline`). `PluxCartesianChart.summary` and `PluxPieChart.summary` are now methods taking the number format (an incompatible change before 0.0.1).
- **A chart's data table heads its label column with a word of its own (WGT-020, I18N-004, build log #487):** the first column held the labels but was headed with the chart's title ("Pro Monat gesammelt | Gesammelt"). It now reads the runtime string `plux.chart.label` ("Bezeichnung" in German).

## 0.5.0

The first release.
