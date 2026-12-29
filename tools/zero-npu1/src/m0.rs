//! Stage M0: hand the validation clips to another speech engine and score what
//! it heard with the same command rules `stt-eval` uses. Executes no command.

use std::collections::HashMap;
use std::path::Path;

use zero_audio_features::{prepare_mono, AudioConfig};

use crate::{actions, intent, stt};
use crate::{data_dir, extra_clips, judge, manifest_clips, read_audio, wav_bytes, Verdict};

const CLIPS: &str = "clips.tsv";
const CPU: &str = "cpu.tsv";

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}

fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Tabs and newlines would break the one-row-per-clip files.
fn cell(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

/// Writes the clips as the CPU engine sees them (16 kHz mono), their labels and
/// the CPU transcripts. `out` should be on a RAM disk such as $XDG_RUNTIME_DIR.
pub fn export(dataset: &Path, out: &Path) -> Result<(), String> {
    let mut clips = manifest_clips(dataset)?;
    clips.extend(extra_clips()?);
    clips.retain(|c| c.validation);
    if clips.is_empty() {
        return Err(format!("no validation clips in {}", dataset.display()));
    }
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("Loading the speech model...");
    let stt = stt::Stt::load(&data_dir()?.join("stt").join(stt::MODEL))?;
    let config = AudioConfig::default();
    let (mut list, mut cpu) = (String::new(), String::new());
    for (number, clip) in clips.iter().enumerate() {
        let (rate, channels, samples) = read_audio(clip)?;
        let mono =
            prepare_mono(&samples, rate, channels, &config).map_err(|e| format!("audio: {e:?}"))?;
        let name = format!("{number:03}.wav");
        write(
            &out.join(&name),
            &wav_bytes(&mono, config.target_sample_rate),
        )?;
        let heard = stt.transcribe(&samples, rate, channels)?;
        list.push_str(&format!("{name}\t{}\n", cell(&clip.label)));
        cpu.push_str(&format!("{name}\t{}\n", cell(&heard)));
    }
    write(&out.join(CLIPS), list.as_bytes())?;
    write(&out.join(CPU), cpu.as_bytes())?;
    println!("Wrote {} clips to {}", clips.len(), out.display());
    Ok(())
}

fn rows(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(|l| l.split_once('\t'))
}

/// `transcripts` has one `clip<TAB>text` row per clip.
pub fn score(out: &Path, transcripts: &Path) -> Result<(), String> {
    let list = read(&out.join(CLIPS))?;
    let cpu_text = read(&out.join(CPU))?;
    let heard_text = read(transcripts)?;
    let cpu: HashMap<&str, &str> = rows(&cpu_text).collect();
    let heard: HashMap<&str, &str> = rows(&heard_text).collect();
    let apps = actions::installed_apps();
    let find = |name: &str| actions::match_app(name, apps.keys()).cloned();

    let (mut total, mut right, mut wrong, mut missed, mut same) = (0, 0, 0, 0, 0);
    for (name, label) in rows(&list) {
        let text = heard
            .get(name)
            .ok_or_else(|| format!("{name} has no transcript; run all clips first"))?;
        total += 1;
        same += usize::from(
            cpu.get(name)
                .is_some_and(|c| intent::words(c) == intent::words(text)),
        );
        match judge(label, text, find) {
            Verdict::Right => right += 1,
            Verdict::Wrong => {
                wrong += 1;
                println!("WRONG {label:<17} heard: {text}");
            }
            Verdict::Missed => {
                missed += 1;
                println!("miss  {label:<17} heard: {text}");
            }
        }
    }
    println!();
    println!("Right: {right}/{total}");
    println!("Missed (did nothing): {missed}");
    println!("Wrong action: {wrong}");
    println!("Same words as the CPU engine: {same}/{total}");
    Ok(())
}
