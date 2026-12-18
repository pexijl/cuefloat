use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::{Receiver, Sender};
use ringbuf::HeapRb;
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::Time;

use crate::audio::clock::PlaybackClock;

enum AudioCommand {
    Load(PathBuf, u64),
    Seek(u64, u64),
    Stop(u64),
}

pub struct AudioEngine {
    clock: Arc<PlaybackClock>,
    cmd_tx: Sender<AudioCommand>,
    _stream: cpal::Stream,
}

impl AudioEngine {
    pub fn new() -> Result<Self> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| anyhow!("No default audio output device found"))?;
        let supported = device.default_output_config()?;
        let out_channels = supported.channels() as usize;
        let out_sample_rate = supported.sample_rate();
        let config: cpal::StreamConfig = supported.into();

        let clock = Arc::new(PlaybackClock::new(out_sample_rate));
        let rb = HeapRb::<f32>::new((out_sample_rate as usize) * out_channels * 2);
        let (prod, mut cons) = rb.split();

        let cb_clock = clock.clone();
        let mut last_epoch = cb_clock.seek_epoch();

        let stream = device.build_output_stream(
            config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                let current_epoch = cb_clock.seek_epoch();
                if current_epoch != last_epoch {
                    let _ = cons.skip(cons.occupied_len());
                    last_epoch = current_epoch;
                }

                if !cb_clock.is_playing() {
                    data.fill(0.0);
                    return;
                }

                let vol = cb_clock.volume();
                let mut popped_samples = 0usize;
                for sample in data.iter_mut() {
                    if let Some(s) = cons.try_pop() {
                        *sample = s * vol;
                        popped_samples += 1;
                    } else {
                        *sample = 0.0;
                    }
                }

                if popped_samples > 0 && out_channels > 0 {
                    cb_clock.add_played_frames((popped_samples / out_channels) as u64);
                }
            },
            |err| eprintln!("Audio output stream error: {err}"),
            None,
        )?;
        stream.play()?;

        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded();
        let dec_clock = clock.clone();
        thread::Builder::new()
            .name("cuefloat-decoder".into())
            .spawn(move || {
                decoder_loop(cmd_rx, prod, dec_clock, out_sample_rate, out_channels);
            })?;

        Ok(Self {
            clock,
            cmd_tx,
            _stream: stream,
        })
    }

    pub fn load(&self, path: &Path) -> Result<()> {
        let epoch = self.clock.bump_seek_epoch();
        self.clock.reset_position(0);
        self.clock.set_duration_ms(0);
        self.clock.set_playing(true);
        self.cmd_tx
            .send(AudioCommand::Load(path.to_path_buf(), epoch))
            .map_err(|_| anyhow!("Decoder thread exited"))
    }

    /// Load audio for resume playback: stays paused and seeks to `start_ms`.
    pub fn load_paused_at(&self, path: &Path, start_ms: u64) -> Result<()> {
        let epoch = self.clock.bump_seek_epoch();
        self.clock.reset_position(start_ms);
        self.clock.set_duration_ms(0);
        self.clock.set_playing(false);
        self.cmd_tx
            .send(AudioCommand::Load(path.to_path_buf(), epoch))
            .map_err(|_| anyhow!("Decoder thread exited"))?;
        if start_ms > 0 {
            let seek_epoch = self.clock.bump_seek_epoch();
            self.clock.reset_position(start_ms);
            let _ = self.cmd_tx.send(AudioCommand::Seek(start_ms, seek_epoch));
        }
        Ok(())
    }

    pub fn play(&self) {
        self.clock.set_playing(true);
    }

    pub fn pause(&self) {
        self.clock.set_playing(false);
    }

    pub fn is_playing(&self) -> bool {
        self.clock.is_playing()
    }

    pub fn seek(&self, position_ms: u64) {
        let dur = self.clock.duration_ms();
        let clamped = if dur > 0 {
            position_ms.min(dur)
        } else {
            position_ms
        };
        let epoch = self.clock.bump_seek_epoch();
        self.clock.reset_position(clamped);
        let _ = self.cmd_tx.send(AudioCommand::Seek(clamped, epoch));
    }

    pub fn stop(&self) {
        let epoch = self.clock.bump_seek_epoch();
        self.clock.set_playing(false);
        self.clock.reset_position(0);
        let _ = self.cmd_tx.send(AudioCommand::Stop(epoch));
    }

    pub fn position_ms(&self) -> u64 {
        self.clock.position_ms()
    }

    pub fn duration_ms(&self) -> u64 {
        self.clock.duration_ms()
    }

    pub fn volume(&self) -> f32 {
        self.clock.volume()
    }

    pub fn set_volume(&self, volume: f32) {
        self.clock.set_volume(volume);
    }
}

struct ActiveTrack {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
}

fn open_track(path: &Path) -> Result<(ActiveTrack, u64)> {
    let file = File::open(path).with_context(|| format!("Failed to open {}", path.display()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let format = symphonia::default::get_probe().probe(
        &hint,
        mss,
        FormatOptions::default(),
        MetadataOptions::default(),
    )?;

    let track = format
        .default_track(symphonia::core::formats::TrackType::Audio)
        .ok_or_else(|| anyhow!("No supported audio track in {}", path.display()))?;
    let track_id = track.id;

    let audio_params = match track.codec_params.as_ref() {
        Some(CodecParameters::Audio(params)) => params,
        _ => return Err(anyhow!("Track {} has no audio codec parameters", track_id)),
    };

    let duration_ms = match (track.num_frames, audio_params.sample_rate) {
        (Some(frames), Some(sr)) if sr > 0 => frames.saturating_mul(1000) / (sr as u64),
        _ => 0,
    };

    let decoder = symphonia::default::get_codecs()
        .make_audio_decoder(audio_params, &AudioDecoderOptions::default())?;

    Ok((
        ActiveTrack {
            format,
            decoder,
            track_id,
        },
        duration_ms,
    ))
}

fn decoder_loop<P: Producer<Item = f32> + Observer>(
    cmd_rx: Receiver<AudioCommand>,
    mut prod: P,
    clock: Arc<PlaybackClock>,
    out_rate: u32,
    out_channels: usize,
) {
    let mut active: Option<ActiveTrack> = None;
    let mut pending_samples: Vec<f32> = Vec::new();
    let mut pending_offset: usize = 0;

    loop {
        // Process any queued commands immediately
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                AudioCommand::Load(path, _epoch) => {
                    pending_samples.clear();
                    pending_offset = 0;
                    match open_track(&path) {
                        Ok((track, duration_ms)) => {
                            clock.set_duration_ms(duration_ms);
                            clock.reset_position(0);
                            active = Some(track);
                        }
                        Err(err) => {
                            eprintln!("Audio load error: {err:#}");
                            clock.set_playing(false);
                            active = None;
                        }
                    }
                }
                AudioCommand::Seek(target_ms, _epoch) => {
                    pending_samples.clear();
                    pending_offset = 0;
                    if let Some(ref mut track) = active {
                        let time =
                            Time::try_from_secs_f64(target_ms as f64 / 1000.0).unwrap_or_default();
                        let seek_res = track.format.seek(
                            SeekMode::Accurate,
                            SeekTo::Time {
                                time,
                                track_id: Some(track.track_id),
                            },
                        );
                        if let Err(err) = seek_res {
                            eprintln!("Seek failed: {err}");
                        } else {
                            track.decoder.reset();
                            clock.reset_position(target_ms);
                        }
                    }
                }
                AudioCommand::Stop(_epoch) => {
                    pending_samples.clear();
                    pending_offset = 0;
                    active = None;
                }
            }
        }

        // Flush pending resampled samples into ringbuf
        if pending_offset < pending_samples.len() {
            let written = prod.push_slice(&pending_samples[pending_offset..]);
            pending_offset += written;
            if pending_offset < pending_samples.len() {
                thread::sleep(Duration::from_millis(5));
                continue;
            }
            pending_samples.clear();
            pending_offset = 0;
        }

        // If idle or ringbuf is mostly full, wait briefly
        let Some(ref mut track) = active else {
            thread::sleep(Duration::from_millis(15));
            continue;
        };

        if prod.vacant_len() < out_channels * 2048 {
            thread::sleep(Duration::from_millis(5));
            continue;
        }

        // Decode next packet
        let packet = match track.format.next_packet() {
            Ok(Some(pkt)) => pkt,
            Ok(None) => {
                // End of stream: pause after buffer drains
                if prod.is_empty() {
                    clock.set_playing(false);
                }
                thread::sleep(Duration::from_millis(20));
                continue;
            }
            Err(SymphoniaError::IoError(ref err))
                if err.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                if prod.is_empty() {
                    clock.set_playing(false);
                }
                thread::sleep(Duration::from_millis(20));
                continue;
            }
            Err(err) => {
                eprintln!("Packet read error: {err}");
                thread::sleep(Duration::from_millis(10));
                continue;
            }
        };

        if packet.track_id != track.track_id {
            continue;
        }

        match track.decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = decoded.spec();
                let src_ch = spec.channels().count().max(1);
                let src_sr = spec.rate().max(1);
                let total_samples = decoded.frames() * src_ch;
                let mut interleaved = vec![0.0_f32; total_samples];
                decoded.copy_to_slice_interleaved(&mut interleaved);

                resample_and_mix(
                    &interleaved,
                    src_ch,
                    src_sr,
                    out_channels,
                    out_rate,
                    &mut pending_samples,
                );
            }
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(err) => {
                eprintln!("Decode error: {err}");
            }
        }
    }
}

/// Mix channels to `out_ch` and linearly resample from `src_sr` to `out_sr`.
fn resample_and_mix(
    src: &[f32],
    src_ch: usize,
    src_sr: u32,
    out_ch: usize,
    out_sr: u32,
    out: &mut Vec<f32>,
) {
    let src_frames = src.len() / src_ch;
    if src_frames == 0 || out_ch == 0 {
        return;
    }

    let ratio = src_sr as f64 / out_sr as f64;
    let out_frames = ((src_frames as f64) / ratio).round().max(1.0) as usize;
    out.reserve(out_frames * out_ch);

    for i in 0..out_frames {
        let pos = (i as f64) * ratio;
        let idx0 = (pos.floor() as usize).min(src_frames - 1);
        let idx1 = (idx0 + 1).min(src_frames - 1);
        let frac = (pos - (idx0 as f64)) as f32;

        // Mix source frame to stereo (L, R)
        let (l0, r0) = read_stereo_frame(src, src_ch, idx0);
        let (l1, r1) = read_stereo_frame(src, src_ch, idx1);
        let l = l0 + (l1 - l0) * frac;
        let r = r0 + (r1 - r0) * frac;

        if out_ch == 1 {
            out.push((l + r) * 0.5);
        } else {
            out.push(l);
            out.push(r);
            for _ in 2..out_ch {
                out.push(0.0);
            }
        }
    }
}

#[inline]
fn read_stereo_frame(src: &[f32], src_ch: usize, frame: usize) -> (f32, f32) {
    let base = frame * src_ch;
    if src_ch == 1 {
        let s = src[base];
        (s, s)
    } else {
        (src[base], src[base + 1])
    }
}
