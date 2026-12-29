INSERT INTO operations.decided (subject_id, person_id) VALUES ($1, $2)
ON CONFLICT (subject_id, person_id) DO NOTHING
