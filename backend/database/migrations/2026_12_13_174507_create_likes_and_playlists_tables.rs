use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE  likes (
            user_id      bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            track_id     uuid   NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
            created_at   timestamp(6) NOT NULL DEFAULT (now() AT TIME ZONE 'UTC'),
            PRIMARY KEY  (user_id, track_id)
        )",)
        .statement()
        .await?;

    tx.query(
        "CREATE INDEX likes_user_id_created_at_index ON likes (user_id, created_at DESC)",)
        .statement()
        .await?;

    tx.query("CREATE INDEX likes_track_id_index ON likes (track_id)")
        .statement()
        .await?;

    tx.query(
        "CREATE TABLE playlists (
            id          uuid PRIMARY KEY,
            owner_id    bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            name        varchar(100) NOT NULL,
            created_at  timestamp(6) NOT NULL,
            updated_at  timestamp(6) NOT NULL,

            CONSTRAINT playlists_name_not_blank_check
                CHECK (char_length(btrim(name)) > 0)
        )",
    )
        .statement()
        .await?;

    tx.query("CREATE INDEX playlists_owner_id_index ON playlists (owner_id, id DESC)")
        .statement()
        .await?;

    // ── playlist_tracks ────────────────────────────────────
    tx.query(
        "CREATE TABLE playlist_tracks (
            playlist_id  uuid    NOT NULL REFERENCES playlists (id) ON DELETE CASCADE,
            track_id     uuid    NOT NULL REFERENCES tracks (id) ON DELETE CASCADE,
            position     integer NOT NULL,
            added_at     timestamp(6) NOT NULL DEFAULT (now() AT TIME ZONE 'UTC'),
            PRIMARY KEY (playlist_id, track_id),

            CONSTRAINT playlist_tracks_position_check
                CHECK (position >= 0),
            CONSTRAINT playlist_tracks_position_unique
                UNIQUE (playlist_id, position) DEFERRABLE INITIALLY DEFERRED
        )",
    )
        .statement()
        .await?;

    tx.query("CREATE INDEX playlist_tracks_track_id_index ON playlist_tracks (track_id)")
        .statement()
        .await?;

    Ok(())
}
