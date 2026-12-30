-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT r.id FROM consent.request AS r WHERE r.id = ANY ($1) ORDER BY r.id FOR UPDATE
