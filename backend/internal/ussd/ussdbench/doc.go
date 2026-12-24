// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: AGPL-3.0-only

// Package ussdbench measures the USSD channel as a whole and breaks it on
// purpose: key presses through the simulated operator with a stubbed upstream
// (NFR-050 to NFR-052), the executor's cost per action step (NFR-053) and the
// loss of an instance in the middle of a step (NFR-054). It holds tests only,
// so that no server program links any of it.
package ussdbench
