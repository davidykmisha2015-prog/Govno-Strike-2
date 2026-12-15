use crate::menu::GameState;
use crate::settings::load_custom_image;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::prelude::*;
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::sync::Mutex;

pub const MAX_NICKNAME_CHARS: usize = 24;
pub const MAX_BIO_CHARS: usize = 120;

pub struct ProfilePlugin;

impl Plugin for ProfilePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ProfileData>()
            .init_resource::<ProfilePickerState>()
            .add_systems(
                Update,
                (poll_profile_picker, handle_profile_text_input)
                    .run_if(in_state(GameState::MainMenu)),
            );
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
    pub showcase: Option<Handle<Image>>,
    pub showcase_label: String,
    pub background_image: Option<Handle<Image>>,
    pub background_label: String,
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
            showcase: None,
            showcase_label: "не вибрано".into(),
            background_image: None,
            background_label: "колір".into(),
            status_msg: String::new(),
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
                    profile.status_msg = "Аватарку оновлено!".into();
                }
                ProfileImageSlot::Showcase => {
                    profile.showcase = Some(handle);
                    profile.showcase_label = name;
                    profile.status_msg = "Картинку вліплено в профіль!".into();
                }
                ProfileImageSlot::Background => {
                    profile.background_image = Some(handle);
                    profile.background_label = name;
                    profile.status_msg = "Фон профілю оновлено!".into();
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
}
