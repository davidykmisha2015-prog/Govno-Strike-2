use crate::lobby::LobbyConfig;
use crate::map::{intersect_ray_aabb, MapCollider, SelectedMap};
use crate::menu::GameState;
use crate::player::{Player, PlayerCamera};
use crate::weapon::WeaponState;
use bevy::prelude::*;

pub struct DummyPlugin;

impl Plugin for DummyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HitboxDebugState>()
            .init_resource::<DummyStats>()
            .add_systems(Update, sync_sandbox_setup)
            .add_systems(
                Update,
                (
                    toggle_hitbox_debug,
                    reset_dummy_hotkey,
                    update_dummy_animation,
                    draw_hitbox_gizmos,
                )
                    .chain()
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

#[derive(Resource, Default)]
pub struct HitboxDebugState {
    pub show_hitboxes: bool,
}

#[derive(Resource)]
pub struct DummyStats {
    pub hp: i32,
    pub max_hp: i32,
    pub kills: u32,
    pub last_hit_text: String,
    pub last_hit_is_headshot: bool,
    pub last_hit_timer: f32,
}

impl Default for DummyStats {
    fn default() -> Self {
        Self {
            hp: 100,
            max_hp: 100,
            kills: 0,
            last_hit_text: String::new(),
            last_hit_is_headshot: false,
            last_hit_timer: 0.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HitboxZone {
    Head,
    Body,
    Limb,
}

impl HitboxZone {
    pub fn label(self) -> &'static str {
        match self {
            HitboxZone::Head => "HEADSHOT",
            HitboxZone::Body => "BODY",
            HitboxZone::Limb => "LIMB",
        }
    }

    pub fn gizmo_color(self) -> Color {
        match self {
            HitboxZone::Head => Color::srgb(1.0, 0.15, 0.15),
            HitboxZone::Body => Color::srgb(1.0, 0.85, 0.15),
            HitboxZone::Limb => Color::srgb(0.2, 0.95, 0.35),
        }
    }
}

/// Точний OBB-хітбокс, прив'язаний до манекена `owner`
#[derive(Component)]
pub struct Hitbox {
    pub owner: Entity,
    pub half_extents: Vec3,
    pub zone: HitboxZone,
}

#[derive(Component)]
pub struct Dummy {
    pub name: String,
    pub hp: i32,
    pub max_hp: i32,
    pub alive: bool,
    pub respawn_timer: f32,
    pub hit_reaction: f32,
    pub fall_angle: f32,
    pub flash_dirty: bool,
    pub deaths: u32,
}

#[derive(Component)]
pub struct DummyVisualPart {
    pub base_color: Color,
}

#[derive(Component)]
struct DummyBase;

/// Єдина точка ініціалізації/скидання Sandbox-сцени: спавнить манекена, ставить гравця на спавн
/// та синхронізує обмеження зброї при старті, зміні карти або натисканні "ПОЧАТИ".
#[allow(clippy::too_many_arguments)]
fn sync_sandbox_setup(
    mut commands: Commands,
    selected_map: Res<SelectedMap>,
    mut lobby: ResMut<LobbyConfig>,
    mut stats: ResMut<DummyStats>,
    mut weapon: ResMut<WeaponState>,
    mut player_q: Query<(&mut Player, &mut Transform), Without<Dummy>>,
    mut cam_q: Query<&mut Transform, (With<PlayerCamera>, Without<Player>, Without<Dummy>)>,
    old_dummies: Query<Entity, With<Dummy>>,
    old_bases: Query<Entity, With<DummyBase>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut initialized: Local<bool>,
) {
    let should_rebuild = !*initialized
        || lobby.needs_reset
        || (selected_map.is_changed() && !selected_map.is_added());

    // Якщо в меню поміняли Only-* зброю — одразу підставляємо потрібний ствол
    if (should_rebuild || lobby.is_changed()) && lobby.weapon_rule.forced_weapon().is_some() {
        if let Some(forced) = lobby.weapon_rule.forced_weapon() {
            if should_rebuild || weapon.active_kind() != forced {
                weapon.enforce_only_weapon(forced);
            }
        }
    }

    if !should_rebuild {
        return;
    }

    *initialized = true;
    lobby.needs_reset = false;

    for e in &old_dummies {
        commands.entity(e).despawn_recursive();
    }
    for e in &old_bases {
        commands.entity(e).despawn_recursive();
    }

    let map = selected_map.current;

    // Спавн гравця на поточній карті
    let (player_spawn, player_yaw) = map.player_spawn();
    if let Ok((mut player, mut tf)) = player_q.get_single_mut() {
        tf.translation = player_spawn;
        tf.rotation = Quat::from_rotation_y(player_yaw);
        player.yaw = player_yaw;
        player.pitch = 0.0;
        player.velocity = Vec3::ZERO;
        player.grounded = true;
        player.horizontal_speed = 0.0;
    }
    if let Ok(mut cam_tf) = cam_q.get_single_mut() {
        cam_tf.rotation = Quat::IDENTITY;
    }

    // Спавн манекена + підставки
    let pos = map.dummy_spawn();
    spawn_sandbox_dummy(&mut commands, &mut meshes, &mut materials, pos);

    let base_plate_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.28, 0.28, 0.30),
        metallic: 0.4,
        perceptual_roughness: 0.6,
        ..default()
    });
    commands.spawn((
        Mesh3d(meshes.add(Cylinder::new(0.45, 0.06))),
        MeshMaterial3d(base_plate_mat),
        Transform::from_xyz(pos.x, 0.03, pos.z),
        DummyBase,
    ));

    stats.hp = 100;
    stats.max_hp = 100;
}

fn spawn_sandbox_dummy(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    spawn_pos: Vec3,
) {
    let head_color = Color::srgb(0.92, 0.76, 0.62);
    let body_color = Color::srgb(0.22, 0.34, 0.56);
    let limb_color = Color::srgb(0.22, 0.24, 0.28);
    let eye_color = Color::srgb(0.08, 0.08, 0.08);

    let head_mat = materials.add(StandardMaterial {
        base_color: head_color,
        perceptual_roughness: 0.7,
        ..default()
    });
    let body_mat = materials.add(StandardMaterial {
        base_color: body_color,
        perceptual_roughness: 0.8,
        ..default()
    });
    let limb_mat = materials.add(StandardMaterial {
        base_color: limb_color,
        perceptual_roughness: 0.85,
        ..default()
    });
    let eye_mat = materials.add(StandardMaterial {
        base_color: eye_color,
        perceptual_roughness: 0.4,
        ..default()
    });

    let root_entity = commands
        .spawn((
            Dummy {
                name: "DUMMY".into(),
                hp: 100,
                max_hp: 100,
                alive: true,
                respawn_timer: 0.0,
                hit_reaction: 0.0,
                fall_angle: 0.0,
                flash_dirty: false,
                deaths: 0,
            },
            Transform::from_translation(spawn_pos),
            Visibility::default(),
        ))
        .id();

    commands.entity(root_entity).with_children(|parent| {
        // ГОЛОВА
        let head_size = Vec3::new(0.30, 0.30, 0.30);
        parent
            .spawn((
                Mesh3d(meshes.add(Cuboid::new(head_size.x, head_size.y, head_size.z))),
                MeshMaterial3d(head_mat),
                Transform::from_xyz(0.0, 1.60, 0.0),
                Hitbox {
                    owner: root_entity,
                    half_extents: head_size * 0.5,
                    zone: HitboxZone::Head,
                },
                DummyVisualPart {
                    base_color: head_color,
                },
            ))
            .with_children(|head| {
                for x in [-0.065, 0.065] {
                    head.spawn((
                        Mesh3d(meshes.add(Cuboid::new(0.045, 0.045, 0.02))),
                        MeshMaterial3d(eye_mat.clone()),
                        Transform::from_xyz(x, 0.03, 0.155),
                    ));
                }
                head.spawn((
                    Mesh3d(meshes.add(Cuboid::new(0.11, 0.022, 0.02))),
                    MeshMaterial3d(eye_mat),
                    Transform::from_xyz(0.0, -0.06, 0.155),
                ));
            });

        // ТОРС
        let body_size = Vec3::new(0.48, 0.64, 0.26);
        parent.spawn((
            Mesh3d(meshes.add(Cuboid::new(body_size.x, body_size.y, body_size.z))),
            MeshMaterial3d(body_mat),
            Transform::from_xyz(0.0, 1.10, 0.0),
            Hitbox {
                owner: root_entity,
                half_extents: body_size * 0.5,
                zone: HitboxZone::Body,
            },
            DummyVisualPart {
                base_color: body_color,
            },
        ));

        // РУКИ
        let arm_size = Vec3::new(0.15, 0.60, 0.16);
        for x in [-0.33, 0.33] {
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(arm_size.x, arm_size.y, arm_size.z))),
                MeshMaterial3d(limb_mat.clone()),
                Transform::from_xyz(x, 1.10, 0.0),
                Hitbox {
                    owner: root_entity,
                    half_extents: arm_size * 0.5,
                    zone: HitboxZone::Limb,
                },
                DummyVisualPart {
                    base_color: limb_color,
                },
            ));
        }

        // НОГИ
        let leg_size = Vec3::new(0.18, 0.76, 0.20);
        for x in [-0.13, 0.13] {
            parent.spawn((
                Mesh3d(meshes.add(Cuboid::new(leg_size.x, leg_size.y, leg_size.z))),
                MeshMaterial3d(limb_mat.clone()),
                Transform::from_xyz(x, 0.38, 0.0),
                Hitbox {
                    owner: root_entity,
                    half_extents: leg_size * 0.5,
                    zone: HitboxZone::Limb,
                },
                DummyVisualPart {
                    base_color: limb_color,
                },
            ));
        }
    });
}

fn toggle_hitbox_debug(
    keys: Res<ButtonInput<KeyCode>>,
    mut debug_state: ResMut<HitboxDebugState>,
) {
    if keys.just_pressed(KeyCode::KeyH) {
        debug_state.show_hitboxes = !debug_state.show_hitboxes;
    }
}

fn reset_dummy_hotkey(
    keys: Res<ButtonInput<KeyCode>>,
    mut dummy_query: Query<&mut Dummy>,
    mut stats: ResMut<DummyStats>,
) {
    if !keys.just_pressed(KeyCode::KeyF) {
        return;
    }
    for mut dummy in &mut dummy_query {
        dummy.hp = dummy.max_hp;
        dummy.alive = true;
        dummy.respawn_timer = 0.0;
        dummy.fall_angle = 0.0;
        dummy.hit_reaction = 0.0;
        dummy.flash_dirty = true;
        stats.hp = dummy.hp;
    }
    stats.last_hit_text = "DUMMY RESET".into();
    stats.last_hit_is_headshot = false;
    stats.last_hit_timer = 1.0;
}

fn update_dummy_animation(
    time: Res<Time>,
    mut dummy_query: Query<(&mut Dummy, &mut Transform)>,
    part_query: Query<(&MeshMaterial3d<StandardMaterial>, &DummyVisualPart)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut stats: ResMut<DummyStats>,
) {
    let dt = time.delta_secs();

    if stats.last_hit_timer > 0.0 {
        stats.last_hit_timer = (stats.last_hit_timer - dt).max(0.0);
    }

    let Ok((mut dummy, mut tf)) = dummy_query.get_single_mut() else {
        return;
    };

    if dummy.hit_reaction > 0.0 {
        dummy.hit_reaction = (dummy.hit_reaction - dt * 5.0).max(0.0);
        dummy.flash_dirty = true;
    }

    if dummy.alive {
        let target_angle = -dummy.hit_reaction * 0.22;
        dummy.fall_angle = dummy.fall_angle.lerp(target_angle, (18.0 * dt).min(1.0));
    } else {
        let target_angle = -std::f32::consts::FRAC_PI_2;
        dummy.fall_angle = dummy.fall_angle.lerp(target_angle, (9.0 * dt).min(1.0));

        dummy.respawn_timer -= dt;
        if dummy.respawn_timer <= 0.0 {
            dummy.hp = dummy.max_hp;
            dummy.alive = true;
            dummy.hit_reaction = 0.0;
            dummy.fall_angle = 0.0;
            dummy.flash_dirty = true;
            stats.hp = dummy.hp;
        }
    }

    tf.rotation = Quat::from_rotation_x(dummy.fall_angle);

    // Оновлюємо матеріали тільки під час спалаху від влучання (не мутуємо GPU щокадру!)
    if dummy.flash_dirty {
        let flash = dummy.hit_reaction.clamp(0.0, 1.0);
        for (mat_handle, part) in &part_query {
            if let Some(mat) = materials.get_mut(&mat_handle.0) {
                let base = part.base_color.to_srgba();
                mat.base_color = Color::srgb(
                    base.red + (1.0 - base.red) * flash * 0.75,
                    base.green * (1.0 - flash * 0.6),
                    base.blue * (1.0 - flash * 0.6),
                );
            }
        }
        if flash <= 0.0 {
            dummy.flash_dirty = false;
        }
    }
}

fn draw_hitbox_gizmos(
    debug_state: Res<HitboxDebugState>,
    mut gizmos: Gizmos,
    hitbox_query: Query<(&Hitbox, &GlobalTransform)>,
) {
    if !debug_state.show_hitboxes {
        return;
    }

    for (hitbox, global_tf) in &hitbox_query {
        let matrix = global_tf.compute_matrix() * Mat4::from_scale(hitbox.half_extents * 2.0);
        gizmos.cuboid(Transform::from_matrix(matrix), hitbox.zone.gizmo_color());
    }
}

pub fn has_line_of_sight(from: Vec3, to: Vec3, colliders: &[MapCollider]) -> bool {
    let delta = to - from;
    let dist = delta.length();
    if dist < 1e-4 {
        return true;
    }
    let dir = delta / dist;
    for c in colliders {
        if let Some((hit_d, _)) = intersect_ray_aabb(from, dir, c) {
            if hit_d < dist - 0.15 {
                return false;
            }
        }
    }
    true
}

/// Точний перетин променя зі світовим OBB-хітбоксом (Slab method у локальному просторі).
pub fn intersect_ray_obb(
    ray_origin: Vec3,
    ray_dir: Vec3,
    hitbox_tf: &GlobalTransform,
    half_extents: Vec3,
) -> Option<(f32, Vec3)> {
    let inv = hitbox_tf.affine().inverse();
    let local_origin = inv.transform_point3(ray_origin);
    let local_dir = inv.transform_vector3(ray_dir);

    let mut t_min = 0.0_f32;
    let mut t_max = f32::INFINITY;

    for axis in 0..3 {
        let orig = local_origin[axis];
        let dir = local_dir[axis];
        let min_b = -half_extents[axis];
        let max_b = half_extents[axis];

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
        let hit_point = ray_origin + ray_dir * t_min;
        Some((t_min, hit_point))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_hits_head_hitbox_center() {
        let tf = GlobalTransform::from_xyz(0.0, 1.66, -12.0);
        let half = Vec3::splat(0.15);
        let hit = intersect_ray_obb(Vec3::new(0.0, 1.66, 0.0), Vec3::NEG_Z, &tf, half);
        assert!(hit.is_some());
        let (dist, _) = hit.unwrap();
        assert!((dist - 11.85).abs() < 1e-3);
    }

    #[test]
    fn ray_misses_outside_hitbox() {
        let tf = GlobalTransform::from_xyz(0.0, 1.66, -12.0);
        let half = Vec3::splat(0.15);
        let hit = intersect_ray_obb(Vec3::new(0.5, 1.66, 0.0), Vec3::NEG_Z, &tf, half);
        assert!(hit.is_none());
    }

    #[test]
    fn ray_respects_rotated_obb() {
        let tf = GlobalTransform::from(
            Transform::from_xyz(0.0, 1.0, -10.0)
                .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_4)),
        );
        let half = Vec3::new(0.5, 0.5, 0.1);
        assert!(intersect_ray_obb(Vec3::new(0.0, 1.0, 0.0), Vec3::NEG_Z, &tf, half).is_some());
        assert!(intersect_ray_obb(Vec3::new(0.45, 1.0, 0.0), Vec3::NEG_Z, &tf, half).is_none());
    }

    #[test]
    fn line_of_sight_is_blocked_by_wall() {
        let wall = MapCollider::from_center_size(Vec3::new(0.0, 2.0, 0.0), Vec3::new(10.0, 4.0, 1.0));
        assert!(!has_line_of_sight(
            Vec3::new(0.0, 1.5, 5.0),
            Vec3::new(0.0, 1.5, -5.0),
            &[wall]
        ));
        assert!(has_line_of_sight(
            Vec3::new(0.0, 1.5, 5.0),
            Vec3::new(2.0, 1.5, 5.0),
            &[wall]
        ));
    }
}
