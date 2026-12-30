-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO transfer.remit_return (movement_id, return_movement_id, amount, currency)
VALUES ($1, $2, $3, $4)
ON CONFLICT (movement_id) DO NOTHING
