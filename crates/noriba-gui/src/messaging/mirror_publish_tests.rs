//! Tests of `mirror_publish.rs`.

use super::*;

fn snap(id: u8, generation: u64) -> PublishCmd {
    PublishCmd::Screen(Arc::new(ScreenSnapshot {
        id: [id; 16],
        generation,
        cols: 1,
        lines: 1,
        rows: vec![Row::blank(1)],
        cursor: WireCursor {
            col: 0,
            row: 0,
            visible: true,
            style: 0,
        },
    }))
}

fn shape(batch: &[PublishCmd]) -> Vec<String> {
    batch
        .iter()
        .map(|c| match c {
            PublishCmd::Terminals { .. } => "T".to_string(),
            PublishCmd::Gone(id) => format!("G{}", id[0]),
            PublishCmd::Screen(s) => format!("S{}/{}", s.id[0], s.generation),
            PublishCmd::InputResult { seq, .. } => format!("R{seq}"),
            PublishCmd::Lists => "L".to_string(),
            PublishCmd::Close => "C".to_string(),
        })
        .collect()
}

#[test]
fn coalescing_keeps_the_newest_screen_per_terminal_and_the_order_of_the_rest() {
    let batch = vec![
        snap(1, 1),
        PublishCmd::Terminals {
            all: Vec::new(),
            kinds: Vec::new(),
        },
        snap(2, 1),
        snap(1, 2),
        PublishCmd::Gone([3; 16]),
        snap(1, 3),
        PublishCmd::Close,
    ];
    assert_eq!(
        shape(&coalesce_screens(batch)),
        ["T", "S2/1", "G3", "S1/3", "C"]
    );
}
