-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT id FROM pricing.counters WHERE id = ANY($1) ORDER BY id FOR UPDATE
