use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

pub struct PlaybackClock {
    base_pts_ms: AtomicU64,
    played_frames: AtomicU64,
    sample_rate: AtomicU64,
    duration_ms: AtomicU64,
    seek_epoch: AtomicU64,
    is_playing: AtomicBool,
    is_looping: AtomicBool,
    is_ended: AtomicBool,
    volume_bits: AtomicU32,
}

impl PlaybackClock {
    pub fn new(output_sample_rate: u32) -> Self {
        Self {
            base_pts_ms: AtomicU64::new(0),
            played_frames: AtomicU64::new(0),
            sample_rate: AtomicU64::new(output_sample_rate.max(1) as u64),
            duration_ms: AtomicU64::new(0),
            seek_epoch: AtomicU64::new(0),
            is_playing: AtomicBool::new(false),
            is_looping: AtomicBool::new(true),
            is_ended: AtomicBool::new(false),
            volume_bits: AtomicU32::new(0.8_f32.to_bits()),
        }
    }

    pub fn position_ms(&self) -> u64 {
        let base = self.base_pts_ms.load(Ordering::Acquire);
        let frames = self.played_frames.load(Ordering::Acquire);
        let sr = self.sample_rate.load(Ordering::Relaxed).max(1);
        let elapsed_ms = frames.saturating_mul(1000) / sr;
        let pos = base.saturating_add(elapsed_ms);
        let dur = self.duration_ms.load(Ordering::Relaxed);
        if dur > 0 { pos.min(dur) } else { pos }
    }

    pub fn duration_ms(&self) -> u64 {
        self.duration_ms.load(Ordering::Relaxed)
    }

    pub fn set_duration_ms(&self, ms: u64) {
        self.duration_ms.store(ms, Ordering::Relaxed);
    }

    pub fn add_played_frames(&self, frames: u64) {
        self.played_frames.fetch_add(frames, Ordering::Release);
    }

    pub fn reset_position(&self, pts_ms: u64) {
        self.played_frames.store(0, Ordering::Release);
        self.base_pts_ms.store(pts_ms, Ordering::Release);
    }

    /// Update output sample rate while anchoring the current playback position.
    pub fn set_sample_rate(&self, new_sample_rate: u32) {
        let current_ms = self.position_ms();
        self.played_frames.store(0, Ordering::Release);
        self.base_pts_ms.store(current_ms, Ordering::Release);
        self.sample_rate
            .store(new_sample_rate.max(1) as u64, Ordering::Release);
    }

    pub fn bump_seek_epoch(&self) -> u64 {
        self.seek_epoch.fetch_add(1, Ordering::AcqRel) + 1
    }

    pub fn seek_epoch(&self) -> u64 {
        self.seek_epoch.load(Ordering::Acquire)
    }

    pub fn is_playing(&self) -> bool {
        self.is_playing.load(Ordering::Acquire)
    }

    pub fn set_playing(&self, playing: bool) {
        self.is_playing.store(playing, Ordering::Release);
    }

    pub fn is_looping(&self) -> bool {
        self.is_looping.load(Ordering::Acquire)
    }

    pub fn set_looping(&self, looping: bool) {
        self.is_looping.store(looping, Ordering::Release);
    }

    pub fn is_ended(&self) -> bool {
        self.is_ended.load(Ordering::Acquire)
    }

    pub fn set_ended(&self, ended: bool) {
        self.is_ended.store(ended, Ordering::Release);
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.volume_bits.load(Ordering::Relaxed))
    }

    pub fn set_volume(&self, vol: f32) {
        self.volume_bits
            .store(vol.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }
}
