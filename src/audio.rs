use crate::menu::GameState;
use crate::settings::GameSettings;
use bevy::audio::{AudioSource, Decodable, Volume};
use bevy::prelude::*;
use std::f32::consts::PI;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

pub struct AudioAssetsPlugin;

impl Plugin for AudioAssetsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuMusicState>()
            .init_resource::<MusicPickerState>()
            .init_resource::<SoundEffects>()
            .init_resource::<SfxPickerState>()
            .add_systems(OnEnter(GameState::MainMenu), start_menu_music)
            .add_systems(OnExit(GameState::MainMenu), stop_menu_music)
            .add_systems(Update, (poll_music_picker, poll_sfx_picker));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum SfxSlot {
    UspSilenced = 0,
    UspLoud = 1,
    GlockShot = 2,
    Ak47Shot = 3,
    AwpShot = 4,
    HitBody = 5,
    HitHead = 6,
    Reload = 7,
}

impl SfxSlot {
    pub const COUNT: usize = 8;

    pub const ALL: [SfxSlot; Self::COUNT] = [
        SfxSlot::UspSilenced,
        SfxSlot::UspLoud,
        SfxSlot::GlockShot,
        SfxSlot::Ak47Shot,
        SfxSlot::AwpShot,
        SfxSlot::HitBody,
        SfxSlot::HitHead,
        SfxSlot::Reload,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            SfxSlot::UspSilenced => "USP-S (глушник)",
            SfxSlot::UspLoud => "USP-S (без глушника)",
            SfxSlot::GlockShot => "Glock-17",
            SfxSlot::Ak47Shot => "AK-47",
            SfxSlot::AwpShot => "AWP",
            SfxSlot::HitBody => "Влучання (тіло)",
            SfxSlot::HitHead => "Хедшот (голова)",
            SfxSlot::Reload => "Перезарядка",
        }
    }
}

#[derive(Resource, Default)]
pub struct SfxPickerState {
    receiver: Option<Mutex<Receiver<(SfxSlot, Option<PathBuf>)>>>,
}

impl SfxPickerState {
    pub fn is_busy(&self) -> bool {
        self.receiver.is_some()
    }

    pub fn open_dialog(&mut self, slot: SfxSlot) {
        if self.receiver.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(Mutex::new(rx));

        let title = format!("Обери звук для: {}", slot.label());
        std::thread::spawn(move || {
            let picked = pick_audio_file_linux(&title);
            let _ = tx.send((slot, picked));
        });
    }
}

#[derive(Component)]
pub struct MenuMusic;

#[derive(Resource)]
pub struct MenuMusicState {
    pub handle: Option<Handle<AudioSource>>,
    pub default_handle: Option<Handle<AudioSource>>,
    pub default_label: String,
    pub file_label: String,
    pub custom_path: Option<PathBuf>,
    pub status_msg: String,
}

impl FromWorld for MenuMusicState {
    fn from_world(world: &mut World) -> Self {
        let asset_server = world.resource::<AssetServer>();
        if let Some(track_name) = find_menu_music_asset() {
            let h: Handle<AudioSource> = asset_server.load(track_name);
            let label = format!("resources/{}", track_name);
            Self {
                handle: Some(h.clone()),
                default_handle: Some(h),
                default_label: label.clone(),
                file_label: label,
                custom_path: None,
                status_msg: String::new(),
            }
        } else {
            Self {
                handle: None,
                default_handle: None,
                default_label: "немає файлу".into(),
                file_label: "немає файлу".into(),
                custom_path: None,
                status_msg: String::new(),
            }
        }
    }
}

#[derive(Resource, Default)]
pub struct MusicPickerState {
    receiver: Option<Mutex<Receiver<Option<PathBuf>>>>,
}

impl MusicPickerState {
    pub fn is_busy(&self) -> bool {
        self.receiver.is_some()
    }

    pub fn open_dialog(&mut self) {
        if self.receiver.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(Mutex::new(rx));

        std::thread::spawn(move || {
            let picked = pick_audio_file_linux("Обери музику для меню Govno-Strike 2");
            let _ = tx.send(picked);
        });
    }
}

fn pick_audio_file_linux(title: &str) -> Option<PathBuf> {
    let title_arg = format!("--title={}", title);
    if let Ok(output) = Command::new("zenity")
        .args([
            "--file-selection",
            &title_arg,
            "--file-filter=Аудіо (MP3, OGG, WAV) | *.mp3 *.ogg *.wav *.MP3 *.OGG *.WAV",
            "--file-filter=Усі файли | *",
        ])
        .output()
    {
        if output.status.success() {
            let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
        return None;
    }

    if let Ok(output) = Command::new("kdialog")
        .args([
            "--getopenfilename",
            ".",
            "*.mp3 *.ogg *.wav|Audio",
        ])
        .output()
    {
        if output.status.success() {
            let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
    }

    None
}

pub fn load_custom_audio(path: &Path) -> Result<AudioSource, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .ok_or_else(|| "файл без розширення (.mp3/.ogg/.wav)".to_string())?;

    if !matches!(ext.as_str(), "mp3" | "ogg" | "wav") {
        return Err(format!("підтримуються лише MP3, OGG, WAV (а не .{})", ext));
    }

    let bytes = std::fs::read(path).map_err(|e| format!("не вдалося прочитати ({})", e))?;
    let source = AudioSource {
        bytes: Arc::from(bytes.into_boxed_slice()),
    };

    // Перевіряємо декодування заздалегідь, щоб битий файл ніколи не крашнув Bevy Audio
    let decode_ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = source.decoder();
    }))
    .is_ok();

    if !decode_ok {
        return Err("не вдалося декодувати аудіофайл".into());
    }

    Ok(source)
}

pub fn restart_menu_music(
    commands: &mut Commands,
    music_state: &MenuMusicState,
    settings: &GameSettings,
    existing: &Query<Entity, With<MenuMusic>>,
) {
    for entity in existing {
        commands.entity(entity).despawn();
    }
    if let Some(ref track) = music_state.handle {
        commands.spawn((
            AudioPlayer::new(track.clone()),
            PlaybackSettings::LOOP.with_volume(Volume::new(settings.music_relative_gain())),
            MenuMusic,
        ));
    }
}

fn poll_music_picker(
    mut commands: Commands,
    state: Res<State<GameState>>,
    settings: Res<GameSettings>,
    mut picker: ResMut<MusicPickerState>,
    mut music_state: ResMut<MenuMusicState>,
    mut audio_assets: ResMut<Assets<AudioSource>>,
    existing: Query<Entity, With<MenuMusic>>,
) {
    let result = if let Some(ref rx_mutex) = picker.receiver {
        if let Ok(rx) = rx_mutex.lock() {
            match rx.try_recv() {
                Ok(val) => Some(val),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(None),
            }
        } else {
            None
        }
    } else {
        return;
    };

    let Some(picked_opt) = result else {
        return;
    };
    picker.receiver = None;

    let Some(path) = picked_opt else {
        return;
    };

    match load_custom_audio(&path) {
        Ok(source) => {
            let handle = audio_assets.add(source);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            music_state.handle = Some(handle);
            music_state.file_label = name;
            music_state.custom_path = Some(path);
            music_state.status_msg = "Музику оновлено!".into();
            if *state.get() == GameState::MainMenu {
                restart_menu_music(&mut commands, &music_state, &settings, &existing);
            }
        }
        Err(err) => {
            music_state.status_msg = format!("Помилка: {}", err);
        }
    }
}

fn find_menu_music_asset() -> Option<&'static str> {
    const CANDIDATES: &[&str] = &[
        "Main-music.mp3",
        "Main-music.ogg",
        "Main-music.wav",
        "menu_music.mp3",
        "menu_music.ogg",
        "menu_music.wav",
    ];
    CANDIDATES
        .iter()
        .copied()
        .find(|name| Path::new("resources").join(name).exists())
}

fn start_menu_music(
    mut commands: Commands,
    music_state: Res<MenuMusicState>,
    settings: Res<GameSettings>,
    existing: Query<Entity, With<MenuMusic>>,
) {
    if !existing.is_empty() {
        return;
    }
    if let Some(ref track) = music_state.handle {
        commands.spawn((
            AudioPlayer::new(track.clone()),
            PlaybackSettings::LOOP.with_volume(Volume::new(settings.music_relative_gain())),
            MenuMusic,
        ));
    }
}

fn stop_menu_music(mut commands: Commands, query: Query<Entity, With<MenuMusic>>) {
    for entity in &query {
        commands.entity(entity).despawn();
    }
}

#[derive(Resource)]
pub struct SoundEffects {
    pub usp_silenced: Handle<AudioSource>,
    pub usp_loud: Handle<AudioSource>,
    pub glock_shot: Handle<AudioSource>,
    pub ak47_shot: Handle<AudioSource>,
    pub awp_shot: Handle<AudioSource>,
    pub scope_zoom: Handle<AudioSource>,
    pub hit_body: Handle<AudioSource>,
    pub hit_head: Handle<AudioSource>,
    pub dry_fire: Handle<AudioSource>,
    pub reload: Handle<AudioSource>,
    defaults: [Handle<AudioSource>; SfxSlot::COUNT],
    labels: [String; SfxSlot::COUNT],
    custom_flags: [bool; SfxSlot::COUNT],
    custom_paths: [Option<PathBuf>; SfxSlot::COUNT],
    pub status_msg: String,
}

impl SoundEffects {
    pub fn handle_for(&self, slot: SfxSlot) -> Handle<AudioSource> {
        match slot {
            SfxSlot::UspSilenced => self.usp_silenced.clone(),
            SfxSlot::UspLoud => self.usp_loud.clone(),
            SfxSlot::GlockShot => self.glock_shot.clone(),
            SfxSlot::Ak47Shot => self.ak47_shot.clone(),
            SfxSlot::AwpShot => self.awp_shot.clone(),
            SfxSlot::HitBody => self.hit_body.clone(),
            SfxSlot::HitHead => self.hit_head.clone(),
            SfxSlot::Reload => self.reload.clone(),
        }
    }

    fn slot_mut(&mut self, slot: SfxSlot) -> &mut Handle<AudioSource> {
        match slot {
            SfxSlot::UspSilenced => &mut self.usp_silenced,
            SfxSlot::UspLoud => &mut self.usp_loud,
            SfxSlot::GlockShot => &mut self.glock_shot,
            SfxSlot::Ak47Shot => &mut self.ak47_shot,
            SfxSlot::AwpShot => &mut self.awp_shot,
            SfxSlot::HitBody => &mut self.hit_body,
            SfxSlot::HitHead => &mut self.hit_head,
            SfxSlot::Reload => &mut self.reload,
        }
    }

    pub fn set_custom(
        &mut self,
        slot: SfxSlot,
        handle: Handle<AudioSource>,
        file_name: String,
        path: Option<PathBuf>,
    ) {
        *self.slot_mut(slot) = handle;
        self.labels[slot.index()] = file_name.clone();
        self.custom_flags[slot.index()] = true;
        self.custom_paths[slot.index()] = path;
        self.status_msg = format!("{}: {}", slot.label(), file_name);
    }

    pub fn reset_slot(&mut self, slot: SfxSlot) {
        let def = self.defaults[slot.index()].clone();
        *self.slot_mut(slot) = def;
        self.labels[slot.index()] = "стандартний".into();
        self.custom_flags[slot.index()] = false;
        self.custom_paths[slot.index()] = None;
        self.status_msg = format!("{}: скинуто на стандартний", slot.label());
    }

    pub fn reset_all(&mut self) {
        for slot in SfxSlot::ALL {
            let def = self.defaults[slot.index()].clone();
            *self.slot_mut(slot) = def;
            self.labels[slot.index()] = "стандартний".into();
            self.custom_flags[slot.index()] = false;
            self.custom_paths[slot.index()] = None;
        }
        self.status_msg = "Усі звуки скинуто на стандартні".into();
    }

    pub fn label_for(&self, slot: SfxSlot) -> &str {
        &self.labels[slot.index()]
    }

    pub fn is_custom(&self, slot: SfxSlot) -> bool {
        self.custom_flags[slot.index()]
    }

    pub fn custom_path_for(&self, slot: SfxSlot) -> Option<&Path> {
        self.custom_paths[slot.index()].as_deref()
    }
}

fn poll_sfx_picker(
    mut commands: Commands,
    mut picker: ResMut<SfxPickerState>,
    mut sounds: ResMut<SoundEffects>,
    mut audio_assets: ResMut<Assets<AudioSource>>,
) {
    let result = if let Some(ref rx_mutex) = picker.receiver {
        if let Ok(rx) = rx_mutex.lock() {
            match rx.try_recv() {
                Ok(val) => Some(val),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some((SfxSlot::Ak47Shot, None)),
            }
        } else {
            None
        }
    } else {
        return;
    };

    let Some((slot, picked_opt)) = result else {
        return;
    };
    picker.receiver = None;

    let Some(path) = picked_opt else {
        return;
    };

    match load_custom_audio(&path) {
        Ok(source) => {
            let handle = audio_assets.add(source);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            sounds.set_custom(slot, handle.clone(), name, Some(path));
            // Одразу програємо коротке прев'ю обраного звуку
            commands.spawn((AudioPlayer::new(handle), PlaybackSettings::DESPAWN));
        }
        Err(err) => {
            sounds.status_msg = format!("Помилка ({}): {}", slot.label(), err);
        }
    }
}

impl FromWorld for SoundEffects {
    fn from_world(world: &mut World) -> Self {
        let mut audio_assets = world.resource_mut::<Assets<AudioSource>>();
        build_default_sound_effects(&mut audio_assets)
    }
}

fn build_default_sound_effects(audio_assets: &mut Assets<AudioSource>) -> SoundEffects {
    let sample_rate = 44100u32;

    // 1. USP-S із глушником: короткий сухий "пш-тк"
    let usp_silenced = make_wav(sample_rate, 0.085, |t, rng| {
        let env = (-t * 48.0).exp();
        let noise = (rng * 2.0 - 1.0) * 0.45;
        let pop = (2.0 * PI * (320.0 - t * 1800.0).max(90.0) * t).sin() * 0.35;
        let snap = if t < 0.008 {
            (2.0 * PI * 1800.0 * t).sin() * 0.4
        } else {
            0.0
        };
        (noise + pop + snap) * env * 0.7
    });

    // 2. USP без глушника: гучний хльосткий "БАХ!"
    let usp_loud = make_wav(sample_rate, 0.19, |t, rng| {
        let env = (-t * 22.0).exp();
        let noise = (rng * 2.0 - 1.0) * 0.75;
        let punch = (2.0 * PI * (190.0 - t * 650.0).max(55.0) * t).sin() * 0.65;
        let crack = if t < 0.015 {
            (rng * 2.0 - 1.0) * 0.5
        } else {
            0.0
        };
        ((noise + punch + crack) * env).clamp(-1.0, 1.0) * 0.85
    });

    // 2b. Glock-17: короткий, більш дзвінкий різкий пістолетний постріл
    let glock_shot = make_wav(sample_rate, 0.14, |t, rng| {
        let env = (-t * 30.0).exp();
        let noise = (rng * 2.0 - 1.0) * 0.68;
        let snap = (2.0 * PI * (280.0 - t * 1100.0).max(85.0) * t).sin() * 0.55;
        let metallic = if t < 0.012 {
            (2.0 * PI * 1900.0 * t).sin() * 0.35
        } else {
            0.0
        };
        ((noise + snap + metallic) * env).clamp(-1.0, 1.0) * 0.78
    });

    // 2c. AK-47: важкий, глибокий басовий "ТУХ!" з різким тріском
    let ak47_shot = make_wav(sample_rate, 0.24, |t, rng| {
        let env = (-t * 17.5).exp();
        let noise = (rng * 2.0 - 1.0) * 0.85;
        let bass = (2.0 * PI * (135.0 - t * 380.0).max(45.0) * t).sin() * 0.8;
        let mid_bark = (2.0 * PI * 420.0 * t).sin() * (-t * 45.0).exp() * 0.4;
        ((noise + bass + mid_bark) * env).clamp(-1.0, 1.0) * 0.90
    });

    // 2d. AWP: громовий постріл снайперки з довгим басовим хвостом
    let awp_shot = make_wav(sample_rate, 0.52, |t, rng| {
        let boom_env = (-t * 7.5).exp();
        let crack_env = (-t * 26.0).exp();
        let sub = (2.0 * PI * (95.0 - t * 130.0).max(32.0) * t).sin() * 0.95 * boom_env;
        let blast = (rng * 2.0 - 1.0) * (0.9 * crack_env + 0.38 * boom_env);
        let ring = (2.0 * PI * 680.0 * t).sin() * (-t * 35.0).exp() * 0.35;
        ((sub + blast + ring) * 1.15).clamp(-1.0, 1.0) * 0.95
    });

    // 2e. Клік зуму AWP
    let scope_zoom = make_wav(sample_rate, 0.05, |t, rng| {
        let env = (-t * 95.0).exp();
        let tone = (2.0 * PI * 1650.0 * t).sin() * 0.45 + (rng * 2.0 - 1.0) * 0.15;
        tone * env * 0.45
    });

    // 3. Попадання в тіло: чіткий hitmarker "тік"
    let hit_body = make_wav(sample_rate, 0.045, |t, rng| {
        let env = (-t * 75.0).exp();
        let tone = (2.0 * PI * 1350.0 * t).sin() * 0.5;
        let click = (rng * 2.0 - 1.0) * 0.25;
        (tone + click) * env * 0.6
    });

    // 4. Хедшот: дзвінкий "дзіньк" у стилі CS
    let hit_head = make_wav(sample_rate, 0.14, |t, rng| {
        let env = (-t * 28.0).exp();
        let ding1 = (2.0 * PI * 2450.0 * t).sin() * 0.55;
        let ding2 = (2.0 * PI * 3680.0 * t).sin() * 0.35;
        let crunch = if t < 0.02 {
            (rng * 2.0 - 1.0) * 0.6
        } else {
            0.0
        };
        ((ding1 + ding2 + crunch) * env).clamp(-1.0, 1.0) * 0.8
    });

    // 5. Клацання порожнього магазину
    let dry_fire = make_wav(sample_rate, 0.04, |t, rng| {
        let env = (-t * 110.0).exp();
        let click = (2.0 * PI * 2200.0 * t).sin() * 0.4 + (rng * 2.0 - 1.0) * 0.3;
        click * env * 0.5
    });

    // 6. Перезарядка: два короткі механічні клацання
    let reload = make_wav(sample_rate, 0.35, |t, rng| {
        let click1 = if t < 0.05 {
            let env = (-t * 80.0).exp();
            ((2.0 * PI * 900.0 * t).sin() * 0.4 + (rng * 2.0 - 1.0) * 0.3) * env
        } else {
            0.0
        };
        let click2 = if t > 0.22 && t < 0.29 {
            let dt = t - 0.22;
            let env = (-dt * 70.0).exp();
            ((2.0 * PI * 1400.0 * dt).sin() * 0.5 + (rng * 2.0 - 1.0) * 0.3) * env
        } else {
            0.0
        };
        (click1 + click2) * 0.65
    });

    let usp_silenced_h = audio_assets.add(AudioSource {
        bytes: Arc::from(usp_silenced.into_boxed_slice()),
    });
    let usp_loud_h = audio_assets.add(AudioSource {
        bytes: Arc::from(usp_loud.into_boxed_slice()),
    });
    let glock_shot_h = audio_assets.add(AudioSource {
        bytes: Arc::from(glock_shot.into_boxed_slice()),
    });
    let ak47_shot_h = audio_assets.add(AudioSource {
        bytes: Arc::from(ak47_shot.into_boxed_slice()),
    });
    let awp_shot_h = audio_assets.add(AudioSource {
        bytes: Arc::from(awp_shot.into_boxed_slice()),
    });
    let scope_zoom_h = audio_assets.add(AudioSource {
        bytes: Arc::from(scope_zoom.into_boxed_slice()),
    });
    let hit_body_h = audio_assets.add(AudioSource {
        bytes: Arc::from(hit_body.into_boxed_slice()),
    });
    let hit_head_h = audio_assets.add(AudioSource {
        bytes: Arc::from(hit_head.into_boxed_slice()),
    });
    let dry_fire_h = audio_assets.add(AudioSource {
        bytes: Arc::from(dry_fire.into_boxed_slice()),
    });
    let reload_h = audio_assets.add(AudioSource {
        bytes: Arc::from(reload.into_boxed_slice()),
    });

    SoundEffects {
        defaults: [
            usp_silenced_h.clone(),
            usp_loud_h.clone(),
            glock_shot_h.clone(),
            ak47_shot_h.clone(),
            awp_shot_h.clone(),
            hit_body_h.clone(),
            hit_head_h.clone(),
            reload_h.clone(),
        ],
        labels: std::array::from_fn(|_| "стандартний".into()),
        custom_flags: [false; SfxSlot::COUNT],
        custom_paths: std::array::from_fn(|_| None),
        status_msg: "Підтримує MP3, OGG, WAV — натисни ТЕСТ, щоб послухати".into(),
        usp_silenced: usp_silenced_h,
        usp_loud: usp_loud_h,
        glock_shot: glock_shot_h,
        ak47_shot: ak47_shot_h,
        awp_shot: awp_shot_h,
        scope_zoom: scope_zoom_h,
        hit_body: hit_body_h,
        hit_head: hit_head_h,
        dry_fire: dry_fire_h,
        reload: reload_h,
    }
}

/// Генерує 16-бітний моно PCM WAV-файл у пам'яті без зовнішніх залежностей.
fn make_wav(sample_rate: u32, duration_secs: f32, sample_fn: impl Fn(f32, f32) -> f32) -> Vec<u8> {
    let num_samples = (sample_rate as f32 * duration_secs) as usize;
    let data_size = (num_samples * 2) as u32;
    let mut bytes = Vec::with_capacity(44 + data_size as usize);

    // RIFF header
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_size).to_le_bytes());
    bytes.extend_from_slice(b"WAVE");

    // fmt chunk
    bytes.extend_from_slice(b"fmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes()); // chunk size
    bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes()); // byte rate
    bytes.extend_from_slice(&2u16.to_le_bytes()); // block align
    bytes.extend_from_slice(&16u16.to_le_bytes()); // bits per sample

    // data chunk
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_size.to_le_bytes());

    // Простий детермінований LCG для шуму
    let mut seed: u32 = 0x1234_5678;
    for i in 0..num_samples {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let rng = (seed >> 8) as f32 / ((1u32 << 24) as f32);
        let t = i as f32 / sample_rate as f32;
        let sample = sample_fn(t, rng).clamp(-1.0, 1.0);
        let pcm = (sample * i16::MAX as f32) as i16;
        bytes.extend_from_slice(&pcm.to_le_bytes());
    }

    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::audio::Decodable;

    #[test]
    fn generated_wav_decodes_cleanly() {
        let wav = make_wav(44100, 0.05, |t, _| (2.0 * PI * 440.0 * t).sin() * 0.5);
        let source = AudioSource {
            bytes: Arc::from(wav.into_boxed_slice()),
        };
        let _decoder = source.decoder();
    }

    #[test]
    fn menu_music_file_decodes_cleanly() {
        if let Some(track) = find_menu_music_asset() {
            let bytes = std::fs::read(Path::new("resources").join(track))
                .expect("menu music file should be readable");
            let source = AudioSource {
                bytes: Arc::from(bytes.into_boxed_slice()),
            };
            let _decoder = source.decoder();
        }
    }

    #[test]
    fn custom_sfx_override_and_reset_work() {
        let mut assets = Assets::<AudioSource>::default();
        let mut sfx = build_default_sound_effects(&mut assets);
        let default_ak = sfx.ak47_shot.clone();
        assert!(!sfx.is_custom(SfxSlot::Ak47Shot));

        let custom = assets.add(AudioSource {
            bytes: Arc::from(make_wav(44100, 0.02, |_, _| 0.1).into_boxed_slice()),
        });
        sfx.set_custom(SfxSlot::Ak47Shot, custom.clone(), "meme.wav".into(), None);
        assert_eq!(sfx.ak47_shot, custom);
        assert!(sfx.is_custom(SfxSlot::Ak47Shot));
        assert_eq!(sfx.label_for(SfxSlot::Ak47Shot), "meme.wav");

        sfx.reset_slot(SfxSlot::Ak47Shot);
        assert_eq!(sfx.ak47_shot, default_ak);
        assert!(!sfx.is_custom(SfxSlot::Ak47Shot));

        sfx.set_custom(SfxSlot::AwpShot, custom, "awp_rofl.mp3".into(), None);
        sfx.reset_all();
        assert!(!sfx.is_custom(SfxSlot::AwpShot));
    }
}
