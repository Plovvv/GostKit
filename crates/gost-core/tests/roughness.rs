use gost_core::roughness::{
    CORNER, ON_VIEW, Piece, Roughness, Sign, extent, fits_directly, mark, on_leader,
};

fn ra(sign: Sign, rest: bool) -> Roughness {
    Roughness {
        sign,
        value: "Ra 3,2".into(),
        process: String::new(),
        rest,
    }
}

fn lines(pieces: &[Piece]) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
    pieces.iter().filter_map(|piece| match piece {
        Piece::Line(a, b, _) => Some((*a, *b)),
        _ => None,
    })
}

#[test]
fn sizes_stay_inside_the_standard() {
    for size in [ON_VIEW, CORNER] {
        assert!(size.top >= 1.5 * size.h && size.top <= 5.0 * size.h);
    }
}

#[test]
fn legs_stand_at_sixty_degrees() {
    let pieces = mark(&ra(Sign::Any, false), ON_VIEW, 15.0, 0.0);
    for (a, b) in lines(&pieces).take(2) {
        let slope = ((b[1] - a[1]) / (b[0] - a[0])).abs();
        assert!((slope - 3f64.sqrt()).abs() < 1e-9);
    }
}

#[test]
fn value_sits_under_the_shelf_and_right_of_the_leg() {
    let pieces = mark(&ra(Sign::Removal, false), ON_VIEW, 15.0, 0.0);
    let Some(Piece::Text { at, cap, .. }) = pieces.iter().find(|p| matches!(p, Piece::Text { .. }))
    else {
        panic!("нет значения");
    };
    // Значение стоит у основания галочки, а не висит под полкой (черт. 12).
    assert!(at[1] > 0.0 && at[1] < cap / 2.0);
    assert!(at[1] + cap < ON_VIEW.top);
    assert!(at[0] > (at[1] + cap) / 3f64.sqrt());
    // Обе ветви, перекладина и полка.
    assert_eq!(lines(&pieces).count(), 4);
}

#[test]
fn bare_sign_has_no_shelf() {
    let bare = Roughness {
        value: String::new(),
        ..ra(Sign::Any, false)
    };
    assert_eq!(mark(&bare, ON_VIEW, 0.0, 0.0).len(), 2);
}

#[test]
fn rest_sign_widens_the_mark() {
    let plain = mark(&ra(Sign::Any, false), CORNER, 20.0, 0.0);
    let rest = mark(&ra(Sign::Any, true), CORNER, 20.0, 0.0);
    assert!(extent(&rest, 20.0)[0] > extent(&plain, 20.0)[0] + 8.0);
}

#[test]
fn shelf_covers_the_rest_sign_and_only_the_corner_is_thick() {
    let pieces = mark(&ra(Sign::Any, true), CORNER, 20.0, 0.0);
    let shelf = lines(&pieces)
        .find(|(a, b)| a[1] == CORNER.top && b[1] == CORNER.top)
        .unwrap();
    assert!(shelf.1[0] >= extent(&pieces, 0.0)[0]);
    let thin = pieces
        .iter()
        .filter(|p| matches!(p, Piece::Line(_, _, false)))
        .count();
    // Тонкие только две ветви галочки в скобках.
    assert_eq!(thin, 2);
}

#[test]
fn upside_down_surfaces_need_a_leader() {
    for turn in [0.0, 45.0, 90.0, -45.0, -59.0, 360.0] {
        assert!(fits_directly(turn), "{turn}");
    }
    for turn in [180.0, -90.0, 270.0, 135.0, -135.0, -60.0, -75.0, 95.0] {
        assert!(!fits_directly(turn), "{turn}");
    }
}

#[test]
fn leader_leaves_along_the_normal() {
    for turn in [180.0, -90.0] {
        let pieces = on_leader(&ra(Sign::Any, false), turn, 10.0, 15.0, 0.0);
        let (tip, knee) = lines(&pieces).next().unwrap();
        assert_eq!(tip, [0.0, 0.0]);
        let angle = knee[1].atan2(knee[0]).to_degrees();
        assert!((angle - (turn + 90.0 - 360.0 * f64::from(turn + 90.0 > 180.0))).abs() < 1e-6);
    }
}
