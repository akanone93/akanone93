-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO report.nightly (day) VALUES ($1::text::date) ON CONFLICT (day) DO NOTHING
