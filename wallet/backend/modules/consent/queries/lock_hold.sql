-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT h.id FROM consent.hold AS h WHERE h.id = ANY ($1) ORDER BY h.id FOR UPDATE
