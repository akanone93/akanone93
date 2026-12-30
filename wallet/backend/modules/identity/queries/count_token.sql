-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
--
-- No row comes back once the minute is at the ceiling of this caller.
INSERT INTO identity.token_rate (minute, signed) VALUES ($1, 1)
ON CONFLICT (minute) DO UPDATE SET signed = token_rate.signed + 1
    WHERE token_rate.signed < $2::integer
RETURNING signed
