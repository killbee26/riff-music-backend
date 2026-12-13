use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE tracks (
            id              uuid PRIMARY KEY,
            artist_id       bigint NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
            title           varchar(200) NOT NULL,
            status          varchar(20) NOT NULL DEFAULT 'pending_upload',
            duration_ms     integer NULL,
            loudness_lufs   real NULL,
            size_bytes      bigint NULL,
            failure_reason  text NULL,
            license         varchar(32) NULL,
            attribution     text NULL,
            created_at      timestamp(6) NOT NULL,
            updated_at      timestamp(6) NOT NULL,

            CONSTRAINT tracks_status_check
                CHECK (status IN ('pending_upload', 'processing', 'ready', 'failed')),
            CONSTRAINT tracks_title_not_blank_check
                CHECK (char_length(btrim(title)) > 0),
            CONSTRAINT tracks_duration_positive_check
                CHECK (duration_ms IS NULL OR duration_ms > 0),
            CONSTRAINT tracks_size_positive_check
                CHECK (size_bytes IS NULL OR size_bytes > 0),
            CONSTRAINT tracks_ready_has_metadata_check
                CHECK (status <> 'ready' OR duration_ms IS NOT NULL),
            CONSTRAINT tracks_failure_reason_check
                CHECK ((status = 'failed') = (failure_reason IS NOT NULL))
        )",
    )
        .statement()
        .await?;

    // Public feed: newest ready tracks first (keyset pagination on UUIDv7).
    tx.query("CREATE INDEX tracks_ready_feed_index ON tracks (id DESC) WHERE status = 'ready'")
        .statement()
        .await?;

    // An artist's own tracks, newest first.
    tx.query("CREATE INDEX tracks_artist_id_index ON tracks (artist_id, id DESC)")
        .statement()
        .await?;

    // Sweeper: find tracks stuck in processing.
    tx.query(
        "CREATE INDEX tracks_processing_updated_at_index ON tracks (updated_at)
            WHERE status = 'processing'",
    )
        .statement()
        .await?;

    Ok(())
}