use crate::audio::{
    restart_menu_music, MenuMusic, MenuMusicState, MusicPickerState, SfxPickerState, SfxSlot,
    SoundEffects,
};
use crate::config::{
    serialize_config, ConfigDialogKind, ConfigPickerState, ConfigState, AUTOEXEC_PATH,
};
use crate::discord_auth::DiscordAuthState;
use crate::discord_config::rank_color;
use crate::dummy::{DummyStats, HitboxDebugState};
use crate::lobby::{LobbyConfig, WeaponRule};
use crate::map::{MapId, SelectedMap};
use crate::profile::{ProfileData, ProfileEditField, ProfileImageSlot, ProfilePickerState};
use crate::settings::{
    AspectRatioMode, ColorTarget, FogMode, GameSettings, LogoPickerState, MenuLogoState, SkyPreset,
    FOV_STEP, SENS_STEP, VOLUME_STEP,
};
use bevy::app::AppExit;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::ui::RelativeCursorPosition;

#[derive(States, Debug, Clone, Copy, Eq, PartialEq, Hash, Default)]
pub enum GameState {
    #[default]
    MainMenu,
    Playing,
    Paused,
    HudEditor,
}

#[derive(Resource, Debug, Clone, Copy, Default)]
pub struct HudEditorReturn {
    pub to_pause: bool,
    pub return_to_customization: bool,
}

impl HudEditorReturn {
    pub fn target_state(self) -> GameState {
        if self.to_pause {
            GameState::Paused
        } else {
            GameState::MainMenu
        }
    }
}

#[derive(Resource, Debug, Clone, Copy, Eq, PartialEq, Default)]
enum MenuPage {
    #[default]
    Main,
    Lobby,
    Settings,
    Customization,
    SoundEffects,
    ColorPicker,
    Profile,
    Pause,
    PauseSettings,
    PauseConfirmExit,
}

#[derive(Resource, Debug, Clone, Copy)]
struct ColorPickerState {
    target: ColorTarget,
    return_page: MenuPage,
    rng_seed: u32,
}

impl Default for ColorPickerState {
    fn default() -> Self {
        Self {
            target: ColorTarget::Sky,
            return_page: MenuPage::Customization,
            rng_seed: 0,
        }
    }
}

impl ColorPickerState {
    fn next_rand_rgb(&mut self) -> [f32; 3] {
        let mut s = if self.rng_seed == 0 {
            0x9E37_79B9
        } else {
            self.rng_seed
        };
        let mut next = || {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            ((s >> 16) & 0xFF) as f32 / 255.0
        };
        let rgb = [next(), next(), next()];
        self.rng_seed = s;
        rgb
    }
}

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<GameState>()
            .init_resource::<MenuPage>()
            .init_resource::<ColorPickerState>()
            .init_resource::<HudEditorReturn>()
            .add_systems(OnEnter(GameState::MainMenu), enter_main_menu)
            .add_systems(OnExit(GameState::MainMenu), despawn_menu_ui)
            .add_systems(OnEnter(GameState::Paused), enter_pause_menu)
            .add_systems(OnExit(GameState::Paused), despawn_menu_ui)
            .add_systems(
                Update,
                (
                    handle_menu_escape,
                    handle_menu_buttons,
                    handle_color_sliders,
                    rebuild_menu_on_page_change,
                    sync_menu_ui,
                )
                    .chain()
                    .run_if(in_state(GameState::MainMenu).or(in_state(GameState::Paused))),
            );
    }
}

#[derive(Component)]
struct MainMenuRoot;

#[derive(Component)]
struct MenuLogoImage;

#[derive(Component)]
struct ProfileAvatarImg;

#[derive(Component)]
struct ProfileShowcaseImg;

#[derive(Component)]
struct ProfileShowcasePlaceholder;

#[derive(Component)]
struct ProfileBgImg;

#[derive(Component)]
struct ProfileCardBg;

#[derive(Component)]
struct EasterEggTextBlock;

#[derive(Component)]
struct EasterEggImageNode;

#[derive(Component, Clone, Copy)]
struct TargetSwatch(ColorTarget);

#[derive(Component)]
struct ActiveColorPreview;

#[derive(Component, Clone, Copy)]
struct SliderTrack(usize);

#[derive(Component, Clone, Copy)]
struct SliderFill(usize);

#[derive(Component, Clone, Copy)]
enum VolumeSliderKind {
    Master,
    Music,
}

#[derive(Component, Clone, Copy)]
struct VolumeSliderTrack(VolumeSliderKind);

#[derive(Component, Clone, Copy)]
struct VolumeSliderFill(VolumeSliderKind);

#[derive(Component, Clone, Copy)]
enum MenuAction {
    Play,
    ResumeGame,
    OpenPauseSettings,
    OpenPauseConfirmExit,
    BackToPause,
    ConfirmExitToMainMenu,
    StartLobbyMatch,
    OpenLobby,
    SelectMap(MapId),
    SelectWeaponRule(WeaponRule),
    ToggleLowGravity,
    ToggleHeadshotOnly,
    ToggleTurboSpeed,
    OpenProfile,
    OpenSettings,
    OpenCustomization,
    OpenSoundEffects,
    OpenColorPicker(ColorTarget, MenuPage),
    BackToMain,
    BackFromColorPicker,
    Quit,
    // Налаштування
    SetAspect(AspectRatioMode),
    ToggleBob,
    ToggleSound,
    MasterVolDelta(f32),
    MusicVolDelta(f32),
    ToggleAutoBhop,
    FovDelta(f32),
    SensDelta(f32),
    SaveAutoexecCfg,
    SaveAsCfg,
    LoadCfg,
    // Кастомізація
    PickLogoFile,
    ResetLogoFile,
    PickMusicFile,
    ResetMusicFile,
    ToggleHitboxes,
    ToggleNametags,
    ToggleStaticCrosshair,
    ToggleHudFps,
    ToggleHudDummy,
    ToggleHudAmmo,
    ToggleHudHints,
    ToggleHudCrosshair,
    HudMinimal,
    HudFull,
    SetSkyPreset(SkyPreset),
    CycleFog,
    ToggleSnow,
    OpenHudEditor { from_pause: bool },
    ResetHudPositions,
    // Кастомні звуки (SFX)
    PickSfxFile(SfxSlot),
    TestSfx(SfxSlot),
    ResetSfx(SfxSlot),
    ResetAllSfx,
    // Палітра кольорів
    SelectColorTarget(ColorTarget),
    PickPaletteColor([f32; 3]),
    RandomizeActiveColor,
    ResetActiveColor,
    // Профіль
    EditNickname,
    EditBio,
    PickProfileImage(ProfileImageSlot),
    ResetProfileAvatar,
    ClearProfileShowcase,
    SetProfileQuickBgColor([f32; 3]),
    ResetProfileBg,
    DiscordLogin,
    DiscordRefreshRank,
    DiscordLogout,
}

#[derive(Component, Clone, Copy)]
enum UiButtonTag {
    Map(MapId),
    WeaponRule(WeaponRule),
    LowGravity,
    HeadshotOnly,
    TurboSpeed,
    Aspect(AspectRatioMode),
    Bob,
    Sound,
    AutoBhop,
    Hitboxes,
    Nametags,
    StaticCrosshair,
    HudFps,
    HudDummy,
    HudAmmo,
    HudHints,
    HudCrosshair,
    SkyPreset(SkyPreset),
    Fog,
    Snow,
    PickerTarget(ColorTarget),
    ProfileNickField,
    ProfileBioField,
}

#[derive(Component, Clone, Copy)]
enum UiTextTag {
    Bob,
    Sound,
    MasterVol,
    MusicVol,
    AutoBhop,
    Fov,
    Sens,
    ConfigStatus,
    LogoStatus,
    MusicStatus,
    Hitboxes,
    Nametags,
    StaticCrosshair,
    SfxLabel(SfxSlot),
    SfxStatus,
    Fog,
    Snow,
    PickerHex,
    PickerR,
    PickerG,
    PickerB,
    ProfileNick,
    ProfileBio,
    ProfileStatus,
    ProfileRankBadge,
    DiscordHeadline,
    DiscordSubtext,
    DiscordLoginBtnText,
}

const BG_GRAY: Color = Color::srgb(0.46, 0.46, 0.48);
const PANEL_BG: Color = Color::srgb(0.34, 0.35, 0.38);

const BTN_NORMAL: Color = Color::srgb(0.24, 0.25, 0.27);
const BTN_HOVER: Color = Color::srgb(0.32, 0.34, 0.37);
const BTN_PRESSED: Color = Color::srgb(0.16, 0.17, 0.19);

const BTN_ACTIVE: Color = Color::srgb(0.18, 0.54, 0.28);
const BTN_ACTIVE_HOVER: Color = Color::srgb(0.22, 0.64, 0.34);

const QUIT_NORMAL: Color = Color::srgb(0.34, 0.22, 0.22);
const QUIT_HOVER: Color = Color::srgb(0.46, 0.25, 0.25);
const QUIT_PRESSED: Color = Color::srgb(0.22, 0.15, 0.15);

const DISCORD_NORMAL: Color = Color::srgb(0.35, 0.40, 0.95);
const DISCORD_HOVER: Color = Color::srgb(0.44, 0.49, 0.98);
const DISCORD_PRESSED: Color = Color::srgb(0.26, 0.30, 0.78);

/// 24 зручні кольори (3 ряди по 8): яскраві, неонові, тілесні, тактичні та темні
const PALETTE_COLORS: &[[f32; 3]] = &[
    // Ряд 1: яскраві базові
    [0.98, 0.98, 0.98],
    [0.95, 0.20, 0.20],
    [0.96, 0.52, 0.15],
    [0.98, 0.86, 0.18],
    [0.24, 0.96, 0.28],
    [0.14, 0.90, 0.86],
    [0.35, 0.68, 0.98],
    [0.72, 0.28, 0.98],
    // Ряд 2: соковиті та рофляні
    [0.98, 0.35, 0.72],
    [0.95, 0.75, 0.20],
    [0.62, 0.96, 0.14],
    [0.15, 0.72, 0.45],
    [0.16, 0.34, 0.88],
    [0.45, 0.15, 0.72],
    [0.78, 0.10, 0.32],
    [0.52, 0.30, 0.16],
    // Ряд 3: тілесні, тактичні, темні
    [0.92, 0.78, 0.66],
    [0.82, 0.63, 0.48],
    [0.42, 0.26, 0.17],
    [0.28, 0.40, 0.22],
    [0.45, 0.47, 0.50],
    [0.08, 0.12, 0.24],
    [0.45, 0.05, 0.07],
    [0.06, 0.06, 0.07],
];

#[derive(SystemParam)]
struct MenuReadResources<'w> {
    settings: Res<'w, GameSettings>,
    selected_map: Res<'w, SelectedMap>,
    lobby: Res<'w, LobbyConfig>,
    hitboxes: Res<'w, HitboxDebugState>,
    logo_state: Res<'w, MenuLogoState>,
    music_state: Res<'w, MenuMusicState>,
    sounds: Res<'w, SoundEffects>,
    cfg_state: Res<'w, ConfigState>,
    profile: Res<'w, ProfileData>,
    discord: Res<'w, DiscordAuthState>,
    dummy_stats: Res<'w, DummyStats>,
}

fn enter_main_menu(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut page: ResMut<MenuPage>,
    mut hud_return: ResMut<HudEditorReturn>,
    picker_state: Res<ColorPickerState>,
    res: MenuReadResources,
) {
    let target_page = if hud_return.return_to_customization {
        hud_return.return_to_customization = false;
        MenuPage::Customization
    } else {
        MenuPage::Main
    };
    *page.bypass_change_detection() = target_page;
    spawn_menu_page(&mut commands, &asset_server, *page, picker_state.target, &res);
}

fn enter_pause_menu(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut page: ResMut<MenuPage>,
    picker_state: Res<ColorPickerState>,
    res: MenuReadResources,
) {
    *page.bypass_change_detection() = MenuPage::Pause;
    spawn_menu_page(&mut commands, &asset_server, *page, picker_state.target, &res);
}

fn despawn_menu_ui(
    mut commands: Commands,
    mut profile: ResMut<ProfileData>,
    query: Query<Entity, With<MainMenuRoot>>,
) {
    profile.editing = ProfileEditField::None;
    for entity in &query {
        commands.entity(entity).despawn_recursive();
    }
}

fn rebuild_menu_on_page_change(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    page: Res<MenuPage>,
    picker_state: Res<ColorPickerState>,
    res: MenuReadResources,
    root_q: Query<Entity, With<MainMenuRoot>>,
) {
    if !page.is_changed() {
        return;
    }
    for entity in &root_q {
        commands.entity(entity).despawn_recursive();
    }
    spawn_menu_page(&mut commands, &asset_server, *page, picker_state.target, &res);
}

fn spawn_menu_page(
    commands: &mut Commands,
    asset_server: &AssetServer,
    page: MenuPage,
    picker_target: ColorTarget,
    res: &MenuReadResources,
) {
    let font: Handle<Font> = asset_server.load("font.ttf");

    match page {
        MenuPage::Main => spawn_main_page(
            commands,
            font,
            res.logo_state.handle.clone(),
            res.selected_map.current,
            &res.profile,
            &res.discord,
        ),
        MenuPage::Lobby => spawn_lobby_page(commands, font, res.selected_map.current, &res.lobby),
        MenuPage::Settings => spawn_settings_page(
            commands,
            font,
            &res.settings,
            &res.cfg_state,
            BG_GRAY,
            MenuAction::BackToMain,
        ),
        MenuPage::Pause => spawn_pause_page(commands, font),
        MenuPage::PauseSettings => spawn_settings_page(
            commands,
            font,
            &res.settings,
            &res.cfg_state,
            Color::srgba(0.06, 0.07, 0.09, 0.72),
            MenuAction::BackToPause,
        ),
        MenuPage::PauseConfirmExit => spawn_pause_confirm_exit_page(commands, font),
        MenuPage::Customization => spawn_customization_page(
            commands,
            font,
            &res.settings,
            &res.hitboxes,
            &res.logo_state,
            &res.music_state,
        ),
        MenuPage::SoundEffects => spawn_sfx_page(commands, font, &res.sounds),
        MenuPage::ColorPicker => {
            spawn_color_picker_page(commands, font, picker_target, &res.settings)
        }
        MenuPage::Profile => spawn_profile_page(
            commands,
            font,
            &res.profile,
            &res.discord,
            &res.settings,
            res.dummy_stats.kills,
        ),
    }
}

fn spawn_main_page(
    commands: &mut Commands,
    font: Handle<Font>,
    logo: Handle<Image>,
    current_map: MapId,
    profile: &ProfileData,
    discord: &DiscordAuthState,
) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(14.0),
                ..default()
            },
            BackgroundColor(BG_GRAY),
            GlobalZIndex(100),
            MainMenuRoot,
        ))
        .with_children(|root| {
            // Міні-картка профілю у верхньому правому кутку
            root.spawn((
                Button,
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Px(20.0),
                    top: Val::Px(16.0),
                    padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(10.0),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(BTN_NORMAL),
                BorderColor(Color::srgb(0.14, 0.14, 0.16)),
                MenuAction::OpenProfile,
            ))
            .with_children(|badge| {
                badge.spawn((
                    ImageNode::new(profile.avatar.clone()),
                    Node {
                        width: Val::Px(36.0),
                        height: Val::Px(36.0),
                        border: UiRect::all(Val::Px(1.0)),
                        ..default()
                    },
                    BorderColor(Color::WHITE),
                ));
                badge.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(2.0),
                    ..default()
                })
                .with_children(|col| {
                    col.spawn((
                        Text::new(profile.nickname.clone()),
                        TextFont {
                            font: font.clone(),
                            font_size: 16.0,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                    ));
                    let egg_active = discord.is_femboy_easter_egg();
                    if let (true, Some(egg_img)) = (egg_active, &discord.easter_egg_image) {
                        col.spawn((
                            ImageNode::new(egg_img.clone()),
                            Node {
                                width: Val::Px(96.0),
                                height: Val::Px(26.0),
                                ..default()
                            },
                        ));
                    } else {
                        col.spawn((
                            Text::new(if egg_active {
                                "poshalochka.jpg не знайдено".into()
                            } else {
                                format!("Ранг: {}", discord.current_rank())
                            }),
                            TextFont {
                                font: font.clone(),
                                font_size: 12.0,
                                ..default()
                            },
                            TextColor(rank_color(discord.current_rank())),
                        ));
                    }
                });
            });

            root.spawn((
                ImageNode::new(logo),
                Node {
                    width: Val::Percent(82.0),
                    height: Val::Px(115.0),
                    margin: UiRect::bottom(Val::Px(6.0)),
                    ..default()
                },
                MenuLogoImage,
            ));

            // Вибір карти: Test / Ферма
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(10.0),
                margin: UiRect::bottom(Val::Px(4.0)),
                ..default()
            })
            .with_children(|maps_row| {
                maps_row.spawn((
                    Text::new("Карта:"),
                    TextFont {
                        font: font.clone(),
                        font_size: 18.0,
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
                for map_id in [MapId::Test, MapId::Farm] {
                    let bg = if current_map == map_id {
                        BTN_ACTIVE
                    } else {
                        BTN_NORMAL
                    };
                    spawn_tagged_button(
                        maps_row,
                        map_id.label(),
                        font.clone(),
                        16.0,
                        108.0,
                        38.0,
                        bg,
                        MenuAction::SelectMap(map_id),
                        UiButtonTag::Map(map_id),
                        None,
                    );
                }
            });

            spawn_text_button(
                root,
                "ГРАТИ",
                font.clone(),
                26.0,
                300.0,
                52.0,
                BTN_NORMAL,
                MenuAction::Play,
            );

            spawn_text_button(
                root,
                "МОДИФІКАТОРИ",
                font.clone(),
                19.0,
                300.0,
                44.0,
                BTN_ACTIVE,
                MenuAction::OpenLobby,
            );

            spawn_text_button(
                root,
                "ПРОФІЛЬ",
                font.clone(),
                19.0,
                300.0,
                42.0,
                BTN_NORMAL,
                MenuAction::OpenProfile,
            );

            spawn_text_button(
                root,
                "КАСТОМІЗАЦІЯ",
                font.clone(),
                19.0,
                300.0,
                42.0,
                BTN_NORMAL,
                MenuAction::OpenCustomization,
            );

            spawn_text_button(
                root,
                "НАЛАШТУВАННЯ",
                font.clone(),
                19.0,
                300.0,
                42.0,
                BTN_NORMAL,
                MenuAction::OpenSettings,
            );

            spawn_text_button(
                root,
                "ВИХІД",
                font,
                16.0,
                160.0,
                36.0,
                QUIT_NORMAL,
                MenuAction::Quit,
            );
        });
}

fn spawn_lobby_page(
    commands: &mut Commands,
    font: Handle<Font>,
    current_map: MapId,
    lobby: &LobbyConfig,
) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(14.0),
                ..default()
            },
            BackgroundColor(BG_GRAY),
            GlobalZIndex(100),
            MainMenuRoot,
        ))
        .with_children(|root| {
            root.spawn((
                Text::new("НАЛАШТУВАННЯ SANDBOX"),
                TextFont {
                    font: font.clone(),
                    font_size: 30.0,
                    ..default()
                },
                TextColor(Color::WHITE),
            ));

            root.spawn((
                Node {
                    width: Val::Px(840.0),
                    padding: UiRect::all(Val::Px(22.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(15.0),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor(Color::srgb(0.20, 0.20, 0.22)),
            ))
            .with_children(|panel| {
                // 1. Карта
                spawn_setting_row(panel, "Карта:", font.clone(), |controls| {
                    for map_id in [MapId::Test, MapId::Farm] {
                        let bg = if current_map == map_id {
                            BTN_ACTIVE
                        } else {
                            BTN_NORMAL
                        };
                        spawn_tagged_button(
                            controls,
                            map_id.label(),
                            font.clone(),
                            16.0,
                            120.0,
                            38.0,
                            bg,
                            MenuAction::SelectMap(map_id),
                            UiButtonTag::Map(map_id),
                            None,
                        );
                    }
                });

                // 3. Обмеження зброї
                spawn_setting_row(panel, "Зброя:", font.clone(), |controls| {
                    for rule in [
                        WeaponRule::All,
                        WeaponRule::OnlyAwp,
                        WeaponRule::OnlyGlock,
                        WeaponRule::OnlyAk47,
                        WeaponRule::OnlyUsp,
                    ] {
                        let bg = if lobby.weapon_rule == rule {
                            BTN_ACTIVE
                        } else {
                            BTN_NORMAL
                        };
                        spawn_tagged_button(
                            controls,
                            rule.label(),
                            font.clone(),
                            14.0,
                            112.0,
                            38.0,
                            bg,
                            MenuAction::SelectWeaponRule(rule),
                            UiButtonTag::WeaponRule(rule),
                            None,
                        );
                    }
                });

                // 4. Рофл-модифікатори
                spawn_setting_row(panel, "Модифікатори:", font.clone(), |controls| {
                    spawn_tagged_button(
                        controls,
                        "Low Gravity",
                        font.clone(),
                        15.0,
                        150.0,
                        38.0,
                        if lobby.low_gravity { BTN_ACTIVE } else { BTN_NORMAL },
                        MenuAction::ToggleLowGravity,
                        UiButtonTag::LowGravity,
                        None,
                    );
                    spawn_tagged_button(
                        controls,
                        "Headshot Only",
                        font.clone(),
                        15.0,
                        155.0,
                        38.0,
                        if lobby.headshot_only { BTN_ACTIVE } else { BTN_NORMAL },
                        MenuAction::ToggleHeadshotOnly,
                        UiButtonTag::HeadshotOnly,
                        None,
                    );
                    spawn_tagged_button(
                        controls,
                        "Turbo Speed",
                        font.clone(),
                        15.0,
                        150.0,
                        38.0,
                        if lobby.turbo_speed { BTN_ACTIVE } else { BTN_NORMAL },
                        MenuAction::ToggleTurboSpeed,
                        UiButtonTag::TurboSpeed,
                        None,
                    );
                });
            });

            // Кнопки запуску матчу та повернення
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(16.0),
                ..default()
            })
            .with_children(|row| {
                spawn_text_button(
                    row,
                    "НАЗАД",
                    font.clone(),
                    20.0,
                    180.0,
                    50.0,
                    BTN_NORMAL,
                    MenuAction::BackToMain,
                );
                spawn_text_button(
                    row,
                    "ГРАТИ",
                    font,
                    22.0,
                    260.0,
                    50.0,
                    BTN_ACTIVE,
                    MenuAction::StartLobbyMatch,
                );
            });
        });
}

fn spawn_pause_page(commands: &mut Commands, font: Handle<Font>) {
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
            BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.62)),
            GlobalZIndex(100),
            MainMenuRoot,
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(380.0),
                    padding: UiRect::all(Val::Px(26.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(14.0),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.22, 0.23, 0.26, 0.96)),
                BorderColor(Color::srgb(0.42, 0.45, 0.50)),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new("ПАУЗА"),
                    TextFont {
                        font: font.clone(),
                        font_size: 32.0,
                        ..default()
                    },
                    TextColor(Color::WHITE),
                    Node {
                        margin: UiRect::bottom(Val::Px(6.0)),
                        ..default()
                    },
                ));

                spawn_text_button(
                    panel,
                    "ПРОДОВЖИТИ  [ESC]",
                    font.clone(),
                    20.0,
                    300.0,
                    52.0,
                    BTN_ACTIVE,
                    MenuAction::ResumeGame,
                );

                spawn_text_button(
                    panel,
                    "НАЛАШТУВАННЯ",
                    font.clone(),
                    20.0,
                    300.0,
                    48.0,
                    BTN_NORMAL,
                    MenuAction::OpenPauseSettings,
                );

                spawn_text_button(
                    panel,
                    "РЕДАКТОР HUD",
                    font.clone(),
                    19.0,
                    300.0,
                    46.0,
                    BTN_NORMAL,
                    MenuAction::OpenHudEditor { from_pause: true },
                );

                spawn_text_button(
                    panel,
                    "ВИЙТИ В МЕНЮ",
                    font,
                    19.0,
                    300.0,
                    46.0,
                    QUIT_NORMAL,
                    MenuAction::OpenPauseConfirmExit,
                );
            });
        });
}

fn spawn_pause_confirm_exit_page(commands: &mut Commands, font: Handle<Font>) {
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
            BackgroundColor(Color::srgba(0.05, 0.06, 0.08, 0.72)),
            GlobalZIndex(100),
            MainMenuRoot,
        ))
        .with_children(|root| {
            root.spawn((
                Node {
                    width: Val::Px(460.0),
                    padding: UiRect::all(Val::Px(26.0)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Px(16.0),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(Color::srgba(0.22, 0.23, 0.26, 0.97)),
                BorderColor(Color::srgb(0.65, 0.28, 0.28)),
            ))
            .with_children(|panel| {
                panel.spawn((
                    Text::new("ВИЙТИ В ГОЛОВНЕ МЕНЮ?"),
                    TextFont {
                        font: font.clone(),
                        font_size: 24.0,
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));

                panel.spawn((
                    Text::new("Поточний матч буде завершено."),
                    TextFont {
                        font: font.clone(),
                        font_size: 15.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.82, 0.85, 0.88)),
                ));

                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(14.0),
                        margin: UiRect::top(Val::Px(6.0)),
                        ..default()
                    })
                    .with_children(|row| {
                        spawn_text_button(
                            row,
                            "ТАК, ВИЙТИ",
                            font.clone(),
                            18.0,
                            175.0,
                            46.0,
                            QUIT_NORMAL,
                            MenuAction::ConfirmExitToMainMenu,
                        );
                        spawn_text_button(
                            row,
                            "НІ, НАЗАД",
                            font,
                            18.0,
                            175.0,
                            46.0,
                            BTN_NORMAL,
                            MenuAction::BackToPause,
                        );
                    });
            });
        });
}

fn spawn_settings_page(
    commands: &mut Commands,
    font: Handle<Font>,
    settings: &GameSettings,
    cfg_state: &ConfigState,
    bg_color: Color,
    back_action: MenuAction,
) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(20.0),
                ..default()
            },
            BackgroundColor(bg_color),
            GlobalZIndex(100),
            MainMenuRoot,
        ))
        .with_children(|root| {
            root.spawn((
                Text::new("НАЛАШТУВАННЯ"),
                TextFont {
                    font: font.clone(),
                    font_size: 32.0,
                    ..default()
                },
                TextColor(Color::WHITE),
            ));

            root.spawn((
                Node {
                    width: Val::Px(740.0),
                    padding: UiRect::all(Val::Px(20.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(13.0),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor(Color::srgb(0.20, 0.20, 0.22)),
            ))
            .with_children(|panel| {
                spawn_setting_row(panel, "Розтягнення екрана:", font.clone(), |controls| {
                    for mode in [
                        AspectRatioMode::Native,
                        AspectRatioMode::Ratio16x9,
                        AspectRatioMode::Ratio16x10,
                        AspectRatioMode::Ratio4x3,
                    ] {
                        let bg = if settings.aspect_ratio == mode {
                            BTN_ACTIVE
                        } else {
                            BTN_NORMAL
                        };
                        spawn_tagged_button(
                            controls,
                            mode.label(),
                            font.clone(),
                            16.0,
                            74.0,
                            38.0,
                            bg,
                            MenuAction::SetAspect(mode),
                            UiButtonTag::Aspect(mode),
                            None,
                        );
                    }
                });

                spawn_setting_row(panel, "Покачування при ходьбі:", font.clone(), |controls| {
                    let (label, bg) = if settings.camera_bob {
                        ("УВІМК", BTN_ACTIVE)
                    } else {
                        ("ВИМК", BTN_NORMAL)
                    };
                    spawn_tagged_button(
                        controls,
                        label,
                        font.clone(),
                        17.0,
                        140.0,
                        38.0,
                        bg,
                        MenuAction::ToggleBob,
                        UiButtonTag::Bob,
                        Some(UiTextTag::Bob),
                    );
                });

                spawn_setting_row(panel, "FOV (верт. кут огляду):", font.clone(), |controls| {
                    spawn_step_button(controls, "-", font.clone(), MenuAction::FovDelta(-FOV_STEP));
                    controls.spawn((
                        Text::new(format!("{:.0}°", settings.fov_degrees)),
                        TextFont {
                            font: font.clone(),
                            font_size: 20.0,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                        Node {
                            width: Val::Px(64.0),
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        UiTextTag::Fov,
                    ));
                    spawn_step_button(controls, "+", font.clone(), MenuAction::FovDelta(FOV_STEP));
                });

                spawn_setting_row(panel, "Чутливість миші:", font.clone(), |controls| {
                    spawn_step_button(
                        controls,
                        "-",
                        font.clone(),
                        MenuAction::SensDelta(-SENS_STEP),
                    );
                    controls.spawn((
                        Text::new(format!("{:.1}", settings.sensitivity)),
                        TextFont {
                            font: font.clone(),
                            font_size: 20.0,
                            ..default()
                        },
                        TextColor(Color::WHITE),
                        Node {
                            width: Val::Px(64.0),
                            justify_content: JustifyContent::Center,
                            ..default()
                        },
                        UiTextTag::Sens,
                    ));
                    spawn_step_button(
                        controls,
                        "+",
                        font.clone(),
                        MenuAction::SensDelta(SENS_STEP),
                    );
                });

                spawn_setting_row(panel, "Звук:", font.clone(), |controls| {
                    let (label, bg) = if settings.sound_enabled {
                        ("УВІМК", BTN_ACTIVE)
                    } else {
                        ("ВИМК", QUIT_NORMAL)
                    };
                    spawn_tagged_button(
                        controls,
                        label,
                        font.clone(),
                        17.0,
                        140.0,
                        38.0,
                        bg,
                        MenuAction::ToggleSound,
                        UiButtonTag::Sound,
                        Some(UiTextTag::Sound),
                    );
                });

                spawn_volume_row(
                    panel,
                    "Гучність (загальна):",
                    font.clone(),
                    settings.master_volume,
                    VolumeSliderKind::Master,
                    Color::srgb(0.24, 0.78, 0.36),
                    MenuAction::MasterVolDelta(-VOLUME_STEP),
                    MenuAction::MasterVolDelta(VOLUME_STEP),
                    UiTextTag::MasterVol,
                );

                spawn_volume_row(
                    panel,
                    "Гучність музики:",
                    font.clone(),
                    settings.music_volume,
                    VolumeSliderKind::Music,
                    Color::srgb(0.26, 0.62, 0.94),
                    MenuAction::MusicVolDelta(-VOLUME_STEP),
                    MenuAction::MusicVolDelta(VOLUME_STEP),
                    UiTextTag::MusicVol,
                );

                spawn_setting_row(panel, "Auto-Bhop (тримати Space):", font.clone(), |controls| {
                    let (label, bg) = if settings.auto_bhop {
                        ("УВІМК", BTN_ACTIVE)
                    } else {
                        ("ВИМК", BTN_NORMAL)
                    };
                    spawn_tagged_button(
                        controls,
                        label,
                        font.clone(),
                        17.0,
                        140.0,
                        38.0,
                        bg,
                        MenuAction::ToggleAutoBhop,
                        UiButtonTag::AutoBhop,
                        Some(UiTextTag::AutoBhop),
                    );
                });

                // Збереження та завантаження .cfg конфігів
                spawn_setting_row(panel, "Конфіг (.cfg):", font.clone(), |controls| {
                    spawn_text_button(
                        controls,
                        "ЗБЕРЕГТИ autoexec",
                        font.clone(),
                        13.0,
                        162.0,
                        36.0,
                        BTN_ACTIVE,
                        MenuAction::SaveAutoexecCfg,
                    );
                    spawn_text_button(
                        controls,
                        "ЗБЕРЕГТИ ЯК...",
                        font.clone(),
                        13.0,
                        132.0,
                        36.0,
                        BTN_NORMAL,
                        MenuAction::SaveAsCfg,
                    );
                    spawn_text_button(
                        controls,
                        "ЗАВАНТАЖИТИ...",
                        font.clone(),
                        13.0,
                        138.0,
                        36.0,
                        BTN_NORMAL,
                        MenuAction::LoadCfg,
                    );
                });

                panel.spawn((
                    Text::new(format_cfg_status(cfg_state)),
                    TextFont {
                        font: font.clone(),
                        font_size: 12.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.84, 0.92, 0.98)),
                    UiTextTag::ConfigStatus,
                ));
            });

            spawn_text_button(
                root,
                "НАЗАД",
                font,
                21.0,
                220.0,
                46.0,
                BTN_NORMAL,
                back_action,
            );
        });
}

fn spawn_customization_page(
    commands: &mut Commands,
    font: Handle<Font>,
    settings: &GameSettings,
    hitboxes: &HitboxDebugState,
    logo_state: &MenuLogoState,
    music_state: &MenuMusicState,
) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(12.0),
                ..default()
            },
            BackgroundColor(BG_GRAY),
            GlobalZIndex(100),
            MainMenuRoot,
        ))
        .with_children(|root| {
            root.spawn((
                Text::new("КАСТОМІЗАЦІЯ"),
                TextFont {
                    font: font.clone(),
                    font_size: 28.0,
                    ..default()
                },
                TextColor(Color::WHITE),
            ));

            root.spawn((
                Node {
                    width: Val::Px(840.0),
                    padding: UiRect::all(Val::Px(18.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(11.0),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor(Color::srgb(0.20, 0.20, 0.22)),
            ))
            .with_children(|panel| {
                // 1. Картинка меню
                spawn_setting_row(panel, "Картинка меню:", font.clone(), |controls| {
                    controls.spawn((
                        ImageNode::new(logo_state.handle.clone()),
                        Node {
                            width: Val::Px(140.0),
                            height: Val::Px(34.0),
                            border: UiRect::all(Val::Px(1.0)),
                            ..default()
                        },
                        BorderColor(Color::BLACK),
                        MenuLogoImage,
                    ));
                    spawn_text_button(
                        controls,
                        "ОБРАТИ ФАЙЛ...",
                        font.clone(),
                        14.0,
                        155.0,
                        34.0,
                        BTN_NORMAL,
                        MenuAction::PickLogoFile,
                    );
                    spawn_text_button(
                        controls,
                        "СКИНУТИ",
                        font.clone(),
                        14.0,
                        96.0,
                        34.0,
                        QUIT_NORMAL,
                        MenuAction::ResetLogoFile,
                    );
                });

                panel.spawn((
                    Text::new(format_logo_status(logo_state)),
                    TextFont {
                        font: font.clone(),
                        font_size: 12.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.84, 0.88, 0.92)),
                    UiTextTag::LogoStatus,
                ));

                // 1b. Музика в меню + Кастомні звуки зброї (SFX)
                spawn_setting_row(panel, "Музика та звуки (SFX):", font.clone(), |controls| {
                    spawn_text_button(
                        controls,
                        "ОБРАТИ ТРЕК...",
                        font.clone(),
                        14.0,
                        142.0,
                        34.0,
                        BTN_NORMAL,
                        MenuAction::PickMusicFile,
                    );
                    spawn_text_button(
                        controls,
                        "СКИНУТИ",
                        font.clone(),
                        14.0,
                        92.0,
                        34.0,
                        QUIT_NORMAL,
                        MenuAction::ResetMusicFile,
                    );
                    spawn_text_button(
                        controls,
                        "ЗВУКИ ЗБРОЇ (SFX)...",
                        font.clone(),
                        14.0,
                        182.0,
                        34.0,
                        BTN_ACTIVE,
                        MenuAction::OpenSoundEffects,
                    );
                });

                panel.spawn((
                    Text::new(format_music_status(music_state)),
                    TextFont {
                        font: font.clone(),
                        font_size: 12.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.84, 0.88, 0.92)),
                    UiTextTag::MusicStatus,
                ));

                // 2. Зручна палітра кольорів (Небо / Зброя / Руки / Приціл)
                spawn_setting_row(panel, "Кольори (палітра):", font.clone(), |controls| {
                    for target in [
                        ColorTarget::Sky,
                        ColorTarget::Weapon,
                        ColorTarget::Hands,
                        ColorTarget::Crosshair,
                    ] {
                        let rgb = settings.rgb_for(target);
                        controls
                            .spawn((
                                Button,
                                Node {
                                    height: Val::Px(38.0),
                                    padding: UiRect::axes(Val::Px(12.0), Val::Px(4.0)),
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(8.0),
                                    border: UiRect::all(Val::Px(2.0)),
                                    ..default()
                                },
                                BackgroundColor(BTN_NORMAL),
                                BorderColor(Color::srgb(0.14, 0.14, 0.16)),
                                MenuAction::OpenColorPicker(target, MenuPage::Customization),
                            ))
                            .with_children(|btn| {
                                btn.spawn((
                                    Node {
                                        width: Val::Px(20.0),
                                        height: Val::Px(20.0),
                                        border: UiRect::all(Val::Px(1.0)),
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgb(rgb[0], rgb[1], rgb[2])),
                                    BorderColor(Color::WHITE),
                                    TargetSwatch(target),
                                ));
                                btn.spawn((
                                    Text::new(target.label()),
                                    TextFont {
                                        font: font.clone(),
                                        font_size: 15.0,
                                        ..default()
                                    },
                                    TextColor(Color::WHITE),
                                ));
                            });
                    }
                });

                // 3. Пресети неба
                spawn_setting_row(panel, "Швидке небо:", font.clone(), |controls| {
                    for preset in [
                        SkyPreset::Day,
                        SkyPreset::Sunset,
                        SkyPreset::Night,
                        SkyPreset::Acid,
                        SkyPreset::Blood,
                    ] {
                        let bg = if settings.sky_preset == preset {
                            BTN_ACTIVE
                        } else {
                            BTN_NORMAL
                        };
                        spawn_tagged_button(
                            controls,
                            preset.label(),
                            font.clone(),
                            14.0,
                            92.0,
                            34.0,
                            bg,
                            MenuAction::SetSkyPreset(preset),
                            UiButtonTag::SkyPreset(preset),
                            None,
                        );
                    }
                });

                // 4. Погода: Туман + Сніг (Snow)
                spawn_setting_row(panel, "Погода (Туман / Сніг):", font.clone(), |controls| {
                    let fog_bg = if settings.fog_mode == FogMode::Off {
                        BTN_NORMAL
                    } else {
                        BTN_ACTIVE
                    };
                    spawn_tagged_button(
                        controls,
                        &format!("Туман: {}", settings.fog_mode.label()),
                        font.clone(),
                        14.0,
                        165.0,
                        36.0,
                        fog_bg,
                        MenuAction::CycleFog,
                        UiButtonTag::Fog,
                        Some(UiTextTag::Fog),
                    );

                    let (snow_label, snow_bg) = if settings.snow_enabled {
                        ("Snow (Сніг): УВІМК", BTN_ACTIVE)
                    } else {
                        ("Snow (Сніг): ВИМК", BTN_NORMAL)
                    };
                    spawn_tagged_button(
                        controls,
                        snow_label,
                        font.clone(),
                        14.0,
                        185.0,
                        36.0,
                        snow_bg,
                        MenuAction::ToggleSnow,
                        UiButtonTag::Snow,
                        Some(UiTextTag::Snow),
                    );
                });

                // 5. Хітбокси, Nametag та режим прицілу (Статичний / Динамічний)
                spawn_setting_row(panel, "Хітбокси / Nametag / Приціл:", font.clone(), |controls| {
                    let (hb_label, hb_bg) = if hitboxes.show_hitboxes {
                        ("Хітбокси: УВІМК", BTN_ACTIVE)
                    } else {
                        ("Хітбокси: ВИМК", BTN_NORMAL)
                    };
                    spawn_tagged_button(
                        controls,
                        hb_label,
                        font.clone(),
                        13.0,
                        148.0,
                        36.0,
                        hb_bg,
                        MenuAction::ToggleHitboxes,
                        UiButtonTag::Hitboxes,
                        Some(UiTextTag::Hitboxes),
                    );

                    let (nt_label, nt_bg) = if settings.show_nametags {
                        ("Nametag: УВІМК", BTN_ACTIVE)
                    } else {
                        ("Nametag: ВИМК", BTN_NORMAL)
                    };
                    spawn_tagged_button(
                        controls,
                        nt_label,
                        font.clone(),
                        13.0,
                        142.0,
                        36.0,
                        nt_bg,
                        MenuAction::ToggleNametags,
                        UiButtonTag::Nametags,
                        Some(UiTextTag::Nametags),
                    );

                    let (ch_label, ch_bg) = if settings.crosshair_static {
                        ("Приціл: СТАТИЧНИЙ", BTN_ACTIVE)
                    } else {
                        ("Приціл: ДИНАМІЧНИЙ", BTN_NORMAL)
                    };
                    spawn_tagged_button(
                        controls,
                        ch_label,
                        font.clone(),
                        13.0,
                        170.0,
                        36.0,
                        ch_bg,
                        MenuAction::ToggleStaticCrosshair,
                        UiButtonTag::StaticCrosshair,
                        Some(UiTextTag::StaticCrosshair),
                    );
                });

                // 6. Модульний HUD
                spawn_setting_row(panel, "Елементи HUD:", font.clone(), |controls| {
                    let hud_items = [
                        (
                            "FPS",
                            settings.hud_show_fps,
                            MenuAction::ToggleHudFps,
                            UiButtonTag::HudFps,
                        ),
                        (
                            "Манекен",
                            settings.hud_show_dummy,
                            MenuAction::ToggleHudDummy,
                            UiButtonTag::HudDummy,
                        ),
                        (
                            "Патрони",
                            settings.hud_show_ammo,
                            MenuAction::ToggleHudAmmo,
                            UiButtonTag::HudAmmo,
                        ),
                        (
                            "Підказки",
                            settings.hud_show_hints,
                            MenuAction::ToggleHudHints,
                            UiButtonTag::HudHints,
                        ),
                        (
                            "Приціл",
                            settings.hud_show_crosshair,
                            MenuAction::ToggleHudCrosshair,
                            UiButtonTag::HudCrosshair,
                        ),
                    ];
                    for (label, enabled, action, tag) in hud_items {
                        let bg = if enabled { BTN_ACTIVE } else { BTN_NORMAL };
                        spawn_tagged_button(
                            controls,
                            label,
                            font.clone(),
                            14.0,
                            82.0,
                            34.0,
                            bg,
                            action,
                            tag,
                            None,
                        );
                    }
                    spawn_text_button(
                        controls,
                        "МІН",
                        font.clone(),
                        13.0,
                        50.0,
                        34.0,
                        QUIT_NORMAL,
                        MenuAction::HudMinimal,
                    );
                    spawn_text_button(
                        controls,
                        "ВСЕ",
                        font.clone(),
                        13.0,
                        50.0,
                        34.0,
                        BTN_NORMAL,
                        MenuAction::HudFull,
                    );
                });

                // 7. Позиції інтерфейсу (перетягування HUD мишею)
                spawn_setting_row(panel, "Позиції HUD:", font.clone(), |controls| {
                    spawn_text_button(
                        controls,
                        "РЕДАКТОР HUD (ПЕРЕТЯГУВАННЯ)",
                        font.clone(),
                        14.0,
                        275.0,
                        36.0,
                        BTN_ACTIVE,
                        MenuAction::OpenHudEditor { from_pause: false },
                    );
                    spawn_text_button(
                        controls,
                        "СКИНУТИ",
                        font.clone(),
                        14.0,
                        105.0,
                        36.0,
                        QUIT_NORMAL,
                        MenuAction::ResetHudPositions,
                    );
                });
            });

            spawn_text_button(
                root,
                "НАЗАД",
                font,
                20.0,
                220.0,
                44.0,
                BTN_NORMAL,
                MenuAction::BackToMain,
            );
        });
}

fn spawn_sfx_page(commands: &mut Commands, font: Handle<Font>, sounds: &SoundEffects) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(12.0),
                ..default()
            },
            BackgroundColor(BG_GRAY),
            GlobalZIndex(100),
            MainMenuRoot,
        ))
        .with_children(|root| {
            root.spawn((
                Text::new("КАСТОМНІ ЗВУКИ ЗБРОЇ ТА ХІТІВ (SFX)"),
                TextFont {
                    font: font.clone(),
                    font_size: 28.0,
                    ..default()
                },
                TextColor(Color::WHITE),
            ));

            root.spawn((
                Node {
                    width: Val::Px(880.0),
                    padding: UiRect::all(Val::Px(18.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(9.0),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor(Color::srgb(0.20, 0.20, 0.22)),
            ))
            .with_children(|panel| {
                for slot in SfxSlot::ALL {
                    panel
                        .spawn(Node {
                            width: Val::Percent(100.0),
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(10.0),
                            ..default()
                        })
                        .with_children(|row| {
                            row.spawn((
                                Text::new(slot.label()),
                                TextFont {
                                    font: font.clone(),
                                    font_size: 16.0,
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                                Node {
                                    width: Val::Px(210.0),
                                    ..default()
                                },
                            ));

                            row.spawn((
                                Text::new(sounds.label_for(slot).to_string()),
                                TextFont {
                                    font: font.clone(),
                                    font_size: 13.0,
                                    ..default()
                                },
                                TextColor(if sounds.is_custom(slot) {
                                    Color::srgb(0.45, 0.98, 0.55)
                                } else {
                                    Color::srgb(0.80, 0.84, 0.90)
                                }),
                                Node {
                                    width: Val::Px(260.0),
                                    overflow: Overflow::clip(),
                                    ..default()
                                },
                                UiTextTag::SfxLabel(slot),
                            ));

                            row.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: Val::Px(8.0),
                                ..default()
                            })
                            .with_children(|btns| {
                                spawn_text_button(
                                    btns,
                                    "ТЕСТ",
                                    font.clone(),
                                    13.0,
                                    72.0,
                                    34.0,
                                    BTN_ACTIVE,
                                    MenuAction::TestSfx(slot),
                                );
                                spawn_text_button(
                                    btns,
                                    "ОБРАТИ...",
                                    font.clone(),
                                    13.0,
                                    110.0,
                                    34.0,
                                    BTN_NORMAL,
                                    MenuAction::PickSfxFile(slot),
                                );
                                spawn_text_button(
                                    btns,
                                    "СКИНУТИ",
                                    font.clone(),
                                    13.0,
                                    96.0,
                                    34.0,
                                    QUIT_NORMAL,
                                    MenuAction::ResetSfx(slot),
                                );
                            });
                        });
                }

                panel.spawn((
                    Text::new(sounds.status_msg.clone()),
                    TextFont {
                        font: font.clone(),
                        font_size: 13.0,
                        ..default()
                    },
                    TextColor(Color::srgb(0.84, 0.92, 1.0)),
                    Node {
                        margin: UiRect::top(Val::Px(4.0)),
                        ..default()
                    },
                    UiTextTag::SfxStatus,
                ));
            });

            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(14.0),
                ..default()
            })
            .with_children(|row| {
                spawn_text_button(
                    row,
                    "ЗБЕРЕГТИ В autoexec",
                    font.clone(),
                    16.0,
                    210.0,
                    44.0,
                    BTN_ACTIVE,
                    MenuAction::SaveAutoexecCfg,
                );
                spawn_text_button(
                    row,
                    "СКИНУТИ ВСІ",
                    font.clone(),
                    16.0,
                    175.0,
                    44.0,
                    QUIT_NORMAL,
                    MenuAction::ResetAllSfx,
                );
                spawn_text_button(
                    row,
                    "НАЗАД",
                    font,
                    18.0,
                    185.0,
                    44.0,
                    BTN_NORMAL,
                    MenuAction::OpenCustomization,
                );
            });
        });
}

fn spawn_color_picker_page(
    commands: &mut Commands,
    font: Handle<Font>,
    target: ColorTarget,
    settings: &GameSettings,
) {
    let rgb = settings.rgb_for(target);

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(14.0),
                ..default()
            },
            BackgroundColor(BG_GRAY),
            GlobalZIndex(100),
            MainMenuRoot,
        ))
        .with_children(|root| {
            root.spawn((
                Text::new("ПАЛІТРА КОЛЬОРІВ"),
                TextFont {
                    font: font.clone(),
                    font_size: 30.0,
                    ..default()
                },
                TextColor(Color::WHITE),
            ));

            // Вкладки: НЕБО / ЗБРОЯ / РУКИ / ПРИЦІЛ / ПРОФІЛЬ
            root.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|tabs| {
                for tab_target in [
                    ColorTarget::Sky,
                    ColorTarget::Weapon,
                    ColorTarget::Hands,
                    ColorTarget::Crosshair,
                    ColorTarget::ProfileBg,
                ] {
                    let bg = if tab_target == target {
                        BTN_ACTIVE
                    } else {
                        BTN_NORMAL
                    };
                    spawn_tagged_button(
                        tabs,
                        tab_target.label(),
                        font.clone(),
                        15.0,
                        118.0,
                        40.0,
                        bg,
                        MenuAction::SelectColorTarget(tab_target),
                        UiButtonTag::PickerTarget(tab_target),
                        None,
                    );
                }
            });

            // Головна панель палітри
            root.spawn((
                Node {
                    width: Val::Px(640.0),
                    padding: UiRect::all(Val::Px(20.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(16.0),
                    border: UiRect::all(Val::Px(2.0)),
                    ..default()
                },
                BackgroundColor(PANEL_BG),
                BorderColor(Color::srgb(0.20, 0.20, 0.22)),
            ))
            .with_children(|panel| {
                // Верхній рядок: великий квадрат прев'ю + HEX + РАНДОМ + СКИНУТИ
                panel
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|top| {
                        top.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: Val::Px(14.0),
                            ..default()
                        })
                        .with_children(|left| {
                            left.spawn((
                                Node {
                                    width: Val::Px(96.0),
                                    height: Val::Px(46.0),
                                    border: UiRect::all(Val::Px(2.0)),
                                    ..default()
                                },
                                BackgroundColor(Color::srgb(rgb[0], rgb[1], rgb[2])),
                                BorderColor(Color::WHITE),
                                ActiveColorPreview,
                            ));
                            left.spawn((
                                Text::new(format_hex(rgb)),
                                TextFont {
                                    font: font.clone(),
                                    font_size: 22.0,
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                                UiTextTag::PickerHex,
                            ));
                        });

                        top.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(10.0),
                            ..default()
                        })
                        .with_children(|right| {
                            spawn_text_button(
                                right,
                                "РАНДОМ",
                                font.clone(),
                                15.0,
                                110.0,
                                38.0,
                                BTN_NORMAL,
                                MenuAction::RandomizeActiveColor,
                            );
                            spawn_text_button(
                                right,
                                "СКИНУТИ",
                                font.clone(),
                                15.0,
                                110.0,
                                38.0,
                                QUIT_NORMAL,
                                MenuAction::ResetActiveColor,
                            );
                        });
                    });

                // Сітка 24 готових кольорів (3 ряди по 8)
                panel
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        ..default()
                    })
                    .with_children(|grid| {
                        for row_slice in PALETTE_COLORS.chunks(8) {
                            grid.spawn(Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                justify_content: JustifyContent::SpaceBetween,
                                ..default()
                            })
                            .with_children(|row| {
                                for &c in row_slice {
                                    row.spawn((
                                        Button,
                                        Node {
                                            width: Val::Px(66.0),
                                            height: Val::Px(34.0),
                                            border: UiRect::all(Val::Px(2.0)),
                                            ..default()
                                        },
                                        BackgroundColor(Color::srgb(c[0], c[1], c[2])),
                                        BorderColor(Color::srgb(0.12, 0.12, 0.14)),
                                        MenuAction::PickPaletteColor(c),
                                    ));
                                }
                            });
                        }
                    });

                // 3 інтерактивні слайдери R / G / B (можна клікати і тягнути мишею!)
                let slider_defs = [
                    ("R", 0usize, Color::srgb(0.92, 0.24, 0.24), UiTextTag::PickerR),
                    ("G", 1usize, Color::srgb(0.24, 0.88, 0.30), UiTextTag::PickerG),
                    ("B", 2usize, Color::srgb(0.24, 0.56, 0.96), UiTextTag::PickerB),
                ];

                panel
                    .spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(10.0),
                        ..default()
                    })
                    .with_children(|sliders| {
                        for (label, ch, fill_color, text_tag) in slider_defs {
                            sliders
                                .spawn(Node {
                                    width: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Row,
                                    justify_content: JustifyContent::SpaceBetween,
                                    align_items: AlignItems::Center,
                                    column_gap: Val::Px(12.0),
                                    ..default()
                                })
                                .with_children(|row| {
                                    row.spawn((
                                        Text::new(label),
                                        TextFont {
                                            font: font.clone(),
                                            font_size: 19.0,
                                            ..default()
                                        },
                                        TextColor(fill_color),
                                        Node {
                                            width: Val::Px(24.0),
                                            ..default()
                                        },
                                    ));

                                    // Клікабельна / перетягувана смужка
                                    row.spawn((
                                        Button,
                                        RelativeCursorPosition::default(),
                                        Node {
                                            width: Val::Px(490.0),
                                            height: Val::Px(26.0),
                                            border: UiRect::all(Val::Px(2.0)),
                                            ..default()
                                        },
                                        BackgroundColor(Color::srgb(0.14, 0.15, 0.17)),
                                        BorderColor(Color::srgb(0.08, 0.08, 0.10)),
                                        SliderTrack(ch),
                                    ))
                                    .with_children(|track| {
                                        track.spawn((
                                            Node {
                                                width: Val::Percent(rgb[ch] * 100.0),
                                                height: Val::Percent(100.0),
                                                ..default()
                                            },
                                            BackgroundColor(fill_color),
                                            SliderFill(ch),
                                        ));
                                    });

                                    row.spawn((
                                        Text::new(format!("{:>3}", (rgb[ch] * 255.0).round() as u8)),
                                        TextFont {
                                            font: font.clone(),
                                            font_size: 17.0,
                                            ..default()
                                        },
                                        TextColor(Color::WHITE),
                                        Node {
                                            width: Val::Px(44.0),
                                            justify_content: JustifyContent::FlexEnd,
                                            ..default()
                                        },
                                        text_tag,
                                    ));
                                });
                        }
                    });
            });

            spawn_text_button(
                root,
                "НАЗАД",
                font,
                20.0,
                220.0,
                44.0,
                BTN_NORMAL,
                MenuAction::BackFromColorPicker,
            );
        });
}

fn spawn_profile_page(
    commands: &mut Commands,
    font: Handle<Font>,
    profile: &ProfileData,
    discord: &DiscordAuthState,
    settings: &GameSettings,
    kills: u32,
) {
    let bg_rgb = settings.profile_bg_rgb;

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                row_gap: Val::Px(8.0),
                ..default()
            },
            BackgroundColor(BG_GRAY),
            GlobalZIndex(100),
            MainMenuRoot,
        ))
        .with_children(|root| {
            root.spawn((
                Text::new("ПРОФІЛЬ ГРАВЦЯ"),
                TextFont {
                    font: font.clone(),
                    font_size: 24.0,
                    ..default()
                },
                TextColor(Color::WHITE),
            ));

            // Картка профілю з кастомним кольором або картинкою на фоні
            root.spawn((
                Node {
                    width: Val::Px(880.0),
                    padding: UiRect::all(Val::Px(14.0)),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(10.0),
                    border: UiRect::all(Val::Px(3.0)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgb(bg_rgb[0], bg_rgb[1], bg_rgb[2])),
                BorderColor(Color::srgb(0.14, 0.14, 0.16)),
                ProfileCardBg,
            ))
            .with_children(|card| {
                // Фонова картинка профілю (показується поверх кольору, якщо вибрана)
                let (bg_handle, bg_vis) = match &profile.background_image {
                    Some(h) => (h.clone(), Visibility::Inherited),
                    None => (profile.default_avatar.clone(), Visibility::Hidden),
                };
                card.spawn((
                    ImageNode::new(bg_handle),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Px(0.0),
                        top: Val::Px(0.0),
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    bg_vis,
                    ProfileBgImg,
                ));

                // DISCORD OAUTH2 ПАНЕЛЬ (вхід + ранг із ролей сервера, не ламає локальний профіль)
                card.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                        flex_direction: FlexDirection::Row,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(12.0),
                        border: UiRect::all(Val::Px(2.0)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.10, 0.11, 0.22, 0.86)),
                    BorderColor(DISCORD_NORMAL),
                ))
                .with_children(|dc| {
                    let egg_on =
                        discord.is_femboy_easter_egg() && discord.easter_egg_image.is_some();
                    let egg_handle = discord
                        .easter_egg_image
                        .clone()
                        .unwrap_or_else(|| profile.default_avatar.clone());

                    dc.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        flex_grow: 1.0,
                        row_gap: Val::Px(3.0),
                        ..default()
                    })
                    .with_children(|text_col| {
                        text_col
                            .spawn((
                                Node {
                                    flex_direction: FlexDirection::Column,
                                    row_gap: Val::Px(3.0),
                                    display: if egg_on { Display::None } else { Display::Flex },
                                    ..default()
                                },
                                EasterEggTextBlock,
                            ))
                            .with_children(|tc| {
                                tc.spawn((
                                    Text::new(format_discord_headline(discord)),
                                    TextFont {
                                        font: font.clone(),
                                        font_size: 14.0,
                                        ..default()
                                    },
                                    TextColor(Color::srgb(0.75, 0.82, 1.0)),
                                    UiTextTag::DiscordHeadline,
                                ));
                                tc.spawn((
                                    Text::new(format_discord_subtext(discord)),
                                    TextFont {
                                        font: font.clone(),
                                        font_size: 12.0,
                                        ..default()
                                    },
                                    TextColor(Color::srgb(0.88, 0.91, 0.96)),
                                    UiTextTag::DiscordSubtext,
                                ));
                            });

                        text_col.spawn((
                            ImageNode::new(egg_handle.clone()),
                            Node {
                                width: Val::Px(260.0),
                                height: Val::Px(46.0),
                                display: if egg_on { Display::Flex } else { Display::None },
                                ..default()
                            },
                            EasterEggImageNode,
                        ));
                    });

                    dc.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(6.0),
                        ..default()
                    })
                    .with_children(|btns| {
                        btns.spawn((
                            Button,
                            Node {
                                width: Val::Px(156.0),
                                height: Val::Px(34.0),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BackgroundColor(DISCORD_NORMAL),
                            BorderColor(Color::srgb(0.14, 0.14, 0.16)),
                            MenuAction::DiscordLogin,
                        ))
                        .with_children(|btn| {
                            btn.spawn((
                                Text::new(format_discord_login_btn(discord)),
                                TextFont {
                                    font: font.clone(),
                                    font_size: 13.0,
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                                UiTextTag::DiscordLoginBtnText,
                            ));
                        });

                        spawn_text_button(
                            btns,
                            "РАНГ",
                            font.clone(),
                            13.0,
                            68.0,
                            34.0,
                            BTN_NORMAL,
                            MenuAction::DiscordRefreshRank,
                        );
                        spawn_text_button(
                            btns,
                            "ВИЙТИ",
                            font.clone(),
                            13.0,
                            68.0,
                            34.0,
                            QUIT_NORMAL,
                            MenuAction::DiscordLogout,
                        );
                    });
                });

                // ВЕРХНІЙ БЛОК: Аватар + Нікнейм + Опис + Ранг
                card.spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::all(Val::Px(14.0)),
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(18.0),
                        align_items: AlignItems::FlexStart,
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.06, 0.07, 0.09, 0.72)),
                ))
                .with_children(|top| {
                    // Колонка аватарки
                    top.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        row_gap: Val::Px(8.0),
                        ..default()
                    })
                    .with_children(|av_col| {
                        av_col.spawn((
                            ImageNode::new(profile.avatar.clone()),
                            Node {
                                width: Val::Px(116.0),
                                height: Val::Px(116.0),
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BorderColor(Color::WHITE),
                            ProfileAvatarImg,
                        ));
                        av_col
                            .spawn(Node {
                                flex_direction: FlexDirection::Row,
                                column_gap: Val::Px(6.0),
                                ..default()
                            })
                            .with_children(|av_btns| {
                                spawn_text_button(
                                    av_btns,
                                    "АВАТАР...",
                                    font.clone(),
                                    13.0,
                                    84.0,
                                    30.0,
                                    BTN_NORMAL,
                                    MenuAction::PickProfileImage(ProfileImageSlot::Avatar),
                                );
                                spawn_text_button(
                                    av_btns,
                                    "X",
                                    font.clone(),
                                    13.0,
                                    28.0,
                                    30.0,
                                    QUIT_NORMAL,
                                    MenuAction::ResetProfileAvatar,
                                );
                            });
                    });

                    // Колонка нікнейму й опису
                    top.spawn(Node {
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        row_gap: Val::Px(8.0),
                        ..default()
                    })
                    .with_children(|info| {
                        info.spawn(Node {
                            width: Val::Percent(100.0),
                            justify_content: JustifyContent::SpaceBetween,
                            ..default()
                        })
                        .with_children(|hdr| {
                            hdr.spawn((
                                Text::new("Нікнейм (клікни й друкуй, Enter — зберегти):"),
                                TextFont {
                                    font: font.clone(),
                                    font_size: 13.0,
                                    ..default()
                                },
                                TextColor(Color::srgb(0.80, 0.84, 0.90)),
                            ));
                            let egg_on = discord.is_femboy_easter_egg()
                                && discord.easter_egg_image.is_some();
                            let egg_handle = discord
                                .easter_egg_image
                                .clone()
                                .unwrap_or_else(|| profile.default_avatar.clone());
                            hdr.spawn(Node {
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                column_gap: Val::Px(14.0),
                                ..default()
                            })
                            .with_children(|stats_row| {
                                stats_row.spawn((
                                    Text::new(format!("Ранг: {}", discord.current_rank())),
                                    TextFont {
                                        font: font.clone(),
                                        font_size: 14.0,
                                        ..default()
                                    },
                                    TextColor(rank_color(discord.current_rank())),
                                    Node {
                                        display: if egg_on { Display::None } else { Display::Flex },
                                        ..default()
                                    },
                                    EasterEggTextBlock,
                                    UiTextTag::ProfileRankBadge,
                                ));
                                stats_row.spawn((
                                    ImageNode::new(egg_handle),
                                    Node {
                                        width: Val::Px(110.0),
                                        height: Val::Px(26.0),
                                        display: if egg_on { Display::Flex } else { Display::None },
                                        ..default()
                                    },
                                    EasterEggImageNode,
                                ));
                                stats_row.spawn((
                                    Text::new(format!("Кілів: {}", kills)),
                                    TextFont {
                                        font: font.clone(),
                                        font_size: 14.0,
                                        ..default()
                                    },
                                    TextColor(Color::srgb(1.0, 0.86, 0.30)),
                                ));
                            });
                        });

                        let nick_bg = if profile.editing == ProfileEditField::Nickname {
                            BTN_ACTIVE
                        } else {
                            Color::srgba(0.14, 0.16, 0.20, 0.95)
                        };
                        info.spawn((
                            Button,
                            Node {
                                width: Val::Percent(100.0),
                                min_height: Val::Px(42.0),
                                padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                                align_items: AlignItems::Center,
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BackgroundColor(nick_bg),
                            BorderColor(Color::srgb(0.32, 0.36, 0.42)),
                            MenuAction::EditNickname,
                            UiButtonTag::ProfileNickField,
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(format_editable(
                                    &profile.nickname,
                                    profile.editing == ProfileEditField::Nickname,
                                )),
                                TextFont {
                                    font: font.clone(),
                                    font_size: 22.0,
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                                UiTextTag::ProfileNick,
                            ));
                        });

                        info.spawn((
                            Text::new("Опис / допис профілю (клікни щоб редагувати):"),
                            TextFont {
                                font: font.clone(),
                                font_size: 13.0,
                                ..default()
                            },
                            TextColor(Color::srgb(0.80, 0.84, 0.90)),
                        ));

                        let bio_bg = if profile.editing == ProfileEditField::Bio {
                            BTN_ACTIVE
                        } else {
                            Color::srgba(0.14, 0.16, 0.20, 0.95)
                        };
                        info.spawn((
                            Button,
                            Node {
                                width: Val::Percent(100.0),
                                min_height: Val::Px(54.0),
                                padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                                align_items: AlignItems::FlexStart,
                                border: UiRect::all(Val::Px(2.0)),
                                ..default()
                            },
                            BackgroundColor(bio_bg),
                            BorderColor(Color::srgb(0.32, 0.36, 0.42)),
                            MenuAction::EditBio,
                            UiButtonTag::ProfileBioField,
                        ))
                        .with_children(|b| {
                            b.spawn((
                                Text::new(format_editable(
                                    &profile.bio,
                                    profile.editing == ProfileEditField::Bio,
                                )),
                                TextFont {
                                    font: font.clone(),
                                    font_size: 15.0,
                                    ..default()
                                },
                                TextColor(Color::srgb(0.94, 0.96, 0.98)),
                                UiTextTag::ProfileBio,
                            ));
                        });
                    });
                });

                // НИЖНІЙ БЛОК: Вліплена картинка (вітрина) + Фон профілю
                card.spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(16.0),
                    ..default()
                })
                .with_children(|bottom| {
                    // Ліва колонка — Картинка в профілі
                    bottom
                        .spawn((
                            Node {
                                width: Val::Percent(52.0),
                                padding: UiRect::all(Val::Px(12.0)),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(8.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.06, 0.07, 0.09, 0.72)),
                        ))
                        .with_children(|showcase_col| {
                            showcase_col.spawn((
                                Text::new("Картинка в профілі:"),
                                TextFont {
                                    font: font.clone(),
                                    font_size: 15.0,
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));

                            let (sc_handle, sc_vis, ph_vis) = match &profile.showcase {
                                Some(h) => (h.clone(), Visibility::Inherited, Visibility::Hidden),
                                None => (
                                    profile.default_avatar.clone(),
                                    Visibility::Hidden,
                                    Visibility::Inherited,
                                ),
                            };

                            showcase_col
                                .spawn((
                                    Node {
                                        width: Val::Percent(100.0),
                                        height: Val::Px(132.0),
                                        justify_content: JustifyContent::Center,
                                        align_items: AlignItems::Center,
                                        border: UiRect::all(Val::Px(2.0)),
                                        overflow: Overflow::clip(),
                                        ..default()
                                    },
                                    BackgroundColor(Color::srgba(0.12, 0.13, 0.16, 0.85)),
                                    BorderColor(Color::srgb(0.30, 0.34, 0.40)),
                                ))
                                .with_children(|frame| {
                                    frame.spawn((
                                        Text::new("Вліпи сюди будь-яку картинку"),
                                        TextFont {
                                            font: font.clone(),
                                            font_size: 14.0,
                                            ..default()
                                        },
                                        TextColor(Color::srgb(0.65, 0.70, 0.76)),
                                        ph_vis,
                                        ProfileShowcasePlaceholder,
                                    ));
                                    frame.spawn((
                                        ImageNode::new(sc_handle),
                                        Node {
                                            position_type: PositionType::Absolute,
                                            width: Val::Percent(100.0),
                                            height: Val::Percent(100.0),
                                            ..default()
                                        },
                                        sc_vis,
                                        ProfileShowcaseImg,
                                    ));
                                });

                            showcase_col
                                .spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    column_gap: Val::Px(8.0),
                                    ..default()
                                })
                                .with_children(|btns| {
                                    spawn_text_button(
                                        btns,
                                        "ВЛІПИТИ КАРТИНКУ...",
                                        font.clone(),
                                        14.0,
                                        210.0,
                                        34.0,
                                        BTN_NORMAL,
                                        MenuAction::PickProfileImage(ProfileImageSlot::Showcase),
                                    );
                                    spawn_text_button(
                                        btns,
                                        "ПРИБРАТИ",
                                        font.clone(),
                                        14.0,
                                        104.0,
                                        34.0,
                                        QUIT_NORMAL,
                                        MenuAction::ClearProfileShowcase,
                                    );
                                });
                        });

                    // Права колонка — Фон профілю (колір або картинка)
                    bottom
                        .spawn((
                            Node {
                                width: Val::Percent(48.0),
                                padding: UiRect::all(Val::Px(12.0)),
                                flex_direction: FlexDirection::Column,
                                justify_content: JustifyContent::SpaceBetween,
                                row_gap: Val::Px(10.0),
                                ..default()
                            },
                            BackgroundColor(Color::srgba(0.06, 0.07, 0.09, 0.72)),
                        ))
                        .with_children(|bg_col| {
                            bg_col.spawn((
                                Text::new("Фон профілю (колір або картинка):"),
                                TextFont {
                                    font: font.clone(),
                                    font_size: 15.0,
                                    ..default()
                                },
                                TextColor(Color::WHITE),
                            ));

                            // 6 швидких кольорів фону
                            let quick_colors: &[[f32; 3]] = &[
                                [0.16, 0.21, 0.29],
                                [0.42, 0.12, 0.14],
                                [0.14, 0.36, 0.22],
                                [0.34, 0.16, 0.48],
                                [0.68, 0.48, 0.12],
                                [0.08, 0.08, 0.10],
                            ];
                            bg_col
                                .spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    column_gap: Val::Px(8.0),
                                    align_items: AlignItems::Center,
                                    ..default()
                                })
                                .with_children(|row| {
                                    for &c in quick_colors {
                                        row.spawn((
                                            Button,
                                            Node {
                                                width: Val::Px(34.0),
                                                height: Val::Px(34.0),
                                                border: UiRect::all(Val::Px(2.0)),
                                                ..default()
                                            },
                                            BackgroundColor(Color::srgb(c[0], c[1], c[2])),
                                            BorderColor(Color::WHITE),
                                            MenuAction::SetProfileQuickBgColor(c),
                                        ));
                                    }
                                    spawn_text_button(
                                        row,
                                        "ПАЛІТРА",
                                        font.clone(),
                                        13.0,
                                        90.0,
                                        34.0,
                                        BTN_NORMAL,
                                        MenuAction::OpenColorPicker(
                                            ColorTarget::ProfileBg,
                                            MenuPage::Profile,
                                        ),
                                    );
                                });

                            bg_col
                                .spawn(Node {
                                    flex_direction: FlexDirection::Row,
                                    column_gap: Val::Px(8.0),
                                    ..default()
                                })
                                .with_children(|btns| {
                                    spawn_text_button(
                                        btns,
                                        "ФОН-КАРТИНКА...",
                                        font.clone(),
                                        14.0,
                                        180.0,
                                        34.0,
                                        BTN_NORMAL,
                                        MenuAction::PickProfileImage(ProfileImageSlot::Background),
                                    );
                                    spawn_text_button(
                                        btns,
                                        "СКИНУТИ ФОН",
                                        font.clone(),
                                        14.0,
                                        132.0,
                                        34.0,
                                        QUIT_NORMAL,
                                        MenuAction::ResetProfileBg,
                                    );
                                });

                            bg_col.spawn((
                                Text::new(profile.status_msg.clone()),
                                TextFont {
                                    font: font.clone(),
                                    font_size: 13.0,
                                    ..default()
                                },
                                TextColor(Color::srgb(0.45, 0.95, 0.55)),
                                UiTextTag::ProfileStatus,
                            ));
                        });
                });
            });

            spawn_text_button(
                root,
                "НАЗАД",
                font,
                20.0,
                220.0,
                42.0,
                BTN_NORMAL,
                MenuAction::BackToMain,
            );
        });
}

fn format_editable(text: &str, active: bool) -> String {
    if active {
        format!("{}|", text)
    } else if text.is_empty() {
        "(порожньо)".into()
    } else {
        text.to_string()
    }
}

fn format_hex(rgb: [f32; 3]) -> String {
    let r = (rgb[0] * 255.0).round() as u8;
    let g = (rgb[1] * 255.0).round() as u8;
    let b = (rgb[2] * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", r, g, b)
}

fn format_logo_status(logo_state: &MenuLogoState) -> String {
    if logo_state.status_msg.is_empty() {
        format!(
            "Файл: {}  (підтримує PNG, JPG, WEBP)",
            logo_state.file_label
        )
    } else {
        format!(
            "Файл: {}  —  {}",
            logo_state.file_label, logo_state.status_msg
        )
    }
}

fn format_music_status(music_state: &MenuMusicState) -> String {
    if music_state.status_msg.is_empty() {
        format!(
            "Трек: {}  (підтримує MP3, OGG, WAV)",
            music_state.file_label
        )
    } else {
        format!(
            "Трек: {}  —  {}",
            music_state.file_label, music_state.status_msg
        )
    }
}

fn format_cfg_status(cfg_state: &ConfigState) -> String {
    if cfg_state.status_msg.is_empty() {
        "autoexec.cfg у папці configs/ підхоплюється автоматично при старті гри".into()
    } else {
        cfg_state.status_msg.clone()
    }
}

fn format_discord_headline(discord: &DiscordAuthState) -> String {
    if let Some(handle) = discord.display_handle() {
        format!("DISCORD: {}  •  Ранг: {}", handle, discord.current_rank())
    } else {
        format!(
            "DISCORD-АКАУНТ  •  Ранг: {}",
            discord.current_rank()
        )
    }
}

fn format_discord_subtext(discord: &DiscordAuthState) -> String {
    if discord.is_femboy_easter_egg() && discord.easter_egg_image.is_none() {
        return "Пасхалка <femboy> активна, але файл resources/poshalochka.jpg не знайдено!".into();
    }
    if !discord.status_msg.is_empty() {
        return discord.status_msg.clone();
    }
    if discord.is_logged_in() {
        "Акаунт прив'язано. Натисни «РАНГ», щоб оновити роль після тіртесту.".into()
    } else {
        "Дорогий користувачу! Увійди через наш Discord-сервер: буде показуватись твій ранг після тіртесту, гра з друзями та інше.".into()
    }
}

fn format_discord_login_btn(discord: &DiscordAuthState) -> &'static str {
    if discord.busy {
        "ОЧІКУВАННЯ..."
    } else if discord.is_logged_in() {
        "ПЕРЕУВІЙТИ (DC)"
    } else {
        "УВІЙТИ ЧЕРЕЗ DC"
    }
}

fn spawn_setting_row(
    parent: &mut ChildBuilder,
    label: &str,
    font: Handle<Font>,
    build_controls: impl FnOnce(&mut ChildBuilder),
) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(12.0),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Text::new(label),
                TextFont {
                    font,
                    font_size: 18.0,
                    ..default()
                },
                TextColor(Color::WHITE),
            ));

            row.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(build_controls);
        });
}

#[allow(clippy::too_many_arguments)]
fn spawn_text_button(
    parent: &mut ChildBuilder,
    label: &str,
    font: Handle<Font>,
    font_size: f32,
    width: f32,
    height: f32,
    bg: Color,
    action: MenuAction,
) {
    parent
        .spawn((
            Button,
            Node {
                width: Val::Px(width),
                height: Val::Px(height),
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
                    font_size,
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
        });
}

#[allow(clippy::too_many_arguments)]
fn spawn_tagged_button(
    parent: &mut ChildBuilder,
    label: &str,
    font: Handle<Font>,
    font_size: f32,
    width: f32,
    height: f32,
    bg: Color,
    action: MenuAction,
    btn_tag: UiButtonTag,
    text_tag: Option<UiTextTag>,
) {
    parent
        .spawn((
            Button,
            Node {
                width: Val::Px(width),
                height: Val::Px(height),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border: UiRect::all(Val::Px(2.0)),
                ..default()
            },
            BackgroundColor(bg),
            BorderColor(Color::srgb(0.14, 0.14, 0.16)),
            action,
            btn_tag,
        ))
        .with_children(|btn| {
            let mut ec = btn.spawn((
                Text::new(label),
                TextFont {
                    font,
                    font_size,
                    ..default()
                },
                TextColor(Color::WHITE),
            ));
            if let Some(tag) = text_tag {
                ec.insert(tag);
            }
        });
}

fn spawn_step_button(
    parent: &mut ChildBuilder,
    label: &str,
    font: Handle<Font>,
    action: MenuAction,
) {
    spawn_text_button(parent, label, font, 20.0, 40.0, 38.0, BTN_NORMAL, action);
}

#[allow(clippy::too_many_arguments)]
fn spawn_volume_row(
    parent: &mut ChildBuilder,
    label: &str,
    font: Handle<Font>,
    value: f32,
    kind: VolumeSliderKind,
    fill_color: Color,
    dec_action: MenuAction,
    inc_action: MenuAction,
    text_tag: UiTextTag,
) {
    spawn_setting_row(parent, label, font.clone(), |controls| {
        spawn_step_button(controls, "-", font.clone(), dec_action);

        controls
            .spawn((
                Button,
                RelativeCursorPosition::default(),
                Node {
                    width: Val::Px(170.0),
                    height: Val::Px(26.0),
                    border: UiRect::all(Val::Px(2.0)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BackgroundColor(Color::srgb(0.14, 0.15, 0.18)),
                BorderColor(Color::srgb(0.08, 0.08, 0.10)),
                VolumeSliderTrack(kind),
            ))
            .with_children(|track| {
                track.spawn((
                    Node {
                        width: Val::Percent(value * 100.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(fill_color),
                    VolumeSliderFill(kind),
                ));
            });

        spawn_step_button(controls, "+", font.clone(), inc_action);

        controls.spawn((
            Text::new(format!("{:>3.0}%", value * 100.0)),
            TextFont {
                font,
                font_size: 18.0,
                ..default()
            },
            TextColor(Color::WHITE),
            Node {
                width: Val::Px(54.0),
                justify_content: JustifyContent::FlexEnd,
                ..default()
            },
            text_tag,
        ));
    });
}

fn handle_menu_escape(
    keys: Res<ButtonInput<KeyCode>>,
    mut page: ResMut<MenuPage>,
    mut next_state: ResMut<NextState<GameState>>,
    picker_state: Res<ColorPickerState>,
    profile: Res<ProfileData>,
) {
    if !keys.just_pressed(KeyCode::Escape) {
        return;
    }
    if profile.editing != ProfileEditField::None {
        return;
    }
    match *page {
        MenuPage::Pause => next_state.set(GameState::Playing),
        MenuPage::PauseSettings | MenuPage::PauseConfirmExit => *page = MenuPage::Pause,
        MenuPage::ColorPicker => *page = picker_state.return_page,
        MenuPage::SoundEffects => *page = MenuPage::Customization,
        MenuPage::Lobby | MenuPage::Customization | MenuPage::Settings | MenuPage::Profile => {
            *page = MenuPage::Main
        }
        MenuPage::Main => {}
    }
}

fn handle_color_sliders(
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    picker_state: Res<ColorPickerState>,
    mut settings: ResMut<GameSettings>,
    mut profile: ResMut<ProfileData>,
    slider_q: Query<(&SliderTrack, &Interaction, &RelativeCursorPosition)>,
    vol_slider_q: Query<(&VolumeSliderTrack, &Interaction, &RelativeCursorPosition)>,
) {
    if !mouse_buttons.pressed(MouseButton::Left) {
        return;
    }
    for (track, interaction, rel_pos) in &slider_q {
        if *interaction == Interaction::Pressed {
            if let Some(pos) = rel_pos.normalized {
                let v = pos.x.clamp(0.0, 1.0);
                settings.set_channel_for(picker_state.target, track.0, v);
                if picker_state.target == ColorTarget::ProfileBg {
                    profile.background_image = None;
                    profile.background_path = None;
                }
            }
        }
    }
    for (track, interaction, rel_pos) in &vol_slider_q {
        if *interaction == Interaction::Pressed {
            if let Some(pos) = rel_pos.normalized {
                let v = pos.x.clamp(0.0, 1.0);
                match track.0 {
                    VolumeSliderKind::Master => settings.set_master_volume(v),
                    VolumeSliderKind::Music => settings.set_music_volume(v),
                }
            }
        }
    }
}

#[derive(SystemParam)]
struct MenuAudioMut<'w, 's> {
    music_picker: ResMut<'w, MusicPickerState>,
    music_state: ResMut<'w, MenuMusicState>,
    sfx_picker: ResMut<'w, SfxPickerState>,
    sounds: ResMut<'w, SoundEffects>,
    cfg_state: ResMut<'w, ConfigState>,
    cfg_picker: ResMut<'w, ConfigPickerState>,
    music_q: Query<'w, 's, Entity, With<MenuMusic>>,
}

#[derive(SystemParam)]
struct MenuMutState<'w, 's> {
    next_state: ResMut<'w, NextState<GameState>>,
    page: ResMut<'w, MenuPage>,
    hud_return: ResMut<'w, HudEditorReturn>,
    picker_state: ResMut<'w, ColorPickerState>,
    settings: ResMut<'w, GameSettings>,
    selected_map: ResMut<'w, SelectedMap>,
    lobby: ResMut<'w, LobbyConfig>,
    hitboxes: ResMut<'w, HitboxDebugState>,
    logo_picker: ResMut<'w, LogoPickerState>,
    logo_state: ResMut<'w, MenuLogoState>,
    audio: MenuAudioMut<'w, 's>,
    profile: ResMut<'w, ProfileData>,
    profile_picker: ResMut<'w, ProfilePickerState>,
    discord: ResMut<'w, DiscordAuthState>,
    exit_events: EventWriter<'w, AppExit>,
}

#[allow(clippy::type_complexity)]
fn handle_menu_buttons(
    mut commands: Commands,
    mut interaction_q: Query<
        (&Interaction, &mut BackgroundColor, &mut BorderColor, &MenuAction),
        (Changed<Interaction>, With<Button>),
    >,
    mut st: MenuMutState,
) {
    for (interaction, mut bg, mut border, action) in &mut interaction_q {
        // Плитки палітри та швидкі кольори профілю не міняють свій фон — підсвічуємо рамку!
        if let MenuAction::PickPaletteColor(rgb) = *action {
            match *interaction {
                Interaction::Pressed => {
                    *border = BorderColor(Color::WHITE);
                    st.settings.set_rgb_for(st.picker_state.target, rgb);
                    if st.picker_state.target == ColorTarget::ProfileBg {
                        st.profile.background_image = None;
                        st.profile.background_path = None;
                    }
                }
                Interaction::Hovered => *border = BorderColor(Color::srgb(0.95, 0.95, 0.95)),
                Interaction::None => *border = BorderColor(Color::srgb(0.12, 0.12, 0.14)),
            }
            continue;
        }
        if let MenuAction::SetProfileQuickBgColor(rgb) = *action {
            match *interaction {
                Interaction::Pressed => {
                    st.settings.set_rgb_for(ColorTarget::ProfileBg, rgb);
                    st.profile.background_image = None;
                    st.profile.background_path = None;
                    st.profile.background_label = "колір".into();
                    st.profile.status_msg = "Колір фону оновлено та збережено!".into();
                }
                Interaction::Hovered => *border = BorderColor(Color::srgb(0.3, 1.0, 0.4)),
                Interaction::None => *border = BorderColor(Color::WHITE),
            }
            continue;
        }

        let is_danger = matches!(
            action,
            MenuAction::Quit
                | MenuAction::OpenPauseConfirmExit
                | MenuAction::ConfirmExitToMainMenu
                | MenuAction::ResetLogoFile
                | MenuAction::ResetMusicFile
                | MenuAction::HudMinimal
                | MenuAction::ResetActiveColor
                | MenuAction::ResetProfileAvatar
                | MenuAction::ClearProfileShowcase
                | MenuAction::ResetProfileBg
                | MenuAction::ResetHudPositions
                | MenuAction::ResetSfx(_)
                | MenuAction::ResetAllSfx
                | MenuAction::DiscordLogout
        ) || (matches!(action, MenuAction::ToggleSound) && !st.settings.sound_enabled);

        let is_discord_btn = matches!(action, MenuAction::DiscordLogin);

        let is_active = match *action {
            MenuAction::OpenLobby
            | MenuAction::StartLobbyMatch
            | MenuAction::ResumeGame
            | MenuAction::OpenSoundEffects
            | MenuAction::TestSfx(_)
            | MenuAction::SaveAutoexecCfg
            | MenuAction::OpenHudEditor { from_pause: false } => true,
            MenuAction::SelectMap(m) => st.selected_map.current == m,
            MenuAction::SelectWeaponRule(r) => st.lobby.weapon_rule == r,
            MenuAction::ToggleLowGravity => st.lobby.low_gravity,
            MenuAction::ToggleHeadshotOnly => st.lobby.headshot_only,
            MenuAction::ToggleTurboSpeed => st.lobby.turbo_speed,
            MenuAction::SetAspect(m) => st.settings.aspect_ratio == m,
            MenuAction::ToggleBob => st.settings.camera_bob,
            MenuAction::ToggleSound => st.settings.sound_enabled,
            MenuAction::ToggleAutoBhop => st.settings.auto_bhop,
            MenuAction::ToggleHitboxes => st.hitboxes.show_hitboxes,
            MenuAction::ToggleNametags => st.settings.show_nametags,
            MenuAction::ToggleStaticCrosshair => st.settings.crosshair_static,
            MenuAction::ToggleHudFps => st.settings.hud_show_fps,
            MenuAction::ToggleHudDummy => st.settings.hud_show_dummy,
            MenuAction::ToggleHudAmmo => st.settings.hud_show_ammo,
            MenuAction::ToggleHudHints => st.settings.hud_show_hints,
            MenuAction::ToggleHudCrosshair => st.settings.hud_show_crosshair,
            MenuAction::SetSkyPreset(p) => st.settings.sky_preset == p,
            MenuAction::CycleFog => st.settings.fog_mode != FogMode::Off,
            MenuAction::ToggleSnow => st.settings.snow_enabled,
            MenuAction::SelectColorTarget(t) => st.picker_state.target == t,
            MenuAction::EditNickname => st.profile.editing == ProfileEditField::Nickname,
            MenuAction::EditBio => st.profile.editing == ProfileEditField::Bio,
            _ => false,
        };

        match *interaction {
            Interaction::Pressed => {
                *bg = BackgroundColor(if is_discord_btn {
                    DISCORD_PRESSED
                } else if is_danger {
                    QUIT_PRESSED
                } else {
                    BTN_PRESSED
                });
                if !matches!(action, MenuAction::EditNickname | MenuAction::EditBio) {
                    st.profile.editing = ProfileEditField::None;
                }
                match *action {
                    MenuAction::Play | MenuAction::ResumeGame => {
                        st.next_state.set(GameState::Playing)
                    }
                    MenuAction::OpenPauseSettings => *st.page = MenuPage::PauseSettings,
                    MenuAction::OpenPauseConfirmExit => *st.page = MenuPage::PauseConfirmExit,
                    MenuAction::BackToPause => *st.page = MenuPage::Pause,
                    MenuAction::ConfirmExitToMainMenu => st.next_state.set(GameState::MainMenu),
                    MenuAction::StartLobbyMatch => {
                        st.lobby.request_reset();
                        st.next_state.set(GameState::Playing);
                    }
                    MenuAction::OpenLobby => *st.page = MenuPage::Lobby,
                    MenuAction::SelectMap(map_id) => {
                        if st.selected_map.current != map_id {
                            st.selected_map.current = map_id;
                        }
                    }
                    MenuAction::SelectWeaponRule(rule) => st.lobby.weapon_rule = rule,
                    MenuAction::ToggleLowGravity => st.lobby.low_gravity = !st.lobby.low_gravity,
                    MenuAction::ToggleHeadshotOnly => {
                        st.lobby.headshot_only = !st.lobby.headshot_only
                    }
                    MenuAction::ToggleTurboSpeed => st.lobby.turbo_speed = !st.lobby.turbo_speed,
                    MenuAction::OpenProfile => *st.page = MenuPage::Profile,
                    MenuAction::OpenSettings => *st.page = MenuPage::Settings,
                    MenuAction::OpenCustomization => *st.page = MenuPage::Customization,
                    MenuAction::OpenSoundEffects => *st.page = MenuPage::SoundEffects,
                    MenuAction::OpenColorPicker(target, return_page) => {
                        st.picker_state.target = target;
                        st.picker_state.return_page = return_page;
                        *st.page = MenuPage::ColorPicker;
                    }
                    MenuAction::BackToMain => *st.page = MenuPage::Main,
                    MenuAction::BackFromColorPicker => *st.page = st.picker_state.return_page,
                    MenuAction::Quit => {
                        st.exit_events.send(AppExit::Success);
                    }
                    MenuAction::SetAspect(mode) => st.settings.aspect_ratio = mode,
                    MenuAction::ToggleBob => st.settings.camera_bob = !st.settings.camera_bob,
                    MenuAction::ToggleSound => {
                        st.settings.sound_enabled = !st.settings.sound_enabled
                    }
                    MenuAction::MasterVolDelta(d) => st.settings.adjust_master_volume(d),
                    MenuAction::MusicVolDelta(d) => st.settings.adjust_music_volume(d),
                    MenuAction::ToggleAutoBhop => st.settings.auto_bhop = !st.settings.auto_bhop,
                    MenuAction::FovDelta(d) => st.settings.adjust_fov(d),
                    MenuAction::SensDelta(d) => st.settings.adjust_sensitivity(d),
                    MenuAction::SaveAutoexecCfg => {
                        let path = std::path::Path::new(AUTOEXEC_PATH);
                        if let Some(parent) = path.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        let sfx_paths: Vec<(SfxSlot, &std::path::Path)> = SfxSlot::ALL
                            .into_iter()
                            .filter_map(|slot| {
                                st.audio.sounds.custom_path_for(slot).map(|p| (slot, p))
                            })
                            .collect();
                        let text = serialize_config(
                            &st.settings,
                            &st.selected_map,
                            &st.lobby,
                            &st.hitboxes,
                            &st.profile,
                            st.logo_state.custom_path.as_deref(),
                            st.audio.music_state.custom_path.as_deref(),
                            &sfx_paths,
                        );
                        match std::fs::write(path, text) {
                            Ok(()) => {
                                st.audio.cfg_state.last_file = AUTOEXEC_PATH.into();
                                st.audio.cfg_state.status_msg =
                                    format!("Збережено {} (автозавантаження увімкнено!)", AUTOEXEC_PATH);
                                st.audio.sounds.status_msg =
                                    format!("Звуки збережено в {}", AUTOEXEC_PATH);
                            }
                            Err(e) => {
                                st.audio.cfg_state.status_msg = format!("Помилка збереження: {}", e);
                            }
                        }
                    }
                    MenuAction::SaveAsCfg => {
                        if !st.audio.cfg_picker.is_busy() {
                            st.audio.cfg_state.status_msg =
                                "Обери куди зберегти .cfg файл...".into();
                            st.audio.cfg_picker.open_dialog(ConfigDialogKind::SaveAs);
                        }
                    }
                    MenuAction::LoadCfg => {
                        if !st.audio.cfg_picker.is_busy() {
                            st.audio.cfg_state.status_msg = "Обери .cfg файл для завантаження...".into();
                            st.audio.cfg_picker.open_dialog(ConfigDialogKind::Load);
                        }
                    }
                    MenuAction::PickLogoFile => {
                        if !st.logo_picker.is_busy() {
                            st.logo_state.status_msg =
                                "Обери картинку у вікні вибору файлу...".into();
                            st.logo_picker.open_dialog();
                        }
                    }
                    MenuAction::ResetLogoFile => {
                        st.logo_state.handle = st.logo_state.default_handle.clone();
                        st.logo_state.file_label = "resources/logo.png".into();
                        st.logo_state.custom_path = None;
                        st.logo_state.status_msg = "Скинуто на стандартну картинку".into();
                    }
                    MenuAction::PickMusicFile => {
                        if !st.audio.music_picker.is_busy() {
                            st.audio.music_state.status_msg =
                                "Обери аудіофайл у вікні вибору...".into();
                            st.audio.music_picker.open_dialog();
                        }
                    }
                    MenuAction::ResetMusicFile => {
                        st.audio.music_state.handle =
                            st.audio.music_state.default_handle.clone();
                        st.audio.music_state.file_label =
                            st.audio.music_state.default_label.clone();
                        st.audio.music_state.custom_path = None;
                        st.audio.music_state.status_msg = "Скинуто на стандартний трек".into();
                        restart_menu_music(
                            &mut commands,
                            &st.audio.music_state,
                            &st.settings,
                            &st.audio.music_q,
                        );
                    }
                    MenuAction::ToggleHitboxes => {
                        st.hitboxes.show_hitboxes = !st.hitboxes.show_hitboxes
                    }
                    MenuAction::ToggleNametags => {
                        st.settings.show_nametags = !st.settings.show_nametags
                    }
                    MenuAction::ToggleStaticCrosshair => {
                        st.settings.crosshair_static = !st.settings.crosshair_static
                    }
                    MenuAction::PickSfxFile(slot) => {
                        if !st.audio.sfx_picker.is_busy() {
                            st.audio.sounds.status_msg = format!(
                                "Обери аудіофайл для '{}' у вікні вибору...",
                                slot.label()
                            );
                            st.audio.sfx_picker.open_dialog(slot);
                        }
                    }
                    MenuAction::TestSfx(slot) => {
                        let handle = st.audio.sounds.handle_for(slot);
                        commands.spawn((AudioPlayer::new(handle), PlaybackSettings::DESPAWN));
                    }
                    MenuAction::ResetSfx(slot) => st.audio.sounds.reset_slot(slot),
                    MenuAction::ResetAllSfx => st.audio.sounds.reset_all(),
                    MenuAction::ToggleHudFps => {
                        st.settings.hud_show_fps = !st.settings.hud_show_fps
                    }
                    MenuAction::ToggleHudDummy => {
                        st.settings.hud_show_dummy = !st.settings.hud_show_dummy
                    }
                    MenuAction::ToggleHudAmmo => {
                        st.settings.hud_show_ammo = !st.settings.hud_show_ammo
                    }
                    MenuAction::ToggleHudHints => {
                        st.settings.hud_show_hints = !st.settings.hud_show_hints
                    }
                    MenuAction::ToggleHudCrosshair => {
                        st.settings.hud_show_crosshair = !st.settings.hud_show_crosshair
                    }
                    MenuAction::HudMinimal => st.settings.set_minimal_hud(),
                    MenuAction::HudFull => st.settings.set_full_hud(),
                    MenuAction::SetSkyPreset(preset) => st.settings.apply_sky_preset(preset),
                    MenuAction::CycleFog => st.settings.fog_mode = st.settings.fog_mode.next(),
                    MenuAction::ToggleSnow => st.settings.snow_enabled = !st.settings.snow_enabled,
                    MenuAction::OpenHudEditor { from_pause } => {
                        st.hud_return.to_pause = from_pause;
                        st.hud_return.return_to_customization = !from_pause;
                        st.next_state.set(GameState::HudEditor);
                    }
                    MenuAction::ResetHudPositions => st.settings.reset_hud_positions(),
                    MenuAction::SelectColorTarget(t) => st.picker_state.target = t,
                    MenuAction::RandomizeActiveColor => {
                        let rgb = st.picker_state.next_rand_rgb();
                        st.settings.set_rgb_for(st.picker_state.target, rgb);
                    }
                    MenuAction::ResetActiveColor => {
                        st.settings.reset_color_for(st.picker_state.target);
                    }
                    MenuAction::EditNickname => {
                        st.profile.editing = ProfileEditField::Nickname;
                        st.profile.status_msg = "Друкуй новий нікнейм (Enter — готово)".into();
                    }
                    MenuAction::EditBio => {
                        st.profile.editing = ProfileEditField::Bio;
                        st.profile.status_msg = "Друкуй опис профілю (Enter — готово)".into();
                    }
                    MenuAction::PickProfileImage(slot) => {
                        if !st.profile_picker.is_busy() {
                            st.profile.status_msg = "Обери картинку у вікні вибору...".into();
                            st.profile_picker.open_dialog(slot);
                        }
                    }
                    MenuAction::ResetProfileAvatar => {
                        st.profile.avatar = st.profile.default_avatar.clone();
                        st.profile.avatar_label = "resources/default_avatar.jpg".into();
                        st.profile.avatar_path = None;
                        st.profile.status_msg = "Аватарку скинуто та збережено".into();
                    }
                    MenuAction::ClearProfileShowcase => {
                        st.profile.showcase = None;
                        st.profile.showcase_label = "не вибрано".into();
                        st.profile.showcase_path = None;
                        st.profile.status_msg = "Картинку в профілі прибрано".into();
                    }
                    MenuAction::ResetProfileBg => {
                        st.profile.background_image = None;
                        st.profile.background_label = "колір".into();
                        st.profile.background_path = None;
                        st.settings.reset_color_for(ColorTarget::ProfileBg);
                        st.profile.status_msg = "Фон профілю скинуто".into();
                    }
                    MenuAction::DiscordLogin => st.discord.start_login(),
                    MenuAction::DiscordRefreshRank => st.discord.refresh_rank(),
                    MenuAction::DiscordLogout => st.discord.logout(),
                    MenuAction::PickPaletteColor(_) | MenuAction::SetProfileQuickBgColor(_) => {}
                }
            }
            Interaction::Hovered => {
                *bg = BackgroundColor(if is_discord_btn {
                    DISCORD_HOVER
                } else if is_danger {
                    QUIT_HOVER
                } else if is_active {
                    BTN_ACTIVE_HOVER
                } else {
                    BTN_HOVER
                });
            }
            Interaction::None => {
                *bg = BackgroundColor(if is_discord_btn {
                    DISCORD_NORMAL
                } else if is_danger {
                    QUIT_NORMAL
                } else if is_active {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                });
            }
        }
    }
}

#[derive(SystemParam)]
struct ProfileUiQueries<'w, 's> {
    avatar_q: Query<
        'w,
        's,
        &'static mut ImageNode,
        (
            With<ProfileAvatarImg>,
            Without<MenuLogoImage>,
            Without<ProfileShowcaseImg>,
            Without<ProfileBgImg>,
            Without<EasterEggImageNode>,
        ),
    >,
    showcase_q: Query<
        'w,
        's,
        (&'static mut ImageNode, &'static mut Visibility),
        (
            With<ProfileShowcaseImg>,
            Without<MenuLogoImage>,
            Without<ProfileAvatarImg>,
            Without<ProfileBgImg>,
            Without<ProfileShowcasePlaceholder>,
            Without<EasterEggImageNode>,
        ),
    >,
    showcase_ph_q: Query<
        'w,
        's,
        &'static mut Visibility,
        (
            With<ProfileShowcasePlaceholder>,
            Without<ProfileShowcaseImg>,
            Without<ProfileBgImg>,
        ),
    >,
    bg_img_q: Query<
        'w,
        's,
        (&'static mut ImageNode, &'static mut Visibility),
        (
            With<ProfileBgImg>,
            Without<MenuLogoImage>,
            Without<ProfileAvatarImg>,
            Without<ProfileShowcaseImg>,
            Without<ProfileShowcasePlaceholder>,
            Without<EasterEggImageNode>,
        ),
    >,
    card_bg_q: Query<
        'w,
        's,
        &'static mut BackgroundColor,
        (
            With<ProfileCardBg>,
            Without<UiButtonTag>,
            Without<TargetSwatch>,
            Without<ActiveColorPreview>,
        ),
    >,
    egg_text_q: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<EasterEggTextBlock>,
            Without<EasterEggImageNode>,
            Without<SliderFill>,
            Without<VolumeSliderFill>,
        ),
    >,
    egg_img_q: Query<
        'w,
        's,
        (&'static mut Node, &'static mut ImageNode),
        (
            With<EasterEggImageNode>,
            Without<EasterEggTextBlock>,
            Without<SliderFill>,
            Without<VolumeSliderFill>,
            Without<MenuLogoImage>,
            Without<ProfileAvatarImg>,
            Without<ProfileShowcaseImg>,
            Without<ProfileBgImg>,
        ),
    >,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn sync_menu_ui(
    res: MenuReadResources,
    picker_state: Res<ColorPickerState>,
    mut btn_q: Query<
        (&UiButtonTag, &mut BackgroundColor),
        (
            Without<TargetSwatch>,
            Without<ActiveColorPreview>,
            Without<ProfileCardBg>,
        ),
    >,
    mut text_q: Query<(&UiTextTag, &mut Text, &mut TextColor)>,
    mut logo_img_q: Query<
        &mut ImageNode,
        (
            With<MenuLogoImage>,
            Without<ProfileAvatarImg>,
            Without<ProfileShowcaseImg>,
            Without<ProfileBgImg>,
            Without<EasterEggImageNode>,
        ),
    >,
    mut target_swatch_q: Query<
        (&TargetSwatch, &mut BackgroundColor),
        (
            Without<UiButtonTag>,
            Without<ActiveColorPreview>,
            Without<ProfileCardBg>,
        ),
    >,
    mut active_preview_q: Query<
        &mut BackgroundColor,
        (
            With<ActiveColorPreview>,
            Without<UiButtonTag>,
            Without<TargetSwatch>,
            Without<ProfileCardBg>,
        ),
    >,
    mut slider_fill_q: Query<
        (&SliderFill, &mut Node),
        (
            Without<VolumeSliderFill>,
            Without<EasterEggTextBlock>,
            Without<EasterEggImageNode>,
        ),
    >,
    mut vol_fill_q: Query<
        (&VolumeSliderFill, &mut Node),
        (
            Without<SliderFill>,
            Without<EasterEggTextBlock>,
            Without<EasterEggImageNode>,
        ),
    >,
    mut prof_ui: ProfileUiQueries,
) {
    if !res.settings.is_changed()
        && !res.selected_map.is_changed()
        && !res.lobby.is_changed()
        && !picker_state.is_changed()
        && !res.hitboxes.is_changed()
        && !res.logo_state.is_changed()
        && !res.music_state.is_changed()
        && !res.sounds.is_changed()
        && !res.cfg_state.is_changed()
        && !res.profile.is_changed()
        && !res.discord.is_changed()
    {
        return;
    }

    let settings = &res.settings;
    let active_rgb = settings.rgb_for(picker_state.target);

    for (tag, mut bg) in &mut btn_q {
        let color = match *tag {
            UiButtonTag::Map(m) => {
                if res.selected_map.current == m {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::WeaponRule(r) => {
                if res.lobby.weapon_rule == r {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::LowGravity => {
                if res.lobby.low_gravity {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::HeadshotOnly => {
                if res.lobby.headshot_only {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::TurboSpeed => {
                if res.lobby.turbo_speed {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::Aspect(m) => {
                if settings.aspect_ratio == m {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::Bob => {
                if settings.camera_bob {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::Sound => {
                if settings.sound_enabled {
                    BTN_ACTIVE
                } else {
                    QUIT_NORMAL
                }
            }
            UiButtonTag::AutoBhop => {
                if settings.auto_bhop {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::Hitboxes => {
                if res.hitboxes.show_hitboxes {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::Nametags => {
                if settings.show_nametags {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::StaticCrosshair => {
                if settings.crosshair_static {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::HudFps => {
                if settings.hud_show_fps {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::HudDummy => {
                if settings.hud_show_dummy {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::HudAmmo => {
                if settings.hud_show_ammo {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::HudHints => {
                if settings.hud_show_hints {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::HudCrosshair => {
                if settings.hud_show_crosshair {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::SkyPreset(p) => {
                if settings.sky_preset == p {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::Fog => {
                if settings.fog_mode == FogMode::Off {
                    BTN_NORMAL
                } else {
                    BTN_ACTIVE
                }
            }
            UiButtonTag::Snow => {
                if settings.snow_enabled {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::PickerTarget(t) => {
                if picker_state.target == t {
                    BTN_ACTIVE
                } else {
                    BTN_NORMAL
                }
            }
            UiButtonTag::ProfileNickField => {
                if res.profile.editing == ProfileEditField::Nickname {
                    BTN_ACTIVE
                } else {
                    Color::srgba(0.14, 0.16, 0.20, 0.95)
                }
            }
            UiButtonTag::ProfileBioField => {
                if res.profile.editing == ProfileEditField::Bio {
                    BTN_ACTIVE
                } else {
                    Color::srgba(0.14, 0.16, 0.20, 0.95)
                }
            }
        };
        *bg = BackgroundColor(color);
    }

    for (tag, mut text, mut text_color) in &mut text_q {
        text.0 = match *tag {
            UiTextTag::Bob => if settings.camera_bob { "УВІМК" } else { "ВИМК" }.into(),
            UiTextTag::Sound => if settings.sound_enabled { "УВІМК" } else { "ВИМК" }.into(),
            UiTextTag::MasterVol => format!("{:>3.0}%", settings.master_volume * 100.0),
            UiTextTag::MusicVol => format!("{:>3.0}%", settings.music_volume * 100.0),
            UiTextTag::AutoBhop => if settings.auto_bhop { "УВІМК" } else { "ВИМК" }.into(),
            UiTextTag::Fov => format!("{:.0}°", settings.fov_degrees),
            UiTextTag::Sens => format!("{:.1}", settings.sensitivity),
            UiTextTag::ConfigStatus => format_cfg_status(&res.cfg_state),
            UiTextTag::LogoStatus => format_logo_status(&res.logo_state),
            UiTextTag::MusicStatus => format_music_status(&res.music_state),
            UiTextTag::Hitboxes => if res.hitboxes.show_hitboxes {
                "Хітбокси: УВІМК"
            } else {
                "Хітбокси: ВИМК"
            }
            .into(),
            UiTextTag::Nametags => if settings.show_nametags {
                "Nametag: УВІМК"
            } else {
                "Nametag: ВИМК"
            }
            .into(),
            UiTextTag::StaticCrosshair => if settings.crosshair_static {
                "Приціл: СТАТИЧНИЙ"
            } else {
                "Приціл: ДИНАМІЧНИЙ"
            }
            .into(),
            UiTextTag::SfxLabel(slot) => {
                text_color.0 = if res.sounds.is_custom(slot) {
                    Color::srgb(0.45, 0.98, 0.55)
                } else {
                    Color::srgb(0.80, 0.84, 0.90)
                };
                res.sounds.label_for(slot).to_string()
            }
            UiTextTag::SfxStatus => res.sounds.status_msg.clone(),
            UiTextTag::Fog => format!("Туман: {}", settings.fog_mode.label()),
            UiTextTag::Snow => if settings.snow_enabled {
                "Snow (Сніг): УВІМК"
            } else {
                "Snow (Сніг): ВИМК"
            }
            .into(),
            UiTextTag::PickerHex => format_hex(active_rgb),
            UiTextTag::PickerR => format!("{:>3}", (active_rgb[0] * 255.0).round() as u8),
            UiTextTag::PickerG => format!("{:>3}", (active_rgb[1] * 255.0).round() as u8),
            UiTextTag::PickerB => format!("{:>3}", (active_rgb[2] * 255.0).round() as u8),
            UiTextTag::ProfileNick => format_editable(
                &res.profile.nickname,
                res.profile.editing == ProfileEditField::Nickname,
            ),
            UiTextTag::ProfileBio => format_editable(
                &res.profile.bio,
                res.profile.editing == ProfileEditField::Bio,
            ),
            UiTextTag::ProfileStatus => res.profile.status_msg.clone(),
            UiTextTag::ProfileRankBadge => {
                text_color.0 = rank_color(res.discord.current_rank());
                format!("Ранг: {}", res.discord.current_rank())
            }
            UiTextTag::DiscordHeadline => format_discord_headline(&res.discord),
            UiTextTag::DiscordSubtext => format_discord_subtext(&res.discord),
            UiTextTag::DiscordLoginBtnText => format_discord_login_btn(&res.discord).into(),
        };
    }

    if res.logo_state.is_changed() {
        for mut img in &mut logo_img_q {
            img.image = res.logo_state.handle.clone();
        }
    }

    for (swatch, mut bg) in &mut target_swatch_q {
        let c = settings.rgb_for(swatch.0);
        *bg = BackgroundColor(Color::srgb(c[0], c[1], c[2]));
    }

    if let Ok(mut bg) = active_preview_q.get_single_mut() {
        *bg = BackgroundColor(Color::srgb(active_rgb[0], active_rgb[1], active_rgb[2]));
    }

    for (fill, mut node) in &mut slider_fill_q {
        node.width = Val::Percent(active_rgb[fill.0] * 100.0);
    }

    for (vfill, mut node) in &mut vol_fill_q {
        let pct = match vfill.0 {
            VolumeSliderKind::Master => settings.master_volume * 100.0,
            VolumeSliderKind::Music => settings.music_volume * 100.0,
        };
        node.width = Val::Percent(pct);
    }

    // Живе оновлення картинок і фону на сторінці Профілю
    if let Ok(mut av) = prof_ui.avatar_q.get_single_mut() {
        av.image = res.profile.avatar.clone();
    }
    if let Ok((mut sc_img, mut sc_vis)) = prof_ui.showcase_q.get_single_mut() {
        match &res.profile.showcase {
            Some(h) => {
                sc_img.image = h.clone();
                *sc_vis = Visibility::Inherited;
            }
            None => *sc_vis = Visibility::Hidden,
        }
    }
    if let Ok(mut ph_vis) = prof_ui.showcase_ph_q.get_single_mut() {
        *ph_vis = if res.profile.showcase.is_some() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    if let Ok((mut bg_img, mut bg_vis)) = prof_ui.bg_img_q.get_single_mut() {
        match &res.profile.background_image {
            Some(h) => {
                bg_img.image = h.clone();
                *bg_vis = Visibility::Inherited;
            }
            None => *bg_vis = Visibility::Hidden,
        }
    }
    if let Ok(mut card_bg) = prof_ui.card_bg_q.get_single_mut() {
        let c = settings.profile_bg_rgb;
        *card_bg = BackgroundColor(Color::srgb(c[0], c[1], c[2]));
    }

    // Живе перемикання пасхалки <femboy> -> resources/poshalochka.jpg
    let egg_on = res.discord.is_femboy_easter_egg() && res.discord.easter_egg_image.is_some();
    for mut node in &mut prof_ui.egg_text_q {
        node.display = if egg_on { Display::None } else { Display::Flex };
    }
    for (mut node, mut img) in &mut prof_ui.egg_img_q {
        node.display = if egg_on { Display::Flex } else { Display::None };
        if let Some(ref handle) = res.discord.easter_egg_image {
            img.image = handle.clone();
        }
    }
}
