//! Built-in defaults (contracts/config.md "Schema and defaults", research R13).

use std::collections::BTreeMap;

use crate::model::{
    AccelProfile, Action, Binding, Config, Direction, KeyCombo, KeyboardConfig, ModKey, Modifier,
    PointerConfig, Rgba, TouchpadConfig,
};

impl Default for Config {
    fn default() -> Self {
        Self {
            keyboard: KeyboardConfig::default(),
            pointer: PointerConfig::default(),
            touchpad: TouchpadConfig::default(),
            outputs: Vec::new(),
            mod_key: ModKey::Super,
            binds: default_binds(),
            spawn_at_startup: Vec::new(),
            auto_reload: true,
            background_color: Rgba {
                r: 0x30,
                g: 0x30,
                b: 0x30,
                a: 0xff,
            },
            lock_color: Rgba {
                r: 0,
                g: 0,
                b: 0,
                a: 0xff,
            },
        }
    }
}

impl Default for KeyboardConfig {
    fn default() -> Self {
        Self {
            layout: "us".into(),
            variant: String::new(),
            model: String::new(),
            options: String::new(),
            repeat_rate: 25,
            repeat_delay: 600,
            numlock: false,
        }
    }
}

impl Default for PointerConfig {
    fn default() -> Self {
        Self {
            accel_speed: 0.0,
            accel_profile: AccelProfile::Adaptive,
            natural_scroll: false,
            left_handed: false,
        }
    }
}

impl Default for TouchpadConfig {
    fn default() -> Self {
        Self {
            accel_speed: 0.0,
            accel_profile: AccelProfile::Adaptive,
            natural_scroll: false,
            left_handed: false,
            tap: false,
            dwt: true,
        }
    }
}

fn default_binds() -> BTreeMap<KeyCombo, Binding> {
    use Modifier::{Mod, Shift};

    [
        (&[Mod][..], "Return", Action::Spawn(vec!["foot".into()])),
        (&[Mod], "Tab", Action::WindowCycle(Direction::Next)),
        (
            &[Mod, Shift],
            "Tab",
            Action::WindowCycle(Direction::Previous),
        ),
        (&[Mod], "Q", Action::WindowClose),
        (&[Mod], "F", Action::WindowFullscreenToggle),
        (&[Mod], "O", Action::OutputFocusNext),
        (&[Mod, Shift], "O", Action::WindowMoveToOutput),
        (&[Mod, Shift], "R", Action::Reload),
        (&[Mod, Shift], "E", Action::Quit),
    ]
    .into_iter()
    .map(|(modifiers, key, action)| {
        (
            KeyCombo::new(modifiers, key),
            Binding {
                action,
                repeat: false,
            },
        )
    })
    .collect()
}
