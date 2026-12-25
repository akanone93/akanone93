-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO consent.erase_step (request_id, step, module, state)
VALUES ($1::text::uuid, $2, $3, $4)
ON CONFLICT (request_id, step, module) DO UPDATE SET state = excluded.state
WHERE consent.erase_step.state = 'failed'
