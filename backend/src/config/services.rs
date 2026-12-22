use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}
#[derive(Clone, Section)]
pub struct Google {
    #[env("GOOGLE_CLIENT_IDS", separator = ",")]
    pub client_ids: Vec<String>,
}
