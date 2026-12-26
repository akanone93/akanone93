-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- The last number that the watch has named; no row before its first answer.
SELECT h.named FROM {module}.kit_heard AS h WHERE h.one
