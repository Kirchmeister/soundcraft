//! Portable built-in sounds. The library never owns the project's only copy.
use super::{SoundApp, Ui, json};
use soundcraft_model::{Session, TrackId, TrackKind};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use serde_json::Value;

#[derive(Clone, Default)]
struct Browser {
    name: String,
    search: String,
    entries: Vec<(String, PathBuf)>,
    message: String,
    ready: bool,
    target: Option<TrackId>,
}

fn folder() -> Result<PathBuf, String> {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .filter(|v| !v.is_empty()).ok_or("Home directory unavailable")?;
    Ok(PathBuf::from(home).join("SoundCraft Samples"))
}

fn list(dir: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let mut entries = Vec::new();
    if !dir.exists() { return Ok(entries); }
    for file in std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten() {
        let path = file.path();
        if path.extension().and_then(|v| v.to_str()) == Some("json")
            && let Some(name) = path.file_stem().and_then(|v| v.to_str())
        {
            entries.push((name.to_owned(), path));
        }
    }
    entries.sort_by_cached_key(|(name, _)| name.to_lowercase());
    Ok(entries)
}

fn valid(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= 80 && !name.starts_with('.') && !name.ends_with('.')
        && name.chars().all(|c| c.is_alphanumeric() || " _-().".contains(c))
        && !matches!(name.split('.').next().unwrap_or("").trim().to_ascii_uppercase().as_str(),
            "CON" | "NUL" | "AUX" | "PRN" | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9" |
            "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9")
}

fn write_new(path: &Path, write: impl FnOnce(&mut BufWriter<std::fs::File>) -> std::io::Result<()>) -> Result<(), String> {
    let file = std::fs::File::create_new(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut writer = BufWriter::new(file);
    let result = write(&mut writer).and_then(|_| writer.flush());
    drop(writer);
    if result.is_err() { let _ = std::fs::remove_file(path); }
    result.map_err(|e| e.to_string())
}

fn save(s: &Session, tid: TrackId, dir: &Path, name: &str) -> Result<(), String> {
    if !valid(name) { return Err("Choose a short name without path characters".into()); }
    let ins = s.track(tid).and_then(|t| t.instrument.as_ref()).ok_or("Choose a sampler or built-in instrument first")?;
    if !soundcraft_dsp::plugin_info(&ins.plugin).is_some_and(|p| p.is_instrument) {
        return Err("Only built-in instruments can be saved here".into());
    }
    let manifest = dir.join(format!("{name}.json"));
    let wav = manifest.with_extension("wav");
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if manifest.exists() || wav.exists() { return Err("Name already used. Choose another name.".into()); }
    let settings = serde_json::to_vec_pretty(&json!({"version":1,"plugin":ins.plugin,"params":ins.params})).map_err(|e| e.to_string())?;
    if ins.plugin == "sampler" {
        let audio = ins.sample.and_then(|id| s.pool.get(id)).ok_or("Load a sample first")?;
        let buf = &audio.buffer;
        let frames = buf.frames();
        if frames == 0 || buf.channels.is_empty() || buf.channels.iter().any(|c| c.len() != frames) {
            return Err("Incomplete audio".into());
        }
        let header = craft_audio::wav_float_header(buf.sample_rate, buf.channels.len() as u16, frames as u64).map_err(|e| e.to_string())?;
        write_new(&wav, |out| {
            out.write_all(&header)?;
            for frame in 0..frames {
                for channel in &buf.channels {
                    out.write_all(&channel[frame].to_le_bytes())?;
                }
            }
            Ok(())
        })?;
    }
    let result = write_new(&manifest, |out| out.write_all(&settings));
    if result.is_err() && ins.plugin == "sampler" { let _ = std::fs::remove_file(wav); }
    result
}

fn assign(app: &mut SoundApp, tid: TrackId, path: &Path) -> Result<(), String> {
    if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 1024 * 1024 { return Err("Invalid preset size".into()); }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let preset: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    let plugin = preset["plugin"].as_str().ok_or("Unknown sound")?;
    if preset["version"] != 1 || !preset["params"].is_object() || !soundcraft_dsp::plugin_info(plugin).is_some_and(|p| p.is_instrument) {
        return Err("Unsupported sound".into());
    }
    if plugin == "sampler" {
        let wav = path.with_extension("wav");
        if !wav.is_file() { return Err("WAV missing. Current sound kept.".into()); }
        let path = wav.to_str().ok_or("Invalid audio path")?;
        app.run("mix.sampler_load", json!({"track":tid.0, "path":path, "params":preset["params"]}))?;
    } else {
        app.run("mix.instrument", json!({"track":tid.0,"plugin":plugin,"params":preset["params"]}))?;
    }
    Ok(())
}

pub(super) fn show(app: &mut SoundApp, ui: &mut Ui) {
    let key = egui::Id::unique("local-sample-browser");
    let mut b = ui.ctx().data_mut(|d| d.get_temp::<Browser>(key)).unwrap_or_default();
    let dir = match folder() { Ok(d) => d, Err(e) => { ui.label(e); return; } };
    let s = app.engine.session_arc();
    let tracks: Vec<_> = s.tracks.iter().filter(|t| matches!(t.kind, TrackKind::Instrument | TrackKind::Midi)).collect();
    if !tracks.iter().any(|t| Some(t.id) == b.target) {
        b.target = tracks.iter().find(|t| s.edit.selected_tracks.contains(&t.id)).or_else(|| tracks.first()).map(|t| t.id);
    }
    ui.label("Target track");
    let title = tracks.iter().find(|t| Some(t.id) == b.target).map_or("Add a MIDI track", |t| t.name.as_str());
    egui::ComboBox::from_id_salt("sample_track").width(ui.available_width()).selected_text(title).show_ui(ui, |ui| {
        for t in &tracks {
            ui.push_id(t.id.0, |ui| { ui.selectable_value(&mut b.target, Some(t.id), &t.name); });
        }
    });
    let mut refresh = !b.ready;
    if let Some(tid) = b.target {
        if let Some(ins) = s.track(tid).and_then(|t| t.instrument.as_ref()) {
            let sound = ins.sample.and_then(|id| s.source(id)).map_or(ins.plugin.as_str(), |src| src.name.as_str());
            ui.label(format!("Current: {sound}"));
            if ins.plugin == "sampler" && ins.sample.is_some_and(|id| s.pool.get(id).is_none()) {
                ui.label("Missing audio: using default synth");
            }
        }
        if ui.button("Load audio…").on_hover_text("Replace the target instrument with a sampler").clicked()
            && let Some(pick) = &app.services.pick_open
            && let Some(path) = pick("mix.sampler_load", craft_audio::DECODE_EXTENSIONS)
        {
            if b.name.is_empty() { b.name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned(); }
            b.message = match path.to_str() {
                Some(p) => app.run("mix.sampler_load", json!({"track":tid.0,"path":p})).map_or_else(|e| e, |_| "Loaded on track".into()),
                None => "Invalid file name".into(),
            };
        }
        ui.add(egui::TextEdit::singleline(&mut b.name).hint_text("Sound name").desired_width(f32::INFINITY));
        if ui.button("Save to library").clicked() {
            match save(app.engine.session(), tid, &dir, b.name.trim()) {
                Ok(()) => { b.message = format!("Saved {}", b.name); b.name.clear(); refresh = true; }
                Err(e) => b.message = e,
            }
        }
    }
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        if ui.button("Refresh").clicked() { refresh = true; }
        if ui.button("Folder").on_hover_text(dir.display().to_string()).clicked() {
            ui.ctx().copy_text(dir.display().to_string());
            b.message = "Folder path copied".into();
        }
    });
    if refresh {
        match list(&dir) {
            Ok(items) => b.entries = items,
            Err(e) => b.message = e,
        }
        b.ready = true;
    }
    if !b.message.is_empty() { ui.label(&b.message); }
    ui.add(egui::TextEdit::singleline(&mut b.search).hint_text("Find sound").desired_width(f32::INFINITY));
    let search = b.search.to_lowercase();
    ui.label("Click a sound to assign");
    egui::ScrollArea::vertical().id_salt("sample_entries").show(ui, |ui| {
        for (name, path) in &b.entries {
            if name.to_lowercase().contains(&search)
                && ui.add_enabled(b.target.is_some(), egui::Button::new(name.as_str())).clicked()
                && let Some(id) = b.target
            {
                b.message = assign(app, id, path).map_or_else(|e| e, |_| format!("Assigned {name}"));
            }
        }
    });
    ui.ctx().data_mut(|d| d.insert_temp(key, b));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sample_library_transfers_a_sound_without_the_input_file() {
        let dir = std::env::temp_dir().join(format!("sc-midi-library-{}-{}", std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&dir).unwrap();
        let original = dir.join("input.wav");
        let mut bytes = craft_audio::wav_float_header(48000, 1, 960).unwrap();
        for frame in 0..960 { bytes.extend_from_slice(&((frame as f32 * 0.04).sin() * 0.1).to_le_bytes()); }
        std::fs::write(&original, bytes).unwrap();
        let demo = || SoundApp::new(soundcraft_engine::demo::demo_engine(), None, crate::Services::default());
        let mut a = demo();
        let t = a.engine.session().tracks.iter().find(|t| t.name == "Keys").unwrap().id;
        a.run("mix.sampler_load", json!({"track":t.0,"path":original,"params":{"root_note":48}})).unwrap();
        save(a.engine.session(), t, &dir, "Bass").unwrap();
        assert!(save(a.engine.session(), t, &dir, "Bass").is_err());
        std::fs::remove_file(original).unwrap();
        let mut b = demo();
        let manifest = dir.join("Bass.json");
        assign(&mut b, t, &manifest).unwrap();
        let ins = b.engine.session().track(t).unwrap().instrument.as_ref().unwrap();
        assert_eq!(ins.params.get("root_note").copied(), Some(48.0));
        let id = ins.sample.unwrap();
        std::fs::remove_file(dir.join("Bass.wav")).unwrap();
        assert!(assign(&mut b, t, &manifest).is_err());
        let s = b.engine.session();
        assert_eq!(s.track(t).unwrap().instrument.as_ref().unwrap().sample, Some(id));
        assert!(s.pool.get(id).is_some());
        let mut track = s.track(t).unwrap().clone();
        assert_eq!(soundcraft_mix::playback_instrument(s, &track).unwrap().plugin, "sampler");
        track.instrument.as_mut().unwrap().sample = Some(soundcraft_model::SourceId(u64::MAX));
        assert_eq!(soundcraft_mix::playback_instrument(s, &track).unwrap().plugin, "subtractive_synth");
        assert_eq!(track.instrument.as_ref().unwrap().plugin, "sampler");
        track.instrument.as_mut().unwrap().sample = None;
        assert_eq!(soundcraft_mix::playback_instrument(s, &track).unwrap().plugin, "sampler");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn library_names_stay_in_the_folder() {
        for bad in ["", "..", "a/b", "a:b", "NUL", "a.", "COM1.wav"] { assert!(!valid(bad)); }
        assert!(valid("Bässe 2.0 (C2)"));
    }
}
