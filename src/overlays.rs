use crate::dummy::{has_line_of_sight, Dummy, DummyStats, HitboxDebugState};
use crate::lobby::LobbyConfig;
use crate::map::{MapColliders, SelectedMap};
use crate::menu::GameState;
use crate::player::{Player, PlayerCamera};
use crate::profile::ProfileData;
use crate::settings::GameSettings;
use crate::weapon::WeaponState;
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use std::collections::HashSet;

pub struct OverlaysPlugin;

impl Plugin for OverlaysPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<F3DebugState>()
            .add_systems(Startup, (spawn_f3_overlay, spawn_tab_scoreboard))
            .add_systems(OnExit(GameState::Playing), hide_all_overlays_on_exit)
            .add_systems(
                Update,
                (
                    sync_nametag_entities,
                    update_nametags_positions_and_text,
                    toggle_and_update_f3,
                    update_tab_scoreboard,
                )
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

// =========================================================================
// 1. NAMETAG (нік + ава + HP + пінг + FPS над головою манекена)
// =========================================================================

#[derive(Component)]
struct NametagRoot {
    owner: Entity,
}

#[derive(Component)]
struct NametagMetaText {
    owner: Entity,
}

fn sync_nametag_entities(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    dummies_q: Query<(Entity, &Dummy)>,
    existing_tags: Query<(Entity, &NametagRoot)>,
) {
    let mut alive_owners = HashSet::new();
    for (e, _) in &dummies_q {
        alive_owners.insert(e);
    }

    let mut tagged_owners = HashSet::new();
    for (tag_e, tag) in &existing_tags {
        if !alive_owners.contains(&tag.owner) {
            commands.entity(tag_e).despawn_recursive();
        } else {
            tagged_owners.insert(tag.owner);
        }
    }

    let font: Handle<Font> = asset_server.load("font.ttf");
    let dummy_avatar: Handle<Image> = asset_server.load("default_avatar.jpg");
    let accent_color = Color::srgb(1.0, 0.42, 0.34);

    for (owner, dummy) in &dummies_q {
        if tagged_owners.contains(&owner) {
            continue;
        }

        commands
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Px(-500.0),
                    top: Val::Px(-500.0),
                    width: Val::Px(176.0),
                    padding: UiRect::axes(Val::Px(6.0), Val::Px(4.0)),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    border: UiRect::all(Val::Px(1.5)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.78)),
                BorderColor(accent_color),
                Visibility::Hidden,
                GlobalZIndex(20),
                NametagRoot { owner },
            ))
            .with_children(|card| {
                card.spawn((
                    ImageNode::new(dummy_avatar.clone()),
                    Node {
                        width: Val::Px(26.0),
                        height: Val::Px(26.0),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BorderColor(accent_color),
                ));

                card.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(1.0),
                    ..default()
                })
                .with_children(|col| {
                    col.spawn((
                        Text::new(dummy.name.clone()),
                        TextFont {
                            font: font.clone(),
                            font_size: 12.0,
                            ..default()
                        },
                        TextColor(accent_color),
                    ));
                    col.spawn((
                        Text::new(format!("{}HP | 0ms | 999fps", dummy.hp)),
                        TextFont {
                            font: font.clone(),
                            font_size: 10.0,
                            ..default()
                        },
                        TextColor(Color::srgb(0.88, 0.90, 0.94)),
                        NametagMetaText { owner },
                    ));
                });
            });
    }
}

#[allow(clippy::too_many_arguments)]
fn update_nametags_positions_and_text(
    settings: Res<GameSettings>,
    hitboxes: Res<HitboxDebugState>,
    weapon: Res<WeaponState>,
    colliders: Res<MapColliders>,
    cam_q: Query<(&Camera, &GlobalTransform), With<PlayerCamera>>,
    dummies_q: Query<(&Dummy, &GlobalTransform)>,
    mut tag_roots_q: Query<(&NametagRoot, &mut Node, &mut Visibility)>,
    mut tag_texts_q: Query<(&NametagMetaText, &mut Text)>,
) {
    let Ok((camera, cam_global)) = cam_q.get_single() else {
        return;
    };

    let show_any = settings.show_nametags && weapon.scope_level == 0;
    let cam_pos = cam_global.translation();

    for (tag, mut node, mut vis) in &mut tag_roots_q {
        if !show_any {
            *vis = Visibility::Hidden;
            continue;
        }
        let Ok((dummy, dummy_tf)) = dummies_q.get(tag.owner) else {
            *vis = Visibility::Hidden;
            continue;
        };
        if !dummy.alive {
            *vis = Visibility::Hidden;
            continue;
        }

        let head_world = dummy_tf.translation() + Vec3::new(0.0, 2.08, 0.0);
        let eye_check = dummy_tf.translation() + Vec3::new(0.0, 1.55, 0.0);
        let visible_los =
            hitboxes.show_hitboxes || has_line_of_sight(cam_pos, eye_check, &colliders.0);

        if !visible_los {
            *vis = Visibility::Hidden;
            continue;
        }

        if let Ok(vp) = camera.world_to_viewport(cam_global, head_world) {
            node.left = Val::Px(vp.x - 88.0);
            node.top = Val::Px(vp.y - 40.0);
            *vis = Visibility::Visible;
        } else {
            *vis = Visibility::Hidden;
        }
    }

    if !show_any {
        return;
    }

    for (meta, mut text) in &mut tag_texts_q {
        if let Ok((dummy, _)) = dummies_q.get(meta.owner) {
            text.0 = format!("{}HP | 0ms | 999fps", dummy.hp);
        }
    }
}

// =========================================================================
// 2. F3 DEBUG OVERLAY (як у Minecraft)
// =========================================================================

#[derive(Resource, Default)]
struct F3DebugState {
    open: bool,
}

#[derive(Component)]
struct F3Root;

#[derive(Component)]
struct F3LeftText;

#[derive(Component)]
struct F3RightText;

fn spawn_f3_overlay(mut commands: Commands, asset_server: Res<AssetServer>) {
    let font: Handle<Font> = asset_server.load("font.ttf");

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                padding: UiRect::all(Val::Px(12.0)),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::FlexStart,
                ..default()
            },
            Visibility::Hidden,
            GlobalZIndex(60),
            F3Root,
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.62)),
            ))
            .with_children(|left| {
                left.spawn((
                    Text::new(""),
                    TextFont {
                        font: font.clone(),
                        font_size: 13.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.97, 1.0)),
                    F3LeftText,
                ));
            });

            root.spawn((
                Node {
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.62)),
            ))
            .with_children(|right| {
                right.spawn((
                    Text::new(""),
                    TextFont {
                        font,
                        font_size: 13.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.95, 0.97, 1.0)),
                    F3RightText,
                ));
            });
        });
}

#[derive(SystemParam)]
struct F3ReadParams<'w, 's> {
    diagnostics: Res<'w, DiagnosticsStore>,
    settings: Res<'w, GameSettings>,
    selected_map: Res<'w, SelectedMap>,
    lobby: Res<'w, LobbyConfig>,
    stats: Res<'w, DummyStats>,
    weapon: Res<'w, WeaponState>,
    hitboxes: Res<'w, HitboxDebugState>,
    profile: Res<'w, ProfileData>,
    player_q: Query<'w, 's, (&'static Player, &'static Transform)>,
    dummies_q: Query<'w, 's, &'static Dummy>,
}

fn toggle_and_update_f3(
    keys: Res<ButtonInput<KeyCode>>,
    mut f3_state: ResMut<F3DebugState>,
    p: F3ReadParams,
    mut root_q: Query<&mut Visibility, With<F3Root>>,
    mut left_q: Query<&mut Text, (With<F3LeftText>, Without<F3RightText>)>,
    mut right_q: Query<&mut Text, (With<F3RightText>, Without<F3LeftText>)>,
) {
    if keys.just_pressed(KeyCode::F3) {
        f3_state.open = !f3_state.open;
    }

    if let Ok(mut vis) = root_q.get_single_mut() {
        *vis = if f3_state.open {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }

    if !f3_state.open {
        return;
    }

    let fps = p
        .diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed())
        .unwrap_or(0.0);
    let frame_ms = if fps > 0.1 { 1000.0 / fps } else { 0.0 };

    let (pos, vel_u, vel_m, grounded, crouch, yaw_deg, pitch_deg) =
        if let Ok((pl, tf)) = p.player_q.get_single() {
            (
                tf.translation,
                pl.cs_velocity(),
                pl.horizontal_speed,
                pl.grounded,
                pl.crouching,
                pl.yaw.to_degrees().rem_euclid(360.0),
                pl.pitch.to_degrees(),
            )
        } else {
            (Vec3::ZERO, 0.0, 0.0, true, false, 0.0, 0.0)
        };

    let facing = facing_direction_name(yaw_deg);
    let active_w = p.weapon.active();
    let spec = active_w.kind.spec();

    if let Ok(mut left_text) = left_q.get_single_mut() {
        left_text.0 = format!(
            "Govno-Strike 2 0.1.0 (Rust + Bevy 0.15)\n\
             FPS: {:.0} ({:.2} ms)\n\
             XYZ: {:.2} / {:.2} / {:.2}\n\
             Vel: {:.0} u/s ({:.2} m/s) | Ground: {} | Crouch: {}\n\
             Facing: {} (Yaw: {:.1}° / Pitch: {:.1}°)\n\
             Map: {} | Mode: Sandbox | Grav: {:.0}%\n\
             Weapon: {} [{}] {}/{} | Hitboxes: {}",
            fps,
            frame_ms,
            pos.x,
            pos.y,
            pos.z,
            vel_u,
            vel_m,
            grounded,
            crouch,
            facing,
            yaw_deg,
            pitch_deg,
            p.selected_map.current.label(),
            p.lobby.gravity_multiplier() * 100.0,
            spec.name,
            p.weapon.status_tag(),
            active_w.ammo,
            spec.mag_size,
            if p.hitboxes.show_hitboxes { "ON" } else { "OFF" },
        );
    }

    let dummy_status = p
        .dummies_q
        .get_single()
        .map(|d| {
            if d.alive {
                format!("{} HP", d.hp)
            } else {
                format!("Respawn {:.1}s", d.respawn_timer.max(0.0))
            }
        })
        .unwrap_or_else(|_| "N/A".into());

    if let Ok(mut right_text) = right_q.get_single_mut() {
        let mods = p.lobby.active_modifiers_summary();
        let mods_str = if mods.is_empty() { "None" } else { &mods };
        right_text.0 = format!(
            "Profile: {}\n\
             Aspect: {} | FOV: {:.0}° | Sens: {:.1}\n\
             Auto-Bhop: {} | Bob: {} | Fog: {} | Snow: {}\n\
             Nametags: {} | Sound: {}\n\
             Sandbox Kills: {} | Dummy: {}\n\
             Modifiers: {}",
            p.profile.nickname,
            p.settings.aspect_ratio.label(),
            p.settings.fov_degrees,
            p.settings.sensitivity,
            if p.settings.auto_bhop { "ON" } else { "OFF" },
            if p.settings.camera_bob { "ON" } else { "OFF" },
            p.settings.fog_mode.label(),
            if p.settings.snow_enabled { "ON" } else { "OFF" },
            if p.settings.show_nametags { "ON" } else { "OFF" },
            if p.settings.sound_enabled {
                format!("{:.0}%", p.settings.master_volume * 100.0)
            } else {
                "OFF".into()
            },
            p.stats.kills,
            dummy_status,
            mods_str,
        );
    }
}

fn facing_direction_name(yaw_deg: f32) -> &'static str {
    let a = yaw_deg.rem_euclid(360.0);
    if !(45.0..315.0).contains(&a) {
        "North (-Z)"
    } else if a < 135.0 {
        "West (-X)"
    } else if a < 225.0 {
        "South (+Z)"
    } else {
        "East (+X)"
    }
}

// =========================================================================
// 3. TAB SCOREBOARD (постійний UI без перестворення щокадру)
// =========================================================================

#[derive(Component)]
struct TabScoreboardRoot;

#[derive(Component)]
struct TabPlayerAvatar;

#[derive(Component, Clone, Copy)]
enum TabField {
    Header,
    PlayerName,
    PlayerKills,
    PlayerFps,
    DummyStatus,
    DummyDeaths,
}

fn spawn_tab_scoreboard(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    profile: Res<ProfileData>,
) {
    let font: Handle<Font> = asset_server.load("font.ttf");
    let dummy_avatar: Handle<Image> = asset_server.load("default_avatar.jpg");
    let player_color = Color::srgb(0.35, 0.78, 1.0);
    let dummy_color = Color::srgb(1.0, 0.45, 0.35);

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            Visibility::Hidden,
            GlobalZIndex(80),
            TabScoreboardRoot,
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(740.0),
                    padding: UiRect::all(Val::Px(18.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(8.0),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.08, 0.09, 0.12, 0.90)),
                BorderColor(Color::srgb(0.35, 0.40, 0.48)),
            ))
            .with_children(|board| {
                board.spawn((
                    Text::new("GOVNO-STRIKE 2  •  Test  •  Sandbox"),
                    TextFont {
                        font: font.clone(),
                        font_size: 20.0,
                        ..default()
                    },
                    TextColor(Color::WHITE),
                    Node {
                        margin: UiRect::bottom(Val::Px(6.0)),
                        ..default()
                    },
                    TabField::Header,
                ));

                // Шапка колонок
                board
                    .spawn((
                        Node {
                            width: Val::Percent(100.0),
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.18, 0.20, 0.25, 0.9)),
                    ))
                    .with_children(|hdr| {
                        let c = Color::srgb(0.75, 0.80, 0.88);
                        spawn_col_text(hdr, "Учасник", &font, 13.0, c, 280.0, None);
                        spawn_col_text(hdr, "Статус", &font, 13.0, c, 120.0, None);
                        spawn_col_text(hdr, "Фраги / Смерті", &font, 13.0, c, 120.0, None);
                        spawn_col_text(hdr, "Пінг", &font, 13.0, c, 85.0, None);
                        spawn_col_text(hdr, "FPS", &font, 13.0, c, 90.0, None);
                    });

                // Рядок гравця
                board
                    .spawn((
                        Node {
                            width: Val::Percent(100.0),
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.16, 0.30, 0.22, 0.88)),
                    ))
                    .with_children(|r| {
                        r.spawn(Node {
                            width: Val::Px(280.0),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|p_cell| {
                            p_cell.spawn((
                                ImageNode::new(profile.avatar.clone()),
                                Node {
                                    width: Val::Px(24.0),
                                    height: Val::Px(24.0),
                                    border: UiRect::all(Val::Px(1.0)),
                                    ..default()
                                },
                                BorderColor(player_color),
                                TabPlayerAvatar,
                            ));
                            p_cell.spawn((
                                Text::new(format!("{} (ТИ)", profile.nickname)),
                                TextFont {
                                    font: font.clone(),
                                    font_size: 14.0,
                                    ..default()
                                },
                                TextColor(Color::srgb(0.95, 1.0, 0.70)),
                                TabField::PlayerName,
                            ));
                        });

                        spawn_col_text(r, "SANDBOX", &font, 14.0, player_color, 120.0, None);
                        spawn_col_text(
                            r,
                            "0 / 0",
                            &font,
                            14.0,
                            Color::WHITE,
                            120.0,
                            Some(TabField::PlayerKills),
                        );
                        spawn_col_text(
                            r,
                            "0 ms",
                            &font,
                            13.0,
                            Color::srgb(0.82, 0.86, 0.92),
                            85.0,
                            None,
                        );
                        spawn_col_text(
                            r,
                            "-- FPS",
                            &font,
                            13.0,
                            Color::srgb(0.55, 0.92, 1.0),
                            90.0,
                            Some(TabField::PlayerFps),
                        );
                    });

                // Рядок манекена
                board
                    .spawn((
                        Node {
                            width: Val::Percent(100.0),
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.12, 0.14, 0.18, 0.78)),
                    ))
                    .with_children(|r| {
                        r.spawn(Node {
                            width: Val::Px(280.0),
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(8.0),
                            ..default()
                        })
                        .with_children(|d_cell| {
                            d_cell.spawn((
                                ImageNode::new(dummy_avatar),
                                Node {
                                    width: Val::Px(24.0),
                                    height: Val::Px(24.0),
                                    border: UiRect::all(Val::Px(1.0)),
                                    ..default()
                                },
                                BorderColor(dummy_color),
                            ));
                            d_cell.spawn((
                                Text::new("DUMMY"),
                                TextFont {
                                    font: font.clone(),
                                    font_size: 14.0,
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));
                        });

                        spawn_col_text(
                            r,
                            "100 HP",
                            &font,
                            14.0,
                            Color::srgb(0.45, 0.95, 0.55),
                            120.0,
                            Some(TabField::DummyStatus),
                        );
                        spawn_col_text(
                            r,
                            "0 / 0",
                            &font,
                            14.0,
                            Color::WHITE,
                            120.0,
                            Some(TabField::DummyDeaths),
                        );
                        spawn_col_text(
                            r,
                            "0 ms",
                            &font,
                            13.0,
                            Color::srgb(0.82, 0.86, 0.92),
                            85.0,
                            None,
                        );
                        spawn_col_text(
                            r,
                            "999 FPS",
                            &font,
                            13.0,
                            Color::srgb(0.55, 0.92, 1.0),
                            90.0,
                            None,
                        );
                    });
            });
        });
}

#[allow(clippy::too_many_arguments)]
fn update_tab_scoreboard(
    keys: Res<ButtonInput<KeyCode>>,
    diagnostics: Res<DiagnosticsStore>,
    selected_map: Res<SelectedMap>,
    stats: Res<DummyStats>,
    profile: Res<ProfileData>,
    dummies_q: Query<&Dummy>,
    mut root_q: Query<&mut Visibility, With<TabScoreboardRoot>>,
    mut avatar_q: Query<&mut ImageNode, With<TabPlayerAvatar>>,
    mut fields_q: Query<(&TabField, &mut Text, &mut TextColor)>,
) {
    let held = keys.pressed(KeyCode::Tab);

    if let Ok(mut vis) = root_q.get_single_mut() {
        *vis = if held {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }

    if !held {
        return;
    }

    if let Ok(mut av) = avatar_q.get_single_mut() {
        av.image = profile.avatar.clone();
    }

    let player_fps = diagnostics
        .get(&FrameTimeDiagnosticsPlugin::FPS)
        .and_then(|d| d.smoothed())
        .unwrap_or(0.0)
        .round() as u32;

    let (dummy_alive, dummy_hp, dummy_deaths) = dummies_q
        .get_single()
        .map(|d| (d.alive, d.hp, d.deaths))
        .unwrap_or((true, stats.hp, stats.kills));

    for (field, mut text, mut color) in &mut fields_q {
        match *field {
            TabField::Header => {
                text.0 = format!(
                    "GOVNO-STRIKE 2  •  {}  •  Sandbox",
                    selected_map.current.label()
                );
            }
            TabField::PlayerName => {
                text.0 = format!("{} (ТИ)", profile.nickname);
            }
            TabField::PlayerKills => {
                text.0 = format!("{} / 0", stats.kills);
            }
            TabField::PlayerFps => {
                text.0 = format!("{} FPS", player_fps);
            }
            TabField::DummyStatus => {
                if dummy_alive {
                    text.0 = format!("{} HP", dummy_hp);
                    color.0 = Color::srgb(0.45, 0.95, 0.55);
                } else {
                    text.0 = "DEAD".into();
                    color.0 = Color::srgb(0.95, 0.30, 0.30);
                }
            }
            TabField::DummyDeaths => {
                text.0 = format!("0 / {}", dummy_deaths);
            }
        }
    }
}

fn spawn_col_text(
    parent: &mut ChildBuilder,
    value: &str,
    font: &Handle<Font>,
    size: f32,
    color: Color,
    width: f32,
    field: Option<TabField>,
) {
    parent
        .spawn(Node {
            width: Val::Px(width),
            ..default()
        })
        .with_children(|c| {
            let mut ec = c.spawn((
                Text::new(value),
                TextFont {
                    font: font.clone(),
                    font_size: size,
                    ..default()
                },
                TextColor(color),
            ));
            if let Some(f) = field {
                ec.insert(f);
            }
        });
}

fn hide_all_overlays_on_exit(
    mut nametag_vis_q: Query<
        &mut Visibility,
        (
            With<NametagRoot>,
            Without<F3Root>,
            Without<TabScoreboardRoot>,
        ),
    >,
    mut f3_vis_q: Query<
        &mut Visibility,
        (
            With<F3Root>,
            Without<NametagRoot>,
            Without<TabScoreboardRoot>,
        ),
    >,
    mut tab_vis_q: Query<
        &mut Visibility,
        (
            With<TabScoreboardRoot>,
            Without<NametagRoot>,
            Without<F3Root>,
        ),
    >,
) {
    for mut vis in &mut nametag_vis_q {
        *vis = Visibility::Hidden;
    }
    if let Ok(mut vis) = f3_vis_q.get_single_mut() {
        *vis = Visibility::Hidden;
    }
    if let Ok(mut vis) = tab_vis_q.get_single_mut() {
        *vis = Visibility::Hidden;
    }
}
