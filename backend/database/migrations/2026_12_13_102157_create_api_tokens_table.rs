use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE api_tokens (
            id            uuid PRIMARY KEY,
            user_id       bigint NOT NULL REFERENCES users (id) ON DELETE CASCADE,
            family_id     uuid NOT NULL,
            kind          varchar(16) NOT NULL,
            token_hash    char(64) NOT NULL,
            device_name   varchar(100) NULL,
            expires_at    timestamp(6) NOT NULL,
            last_used_at  timestamp(6) NULL,
            revoked_at    timestamp(6) NULL,
            replaced_by   uuid NULL REFERENCES api_tokens (id) ON DELETE SET NULL,
            created_at    timestamp(6) NOT NULL,
            updated_at    timestamp(6) NOT NULL,

            CONSTRAINT api_tokens_kind_check
                CHECK (kind IN ('access', 'refresh')),
            CONSTRAINT api_tokens_hash_format_check
                CHECK (token_hash ~ '^[0-9a-f]{64}$'),
            CONSTRAINT api_tokens_replaced_by_refresh_only_check
                CHECK (replaced_by IS NULL OR kind = 'refresh')
        )",
    )
        .statement()
        .await?;

    // Every authenticated request looks up a token by its hash.
    tx.query("CREATE UNIQUE INDEX api_tokens_token_hash_unique ON api_tokens (token_hash)")
        .statement()
        .await?;

    // "Revoke this whole family" (logout, reuse detection).
    tx.query("CREATE INDEX api_tokens_family_id_index ON api_tokens (family_id)")
        .statement()
        .await?;

    // "Log out all my devices" and the foreign key lookup.
    tx.query("CREATE INDEX api_tokens_user_id_index ON api_tokens (user_id)")
        .statement()
        .await?;

    // A future scheduled cleanup job deletes expired rows.
    tx.query("CREATE INDEX api_tokens_expires_at_index ON api_tokens (expires_at)")
        .statement()
        .await?;

    Ok(())
}
