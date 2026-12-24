-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO consent.affected (incident_id, parties) VALUES ($1::text::uuid, $2)
ON CONFLICT (incident_id) DO NOTHING
