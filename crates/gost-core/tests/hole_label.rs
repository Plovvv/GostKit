use gost_core::hole_label::{Hole, Thread};

fn plain(diameter: f64) -> Hole {
    Hole {
        diameter,
        blind_depth: None,
        thread: None,
        counterbore: None,
        countersink: None,
    }
}

fn thread(designation: &str, class: Option<&str>, left: bool) -> Option<Thread> {
    Some(Thread {
        designation: designation.into(),
        class: class.map(Into::into),
        left,
    })
}

#[test]
fn plain_holes() {
    assert_eq!(plain(5.0).above(), "Ø5");
    let blind = Hole {
        blind_depth: Some(12.0),
        ..plain(6.6)
    };
    assert_eq!(blind.above(), "Ø6,6×12");
}

#[test]
fn threads_show_only_what_the_model_has() {
    let mut hole = Hole {
        thread: thread("M6", None, false),
        blind_depth: Some(14.0),
        ..plain(4.92)
    };
    assert_eq!(hole.above(), "M6");
    hole.thread = thread("M6", Some("6H"), false);
    assert_eq!(hole.above(), "M6-6H");
    hole.thread = thread("M8x1.25", Some("6H"), true);
    assert_eq!(hole.above(), "M8×1,25LH-6H");
}

#[test]
fn counterbore_and_countersink() {
    let bore = Hole {
        counterbore: Some((11.0, 6.0)),
        ..plain(6.6)
    };
    assert_eq!(bore.above(), "Ø6,6/Ø11×6");
    assert_eq!(bore.mouth(), 11.0);
    let sink = Hole {
        countersink: Some((11.0, 90.0)),
        ..plain(5.0)
    };
    assert_eq!(sink.above(), "Ø5/Ø11×90°");
}

#[test]
fn the_count_is_written_from_two() {
    assert_eq!(Hole::below(1), None);
    assert_eq!(Hole::below(4).as_deref(), Some("4 отв."));
}
