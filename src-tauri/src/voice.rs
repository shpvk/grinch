// Push-to-talk: record the default microphone, then transcribe locally with whisper.cpp.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use tauri::{AppHandle, Manager, State};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const RATE: u32 = 16_000; // what whisper expects
const MODEL: &str = "ggml-small.bin";

type Take = Result<(Vec<f32>, u32), String>;

#[derive(Default)]
pub struct Recorder(Mutex<Option<(Sender<()>, JoinHandle<Take>)>>);

#[tauri::command]
pub fn rec_start(rec: State<Recorder>) -> Result<(), String> {
    let mut slot = rec.0.lock().unwrap();
    if slot.is_some() {
        return Ok(());
    }
    let (stop_tx, stop_rx) = channel();
    let (ready_tx, ready_rx) = channel();
    // cpal streams are not Send, so the stream lives on its own thread until told to stop
    let handle = std::thread::spawn(move || record(stop_rx, ready_tx));
    match ready_rx.recv() {
        Ok(Ok(())) => {
            *slot = Some((stop_tx, handle));
            Ok(())
        }
        Ok(Err(e)) => Err(e),
        Err(_) => Err(handle.join().ok().and_then(|r| r.err()).unwrap_or_else(|| "Микрофон не запустился".into())),
    }
}

#[tauri::command]
pub async fn rec_stop(app: AppHandle) -> Result<String, String> {
    let Some((stop, handle)) = app.state::<Recorder>().0.lock().unwrap().take() else {
        return Ok(String::new());
    };
    let _ = stop.send(());
    let (samples, rate) = handle.join().map_err(|_| "Запись упала".to_string())??;
    if samples.len() < rate as usize * 3 / 10 {
        return Ok(String::new()); // under 0.3 s: nothing was said
    }

    let dir = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("whisper");
    let cli = dir.join("whisper-cli.exe");
    if !cli.exists() || !dir.join(MODEL).exists() {
        return Err(format!("Нет Whisper: положи whisper-cli.exe и {MODEL} в {}", dir.display()));
    }
    let wav = dir.join("rec.wav");
    std::fs::write(&wav, wav_bytes(&resample(&samples, rate, RATE))).map_err(|e| e.to_string())?;
    let out = Command::new(&cli)
        .current_dir(&dir)
        .args(["-m", MODEL, "-l", "ru", "-nt", "-np", "-f"])
        .arg(&wav)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Whisper не запустился: {e}"))?;
    let _ = std::fs::remove_file(&wav);
    if !out.status.success() {
        return Err(format!("Whisper: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("ошибка")));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Ok(text.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" "))
}

fn record(stop: Receiver<()>, ready: Sender<Result<(), String>>) -> Take {
    let started = (|| {
        let dev = cpal::default_host().default_input_device().ok_or("Микрофон не найден")?;
        let cfg = dev.default_input_config().map_err(|e| e.to_string())?;
        let (rate, ch) = (cfg.sample_rate().0, cfg.channels() as usize);
        let buf = Arc::new(Mutex::new(Vec::<f32>::new()));
        let b = buf.clone();
        let on_err = |e| eprintln!("mic: {e}");
        let stream = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_input_stream(&cfg.into(), move |d: &[f32], _: &_| push_mono(&b, d, ch, |s| s), on_err, None),
            cpal::SampleFormat::I16 => dev.build_input_stream(&cfg.into(), move |d: &[i16], _: &_| push_mono(&b, d, ch, |s| s as f32 / 32768.0), on_err, None),
            f => return Err(format!("Формат микрофона {f:?} не поддерживается")),
        }
        .map_err(|e| e.to_string())?;
        stream.play().map_err(|e| e.to_string())?;
        Ok::<_, String>((stream, buf, rate))
    })();
    let (stream, buf, rate) = match started {
        Ok(s) => s,
        Err(e) => {
            let _ = ready.send(Err(e.clone()));
            return Err(e);
        }
    };
    let _ = ready.send(Ok(()));
    let _ = stop.recv();
    drop(stream);
    let samples = std::mem::take(&mut *buf.lock().unwrap());
    Ok((samples, rate))
}

fn push_mono<T: Copy>(buf: &Mutex<Vec<f32>>, data: &[T], ch: usize, conv: impl Fn(T) -> f32) {
    let mut b = buf.lock().unwrap();
    b.extend(data.chunks(ch).map(|f| f.iter().map(|&s| conv(s)).sum::<f32>() / ch as f32));
}

// shortcut: linear resampling without a low-pass filter; whisper copes, swap for a proper resampler if accuracy suffers
fn resample(s: &[f32], from: u32, to: u32) -> Vec<f32> {
    if s.is_empty() || from == to {
        return s.to_vec();
    }
    let n = (s.len() as u64 * to as u64 / from as u64) as usize;
    let last = s.len() - 1;
    (0..n)
        .map(|i| {
            let x = i as f64 * from as f64 / to as f64;
            let (j, f) = (x as usize, (x.fract()) as f32);
            s[j.min(last)] + (s[(j + 1).min(last)] - s[j.min(last)]) * f
        })
        .collect()
}

fn wav_bytes(pcm: &[f32]) -> Vec<u8> {
    let data: Vec<u8> = pcm.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
    let mut w = Vec::with_capacity(44 + data.len());
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // mono
    w.extend_from_slice(&RATE.to_le_bytes());
    w.extend_from_slice(&(RATE * 2).to_le_bytes()); // byte rate
    w.extend_from_slice(&2u16.to_le_bytes()); // block align
    w.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(data.len() as u32).to_le_bytes());
    w.extend(data);
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_48k_to_16k_keeps_duration_and_values() {
        let s: Vec<f32> = (0..48_000).map(|i| (i % 3) as f32).collect();
        let r = resample(&s, 48_000, 16_000);
        assert_eq!(r.len(), 16_000);
        assert_eq!(r[1], s[3]);
        assert_eq!(resample(&[], 48_000, 16_000).len(), 0);
    }

    #[test]
    fn wav_header_is_valid_16k_mono() {
        let w = wav_bytes(&[0.0, 1.0, -1.0]);
        assert_eq!(w.len(), 44 + 6);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), 16_000);
        assert_eq!(i16::from_le_bytes([w[46], w[47]]), 32767);
        assert_eq!(i16::from_le_bytes([w[48], w[49]]), -32767);
    }
}
