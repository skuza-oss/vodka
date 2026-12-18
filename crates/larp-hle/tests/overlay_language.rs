//! Exercise the real F10 input and persistence paths outside cfg(test).
use larp_hle::settings::{self, CONFIRM, RIGHT, TOGGLE};
use std::fs;

#[test]
fn language_changes_live_and_survives_reload() {
    const CHILD: &str = "VODKA_TEST_LANGUAGE_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .env(CHILD, "1")
            .env_remove("LARP_LANGUAGE")
            .args(["--exact", "language_changes_live_and_survives_reload", "--nocapture"])
            .output()
            .unwrap();
        assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).contains("1 passed"),
            "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        return;
    }
    let dir = std::env::temp_dir().join(format!("vodka-lang-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("settings.ini");
    fs::write(&path, "[picture]\nlanguage = en\nframe_rate = 60\n").unwrap();
    settings::load(path.clone());
    let press = |key| {
        settings::input(key, true);
        settings::input(0, false);
    };
    assert_eq!(larp_core::i18n::language(), "en");
    press(TOGGLE);
    for &tag in &larp_game::settings::LANGUAGE_TAGS[1..] {
        press(CONFIRM);
        press(RIGHT);
        press(CONFIRM);
        assert_eq!(larp_core::i18n::language(), tag);
        let saved = fs::read_to_string(&path).unwrap();
        assert!(saved.contains(&format!("language = {tag}")), "{saved}");
        assert!(saved.contains("frame_rate = 60"));
    }
    press(TOGGLE);
    larp_core::i18n::set_language(Some("en"));
    settings::load(path.clone());
    assert_eq!(larp_core::i18n::language(), "it");
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
}
