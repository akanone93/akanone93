-- SPDX-FileCopyrightText: 2026 Plux contributors
-- SPDX-License-Identifier: LicenseRef-Wallet-Proprietary
SELECT jsonb_build_object('hidden', p.amounts_hidden, 'sections', p.start_sections, 'actions', p.quick_actions, 'widgets', p.widget_amounts)::text FROM accounts.preference AS p WHERE p.party_id = $1 LIMIT 1000
