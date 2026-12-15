mod audio;
mod buy_menu;
mod config;
mod discord_auth;
mod discord_config;
mod dummy;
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
use bevy::window::{PresentMode, WindowResolution};

fn main() {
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
        .run();
}
