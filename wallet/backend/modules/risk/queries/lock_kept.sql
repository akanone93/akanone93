-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT restriction FROM risk.kept WHERE restriction = ANY($1) ORDER BY restriction
LIMIT 1 FOR UPDATE
