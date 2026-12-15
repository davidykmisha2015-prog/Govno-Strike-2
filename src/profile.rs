use crate::menu::GameState;
use crate::settings::{load_custom_image, GameSettings};
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::sync::Mutex;

pub const MAX_NICKNAME_CHARS: usize = 24;
pub const MAX_BIO_CHARS: usize = 120;
pub const PROFILE_FILE_PATH: &str = "configs/profile.json";

pub struct ProfilePlugin;

impl Plugin for ProfilePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProfileData>()
            .init_resource::<ProfilePickerState>()
            .add_systems(Startup, load_saved_profile)
            .add_systems(
                Update,
                (poll_profile_picker, handle_profile_text_input)
                    .run_if(in_state(GameState::MainMenu)),
            )
            .add_systems(Update, autosave_profile_on_change);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ProfileEditField {
    #[default]
    None,
    Nickname,
    Bio,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProfileImageSlot {
    Avatar,
    Showcase,
    Background,
}

#[derive(Resource)]
pub struct ProfileData {
    pub nickname: String,
    pub bio: String,
    pub editing: ProfileEditField,
    pub avatar: Handle<Image>,
    pub default_avatar: Handle<Image>,
    pub avatar_label: String,
    pub avatar_path: Option<PathBuf>,
    pub showcase: Option<Handle<Image>>,
    pub showcase_label: String,
    pub showcase_path: Option<PathBuf>,
    pub background_image: Option<Handle<Image>>,
    pub background_label: String,
    pub background_path: Option<PathBuf>,
    pub status_msg: String,
}

impl FromWorld for ProfileData {
    fn from_world(world: &mut World) -> Self {
        let default_avatar: Handle<Image> =
            world.resource::<AssetServer>().load("default_avatar.jpg");
        Self {
            nickname: "Хвх-хашник".into(),
            bio: "Я їм бургери".into(),
            editing: ProfileEditField::None,
            avatar: default_avatar.clone(),
            default_avatar,
            avatar_label: "resources/default_avatar.jpg".into(),
            avatar_path: None,
            showcase: None,
            showcase_label: "не вибрано".into(),
            showcase_path: None,
            background_image: None,
            background_label: "колір".into(),
            background_path: None,
            status_msg: String::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
struct SavedProfile {
    nickname: String,
    bio: String,
    avatar_path: Option<String>,
    showcase_path: Option<String>,
    background_path: Option<String>,
    bg_rgb: [f32; 3],
}

impl SavedProfile {
    fn capture(profile: &ProfileData, settings: &GameSettings) -> Self {
        Self {
            nickname: profile.nickname.clone(),
            bio: profile.bio.clone(),
            avatar_path: profile
                .avatar_path
                .as_ref()
                .map(|p| p.to_string_lossy().to_string()),
            showcase_path: profile
                .showcase_path
                .as_ref()
                .map(|p| p.to_string_lossy().to_string()),
            background_path: profile
                .background_path
                .as_ref()
                .map(|p| p.to_string_lossy().to_string()),
            bg_rgb: settings.profile_bg_rgb,
        }
    }
}

fn load_saved_profile(
    mut profile: ResMut<ProfileData>,
    mut settings: ResMut<GameSettings>,
    mut images: ResMut<Assets<Image>>,
) {
    let path = Path::new(PROFILE_FILE_PATH);
    if !path.exists() {
        return;
    }
    let Ok(raw) = std::fs::read_to_string(path) else {
        return;
    };
    let Ok(saved) = serde_json::from_str::<SavedProfile>(&raw) else {
        warn!("Ignoring malformed {}", PROFILE_FILE_PATH);
        return;
    };

    let nick: String = saved.nickname.chars().take(MAX_NICKNAME_CHARS).collect();
    if !nick.trim().is_empty() {
        profile.nickname = nick;
    }
    profile.bio = saved.bio.chars().take(MAX_BIO_CHARS).collect();
    settings.profile_bg_rgb = [
        saved.bg_rgb[0].clamp(0.0, 1.0),
        saved.bg_rgb[1].clamp(0.0, 1.0),
        saved.bg_rgb[2].clamp(0.0, 1.0),
    ];

    if let Some(p_str) = saved.avatar_path {
        let p = PathBuf::from(&p_str);
        if let Ok(img) = load_custom_image(&p) {
            profile.avatar = images.add(img);
            profile.avatar_label = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or(p_str);
            profile.avatar_path = Some(p);
        }
    }
    if let Some(p_str) = saved.showcase_path {
        let p = PathBuf::from(&p_str);
        if let Ok(img) = load_custom_image(&p) {
            profile.showcase = Some(images.add(img));
            profile.showcase_label = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or(p_str);
            profile.showcase_path = Some(p);
        }
    }
    if let Some(p_str) = saved.background_path {
        let p = PathBuf::from(&p_str);
        if let Ok(img) = load_custom_image(&p) {
            profile.background_image = Some(images.add(img));
            profile.background_label = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or(p_str);
            profile.background_path = Some(p);
        }
    }
}

fn autosave_profile_on_change(
    profile: Res<ProfileData>,
    settings: Res<GameSettings>,
    mut last_saved: Local<Option<SavedProfile>>,
) {
    if profile.editing != ProfileEditField::None {
        return;
    }
    if !profile.is_changed() && !settings.is_changed() {
        return;
    }

    let snapshot = SavedProfile::capture(&profile, &settings);
    if last_saved.as_ref() == Some(&snapshot) {
        return;
    }
    let is_first = last_saved.is_none();
    *last_saved = Some(snapshot.clone());

    // На першому кадрі після завантаження не перезаписуємо диск без реальних змін
    if is_first && Path::new(PROFILE_FILE_PATH).exists() {
        return;
    }

    let path = Path::new(PROFILE_FILE_PATH);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&snapshot) {
        if let Err(err) = std::fs::write(path, json) {
            warn!("Failed to autosave profile: {}", err);
        }
    }
}

impl ProfileData {
    pub fn push_text(&mut self, text: &str) {
        match self.editing {
            ProfileEditField::None => {}
            ProfileEditField::Nickname => {
                append_limited(&mut self.nickname, text, MAX_NICKNAME_CHARS);
            }
            ProfileEditField::Bio => {
                append_limited(&mut self.bio, text, MAX_BIO_CHARS);
            }
        }
    }

    pub fn backspace(&mut self) {
        match self.editing {
            ProfileEditField::None => {}
            ProfileEditField::Nickname => {
                self.nickname.pop();
            }
            ProfileEditField::Bio => {
                self.bio.pop();
            }
        }
    }
}

fn append_limited(target: &mut String, incoming: &str, max_chars: usize) {
    let mut count = target.chars().count();
    for ch in incoming.chars() {
        if ch.is_control() {
            continue;
        }
        if count >= max_chars {
            break;
        }
        target.push(ch);
        count += 1;
    }
}

#[derive(Resource, Default)]
pub struct ProfilePickerState {
    receiver: Option<Mutex<Receiver<(ProfileImageSlot, Option<PathBuf>)>>>,
}

impl ProfilePickerState {
    pub fn is_busy(&self) -> bool {
        self.receiver.is_some()
    }

    pub fn open_dialog(&mut self, slot: ProfileImageSlot) {
        if self.receiver.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.receiver = Some(Mutex::new(rx));

        let title = match slot {
            ProfileImageSlot::Avatar => "Обери аватарку для профілю",
            ProfileImageSlot::Showcase => "Обери картинку в профіль",
            ProfileImageSlot::Background => "Обери фон для профілю",
        };

        std::thread::spawn(move || {
            let picked = pick_profile_image_linux(title);
            let _ = tx.send((slot, picked));
        });
    }
}

fn pick_profile_image_linux(title: &str) -> Option<PathBuf> {
    if let Ok(output) = Command::new("zenity")
        .args([
            "--file-selection",
            &format!("--title={}", title),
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

fn poll_profile_picker(
    mut picker: ResMut<ProfilePickerState>,
    mut profile: ResMut<ProfileData>,
    mut images: ResMut<Assets<Image>>,
) {
    let mut disconnected = false;
    let result = if let Some(ref rx_mutex) = picker.receiver {
        if let Ok(rx) = rx_mutex.lock() {
            match rx.try_recv() {
                Ok(val) => Some(val),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    disconnected = true;
                    None
                }
            }
        } else {
            None
        }
    } else {
        return;
    };

    if disconnected {
        picker.receiver = None;
        return;
    }

    let Some((slot, picked_opt)) = result else {
        return;
    };
    picker.receiver = None;

    let Some(path) = picked_opt else {
        profile.status_msg.clear();
        return;
    };

    match load_custom_image(&path) {
        Ok(image) => {
            let handle = images.add(image);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| path.display().to_string());
            match slot {
                ProfileImageSlot::Avatar => {
                    profile.avatar = handle;
                    profile.avatar_label = name;
                    profile.avatar_path = Some(path);
                    profile.status_msg = "Аватарку оновлено та збережено!".into();
                }
                ProfileImageSlot::Showcase => {
                    profile.showcase = Some(handle);
                    profile.showcase_label = name;
                    profile.showcase_path = Some(path);
                    profile.status_msg = "Картинку вліплено та збережено!".into();
                }
                ProfileImageSlot::Background => {
                    profile.background_image = Some(handle);
                    profile.background_label = name;
                    profile.background_path = Some(path);
                    profile.status_msg = "Фон профілю оновлено та збережено!".into();
                }
            }
        }
        Err(err) => {
            profile.status_msg = format!("Помилка: {}", err);
        }
    }
}

fn handle_profile_text_input(
    mut key_events: EventReader<KeyboardInput>,
    mut profile: ResMut<ProfileData>,
) {
    if profile.editing == ProfileEditField::None {
        key_events.clear();
        return;
    }

    for ev in key_events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        match &ev.logical_key {
            Key::Enter | Key::Escape => {
                profile.editing = ProfileEditField::None;
                if profile.nickname.trim().is_empty() {
                    profile.nickname = "Гравець".into();
                }
                break;
            }
            Key::Backspace => {
                profile.backspace();
            }
            Key::Space => {
                profile.push_text(" ");
            }
            Key::Character(s) => {
                profile.push_text(s.as_str());
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_text_editing_respects_char_limit_and_cyrillic() {
        let mut s = String::new();
        append_limited(&mut s, "Міша_КС2\n\t!", 6);
        assert_eq!(s, "Міша_К");
        s.pop();
        assert_eq!(s, "Міша_");
    }

    #[test]
    fn saved_profile_json_roundtrip() {
        let p = SavedProfile {
            nickname: "Хвх-хашник".into(),
            bio: "Я їм бургери".into(),
            avatar_path: Some("/tmp/ava.png".into()),
            showcase_path: None,
            background_path: Some("/tmp/bg.jpg".into()),
            bg_rgb: [0.16, 0.21, 0.29],
        };
        let raw = serde_json::to_string(&p).expect("serialize");
        let back: SavedProfile = serde_json::from_str(&raw).expect("deserialize");
        assert_eq!(back, p);
    }
}
