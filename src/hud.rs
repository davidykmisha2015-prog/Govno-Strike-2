use crate::buy_menu::BuyMenuState;
use crate::dummy::{DummyStats, HitboxDebugState};
use crate::lobby::LobbyConfig;
use crate::map::{MapId, SelectedMap};
use crate::menu::{GameState, HudEditorReturn};
use crate::player::{CursorLockState, Player};
use crate::settings::{GameSettings, HudBlock};
use crate::weapon::{HitmarkerState, WeaponKind, WeaponSlot, WeaponState};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudDragState>()
            .add_systems(Startup, spawn_hud)
            .add_systems(OnEnter(GameState::Playing), show_hud)
            .add_systems(OnEnter(GameState::MainMenu), hide_hud)
            .add_systems(OnEnter(GameState::Paused), hide_hud)
            .add_systems(OnEnter(GameState::HudEditor), enter_hud_editor)
            .add_systems(OnExit(GameState::HudEditor), exit_hud_editor)
            .add_systems(
                Update,
                (
                    apply_hud_positions,
                    sync_hud_section_visibility,
                )
                    .run_if(in_state(GameState::Playing).or(in_state(GameState::HudEditor))),
            )
            .add_systems(
                Update,
                (
                    update_fps_and_status_hud,
                    update_crosshair_and_hitmarker,
                    update_scope_overlay,
                )
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(
                Update,
                (handle_hud_editor_toolbar, update_hud_editor_drag)
                    .chain()
                    .run_if(in_state(GameState::HudEditor)),
            );
    }
}

#[derive(Resource, Default)]
struct HudDragState {
    active: Option<(HudBlock, Vec2)>,
}

#[derive(Component)]
struct HudRoot;

#[derive(Component, Clone, Copy)]
struct HudBlockNode {
    block: HudBlock,
    normal_bg: Color,
}

#[derive(Component)]
struct TitleMapText;

#[derive(Component)]
struct FpsText;

#[derive(Component)]
struct VelText;

#[derive(Component)]
struct DummyStatusText;

#[derive(Component)]
struct HitFeedText;

#[derive(Component)]
struct SlotsText;

#[derive(Component)]
struct AmmoText;

#[derive(Component)]
struct ClickOverlay;

#[derive(Component)]
struct CrosshairRoot;

#[derive(Component)]
struct CrosshairBar {
    dir: Vec2,
}

#[derive(Component)]
struct HitmarkerLine;

#[derive(Component)]
struct ScopeOverlay;

#[derive(Component)]
struct HudEditorToolbar;

#[derive(Component, Clone, Copy)]
enum HudEditorAction {
    ResetPositions,
    Done,
}

fn spawn_hud(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    settings: Res<GameSettings>,
) {
    let font: Handle<Font> = asset_server.load("font.ttf");
    let p_fps = settings.hud_pos(HudBlock::Fps);
    let p_dummy = settings.hud_pos(HudBlock::Dummy);
    let p_ammo = settings.hud_pos(HudBlock::Ammo);
    let p_hints = settings.hud_pos(HudBlock::Hints);

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                ..default()
            },
            Visibility::Hidden,
            HudRoot,
        ))
        .with_children(|hud| {
            // Оверлей снайперського прицілу AWP (під іншими елементами HUD)
            hud.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                Visibility::Hidden,
                ScopeOverlay,
            ))
            .with_children(|scope| {
                let border_color = Color::srgba(0.0, 0.0, 0.0, 0.94);

                scope.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        top: Val::Px(0.0),
                        width: Val::Percent(18.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(border_color),
                ));
                scope.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        right: Val::Px(0.0),
                        top: Val::Px(0.0),
                        width: Val::Percent(18.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(border_color),
                ));
                scope.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        top: Val::Px(0.0),
                        width: Val::Percent(100.0),
                        height: Val::Percent(8.0),
                        ..default()
                    },
                    BackgroundColor(border_color),
                ));
                scope.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        bottom: Val::Px(0.0),
                        width: Val::Percent(100.0),
                        height: Val::Percent(8.0),
                        ..default()
                    },
                    BackgroundColor(border_color),
                ));
                scope.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Percent(100.0),
                        height: Val::Px(2.0),
                        ..default()
                    },
                    BackgroundColor(Color::BLACK),
                ));
                scope.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Px(2.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(Color::BLACK),
                ));
                scope.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        width: Val::Px(4.0),
                        height: Val::Px(4.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(1.0, 0.15, 0.15)),
                ));
            });

            // 1. Блок FPS + Карта + Швидкість (перетягуваний)
            hud.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(p_fps[0] * 100.0),
                    top: Val::Percent(p_fps[1] * 100.0),
                    padding: UiRect::all(Val::Px(6.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(4.0),
                    ..default()
                },
                BackgroundColor(Color::NONE),
                BorderColor(Color::NONE),
                HudBlockNode {
                    block: HudBlock::Fps,
                    normal_bg: Color::NONE,
                },
            ))
            .with_children(|parent| {
                parent.spawn((
                    Text::new("GS2 // TEST [Sandbox]"),
                    TextFont {
                        font_size: 16.0,
                        ..default()
                    },
                    TextColor(Color::srgba(1.0, 1.0, 1.0, 0.90)),
                    TitleMapText,
                ));
                parent.spawn((
                    Text::new("FPS: --"),
                    TextFont {
                        font_size: 20.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.25, 1.0, 0.35)),
                    FpsText,
                ));
                parent.spawn((
                    Text::new("VEL: 0 u/s"),
                    TextFont {
                        font_size: 18.0,
                        ..default()
                    },
                    TextColor(Color::WHITE),
                    VelText,
                ));
            });

            // 2. Блок Манекена: HP + Kills + останнє влучання (перетягуваний)
            hud.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(p_dummy[0] * 100.0),
                    top: Val::Percent(p_dummy[1] * 100.0),
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(4.0),
                    ..default()
                },
                BackgroundColor(Color::NONE),
                BorderColor(Color::NONE),
                HudBlockNode {
                    block: HudBlock::Dummy,
                    normal_bg: Color::NONE,
                },
            ))
            .with_children(|parent| {
                parent.spawn((
                    Text::new("DUMMY HP: 100/100  |  KILLS: 0"),
                    TextFont {
                        font_size: 19.0,
                        ..default()
                    },
                    TextColor(Color::WHITE),
                    DummyStatusText,
                ));
                parent.spawn((
                    Text::new(""),
                    TextFont {
                        font,
                        font_size: 20.0,
                        ..default()
                    },
                    TextColor(Color::srgb(1.0, 0.9, 0.2)),
                    HitFeedText,
                ));
            });

            // 3. Блок Зброї: слоти + патрони (перетягуваний)
            hud.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(p_ammo[0] * 100.0),
                    top: Val::Percent(p_ammo[1] * 100.0),
                    padding: UiRect::all(Val::Px(4.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    row_gap: Val::Px(6.0),
                    ..default()
                },
                BackgroundColor(Color::NONE),
                BorderColor(Color::NONE),
                HudBlockNode {
                    block: HudBlock::Ammo,
                    normal_bg: Color::NONE,
                },
            ))
            .with_children(|col| {
                col.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.55)),
                ))
                .with_children(|slot_box| {
                    slot_box.spawn((
                        Text::new("[1] ---   [2] >USP-S<"),
                        TextFont {
                            font_size: 15.0,
                            ..default()
                        },
                        TextColor(Color::srgba(0.92, 0.95, 0.98, 0.95)),
                        SlotsText,
                    ));
                });

                col.spawn((
                    Node {
                        padding: UiRect::axes(Val::Px(14.0), Val::Px(10.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.70)),
                ))
                .with_children(|box_node| {
                    box_node.spawn((
                        Text::new("USP-S [SILENCED]  12 / INF"),
                        TextFont {
                            font_size: 24.0,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                        AmmoText,
                    ));
                });
            });

            // 4. Блок Підказок керування (перетягуваний)
            let hints_bg = Color::srgba(0.05, 0.06, 0.08, 0.55);
            hud.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(p_hints[0] * 100.0),
                    top: Val::Percent(p_hints[1] * 100.0),
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(7.0)),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(hints_bg),
                BorderColor(Color::NONE),
                HudBlockNode {
                    block: HudBlock::Hints,
                    normal_bg: hints_bg,
                },
            ))
            .with_children(|parent| {
                parent.spawn((
                    Text::new(
                        "B: Buy | 1/2/Q: Weapon | R: Reload | H: Hitboxes | F: Reset | F3: Debug | TAB: Score | ESC: Pause",
                    ),
                    TextFont {
                        font_size: 13.0,
                        ..default()
                    },
                    TextColor(Color::srgba(0.9, 0.92, 0.95, 0.85)),
                ));
            });

            // Динамічний CS-приціл по центру екрана
            hud.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                CrosshairRoot,
            ))
            .with_children(|center| {
                let crosshair_color = Color::srgb(0.1, 1.0, 0.25);

                let bars = [
                    (Vec2::new(0.0, -1.0), 2.0, 9.0),
                    (Vec2::new(0.0, 1.0), 2.0, 9.0),
                    (Vec2::new(-1.0, 0.0), 9.0, 2.0),
                    (Vec2::new(1.0, 0.0), 9.0, 2.0),
                ];

                for (dir, w, h) in bars {
                    center.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            width: Val::Px(w),
                            height: Val::Px(h),
                            ..default()
                        },
                        BackgroundColor(crosshair_color),
                        CrosshairBar { dir },
                    ));
                }
            });

            // Хітмаркер (поверх всього, видно і в AWP-прицілі!)
            hud.spawn(Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|center| {
                for (dx, dy) in [(-12.0, -12.0), (12.0, -12.0), (-12.0, 12.0), (12.0, 12.0)] {
                    center.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            width: Val::Px(6.0),
                            height: Val::Px(6.0),
                            margin: UiRect {
                                left: Val::Px(dx),
                                top: Val::Px(dy),
                                ..default()
                            },
                            ..default()
                        },
                        BackgroundColor(Color::NONE),
                        HitmarkerLine,
                    ));
                }
            });

            // Плашка повернення курсора після Alt+Tab
            hud.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    justify_content: JustifyContent::Center,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
                Visibility::Hidden,
                ClickOverlay,
            ))
            .with_children(|parent| {
                parent
                    .spawn((
                        Node {
                            padding: UiRect::axes(Val::Px(28.0), Val::Px(16.0)),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.08, 0.10, 0.14, 0.90)),
                    ))
                    .with_children(|box_node| {
                        box_node.spawn((
                            Text::new("CLICK TO LOCK CURSOR"),
                            TextFont {
                                font_size: 24.0,
                                ..default()
                            },
                            TextColor(Color::WHITE),
                        ));
                    });
            });
        });
}

fn show_hud(mut q: Query<&mut Visibility, With<HudRoot>>) {
    if let Ok(mut vis) = q.get_single_mut() {
        *vis = Visibility::Visible;
    }
}

fn hide_hud(mut q: Query<&mut Visibility, With<HudRoot>>) {
    if let Ok(mut vis) = q.get_single_mut() {
        *vis = Visibility::Hidden;
    }
}

fn apply_hud_positions(
    settings: Res<GameSettings>,
    mut blocks_q: Query<(&HudBlockNode, &mut Node)>,
) {
    if !settings.is_changed() {
        return;
    }
    for (block_node, mut node) in &mut blocks_q {
        let p = settings.hud_pos(block_node.block);
        node.left = Val::Percent(p[0] * 100.0);
        node.top = Val::Percent(p[1] * 100.0);
    }
}

// =========================================================================
// РЕДАКТОР HUD (перетягування будь-якого блоку інтерфейсу мишею)
// =========================================================================

fn enter_hud_editor(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut drag_state: ResMut<HudDragState>,
    mut hud_vis_q: Query<&mut Visibility, (With<HudRoot>, Without<ClickOverlay>)>,
    mut click_vis_q: Query<&mut Visibility, (With<ClickOverlay>, Without<HudRoot>)>,
    mut hit_text_q: Query<&mut Text, With<HitFeedText>>,
    mut blocks_q: Query<(&mut BackgroundColor, &mut BorderColor), With<HudBlockNode>>,
) {
    drag_state.active = None;

    if let Ok(mut vis) = hud_vis_q.get_single_mut() {
        *vis = Visibility::Visible;
    }
    if let Ok(mut vis) = click_vis_q.get_single_mut() {
        *vis = Visibility::Hidden;
    }
    if let Ok(mut hit_text) = hit_text_q.get_single_mut() {
        hit_text.0 = "HEADSHOT -110 (приклад)".into();
    }
    for (mut bg, mut border) in &mut blocks_q {
        *bg = BackgroundColor(Color::srgba(0.06, 0.12, 0.18, 0.58));
        *border = BorderColor(Color::srgba(0.90, 0.96, 1.0, 0.65));
    }

    let font: Handle<Font> = asset_server.load("font.ttf");

    // Компактна панель керування редактором у центрі екрана
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(50.0),
                top: Val::Percent(50.0),
                margin: UiRect {
                    left: Val::Px(-220.0),
                    top: Val::Px(-62.0),
                    ..default()
                },
                width: Val::Px(440.0),
                padding: UiRect::all(Val::Px(16.0)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(10.0),
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.10, 0.12, 0.16, 0.90)),
            BorderColor(Color::srgb(0.30, 0.85, 1.0)),
            GlobalZIndex(95),
            HudEditorToolbar,
        ))
        .with_children(|panel| {
            panel.spawn((
                Text::new("РЕДАКТОР HUD"),
                TextFont {
                    font: font.clone(),
                    font_size: 22.0,
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
            panel.spawn((
                Text::new("Затисни ЛКМ на будь-якому блоці HUD і перетягни його"),
                TextFont {
                    font: font.clone(),
                    font_size: 13.0,
                    ..default()
                },
                TextColor(Color::srgb(0.80, 0.88, 0.96)),
            ));
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(12.0),
                    margin: UiRect::top(Val::Px(4.0)),
                    ..default()
                })
                .with_children(|row| {
                    spawn_editor_btn(
                        row,
                        "СКИНУТИ ПОЗИЦІЇ",
                        font.clone(),
                        180.0,
                        Color::srgb(0.38, 0.22, 0.22),
                        HudEditorAction::ResetPositions,
                    );
                    spawn_editor_btn(
                        row,
                        "ГОТОВО  [ESC]",
                        font,
                        180.0,
                        Color::srgb(0.18, 0.54, 0.28),
                        HudEditorAction::Done,
                    );
                });
        });
}

fn spawn_editor_btn(
    parent: &mut ChildBuilder,
    label: &str,
    font: Handle<Font>,
    width: f32,
    bg: Color,
    action: HudEditorAction,
) {
    parent
        .spawn((
            Button,
            Node {
                width: Val::Px(width),
                height: Val::Px(38.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BackgroundColor(bg),
            BorderColor(Color::srgb(0.14, 0.14, 0.16)),
            action,
        ))
        .with_children(|btn| {
            btn.spawn((
                Text::new(label),
                TextFont {
                    font,
                    font_size: 15.0,
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
}

fn exit_hud_editor(
    mut commands: Commands,
    mut drag_state: ResMut<HudDragState>,
    toolbar_q: Query<Entity, With<HudEditorToolbar>>,
    mut hit_text_q: Query<&mut Text, With<HitFeedText>>,
    mut blocks_q: Query<(&HudBlockNode, &mut BackgroundColor, &mut BorderColor)>,
) {
    drag_state.active = None;
    for e in &toolbar_q {
        commands.entity(e).despawn_recursive();
    }
    if let Ok(mut hit_text) = hit_text_q.get_single_mut() {
        hit_text.0.clear();
    }
    for (block_node, mut bg, mut border) in &mut blocks_q {
        *bg = BackgroundColor(block_node.normal_bg);
        *border = BorderColor(Color::NONE);
    }
}

fn handle_hud_editor_toolbar(
    keys: Res<ButtonInput<KeyCode>>,
    ret: Res<HudEditorReturn>,
    mut settings: ResMut<GameSettings>,
    mut next_state: ResMut<NextState<GameState>>,
    mut btn_q: Query<
        (&Interaction, &mut BackgroundColor, &HudEditorAction),
        (Changed<Interaction>, With<Button>),
    >,
) {
    if keys.just_pressed(KeyCode::Escape) {
        next_state.set(ret.target_state());
        return;
    }

    for (interaction, mut bg, action) in &mut btn_q {
        let (norm, hov, press) = match *action {
            HudEditorAction::ResetPositions => (
                Color::srgb(0.38, 0.22, 0.22),
                Color::srgb(0.50, 0.26, 0.26),
                Color::srgb(0.24, 0.15, 0.15),
            ),
            HudEditorAction::Done => (
                Color::srgb(0.18, 0.54, 0.28),
                Color::srgb(0.24, 0.64, 0.35),
                Color::srgb(0.14, 0.40, 0.22),
            ),
        };
        match *interaction {
            Interaction::Pressed => {
                *bg = BackgroundColor(press);
                match *action {
                    HudEditorAction::ResetPositions => settings.reset_hud_positions(),
                    HudEditorAction::Done => next_state.set(ret.target_state()),
                }
            }
            Interaction::Hovered => *bg = BackgroundColor(hov),
            Interaction::None => *bg = BackgroundColor(norm),
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn update_hud_editor_drag(
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut drag_state: ResMut<HudDragState>,
    mut settings: ResMut<GameSettings>,
    window_q: Query<&Window, With<PrimaryWindow>>,
    toolbar_btn_q: Query<&Interaction, With<HudEditorAction>>,
    mut blocks_q: Query<(
        &HudBlockNode,
        &ComputedNode,
        &Visibility,
        &mut BackgroundColor,
        &mut BorderColor,
    )>,
) {
    let Ok(window) = window_q.get_single() else {
        return;
    };
    let win_w = window.width().max(1.0);
    let win_h = window.height().max(1.0);
    let scale = window.scale_factor().max(0.5);
    let cursor = window.cursor_position();

    let toolbar_busy = toolbar_btn_q
        .iter()
        .any(|i| *i == Interaction::Hovered || *i == Interaction::Pressed);

    // 1. Захоплення блоку при натисканні ЛКМ
    if mouse_buttons.just_pressed(MouseButton::Left) && !toolbar_busy {
        if let Some(cpos) = cursor {
            for (bnode, computed, vis, _, _) in &blocks_q {
                if *vis == Visibility::Hidden {
                    continue;
                }
                let p = settings.hud_pos(bnode.block);
                let top_left = Vec2::new(p[0] * win_w, p[1] * win_h);
                let size = (computed.size() / scale).max(Vec2::new(80.0, 32.0));
                if cpos.x >= top_left.x
                    && cpos.x <= top_left.x + size.x
                    && cpos.y >= top_left.y
                    && cpos.y <= top_left.y + size.y
                {
                    drag_state.active = Some((bnode.block, cpos - top_left));
                    break;
                }
            }
        }
    }

    // 2. Перетягування активного блоку з клампом усередині екрана
    if mouse_buttons.pressed(MouseButton::Left) {
        if let (Some((active_block, grab_offset)), Some(cpos)) = (drag_state.active, cursor) {
            let block_size = blocks_q
                .iter()
                .find(|(b, _, _, _, _)| b.block == active_block)
                .map(|(_, comp, _, _, _)| (comp.size() / scale).max(Vec2::new(40.0, 24.0)))
                .unwrap_or(Vec2::new(120.0, 40.0));

            let max_x = (win_w - block_size.x).max(0.0);
            let max_y = (win_h - block_size.y).max(0.0);
            let new_x = (cpos.x - grab_offset.x).clamp(0.0, max_x);
            let new_y = (cpos.y - grab_offset.y).clamp(0.0, max_y);
            settings.set_hud_pos(active_block, [new_x / win_w, new_y / win_h]);
        }
    } else {
        drag_state.active = None;
    }

    // 3. Підсвічування рамок (активний / наведений / звичайний)
    for (bnode, computed, vis, mut bg, mut border) in &mut blocks_q {
        if *vis == Visibility::Hidden {
            continue;
        }
        let is_dragged = drag_state
            .active
            .map(|(b, _)| b == bnode.block)
            .unwrap_or(false);
        let is_hovered = !toolbar_busy
            && cursor.map_or(false, |cpos| {
                let p = settings.hud_pos(bnode.block);
                let tl = Vec2::new(p[0] * win_w, p[1] * win_h);
                let sz = (computed.size() / scale).max(Vec2::new(80.0, 32.0));
                cpos.x >= tl.x && cpos.x <= tl.x + sz.x && cpos.y >= tl.y && cpos.y <= tl.y + sz.y
            });

        if is_dragged {
            *bg = BackgroundColor(Color::srgba(0.24, 0.20, 0.04, 0.72));
            *border = BorderColor(Color::srgb(1.0, 0.85, 0.18));
        } else if is_hovered {
            *bg = BackgroundColor(Color::srgba(0.08, 0.22, 0.30, 0.68));
            *border = BorderColor(Color::srgb(0.25, 0.92, 1.0));
        } else {
            *bg = BackgroundColor(Color::srgba(0.06, 0.12, 0.18, 0.58));
            *border = BorderColor(Color::srgba(0.90, 0.96, 1.0, 0.65));
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_fps_and_status_hud(
    diagnostics: Res<DiagnosticsStore>,
    weapon: Res<WeaponState>,
    lobby: Res<LobbyConfig>,
    stats: Res<DummyStats>,
    lock_state: Res<CursorLockState>,
    buy_menu: Res<BuyMenuState>,
    player_q: Query<&Player>,
    mut fps_q: Query<
        (&mut Text, &mut TextColor),
        (
            With<FpsText>,
            Without<VelText>,
            Without<HitFeedText>,
            Without<AmmoText>,
            Without<SlotsText>,
        ),
    >,
    mut vel_q: Query<
        (&mut Text, &mut TextColor),
        (
            With<VelText>,
            Without<FpsText>,
            Without<HitFeedText>,
            Without<AmmoText>,
            Without<SlotsText>,
        ),
    >,
    mut hit_q: Query<
        (&mut Text, &mut TextColor),
        (
            With<HitFeedText>,
            Without<FpsText>,
            Without<VelText>,
            Without<AmmoText>,
            Without<SlotsText>,
        ),
    >,
    mut slots_q: Query<
        &mut Text,
        (
            With<SlotsText>,
            Without<FpsText>,
            Without<VelText>,
            Without<HitFeedText>,
            Without<AmmoText>,
        ),
    >,
    mut ammo_q: Query<
        &mut Text,
        (
            With<AmmoText>,
            Without<FpsText>,
            Without<VelText>,
            Without<HitFeedText>,
            Without<SlotsText>,
        ),
    >,
    mut overlay_q: Query<&mut Visibility, With<ClickOverlay>>,
) {
    // FPS
    if let Ok((mut text, mut color)) = fps_q.get_single_mut() {
        if let Some(fps) = diagnostics
            .get(&FrameTimeDiagnosticsPlugin::FPS)
            .and_then(|d| d.smoothed())
        {
            text.0 = format!("FPS: {:.0}", fps);
            color.0 = if fps >= 120.0 {
                Color::srgb(0.25, 1.0, 0.35)
            } else if fps >= 60.0 {
                Color::srgb(1.0, 0.85, 0.2)
            } else {
                Color::srgb(1.0, 0.25, 0.25)
            };
        }
    }

    // Швидкість для Bhop (u/s, 250 = звичайний біг, 260+ = бхоп-розгін!)
    if let (Ok(player), Ok((mut text, mut color))) = (player_q.get_single(), vel_q.get_single_mut()) {
        let vel = player.cs_velocity();
        text.0 = format!("VEL: {:.0} u/s", vel);
        color.0 = if vel >= 400.0 {
            Color::srgb(1.0, 0.78, 0.15)
        } else if vel >= 265.0 {
            Color::srgb(0.25, 0.88, 1.0)
        } else {
            Color::WHITE
        };
    }

    // Останнє влучання
    if let Ok((mut text, mut color)) = hit_q.get_single_mut() {
        if stats.last_hit_timer > 0.0 {
            text.0 = stats.last_hit_text.clone();
            color.0 = if stats.last_hit_is_headshot {
                Color::srgb(1.0, 0.22, 0.22)
            } else {
                Color::srgb(1.0, 0.9, 0.3)
            };
        } else {
            text.0.clear();
        }
    }

    // Слоти [1] і [2]
    if let Ok(mut text) = slots_q.get_single_mut() {
        if let Some(forced) = lobby.weapon_rule.forced_weapon() {
            text.0 = format!("ONLY: {}", forced.spec().name);
        } else {
            let p_name = weapon
                .primary
                .map(|p| p.kind.spec().name)
                .unwrap_or("---");
            let s_name = weapon.secondary.kind.spec().name;
            text.0 = match weapon.active_slot {
                WeaponSlot::Primary => format!("[1] >{}<   [2] {}", p_name, s_name),
                WeaponSlot::Secondary => format!("[1] {}   [2] >{}<", p_name, s_name),
            };
        }
    }

    // Патрони та режим активної зброї
    if let Ok(mut text) = ammo_q.get_single_mut() {
        let active = weapon.active();
        let name = active.kind.spec().name;
        let mode = weapon.status_tag();

        if weapon.reload_timer > 0.0 {
            text.0 = format!("{} [{}]  RELOADING...", name, mode);
        } else {
            text.0 = format!("{} [{}]  {:>2} / INF", name, mode, active.ammo);
        }
    }

    // Оверлей повернення курсора (не показуємо, коли відкрите Buy Menu)
    if let Ok(mut vis) = overlay_q.get_single_mut() {
        *vis = if lock_state.locked || buy_menu.open {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
    }
}

fn update_crosshair_and_hitmarker(
    player_query: Query<&Player>,
    weapon: Res<WeaponState>,
    settings: Res<GameSettings>,
    hitmarker: Res<HitmarkerState>,
    mut crosshair_root_q: Query<&mut Visibility, With<CrosshairRoot>>,
    mut bar_query: Query<(&CrosshairBar, &mut Node, &mut BackgroundColor), Without<HitmarkerLine>>,
    mut hm_query: Query<&mut BackgroundColor, (With<HitmarkerLine>, Without<CrosshairBar>)>,
) {
    if let Ok(mut vis) = crosshair_root_q.get_single_mut() {
        *vis = if !settings.hud_show_crosshair
            || weapon.active_kind() == WeaponKind::Awp
            || weapon.scope_level > 0
        {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }

    let spread_px = if settings.crosshair_static {
        6.5
    } else if let Ok(player) = player_query.get_single() {
        let air = if player.grounded { 0.0 } else { 18.0 };
        let active = weapon.active();
        let extra = if active.kind == WeaponKind::UspS && !active.silenced {
            4.0
        } else if active.kind == WeaponKind::Ak47 {
            3.0
        } else {
            0.0
        };
        8.0 + player.move_speed_ratio * 10.0 + air + weapon.recoil_bloom * 8.0 + extra
    } else {
        8.0
    };

    let ch_color = Color::srgb(
        settings.crosshair_rgb[0],
        settings.crosshair_rgb[1],
        settings.crosshair_rgb[2],
    );

    for (bar, mut node, mut bg) in &mut bar_query {
        node.margin = UiRect {
            left: Val::Px(bar.dir.x * spread_px * 2.0),
            top: Val::Px(bar.dir.y * spread_px * 2.0),
            ..default()
        };
        bg.0 = ch_color;
    }

    let hm_color = if hitmarker.timer > 0.0 {
        let alpha = (hitmarker.timer / 0.16).clamp(0.0, 1.0);
        if hitmarker.is_headshot {
            Color::srgba(1.0, 0.15, 0.15, alpha)
        } else {
            Color::srgba(1.0, 1.0, 1.0, alpha)
        }
    } else {
        Color::NONE
    };

    for mut bg in &mut hm_query {
        bg.0 = hm_color;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_scope_overlay(
    weapon: Res<WeaponState>,
    selected_map: Res<SelectedMap>,
    lobby: Res<LobbyConfig>,
    stats: Res<DummyStats>,
    debug_state: Res<HitboxDebugState>,
    mut scope_q: Query<&mut Visibility, With<ScopeOverlay>>,
    mut title_q: Query<&mut Text, (With<TitleMapText>, Without<DummyStatusText>)>,
    mut status_q: Query<&mut Text, (With<DummyStatusText>, Without<TitleMapText>)>,
) {
    if let Ok(mut vis) = scope_q.get_single_mut() {
        *vis = if weapon.scope_level > 0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }

    if let Ok(mut title) = title_q.get_single_mut() {
        let map_tag = match selected_map.current {
            MapId::Test => "TEST",
            MapId::Farm => "FARM",
        };
        let mods = lobby.active_modifiers_summary();
        let mods_line = if mods.is_empty() {
            String::new()
        } else {
            format!("\n{}", mods)
        };
        title.0 = format!("GS2 // {} [Sandbox]{}", map_tag, mods_line);
    }

    if let Ok(mut status) = status_q.get_single_mut() {
        let hb_tag = if debug_state.show_hitboxes {
            "  |  HITBOXES"
        } else {
            ""
        };
        status.0 = format!(
            "DUMMY HP: {}/{}  |  KILLS: {}{}",
            stats.hp, stats.max_hp, stats.kills, hb_tag
        );
    }
}

fn sync_hud_section_visibility(
    settings: Res<GameSettings>,
    mut blocks_q: Query<(&HudBlockNode, &mut Visibility)>,
) {
    for (bnode, mut vis) in &mut blocks_q {
        let show = match bnode.block {
            HudBlock::Fps => settings.hud_show_fps,
            HudBlock::Dummy => settings.hud_show_dummy,
            HudBlock::Ammo => settings.hud_show_ammo,
            HudBlock::Hints => settings.hud_show_hints,
        };
        *vis = if show {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}
