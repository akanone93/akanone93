-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO consent.deletion (request_id, party_id) VALUES ($1::text::uuid, $2)
