use bevy::prelude::Color;

/// Discord OAuth2 (PKCE, Public Client — без CLIENT_SECRET у клієнті)
pub const CLIENT_ID: &str = "1582477026122801194";
pub const GUILD_ID: &str = "1582476773965435013";
pub const REDIRECT_URI: &str = "http://localhost:8080/callback";
pub const CALLBACK_BIND_ADDR: &str = "127.0.0.1:8080";
pub const SCOPES: &str = "identify guilds.members.read";

pub const DISCORD_AUTHORIZE_URL: &str = "https://discord.com/oauth2/authorize";
pub const DISCORD_API_BASE: &str = "https://discord.com/api/v10";
pub const DISCORD_CDN_BASE: &str = "https://cdn.discordapp.com";

/// Локальний файл збереженої сесії Discord (додано в .gitignore!)
pub const SESSION_FILE_PATH: &str = "configs/discord_session.json";

/// Дефолтний ранг, якщо ролей зі списку немає, гравець не на сервері або GUILD_ID ще не вказано
pub const DEFAULT_RANK: &str = "Unranked";

/// Пасхалка: якщо у гравця на сервері є роль `<femboy>`, текст Discord-панелі та рангу
/// замінюється на картинку `resources/poshalochka.jpg`
pub const FEMBOY_ROLE_ID: &str = "1582492817832415423";
pub const EASTER_EGG_IMAGE_PATH: &str = "resources/poshalochka.jpg";

/// Упорядкована сітка рангів: перевіряється суворо зверху вниз, береться перший збіг Role ID.
pub const RANK_ROLES: &[(&str, &str)] = &[
    ("<HD1>", "1582482070553366629"),
    ("<LD1>", "1582482260236570714"),
    ("<HD2>", "1582482297934974976"),
    ("<LD2>", "1582482353161371698"),
    ("<HD3>", "1582482398283694211"),
    ("<LD3>", "1582482450259640351"),
    ("<HD4>", "1582482524956004534"),
    ("<LD4>", "1582482597081129074"),
    ("<HD5>", "1582482634208977016"),
    // TODO: перевірити/замінити на окремий Role ID для <LD5> (зараз збігається з <HD5>)
    ("<LD5>", "1582482634208977016"),
];

pub fn is_guild_configured() -> bool {
    let trimmed = GUILD_ID.trim();
    !trimmed.is_empty()
        && trimmed != "PUT_GUILD_ID_HERE"
        && trimmed.chars().all(|c| c.is_ascii_digit())
}

pub fn has_femboy_role(role_ids: &[String]) -> bool {
    role_ids.iter().any(|id| id == FEMBOY_ROLE_ID)
}

/// Визначає ранг за списком Role ID користувача, суворо зверху вниз за `RANK_ROLES`.
pub fn resolve_rank(role_ids: &[String]) -> &'static str {
    for &(rank_label, target_role_id) in RANK_ROLES {
        if role_ids.iter().any(|id| id == target_role_id) {
            return rank_label;
        }
    }
    DEFAULT_RANK
}

/// Колір бейджа рангу для UI профілю та головного меню
pub fn rank_color(rank: &str) -> Color {
    match rank {
        "<HD1>" => Color::srgb(1.0, 0.82, 0.18),
        "<LD1>" => Color::srgb(1.0, 0.58, 0.16),
        "<HD2>" | "<LD2>" => Color::srgb(0.95, 0.30, 0.42),
        "<HD3>" | "<LD3>" => Color::srgb(0.68, 0.42, 1.0),
        "<HD4>" | "<LD4>" => Color::srgb(0.30, 0.72, 1.0),
        "<HD5>" | "<LD5>" => Color::srgb(0.32, 0.88, 0.56),
        _ => Color::srgb(0.72, 0.76, 0.82),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_resolution_respects_strict_top_down_priority() {
        // Якщо у гравця є і HD4, і HD1 — має вибратися вищий за списком (<HD1>)
        let roles = vec![
            "1582482524956004534".to_string(),
            "1582482070553366629".to_string(),
        ];
        assert_eq!(resolve_rank(&roles), "<HD1>");

        // Окрема перевірка середнього тиру (<LD3>)
        let mid_roles = vec![
            "999999999999999999".to_string(),
            "1582482450259640351".to_string(),
            "1582482597081129074".to_string(),
        ];
        assert_eq!(resolve_rank(&mid_roles), "<LD3>");
    }

    #[test]
    fn rank_resolution_falls_back_to_unranked() {
        assert_eq!(resolve_rank(&[]), DEFAULT_RANK);
        assert_eq!(
            resolve_rank(&["111111111111111111".to_string()]),
            DEFAULT_RANK
        );
    }

    #[test]
    fn femboy_role_detection_works() {
        assert!(!has_femboy_role(&[]));
        assert!(has_femboy_role(&[
            "1582482070553366629".to_string(),
            FEMBOY_ROLE_ID.to_string(),
        ]));
    }
}
