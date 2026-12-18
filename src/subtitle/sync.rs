use crate::subtitle::model::SubtitleCue;

pub struct SyncCoordinator {
    cues: Vec<SubtitleCue>,
    last_idx: Option<usize>,
    offset_ms: i64,
}

impl SyncCoordinator {
    pub fn new() -> Self {
        Self {
            cues: Vec::new(),
            last_idx: None,
            offset_ms: 0,
        }
    }

    pub fn set_cues(&mut self, cues: Vec<SubtitleCue>) {
        self.cues = cues;
        self.last_idx = None;
    }

    pub fn set_offset_ms(&mut self, offset_ms: i64) {
        self.offset_ms = offset_ms;
        self.last_idx = None;
    }

    pub fn offset_ms(&self) -> i64 {
        self.offset_ms
    }

    pub fn is_empty(&self) -> bool {
        self.cues.is_empty()
    }

    pub fn len(&self) -> usize {
        self.cues.len()
    }

    /// Return the active subtitle text (if any) and its primary index at `position_ms`.
    pub fn query(&mut self, position_ms: u64) -> (Option<usize>, Option<String>) {
        if self.cues.is_empty() {
            return (None, None);
        }

        let effective_ms = (position_ms as i64 - self.offset_ms).max(0) as u64;

        // O(1) fast path: check cached index or next index
        if let Some(idx) = self.last_idx {
            if let Some(cue) = self.cues.get(idx) {
                if effective_ms >= cue.start_ms && effective_ms < cue.end_ms {
                    return (Some(idx), Some(cue.text.clone()));
                }
            }
            if let Some(next_cue) = self.cues.get(idx + 1) {
                if effective_ms >= next_cue.start_ms && effective_ms < next_cue.end_ms {
                    self.last_idx = Some(idx + 1);
                    return (Some(idx + 1), Some(next_cue.text.clone()));
                }
            }
        }

        // Binary search fallback: first cue with start_ms > effective_ms
        let upper = self.cues.partition_point(|c| c.start_ms <= effective_ms);
        if upper == 0 {
            self.last_idx = None;
            return (None, None);
        }

        // Scan backwards slightly to catch overlapping cues
        let mut active: Vec<&SubtitleCue> = Vec::new();
        let mut i = upper;
        while i > 0 {
            i -= 1;
            let cue = &self.cues[i];
            if effective_ms >= cue.start_ms && effective_ms < cue.end_ms {
                active.push(cue);
                if active.len() >= 2 {
                    break;
                }
            } else if effective_ms.saturating_sub(cue.start_ms) > 30_000 {
                break;
            }
        }

        if active.is_empty() {
            self.last_idx = Some(upper - 1);
            return (None, None);
        }

        active.reverse();
        let primary_idx = active[0].index;
        self.last_idx = Some(primary_idx);
        let text = active
            .iter()
            .map(|c| c.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        (Some(primary_idx), Some(text))
    }

    /// Find previous cue's start_ms (with -50ms lead-in) relative to `position_ms`.
    pub fn prev_cue_start_ms(&self, position_ms: u64) -> Option<u64> {
        if self.cues.is_empty() {
            return None;
        }
        let effective_ms = (position_ms as i64 - self.offset_ms).max(0) as u64;
        // Find first cue whose start_ms >= effective_ms.saturating_sub(600)
        let threshold = effective_ms.saturating_sub(600);
        let idx = self.cues.partition_point(|c| c.start_ms < threshold);
        let target_idx = idx.saturating_sub(1);
        let audio_ms = (self.cues[target_idx].start_ms as i64 + self.offset_ms - 50).max(0) as u64;
        Some(audio_ms)
    }

    /// Find next cue's start_ms (with -50ms lead-in) relative to `position_ms`.
    pub fn next_cue_start_ms(&self, position_ms: u64) -> Option<u64> {
        if self.cues.is_empty() {
            return None;
        }
        let effective_ms = (position_ms as i64 - self.offset_ms).max(0) as u64;
        let idx = self.cues.partition_point(|c| c.start_ms <= effective_ms + 50);
        self.cues
            .get(idx)
            .map(|c| (c.start_ms as i64 + self.offset_ms - 50).max(0) as u64)
    }
}
