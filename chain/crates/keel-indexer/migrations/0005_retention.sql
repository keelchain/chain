-- History older than the retention window leaves the hot tables for
-- compressed files (src/retention.rs). `history_from_height` is the first
-- height whose blocks, transactions, events, transfers and fills are still
-- in this database; `archive_files` lists where the rest went.
ALTER TABLE sync_state ADD COLUMN history_from_height BIGINT NOT NULL DEFAULT 0;

CREATE TABLE archive_files (
    table_name  TEXT NOT NULL,
    from_height BIGINT NOT NULL,
    -- exclusive
    to_height   BIGINT NOT NULL,
    rows        BIGINT NOT NULL,
    bytes       BIGINT NOT NULL,
    sha256      TEXT NOT NULL,
    file        TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (table_name, from_height)
);
