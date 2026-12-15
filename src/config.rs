use crate::audio::{
    load_custom_audio, restart_menu_music, MenuMusic, MenuMusicState, SfxSlot, SoundEffects,
};
use crate::dummy::HitboxDebugState;
use crate::lobby::{LobbyConfig, WeaponRule};
use crate::map::{MapId, SelectedMap};
use crate::menu::GameState;
use crate::profile::ProfileData;
use crate::settings::{
    load_custom_image, AspectRatioMode, ColorTarget, FogMode, GameSettings, HudBlock,
    MenuLogoState, SkyPreset,
};
use bevy::audio::AudioSource;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::sync::Mutex;

pub const CONFIGS_DIR: &str = "configs";
pub const AUTOEXEC_PATH: &str = "configs/autoexec.cfg";

pub struct ConfigPlugin;

impl Plugin for ConfigPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ConfigState>()
            .init_resource::<ConfigPickerState>()
            .add_systems(Startup, autoload_autoexec_cfg)
            .add_systems(Update, poll_config_picker);
    }
}

#[derive(Resource, Default)]
pub struct ConfigState {
    pub status_msg: String,
    pub last_file: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ConfigDialogKind {
    SaveAs,
    Load,
}

#[derive(Resource, Default)]
pub struct ConfigPickerState {
    receiver: Option<Mutex<Receiver<(ConfigDialogKind, Option<PathBuf>)>>>,
}

impl ConfigPickerState {
    pub fn is_busy(&self) -> bool {
        self.receiver.is_some()
    }

    pub fn open_dialog(&mut self, kind: ConfigDialogKind) {
        if self.receiver.is_some() {
            return;
        }
        let _ = std::fs::create_dir_all(CONFIGS_DIR);
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(Mutex::new(rx));

        std::thread::spawn(move || {
            let picked = pick_cfg_file_linux(kind);
            let _ = tx.send((kind, picked));
        });
    }
}

fn pick_cfg_file_linux(kind: ConfigDialogKind) -> Option<PathBuf> {
    let default_path = format!("{}/my_config.cfg", CONFIGS_DIR);
    match kind {
        ConfigDialogKind::SaveAs => {
            if let Ok(output) = Command::new("zenity")
                .args([
                    "--file-selection",
                    "--save",
                    "--confirm-overwrite",
                    "--title=Зберегти конфіг Govno-Strike 2 (.cfg)",
                    &format!("--filename={}", default_path),
                    "--file-filter=Конфіг GS2 (*.cfg) | *.cfg *.CFG",
                    "--file-filter=Усі файли | *",
                ])
                .output()
            {
                if output.status.success() {
                    let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
                    if !s.is_empty() {
                        return Some(ensure_cfg_extension(PathBuf::from(s)));
                    }
                }
                return None;
            }
            if let Ok(output) = Command::new("kdialog")
                .args(["--getsavefilename", &default_path, "*.cfg|GS2 Config"])
                .output()
            {
                if output.status.success() {
                    let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
                    if !s.is_empty() {
                        return Some(ensure_cfg_extension(PathBuf::from(s)));
                    }
                }
            }
        }
        ConfigDialogKind::Load => {
            if let Ok(output) = Command::new("zenity")
                .args([
                    "--file-selection",
                    "--title=Завантажити конфіг Govno-Strike 2 (.cfg)",
                    &format!("--filename={}/", CONFIGS_DIR),
                    "--file-filter=Конфіг GS2 (*.cfg) | *.cfg *.CFG",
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
                .args(["--getopenfilename", CONFIGS_DIR, "*.cfg|GS2 Config"])
                .output()
            {
                if output.status.success() {
                    let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
                    if !s.is_empty() {
                        return Some(PathBuf::from(s));
                    }
                }
            }
        }
    }
    None
}

fn ensure_cfg_extension(mut path: PathBuf) -> PathBuf {
    let has_cfg = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.eq_ignore_ascii_case("cfg"))
        .unwrap_or(false);
    if !has_cfg {
        let mut os = path.into_os_string();
        os.push(".cfg");
        path = PathBuf::from(os);
    }
    path
}

#[derive(SystemParam)]
pub struct ConfigGameMut<'w, 's> {
    pub settings: ResMut<'w, GameSettings>,
    pub selected_map: ResMut<'w, SelectedMap>,
    pub lobby: ResMut<'w, LobbyConfig>,
    pub hitboxes: ResMut<'w, HitboxDebugState>,
    pub profile: ResMut<'w, ProfileData>,
    pub logo_state: ResMut<'w, MenuLogoState>,
    pub music_state: ResMut<'w, MenuMusicState>,
    pub sounds: ResMut<'w, SoundEffects>,
    pub images: ResMut<'w, Assets<Image>>,
    pub audio_assets: ResMut<'w, Assets<AudioSource>>,
    pub music_q: Query<'w, 's, Entity, With<MenuMusic>>,
    pub game_state: Res<'w, State<GameState>>,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct ParseSummary {
    pub applied: usize,
    pub skipped: usize,
}

fn sfx_key_for(slot: SfxSlot) -> &'static str {
    match slot {
        SfxSlot::UspSilenced => "sfx_usp_silenced",
        SfxSlot::UspLoud => "sfx_usp_loud",
        SfxSlot::GlockShot => "sfx_glock",
        SfxSlot::Ak47Shot => "sfx_ak47",
        SfxSlot::AwpShot => "sfx_awp",
        SfxSlot::HitBody => "sfx_hit_body",
        SfxSlot::HitHead => "sfx_hit_head",
        SfxSlot::Reload => "sfx_reload",
    }
}

fn sfx_slot_from_key(key: &str) -> Option<SfxSlot> {
    match key {
        "sfx_usp_silenced" => Some(SfxSlot::UspSilenced),
        "sfx_usp_loud" => Some(SfxSlot::UspLoud),
        "sfx_glock" => Some(SfxSlot::GlockShot),
        "sfx_ak47" => Some(SfxSlot::Ak47Shot),
        "sfx_awp" => Some(SfxSlot::AwpShot),
        "sfx_hit_body" => Some(SfxSlot::HitBody),
        "sfx_hit_head" => Some(SfxSlot::HitHead),
        "sfx_reload" => Some(SfxSlot::Reload),
        _ => None,
    }
}

fn format_hex_rgb(rgb: [f32; 3]) -> String {
    let r = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", r, g, b)
}

fn parse_hex_rgb(s: &str) -> Option<[f32; 3]> {
    let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0])
}

fn parse_bool(s: &str) -> Option<bool> {
    match s.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "on" | "yes" => Some(true),
        "0" | "false" | "off" | "no" => Some(false),
        _ => None,
    }
}

fn parse_vec2_pair(s: &str) -> Option<[f32; 2]> {
    let mut parts = s.split(|c| c == ',' || c == ' ').filter(|p| !p.is_empty());
    let x: f32 = parts.next()?.parse().ok()?;
    let y: f32 = parts.next()?.parse().ok()?;
    if x.is_finite() && y.is_finite() {
        Some([x, y])
    } else {
        None
    }
}

/// Генерує чистий текстовий `.cfg` файл із коментарями (формат `key = value`).
#[allow(clippy::too_many_arguments)]
pub fn serialize_config(
    settings: &GameSettings,
    selected_map: &SelectedMap,
    lobby: &LobbyConfig,
    hitboxes: &HitboxDebugState,
    profile: &ProfileData,
    logo_path: Option<&Path>,
    music_path: Option<&Path>,
    sfx_paths: &[(SfxSlot, &Path)],
) -> String {
    let mut out = String::with_capacity(1200);
    out.push_str("# Govno-Strike 2 Config (.cfg)\n");
    out.push_str("# Поклади цей файл у configs/autoexec.cfg для автозавантаження при старті\n\n");

    let aspect_str = match settings.aspect_ratio {
        AspectRatioMode::Native => "native",
        AspectRatioMode::Ratio16x9 => "16:9",
        AspectRatioMode::Ratio16x10 => "16:10",
        AspectRatioMode::Ratio4x3 => "4:3",
    };
    out.push_str("# Відео та керування\n");
    out.push_str(&format!("aspect_ratio = {}\n", aspect_str));
    out.push_str(&format!("fov = {:.0}\n", settings.fov_degrees));
    out.push_str(&format!("sensitivity = {:.1}\n", settings.sensitivity));
    out.push_str(&format!("camera_bob = {}\n", settings.camera_bob));
    out.push_str(&format!("auto_bhop = {}\n\n", settings.auto_bhop));

    out.push_str("# Звук\n");
    out.push_str(&format!("sound_enabled = {}\n", settings.sound_enabled));
    out.push_str(&format!("master_volume = {:.2}\n", settings.master_volume));
    out.push_str(&format!("music_volume = {:.2}\n\n", settings.music_volume));

    out.push_str("# Інтерфейс та приціл\n");
    out.push_str(&format!("hud_fps = {}\n", settings.hud_show_fps));
    out.push_str(&format!("hud_dummy = {}\n", settings.hud_show_dummy));
    out.push_str(&format!("hud_ammo = {}\n", settings.hud_show_ammo));
    out.push_str(&format!("hud_hints = {}\n", settings.hud_show_hints));
    out.push_str(&format!("hud_crosshair = {}\n", settings.hud_show_crosshair));
    out.push_str(&format!("crosshair_static = {}\n", settings.crosshair_static));
    out.push_str(&format!("show_nametags = {}\n", settings.show_nametags));
    out.push_str(&format!("show_hitboxes = {}\n", hitboxes.show_hitboxes));
    for (key, block) in [
        ("hud_pos_fps", HudBlock::Fps),
        ("hud_pos_dummy", HudBlock::Dummy),
        ("hud_pos_ammo", HudBlock::Ammo),
        ("hud_pos_hints", HudBlock::Hints),
    ] {
        let p = settings.hud_pos(block);
        out.push_str(&format!("{} = {:.4}, {:.4}\n", key, p[0], p[1]));
    }
    out.push('\n');

    let fog_str = match settings.fog_mode {
        FogMode::Off => "off",
        FogMode::Light => "light",
        FogMode::Heavy => "heavy",
    };
    let sky_str = match settings.sky_preset {
        SkyPreset::Day => "day",
        SkyPreset::Sunset => "sunset",
        SkyPreset::Night => "night",
        SkyPreset::Acid => "acid",
        SkyPreset::Blood => "blood",
        SkyPreset::Custom => "custom",
    };
    out.push_str("# Погода та кольори\n");
    out.push_str(&format!("snow = {}\n", settings.snow_enabled));
    out.push_str(&format!("fog = {}\n", fog_str));
    out.push_str(&format!("sky_preset = {}\n", sky_str));
    if settings.sky_preset == SkyPreset::Custom {
        out.push_str(&format!("sky_color = {}\n", format_hex_rgb(settings.sky_rgb)));
    }
    match settings.weapon_skin_rgb {
        Some(rgb) => out.push_str(&format!("weapon_color = {}\n", format_hex_rgb(rgb))),
        None => out.push_str("weapon_color = default\n"),
    }
    out.push_str(&format!("hands_color = {}\n", format_hex_rgb(settings.hands_rgb)));
    out.push_str(&format!(
        "crosshair_color = {}\n",
        format_hex_rgb(settings.crosshair_rgb)
    ));
    out.push_str(&format!(
        "profile_bg_color = {}\n\n",
        format_hex_rgb(settings.profile_bg_rgb)
    ));

    let map_str = match selected_map.current {
        MapId::Test => "test",
        MapId::Farm => "farm",
    };
    let rule_str = match lobby.weapon_rule {
        WeaponRule::All => "all",
        WeaponRule::OnlyAwp => "only_awp",
        WeaponRule::OnlyGlock => "only_glock",
        WeaponRule::OnlyAk47 => "only_ak47",
        WeaponRule::OnlyUsp => "only_usp",
    };
    out.push_str("# Sandbox та модифікатори\n");
    out.push_str(&format!("map = {}\n", map_str));
    out.push_str(&format!("weapon_rule = {}\n", rule_str));
    out.push_str(&format!("low_gravity = {}\n", lobby.low_gravity));
    out.push_str(&format!("headshot_only = {}\n", lobby.headshot_only));
    out.push_str(&format!("turbo_speed = {}\n\n", lobby.turbo_speed));

    out.push_str("# Профіль\n");
    out.push_str(&format!("profile_nickname = {}\n", profile.nickname));
    out.push_str(&format!("profile_bio = {}\n", profile.bio));
    out.push_str(&format!(
        "profile_avatar_path = {}\n",
        profile
            .avatar_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "default".into())
    ));
    out.push_str(&format!(
        "profile_showcase_path = {}\n",
        profile
            .showcase_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "none".into())
    ));
    out.push_str(&format!(
        "profile_bg_path = {}\n\n",
        profile
            .background_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "none".into())
    ));

    out.push_str("# Кастомні звуки зброї, музика та лого (default = стандартний)\n");
    out.push_str(&format!(
        "menu_logo_path = {}\n",
        logo_path
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "default".into())
    ));
    out.push_str(&format!(
        "menu_music_path = {}\n",
        music_path
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "default".into())
    ));
    for slot in SfxSlot::ALL {
        let val = sfx_paths
            .iter()
            .find(|(s, _)| *s == slot)
            .map(|(_, p)| p.display().to_string())
            .unwrap_or_else(|| "default".into());
        out.push_str(&format!("{} = {}\n", sfx_key_for(slot), val));
    }

    out
}

/// Застосовує текстові налаштування `.cfg` до ігрових структур (повертає статистику і список кастомних файлів).
pub fn parse_config_core(
    content: &str,
    settings: &mut GameSettings,
    selected_map: &mut SelectedMap,
    lobby: &mut LobbyConfig,
    hitboxes: &mut HitboxDebugState,
    profile: &mut ProfileData,
) -> (ParseSummary, Vec<(String, String)>) {
    let mut summary = ParseSummary::default();
    let mut external_files = Vec::new();

    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
            continue;
        }

        // Підтримуємо і `key = value`, і CS-стиль `key value`
        let split = trimmed
            .split_once('=')
            .or_else(|| trimmed.split_once(char::is_whitespace));
        let Some((raw_k, raw_v)) = split else {
            summary.skipped += 1;
            continue;
        };

        let key = raw_k.trim().to_ascii_lowercase();
        let val = raw_v.trim().trim_matches('"');

        let ok = match key.as_str() {
            "aspect_ratio" => match val.to_ascii_lowercase().as_str() {
                "native" | "off" | "виmk" => {
                    settings.aspect_ratio = AspectRatioMode::Native;
                    true
                }
                "16:9" | "16x9" => {
                    settings.aspect_ratio = AspectRatioMode::Ratio16x9;
                    true
                }
                "16:10" | "16x10" => {
                    settings.aspect_ratio = AspectRatioMode::Ratio16x10;
                    true
                }
                "4:3" | "4x3" => {
                    settings.aspect_ratio = AspectRatioMode::Ratio4x3;
                    true
                }
                _ => false,
            },
            "fov" => val.parse::<f32>().ok().map_or(false, |v| {
                settings.fov_degrees = v.clamp(crate::settings::FOV_MIN, crate::settings::FOV_MAX);
                true
            }),
            "sensitivity" | "sens" => val.parse::<f32>().ok().map_or(false, |v| {
                let c = v.clamp(crate::settings::SENS_MIN, crate::settings::SENS_MAX);
                settings.sensitivity = (c * 10.0).round() / 10.0;
                true
            }),
            "camera_bob" => parse_bool(val).map_or(false, |b| {
                settings.camera_bob = b;
                true
            }),
            "auto_bhop" => parse_bool(val).map_or(false, |b| {
                settings.auto_bhop = b;
                true
            }),
            "sound_enabled" => parse_bool(val).map_or(false, |b| {
                settings.sound_enabled = b;
                true
            }),
            "master_volume" | "volume" => val.parse::<f32>().ok().map_or(false, |v| {
                settings.set_master_volume(v);
                true
            }),
            "music_volume" => val.parse::<f32>().ok().map_or(false, |v| {
                settings.set_music_volume(v);
                true
            }),
            "hud_fps" => parse_bool(val).map_or(false, |b| {
                settings.hud_show_fps = b;
                true
            }),
            "hud_dummy" => parse_bool(val).map_or(false, |b| {
                settings.hud_show_dummy = b;
                true
            }),
            "hud_ammo" => parse_bool(val).map_or(false, |b| {
                settings.hud_show_ammo = b;
                true
            }),
            "hud_hints" => parse_bool(val).map_or(false, |b| {
                settings.hud_show_hints = b;
                true
            }),
            "hud_crosshair" => parse_bool(val).map_or(false, |b| {
                settings.hud_show_crosshair = b;
                true
            }),
            "crosshair_static" => parse_bool(val).map_or(false, |b| {
                settings.crosshair_static = b;
                true
            }),
            "show_nametags" | "nametags" => parse_bool(val).map_or(false, |b| {
                settings.show_nametags = b;
                true
            }),
            "show_hitboxes" | "hitboxes" => parse_bool(val).map_or(false, |b| {
                hitboxes.show_hitboxes = b;
                true
            }),
            "hud_pos_fps" => parse_vec2_pair(val).map_or(false, |p| {
                settings.set_hud_pos(HudBlock::Fps, p);
                true
            }),
            "hud_pos_dummy" => parse_vec2_pair(val).map_or(false, |p| {
                settings.set_hud_pos(HudBlock::Dummy, p);
                true
            }),
            "hud_pos_ammo" => parse_vec2_pair(val).map_or(false, |p| {
                settings.set_hud_pos(HudBlock::Ammo, p);
                true
            }),
            "hud_pos_hints" => parse_vec2_pair(val).map_or(false, |p| {
                settings.set_hud_pos(HudBlock::Hints, p);
                true
            }),
            "snow" => parse_bool(val).map_or(false, |b| {
                settings.snow_enabled = b;
                true
            }),
            "fog" => match val.to_ascii_lowercase().as_str() {
                "off" => {
                    settings.fog_mode = FogMode::Off;
                    true
                }
                "light" => {
                    settings.fog_mode = FogMode::Light;
                    true
                }
                "heavy" => {
                    settings.fog_mode = FogMode::Heavy;
                    true
                }
                _ => false,
            },
            "sky_preset" => match val.to_ascii_lowercase().as_str() {
                "day" => {
                    settings.apply_sky_preset(SkyPreset::Day);
                    true
                }
                "sunset" => {
                    settings.apply_sky_preset(SkyPreset::Sunset);
                    true
                }
                "night" => {
                    settings.apply_sky_preset(SkyPreset::Night);
                    true
                }
                "acid" => {
                    settings.apply_sky_preset(SkyPreset::Acid);
                    true
                }
                "blood" => {
                    settings.apply_sky_preset(SkyPreset::Blood);
                    true
                }
                "custom" => {
                    settings.sky_preset = SkyPreset::Custom;
                    true
                }
                _ => false,
            },
            "sky_color" => parse_hex_rgb(val).map_or(false, |rgb| {
                settings.set_rgb_for(ColorTarget::Sky, rgb);
                true
            }),
            "weapon_color" => {
                if val.eq_ignore_ascii_case("default") || val.eq_ignore_ascii_case("none") {
                    settings.reset_color_for(ColorTarget::Weapon);
                    true
                } else {
                    parse_hex_rgb(val).map_or(false, |rgb| {
                        settings.set_rgb_for(ColorTarget::Weapon, rgb);
                        true
                    })
                }
            }
            "hands_color" => parse_hex_rgb(val).map_or(false, |rgb| {
                settings.set_rgb_for(ColorTarget::Hands, rgb);
                true
            }),
            "crosshair_color" => parse_hex_rgb(val).map_or(false, |rgb| {
                settings.set_rgb_for(ColorTarget::Crosshair, rgb);
                true
            }),
            "profile_bg_color" => parse_hex_rgb(val).map_or(false, |rgb| {
                settings.set_rgb_for(ColorTarget::ProfileBg, rgb);
                true
            }),
            "map" => match val.to_ascii_lowercase().as_str() {
                "test" => {
                    selected_map.current = MapId::Test;
                    true
                }
                "farm" | "ферма" => {
                    selected_map.current = MapId::Farm;
                    true
                }
                _ => false,
            },
            "weapon_rule" => match val.to_ascii_lowercase().as_str() {
                "all" => {
                    lobby.weapon_rule = WeaponRule::All;
                    true
                }
                "only_awp" => {
                    lobby.weapon_rule = WeaponRule::OnlyAwp;
                    true
                }
                "only_glock" => {
                    lobby.weapon_rule = WeaponRule::OnlyGlock;
                    true
                }
                "only_ak47" => {
                    lobby.weapon_rule = WeaponRule::OnlyAk47;
                    true
                }
                "only_usp" => {
                    lobby.weapon_rule = WeaponRule::OnlyUsp;
                    true
                }
                _ => false,
            },
            "low_gravity" => parse_bool(val).map_or(false, |b| {
                lobby.low_gravity = b;
                true
            }),
            "headshot_only" => parse_bool(val).map_or(false, |b| {
                lobby.headshot_only = b;
                true
            }),
            "turbo_speed" => parse_bool(val).map_or(false, |b| {
                lobby.turbo_speed = b;
                true
            }),
            "profile_nickname" | "nickname" | "name" => {
                let s: String = val.chars().take(20).collect();
                if !s.is_empty() {
                    profile.nickname = s;
                    true
                } else {
                    false
                }
            }
            "profile_bio" | "bio" => {
                profile.bio = val.chars().take(90).collect();
                true
            }
            "menu_logo_path"
            | "menu_music_path"
            | "profile_avatar_path"
            | "profile_showcase_path"
            | "profile_bg_path" => {
                external_files.push((key, val.to_string()));
                true
            }
            k if sfx_slot_from_key(k).is_some() => {
                external_files.push((key, val.to_string()));
                true
            }
            _ => false,
        };

        if ok {
            summary.applied += 1;
        } else {
            summary.skipped += 1;
        }
    }

    (summary, external_files)
}

pub fn save_config_to_path(path: &Path, g: &ConfigGameMut) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("не вдалося створити папку ({})", e))?;
        }
    }

    let sfx_paths: Vec<(SfxSlot, &Path)> = SfxSlot::ALL
        .into_iter()
        .filter_map(|slot| g.sounds.custom_path_for(slot).map(|p| (slot, p)))
        .collect();

    let text = serialize_config(
        &g.settings,
        &g.selected_map,
        &g.lobby,
        &g.hitboxes,
        &g.profile,
        g.logo_state.custom_path.as_deref(),
        g.music_state.custom_path.as_deref(),
        &sfx_paths,
    );

    std::fs::write(path, text).map_err(|e| format!("не вдалося записати файл ({})", e))
}

pub fn load_config_from_path(
    path: &Path,
    commands: &mut Commands,
    g: &mut ConfigGameMut,
) -> Result<ParseSummary, String> {
    let content = std::fs::read_to_string(path)
        .map_err(|e| format!("не вдалося прочитати файл ({})", e))?;

    let (mut summary, external_files) = parse_config_core(
        &content,
        &mut g.settings,
        &mut g.selected_map,
        &mut g.lobby,
        &mut g.hitboxes,
        &mut g.profile,
    );

    for (key, raw_path) in external_files {
        let is_reset = raw_path.eq_ignore_ascii_case("default")
            || raw_path.eq_ignore_ascii_case("none")
            || raw_path.is_empty();
        let file_path = PathBuf::from(&raw_path);
        let file_name = file_path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| raw_path.clone());

        if key == "menu_logo_path" {
            if is_reset {
                g.logo_state.handle = g.logo_state.default_handle.clone();
                g.logo_state.file_label = "resources/logo.png".into();
                g.logo_state.custom_path = None;
            } else if let Ok(img) = load_custom_image(&file_path) {
                let handle = g.images.add(img);
                g.logo_state.handle = handle;
                g.logo_state.file_label = file_name;
                g.logo_state.custom_path = Some(file_path);
            } else {
                summary.skipped += 1;
            }
        } else if key == "menu_music_path" {
            if is_reset {
                g.music_state.handle = g.music_state.default_handle.clone();
                g.music_state.file_label = g.music_state.default_label.clone();
                g.music_state.custom_path = None;
                if *g.game_state.get() == GameState::MainMenu {
                    restart_menu_music(commands, &g.music_state, &g.settings, &g.music_q);
                }
            } else if let Ok(src) = load_custom_audio(&file_path) {
                let handle = g.audio_assets.add(src);
                g.music_state.handle = Some(handle);
                g.music_state.file_label = file_name;
                g.music_state.custom_path = Some(file_path);
                if *g.game_state.get() == GameState::MainMenu {
                    restart_menu_music(commands, &g.music_state, &g.settings, &g.music_q);
                }
            } else {
                summary.skipped += 1;
            }
        } else if key == "profile_avatar_path" {
            if is_reset {
                g.profile.avatar = g.profile.default_avatar.clone();
                g.profile.avatar_label = "resources/default_avatar.jpg".into();
                g.profile.avatar_path = None;
            } else if let Ok(img) = load_custom_image(&file_path) {
                g.profile.avatar = g.images.add(img);
                g.profile.avatar_label = file_name;
                g.profile.avatar_path = Some(file_path);
            } else {
                summary.skipped += 1;
            }
        } else if key == "profile_showcase_path" {
            if is_reset {
                g.profile.showcase = None;
                g.profile.showcase_label = "не вибрано".into();
                g.profile.showcase_path = None;
            } else if let Ok(img) = load_custom_image(&file_path) {
                g.profile.showcase = Some(g.images.add(img));
                g.profile.showcase_label = file_name;
                g.profile.showcase_path = Some(file_path);
            } else {
                summary.skipped += 1;
            }
        } else if key == "profile_bg_path" {
            if is_reset {
                g.profile.background_image = None;
                g.profile.background_label = "колір".into();
                g.profile.background_path = None;
            } else if let Ok(img) = load_custom_image(&file_path) {
                g.profile.background_image = Some(g.images.add(img));
                g.profile.background_label = file_name;
                g.profile.background_path = Some(file_path);
            } else {
                summary.skipped += 1;
            }
        } else if let Some(slot) = sfx_slot_from_key(&key) {
            if is_reset {
                g.sounds.reset_slot(slot);
            } else if let Ok(src) = load_custom_audio(&file_path) {
                let handle = g.audio_assets.add(src);
                g.sounds.set_custom(slot, handle, file_name, Some(file_path));
            } else {
                summary.skipped += 1;
            }
        }
    }

    Ok(summary)
}

fn autoload_autoexec_cfg(
    mut commands: Commands,
    mut cfg_state: ResMut<ConfigState>,
    mut g: ConfigGameMut,
) {
    let path = Path::new(AUTOEXEC_PATH);
    if !path.exists() {
        return;
    }
    match load_config_from_path(path, &mut commands, &mut g) {
        Ok(sum) => {
            cfg_state.last_file = AUTOEXEC_PATH.into();
            cfg_state.status_msg = format!(
                "Автозавантажено {} ({} параметрів)",
                AUTOEXEC_PATH, sum.applied
            );
        }
        Err(err) => {
            cfg_state.status_msg = format!("Помилка autoexec.cfg: {}", err);
        }
    }
}

fn poll_config_picker(
    mut commands: Commands,
    mut picker: ResMut<ConfigPickerState>,
    mut cfg_state: ResMut<ConfigState>,
    mut g: ConfigGameMut,
) {
    let result = if let Some(ref rx_mutex) = picker.receiver {
        if let Ok(rx) = rx_mutex.lock() {
            match rx.try_recv() {
                Ok(val) => Some(val),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some((ConfigDialogKind::Load, None)),
            }
        } else {
            None
        }
    } else {
        return;
    };

    let Some((kind, picked_opt)) = result else {
        return;
    };
    picker.receiver = None;

    let Some(path) = picked_opt else {
        return;
    };

    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string());

    match kind {
        ConfigDialogKind::SaveAs => match save_config_to_path(&path, &g) {
            Ok(()) => {
                cfg_state.last_file = name.clone();
                cfg_state.status_msg = format!("Збережено конфіг: {}", name);
            }
            Err(err) => {
                cfg_state.status_msg = format!("Помилка збереження: {}", err);
            }
        },
        ConfigDialogKind::Load => match load_config_from_path(&path, &mut commands, &mut g) {
            Ok(sum) => {
                cfg_state.last_file = name.clone();
                cfg_state.status_msg = if sum.skipped == 0 {
                    format!("Завантажено {}: {} параметрів", name, sum.applied)
                } else {
                    format!(
                        "Завантажено {}: {} ок, {} пропущено",
                        name, sum.applied, sum.skipped
                    )
                };
            }
            Err(err) => {
                cfg_state.status_msg = format!("Помилка завантаження: {}", err);
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cfg_serialize_and_parse_roundtrip_preserves_all_settings() {
        let mut s = GameSettings::default();
        s.aspect_ratio = AspectRatioMode::Ratio4x3;
        s.fov_degrees = 74.0;
        s.sensitivity = 1.7;
        s.camera_bob = true;
        s.auto_bhop = false;
        s.sound_enabled = false;
        s.set_master_volume(0.30);
        s.set_music_volume(0.15);
        s.hud_show_fps = false;
        s.crosshair_static = true;
        s.snow_enabled = true;
        s.fog_mode = FogMode::Heavy;
        s.set_rgb_for(ColorTarget::Sky, [0.2, 0.4, 0.8]);
        s.set_rgb_for(ColorTarget::Weapon, [1.0, 0.8, 0.0]);
        s.set_hud_pos(HudBlock::Ammo, [0.42, 0.61]);

        let map = SelectedMap { current: MapId::Farm };
        let lobby = LobbyConfig {
            weapon_rule: WeaponRule::OnlyAwp,
            low_gravity: true,
            headshot_only: true,
            turbo_speed: true,
            needs_reset: false,
        };
        let hb = HitboxDebugState { show_hitboxes: true };
        let profile = ProfileData {
            nickname: "МішаPro".into(),
            bio: "Сніжний HvH".into(),
            avatar: Handle::default(),
            default_avatar: Handle::default(),
            avatar_label: String::new(),
            avatar_path: None,
            showcase: None,
            showcase_label: String::new(),
            showcase_path: None,
            background_image: None,
            background_label: String::new(),
            background_path: None,
            editing: crate::profile::ProfileEditField::None,
            status_msg: String::new(),
        };

        let ak_path = Path::new("/tmp/custom_ak.wav");
        let text = serialize_config(
            &s,
            &map,
            &lobby,
            &hb,
            &profile,
            None,
            None,
            &[(SfxSlot::Ak47Shot, ak_path)],
        );
        assert!(text.contains("sfx_ak47 = /tmp/custom_ak.wav"));
        assert!(text.contains("sfx_awp = default"));

        let mut s2 = GameSettings::default();
        let mut map2 = SelectedMap::default();
        let mut lobby2 = LobbyConfig::default();
        let mut hb2 = HitboxDebugState::default();
        let mut profile2 = ProfileData {
            nickname: "Old".into(),
            bio: "Old".into(),
            avatar: Handle::default(),
            default_avatar: Handle::default(),
            avatar_label: String::new(),
            avatar_path: None,
            showcase: None,
            showcase_label: String::new(),
            showcase_path: None,
            background_image: None,
            background_label: String::new(),
            background_path: None,
            editing: crate::profile::ProfileEditField::None,
            status_msg: String::new(),
        };

        let (sum, files) =
            parse_config_core(&text, &mut s2, &mut map2, &mut lobby2, &mut hb2, &mut profile2);

        assert_eq!(sum.skipped, 0);
        assert!(files
            .iter()
            .any(|(k, v)| k == "sfx_ak47" && v == "/tmp/custom_ak.wav"));
        assert_eq!(s2.aspect_ratio, AspectRatioMode::Ratio4x3);
        assert_eq!(s2.fov_degrees, 74.0);
        assert_eq!(s2.sensitivity, 1.7);
        assert!(s2.camera_bob);
        assert!(!s2.auto_bhop);
        assert!(!s2.sound_enabled);
        assert_eq!(s2.master_volume, 0.30);
        assert_eq!(s2.music_volume, 0.15);
        assert!(!s2.hud_show_fps);
        assert!(s2.crosshair_static);
        assert!(s2.snow_enabled);
        assert_eq!(s2.fog_mode, FogMode::Heavy);
        assert_eq!(s2.sky_preset, SkyPreset::Custom);
        assert!(s2.weapon_skin_rgb.is_some());
        assert!((s2.hud_pos(HudBlock::Ammo)[0] - 0.42).abs() < 1e-3);
        assert_eq!(map2.current, MapId::Farm);
        assert_eq!(lobby2.weapon_rule, WeaponRule::OnlyAwp);
        assert!(lobby2.low_gravity && lobby2.headshot_only && lobby2.turbo_speed);
        assert!(hb2.show_hitboxes);
        assert_eq!(profile2.nickname, "МішаPro");
        assert_eq!(profile2.bio, "Сніжний HvH");
    }

    #[test]
    fn cfg_parser_ignores_comments_typos_and_bad_values() {
        let text = "\
            # comment line\n\
            // another comment\n\
            unknown_key = 123\n\
            fov = not_a_number\n\
            aspect_ratio 4:3\n\
            snow = on\n\
            crosshair_color = #ZZZ\n\
        ";
        let mut s = GameSettings::default();
        let mut map = SelectedMap::default();
        let mut lobby = LobbyConfig::default();
        let mut hb = HitboxDebugState::default();
        let mut profile = ProfileData {
            nickname: "X".into(),
            bio: String::new(),
            avatar: Handle::default(),
            default_avatar: Handle::default(),
            avatar_label: String::new(),
            avatar_path: None,
            showcase: None,
            showcase_label: String::new(),
            showcase_path: None,
            background_image: None,
            background_label: String::new(),
            background_path: None,
            editing: crate::profile::ProfileEditField::None,
            status_msg: String::new(),
        };

        let (sum, _) = parse_config_core(text, &mut s, &mut map, &mut lobby, &mut hb, &mut profile);
        assert_eq!(sum.applied, 2);
        assert_eq!(sum.skipped, 3);
        assert_eq!(s.aspect_ratio, AspectRatioMode::Ratio4x3);
        assert!(s.snow_enabled);
    }
}
