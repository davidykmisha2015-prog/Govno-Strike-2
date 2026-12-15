use crate::audio::SoundEffects;
use crate::buy_menu::BuyMenuState;
use crate::dummy::{intersect_ray_obb, Dummy, DummyStats, Hitbox, HitboxZone};
use crate::lobby::LobbyConfig;
use crate::map::{intersect_ray_aabb, MapColliders, SelectedMap, MAP_HALF_SIZE};
use crate::menu::GameState;
use crate::player::{CursorLockState, Player, PlayerCamera};
use crate::profile::ProfileData;
use crate::settings::GameSettings;
use bevy::ecs::system::SystemParam;
use bevy::input::mouse::MouseWheel;
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;

const SILENCER_TOGGLE_DURATION: f32 = 0.45;
const BURST_INTERVAL: f32 = 0.055;
const MAX_BULLET_HOLES: usize = 40;

pub struct WeaponPlugin;

impl Plugin for WeaponPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WeaponState>()
            .init_resource::<HitmarkerState>()
            .init_resource::<SpreadRng>()
            .add_systems(Startup, init_weapon_fx_assets)
            .add_systems(PostStartup, spawn_weapon_viewmodels)
            .add_systems(OnExit(GameState::Playing), reset_transient_weapon_state)
            .add_systems(
                Update,
                (
                    sync_hands_material_color,
                    sync_weapon_skin_colors,
                    clear_bullet_holes_on_map_change,
                ),
            )
            .add_systems(
                Update,
                (
                    handle_weapon_switch,
                    update_weapon_timers,
                    weapon_input_and_shoot,
                    sync_weapon_model_visibility,
                    update_weapon_viewmodel,
                    update_ephemeral_fx,
                    limit_bullet_holes,
                )
                    .chain()
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WeaponKind {
    UspS,
    Glock17,
    Ak47,
    Awp,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WeaponSlot {
    Primary,
    Secondary,
}

#[derive(Clone, Copy, Debug)]
pub struct WeaponSpec {
    pub name: &'static str,
    pub slot: WeaponSlot,
    pub mag_size: u32,
    pub fire_cooldown: f32,
    pub reload_duration: f32,
    pub automatic: bool,
    pub damage_head: i32,
    pub damage_body: i32,
    pub damage_limb: i32,
    pub base_spread: f32,
    pub move_spread: f32,
    pub air_spread: f32,
    pub bloom_per_shot: f32,
    pub pitch_kick: f32,
    pub yaw_kick: f32,
    pub muzzle_z: f32,
}

impl WeaponSpec {
    pub fn damage_for(self, zone: HitboxZone) -> i32 {
        match zone {
            HitboxZone::Head => self.damage_head,
            HitboxZone::Body => self.damage_body,
            HitboxZone::Limb => self.damage_limb,
        }
    }
}

impl WeaponKind {
    pub fn spec(self) -> WeaponSpec {
        match self {
            WeaponKind::UspS => WeaponSpec {
                name: "USP-S",
                slot: WeaponSlot::Secondary,
                mag_size: 12,
                fire_cooldown: 0.16,
                reload_duration: 1.15,
                automatic: false,
                damage_head: 100,
                damage_body: 35,
                damage_limb: 25,
                base_spread: 0.002,
                move_spread: 0.022,
                air_spread: 0.065,
                bloom_per_shot: 0.35,
                pitch_kick: 0.015,
                yaw_kick: 0.004,
                muzzle_z: -0.29,
            },
            WeaponKind::Glock17 => WeaponSpec {
                name: "Glock-17",
                slot: WeaponSlot::Secondary,
                mag_size: 20,
                fire_cooldown: 0.13,
                reload_duration: 1.10,
                automatic: false,
                damage_head: 100,
                damage_body: 28,
                damage_limb: 20,
                base_spread: 0.004,
                move_spread: 0.018,
                air_spread: 0.055,
                bloom_per_shot: 0.30,
                pitch_kick: 0.013,
                yaw_kick: 0.005,
                muzzle_z: -0.14,
            },
            WeaponKind::Ak47 => WeaponSpec {
                name: "AK-47",
                slot: WeaponSlot::Primary,
                mag_size: 30,
                fire_cooldown: 0.10, // 600 RPM як у CS2
                reload_duration: 1.75,
                automatic: true,
                damage_head: 110, // легендарний ваншот в голову
                damage_body: 36,
                damage_limb: 26,
                base_spread: 0.003,
                move_spread: 0.048,
                air_spread: 0.095,
                bloom_per_shot: 0.38,
                pitch_kick: 0.026,
                yaw_kick: 0.014,
                muzzle_z: -0.58,
            },
            WeaponKind::Awp => WeaponSpec {
                name: "AWP",
                slot: WeaponSlot::Primary,
                mag_size: 5, // 5 патронів як у CS2
                fire_cooldown: 1.45,
                reload_duration: 2.25,
                automatic: false,
                damage_head: 450,
                damage_body: 115, // ваншот у торс
                damage_limb: 85,  // легендарні 85 в ногу
                base_spread: 0.0004,
                move_spread: 0.065,
                air_spread: 0.12,
                bloom_per_shot: 0.6,
                pitch_kick: 0.065,
                yaw_kick: 0.010,
                muzzle_z: -0.78,
            },
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct WeaponInstance {
    pub kind: WeaponKind,
    pub ammo: u32,
    pub silenced: bool,
    pub burst_mode: bool,
}

impl WeaponInstance {
    pub fn new(kind: WeaponKind) -> Self {
        Self {
            kind,
            ammo: kind.spec().mag_size,
            silenced: kind == WeaponKind::UspS,
            burst_mode: false,
        }
    }
}

#[derive(Resource)]
pub struct WeaponState {
    pub primary: Option<WeaponInstance>,
    pub secondary: WeaponInstance,
    pub active_slot: WeaponSlot,
    pub fire_cooldown: f32,
    pub reload_timer: f32,
    pub silencer_timer: f32,
    pub burst_remaining: u8,
    pub burst_timer: f32,
    pub scope_level: u8,
    pub recoil_kick: f32,
    pub recoil_bloom: f32,
}

impl Default for WeaponState {
    fn default() -> Self {
        Self {
            primary: None,
            secondary: WeaponInstance::new(WeaponKind::UspS),
            active_slot: WeaponSlot::Secondary,
            fire_cooldown: 0.0,
            reload_timer: 0.0,
            silencer_timer: 0.0,
            burst_remaining: 0,
            burst_timer: 0.0,
            scope_level: 0,
            recoil_kick: 0.0,
            recoil_bloom: 0.0,
        }
    }
}

impl WeaponState {
    pub fn active(&self) -> &WeaponInstance {
        match self.active_slot {
            WeaponSlot::Primary => self.primary.as_ref().unwrap_or(&self.secondary),
            WeaponSlot::Secondary => &self.secondary,
        }
    }

    pub fn active_mut(&mut self) -> &mut WeaponInstance {
        match self.active_slot {
            WeaponSlot::Primary => {
                if self.primary.is_some() {
                    self.primary.as_mut().unwrap()
                } else {
                    &mut self.secondary
                }
            }
            WeaponSlot::Secondary => &mut self.secondary,
        }
    }

    pub fn active_kind(&self) -> WeaponKind {
        self.active().kind
    }

    pub fn active_spec(&self) -> WeaponSpec {
        self.active_kind().spec()
    }

    pub fn buy_weapon(&mut self, kind: WeaponKind) {
        let instance = WeaponInstance::new(kind);
        match kind.spec().slot {
            WeaponSlot::Primary => {
                self.primary = Some(instance);
                self.active_slot = WeaponSlot::Primary;
            }
            WeaponSlot::Secondary => {
                self.secondary = instance;
                self.active_slot = WeaponSlot::Secondary;
            }
        }
        self.cancel_actions();
        self.fire_cooldown = 0.22;
    }

    pub fn enforce_only_weapon(&mut self, kind: WeaponKind) {
        let instance = WeaponInstance::new(kind);
        match kind.spec().slot {
            WeaponSlot::Primary => {
                self.primary = Some(instance);
                self.active_slot = WeaponSlot::Primary;
            }
            WeaponSlot::Secondary => {
                self.primary = None;
                self.secondary = instance;
                self.active_slot = WeaponSlot::Secondary;
            }
        }
        self.cancel_actions();
        self.fire_cooldown = 0.15;
    }

    pub fn switch_slot(&mut self, slot: WeaponSlot) {
        if slot == self.active_slot {
            return;
        }
        if slot == WeaponSlot::Primary && self.primary.is_none() {
            return;
        }
        self.active_slot = slot;
        self.cancel_actions();
        self.fire_cooldown = 0.22;
    }

    pub fn toggle_slot(&mut self) {
        let target = match self.active_slot {
            WeaponSlot::Primary => WeaponSlot::Secondary,
            WeaponSlot::Secondary => WeaponSlot::Primary,
        };
        self.switch_slot(target);
    }

    pub fn cancel_actions(&mut self) {
        self.reload_timer = 0.0;
        self.silencer_timer = 0.0;
        self.burst_remaining = 0;
        self.burst_timer = 0.0;
        self.scope_level = 0;
        self.recoil_bloom = 0.0;
    }

    pub fn scope_fov_multiplier(&self) -> f32 {
        match self.scope_level {
            1 => 0.42,
            2 => 0.18,
            _ => 1.0,
        }
    }

    pub fn scope_sens_multiplier(&self) -> f32 {
        match self.scope_level {
            1 => 0.45,
            2 => 0.22,
            _ => 1.0,
        }
    }

    pub fn status_tag(&self) -> &'static str {
        let inst = self.active();
        match inst.kind {
            WeaponKind::UspS => {
                if self.silencer_timer > 0.0 {
                    "SILENCER..."
                } else if inst.silenced {
                    "SILENCED"
                } else {
                    "LOUD"
                }
            }
            WeaponKind::Glock17 => {
                if inst.burst_mode {
                    "BURST x3"
                } else {
                    "SEMI"
                }
            }
            WeaponKind::Ak47 => "AUTO",
            WeaponKind::Awp => match self.scope_level {
                1 => "ZOOM 1x",
                2 => "ZOOM 2x",
                _ => "BOLT",
            },
        }
    }
}

#[derive(Resource, Default)]
pub struct HitmarkerState {
    pub timer: f32,
    pub is_headshot: bool,
}

#[derive(Resource)]
struct SpreadRng(u32);

impl Default for SpreadRng {
    fn default() -> Self {
        Self(0xCAFE_BABE)
    }
}

impl SpreadRng {
    fn next_signed(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        let u = (self.0 >> 8) as f32 / ((1u32 << 24) as f32);
        u * 2.0 - 1.0
    }
}

#[derive(Resource)]
struct HandsMaterial(Handle<StandardMaterial>);

#[derive(Resource)]
struct WeaponSkinMaterials {
    dark_metal: Handle<StandardMaterial>,
    gunmetal: Handle<StandardMaterial>,
    polymer: Handle<StandardMaterial>,
    usp_skin: Handle<StandardMaterial>,
    glock_skin: Handle<StandardMaterial>,
    ak_skin: Handle<StandardMaterial>,
    awp_skin: Handle<StandardMaterial>,
}

const DEFAULT_DARK_METAL: Color = Color::srgb(0.14, 0.15, 0.17);
const DEFAULT_GUNMETAL: Color = Color::srgb(0.20, 0.21, 0.23);
const DEFAULT_POLYMER: Color = Color::srgb(0.08, 0.08, 0.09);
const DEFAULT_USP_SKIN: Color = Color::srgb(0.14, 0.15, 0.17);
const DEFAULT_GLOCK_SKIN: Color = Color::srgb(0.20, 0.21, 0.23);
const DEFAULT_AK_SKIN: Color = Color::srgb(0.50, 0.27, 0.12);
const DEFAULT_AWP_SKIN: Color = Color::srgb(0.22, 0.34, 0.19);

#[derive(Resource)]
struct WeaponFxAssets {
    tracer_mesh: Handle<Mesh>,
    tracer_mat_hit: Handle<StandardMaterial>,
    tracer_mat_miss: Handle<StandardMaterial>,
    hole_mesh: Handle<Mesh>,
    hole_mat: Handle<StandardMaterial>,
}

fn init_weapon_fx_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(WeaponFxAssets {
        tracer_mesh: meshes.add(Cylinder::new(0.006, 1.0)),
        tracer_mat_hit: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.85, 0.25),
            emissive: LinearRgba::new(2.5, 2.0, 0.8, 1.0),
            unlit: true,
            ..default()
        }),
        tracer_mat_miss: materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.95, 0.75),
            emissive: LinearRgba::new(2.0, 1.8, 0.9, 1.0),
            unlit: true,
            ..default()
        }),
        hole_mesh: meshes.add(Sphere::new(0.04)),
        hole_mat: materials.add(StandardMaterial {
            base_color: Color::srgb(0.06, 0.06, 0.06),
            perceptual_roughness: 1.0,
            ..default()
        }),
    });
}

#[derive(Component)]
struct WeaponViewmodel;

#[derive(Component)]
struct WeaponModelRoot(WeaponKind);

#[derive(Component)]
struct UspSlide;

#[derive(Component)]
struct UspSilencer;

#[derive(Component)]
struct MuzzleFlash {
    timer: f32,
}

#[derive(Component)]
pub struct EphemeralFx {
    pub timer: f32,
}

#[derive(Component)]
struct BulletHole;

fn spawn_weapon_viewmodels(
    mut commands: Commands,
    settings: Res<GameSettings>,
    cam_query: Query<Entity, With<PlayerCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok(cam_entity) = cam_query.get_single() else {
        return;
    };

    let hands_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(
            settings.hands_rgb[0],
            settings.hands_rgb[1],
            settings.hands_rgb[2],
        ),
        metallic: 0.05,
        perceptual_roughness: 0.72,
        ..default()
    });
    commands.insert_resource(HandsMaterial(hands_mat.clone()));

    let sleeve_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.14, 0.16, 0.19),
        perceptual_roughness: 0.9,
        ..default()
    });

    let dark_metal = materials.add(StandardMaterial {
        base_color: DEFAULT_DARK_METAL,
        metallic: 0.65,
        perceptual_roughness: 0.38,
        ..default()
    });
    let gunmetal = materials.add(StandardMaterial {
        base_color: DEFAULT_GUNMETAL,
        metallic: 0.7,
        perceptual_roughness: 0.35,
        ..default()
    });
    let polymer = materials.add(StandardMaterial {
        base_color: DEFAULT_POLYMER,
        metallic: 0.1,
        perceptual_roughness: 0.85,
        ..default()
    });

    // Усі матеріали зброї — при виборі кольору фарбується ВСЯ зброя повністю
    let usp_skin = materials.add(StandardMaterial {
        base_color: DEFAULT_USP_SKIN,
        metallic: 0.55,
        perceptual_roughness: 0.38,
        ..default()
    });
    let glock_skin = materials.add(StandardMaterial {
        base_color: DEFAULT_GLOCK_SKIN,
        metallic: 0.55,
        perceptual_roughness: 0.38,
        ..default()
    });
    let ak_skin = materials.add(StandardMaterial {
        base_color: DEFAULT_AK_SKIN,
        metallic: 0.15,
        perceptual_roughness: 0.62,
        ..default()
    });
    let awp_skin = materials.add(StandardMaterial {
        base_color: DEFAULT_AWP_SKIN,
        metallic: 0.18,
        perceptual_roughness: 0.55,
        ..default()
    });
    commands.insert_resource(WeaponSkinMaterials {
        dark_metal: dark_metal.clone(),
        gunmetal: gunmetal.clone(),
        polymer: polymer.clone(),
        usp_skin: usp_skin.clone(),
        glock_skin: glock_skin.clone(),
        ak_skin: ak_skin.clone(),
        awp_skin: awp_skin.clone(),
    });
    let lens_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.15, 0.45, 0.85),
        emissive: LinearRgba::new(0.1, 0.3, 0.7, 1.0),
        metallic: 0.8,
        perceptual_roughness: 0.1,
        ..default()
    });
    let sight_dot_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.2, 1.0, 0.3),
        emissive: LinearRgba::new(0.2, 2.5, 0.3, 1.0),
        ..default()
    });
    let flash_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(1.0, 0.85, 0.3),
        emissive: LinearRgba::new(6.0, 4.0, 0.8, 1.0),
        unlit: true,
        ..default()
    });

    commands.entity(cam_entity).with_children(|cam| {
        cam.spawn((
            WeaponViewmodel,
            Transform::from_xyz(0.22, -0.20, -0.42),
            Visibility::Visible,
        ))
        .with_children(|gun| {
            // === 1. USP-S ===
            gun.spawn((
                WeaponModelRoot(WeaponKind::UspS),
                Transform::default(),
                Visibility::Visible,
            ))
            .with_children(|usp| {
                usp.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.034, 0.024, 0.21))),
                    MeshMaterial3d(polymer.clone()),
                    Transform::from_xyz(0.0, -0.008, 0.0),
                    NotShadowCaster,
                ));
                usp.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.032, 0.115, 0.048))),
                    MeshMaterial3d(polymer.clone()),
                    Transform::from_xyz(0.0, -0.068, 0.072)
                        .with_rotation(Quat::from_rotation_x(0.22)),
                    NotShadowCaster,
                ));
                usp.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.016, 0.030, 0.045))),
                    MeshMaterial3d(polymer.clone()),
                    Transform::from_xyz(0.0, -0.032, 0.018),
                    NotShadowCaster,
                ));
                usp.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.036, 0.032, 0.215))),
                    MeshMaterial3d(usp_skin.clone()),
                    Transform::from_xyz(0.0, 0.018, 0.0),
                    UspSlide,
                    NotShadowCaster,
                ))
                .with_children(|slide| {
                    for x in [-0.010_f32, 0.010] {
                        slide.spawn((
                            Mesh3d(meshes.add(Cuboid::new(0.006, 0.008, 0.006))),
                            MeshMaterial3d(dark_metal.clone()),
                            Transform::from_xyz(x, 0.019, 0.095),
                            NotShadowCaster,
                        ));
                        slide.spawn((
                            Mesh3d(meshes.add(Cuboid::new(0.003, 0.003, 0.002))),
                            MeshMaterial3d(sight_dot_mat.clone()),
                            Transform::from_xyz(x, 0.019, 0.099),
                            NotShadowCaster,
                        ));
                    }
                    slide.spawn((
                        Mesh3d(meshes.add(Cuboid::new(0.005, 0.009, 0.006))),
                        MeshMaterial3d(dark_metal.clone()),
                        Transform::from_xyz(0.0, 0.019, -0.098),
                        NotShadowCaster,
                    ));
                    slide.spawn((
                        Mesh3d(meshes.add(Cuboid::new(0.003, 0.003, 0.002))),
                        MeshMaterial3d(sight_dot_mat.clone()),
                        Transform::from_xyz(0.0, 0.020, -0.094),
                        NotShadowCaster,
                    ));
                });
                usp.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.0155, 0.175))),
                    MeshMaterial3d(usp_skin),
                    Transform::from_xyz(0.0, 0.018, -0.192)
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                    UspSilencer,
                    NotShadowCaster,
                ));
                spawn_pistol_hands(usp, &mut meshes, &hands_mat, &sleeve_mat);
            });

            // === 2. GLOCK-17 ===
            gun.spawn((
                WeaponModelRoot(WeaponKind::Glock17),
                Transform::default(),
                Visibility::Hidden,
            ))
            .with_children(|glock| {
                // Полімерна нижня рамка
                glock.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.032, 0.022, 0.195))),
                    MeshMaterial3d(polymer.clone()),
                    Transform::from_xyz(0.0, -0.006, 0.005),
                    NotShadowCaster,
                ));
                // Фірмова нахилена рукоятка Glock
                glock.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.030, 0.115, 0.048))),
                    MeshMaterial3d(polymer.clone()),
                    Transform::from_xyz(0.0, -0.066, 0.068)
                        .with_rotation(Quat::from_rotation_x(0.28)),
                    NotShadowCaster,
                ));
                // Квадратний затвор Glock
                glock.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.034, 0.030, 0.200))),
                    MeshMaterial3d(glock_skin),
                    Transform::from_xyz(0.0, 0.018, 0.002),
                    NotShadowCaster,
                ));
                // Біла/зелена мушка
                glock.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.006, 0.007, 0.007))),
                    MeshMaterial3d(sight_dot_mat.clone()),
                    Transform::from_xyz(0.0, 0.035, -0.090),
                    NotShadowCaster,
                ));
                spawn_pistol_hands(glock, &mut meshes, &hands_mat, &sleeve_mat);
            });

            // === 3. AK-47 ===
            gun.spawn((
                WeaponModelRoot(WeaponKind::Ak47),
                Transform::from_xyz(0.0, -0.02, -0.04),
                Visibility::Hidden,
            ))
            .with_children(|ak| {
                // Металева ствольна коробка
                ak.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.044, 0.062, 0.28))),
                    MeshMaterial3d(dark_metal.clone()),
                    Transform::from_xyz(0.0, 0.005, 0.0),
                    NotShadowCaster,
                ));
                // Дерев'яний/скін приклад
                ak.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.040, 0.072, 0.20))),
                    MeshMaterial3d(ak_skin.clone()),
                    Transform::from_xyz(0.0, -0.015, 0.22)
                        .with_rotation(Quat::from_rotation_x(-0.08)),
                    NotShadowCaster,
                ));
                // Пістолетна рукоятка
                ak.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.032, 0.11, 0.042))),
                    MeshMaterial3d(ak_skin.clone()),
                    Transform::from_xyz(0.0, -0.075, 0.085)
                        .with_rotation(Quat::from_rotation_x(0.28)),
                    NotShadowCaster,
                ));
                // Цівка
                ak.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.042, 0.052, 0.19))),
                    MeshMaterial3d(ak_skin),
                    Transform::from_xyz(0.0, 0.006, -0.23),
                    NotShadowCaster,
                ));
                // Довгий ствол
                ak.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.011, 0.34))),
                    MeshMaterial3d(gunmetal.clone()),
                    Transform::from_xyz(0.0, 0.006, -0.40)
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                    NotShadowCaster,
                ));
                // Газова трубка над стволом
                ak.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.009, 0.18))),
                    MeshMaterial3d(dark_metal.clone()),
                    Transform::from_xyz(0.0, 0.028, -0.32)
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                    NotShadowCaster,
                ));
                // Фірмова передня мушка AK
                ak.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.010, 0.036, 0.014))),
                    MeshMaterial3d(dark_metal.clone()),
                    Transform::from_xyz(0.0, 0.026, -0.52),
                    NotShadowCaster,
                ));
                // Вигнутий магазин AK-47 (дві секції під кутом)
                ak.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.030, 0.11, 0.058))),
                    MeshMaterial3d(polymer.clone()),
                    Transform::from_xyz(0.0, -0.075, -0.065)
                        .with_rotation(Quat::from_rotation_x(-0.18)),
                    NotShadowCaster,
                ));
                ak.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.029, 0.095, 0.056))),
                    MeshMaterial3d(polymer.clone()),
                    Transform::from_xyz(0.0, -0.16, -0.095)
                        .with_rotation(Quat::from_rotation_x(-0.38)),
                    NotShadowCaster,
                ));
                spawn_rifle_hands(ak, &mut meshes, &hands_mat, &sleeve_mat, -0.22);
            });

            // === 4. AWP ===
            gun.spawn((
                WeaponModelRoot(WeaponKind::Awp),
                Transform::from_xyz(0.0, -0.02, -0.06),
                Visibility::Hidden,
            ))
            .with_children(|awp| {
                // Шасі AWP
                awp.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.048, 0.066, 0.44))),
                    MeshMaterial3d(awp_skin.clone()),
                    Transform::from_xyz(0.0, -0.006, -0.05),
                    NotShadowCaster,
                ));
                // Приклад AWP
                awp.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.044, 0.088, 0.22))),
                    MeshMaterial3d(awp_skin),
                    Transform::from_xyz(0.0, -0.020, 0.24),
                    NotShadowCaster,
                ));
                // Верхній чорний ресивер
                awp.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.040, 0.034, 0.26))),
                    MeshMaterial3d(dark_metal.clone()),
                    Transform::from_xyz(0.0, 0.036, 0.02),
                    NotShadowCaster,
                ));
                // Рукоятка болтового затвора праворуч
                awp.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.045, 0.012, 0.012))),
                    MeshMaterial3d(gunmetal.clone()),
                    Transform::from_xyz(0.036, 0.034, 0.06),
                    NotShadowCaster,
                ));
                // Дуже довгий важкий ствол
                awp.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.015, 0.52))),
                    MeshMaterial3d(gunmetal.clone()),
                    Transform::from_xyz(0.0, 0.030, -0.45)
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                    NotShadowCaster,
                ));
                // Широке дульне гальмо
                awp.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.034, 0.028, 0.065))),
                    MeshMaterial3d(dark_metal.clone()),
                    Transform::from_xyz(0.0, 0.030, -0.71),
                    NotShadowCaster,
                ));
                // Оптичний приціл (труба + 2 кільця + лінза)
                for z in [-0.04_f32, 0.06] {
                    awp.spawn((
                        Mesh3d(meshes.add(Cuboid::new(0.020, 0.030, 0.018))),
                        MeshMaterial3d(polymer.clone()),
                        Transform::from_xyz(0.0, 0.062, z),
                        NotShadowCaster,
                    ));
                }
                awp.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.019, 0.28))),
                    MeshMaterial3d(dark_metal.clone()),
                    Transform::from_xyz(0.0, 0.084, 0.0)
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                    NotShadowCaster,
                ));
                // Широкий об'єктив спереду
                awp.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.027, 0.065))),
                    MeshMaterial3d(dark_metal),
                    Transform::from_xyz(0.0, 0.084, -0.145)
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                    NotShadowCaster,
                ));
                // Задня синя лінза прицілу
                awp.spawn((
                    Mesh3d(meshes.add(Cylinder::new(0.016, 0.008))),
                    MeshMaterial3d(lens_mat),
                    Transform::from_xyz(0.0, 0.084, 0.142)
                        .with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
                    NotShadowCaster,
                ));
                // Магазин
                awp.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.034, 0.085, 0.075))),
                    MeshMaterial3d(polymer),
                    Transform::from_xyz(0.0, -0.055, -0.02),
                    NotShadowCaster,
                ));
                spawn_rifle_hands(awp, &mut meshes, &hands_mat, &sleeve_mat, -0.18);
            });

            // Спільний спалах пострілу (позиціонується під активний ствол)
            gun.spawn((
                Mesh3d(meshes.add(Sphere::new(0.032))),
                MeshMaterial3d(flash_mat),
                Transform::from_xyz(0.0, 0.018, -0.29),
                Visibility::Hidden,
                MuzzleFlash { timer: 0.0 },
                NotShadowCaster,
            ));
        });
    });
}

/// Будує суцільний 3D-сегмент руки точно від точки `start` до `end` без жодних розривів.
fn spawn_limb_segment(
    parent: &mut ChildBuilder,
    meshes: &mut Assets<Mesh>,
    mat: &Handle<StandardMaterial>,
    start: Vec3,
    end: Vec3,
    thickness: f32,
) {
    let delta = end - start;
    let len = delta.length();
    if len < 1e-4 {
        return;
    }
    let mid = (start + end) * 0.5;
    let rot = Quat::from_rotation_arc(Vec3::Z, delta / len);
    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(thickness, thickness, len))),
        MeshMaterial3d(mat.clone()),
        Transform::from_translation(mid).with_rotation(rot),
        NotShadowCaster,
    ));
}

fn spawn_pistol_hands(
    parent: &mut ChildBuilder,
    meshes: &mut Assets<Mesh>,
    hands_mat: &Handle<StandardMaterial>,
    sleeve_mat: &Handle<StandardMaterial>,
) {
    // Права рука: плече/лікоть -> зап'ястя -> кисть на рукоятці
    let r_hand = Vec3::new(0.004, -0.064, 0.074);
    let r_wrist = Vec3::new(0.055, -0.115, 0.25);
    let r_elbow = Vec3::new(0.11, -0.18, 0.44);

    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.054, 0.066, 0.068))),
        MeshMaterial3d(hands_mat.clone()),
        Transform::from_translation(r_hand),
        NotShadowCaster,
    ));
    spawn_limb_segment(parent, meshes, hands_mat, r_wrist, r_hand, 0.058);
    spawn_limb_segment(parent, meshes, sleeve_mat, r_elbow, r_wrist, 0.070);

    // Ліва рука: підтримує рукоятку знизу-зліва -> тягнеться до лівого нижнього кута камери
    let l_hand = Vec3::new(-0.020, -0.074, 0.064);
    let l_wrist = Vec3::new(-0.155, -0.140, 0.22);
    let l_elbow = Vec3::new(-0.30, -0.21, 0.40);

    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.052, 0.058, 0.064))),
        MeshMaterial3d(hands_mat.clone()),
        Transform::from_translation(l_hand),
        NotShadowCaster,
    ));
    spawn_limb_segment(parent, meshes, hands_mat, l_wrist, l_hand, 0.056);
    spawn_limb_segment(parent, meshes, sleeve_mat, l_elbow, l_wrist, 0.068);
}

fn spawn_rifle_hands(
    parent: &mut ChildBuilder,
    meshes: &mut Assets<Mesh>,
    hands_mat: &Handle<StandardMaterial>,
    sleeve_mat: &Handle<StandardMaterial>,
    left_hand_z: f32,
) {
    // Права рука на пістолетній рукоятці
    let r_hand = Vec3::new(0.005, -0.072, 0.088);
    let r_wrist = Vec3::new(0.065, -0.130, 0.26);
    let r_elbow = Vec3::new(0.13, -0.20, 0.45);

    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.056, 0.068, 0.068))),
        MeshMaterial3d(hands_mat.clone()),
        Transform::from_translation(r_hand),
        NotShadowCaster,
    ));
    spawn_limb_segment(parent, meshes, hands_mat, r_wrist, r_hand, 0.060);
    spawn_limb_segment(parent, meshes, sleeve_mat, r_elbow, r_wrist, 0.072);

    // Ліва рука обхоплює цівку спереду і суцільно йде до лівого ліктя
    let l_hand = Vec3::new(-0.010, -0.036, left_hand_z);
    let l_wrist = Vec3::new(-0.145, -0.115, left_hand_z + 0.22);
    let l_elbow = Vec3::new(-0.31, -0.21, left_hand_z + 0.46);

    parent.spawn((
        Mesh3d(meshes.add(Cuboid::new(0.058, 0.056, 0.074))),
        MeshMaterial3d(hands_mat.clone()),
        Transform::from_translation(l_hand),
        NotShadowCaster,
    ));
    spawn_limb_segment(parent, meshes, hands_mat, l_wrist, l_hand, 0.058);
    spawn_limb_segment(parent, meshes, sleeve_mat, l_elbow, l_wrist, 0.070);
}

fn sync_hands_material_color(
    settings: Res<GameSettings>,
    hands_mat: Option<Res<HandsMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !settings.is_changed() {
        return;
    }
    let Some(hands_mat) = hands_mat else {
        return;
    };
    if let Some(mat) = materials.get_mut(&hands_mat.0) {
        mat.base_color = Color::srgb(
            settings.hands_rgb[0],
            settings.hands_rgb[1],
            settings.hands_rgb[2],
        );
    }
}

fn sync_weapon_skin_colors(
    settings: Res<GameSettings>,
    skins: Option<Res<WeaponSkinMaterials>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if !settings.is_changed() {
        return;
    }
    let Some(skins) = skins else {
        return;
    };

    let full = settings
        .weapon_skin_rgb
        .map(|[r, g, b]| Color::srgb(r, g, b));
    let shade = settings
        .weapon_skin_rgb
        .map(|[r, g, b]| Color::srgb(r * 0.85, g * 0.85, b * 0.85));

    let pairs = [
        (&skins.dark_metal, shade.unwrap_or(DEFAULT_DARK_METAL)),
        (&skins.gunmetal, full.unwrap_or(DEFAULT_GUNMETAL)),
        (&skins.polymer, shade.unwrap_or(DEFAULT_POLYMER)),
        (&skins.usp_skin, full.unwrap_or(DEFAULT_USP_SKIN)),
        (&skins.glock_skin, full.unwrap_or(DEFAULT_GLOCK_SKIN)),
        (&skins.ak_skin, full.unwrap_or(DEFAULT_AK_SKIN)),
        (&skins.awp_skin, full.unwrap_or(DEFAULT_AWP_SKIN)),
    ];
    for (handle, color) in pairs {
        if let Some(mat) = materials.get_mut(handle) {
            mat.base_color = color;
        }
    }
}

fn reset_transient_weapon_state(mut weapon: ResMut<WeaponState>) {
    weapon.cancel_actions();
}

fn handle_weapon_switch(
    keys: Res<ButtonInput<KeyCode>>,
    mut wheel_events: EventReader<MouseWheel>,
    buy_menu: Res<BuyMenuState>,
    lobby: Res<LobbyConfig>,
    lock_state: Res<CursorLockState>,
    mut weapon: ResMut<WeaponState>,
) {
    if buy_menu.open || !lock_state.locked || lobby.weapon_rule.forced_weapon().is_some() {
        wheel_events.clear();
        return;
    }

    if keys.just_pressed(KeyCode::Digit1) {
        weapon.switch_slot(WeaponSlot::Primary);
    } else if keys.just_pressed(KeyCode::Digit2) {
        weapon.switch_slot(WeaponSlot::Secondary);
    } else if keys.just_pressed(KeyCode::KeyQ) {
        weapon.toggle_slot();
    }

    let mut scrolled = false;
    for ev in wheel_events.read() {
        if ev.y.abs() > 0.0 {
            scrolled = true;
        }
    }
    if scrolled {
        weapon.toggle_slot();
    }
}

fn update_weapon_timers(
    time: Res<Time>,
    mut weapon: ResMut<WeaponState>,
    mut hitmarker: ResMut<HitmarkerState>,
    mut muzzle_query: Query<
        (&mut MuzzleFlash, &mut Visibility, &mut Transform),
        Without<UspSilencer>,
    >,
    mut silencer_query: Query<&mut Visibility, With<UspSilencer>>,
) {
    let dt = time.delta_secs();

    if weapon.fire_cooldown > 0.0 {
        weapon.fire_cooldown = (weapon.fire_cooldown - dt).max(0.0);
    }
    if weapon.burst_timer > 0.0 {
        weapon.burst_timer = (weapon.burst_timer - dt).max(0.0);
    }
    if hitmarker.timer > 0.0 {
        hitmarker.timer = (hitmarker.timer - dt).max(0.0);
    }

    // Завершення перезарядки
    if weapon.reload_timer > 0.0 {
        weapon.reload_timer -= dt;
        if weapon.reload_timer <= 0.0 {
            weapon.reload_timer = 0.0;
            let mag = weapon.active_spec().mag_size;
            weapon.active_mut().ammo = mag;
        }
    }

    // Завершення перемикання глушника USP-S
    if weapon.silencer_timer > 0.0 {
        weapon.silencer_timer -= dt;
        if weapon.silencer_timer <= 0.0 {
            weapon.silencer_timer = 0.0;
            if weapon.active_kind() == WeaponKind::UspS {
                let new_silenced = !weapon.active().silenced;
                weapon.active_mut().silenced = new_silenced;
            }
        }
    }

    // Синхронізація видимості глушника USP-S
    if let Ok(mut vis) = silencer_query.get_single_mut() {
        let usp_silenced = weapon.secondary.kind == WeaponKind::UspS && weapon.secondary.silenced;
        *vis = if usp_silenced {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }

    weapon.recoil_kick = (weapon.recoil_kick - dt * 10.5).max(0.0);
    weapon.recoil_bloom = (weapon.recoil_bloom - dt * 3.8).max(0.0);

    // Позиція і таймер спалаху
    if let Ok((mut flash, mut vis, mut flash_tf)) = muzzle_query.get_single_mut() {
        if flash.timer > 0.0 {
            flash.timer -= dt;
            if flash.timer <= 0.0 {
                *vis = Visibility::Hidden;
            }
        }
        let active = weapon.active();
        let z = if active.kind == WeaponKind::UspS && !active.silenced {
            -0.12
        } else {
            active.kind.spec().muzzle_z
        };
        flash_tf.translation.z = z;
    }
}

#[derive(SystemParam)]
struct ShootSceneQueries<'w, 's> {
    player_query: Query<'w, 's, &'static mut Player>,
    cam_query: Query<'w, 's, &'static GlobalTransform, With<PlayerCamera>>,
    dummy_query: Query<'w, 's, &'static mut Dummy>,
    hitbox_query: Query<'w, 's, (&'static Hitbox, &'static GlobalTransform)>,
    colliders: Res<'w, MapColliders>,
    muzzle_query: Query<
        'w,
        's,
        (
            &'static mut MuzzleFlash,
            &'static mut Visibility,
            &'static mut Transform,
        ),
    >,
    lobby: Res<'w, LobbyConfig>,
}

#[allow(clippy::too_many_arguments)]
fn weapon_input_and_shoot(
    mut commands: Commands,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    lock_state: Res<CursorLockState>,
    buy_menu: Res<BuyMenuState>,
    mut weapon: ResMut<WeaponState>,
    mut hitmarker: ResMut<HitmarkerState>,
    mut rng: ResMut<SpreadRng>,
    sounds: Res<SoundEffects>,
    fx_assets: Res<WeaponFxAssets>,
    profile: Res<ProfileData>,
    mut stats: ResMut<DummyStats>,
    mut scene: ShootSceneQueries,
) {
    if buy_menu.open || !lock_state.locked || lock_state.just_locked {
        return;
    }

    let is_busy = weapon.reload_timer > 0.0 || weapon.silencer_timer > 0.0;
    let active_inst = *weapon.active();
    let spec = active_inst.kind.spec();

    // R — перезарядка
    if !is_busy && keys.just_pressed(KeyCode::KeyR) && active_inst.ammo < spec.mag_size {
        weapon.reload_timer = spec.reload_duration;
        weapon.scope_level = 0;
        weapon.burst_remaining = 0;
        commands.spawn((
            AudioPlayer::new(sounds.reload.clone()),
            PlaybackSettings::DESPAWN,
        ));
        return;
    }

    // ПКМ — альтернативна дія кожної зброї
    if !is_busy && mouse_buttons.just_pressed(MouseButton::Right) {
        match active_inst.kind {
            WeaponKind::UspS => {
                weapon.silencer_timer = SILENCER_TOGGLE_DURATION;
                commands.spawn((
                    AudioPlayer::new(sounds.reload.clone()),
                    PlaybackSettings::DESPAWN,
                ));
                return;
            }
            WeaponKind::Glock17 => {
                let new_burst = !active_inst.burst_mode;
                weapon.active_mut().burst_mode = new_burst;
                commands.spawn((
                    AudioPlayer::new(sounds.dry_fire.clone()),
                    PlaybackSettings::DESPAWN,
                ));
                return;
            }
            WeaponKind::Awp => {
                if weapon.fire_cooldown <= 0.0 {
                    weapon.scope_level = (weapon.scope_level + 1) % 3;
                    commands.spawn((
                        AudioPlayer::new(sounds.scope_zoom.clone()),
                        PlaybackSettings::DESPAWN,
                    ));
                }
                return;
            }
            WeaponKind::Ak47 => {}
        }
    }

    // Перевіряємо чи стріляємо в цьому кадрі (звичайний постріл або продовження черги Glock)
    let burst_fire_now = weapon.burst_remaining > 0 && weapon.burst_timer <= 0.0;
    let trigger_pressed = if spec.automatic {
        mouse_buttons.pressed(MouseButton::Left)
    } else {
        mouse_buttons.just_pressed(MouseButton::Left)
    };
    let normal_fire_now = !is_busy && weapon.fire_cooldown <= 0.0 && trigger_pressed;

    if !burst_fire_now && !normal_fire_now {
        return;
    }

    if active_inst.ammo == 0 {
        weapon.burst_remaining = 0;
        if mouse_buttons.just_pressed(MouseButton::Left) {
            weapon.fire_cooldown = 0.25;
            commands.spawn((
                AudioPlayer::new(sounds.dry_fire.clone()),
                PlaybackSettings::DESPAWN,
            ));
        }
        return;
    }

    // Списання патрона і налаштування черги/перезатвору
    weapon.active_mut().ammo -= 1;
    let is_burst_shot = active_inst.kind == WeaponKind::Glock17 && active_inst.burst_mode;
    if burst_fire_now {
        weapon.burst_remaining -= 1;
        weapon.burst_timer = BURST_INTERVAL;
    } else if is_burst_shot {
        weapon.burst_remaining = 2.min(weapon.active().ammo as u8);
        weapon.burst_timer = BURST_INTERVAL;
        weapon.fire_cooldown = 0.42;
    } else {
        weapon.fire_cooldown = spec.fire_cooldown;
    }

    // AWP скидає зум після пострілу (пересмикування затвора)
    let was_scoped = weapon.scope_level > 0;
    if active_inst.kind == WeaponKind::Awp {
        weapon.scope_level = 0;
    }

    weapon.recoil_kick = 1.0;

    let Ok(mut player) = scene.player_query.get_single_mut() else {
        return;
    };
    let Ok(cam_global) = scene.cam_query.get_single() else {
        return;
    };

    // Розрахунок розкиду у стилі CS2
    let base_spread = match active_inst.kind {
        WeaponKind::UspS if !active_inst.silenced => 0.008,
        WeaponKind::Awp if !was_scoped => 0.068, // noscope розкид!
        WeaponKind::Glock17 if is_burst_shot => 0.018,
        _ => spec.base_spread,
    };
    let move_spread = player.move_speed_ratio * spec.move_spread;
    let air_spread = if player.grounded { 0.0 } else { spec.air_spread };
    let bloom_spread = weapon.recoil_bloom * 0.022;
    let total_spread = base_spread + move_spread + air_spread + bloom_spread;

    let bloom_add = if active_inst.kind == WeaponKind::UspS && !active_inst.silenced {
        0.55
    } else {
        spec.bloom_per_shot
    };
    weapon.recoil_bloom = (weapon.recoil_bloom + bloom_add).min(2.2);

    // Підкидання камери (віддача)
    let pitch_kick = if active_inst.kind == WeaponKind::UspS && !active_inst.silenced {
        0.026
    } else {
        spec.pitch_kick
    };
    player.pitch = (player.pitch + pitch_kick).clamp(-1.54, 1.54);
    player.yaw += rng.next_signed() * spec.yaw_kick * (0.4 + weapon.recoil_bloom * 0.5);

    // Звук пострілу
    let shot_sfx = match active_inst.kind {
        WeaponKind::UspS => {
            if active_inst.silenced {
                sounds.usp_silenced.clone()
            } else {
                sounds.usp_loud.clone()
            }
        }
        WeaponKind::Glock17 => sounds.glock_shot.clone(),
        WeaponKind::Ak47 => sounds.ak47_shot.clone(),
        WeaponKind::Awp => sounds.awp_shot.clone(),
    };
    commands.spawn((AudioPlayer::new(shot_sfx), PlaybackSettings::DESPAWN));

    // Спалах пострілу (не показуємо, якщо AWP стріляв із прицілу)
    if !was_scoped {
        if let Ok((mut flash, mut vis, mut flash_tf)) = scene.muzzle_query.get_single_mut() {
            let (dur, scale) = match active_inst.kind {
                WeaponKind::UspS if active_inst.silenced => (0.025, 0.50),
                WeaponKind::UspS | WeaponKind::Glock17 => (0.040, 1.15),
                WeaponKind::Ak47 => (0.045, 1.55),
                WeaponKind::Awp => (0.070, 2.20),
            };
            flash.timer = dur;
            flash_tf.scale = Vec3::splat(scale);
            *vis = Visibility::Visible;
        }
    }

    // Хітскан-промінь із камери
    let ray_origin = cam_global.translation();
    let forward = cam_global.forward().as_vec3();
    let right = cam_global.right().as_vec3();
    let up = cam_global.up().as_vec3();

    let spread_x = rng.next_signed() * total_spread;
    let spread_y = rng.next_signed() * total_spread;
    let ray_dir = (forward + right * spread_x + up * spread_y).normalize();

    // 1. Знаходимо найближчу перешкоду на карті (стіни, ящики, підлога)
    let mut best_map_hit: Option<(f32, Vec3)> = None;
    for collider in &scene.colliders.0 {
        if let Some((dist, point)) = intersect_ray_aabb(ray_origin, ray_dir, collider) {
            if best_map_hit.map_or(true, |(best_d, _)| dist < best_d) {
                best_map_hit = Some((dist, point));
            }
        }
    }
    if ray_dir.y < -1e-4 {
        let t = -ray_origin.y / ray_dir.y;
        if t > 0.0 {
            let p = ray_origin + ray_dir * t;
            if p.x.abs() <= MAP_HALF_SIZE
                && p.z.abs() <= MAP_HALF_SIZE
                && best_map_hit.map_or(true, |(best_d, _)| t < best_d)
            {
                best_map_hit = Some((t, p));
            }
        }
    }

    // 2. Перевіряємо влучання в живого манекена
    let mut best_hit: Option<(f32, Vec3, HitboxZone, Entity)> = None;

    for (hitbox, hb_tf) in &scene.hitbox_query {
        let target_valid = scene
            .dummy_query
            .get(hitbox.owner)
            .map(|d| d.alive)
            .unwrap_or(false);
        if !target_valid {
            continue;
        }
        if let Some((dist, point)) =
            intersect_ray_obb(ray_origin, ray_dir, hb_tf, hitbox.half_extents)
        {
            let blocked_by_wall = best_map_hit.map_or(false, |(wall_d, _)| wall_d < dist);
            if !blocked_by_wall && best_hit.map_or(true, |(best_d, _, _, _)| dist < best_d) {
                best_hit = Some((dist, point, hitbox.zone, hitbox.owner));
            }
        }
    }

    let mut world_hit_point = ray_origin + ray_dir * 85.0;
    let mut hit_world_surface = false;

    if let Some((_, dummy_point, zone, owner_entity)) = best_hit {
        world_hit_point = dummy_point;

        if let Ok(mut dummy) = scene.dummy_query.get_mut(owner_entity) {
            let is_hs = zone == HitboxZone::Head;

            if scene.lobby.headshot_only && !is_hs {
                stats.last_hit_text = "HEADSHOT ONLY (0 DMG)".into();
                stats.last_hit_is_headshot = false;
                stats.last_hit_timer = 0.9;
            } else {
                let dmg = spec.damage_for(zone);
                dummy.hp = (dummy.hp - dmg).max(0);
                dummy.hit_reaction = 1.0;
                dummy.flash_dirty = true;

                hitmarker.timer = 0.16;
                hitmarker.is_headshot = is_hs;

                let hit_sfx = if is_hs {
                    sounds.hit_head.clone()
                } else {
                    sounds.hit_body.clone()
                };
                commands.spawn((AudioPlayer::new(hit_sfx), PlaybackSettings::DESPAWN));

                stats.hp = dummy.hp;
                stats.last_hit_is_headshot = is_hs;
                stats.last_hit_timer = 1.8;

                if dummy.hp <= 0 && dummy.alive {
                    dummy.alive = false;
                    dummy.deaths += 1;
                    dummy.respawn_timer = 1.5;
                    stats.kills += 1;
                    let noscope_tag = if active_inst.kind == WeaponKind::Awp && !was_scoped {
                        " NOSCOPE!"
                    } else {
                        ""
                    };
                    stats.last_hit_text = format!(
                        "{} [{}] -> {} ({} -{}){}",
                        profile.nickname,
                        spec.name,
                        dummy.name,
                        zone.label(),
                        dmg,
                        noscope_tag
                    );
                } else {
                    stats.last_hit_text = format!("{}  {} -{}", dummy.name, zone.label(), dmg);
                }
            }
        }
    } else if let Some((_, wall_point)) = best_map_hit {
        world_hit_point = wall_point;
        hit_world_surface = true;
    }

    // Трасер кулі
    let muzzle_world = if was_scoped {
        ray_origin - up * 0.08 + forward * 0.8
    } else {
        ray_origin + right * 0.18 - up * 0.14 + forward * 0.65
    };
    let to_target = world_hit_point - muzzle_world;
    let dist = to_target.length();
    if dist > 0.2 {
        let mid = muzzle_world + to_target * 0.5;
        let dir = to_target / dist;
        let rot = Quat::from_rotation_arc(Vec3::Y, dir);
        let tracer_mat = if best_hit.is_some() {
            fx_assets.tracer_mat_hit.clone()
        } else {
            fx_assets.tracer_mat_miss.clone()
        };
        let thickness = if active_inst.kind == WeaponKind::Awp {
            1.8
        } else {
            1.0
        };

        commands.spawn((
            Mesh3d(fx_assets.tracer_mesh.clone()),
            MeshMaterial3d(tracer_mat),
            Transform::from_translation(mid)
                .with_rotation(rot)
                .with_scale(Vec3::new(thickness, dist, thickness)),
            EphemeralFx { timer: 0.05 },
            NotShadowCaster,
        ));
    }

    // Слід від кулі
    if hit_world_surface {
        commands.spawn((
            Mesh3d(fx_assets.hole_mesh.clone()),
            MeshMaterial3d(fx_assets.hole_mat.clone()),
            Transform::from_translation(world_hit_point),
            BulletHole,
            NotShadowCaster,
        ));
    }
}

fn sync_weapon_model_visibility(
    weapon: Res<WeaponState>,
    mut vm_vis_q: Query<&mut Visibility, (With<WeaponViewmodel>, Without<WeaponModelRoot>)>,
    mut model_q: Query<(&WeaponModelRoot, &mut Visibility), Without<WeaponViewmodel>>,
) {
    if let Ok(mut vm_vis) = vm_vis_q.get_single_mut() {
        *vm_vis = if weapon.scope_level > 0 {
            Visibility::Hidden
        } else {
            Visibility::Visible
        };
    }

    let active_kind = weapon.active_kind();
    for (root, mut vis) in &mut model_q {
        *vis = if root.0 == active_kind {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}

fn update_weapon_viewmodel(
    weapon: Res<WeaponState>,
    settings: Res<GameSettings>,
    player_query: Query<&Player>,
    mut vm_query: Query<&mut Transform, (With<WeaponViewmodel>, Without<UspSlide>)>,
    mut slide_query: Query<&mut Transform, With<UspSlide>>,
) {
    let Ok(player) = player_query.get_single() else {
        return;
    };
    let Ok(mut vm_tf) = vm_query.get_single_mut() else {
        return;
    };

    let (bob_x, bob_y) = if settings.camera_bob {
        (
            player.bob_phase.cos() * 0.010 * player.move_speed_ratio,
            (player.bob_phase * 2.0).sin().abs() * 0.010 * player.move_speed_ratio,
        )
    } else {
        (0.0, 0.0)
    };

    let active_kind = weapon.active_kind();
    let spec = active_kind.spec();
    let kick_mult = match active_kind {
        WeaponKind::Awp => 1.9,
        WeaponKind::Ak47 => 1.25,
        _ => 1.0,
    };

    let kick_z = weapon.recoil_kick * 0.045 * kick_mult;
    let kick_pitch = weapon.recoil_kick * 0.22 * kick_mult;

    let action_dip = if weapon.reload_timer > 0.0 {
        let p = 1.0 - (weapon.reload_timer / spec.reload_duration);
        (p * std::f32::consts::PI).sin()
    } else if weapon.silencer_timer > 0.0 {
        let p = 1.0 - (weapon.silencer_timer / SILENCER_TOGGLE_DURATION);
        (p * std::f32::consts::PI).sin() * 0.7
    } else {
        0.0
    };

    vm_tf.translation = Vec3::new(
        0.22 + bob_x,
        -0.20 - bob_y - action_dip * 0.14,
        -0.42 + kick_z,
    );
    vm_tf.rotation = Quat::from_euler(
        EulerRot::YXZ,
        action_dip * 0.35,
        kick_pitch - action_dip * 0.65,
        action_dip * 0.4,
    );

    // Затвор USP-S
    if let Ok(mut slide_tf) = slide_query.get_single_mut() {
        let usp_empty = active_kind == WeaponKind::UspS
            && weapon.active().ammo == 0
            && weapon.reload_timer <= 0.0;
        let slide_back = if usp_empty {
            0.032
        } else {
            weapon.recoil_kick * 0.035
        };
        slide_tf.translation.z = slide_back;
    }
}

fn update_ephemeral_fx(
    mut commands: Commands,
    time: Res<Time>,
    mut fx_query: Query<(Entity, &mut EphemeralFx)>,
) {
    let dt = time.delta_secs();
    for (entity, mut fx) in &mut fx_query {
        fx.timer -= dt;
        if fx.timer <= 0.0 {
            commands.entity(entity).despawn();
        }
    }
}

fn clear_bullet_holes_on_map_change(
    mut commands: Commands,
    selected_map: Res<SelectedMap>,
    holes_q: Query<Entity, With<BulletHole>>,
) {
    if !selected_map.is_changed() || selected_map.is_added() {
        return;
    }
    for entity in &holes_q {
        commands.entity(entity).despawn();
    }
}

fn limit_bullet_holes(
    mut commands: Commands,
    bullet_holes_query: Query<Entity, With<BulletHole>>,
) {
    let count = bullet_holes_query.iter().count();
    if count > MAX_BULLET_HOLES {
        for entity in bullet_holes_query.iter().take(count - MAX_BULLET_HOLES) {
            commands.entity(entity).despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buying_and_switching_weapons_preserves_slots_and_ammo() {
        let mut ws = WeaponState::default();
        assert_eq!(ws.active_kind(), WeaponKind::UspS);
        assert!(ws.primary.is_none());

        ws.buy_weapon(WeaponKind::Ak47);
        assert_eq!(ws.active_kind(), WeaponKind::Ak47);
        assert_eq!(ws.active().ammo, 30);

        ws.active_mut().ammo = 22;
        ws.switch_slot(WeaponSlot::Secondary);
        assert_eq!(ws.active_kind(), WeaponKind::UspS);
        assert_eq!(ws.active().ammo, 12);

        ws.toggle_slot();
        assert_eq!(ws.active_kind(), WeaponKind::Ak47);
        assert_eq!(ws.active().ammo, 22);

        ws.buy_weapon(WeaponKind::Awp);
        assert_eq!(ws.active_kind(), WeaponKind::Awp);
        assert_eq!(ws.active().ammo, 5);
        assert_eq!(ws.active_spec().damage_for(HitboxZone::Body), 115);
        assert_eq!(ws.active_spec().damage_for(HitboxZone::Limb), 85);
    }
}
