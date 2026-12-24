-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
INSERT INTO accounts.preference (party_id, amounts_hidden, start_sections, quick_actions, widget_amounts) VALUES ($1, $2, $3::text::jsonb, $4::text::jsonb, $5) ON CONFLICT (party_id) DO UPDATE SET amounts_hidden = excluded.amounts_hidden, start_sections = excluded.start_sections, quick_actions = excluded.quick_actions, widget_amounts = excluded.widget_amounts
