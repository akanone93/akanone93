INSERT INTO connector.stop (number, scope, until) VALUES ($1, $2, $3)
ON CONFLICT (number) DO NOTHING
