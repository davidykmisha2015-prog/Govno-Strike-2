use crate::player::Player;
use crate::settings::GameSettings;
use bevy::pbr::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

pub const MAP_HALF_SIZE: f32 = 30.0;
pub const WALL_HEIGHT: f32 = 3.2;
const SNOWFLAKE_COUNT: usize = 280;
const SNOW_BOX_XZ: f32 = 34.0;
const SNOW_BOX_Y: f32 = 16.0;

pub struct MapPlugin;

impl Plugin for MapPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SelectedMap>()
            .init_resource::<MapColliders>()
            .insert_resource(ClearColor(Color::srgb(0.58, 0.76, 0.92)))
            .add_systems(
                Startup,
                (spawn_lights, spawn_initial_map, spawn_snowflakes).chain(),
            )
            .add_systems(Update, (rebuild_map_on_change, update_snowflakes));
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MapId {
    #[default]
    Test,
    Farm,
}

impl MapId {
    pub fn label(self) -> &'static str {
        match self {
            MapId::Test => "Test",
            MapId::Farm => "Ферма",
        }
    }

    pub fn player_spawn(self) -> (Vec3, f32) {
        match self {
            MapId::Test => (Vec3::new(0.0, 0.0, 4.0), 0.0),
            MapId::Farm => (Vec3::new(0.0, 0.0, 16.0), 0.0),
        }
    }

    pub fn dummy_spawn(self) -> Vec3 {
        match self {
            MapId::Test => Vec3::new(0.0, 0.06, -12.0),
            MapId::Farm => Vec3::new(0.0, 0.06, -8.5),
        }
    }
}

#[derive(Resource, Default)]
pub struct SelectedMap {
    pub current: MapId,
}

/// Усі об'єкти поточної карти, які деспавняться при перемиканні карти
#[derive(Component)]
pub struct MapEntity;

/// Чесний AABB-колайдер для фізики гравця (стіни/ящики/платформи) і блокування куль
#[derive(Clone, Copy, Debug)]
pub struct MapCollider {
    pub min: Vec3,
    pub max: Vec3,
}

/// Кеш усіх колайдерів поточної карти — оновлюється тільки при побудові карти (0 алокацій на кадр)
#[derive(Resource, Default)]
pub struct MapColliders(pub Vec<MapCollider>);

impl MapCollider {
    pub fn from_center_size(center: Vec3, size: Vec3) -> Self {
        let half = size * 0.5;
        Self {
            min: center - half,
            max: center + half,
        }
    }
}

/// Перетин променя з AABB (Slab method). Повертає (distance, hit_point).
pub fn intersect_ray_aabb(ray_origin: Vec3, ray_dir: Vec3, collider: &MapCollider) -> Option<(f32, Vec3)> {
    let mut t_min = 0.0_f32;
    let mut t_max = f32::INFINITY;

    for axis in 0..3 {
        let orig = ray_origin[axis];
        let dir = ray_dir[axis];
        let min_b = collider.min[axis];
        let max_b = collider.max[axis];

        if dir.abs() < 1e-6 {
            if orig < min_b || orig > max_b {
                return None;
            }
        } else {
            let inv_d = 1.0 / dir;
            let mut t1 = (min_b - orig) * inv_d;
            let mut t2 = (max_b - orig) * inv_d;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            t_min = t_min.max(t1);
            t_max = t_max.min(t2);
            if t_min > t_max {
                return None;
            }
        }
    }

    if t_min >= 0.0 {
        Some((t_min, ray_origin + ray_dir * t_min))
    } else {
        None
    }
}

fn spawn_lights(mut commands: Commands) {
    commands.spawn((
        DirectionalLight {
            illuminance: 14_000.0,
            shadows_enabled: true,
            ..default()
        },
        Transform::from_xyz(18.0, 32.0, 14.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    commands.insert_resource(AmbientLight {
        color: Color::srgb(0.85, 0.90, 1.0),
        brightness: 420.0,
    });
}

fn spawn_initial_map(
    mut commands: Commands,
    selected: Res<SelectedMap>,
    settings: Res<GameSettings>,
    mut colliders: ResMut<MapColliders>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    build_map(
        &mut commands,
        selected.current,
        settings.snow_enabled,
        &mut colliders.0,
        &mut meshes,
        &mut materials,
        &mut images,
    );
}

#[allow(clippy::too_many_arguments)]
fn rebuild_map_on_change(
    mut commands: Commands,
    selected: Res<SelectedMap>,
    settings: Res<GameSettings>,
    old_entities: Query<Entity, With<MapEntity>>,
    mut colliders: ResMut<MapColliders>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut last_snow: Local<bool>,
) {
    let map_changed = selected.is_changed() && !selected.is_added();
    let snow_changed = settings.snow_enabled != *last_snow;
    if !map_changed && !snow_changed {
        return;
    }
    *last_snow = settings.snow_enabled;

    for entity in &old_entities {
        commands.entity(entity).despawn_recursive();
    }
    build_map(
        &mut commands,
        selected.current,
        settings.snow_enabled,
        &mut colliders.0,
        &mut meshes,
        &mut materials,
        &mut images,
    );
}

fn build_map(
    commands: &mut Commands,
    map_id: MapId,
    snow: bool,
    colliders: &mut Vec<MapCollider>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    colliders.clear();
    match map_id {
        MapId::Test => build_test_map(commands, snow, colliders, meshes, materials, images),
        MapId::Farm => build_farm_map(commands, snow, colliders, meshes, materials, images),
    }
}

/// Тонка біла снігова шапка поверх блоку (тільки візуал, без зайвого колайдера)
fn spawn_snow_cap(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    snow_mat: &Handle<StandardMaterial>,
    box_center: Vec3,
    box_size: Vec3,
    thickness: f32,
) {
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(box_size.x + 0.06, thickness, box_size.z + 0.06))),
        MeshMaterial3d(snow_mat.clone()),
        Transform::from_xyz(
            box_center.x,
            box_center.y + box_size.y * 0.5 + thickness * 0.5,
            box_center.z,
        ),
        NotShadowCaster,
        MapEntity,
    ));
}

/// Допоміжний спавнер твердого 3D-блоку з колайдером
fn spawn_solid_box(
    commands: &mut Commands,
    colliders: &mut Vec<MapCollider>,
    meshes: &mut Assets<Mesh>,
    mat: &Handle<StandardMaterial>,
    center: Vec3,
    size: Vec3,
) {
    colliders.push(MapCollider::from_center_size(center, size));
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(size.x, size.y, size.z))),
        MeshMaterial3d(mat.clone()),
        Transform::from_translation(center),
        MapEntity,
    ));
}

fn spawn_perimeter_walls(
    commands: &mut Commands,
    colliders: &mut Vec<MapCollider>,
    meshes: &mut Assets<Mesh>,
    wall_mat: &Handle<StandardMaterial>,
    snow_mat: Option<&Handle<StandardMaterial>>,
    height: f32,
) {
    let size = MAP_HALF_SIZE * 2.0;
    let thickness = 1.0;

    let wall_configs = [
        (
            Vec3::new(0.0, height * 0.5, -MAP_HALF_SIZE),
            Vec3::new(size + thickness, height, thickness),
        ),
        (
            Vec3::new(0.0, height * 0.5, MAP_HALF_SIZE),
            Vec3::new(size + thickness, height, thickness),
        ),
        (
            Vec3::new(-MAP_HALF_SIZE, height * 0.5, 0.0),
            Vec3::new(thickness, height, size),
        ),
        (
            Vec3::new(MAP_HALF_SIZE, height * 0.5, 0.0),
            Vec3::new(thickness, height, size),
        ),
    ];

    for (pos, dim) in wall_configs {
        spawn_solid_box(commands, colliders, meshes, wall_mat, pos, dim);
        if let Some(s_mat) = snow_mat {
            spawn_snow_cap(commands, meshes, s_mat, pos, dim, 0.14);
        }
    }
}

// =========================================================================
// 1. TEST (дефолтна плоска карта)
// =========================================================================
fn build_test_map(
    commands: &mut Commands,
    snow: bool,
    colliders: &mut Vec<MapCollider>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    let floor_tex = if snow {
        images.add(create_grid_texture(
            512,
            30,
            [232, 240, 248],
            [216, 228, 240],
            [182, 200, 218],
        ))
    } else {
        images.add(create_grid_texture(
            512,
            30,
            [146, 151, 158],
            [128, 133, 140],
            [95, 100, 108],
        ))
    };
    let floor_mat = materials.add(StandardMaterial {
        base_color_texture: Some(floor_tex),
        perceptual_roughness: if snow { 0.92 } else { 0.85 },
        ..default()
    });
    let size = MAP_HALF_SIZE * 2.0;
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(size, size))),
        MeshMaterial3d(floor_mat),
        Transform::from_xyz(0.0, 0.0, 0.0),
        MapEntity,
    ));

    let wall_mat = materials.add(StandardMaterial {
        base_color: if snow {
            Color::srgb(0.56, 0.62, 0.70)
        } else {
            Color::srgb(0.36, 0.39, 0.43)
        },
        perceptual_roughness: 0.9,
        ..default()
    });
    let snow_cap_mat = snow.then(|| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.94, 0.97, 1.0),
            perceptual_roughness: 0.92,
            ..default()
        })
    });
    spawn_perimeter_walls(
        commands,
        colliders,
        meshes,
        &wall_mat,
        snow_cap_mat.as_ref(),
        WALL_HEIGHT,
    );

    // Лінії дистанції (помаранчеві або крижано-сині в снігу)
    let stripe_mat = materials.add(StandardMaterial {
        base_color: if snow {
            Color::srgb(0.28, 0.68, 0.95)
        } else {
            Color::srgb(0.92, 0.48, 0.14)
        },
        perceptual_roughness: 0.7,
        ..default()
    });
    for z in [-4.0_f32, -8.0, -12.0, -18.0] {
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(10.0, 0.015, 0.12))),
            MeshMaterial3d(stripe_mat.clone()),
            Transform::from_xyz(0.0, 0.008, z),
            MapEntity,
        ));
    }
}

// =========================================================================
// 2. ФЕРМА (авторська карта: зелена трава або засніжена ферма з білим дахом!)
// =========================================================================
fn build_farm_map(
    commands: &mut Commands,
    snow: bool,
    colliders: &mut Vec<MapCollider>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
) {
    let grass_tex = if snow {
        images.add(create_grid_texture(
            512,
            24,
            [236, 243, 250],
            [222, 234, 245],
            [194, 210, 226],
        ))
    } else {
        images.add(create_grid_texture(
            512,
            24,
            [88, 148, 66],
            [78, 136, 58],
            [68, 120, 50],
        ))
    };
    let floor_mat = materials.add(StandardMaterial {
        base_color_texture: Some(grass_tex),
        perceptual_roughness: 0.95,
        ..default()
    });
    let size = MAP_HALF_SIZE * 2.0;
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(size, size))),
        MeshMaterial3d(floor_mat),
        Transform::from_xyz(0.0, 0.0, 0.0),
        MapEntity,
    ));

    let snow_cap_mat = snow.then(|| {
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.95, 0.97, 1.0),
            perceptual_roughness: 0.93,
            ..default()
        })
    });
    let dirt_mat = materials.add(StandardMaterial {
        base_color: if snow {
            Color::srgb(0.68, 0.73, 0.80)
        } else {
            Color::srgb(0.45, 0.34, 0.22)
        },
        perceptual_roughness: 0.98,
        ..default()
    });
    let fence_wood = materials.add(StandardMaterial {
        base_color: if snow {
            Color::srgb(0.44, 0.35, 0.28)
        } else {
            Color::srgb(0.48, 0.32, 0.18)
        },
        perceptual_roughness: 0.9,
        ..default()
    });
    let barn_red = materials.add(StandardMaterial {
        base_color: Color::srgb(0.72, 0.16, 0.14),
        perceptual_roughness: 0.82,
        ..default()
    });
    let barn_trim = materials.add(StandardMaterial {
        base_color: Color::srgb(0.94, 0.94, 0.96),
        perceptual_roughness: 0.8,
        ..default()
    });
    let roof_mat = materials.add(StandardMaterial {
        base_color: if snow {
            Color::srgb(0.91, 0.95, 0.99)
        } else {
            Color::srgb(0.24, 0.22, 0.22)
        },
        perceptual_roughness: 0.88,
        ..default()
    });
    let hay_yellow = materials.add(StandardMaterial {
        base_color: if snow {
            Color::srgb(0.84, 0.76, 0.44)
        } else {
            Color::srgb(0.86, 0.72, 0.24)
        },
        perceptual_roughness: 0.95,
        ..default()
    });
    let silo_metal = materials.add(StandardMaterial {
        base_color: if snow {
            Color::srgb(0.76, 0.82, 0.88)
        } else {
            Color::srgb(0.68, 0.72, 0.76)
        },
        metallic: 0.55,
        perceptual_roughness: 0.45,
        ..default()
    });
    let pumpkin_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.95, 0.45, 0.08),
        perceptual_roughness: 0.75,
        ..default()
    });

    // Дерев'яний паркан по периметру ферми (+ снігова шапка взимку)
    spawn_perimeter_walls(
        commands,
        colliders,
        meshes,
        &fence_wood,
        snow_cap_mat.as_ref(),
        2.2,
    );

    // Ґрунтова / засніжена стежка від спавну до амбара
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(5.0, 0.02, 36.0))),
        MeshMaterial3d(dirt_mat.clone()),
        Transform::from_xyz(0.0, 0.01, 2.0),
        MapEntity,
    ));

    // ВЕЛИКИЙ ЧЕРВОНИЙ АМБАР позаду манекена
    spawn_solid_box(commands, colliders, meshes, &barn_red, Vec3::new(-7.5, 2.7, -18.0), Vec3::new(0.8, 5.4, 12.0));
    spawn_solid_box(commands, colliders, meshes, &barn_red, Vec3::new(7.5, 2.7, -18.0), Vec3::new(0.8, 5.4, 12.0));
    spawn_solid_box(commands, colliders, meshes, &barn_red, Vec3::new(0.0, 2.7, -23.6), Vec3::new(15.8, 5.4, 0.8));
    spawn_solid_box(commands, colliders, meshes, &barn_red, Vec3::new(-5.2, 2.7, -12.4), Vec3::new(4.2, 5.4, 0.8));
    spawn_solid_box(commands, colliders, meshes, &barn_red, Vec3::new(5.2, 2.7, -12.4), Vec3::new(4.2, 5.4, 0.8));
    spawn_solid_box(commands, colliders, meshes, &barn_trim, Vec3::new(0.0, 4.6, -12.4), Vec3::new(6.6, 1.6, 0.85));
    spawn_solid_box(commands, colliders, meshes, &roof_mat, Vec3::new(0.0, 5.65, -18.0), Vec3::new(17.0, 0.5, 13.2));
    spawn_solid_box(commands, colliders, meshes, &roof_mat, Vec3::new(0.0, 6.4, -18.0), Vec3::new(11.0, 1.0, 12.6));

    // СИЛОСНА ВЕЖА праворуч від амбара
    colliders.push(MapCollider::from_center_size(
        Vec3::new(16.0, 5.25, -16.5),
        Vec3::new(6.0, 10.5, 6.0),
    ));
    commands.spawn((
        Mesh3d(meshes.add(Cylinder::new(3.2, 10.5))),
        MeshMaterial3d(silo_metal),
        Transform::from_xyz(16.0, 5.25, -16.5),
        MapEntity,
    ));
    if let Some(ref s_mat) = snow_cap_mat {
        commands.spawn((
            Mesh3d(meshes.add(Cylinder::new(3.25, 0.25))),
            MeshMaterial3d(s_mat.clone()),
            Transform::from_xyz(16.0, 10.62, -16.5),
            NotShadowCaster,
            MapEntity,
        ));
    }

    // ТЮКИ СІНА (укриття + паркур-сходинки на дах амбара!)
    let hay_bales = [
        (Vec3::new(-5.5, 0.75, 4.0), Vec3::new(2.2, 1.5, 1.6), true),
        (Vec3::new(5.8, 0.75, 2.5), Vec3::new(2.2, 1.5, 1.6), false),
        (Vec3::new(5.8, 2.1, 2.5), Vec3::new(1.6, 1.2, 1.4), true),
        (Vec3::new(-4.8, 0.75, -5.0), Vec3::new(2.0, 1.5, 2.0), true),
        (Vec3::new(5.2, 0.75, -6.0), Vec3::new(2.4, 1.5, 1.8), true),
        (Vec3::new(-10.2, 0.65, -10.5), Vec3::new(2.4, 1.3, 2.4), true),
        (Vec3::new(-10.2, 1.3, -13.2), Vec3::new(2.4, 2.6, 2.4), true),
        (Vec3::new(-10.2, 1.95, -16.0), Vec3::new(2.4, 3.9, 2.4), true),
        (Vec3::new(-10.2, 2.55, -18.8), Vec3::new(2.4, 5.1, 2.4), true),
        // Всередині амбара (під дахом — без снігу зверху!)
        (Vec3::new(-4.5, 0.7, -18.5), Vec3::new(2.2, 1.4, 2.2), false),
        (Vec3::new(4.2, 0.7, -20.5), Vec3::new(2.5, 1.4, 1.8), false),
    ];
    for (pos, dim, outdoors_top) in hay_bales {
        spawn_solid_box(commands, colliders, meshes, &hay_yellow, pos, dim);
        if outdoors_top {
            if let Some(ref s_mat) = snow_cap_mat {
                spawn_snow_cap(commands, meshes, s_mat, pos, dim, 0.10);
            }
        }
    }

    // Грядка з гарбузами ліворуч
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::new(8.0, 0.08, 10.0))),
        MeshMaterial3d(dirt_mat),
        Transform::from_xyz(-18.5, 0.04, 5.0),
        MapEntity,
    ));
    for gx in [-20.5_f32, -18.5, -16.5] {
        for gz in [2.0_f32, 5.0, 8.0] {
            let p_pos = Vec3::new(gx, 0.42, gz);
            let p_dim = Vec3::new(0.8, 0.75, 0.8);
            spawn_solid_box(commands, colliders, meshes, &pumpkin_mat, p_pos, p_dim);
            if let Some(ref s_mat) = snow_cap_mat {
                spawn_snow_cap(commands, meshes, s_mat, p_pos, p_dim, 0.08);
            }
        }
    }

    // Дерев'яний візок / загін праворуч
    spawn_solid_box(commands, colliders, meshes, &fence_wood, Vec3::new(17.0, 0.65, 8.0), Vec3::new(4.2, 1.3, 2.4));
    let cart_hay_pos = Vec3::new(17.0, 1.7, 8.0);
    let cart_hay_dim = Vec3::new(3.2, 0.9, 1.8);
    spawn_solid_box(commands, colliders, meshes, &hay_yellow, cart_hay_pos, cart_hay_dim);
    if let Some(ref s_mat) = snow_cap_mat {
        spawn_snow_cap(commands, meshes, s_mat, cart_hay_pos, cart_hay_dim, 0.10);
    }
}

// =========================================================================
// 3. ПАДАЮЧИЙ СНІГ (фіксований пул сніжинок, 1 спільний меш + матеріал, 0 алокацій)
// =========================================================================

#[derive(Component)]
struct Snowflake {
    pos: Vec3,
    fall_speed: f32,
    drift_phase: f32,
    drift_amp: f32,
}

fn spawn_snowflakes(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let flake_mesh = meshes.add(Cuboid::new(0.065, 0.065, 0.065));
    let flake_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.96, 0.98, 1.0),
        emissive: LinearRgba::new(0.55, 0.62, 0.72, 1.0),
        unlit: true,
        ..default()
    });

    let mut seed: u32 = 0x51A7_F1A3;
    let mut next_f32 = || -> f32 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((seed >> 8) as f32) / ((1u32 << 24) as f32)
    };

    for _ in 0..SNOWFLAKE_COUNT {
        let pos = Vec3::new(
            (next_f32() - 0.5) * SNOW_BOX_XZ,
            next_f32() * SNOW_BOX_Y,
            (next_f32() - 0.5) * SNOW_BOX_XZ,
        );
        let scale = 0.65 + next_f32() * 0.95;
        let fall_speed = 1.6 + next_f32() * 1.8;
        let drift_phase = next_f32() * std::f32::consts::TAU;
        let drift_amp = 0.45 + next_f32() * 0.85;

        commands.spawn((
            Mesh3d(flake_mesh.clone()),
            MeshMaterial3d(flake_mat.clone()),
            Transform::from_translation(pos).with_scale(Vec3::splat(scale)),
            Visibility::Hidden,
            NotShadowCaster,
            Snowflake {
                pos,
                fall_speed,
                drift_phase,
                drift_amp,
            },
        ));
    }
}

fn wrap_coord(val: f32, center: f32, span: f32) -> f32 {
    let half = span * 0.5;
    (val - center + half).rem_euclid(span) - half + center
}

fn update_snowflakes(
    time: Res<Time>,
    settings: Res<GameSettings>,
    player_q: Query<&Transform, (With<Player>, Without<Snowflake>)>,
    mut flakes_q: Query<(&mut Snowflake, &mut Transform, &mut Visibility)>,
    mut last_snow: Local<bool>,
) {
    let snow = settings.snow_enabled;
    if snow != *last_snow {
        *last_snow = snow;
        let target_vis = if snow {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        for (_, _, mut vis) in &mut flakes_q {
            *vis = target_vis;
        }
    }

    if !snow {
        return;
    }

    let dt = time.delta_secs().min(0.05);
    let elapsed = time.elapsed_secs();
    let center = player_q
        .get_single()
        .map(|tf| tf.translation)
        .unwrap_or(Vec3::ZERO);

    for (mut flake, mut tf, _) in &mut flakes_q {
        flake.pos.y = (flake.pos.y - flake.fall_speed * dt).rem_euclid(SNOW_BOX_Y);
        flake.pos.x += (elapsed * 1.1 + flake.drift_phase).sin() * flake.drift_amp * dt;
        flake.pos.z += (elapsed * 0.85 + flake.drift_phase * 1.3).cos() * flake.drift_amp * 0.7 * dt;

        let wx = wrap_coord(flake.pos.x, center.x, SNOW_BOX_XZ);
        let wz = wrap_coord(flake.pos.z, center.z, SNOW_BOX_XZ);
        let wy = flake.pos.y + (center.y - 1.5).max(0.0);
        tf.translation = Vec3::new(wx, wy, wz);
    }
}

fn create_grid_texture(
    resolution: u32,
    cells: u32,
    light: [u8; 3],
    dark: [u8; 3],
    border: [u8; 3],
) -> Image {
    let mut data = Vec::with_capacity((resolution * resolution * 4) as usize);
    let cell_px = (resolution / cells).max(1);

    for y in 0..resolution {
        for x in 0..resolution {
            let cx = x / cell_px;
            let cy = y / cell_px;
            let local_x = x % cell_px;
            let local_y = y % cell_px;

            let rgb = if local_x == 0 || local_y == 0 {
                border
            } else if (cx + cy) % 2 == 0 {
                light
            } else {
                dark
            };

            data.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }

    Image::new(
        Extent3d {
            width: resolution,
            height: resolution,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_aabb_hits_wall_and_misses_gap() {
        let wall = MapCollider::from_center_size(Vec3::new(-3.2, 1.7, 2.0), Vec3::new(5.1, 3.4, 0.45));
        // Влучання в ліву стулку дверей
        assert!(intersect_ray_aabb(Vec3::new(-2.0, 1.7, 10.0), Vec3::NEG_Z, &wall).is_some());
        // Промінь у прохід посередині (x = 0) проходить повз
        assert!(intersect_ray_aabb(Vec3::new(0.0, 1.7, 10.0), Vec3::NEG_Z, &wall).is_none());
    }

    #[test]
    fn snowflake_wraps_around_player_volume() {
        let w = wrap_coord(50.0, 10.0, 34.0);
        assert!((w - 10.0).abs() <= 17.0 + 1e-4);
        let w_neg = wrap_coord(-40.0, 10.0, 34.0);
        assert!((w_neg - 10.0).abs() <= 17.0 + 1e-4);
    }
}
