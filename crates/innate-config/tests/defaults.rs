//! Built-in defaults (contracts/config.md "Schema and defaults", research R13).

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "test helpers panic on failure"
)]

use std::fs;

use innate_config::{
    AccelProfile, Action, Binding, Config, Direction, KeyCombo, KeyboardConfig, ModKey, Modifier,
    PointerConfig, Rgba, TouchpadConfig, load,
};

#[test]
fn missing_file_gives_defaults() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("innate").join("config.kdl");
    assert_eq!(load(&path), Ok(Config::default()));
    assert!(!path.exists(), "Innate never creates the config file");
}

#[test]
fn empty_file_gives_defaults() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("config.kdl");
    fs::write(&path, "").expect("write");
    assert_eq!(load(&path), Ok(Config::default()));
}

#[test]
fn keyboard_defaults() {
    assert_eq!(
        Config::default().keyboard,
        KeyboardConfig {
            layout: "us".into(),
            variant: String::new(),
            model: String::new(),
            options: String::new(),
            repeat_rate: 25,
            repeat_delay: 600,
            numlock: false,
        }
    );
}

#[test]
fn pointer_and_touchpad_defaults() {
    let config = Config::default();
    assert_eq!(
        config.pointer,
        PointerConfig {
            accel_speed: 0.0,
            accel_profile: AccelProfile::Adaptive,
            natural_scroll: false,
            left_handed: false,
        }
    );
    assert_eq!(
        config.touchpad,
        TouchpadConfig {
            accel_speed: 0.0,
            accel_profile: AccelProfile::Adaptive,
            natural_scroll: false,
            left_handed: false,
            tap: false,
            dwt: true,
        }
    );
}

#[test]
fn top_level_defaults() {
    let config = Config::default();
    assert_eq!(config.mod_key, ModKey::Super);
    assert!(config.auto_reload);
    assert_eq!(
        config.background_color,
        Rgba {
            r: 0x30,
            g: 0x30,
            b: 0x30,
            a: 0xff
        }
    );
    assert_eq!(
        config.lock_color,
        Rgba {
            r: 0,
            g: 0,
            b: 0,
            a: 0xff
        }
    );
    assert!(config.outputs.is_empty(), "no output blocks by default");
    assert!(
        config.spawn_at_startup.is_empty(),
        "nothing spawned by default"
    );
}

#[test]
fn default_bindings_are_exactly_research_r13() {
    use Modifier::{Mod, Shift};

    let expected = [
        (
            KeyCombo::new(&[Mod], "Return"),
            Action::Spawn(vec!["foot".into()]),
        ),
        (
            KeyCombo::new(&[Mod], "Tab"),
            Action::WindowCycle(Direction::Next),
        ),
        (
            KeyCombo::new(&[Mod, Shift], "Tab"),
            Action::WindowCycle(Direction::Previous),
        ),
        (KeyCombo::new(&[Mod], "Q"), Action::WindowClose),
        (KeyCombo::new(&[Mod], "F"), Action::WindowFullscreenToggle),
        (KeyCombo::new(&[Mod], "O"), Action::OutputFocusNext),
        (
            KeyCombo::new(&[Mod, Shift], "O"),
            Action::WindowMoveToOutput,
        ),
        (KeyCombo::new(&[Mod, Shift], "R"), Action::Reload),
        (KeyCombo::new(&[Mod, Shift], "E"), Action::Quit),
    ];

    let binds = &Config::default().binds;
    assert_eq!(binds.len(), expected.len(), "no extra default bindings");
    for (combo, action) in expected {
        assert_eq!(
            binds.get(&combo),
            Some(&Binding {
                action,
                repeat: false,
            }),
            "{combo:?}"
        );
    }
}

#[test]
fn key_combo_modifier_order_does_not_matter() {
    use Modifier::{Mod, Shift};
    assert_eq!(
        KeyCombo::new(&[Mod, Shift], "Tab"),
        KeyCombo::new(&[Shift, Mod], "Tab")
    );
    assert_ne!(
        KeyCombo::new(&[Mod], "Tab"),
        KeyCombo::new(&[Mod, Shift], "Tab")
    );
}
