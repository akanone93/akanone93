INSERT INTO operations.delivery (seq) VALUES ($1) ON CONFLICT (seq) DO NOTHING
