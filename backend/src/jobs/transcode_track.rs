use laravel::queue::{job, Queueable};
use laravel::str::Uuid;

#[derive(Queueable)]
pub struct TranscodeTrack {
    pub track_id: Uuid,
}

#[job(queue="media", tries = 3, backoff = [30.seconds(), 2.minutes()], timeout = 10.minutes())]
impl TranscodeTrack {
    async fn handle(self) -> laravel::Result<()> {
        Ok(())
    }
}