use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use crossbeam_channel::{Receiver, Sender};
use ringbuf::traits::{Consumer, Observer, Producer, Split};
use ringbuf::{HeapProd, HeapRb};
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
    Load {
        path: PathBuf,
        start_ms: u64,
        epoch: u64,
    },
    Seek {
        target_ms: u64,
        epoch: u64,
    },
    Reconfigure {
        prod: HeapProd<f32>,
        out_rate: u32,
        out_channels: usize,
        resume_ms: u64,
    },
}

pub struct AudioEngine {
    clock: Arc<PlaybackClock>,
    cmd_tx: Sender<AudioCommand>,
    shutdown: Arc<AtomicBool>,
}

impl Drop for AudioEngine {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
    }
}

fn device_identity(device: &cpal::Device) -> String {
    device
        .description()
        .map(|d| d.name().to_string())
        .unwrap_or_default()
}

fn build_default_stream(
    clock: Arc<PlaybackClock>,
    stream_err: Arc<AtomicBool>,
) -> Result<(cpal::Stream, HeapProd<f32>, u32, usize, String)> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| anyhow!("No default audio output device found"))?;
    let dev_name = device_identity(&device);
    let supported = device.default_output_config()?;
    let out_channels = supported.channels() as usize;
    let out_sample_rate = supported.sample_rate();
    let config: cpal::StreamConfig = supported.into();

    let rb = HeapRb::<f32>::new((out_sample_rate as usize) * out_channels * 2);
    let (prod, mut cons) = rb.split();

    let cb_clock = clock;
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
        move |err| {
            eprintln!("Audio output stream error (scheduling recovery): {err}");
            stream_err.store(true, Ordering::Release);
        },
        None,
    )?;
    stream.play()?;

    Ok((stream, prod, out_sample_rate, out_channels, dev_name))
}

impl AudioEngine {
    pub fn new() -> Result<Self> {
        let stream_err = Arc::new(AtomicBool::new(false));
        let shutdown = Arc::new(AtomicBool::new(false));

        let clock = Arc::new(PlaybackClock::new(48_000));
        let (initial_stream, initial_prod, out_sample_rate, out_channels, initial_dev_name) =
            match build_default_stream(clock.clone(), stream_err.clone()) {
                Ok((stream, prod, rate, ch, name)) => {
                    clock.set_sample_rate(rate);
                    (Some(stream), prod, rate, ch, Some(name))
                }
                Err(err) => {
                    eprintln!("Initial audio output unavailable (will retry in background): {err}");
                    let (prod, _cons) = HeapRb::<f32>::new(48_000 * 2).split();
                    (None, prod, 48_000, 2, None)
                }
            };

        let (cmd_tx, cmd_rx) = crossbeam_channel::unbounded();
        let dec_clock = clock.clone();
        thread::Builder::new()
            .name("cuefloat-decoder".into())
            .spawn(move || {
                decoder_loop(
                    cmd_rx,
                    initial_prod,
                    dec_clock,
                    out_sample_rate,
                    out_channels,
                );
            })?;

        let sup_clock = clock.clone();
        let sup_cmd_tx = cmd_tx.clone();
        let sup_shutdown = shutdown.clone();
        thread::Builder::new()
            .name("cuefloat-audio-output".into())
            .spawn(move || {
                output_supervisor_loop(
                    initial_stream,
                    initial_dev_name,
                    sup_clock,
                    sup_cmd_tx,
                    stream_err,
                    sup_shutdown,
                );
            })?;

        Ok(Self {
            clock,
            cmd_tx,
            shutdown,
        })
    }

    pub fn load(&self, path: &Path) -> Result<()> {
        let epoch = self.clock.bump_seek_epoch();
        self.clock.reset_position(0);
        self.clock.set_duration_ms(0);
        self.clock.set_ended(false);
        self.clock.set_playing(true);
        self.cmd_tx
            .send(AudioCommand::Load {
                path: path.to_path_buf(),
                start_ms: 0,
                epoch,
            })
            .map_err(|_| anyhow!("Decoder thread exited"))
    }

    /// Load audio for resume playback: stays paused and seeks to `start_ms`.
    pub fn load_paused_at(&self, path: &Path, start_ms: u64) -> Result<()> {
        let epoch = self.clock.bump_seek_epoch();
        self.clock.reset_position(start_ms);
        self.clock.set_duration_ms(0);
        self.clock.set_ended(false);
        self.clock.set_playing(false);
        self.cmd_tx
            .send(AudioCommand::Load {
                path: path.to_path_buf(),
                start_ms,
                epoch,
            })
            .map_err(|_| anyhow!("Decoder thread exited"))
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

    pub fn is_ended(&self) -> bool {
        self.clock.is_ended()
    }

    pub fn set_looping(&self, looping: bool) {
        self.clock.set_looping(looping);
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
        self.clock.set_ended(false);
        let _ = self.cmd_tx.send(AudioCommand::Seek {
            target_ms: clamped,
            epoch,
        });
    }

    pub fn position_ms(&self) -> u64 {
        self.clock.position_ms()
    }

    pub fn duration_ms(&self) -> u64 {
        self.clock.duration_ms()
    }

    pub fn set_volume(&self, volume: f32) {
        self.clock.set_volume(volume);
    }
}

fn output_supervisor_loop(
    mut active_stream: Option<cpal::Stream>,
    mut active_dev_name: Option<String>,
    clock: Arc<PlaybackClock>,
    cmd_tx: Sender<AudioCommand>,
    stream_err: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
) {
    let mut poll_ticks: u32 = 0;

    while !shutdown.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(200));
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        poll_ticks = poll_ticks.wrapping_add(1);

        let had_error = stream_err.swap(false, Ordering::AcqRel);
        let should_poll_device = poll_ticks % 5 == 0; // ~1s

        if !had_error && !should_poll_device {
            continue;
        }

        let host = cpal::default_host();
        let current_default_name = host.default_output_device().map(|d| device_identity(&d));

        let needs_rebuild = had_error
            || active_stream.is_none()
            || current_default_name != active_dev_name;

        if !needs_rebuild {
            continue;
        }

        // Release old stream before opening the new one
        active_stream = None;
        active_dev_name = None;

        if current_default_name.is_none() {
            continue;
        }

        match build_default_stream(clock.clone(), stream_err.clone()) {
            Ok((stream, prod, out_rate, out_channels, dev_name)) => {
                let resume_ms = clock.position_ms();
                clock.set_sample_rate(out_rate);
                let _ = cmd_tx.send(AudioCommand::Reconfigure {
                    prod,
                    out_rate,
                    out_channels,
                    resume_ms,
                });
                active_stream = Some(stream);
                active_dev_name = Some(dev_name);
                eprintln!("Audio output switched/recovered -> {active_dev_name:?} ({out_rate}Hz, {out_channels}ch)");
            }
            Err(err) => {
                eprintln!("Audio output recovery retry pending: {err}");
            }
        }
    }
}

struct ActiveTrack {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
}

impl ActiveTrack {
    fn seek_to(&mut self, target_ms: u64, clock: &PlaybackClock) {
        let time = Time::try_from_secs_f64(target_ms as f64 / 1000.0).unwrap_or_default();
        match self.format.seek(
            SeekMode::Accurate,
            SeekTo::Time {
                time,
                track_id: Some(self.track_id),
            },
        ) {
            Ok(_) => {
                self.decoder.reset();
                clock.reset_position(target_ms);
            }
            Err(err) => eprintln!("Seek failed: {err}"),
        }
    }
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

fn decoder_loop(
    cmd_rx: Receiver<AudioCommand>,
    mut prod: HeapProd<f32>,
    clock: Arc<PlaybackClock>,
    mut out_rate: u32,
    mut out_channels: usize,
) {
    let mut active: Option<ActiveTrack> = None;
    let mut pending_samples: Vec<f32> = Vec::new();
    let mut pending_offset: usize = 0;

    loop {
        // Process any queued commands immediately
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                AudioCommand::Load {
                    path,
                    start_ms,
                    epoch,
                } => {
                    if epoch != clock.seek_epoch() {
                        continue;
                    }
                    pending_samples.clear();
                    pending_offset = 0;
                    match open_track(&path) {
                        Ok((mut track, duration_ms)) => {
                            clock.set_duration_ms(duration_ms);
                            if start_ms > 0 {
                                track.seek_to(start_ms, &clock);
                            } else {
                                clock.reset_position(0);
                            }
                            active = Some(track);
                        }
                        Err(err) => {
                            eprintln!("Audio load error: {err:#}");
                            clock.set_playing(false);
                            active = None;
                        }
                    }
                }
                AudioCommand::Seek { target_ms, epoch } => {
                    if epoch != clock.seek_epoch() {
                        continue;
                    }
                    pending_samples.clear();
                    pending_offset = 0;
                    if let Some(ref mut track) = active {
                        track.seek_to(target_ms, &clock);
                    }
                }
                AudioCommand::Reconfigure {
                    prod: new_prod,
                    out_rate: new_rate,
                    out_channels: new_ch,
                    resume_ms,
                } => {
                    prod = new_prod;
                    out_rate = new_rate;
                    out_channels = new_ch;
                    pending_samples.clear();
                    pending_offset = 0;
                    if let Some(ref mut track) = active {
                        track.seek_to(resume_ms, &clock);
                    }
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

        if clock.is_ended() {
            thread::sleep(Duration::from_millis(20));
            continue;
        }

        if prod.vacant_len() < out_channels * 2048 {
            thread::sleep(Duration::from_millis(5));
            continue;
        }

        // Decode next packet
        let packet = match track.format.next_packet() {
            Ok(Some(pkt)) => pkt,
            Ok(None) => {
                if prod.is_empty() {
                    if clock.is_looping() {
                        track.seek_to(0, &clock);
                        clock.set_ended(false);
                        clock.set_playing(true);
                        continue;
                    } else {
                        clock.set_playing(false);
                        clock.set_ended(true);
                    }
                }
                thread::sleep(Duration::from_millis(20));
                continue;
            }
            Err(err) => {
                let is_eof = matches!(
                    err,
                    SymphoniaError::IoError(ref io_err)
                        if io_err.kind() == std::io::ErrorKind::UnexpectedEof
                );
                if is_eof {
                    if prod.is_empty() {
                        if clock.is_looping() {
                            track.seek_to(0, &clock);
                            clock.set_ended(false);
                            clock.set_playing(true);
                            continue;
                        } else {
                            clock.set_playing(false);
                            clock.set_ended(true);
                        }
                    }
                    thread::sleep(Duration::from_millis(20));
                } else {
                    eprintln!("Packet read error: {err}");
                    thread::sleep(Duration::from_millis(10));
                }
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
