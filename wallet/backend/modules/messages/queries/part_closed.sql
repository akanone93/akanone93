-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

INSERT INTO message.personal_part (request_id, party_id, reference, removed)
VALUES ($1, $2, '00000000000000000000000000000000', true)
ON CONFLICT (request_id) DO NOTHING
