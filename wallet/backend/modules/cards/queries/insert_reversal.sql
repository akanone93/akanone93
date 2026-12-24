-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO cards.reversal (connector, reversal_ref, authorisation_id, amount_minor, sent)
VALUES ($1, $2, $3::text::uuid, $4, $5)
ON CONFLICT (connector, reversal_ref) DO NOTHING
