-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- That the watch has answered, and the last number that it has named; it never goes back.
INSERT INTO {module}.kit_heard AS h (one, named) VALUES (true, $1)
ON CONFLICT (one) DO UPDATE SET named = excluded.named WHERE h.named < excluded.named
