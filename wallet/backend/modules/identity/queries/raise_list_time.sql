-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
INSERT INTO identity.list_state (one, at)
VALUES (true, date_trunc('milliseconds', statement_timestamp()))
ON CONFLICT (one) DO UPDATE
SET at = greatest(identity.list_state.at, date_trunc('milliseconds', statement_timestamp()))
