use laravel::Enum;
use laravel::model::{BelongsTo, model};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::User;

#[derive(Enum, Copy, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackStatus {
    PendingUpload,
    Processing,
    Ready,
    Failed,
}

#[model]
pub struct Track {
    pub id: Uuid,
    pub artist_id: u64,
    pub title: String,
    #[default]
    pub status: TrackStatus,
    pub duration_ms: Option<i32>,
    pub loudness_lufs: Option<f32>,
    pub size_bytes: Option<i64>,
    pub failure_reason: Option<String>,
    pub license: Option<String>,
    pub attribution: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub artist: BelongsTo<User>,
}

impl Track {
    /// Where the original upload lives in storage.
    pub fn source_key(&self) -> String {
        format!("sources/{}", self.id)
    }

    /// Folder holding the HLS output.
    pub fn hls_dir(&self) -> String {
        format!("hls/{}", self.id)
    }

    pub fn hls_master_key(&self) -> String {
        format!("{}/master.m3u8", self.hls_dir())
    }

    pub fn is_playable(&self) -> bool {
        self.status == TrackStatus::Ready
    }
}
