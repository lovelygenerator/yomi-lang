//! Tests of `grid` through scripts: paths (with the order of equal-cost paths), distances, regions, lines, line of sight,
//! the helpers and errors.

use yomi_core::{Input, Registry, Source, Value, Vm, VmConfig, VmErrorKind, Yield};

const MAP: &str = "use std::grid\n\
const MAP = grid::Grid {\n    width: 4,\n    height: 3,\n    cells: [\n        1, 1, 1, 1,\n        1, 0, 0, 1,\n        1, 1, 3, 1,\n    ],\n}\n\
fn p(x: int, y: int) -> grid::Point {\n    return grid::Point { x: x, y: y }\n}\n\
fn show(ps: list<grid::Point>) -> str {\n    return \"${ps.map(|q| \"${q.x},${q.y}\")}\"\n}\n\
fn route(r: Option<list<grid::Point>>) -> str {\n    if let Some(ps) = r {\n        return show(ps)\n    }\n    return \"None\"\n}\n";

fn registry() -> Registry {
    let mut r = Registry::new();
    r.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut r).unwrap();
    r
}

/// Runs `body` (the lines of the start label, after `MAP`) and returns what it shows, or the runtime error.
fn run(body: &str) -> Result<Vec<String>, VmErrorKind> {
    let src = format!("{MAP}label start {{\n{body}\n}}\n");
    let reg = registry();
    let prog = yomi_core::compile(&[Source::core("main", &src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0;
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    let mut out = Vec::new();
    loop {
        match vm.run().map_err(|e| e.kind)? {
            Yield::Stop { args, .. } => match &args[..] {
                [Value::Str(s)] => out.push(s.to_string()),
                other => panic!("{other:?}"),
            },
            _ => return Ok(out),
        }
        vm.resume(Input::Return(Value::Unit)).unwrap();
    }
}

fn shown(body: &str) -> String {
    run(body).unwrap().join("\n")
}

fn failed(body: &str) -> String {
    match run(body) {
        Err(VmErrorKind::CommandFailed { code, .. }) => code,
        other => panic!("{other:?}"),
    }
}

#[test]
fn path_takes_the_cheapest_route_and_fixes_ties() {
    assert_eq!(
        shown("  @ui::show(route(grid::path(MAP, p(0, 0), p(3, 2))))"),
        "[0,0, 1,0, 2,0, 3,0, 3,1, 3,2]"
    );
    let open = "  let g = grid::new(3, 3)\n  @ui::show(route(grid::path(g, p(0, 0), p(2, 2))))";
    assert_eq!(shown(open), "[0,0, 1,0, 2,0, 2,1, 2,2]");
}

#[test]
fn path_handles_walls_same_cell_and_diagonals() {
    assert_eq!(
        shown(
            "  @ui::show(\"${grid::path(MAP, p(0, 0), p(1, 1))} ${grid::path(MAP, p(1, 1), p(1, 1)).is_some()}\")"
        ),
        "None true"
    );
    let corner = "  let g = grid::Grid { width: 2, height: 2, cells: [1, 0, 0, 1] }\n  @ui::show(\"${grid::path(g, p(0, 0), p(1, 1), diagonal: true)}\")";
    assert_eq!(shown(corner), "None");
    let free = "  let g = grid::new(2, 2)\n  @ui::show(route(grid::path(g, p(0, 0), p(1, 1), diagonal: true)))";
    assert_eq!(shown(free), "[0,0, 1,1]");
}

#[test]
fn distances_region_line_and_visible() {
    assert_eq!(
        shown("  @ui::show(\"${grid::distances(MAP, [p(0, 0)])}\")"),
        "[0, 1, 2, 3, 1, -1, -1, 4, 2, 3, 6, 5]"
    );
    assert_eq!(
        shown("  @ui::show(\"${grid::distances(MAP, [])[0]}\")"),
        "-1"
    );
    assert_eq!(
        shown(
            "  @ui::show(\"${grid::region(MAP, p(0, 0)).len()} ${show(grid::region(MAP, p(1, 1)))}\")"
        ),
        "9 [1,1, 2,1]"
    );
    assert_eq!(
        shown("  @ui::show(show(grid::line(p(0, 0), p(4, 2))))"),
        "[0,0, 1,1, 2,1, 3,2, 4,2]"
    );
    assert_eq!(
        shown(
            "  @ui::show(\"${grid::visible(MAP, p(0, 0), p(3, 0))} ${grid::visible(MAP, p(0, 1), p(3, 1))} ${grid::visible(MAP, p(1, 1), p(2, 1))}\")"
        ),
        "true false true"
    );
}

#[test]
fn helpers_read_and_write_cells_with_ufcs() {
    let body = "  let g = MAP\n  @g.set(p(1, 1), 1)\n  @grid::set(&mut g, p(2, 2), 3)\n  @ui::show(\"${g.get(p(1, 1))} ${g.get(p(2, 2))} ${MAP.get(p(1, 1))} ${route(grid::path(g, p(0, 1), p(3, 1)))}\")";
    assert_eq!(shown(body), "1 3 0 [0,1, 1,1, 1,0, 2,0, 3,0, 3,1]");
}

#[test]
fn bad_boards_and_points_are_runtime_errors() {
    assert_eq!(
        failed(
            "  let g = grid::Grid { width: 2, height: 2, cells: [1] }\n  let n = grid::region(g, p(0, 0)).len()"
        ),
        "grid.bad_shape"
    );
    assert_eq!(
        failed(
            "  let g = grid::Grid { width: 1, height: 1, cells: [-1] }\n  let n = grid::region(g, p(0, 0)).len()"
        ),
        "grid.negative_cell"
    );
    assert_eq!(failed("  let n = MAP.get(p(4, 0))"), "grid.out_of_range");
    assert_eq!(
        failed("  let g = MAP\n  @g.set(p(0, 0), -2)"),
        "grid.negative_cell"
    );
    assert_eq!(failed("  let g = grid::new(2048, 1024)"), "grid.too_large");
}
