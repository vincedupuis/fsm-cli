//! The drawings (`tests/drawings`): machines with their layout files, and the SVG `fsm export` draws for them
//! (`svg::draw`), compared byte for byte. After a change of the drawing: `FSM_UPDATE_DRAWINGS=1 cargo test --test
//! drawings`, then check the SVGs. Other programs that draw these machines can check themselves against these files.

use std::path::Path;

#[test]
fn draws_the_machines_as_their_svg() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/drawings");
    let update = std::env::var("FSM_UPDATE_DRAWINGS").is_ok_and(|v| !v.is_empty());
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".fsm").map(str::to_string))
        .collect();
    names.sort();
    assert!(names.len() >= 20, "{} machines", names.len());
    let mut failed = Vec::new();
    for name in &names {
        let model = std::fs::read_to_string(dir.join(format!("{name}.fsm"))).unwrap();
        let layout = std::fs::read_to_string(dir.join(format!("{name}.fsm.layout"))).ok();
        let svg = fsm_cli::svg::draw(&model, layout.as_deref()).unwrap_or_else(|p| panic!("{name}: {p:?}"));
        let file = dir.join(format!("{name}.svg"));
        if update {
            std::fs::write(&file, &svg).unwrap();
        } else if std::fs::read_to_string(&file).map(|s| s.replace("\r\n", "\n")).ok().as_deref() != Some(svg.as_str())
        {
            failed.push(name.clone());
        }
    }
    assert!(failed.is_empty(), "drawn differently from their SVG (FSM_UPDATE_DRAWINGS=1 rewrites them): {failed:?}");
}
