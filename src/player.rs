use crate::buy_menu::{BuyMenuSet, BuyMenuState};
use crate::lobby::LobbyConfig;
use crate::map::{MapCollider, MapColliders, MAP_HALF_SIZE};
use crate::menu::GameState;
use crate::settings::GameSettings;
use crate::weapon::WeaponState;
use bevy::input::mouse::MouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, PrimaryWindow};

pub const EYE_HEIGHT_STAND: f32 = 1.70;
pub const EYE_HEIGHT_CROUCH: f32 = 1.15;
const PLAYER_RADIUS: f32 = 0.40;
const PLAYER_HEIGHT_STAND: f32 = 1.82;
const PLAYER_HEIGHT_CROUCH: f32 = 1.28;
pub const WALK_SPEED: f32 = 6.2;
pub const CS_UNITS_PER_METER: f32 = 250.0 / WALK_SPEED;
const SHIFT_WALK_SPEED: f32 = 3.1;
const CROUCH_SPEED: f32 = 2.6;
const GROUND_ACCEL: f32 = 11.0;
const GROUND_FRICTION: f32 = 7.5;
const AIR_ACCEL: f32 = 110.0;
const AIR_WISH_CAP: f32 = 1.85;
const MAX_BHOP_SPEED: f32 = 18.0;
const JUMP_VELOCITY: f32 = 6.2;
const GRAVITY: f32 = 17.5;
const JUMP_BUFFER_SECS: f32 = 0.09;
const MOUSE_SENSITIVITY: f32 = 0.0022;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CursorLockState>()
            .add_systems(Startup, spawn_player)
            .add_systems(OnEnter(GameState::Playing), lock_cursor_on_enter_playing)
            .add_systems(OnEnter(GameState::MainMenu), unlock_cursor_on_enter_menu)
            .add_systems(OnEnter(GameState::Paused), unlock_cursor_on_enter_menu)
            .add_systems(OnEnter(GameState::HudEditor), unlock_cursor_on_enter_menu)
            .add_systems(
                Update,
                (
                    handle_cursor_lock,
                    player_look,
                    player_move,
                )
                    .chain()
                    .after(BuyMenuSet)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

#[derive(Resource, Default)]
pub struct CursorLockState {
    pub locked: bool,
    pub just_locked: bool,
}

#[derive(Component)]
pub struct Player {
    pub yaw: f32,
    pub pitch: f32,
    pub velocity: Vec3,
    pub grounded: bool,
    pub crouching: bool,
    pub current_eye_height: f32,
    pub move_speed_ratio: f32,
    pub horizontal_speed: f32,
    pub bob_phase: f32,
    pub jump_buffer: f32,
}

impl Player {
    pub fn cs_velocity(&self) -> f32 {
        self.horizontal_speed * CS_UNITS_PER_METER
    }
}

#[derive(Component)]
pub struct PlayerCamera;

fn spawn_player(mut commands: Commands, settings: Res<GameSettings>) {
    commands
        .spawn((
            Player {
                yaw: 0.0,
                pitch: 0.0,
                velocity: Vec3::ZERO,
                grounded: true,
                crouching: false,
                current_eye_height: EYE_HEIGHT_STAND,
                move_speed_ratio: 0.0,
                horizontal_speed: 0.0,
                bob_phase: 0.0,
                jump_buffer: 0.0,
            },
            Transform::from_xyz(0.0, 0.0, 4.0),
            Visibility::default(),
        ))
        .with_children(|parent| {
            parent.spawn((
                Camera3d::default(),
                Projection::Perspective(PerspectiveProjection {
                    fov: settings.fov_degrees.to_radians(),
                    aspect_ratio: settings.aspect_ratio.aspect_ratio(),
                    near: 0.03,
                    far: 300.0,
                    ..default()
                }),
                Transform::from_xyz(0.0, EYE_HEIGHT_STAND, 0.0),
                PlayerCamera,
            ));
        });
}

fn lock_cursor_on_enter_playing(
    mut lock_state: ResMut<CursorLockState>,
    mut window_query: Query<&mut Window, With<PrimaryWindow>>,
) {
    if let Ok(mut window) = window_query.get_single_mut() {
        window.cursor_options.grab_mode = CursorGrabMode::Locked;
        window.cursor_options.visible = false;
        lock_state.locked = true;
        lock_state.just_locked = true;
    }
}

fn unlock_cursor_on_enter_menu(
    mut lock_state: ResMut<CursorLockState>,
    mut window_query: Query<&mut Window, With<PrimaryWindow>>,
    mut player_query: Query<&mut Player>,
) {
    if let Ok(mut window) = window_query.get_single_mut() {
        window.cursor_options.grab_mode = CursorGrabMode::None;
        window.cursor_options.visible = true;
    }
    lock_state.locked = false;
    lock_state.just_locked = false;

    if let Ok(mut player) = player_query.get_single_mut() {
        player.velocity.x = 0.0;
        player.velocity.z = 0.0;
    }
}

fn handle_cursor_lock(
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    buy_menu: Res<BuyMenuState>,
    mut lock_state: ResMut<CursorLockState>,
    mut next_state: ResMut<NextState<GameState>>,
    mut window_query: Query<&mut Window, With<PrimaryWindow>>,
) {
    let Ok(mut window) = window_query.get_single_mut() else {
        return;
    };

    if buy_menu.open {
        return;
    }
    if buy_menu.closed_this_frame {
        return;
    }

    lock_state.just_locked = false;

    if keys.just_pressed(KeyCode::Escape) {
        next_state.set(GameState::Paused);
        return;
    }

    if !lock_state.locked && mouse_buttons.just_pressed(MouseButton::Left) {
        window.cursor_options.grab_mode = CursorGrabMode::Locked;
        window.cursor_options.visible = false;
        lock_state.locked = true;
        lock_state.just_locked = true;
    }
}

fn player_look(
    lock_state: Res<CursorLockState>,
    settings: Res<GameSettings>,
    weapon: Res<WeaponState>,
    mut motion_events: EventReader<MouseMotion>,
    mut player_query: Query<(&mut Player, &mut Transform)>,
    mut cam_query: Query<&mut Transform, (With<PlayerCamera>, Without<Player>)>,
) {
    if !lock_state.locked {
        motion_events.clear();
        return;
    }

    let mut delta = Vec2::ZERO;
    for ev in motion_events.read() {
        delta += ev.delta;
    }

    let Ok((mut player, mut player_tf)) = player_query.get_single_mut() else {
        return;
    };
    let Ok(mut cam_tf) = cam_query.get_single_mut() else {
        return;
    };

    if delta != Vec2::ZERO {
        let sens = MOUSE_SENSITIVITY * settings.sensitivity * weapon.scope_sens_multiplier();
        player.yaw -= delta.x * sens;
        player.pitch = (player.pitch - delta.y * sens).clamp(-1.54, 1.54);
    }

    player_tf.rotation = Quat::from_rotation_y(player.yaw);
    cam_tf.rotation = Quat::from_rotation_x(player.pitch);
}

fn player_move(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    lock_state: Res<CursorLockState>,
    settings: Res<GameSettings>,
    lobby: Res<LobbyConfig>,
    colliders: Res<MapColliders>,
    mut player_query: Query<(&mut Player, &mut Transform)>,
    mut cam_query: Query<&mut Transform, (With<PlayerCamera>, Without<Player>)>,
) {
    let dt = time.delta_secs().min(0.05);
    let Ok((mut player, mut player_tf)) = player_query.get_single_mut() else {
        return;
    };

    let mut wish_dir = Vec3::ZERO;
    if lock_state.locked {
        let forward = player_tf.forward().as_vec3();
        let right = player_tf.right().as_vec3();

        if keys.pressed(KeyCode::KeyW) {
            wish_dir += forward;
        }
        if keys.pressed(KeyCode::KeyS) {
            wish_dir -= forward;
        }
        if keys.pressed(KeyCode::KeyD) {
            wish_dir += right;
        }
        if keys.pressed(KeyCode::KeyA) {
            wish_dir -= right;
        }
        wish_dir.y = 0.0;
        if wish_dir.length_squared() > 0.0 {
            wish_dir = wish_dir.normalize();
        }
    }

    player.crouching = lock_state.locked
        && (keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight));

    let speed_mult = lobby.speed_multiplier();
    let shift_walk = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let wish_speed = if player.crouching {
        CROUCH_SPEED * speed_mult
    } else if shift_walk {
        SHIFT_WALK_SPEED * speed_mult
    } else {
        WALK_SPEED * speed_mult
    };

    // Буфер стрибка (для ідеального ручного бхопу) + Auto-Bhop при утриманні Space
    if lock_state.locked && keys.just_pressed(KeyCode::Space) {
        player.jump_buffer = JUMP_BUFFER_SECS;
    } else {
        player.jump_buffer = (player.jump_buffer - dt).max(0.0);
    }

    let wants_jump = lock_state.locked
        && (player.jump_buffer > 0.0 || (settings.auto_bhop && keys.pressed(KeyCode::Space)));

    let mut horiz = Vec2::new(player.velocity.x, player.velocity.z);
    let wish_2d = Vec2::new(wish_dir.x, wish_dir.z);

    if player.grounded {
        if wants_jump {
            // КЛЮЧОВЕ ПРАВИЛО BHOP: при миттєвому відстрибуванні НЕ гасимо швидкість тертям!
            player.velocity.y = JUMP_VELOCITY;
            player.grounded = false;
            player.jump_buffer = 0.0;
            horiz = air_accelerate(horiz, wish_2d, dt);
        } else {
            horiz = apply_ground_friction(horiz, dt);
            horiz = ground_accelerate(horiz, wish_2d, wish_speed, dt);
        }
    } else {
        // Source/Quake air-strafe: у повітрі можна розганятися стрейфами A/D + плавний поворот миші
        horiz = air_accelerate(horiz, wish_2d, dt);
    }

    let max_speed = MAX_BHOP_SPEED * speed_mult;
    let speed = horiz.length();
    if speed > max_speed {
        horiz = horiz / speed * max_speed;
    }

    player.velocity.x = horiz.x;
    player.velocity.z = horiz.y;

    // Гравітація (з урахуванням модифікатора Low Gravity!)
    if !player.grounded {
        player.velocity.y -= GRAVITY * lobby.gravity_multiplier() * dt;
    }

    let player_height = if player.crouching {
        PLAYER_HEIGHT_CROUCH
    } else {
        PLAYER_HEIGHT_STAND
    };
    let (new_pos, new_vel, grounded) = resolve_player_movement(
        player_tf.translation,
        player.velocity,
        player_height,
        dt,
        &colliders.0,
    );
    player_tf.translation = new_pos;
    player.velocity = new_vel;
    player.grounded = grounded;

    // Плавне присідання
    let target_eye = if player.crouching {
        EYE_HEIGHT_CROUCH
    } else {
        EYE_HEIGHT_STAND
    };
    player.current_eye_height = player
        .current_eye_height
        .lerp(target_eye, (14.0 * dt).min(1.0));

    let horiz_speed = Vec2::new(player.velocity.x, player.velocity.z).length();
    player.horizontal_speed = horiz_speed;
    player.move_speed_ratio = (horiz_speed / WALK_SPEED).clamp(0.0, 1.0);
    if player.grounded && horiz_speed > 0.3 {
        player.bob_phase += dt * (7.0 + player.move_speed_ratio * 4.5);
    }

    if let Ok(mut cam_tf) = cam_query.get_single_mut() {
        cam_tf.translation.y = player.current_eye_height;
    }
}

/// По-осьовий 3D AABB-sweep для гравця: блокує стіни/ящики, дозволяє ковзати вздовж них,
/// застрибувати на ящики/дахи і падати з краю платформ.
pub fn resolve_player_movement(
    start_pos: Vec3,
    mut vel: Vec3,
    player_height: f32,
    dt: f32,
    colliders: &[MapCollider],
) -> (Vec3, Vec3, bool) {
    let mut pos = start_pos;
    let r = PLAYER_RADIUS;

    // 1. Рух по осі X
    pos.x += vel.x * dt;
    for c in colliders {
        let overlap_y = pos.y + 0.05 < c.max.y && pos.y + player_height > c.min.y;
        let overlap_z = pos.z + r > c.min.z && pos.z - r < c.max.z;
        if overlap_y && overlap_z && pos.x + r > c.min.x && pos.x - r < c.max.x {
            if vel.x > 0.0 {
                pos.x = c.min.x - r;
            } else if vel.x < 0.0 {
                pos.x = c.max.x + r;
            } else {
                // Якщо опинились всередині — виштовхуємо до найближчої грані
                let d_left = (pos.x + r) - c.min.x;
                let d_right = c.max.x - (pos.x - r);
                if d_left < d_right {
                    pos.x = c.min.x - r;
                } else {
                    pos.x = c.max.x + r;
                }
            }
            vel.x = 0.0;
        }
    }

    // 2. Рух по осі Z
    pos.z += vel.z * dt;
    for c in colliders {
        let overlap_y = pos.y + 0.05 < c.max.y && pos.y + player_height > c.min.y;
        let overlap_x = pos.x + r > c.min.x && pos.x - r < c.max.x;
        if overlap_y && overlap_x && pos.z + r > c.min.z && pos.z - r < c.max.z {
            if vel.z > 0.0 {
                pos.z = c.min.z - r;
            } else if vel.z < 0.0 {
                pos.z = c.max.z + r;
            } else {
                let d_near = (pos.z + r) - c.min.z;
                let d_far = c.max.z - (pos.z - r);
                if d_near < d_far {
                    pos.z = c.min.z - r;
                } else {
                    pos.z = c.max.z + r;
                }
            }
            vel.z = 0.0;
        }
    }

    // 3. Рух по осі Y (земля, верхівки ящиків/платформ, стеля)
    let prev_y = pos.y;
    pos.y += vel.y * dt;
    let mut grounded = false;

    for c in colliders {
        let overlap_x = pos.x + r > c.min.x && pos.x - r < c.max.x;
        let overlap_z = pos.z + r > c.min.z && pos.z - r < c.max.z;
        if !overlap_x || !overlap_z {
            continue;
        }

        if vel.y <= 0.0 && prev_y >= c.max.y - 0.15 && pos.y <= c.max.y {
            pos.y = c.max.y;
            vel.y = 0.0;
            grounded = true;
        } else if vel.y > 0.0
            && prev_y + player_height <= c.min.y + 0.15
            && pos.y + player_height >= c.min.y
        {
            pos.y = c.min.y - player_height;
            vel.y = 0.0;
        }
    }

    // Перевіряємо, чи стоїмо на ящику коли vel.y == 0 (щоб падати, зійшовши з краю)
    if !grounded && vel.y <= 0.0 {
        for c in colliders {
            let overlap_x = pos.x + r > c.min.x && pos.x - r < c.max.x;
            let overlap_z = pos.z + r > c.min.z && pos.z - r < c.max.z;
            if overlap_x && overlap_z && (pos.y - c.max.y).abs() <= 0.03 {
                pos.y = c.max.y;
                vel.y = 0.0;
                grounded = true;
                break;
            }
        }
    }

    // Основна підлога арени y = 0
    if pos.y <= 0.0 {
        pos.y = 0.0;
        vel.y = 0.0;
        grounded = true;
    }

    // Страхувальна межа карти
    let bound = MAP_HALF_SIZE - 0.9;
    if pos.x.abs() > bound {
        pos.x = pos.x.clamp(-bound, bound);
        vel.x = 0.0;
    }
    if pos.z.abs() > bound {
        pos.z = pos.z.clamp(-bound, bound);
        vel.z = 0.0;
    }

    (pos, vel, grounded)
}

fn apply_ground_friction(vel: Vec2, dt: f32) -> Vec2 {
    let speed = vel.length();
    if speed < 1e-4 {
        return Vec2::ZERO;
    }
    let control = speed.max(2.0);
    let drop = control * GROUND_FRICTION * dt;
    let new_speed = (speed - drop).max(0.0);
    vel * (new_speed / speed)
}

fn ground_accelerate(vel: Vec2, wish_dir: Vec2, wish_speed: f32, dt: f32) -> Vec2 {
    if wish_dir.length_squared() < 1e-6 {
        return vel;
    }
    let current_speed = vel.dot(wish_dir);
    let add_speed = (wish_speed - current_speed).max(0.0);
    if add_speed <= 0.0 {
        return vel;
    }
    let accel_speed = (GROUND_ACCEL * wish_speed * dt).min(add_speed);
    vel + wish_dir * accel_speed
}

/// Оригінальна формула Quake/Source air_accelerate: дозволяє набирати швидкість у повітрі
/// при стрейфі (A/D) перпендикулярно до напрямку руху.
pub fn air_accelerate(vel: Vec2, wish_dir: Vec2, dt: f32) -> Vec2 {
    if wish_dir.length_squared() < 1e-6 {
        return vel;
    }
    let current_speed = vel.dot(wish_dir);
    let add_speed = (AIR_WISH_CAP - current_speed).max(0.0);
    if add_speed <= 0.0 {
        return vel;
    }
    let accel_speed = (AIR_ACCEL * AIR_WISH_CAP * dt).min(add_speed);
    vel + wish_dir * accel_speed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn air_strafe_accelerates_above_walk_speed() {
        // Гравець стрибає вперед (250 u/s) і робить плавний CS air-strafe праворуч на 240 FPS
        let mut vel = Vec2::new(0.0, -WALK_SPEED);
        let dt = 1.0 / 240.0;

        for _ in 0..160 {
            // Оптимальний CS-стрейф: вектор бажаного руху тримається трохи вперед від перпендикуляра до vel
            let forward = vel.normalize();
            let right = Vec2::new(-forward.y, forward.x);
            let wish = (right + forward * 0.14).normalize();
            vel = air_accelerate(vel, wish, dt);
        }

        assert!(
            vel.length() > WALK_SPEED + 2.0,
            "Air-strafe має розганяти швидше за звичайний біг, отримано: {:.2}",
            vel.length()
        );
    }

    #[test]
    fn player_stops_at_wall_and_slides() {
        let wall = MapCollider::from_center_size(Vec3::new(0.0, 1.5, 0.0), Vec3::new(10.0, 3.0, 1.0));
        let (pos, vel, _) = resolve_player_movement(
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(4.0, 0.0, -10.0),
            PLAYER_HEIGHT_STAND,
            0.1,
            &[wall],
        );
        // По Z зупинився перед стіною (0.5 + PLAYER_RADIUS), по X продовжив ковзати
        assert!((pos.z - (0.5 + PLAYER_RADIUS)).abs() < 1e-3);
        assert_eq!(vel.z, 0.0);
        assert!(pos.x > 0.35);
    }

    #[test]
    fn player_lands_on_crate_top() {
        let crate_box = MapCollider::from_center_size(Vec3::new(0.0, 0.75, 0.0), Vec3::new(2.0, 1.5, 2.0));
        let (pos, vel, grounded) = resolve_player_movement(
            Vec3::new(0.0, 1.55, 0.0),
            Vec3::new(0.0, -3.0, 0.0),
            PLAYER_HEIGHT_STAND,
            0.05,
            &[crate_box],
        );
        assert!(grounded);
        assert!((pos.y - 1.5).abs() < 1e-3);
        assert_eq!(vel.y, 0.0);
    }
}
