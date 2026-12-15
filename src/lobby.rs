use crate::weapon::WeaponKind;
use bevy::prelude::*;

pub struct LobbyPlugin;

impl Plugin for LobbyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LobbyConfig>();
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum WeaponRule {
    #[default]
    All,
    OnlyAwp,
    OnlyGlock,
    OnlyAk47,
    OnlyUsp,
}

impl WeaponRule {
    pub fn label(self) -> &'static str {
        match self {
            WeaponRule::All => "Вся зброя",
            WeaponRule::OnlyAwp => "Only AWP",
            WeaponRule::OnlyGlock => "Only Glock",
            WeaponRule::OnlyAk47 => "Only AK-47",
            WeaponRule::OnlyUsp => "Only USP-S",
        }
    }

    pub fn forced_weapon(self) -> Option<WeaponKind> {
        match self {
            WeaponRule::All => None,
            WeaponRule::OnlyAwp => Some(WeaponKind::Awp),
            WeaponRule::OnlyGlock => Some(WeaponKind::Glock17),
            WeaponRule::OnlyAk47 => Some(WeaponKind::Ak47),
            WeaponRule::OnlyUsp => Some(WeaponKind::UspS),
        }
    }

    pub fn allows_buy_menu(self) -> bool {
        self == WeaponRule::All
    }
}

#[derive(Resource, Clone, Debug, Default)]
pub struct LobbyConfig {
    pub weapon_rule: WeaponRule,
    pub low_gravity: bool,
    pub headshot_only: bool,
    pub turbo_speed: bool,
    pub needs_reset: bool,
}

impl LobbyConfig {
    pub fn request_reset(&mut self) {
        self.needs_reset = true;
    }

    pub fn gravity_multiplier(&self) -> f32 {
        if self.low_gravity {
            0.38
        } else {
            1.0
        }
    }

    pub fn speed_multiplier(&self) -> f32 {
        if self.turbo_speed {
            1.45
        } else {
            1.0
        }
    }

    pub fn active_modifiers_summary(&self) -> String {
        let mut tags = Vec::new();
        if self.weapon_rule != WeaponRule::All {
            tags.push(self.weapon_rule.label());
        }
        if self.low_gravity {
            tags.push("LOW GRAV");
        }
        if self.headshot_only {
            tags.push("HS ONLY");
        }
        if self.turbo_speed {
            tags.push("TURBO");
        }
        tags.join(" | ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lobby_modifiers_affect_rules_and_multipliers() {
        let mut cfg = LobbyConfig::default();
        assert_eq!(cfg.gravity_multiplier(), 1.0);
        assert_eq!(cfg.speed_multiplier(), 1.0);
        assert!(cfg.weapon_rule.allows_buy_menu());

        cfg.weapon_rule = WeaponRule::OnlyAwp;
        cfg.low_gravity = true;
        cfg.headshot_only = true;
        cfg.turbo_speed = true;
        assert_eq!(cfg.weapon_rule.forced_weapon(), Some(WeaponKind::Awp));
        assert!(!cfg.weapon_rule.allows_buy_menu());
        assert!(cfg.gravity_multiplier() < 0.5);
        assert!(cfg.speed_multiplier() > 1.3);
        assert!(cfg.active_modifiers_summary().contains("HS ONLY"));
    }
}
