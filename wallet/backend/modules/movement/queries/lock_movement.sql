-- The function locks the rows itself, in the order of their keys.
SELECT l.state FROM movement.lock_movement($1) AS l (state) ORDER BY l.state FOR UPDATE
