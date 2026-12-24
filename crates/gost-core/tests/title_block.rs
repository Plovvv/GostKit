use gost_core::title_block::{FORM1_HEIGHT, Graph, WIDTH, form1, side_bottom, side_top};

fn overlap(a: &Graph, b: &Graph) -> bool {
    let ([ax0, ay0, ax1, ay1], [bx0, by0, bx1, by1]) = (a.rect, b.rect);
    ax0 < bx1 && bx0 < ax1 && ay0 < by1 && by0 < ay1
}

#[test]
fn graphs_stay_inside_and_do_not_overlap() {
    let form = form1();
    for (i, graph) in form.graphs.iter().enumerate() {
        let [x0, y0, x1, y1] = graph.rect;
        assert!(0.0 <= x0 && x0 < x1 && x1 <= WIDTH, "{}", graph.id);
        assert!(0.0 <= y0 && y0 < y1 && y1 <= FORM1_HEIGHT, "{}", graph.id);
        for other in &form.graphs[i + 1..] {
            assert!(!overlap(graph, other), "{} и {}", graph.id, other.id);
            assert_ne!(graph.id, other.id);
        }
    }
}

#[test]
fn main_graph_sizes_match_form_1() {
    let form = form1();
    let size = |id: &str| {
        let graph = form.graphs.iter().find(|g| g.id == id);
        graph.map(|g| (g.rect[2] - g.rect[0], g.rect[3] - g.rect[1]))
    };
    assert_eq!(size("designation"), Some((110.0, 15.0)));
    assert_eq!(size("version"), Some((10.0, 10.0)));
    assert_eq!(size("name"), Some((70.0, 25.0)));
    assert_eq!(size("material"), Some((70.0, 15.0)));
    assert_eq!(size("mass"), Some((17.0, 15.0)));
    assert_eq!(size("scale"), Some((18.0, 15.0)));
}

#[test]
fn side_strips_have_the_standard_lengths() {
    let end = |block: gost_core::title_block::Block| {
        block.lines.iter().map(|l| l.to[0]).fold(0.0, f64::max)
    };
    assert_eq!(end(side_bottom()), 145.0);
    assert_eq!(end(side_top()), 120.0);
}
