#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod buy_menu;
mod config;
mod discord_auth;
mod discord_config;
mod dummy;
mod file_dialog;
mod hud;
mod lobby;
mod map;
mod menu;
mod overlays;
mod player;
mod profile;
mod settings;
mod weapon;

use bevy::asset::AssetPlugin;
use bevy::diagnostic::FrameTimeDiagnosticsPlugin;
use bevy::prelude::*;
use bevy::window::{PresentMode, PrimaryWindow, WindowResolution};
use bevy::winit::WinitWindows;
use std::path::Path;

const GAME_ICON_PNG: &[u8] = include_bytes!("../resources/GameLogo.png");

fn ensure_working_dir_near_exe() {
    if Path::new("resources").is_dir() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("resources").is_dir() {
                let _ = std::env::set_current_dir(dir);
            }
        }
    }
}

fn set_window_icon(
    windows: NonSend<WinitWindows>,
    primary_q: Query<Entity, With<PrimaryWindow>>,
) {
    let Ok(primary_entity) = primary_q.get_single() else {
        return;
    };
    let Some(winit_window) = windows.get_window(primary_entity) else {
        return;
    };
    let Ok(img) = image::load_from_memory_with_format(GAME_ICON_PNG, image::ImageFormat::Png)
    else {
        warn!("Failed to decode embedded GameLogo.png for window icon");
        return;
    };
    let resized = img.resize_exact(128, 128, image::imageops::FilterType::Triangle);
    let rgba = resized.into_rgba8();
    let (w, h) = rgba.dimensions();
    if let Ok(icon) = winit::window::Icon::from_rgba(rgba.into_raw(), w, h) {
        winit_window.set_window_icon(Some(icon));
    }
}

fn main() {
    ensure_working_dir_near_exe();

    App::new()
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: "resources".into(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "Govno-Strike 2 [Prototype]".into(),
                        resolution: WindowResolution::new(1280.0, 720.0),
                        // AutoNoVsync дає мінімальний input lag і максимальний FPS (як у CS2)
                        present_mode: PresentMode::AutoNoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(FrameTimeDiagnosticsPlugin)
        .add_plugins((
            settings::SettingsPlugin,
            lobby::LobbyPlugin,
            profile::ProfilePlugin,
            discord_auth::DiscordAuthPlugin,
            menu::MenuPlugin,
            buy_menu::BuyMenuPlugin,
            audio::AudioAssetsPlugin,
            config::ConfigPlugin,
            map::MapPlugin,
            player::PlayerPlugin,
            dummy::DummyPlugin,
            weapon::WeaponPlugin,
            hud::HudPlugin,
            overlays::OverlaysPlugin,
        ))
        .add_systems(Startup, set_window_icon)
        .run();
}
