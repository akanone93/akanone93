INSERT INTO operations.checklist_alert (role, business_date) VALUES ($1, $2) ON CONFLICT DO NOTHING
