use crate::audio::SoundEffects;
use crate::lobby::LobbyConfig;
use crate::menu::GameState;
use crate::player::CursorLockState;
use crate::weapon::{WeaponKind, WeaponState};
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, PrimaryWindow};

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct BuyMenuSet;

pub struct BuyMenuPlugin;

impl Plugin for BuyMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BuyMenuState>()
            .add_systems(OnExit(GameState::Playing), close_buy_menu_on_exit)
            .add_systems(
                Update,
                (
                    toggle_buy_menu,
                    handle_buy_menu_hotkeys,
                    handle_buy_menu_buttons,
                )
                    .chain()
                    .in_set(BuyMenuSet)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

#[derive(Resource, Default)]
pub struct BuyMenuState {
    pub open: bool,
    pub closed_this_frame: bool,
}

#[derive(Component)]
struct BuyMenuRoot;

#[derive(Component)]
enum BuyAction {
    Buy(WeaponKind),
    Close,
}

const BUY_BTN_NORMAL: Color = Color::srgb(0.22, 0.24, 0.27);
const BUY_BTN_HOVER: Color = Color::srgb(0.30, 0.34, 0.39);
const BUY_BTN_PRESSED: Color = Color::srgb(0.16, 0.48, 0.26);

fn close_buy_menu_on_exit(
    mut commands: Commands,
    mut state: ResMut<BuyMenuState>,
    root_q: Query<Entity, With<BuyMenuRoot>>,
) {
    state.open = false;
    state.closed_this_frame = false;
    for e in &root_q {
        commands.entity(e).despawn_recursive();
    }
}

#[allow(clippy::too_many_arguments)]
fn toggle_buy_menu(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    asset_server: Res<AssetServer>,
    lobby: Res<LobbyConfig>,
    mut buy_state: ResMut<BuyMenuState>,
    mut lock_state: ResMut<CursorLockState>,
    mut weapon: ResMut<WeaponState>,
    mut window_q: Query<&mut Window, With<PrimaryWindow>>,
    root_q: Query<Entity, With<BuyMenuRoot>>,
) {
    buy_state.closed_this_frame = false;

    if keys.just_pressed(KeyCode::KeyB) {
        if buy_state.open {
            close_buy_menu(&mut commands, &mut buy_state, &mut lock_state, &mut window_q, &root_q);
        } else if lobby.weapon_rule.allows_buy_menu() {
            open_buy_menu(
                &mut commands,
                &asset_server,
                &mut buy_state,
                &mut lock_state,
                &mut weapon,
                &mut window_q,
            );
        }
    } else if buy_state.open && keys.just_pressed(KeyCode::Escape) {
        close_buy_menu(&mut commands, &mut buy_state, &mut lock_state, &mut window_q, &root_q);
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_buy_menu_hotkeys(
    mut commands: Commands,
    keys: Res<ButtonInput<KeyCode>>,
    sounds: Res<SoundEffects>,
    mut buy_state: ResMut<BuyMenuState>,
    mut lock_state: ResMut<CursorLockState>,
    mut weapon: ResMut<WeaponState>,
    mut window_q: Query<&mut Window, With<PrimaryWindow>>,
    root_q: Query<Entity, With<BuyMenuRoot>>,
) {
    if !buy_state.open {
        return;
    }

    let picked = if keys.just_pressed(KeyCode::Digit1) {
        Some(WeaponKind::UspS)
    } else if keys.just_pressed(KeyCode::Digit2) {
        Some(WeaponKind::Glock17)
    } else if keys.just_pressed(KeyCode::Digit3) {
        Some(WeaponKind::Ak47)
    } else if keys.just_pressed(KeyCode::Digit4) {
        Some(WeaponKind::Awp)
    } else {
        None
    };

    if let Some(kind) = picked {
        weapon.buy_weapon(kind);
        commands.spawn((
            AudioPlayer::new(sounds.reload.clone()),
            PlaybackSettings::DESPAWN,
        ));
        close_buy_menu(&mut commands, &mut buy_state, &mut lock_state, &mut window_q, &root_q);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn handle_buy_menu_buttons(
    mut commands: Commands,
    sounds: Res<SoundEffects>,
    mut buy_state: ResMut<BuyMenuState>,
    mut lock_state: ResMut<CursorLockState>,
    mut weapon: ResMut<WeaponState>,
    mut window_q: Query<&mut Window, With<PrimaryWindow>>,
    root_q: Query<Entity, With<BuyMenuRoot>>,
    mut interaction_q: Query<
        (&Interaction, &mut BackgroundColor, &BuyAction),
        (Changed<Interaction>, With<Button>),
    >,
) {
    if !buy_state.open {
        return;
    }

    let mut should_close = false;

    for (interaction, mut bg, action) in &mut interaction_q {
        match *interaction {
            Interaction::Pressed => {
                *bg = BackgroundColor(BUY_BTN_PRESSED);
                match *action {
                    BuyAction::Buy(kind) => {
                        weapon.buy_weapon(kind);
                        commands.spawn((
                            AudioPlayer::new(sounds.reload.clone()),
                            PlaybackSettings::DESPAWN,
                        ));
                        should_close = true;
                    }
                    BuyAction::Close => {
                        should_close = true;
                    }
                }
            }
            Interaction::Hovered => *bg = BackgroundColor(BUY_BTN_HOVER),
            Interaction::None => *bg = BackgroundColor(BUY_BTN_NORMAL),
        }
    }

    if should_close {
        close_buy_menu(&mut commands, &mut buy_state, &mut lock_state, &mut window_q, &root_q);
    }
}

fn open_buy_menu(
    commands: &mut Commands,
    asset_server: &AssetServer,
    buy_state: &mut BuyMenuState,
    lock_state: &mut CursorLockState,
    weapon: &mut WeaponState,
    window_q: &mut Query<&mut Window, With<PrimaryWindow>>,
) {
    buy_state.open = true;
    weapon.scope_level = 0;

    if let Ok(mut window) = window_q.get_single_mut() {
        window.cursor_options.grab_mode = CursorGrabMode::None;
        window.cursor_options.visible = true;
    }
    lock_state.locked = false;

    let font: Handle<Font> = asset_server.load("font.ttf");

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
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.50)),
            GlobalZIndex(90),
            BuyMenuRoot,
        ))
        .with_children(|overlay| {
            overlay
                .spawn((
                    Node {
                        width: Val::Px(540.0),
                        padding: UiRect::all(Val::Px(22.0)),
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Stretch,
                        row_gap: Val::Px(12.0),
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.14, 0.15, 0.18, 0.95)),
                    BorderColor(Color::srgb(0.35, 0.38, 0.42)),
                ))
                .with_children(|panel| {
                    panel.spawn((
                        Text::new("ЗАКУПКА ЗБРОЇ  [1-4 або клік]"),
                        TextFont {
                            font: font.clone(),
                            font_size: 24.0,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                        Node {
                            margin: UiRect::bottom(Val::Px(6.0)),
                            ..default()
                        },
                    ));

                    let items = [
                        (
                            "[1] USP-S",
                            "Пістолет • 12 патр. • ПКМ: глушник",
                            WeaponKind::UspS,
                        ),
                        (
                            "[2] Glock-17",
                            "Пістолет • 20 патр. • ПКМ: черга x3",
                            WeaponKind::Glock17,
                        ),
                        (
                            "[3] AK-47",
                            "Автомат • 30 патр. • Ваншот в голову",
                            WeaponKind::Ak47,
                        ),
                        (
                            "[4] AWP",
                            "Снайперка • 5 патр. • ПКМ: зум x1/x2",
                            WeaponKind::Awp,
                        ),
                    ];

                    for (title, desc, kind) in items {
                        panel
                            .spawn((
                                Button,
                                Node {
                                    width: Val::Percent(100.0),
                                    padding: UiRect::axes(Val::Px(16.0), Val::Px(12.0)),
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(3.0),
                                    border: UiRect::all(Val::Px(2.0)),
                                    ..default()
                                },
                                BackgroundColor(BUY_BTN_NORMAL),
                                BorderColor(Color::srgb(0.10, 0.11, 0.13)),
                                BuyAction::Buy(kind),
                            ))
                            .with_children(|btn| {
                                btn.spawn((
                                    Text::new(title),
                                    TextFont {
                                        font: font.clone(),
                                        font_size: 21.0,
                                        ..default()
                                    },
                                    TextColor(Color::WHITE),
                                ));
                                btn.spawn((
                                    Text::new(desc),
                                    TextFont {
                                        font: font.clone(),
                                        font_size: 14.0,
                                        ..default()
                                    },
                                    TextColor(Color::srgb(0.76, 0.80, 0.85)),
                                ));
                            });
                    }

                    panel
                        .spawn((
                            Button,
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Px(40.0),
                                margin: UiRect::top(Val::Px(6.0)),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BackgroundColor(BUY_BTN_NORMAL),
                            BorderColor(Color::srgb(0.10, 0.11, 0.13)),
                            BuyAction::Close,
                        ))
                        .with_children(|btn| {
                            btn.spawn((
                                Text::new("ЗАКРИТИ  [B / ESC]"),
                                TextFont {
                                    font,
                                    font_size: 16.0,
                                    ..default()
                                },
                                TextColor(Color::srgb(0.88, 0.88, 0.90)),
                            ));
                        });
                });
        });
}

fn close_buy_menu(
    commands: &mut Commands,
    buy_state: &mut BuyMenuState,
    lock_state: &mut CursorLockState,
    window_q: &mut Query<&mut Window, With<PrimaryWindow>>,
    root_q: &Query<Entity, With<BuyMenuRoot>>,
) {
    buy_state.open = false;
    buy_state.closed_this_frame = true;

    for e in root_q {
        commands.entity(e).despawn_recursive();
    }

    if let Ok(mut window) = window_q.get_single_mut() {
        window.cursor_options.grab_mode = CursorGrabMode::Locked;
        window.cursor_options.visible = false;
    }
    lock_state.locked = true;
    lock_state.just_locked = true;
}
