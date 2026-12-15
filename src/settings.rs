use crate::audio::MenuMusic;
use crate::player::PlayerCamera;
use crate::weapon::WeaponState;
use bevy::audio::{AudioSink, AudioSinkPlayback, GlobalVolume, Volume};
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;
use bevy::render::camera::SubCameraView;
use bevy::render::render_asset::RenderAssetUsages;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::sync::Mutex;

pub const FOV_MIN: f32 = 50.0;
pub const FOV_MAX: f32 = 85.0;
pub const FOV_STEP: f32 = 2.0;

pub const SENS_MIN: f32 = 0.2;
pub const SENS_MAX: f32 = 4.0;
pub const SENS_STEP: f32 = 0.1;

pub const VOLUME_STEP: f32 = 0.05;
pub const DEFAULT_MASTER_VOLUME: f32 = 0.45;
pub const DEFAULT_MUSIC_VOLUME: f32 = 0.40;

pub const DEFAULT_HANDS_RGB: [f32; 3] = [0.86, 0.70, 0.56];
pub const DEFAULT_WEAPON_PREVIEW_RGB: [f32; 3] = [0.50, 0.27, 0.12];
pub const DEFAULT_CROSSHAIR_RGB: [f32; 3] = [0.10, 1.0, 0.25];
pub const DEFAULT_PROFILE_BG_RGB: [f32; 3] = [0.16, 0.21, 0.29];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum HudBlock {
    Fps = 0,
    Dummy = 1,
    Ammo = 2,
    Hints = 3,
}

impl HudBlock {
    pub const COUNT: usize = 4;

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn default_pos(self) -> [f32; 2] {
        match self {
            HudBlock::Fps => [0.015, 0.02],
            HudBlock::Dummy => [0.36, 0.02],
            HudBlock::Ammo => [0.71, 0.82],
            HudBlock::Hints => [0.015, 0.92],
        }
    }

    pub fn all_default_positions() -> [[f32; 2]; Self::COUNT] {
        [
            HudBlock::Fps.default_pos(),
            HudBlock::Dummy.default_pos(),
            HudBlock::Ammo.default_pos(),
            HudBlock::Hints.default_pos(),
        ]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ColorTarget {
    #[default]
    Sky,
    Weapon,
    Hands,
    Crosshair,
    ProfileBg,
}

impl ColorTarget {
    pub fn label(self) -> &'static str {
        match self {
            ColorTarget::Sky => "НЕБО",
            ColorTarget::Weapon => "ЗБРОЯ",
            ColorTarget::Hands => "РУКИ",
            ColorTarget::Crosshair => "ПРИЦІЛ",
            ColorTarget::ProfileBg => "ПРОФІЛЬ",
        }
    }
}

pub struct SettingsPlugin;

impl Plugin for SettingsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameSettings>()
            .init_resource::<LogoPickerState>()
            .init_resource::<MenuLogoState>()
            .add_systems(
                Update,
                (
                    apply_camera_settings,
                    apply_sound_settings,
                    apply_sky_and_fog,
                    poll_logo_picker,
                ),
            );
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AspectRatioMode {
    #[default]
    Native,
    Ratio16x9,
    Ratio16x10,
    Ratio4x3,
}

impl AspectRatioMode {
    pub fn aspect_ratio(self) -> f32 {
        match self {
            AspectRatioMode::Native | AspectRatioMode::Ratio16x9 => 16.0 / 9.0,
            AspectRatioMode::Ratio16x10 => 16.0 / 10.0,
            AspectRatioMode::Ratio4x3 => 4.0 / 3.0,
        }
    }

    pub fn sub_view_size(self) -> Option<UVec2> {
        match self {
            AspectRatioMode::Native => None,
            AspectRatioMode::Ratio16x9 => Some(UVec2::new(1600, 900)),
            AspectRatioMode::Ratio16x10 => Some(UVec2::new(1600, 1000)),
            AspectRatioMode::Ratio4x3 => Some(UVec2::new(1200, 900)),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            AspectRatioMode::Native => "ВИМК",
            AspectRatioMode::Ratio16x9 => "16:9",
            AspectRatioMode::Ratio16x10 => "16:10",
            AspectRatioMode::Ratio4x3 => "4:3",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum SkyPreset {
    #[default]
    Day,
    Sunset,
    Night,
    Acid,
    Blood,
    Custom,
}

impl SkyPreset {
    pub fn label(self) -> &'static str {
        match self {
            SkyPreset::Day => "ДЕНЬ",
            SkyPreset::Sunset => "ЗАХІД",
            SkyPreset::Night => "НІЧ",
            SkyPreset::Acid => "КИСЛОТА",
            SkyPreset::Blood => "ЧЕРВОНЕ",
            SkyPreset::Custom => "СВІЙ",
        }
    }

    pub fn default_rgb(self) -> [f32; 3] {
        match self {
            SkyPreset::Day => [0.58, 0.76, 0.92],
            SkyPreset::Sunset => [0.92, 0.45, 0.25],
            SkyPreset::Night => [0.05, 0.08, 0.16],
            SkyPreset::Acid => [0.32, 0.96, 0.22],
            SkyPreset::Blood => [0.58, 0.06, 0.08],
            SkyPreset::Custom => [0.58, 0.76, 0.92],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FogMode {
    #[default]
    Off,
    Light,
    Heavy,
}

impl FogMode {
    pub fn label(self) -> &'static str {
        match self {
            FogMode::Off => "ВИМК",
            FogMode::Light => "ЛЕГКИЙ",
            FogMode::Heavy => "ГУСТИЙ",
        }
    }

    pub fn next(self) -> Self {
        match self {
            FogMode::Off => FogMode::Light,
            FogMode::Light => FogMode::Heavy,
            FogMode::Heavy => FogMode::Off,
        }
    }
}

#[derive(Resource)]
pub struct GameSettings {
    pub aspect_ratio: AspectRatioMode,
    /// Вертикальний FOV у градусах (62° ≈ 94° горизонтальний на 16:9 — без сильного fisheye)
    pub fov_degrees: f32,
    /// Покачування камери/зброї при ходьбі (вимкнено за замовчуванням)
    pub camera_bob: bool,
    /// Множник чутливості миші
    pub sensitivity: f32,
    /// Загальний звук (музика + постріли + хіти)
    pub sound_enabled: bool,
    /// Загальна гучність гри (0.0..=1.0, застосовується з перцептивною кривою v^2)
    pub master_volume: f32,
    /// Окрема гучність музики в меню (0.0..=1.0, множиться на загальну)
    pub music_volume: f32,
    /// Auto-Bhop: тримати Space для безперервних стрибків зі збереженням швидкості
    pub auto_bhop: bool,

    // Кастомізація HUD і Nametags
    pub hud_show_fps: bool,
    pub hud_show_dummy: bool,
    pub hud_show_ammo: bool,
    pub hud_show_hints: bool,
    pub hud_show_crosshair: bool,
    /// Статичний приціл (не розширюється від руху, стрибків і віддачі)
    pub crosshair_static: bool,
    pub show_nametags: bool,
    /// Нормалізовані позиції (0.0..1.0) кожного перетягуваного блоку HUD
    pub hud_positions: [[f32; 2]; HudBlock::COUNT],

    // Зимовий режим (падаючий сніг + засніжені карти)
    pub snow_enabled: bool,

    // Кастомізація неба, зброї, рук, прицілу та туману
    pub sky_preset: SkyPreset,
    pub sky_rgb: [f32; 3],
    /// None = рідні кольори кожної зброї, Some(rgb) = кастомний колір/скін на всі стволи
    pub weapon_skin_rgb: Option<[f32; 3]>,
    pub hands_rgb: [f32; 3],
    pub crosshair_rgb: [f32; 3],
    pub profile_bg_rgb: [f32; 3],
    pub fog_mode: FogMode,
}

impl Default for GameSettings {
    fn default() -> Self {
        Self {
            aspect_ratio: AspectRatioMode::Native,
            fov_degrees: 62.0,
            camera_bob: false,
            sensitivity: 1.0,
            sound_enabled: true,
            master_volume: DEFAULT_MASTER_VOLUME,
            music_volume: DEFAULT_MUSIC_VOLUME,
            auto_bhop: true,
            hud_show_fps: true,
            hud_show_dummy: true,
            hud_show_ammo: true,
            hud_show_hints: true,
            hud_show_crosshair: true,
            crosshair_static: false,
            show_nametags: true,
            hud_positions: HudBlock::all_default_positions(),
            snow_enabled: false,
            sky_preset: SkyPreset::Day,
            sky_rgb: SkyPreset::Day.default_rgb(),
            weapon_skin_rgb: None,
            hands_rgb: DEFAULT_HANDS_RGB,
            crosshair_rgb: DEFAULT_CROSSHAIR_RGB,
            profile_bg_rgb: DEFAULT_PROFILE_BG_RGB,
            fog_mode: FogMode::Off,
        }
    }
}

impl GameSettings {
    pub fn adjust_fov(&mut self, delta: f32) {
        self.fov_degrees = (self.fov_degrees + delta).clamp(FOV_MIN, FOV_MAX);
    }

    pub fn adjust_sensitivity(&mut self, delta: f32) {
        let raw = (self.sensitivity + delta).clamp(SENS_MIN, SENS_MAX);
        self.sensitivity = (raw * 10.0).round() / 10.0;
    }

    pub fn set_master_volume(&mut self, value: f32) {
        let clamped = value.clamp(0.0, 1.0);
        self.master_volume = (clamped * 100.0).round() / 100.0;
    }

    pub fn adjust_master_volume(&mut self, delta: f32) {
        self.set_master_volume(self.master_volume + delta);
    }

    pub fn set_music_volume(&mut self, value: f32) {
        let clamped = value.clamp(0.0, 1.0);
        self.music_volume = (clamped * 100.0).round() / 100.0;
    }

    pub fn adjust_music_volume(&mut self, delta: f32) {
        self.set_music_volume(self.music_volume + delta);
    }

    /// Фінальна амплітуда для SFX (квадратична крива робить низькі відсотки справді тихими)
    pub fn effective_sfx_gain(&self) -> f32 {
        if !self.sound_enabled {
            return 0.0;
        }
        self.master_volume * self.master_volume
    }

    /// Відносна амплітуда музики (множиться на GlobalVolume при спавні)
    pub fn music_relative_gain(&self) -> f32 {
        self.music_volume * self.music_volume
    }

    /// Фінальна амплітуда для вже граючого треку музики в меню
    pub fn effective_music_gain(&self) -> f32 {
        self.effective_sfx_gain() * self.music_relative_gain()
    }

    pub fn apply_sky_preset(&mut self, preset: SkyPreset) {
        self.sky_preset = preset;
        if preset != SkyPreset::Custom {
            self.sky_rgb = preset.default_rgb();
        }
    }

    pub fn rgb_for(&self, target: ColorTarget) -> [f32; 3] {
        match target {
            ColorTarget::Sky => self.sky_rgb,
            ColorTarget::Weapon => self.weapon_skin_rgb.unwrap_or(DEFAULT_WEAPON_PREVIEW_RGB),
            ColorTarget::Hands => self.hands_rgb,
            ColorTarget::Crosshair => self.crosshair_rgb,
            ColorTarget::ProfileBg => self.profile_bg_rgb,
        }
    }

    pub fn set_rgb_for(&mut self, target: ColorTarget, rgb: [f32; 3]) {
        let clamped = [
            rgb[0].clamp(0.0, 1.0),
            rgb[1].clamp(0.0, 1.0),
            rgb[2].clamp(0.0, 1.0),
        ];
        match target {
            ColorTarget::Sky => {
                self.sky_rgb = clamped;
                self.sky_preset = SkyPreset::Custom;
            }
            ColorTarget::Weapon => self.weapon_skin_rgb = Some(clamped),
            ColorTarget::Hands => self.hands_rgb = clamped,
            ColorTarget::Crosshair => self.crosshair_rgb = clamped,
            ColorTarget::ProfileBg => self.profile_bg_rgb = clamped,
        }
    }

    pub fn set_channel_for(&mut self, target: ColorTarget, channel: usize, value: f32) {
        if channel < 3 {
            let mut rgb = self.rgb_for(target);
            rgb[channel] = value.clamp(0.0, 1.0);
            self.set_rgb_for(target, rgb);
        }
    }

    pub fn reset_color_for(&mut self, target: ColorTarget) {
        match target {
            ColorTarget::Sky => self.apply_sky_preset(SkyPreset::Day),
            ColorTarget::Weapon => self.weapon_skin_rgb = None,
            ColorTarget::Hands => self.hands_rgb = DEFAULT_HANDS_RGB,
            ColorTarget::Crosshair => self.crosshair_rgb = DEFAULT_CROSSHAIR_RGB,
            ColorTarget::ProfileBg => self.profile_bg_rgb = DEFAULT_PROFILE_BG_RGB,
        }
    }

    pub fn set_minimal_hud(&mut self) {
        self.hud_show_fps = false;
        self.hud_show_dummy = false;
        self.hud_show_ammo = false;
        self.hud_show_hints = false;
        self.hud_show_crosshair = true;
    }

    pub fn set_full_hud(&mut self) {
        self.hud_show_fps = true;
        self.hud_show_dummy = true;
        self.hud_show_ammo = true;
        self.hud_show_hints = true;
        self.hud_show_crosshair = true;
    }

    pub fn hud_pos(&self, block: HudBlock) -> [f32; 2] {
        self.hud_positions[block.index()]
    }

    pub fn set_hud_pos(&mut self, block: HudBlock, pos: [f32; 2]) {
        self.hud_positions[block.index()] = [pos[0].clamp(0.0, 0.94), pos[1].clamp(0.0, 0.94)];
    }

    pub fn reset_hud_positions(&mut self) {
        self.hud_positions = HudBlock::all_default_positions();
    }
}

#[derive(Resource)]
pub struct MenuLogoState {
    pub handle: Handle<Image>,
    pub default_handle: Handle<Image>,
    pub file_label: String,
    pub custom_path: Option<PathBuf>,
    pub status_msg: String,
}

#[derive(Resource, Default)]
pub struct LogoPickerState {
    receiver: Option<Mutex<Receiver<Option<PathBuf>>>>,
}

impl LogoPickerState {
    pub fn is_busy(&self) -> bool {
        self.receiver.is_some()
    }

    /// Відкриває рідний діалог вибору файлу Linux у фоновому потоці (не фризить гру).
    pub fn open_dialog(&mut self) {
        if self.receiver.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(Mutex::new(rx));

        std::thread::spawn(move || {
            let picked = pick_image_file_linux();
            let _ = tx.send(picked);
        });
    }
}

fn pick_image_file_linux() -> Option<PathBuf> {
    // 1. Спробуємо zenity (встановлений на CachyOS)
    if let Ok(output) = Command::new("zenity")
        .args([
            "--file-selection",
            "--title=Обери картинку для меню Govno-Strike 2",
            "--file-filter=Картинки (PNG, JPG, WEBP) | *.png *.jpg *.jpeg *.webp *.PNG *.JPG *.JPEG *.WEBP",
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

    // 2. Fallback на kdialog (KDE)
    if let Ok(output) = Command::new("kdialog")
        .args([
            "--getopenfilename",
            ".",
            "*.png *.jpg *.jpeg *.webp|Images",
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

impl FromWorld for MenuLogoState {
    fn from_world(world: &mut World) -> Self {
        let default_handle: Handle<Image> = world.resource::<AssetServer>().load("logo.png");
        Self {
            handle: default_handle.clone(),
            default_handle,
            file_label: "resources/logo.png".into(),
            custom_path: None,
            status_msg: String::new(),
        }
    }
}

fn poll_logo_picker(
    mut picker: ResMut<LogoPickerState>,
    mut logo_state: ResMut<MenuLogoState>,
    mut images: ResMut<Assets<Image>>,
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

    match load_custom_image(&path) {
        Ok(image) => {
            let handle = images.add(image);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            logo_state.handle = handle;
            logo_state.file_label = name;
            logo_state.custom_path = Some(path);
            logo_state.status_msg = "Картинку оновлено!".into();
        }
        Err(err) => {
            logo_state.status_msg = format!("Помилка: {}", err);
        }
    }
}

pub fn load_custom_image(path: &Path) -> Result<Image, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("не вдалося прочитати файл ({})", e))?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .ok_or_else(|| "файл без розширення (.png/.jpg/.webp)".to_string())?;

    Image::from_buffer(
        &bytes,
        ImageType::Extension(ext.as_str()),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::Default,
        RenderAssetUsages::RENDER_WORLD,
    )
    .map_err(|e| format!("непідтримуваний формат або битий файл ({:?})", e))
}

/// Застосовує вибраний FOV, AWP-зум та розтягнення екрана (4:3 / 16:10 / 16:9).
fn apply_camera_settings(
    settings: Res<GameSettings>,
    weapon: Res<WeaponState>,
    mut cam_q: Query<(&mut Camera, &mut Projection), With<PlayerCamera>>,
) {
    let Ok((mut camera, mut projection)) = cam_q.get_single_mut() else {
        return;
    };

    if !settings.is_changed() && !weapon.is_changed() && !camera.is_added() {
        return;
    }

    if let Projection::Perspective(ref mut persp) = *projection {
        persp.fov = (settings.fov_degrees * weapon.scope_fov_multiplier()).to_radians();
    }

    camera.sub_camera_view = settings.aspect_ratio.sub_view_size().map(|size| SubCameraView {
        full_size: size,
        offset: Vec2::ZERO,
        size,
    });
}

fn apply_sound_settings(
    settings: Res<GameSettings>,
    mut global_volume: ResMut<GlobalVolume>,
    added_sinks: Query<Entity, Added<AudioSink>>,
    sinks: Query<(&AudioSink, Option<&MenuMusic>)>,
) {
    if !settings.is_changed() && added_sinks.is_empty() {
        return;
    }

    let sfx_gain = settings.effective_sfx_gain();
    let music_gain = settings.effective_music_gain();

    global_volume.volume = Volume::new(sfx_gain);

    for (sink, is_music) in &sinks {
        let vol = if is_music.is_some() {
            music_gain
        } else {
            sfx_gain
        };
        sink.set_volume(vol);
    }
}

fn apply_sky_and_fog(
    mut commands: Commands,
    settings: Res<GameSettings>,
    mut clear_color: ResMut<ClearColor>,
    mut ambient: ResMut<AmbientLight>,
    mut sun_q: Query<(&mut DirectionalLight, &mut Transform)>,
    cam_q: Query<Entity, With<PlayerCamera>>,
) {
    if !settings.is_changed() {
        return;
    }

    // У режимі Snow стандартне денне небо стає зимовим світло-сіро-блакитним
    let [r, g, b] = if settings.snow_enabled && settings.sky_preset == SkyPreset::Day {
        [0.74, 0.82, 0.90]
    } else {
        settings.sky_rgb
    };
    let sky_color = Color::srgb(r, g, b);
    clear_color.0 = sky_color;

    // Підлаштовуємо освітлення карти під вибране небо
    let luma = (0.299 * r + 0.587 * g + 0.114 * b).clamp(0.05, 1.0);
    let (sun_color, sun_lux, amb_bright, sun_pos) = match settings.sky_preset {
        SkyPreset::Day => (
            Color::WHITE,
            14_000.0,
            420.0,
            Vec3::new(18.0, 32.0, 14.0),
        ),
        SkyPreset::Sunset => (
            Color::srgb(1.0, 0.68, 0.42),
            10_500.0,
            320.0,
            Vec3::new(-28.0, 9.0, -18.0),
        ),
        SkyPreset::Night => (
            Color::srgb(0.55, 0.70, 1.0),
            2_600.0,
            150.0,
            Vec3::new(-14.0, 26.0, 18.0),
        ),
        SkyPreset::Acid => (
            Color::srgb(0.65, 1.0, 0.55),
            13_000.0,
            460.0,
            Vec3::new(12.0, 30.0, -10.0),
        ),
        SkyPreset::Blood => (
            Color::srgb(1.0, 0.35, 0.30),
            8_000.0,
            240.0,
            Vec3::new(20.0, 14.0, -16.0),
        ),
        SkyPreset::Custom => (
            Color::srgb(0.55 + r * 0.45, 0.55 + g * 0.45, 0.55 + b * 0.45),
            3_000.0 + luma * 12_000.0,
            160.0 + luma * 320.0,
            Vec3::new(18.0, 32.0, 14.0),
        ),
    };

    ambient.color = Color::srgb(0.45 + r * 0.55, 0.45 + g * 0.55, 0.45 + b * 0.55);
    ambient.brightness = amb_bright;

    if let Ok((mut sun, mut sun_tf)) = sun_q.get_single_mut() {
        sun.color = sun_color;
        sun.illuminance = sun_lux;
        *sun_tf = Transform::from_translation(sun_pos).looking_at(Vec3::ZERO, Vec3::Y);
    }

    // Туман (DistanceFog) на камері (у режимі Snow додаємо легку зимову димку, якщо туман вимкнено)
    if let Ok(cam_entity) = cam_q.get_single() {
        match settings.fog_mode {
            FogMode::Off if settings.snow_enabled => {
                commands.entity(cam_entity).insert(DistanceFog {
                    color: sky_color,
                    falloff: FogFalloff::Linear {
                        start: 22.0,
                        end: 72.0,
                    },
                    ..default()
                });
            }
            FogMode::Off => {
                commands.entity(cam_entity).remove::<DistanceFog>();
            }
            FogMode::Light => {
                commands.entity(cam_entity).insert(DistanceFog {
                    color: sky_color,
                    falloff: FogFalloff::Linear {
                        start: 14.0,
                        end: 58.0,
                    },
                    ..default()
                });
            }
            FogMode::Heavy => {
                commands.entity(cam_entity).insert(DistanceFog {
                    color: sky_color,
                    falloff: FogFalloff::Linear {
                        start: 4.0,
                        end: 24.0,
                    },
                    ..default()
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::camera::CameraProjection;

    #[test]
    fn stretched_4x3_widens_horizontal_projection() {
        let persp = PerspectiveProjection {
            fov: 62.0_f32.to_radians(),
            aspect_ratio: 16.0 / 9.0,
            near: 0.03,
            far: 300.0,
        };
        let sv_16x9 = SubCameraView {
            full_size: AspectRatioMode::Ratio16x9.sub_view_size().unwrap(),
            offset: Vec2::ZERO,
            size: AspectRatioMode::Ratio16x9.sub_view_size().unwrap(),
        };
        let sv_4x3 = SubCameraView {
            full_size: AspectRatioMode::Ratio4x3.sub_view_size().unwrap(),
            offset: Vec2::ZERO,
            size: AspectRatioMode::Ratio4x3.sub_view_size().unwrap(),
        };
        assert!(AspectRatioMode::Native.sub_view_size().is_none());

        let x_scale_16x9 = persp.get_clip_from_view_for_sub(&sv_16x9).x_axis.x;
        let x_scale_4x3 = persp.get_clip_from_view_for_sub(&sv_4x3).x_axis.x;
        let ratio = x_scale_4x3 / x_scale_16x9;
        assert!((ratio - (4.0 / 3.0)).abs() < 1e-4);
    }

    #[test]
    fn settings_clamping_and_sky_rgb_work() {
        let mut s = GameSettings::default();
        assert!(!s.camera_bob);
        s.adjust_fov(-100.0);
        assert_eq!(s.fov_degrees, FOV_MIN);
        s.adjust_fov(200.0);
        assert_eq!(s.fov_degrees, FOV_MAX);
        s.adjust_sensitivity(-10.0);
        assert_eq!(s.sensitivity, SENS_MIN);
        s.adjust_sensitivity(10.0);
        assert_eq!(s.sensitivity, SENS_MAX);

        s.apply_sky_preset(SkyPreset::Night);
        assert_eq!(s.sky_preset, SkyPreset::Night);
        s.set_channel_for(ColorTarget::Sky, 0, 0.75);
        assert_eq!(s.sky_preset, SkyPreset::Custom);
        assert!((s.sky_rgb[0] - 0.75).abs() < 1e-4);

        s.set_rgb_for(ColorTarget::Weapon, [1.0, 0.8, 0.1]);
        assert_eq!(s.weapon_skin_rgb, Some([1.0, 0.8, 0.1]));
        s.reset_color_for(ColorTarget::Weapon);
        assert_eq!(s.weapon_skin_rgb, None);

        s.set_rgb_for(ColorTarget::Hands, [0.2, 0.9, 0.3]);
        assert_eq!(s.rgb_for(ColorTarget::Hands), [0.2, 0.9, 0.3]);
        s.reset_color_for(ColorTarget::Hands);
        assert_eq!(s.hands_rgb, DEFAULT_HANDS_RGB);

        s.set_minimal_hud();
        assert!(!s.hud_show_fps && !s.hud_show_ammo && s.hud_show_crosshair);
        s.set_full_hud();
        assert!(s.hud_show_fps && s.hud_show_ammo && s.hud_show_hints);

        // Позиції HUD клампляться в межах екрана й коректно скидаються
        s.set_hud_pos(HudBlock::Ammo, [2.5, -0.5]);
        assert_eq!(s.hud_pos(HudBlock::Ammo), [0.94, 0.0]);
        s.reset_hud_positions();
        assert_eq!(s.hud_pos(HudBlock::Ammo), HudBlock::Ammo.default_pos());

        // Гучність клампиться 0..=1 і враховує mute та квадратичну криву
        s.set_master_volume(0.5);
        s.set_music_volume(0.5);
        assert!((s.effective_sfx_gain() - 0.25).abs() < 1e-4);
        assert!((s.effective_music_gain() - 0.0625).abs() < 1e-4);
        s.adjust_master_volume(-2.0);
        assert_eq!(s.master_volume, 0.0);
        s.adjust_master_volume(3.0);
        assert_eq!(s.master_volume, 1.0);
        s.sound_enabled = false;
        assert_eq!(s.effective_sfx_gain(), 0.0);
        assert_eq!(s.effective_music_gain(), 0.0);
        assert!(!s.crosshair_static);
    }

    #[test]
    fn custom_logo_loader_decodes_existing_logo() {
        let p = Path::new("resources/logo.png");
        if p.exists() {
            assert!(load_custom_image(p).is_ok());
        }
    }
}
