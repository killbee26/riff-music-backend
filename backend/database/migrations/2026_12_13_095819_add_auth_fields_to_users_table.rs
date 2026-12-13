use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    // New columns. Password becomes optional because Google-only users have none.
    tx.query(
        "ALTER TABLE users
            ADD COLUMN role varchar(16) NOT NULL DEFAULT 'listener',
            ADD COLUMN provider varchar(32) NULL,
            ADD COLUMN provider_id varchar(255) NULL,
            ALTER COLUMN password DROP NOT NULL",
    )
        .statement()
        .await?;

    // Only these three roles can exist.
    tx.query(
        "ALTER TABLE users ADD CONSTRAINT users_role_check
            CHECK (role IN ('listener', 'artist', 'admin'))",
    )
        .statement()
        .await?;

    // provider and provider_id are either both set or both empty.
    tx.query(
        "ALTER TABLE users ADD CONSTRAINT users_provider_pair_check
            CHECK ((provider IS NULL) = (provider_id IS NULL))",
    )
        .statement()
        .await?;

    // Every user can log in somehow: a password, a provider, or both.
    tx.query(
        "ALTER TABLE users ADD CONSTRAINT users_has_login_method_check
            CHECK (password IS NOT NULL OR provider IS NOT NULL)",
    )
        .statement()
        .await?;

    // One Riff account per Google account.
    tx.query(
        "CREATE UNIQUE INDEX users_provider_provider_id_unique
            ON users (provider, provider_id) WHERE provider IS NOT NULL",
    )
        .statement()
        .await?;

    // Case-insensitive email uniqueness.
    tx.query("CREATE UNIQUE INDEX users_email_lower_unique ON users (lower(email))")
        .statement()
        .await?;

    Ok(())
}