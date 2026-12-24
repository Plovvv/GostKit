#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::Path;

use gost_core::profiles::Profiles;
use gost_model::Materials;

fn read(path: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path),
    )
    .unwrap()
}

#[test]
fn sheet_of_d16_is_written_as_a_fraction() {
    let profiles: Profiles = toml::from_str(&read("data/profiles.toml")).unwrap();
    let materials: Materials = toml::from_str(&read("data/materials.toml")).unwrap();
    for p in &profiles.profile {
        assert!(p.sizes_mm.windows(2).all(|w| w[0] < w[1]), "{}", p.id);
    }
    let sheet = profiles
        .profile
        .iter()
        .find(|p| p.id == "sheet-gost21631")
        .unwrap();
    let d16 = materials
        .material
        .iter()
        .find(|m| m.id == "al-d16")
        .unwrap();
    assert_eq!(
        sheet.designation(4.0, d16).unwrap(),
        "Лист 4 ГОСТ 21631-2023 / Д16 ГОСТ 4784-2019"
    );
    assert_eq!(sheet.designation(4.1, d16), None);
}
