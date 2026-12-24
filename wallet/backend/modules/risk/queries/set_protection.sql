-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO risk.protection (party, stopped, trusted, trusted_above, trusted_also, first_payment, wait_seconds)
VALUES ($1, $2, $3, $4, $5, $6, $7)
ON CONFLICT (party) DO UPDATE SET stopped = excluded.stopped, trusted = excluded.trusted,
    trusted_above = excluded.trusted_above, trusted_also = excluded.trusted_also,
    first_payment = excluded.first_payment, wait_seconds = excluded.wait_seconds
