use gost_solidcraft::template::{PAPERS, template};
use std::path::Path;

#[test]
fn committed_templates_are_up_to_date() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates");
    for paper in PAPERS {
        let file = folder.join(format!("gost-{}.json", paper.code));
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let saved: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        assert_eq!(
            saved,
            template(paper),
            "{}: cargo run --bin gost-templates -- templates",
            file.display()
        );
    }
}
