-- When the device of a device-reported session was last heard from: every
-- upload of its log and every read of its control queue sets it for all the
-- device's records. A live session whose device has not been heard from
-- within the presence window is shown offline. New column.
ALTER TABLE session_records ADD COLUMN IF NOT EXISTS device_seen_at TIMESTAMPTZ;
