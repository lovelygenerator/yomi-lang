//! The `grid` package: searches on a board of cells (a tile map): shortest paths, distance tables, regions of the same
//! value, the cells on a line and line of sight. Query commands only (`spec/packages/grid.md`).
//!
//! Every search fixes the order it looks at cells (the order of candidates and of neighbours), so the result depends only
//! on the input, even when several paths cost the same.

use crate::prelude::*;

use alloc::collections::BinaryHeap;
use core::cmp::Reverse;

use yomi_core::{CommandError, Ctx, Mut, Package, PackageReg, Value, YomiType};

/// A board (`grid::Grid`). The value of cell `(x, y)` is `cells[y * width + x]`: `0` is a wall, `1` or more is the cost of
/// entering the cell.
#[derive(Debug, Clone, PartialEq, Eq, YomiType)]
#[yomi(namespace = "grid")]
#[non_exhaustive]
pub struct Grid {
    /// The number of columns.
    pub width: i64,
    /// The number of rows.
    pub height: i64,
    /// The values of the cells, row by row from the top.
    pub cells: Vec<i64>,
}

impl Grid {
    /// A board of `width` × `height` cells, with their values row by row from the top.
    pub fn new(width: i64, height: i64, cells: Vec<i64>) -> Grid {
        Grid {
            width,
            height,
            cells,
        }
    }
}

/// A cell (`grid::Point`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, YomiType)]
#[yomi(namespace = "grid")]
pub struct Point {
    /// The column.
    pub x: i64,
    /// The row.
    pub y: i64,
}

/// The most cells `grid::new` makes, and the most cells on a line.
const MAX_CELLS: i64 = 1 << 20;

/// The `grid` package.
pub struct GridPkg;

impl Package for GridPkg {
    const NAME: &'static str = "grid";
    const STD: bool = true;
    const RULES_VERSION: u32 = 1;
    type State = ();
    type Persistent = ();
    type Cues = ();

    fn register(reg: &mut PackageReg<'_, Self>) {
        let diagonal = || [("diagonal", Value::Bool(false))];
        reg.ty::<Grid>();
        reg.ty::<Point>();
        reg.query(
            "grid::new",
            |_: &Ctx<GridPkg>, width: i64, height: i64, fill: i64| new(width, height, fill),
        )
        .charge_by_size()
        .param_names(&["width", "height", "fill"])
        .defaults(&[("fill", Value::Int(1))]);
        reg.query("grid::get", |_: &Ctx<GridPkg>, g: Grid, p: Point| {
            let b = Board::shape("grid::get", &g)?;
            Ok::<_, CommandError>(g.cells[b.index("grid::get", p)?])
        })
        .charge_by_size()
        .param_names(&["g", "p"]);
        reg.query(
            "grid::set",
            |_: &Ctx<GridPkg>, g: Mut<Grid>, p: Point, value: i64| {
                let cmd = "grid::set";
                let mut g = g.borrow_mut();
                let i = Board::shape(cmd, &g)?.index(cmd, p)?;
                if value < 0 {
                    return Err(negative(cmd, p.x, p.y, value));
                }
                g.cells[i] = value;
                Ok::<_, CommandError>(())
            },
        )
        .charge_by_size()
        .param_names(&["g", "p", "value"]);
        reg.query(
            "grid::path",
            |ctx: &Ctx<GridPkg>, g: Grid, from: Point, to: Point, diagonal: bool| {
                let cmd = "grid::path";
                let b = Board::checked(cmd, &g)?;
                let (s, t) = (b.index(cmd, from)?, b.index(cmd, to)?);
                path(ctx, &b, s, t, diagonal)
            },
        )
        .charge_by_size()
        .param_names(&["g", "from", "to", "diagonal"])
        .defaults(&diagonal());
        reg.query(
            "grid::distances",
            |ctx: &Ctx<GridPkg>, g: Grid, froms: Vec<Point>, diagonal: bool| {
                let cmd = "grid::distances";
                let b = Board::checked(cmd, &g)?;
                let sources = froms
                    .iter()
                    .map(|&p| b.index(cmd, p))
                    .collect::<Result<Vec<usize>, _>>()?;
                distances(ctx, &b, &sources, diagonal)
            },
        )
        .charge_by_size()
        .param_names(&["g", "froms", "diagonal"])
        .defaults(&diagonal());
        reg.query(
            "grid::region",
            |ctx: &Ctx<GridPkg>, g: Grid, start: Point, diagonal: bool| {
                let cmd = "grid::region";
                let b = Board::checked(cmd, &g)?;
                let s = b.index(cmd, start)?;
                region(ctx, &b, s, diagonal)
            },
        )
        .charge_by_size()
        .param_names(&["g", "start", "diagonal"])
        .defaults(&diagonal());
        reg.query("grid::line", |_: &Ctx<GridPkg>, a: Point, b: Point| {
            line("grid::line", a, b)
        })
        .charge_by_size()
        .param_names(&["a", "b"]);
        reg.query(
            "grid::visible",
            |_: &Ctx<GridPkg>, g: Grid, a: Point, b: Point| {
                let cmd = "grid::visible";
                let board = Board::checked(cmd, &g)?;
                board.index(cmd, a)?;
                board.index(cmd, b)?;
                let cells = line(cmd, a, b)?;
                let inner = &cells[1..cells.len().saturating_sub(1).max(1)];
                Ok::<_, CommandError>(
                    inner
                        .iter()
                        .all(|&p| board.passable(board.at(p.x as usize, p.y as usize))),
                )
            },
        )
        .charge_by_size()
        .param_names(&["g", "a", "b"]);
    }
}

/// A board whose shape has been checked.
struct Board<'g> {
    w: usize,
    h: usize,
    cells: &'g [i64],
}

impl<'g> Board<'g> {
    /// Checks only the shape.
    fn shape(cmd: &'static str, g: &'g Grid) -> Result<Self, CommandError> {
        let size = (g.width >= 1 && g.height >= 1)
            .then(|| g.width.checked_mul(g.height))
            .flatten();
        if size != Some(g.cells.len() as i64) {
            return Err(CommandError::with_code(
                "grid.bad_shape",
                [
                    ("command", cmd.into()),
                    ("width", g.width.into()),
                    ("height", g.height.into()),
                    ("len", (g.cells.len() as i64).into()),
                ],
            ));
        }
        Ok(Self {
            w: g.width as usize,
            h: g.height as usize,
            cells: &g.cells,
        })
    }

    /// Checks the shape and that no cell is negative.
    fn checked(cmd: &'static str, g: &'g Grid) -> Result<Self, CommandError> {
        let b = Self::shape(cmd, g)?;
        if let Some(i) = g.cells.iter().position(|&v| v < 0) {
            return Err(negative(
                cmd,
                (i % b.w) as i64,
                (i / b.w) as i64,
                g.cells[i],
            ));
        }
        Ok(b)
    }

    fn index(&self, cmd: &'static str, p: Point) -> Result<usize, CommandError> {
        if p.x < 0 || p.y < 0 || p.x as u64 >= self.w as u64 || p.y as u64 >= self.h as u64 {
            return Err(CommandError::with_code(
                "grid.out_of_range",
                [
                    ("command", cmd.into()),
                    ("x", p.x.into()),
                    ("y", p.y.into()),
                ],
            ));
        }
        Ok(p.y as usize * self.w + p.x as usize)
    }

    fn at(&self, x: usize, y: usize) -> usize {
        y * self.w + x
    }

    fn passable(&self, i: usize) -> bool {
        self.cells[i] >= 1
    }

    fn point(&self, i: usize) -> Point {
        Point {
            x: (i % self.w) as i64,
            y: (i / self.w) as i64,
        }
    }

    /// The neighbours of cell `i` in the order of the spec (up, right, down, left, then up-right, down-right, down-left,
    /// up-left), each with whether moving there is allowed without cutting the corner of a wall.
    fn neighbours(&self, i: usize, diagonal: bool) -> impl Iterator<Item = (usize, bool)> + '_ {
        const STEPS: [(i64, i64); 8] = [
            (0, -1),
            (1, 0),
            (0, 1),
            (-1, 0),
            (1, -1),
            (1, 1),
            (-1, 1),
            (-1, -1),
        ];
        let (x, y) = ((i % self.w) as i64, (i / self.w) as i64);
        let count = if diagonal { 8 } else { 4 };
        STEPS[..count].iter().filter_map(move |&(dx, dy)| {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= self.w as i64 || ny >= self.h as i64 {
                return None;
            }
            let corner = dx == 0
                || dy == 0
                || (self.passable(self.at(nx as usize, y as usize))
                    && self.passable(self.at(x as usize, ny as usize)));
            Some((self.at(nx as usize, ny as usize), corner))
        })
    }
}

fn negative(cmd: &'static str, x: i64, y: i64, value: i64) -> CommandError {
    CommandError::with_code(
        "grid.negative_cell",
        [
            ("command", cmd.into()),
            ("x", x.into()),
            ("y", y.into()),
            ("value", value.into()),
        ],
    )
}

fn new(width: i64, height: i64, fill: i64) -> Result<Grid, CommandError> {
    let cmd = "grid::new";
    if width < 1 || height < 1 {
        return Err(CommandError::with_code(
            "grid.bad_shape",
            [
                ("command", cmd.into()),
                ("width", width.into()),
                ("height", height.into()),
                ("len", (-1_i64).into()),
            ],
        ));
    }
    if width.checked_mul(height).is_none_or(|n| n > MAX_CELLS) {
        return Err(CommandError::with_code(
            "grid.too_large",
            [
                ("command", cmd.into()),
                ("width", width.into()),
                ("height", height.into()),
            ],
        ));
    }
    if fill < 0 {
        return Err(negative(cmd, 0, 0, fill));
    }
    Ok(Grid {
        width,
        height,
        cells: vec![fill; (width * height) as usize],
    })
}

/// Adds the cost of the cells taken out of a search: one unit for every 16 cells.
struct Taken<'a, 'c> {
    ctx: &'a Ctx<'c, GridPkg>,
    n: u64,
}

impl Taken<'_, '_> {
    fn take(&mut self) -> Result<(), CommandError> {
        self.n += 1;
        if self.n.is_multiple_of(16) {
            self.ctx.charge(1)?;
        }
        Ok(())
    }
}

fn path(
    ctx: &Ctx<GridPkg>,
    b: &Board,
    s: usize,
    t: usize,
    diagonal: bool,
) -> Result<Option<Vec<Point>>, CommandError> {
    if s == t {
        return Ok(Some(vec![b.point(s)]));
    }
    if !b.passable(t) {
        return Ok(None);
    }
    let (tx, ty) = ((t % b.w) as i64, (t / b.w) as i64);
    let estimate = |i: usize| -> u128 {
        let dx = ((i % b.w) as i64).abs_diff(tx) as u128;
        let dy = ((i / b.w) as i64).abs_diff(ty) as u128;
        if diagonal { dx.max(dy) } else { dx + dy }
    };
    let n = b.cells.len();
    let mut cost = vec![u128::MAX; n];
    let mut came = vec![usize::MAX; n];
    let mut closed = vec![false; n];
    let mut open = BinaryHeap::new();
    let mut taken = Taken { ctx, n: 0 };
    cost[s] = 0;
    open.push(Reverse((estimate(s), estimate(s), s)));
    while let Some(Reverse((_, _, i))) = open.pop() {
        if closed[i] {
            continue;
        }
        closed[i] = true;
        taken.take()?;
        if i == t {
            let mut route = vec![b.point(t)];
            let mut at = t;
            while at != s {
                at = came[at];
                route.push(b.point(at));
            }
            route.reverse();
            return Ok(Some(route));
        }
        for (j, allowed) in b.neighbours(i, diagonal) {
            if !allowed || closed[j] || !b.passable(j) {
                continue;
            }
            let next = cost[i] + b.cells[j] as u128;
            if next < cost[j] {
                cost[j] = next;
                came[j] = i;
                let h = estimate(j);
                open.push(Reverse((next + h, h, j)));
            }
        }
    }
    Ok(None)
}

fn distances(
    ctx: &Ctx<GridPkg>,
    b: &Board,
    sources: &[usize],
    diagonal: bool,
) -> Result<Vec<i64>, CommandError> {
    let n = b.cells.len();
    let mut cost = vec![u128::MAX; n];
    let mut done = vec![false; n];
    let mut open = BinaryHeap::new();
    let mut taken = Taken { ctx, n: 0 };
    for &s in sources {
        if cost[s] != 0 {
            cost[s] = 0;
            open.push(Reverse((0_u128, s)));
        }
    }
    while let Some(Reverse((d, i))) = open.pop() {
        if done[i] {
            continue;
        }
        done[i] = true;
        taken.take()?;
        for (j, allowed) in b.neighbours(i, diagonal) {
            if !allowed || done[j] || !b.passable(j) {
                continue;
            }
            let next = d + b.cells[j] as u128;
            if next < cost[j] {
                cost[j] = next;
                open.push(Reverse((next, j)));
            }
        }
    }
    Ok(cost
        .into_iter()
        .map(|c| match c {
            u128::MAX => -1,
            c => i64::try_from(c).unwrap_or(i64::MAX),
        })
        .collect())
}

fn region(
    ctx: &Ctx<GridPkg>,
    b: &Board,
    s: usize,
    diagonal: bool,
) -> Result<Vec<Point>, CommandError> {
    let value = b.cells[s];
    let mut seen = vec![false; b.cells.len()];
    let mut stack = vec![s];
    let mut taken = Taken { ctx, n: 0 };
    seen[s] = true;
    while let Some(i) = stack.pop() {
        taken.take()?;
        for (j, _) in b.neighbours(i, diagonal) {
            if !seen[j] && b.cells[j] == value {
                seen[j] = true;
                stack.push(j);
            }
        }
    }
    Ok(seen
        .iter()
        .enumerate()
        .filter(|(_, s)| **s)
        .map(|(i, _)| b.point(i))
        .collect())
}

fn line(cmd: &'static str, a: Point, b: Point) -> Result<Vec<Point>, CommandError> {
    let dx = (i128::from(b.x) - i128::from(a.x)).abs();
    let dy = (i128::from(b.y) - i128::from(a.y)).abs();
    let len = dx.max(dy) + 1;
    if len > i128::from(MAX_CELLS) {
        return Err(CommandError::with_code(
            "grid.line_too_long",
            [
                ("command", cmd.into()),
                ("len", i64::try_from(len).unwrap_or(-1).into()),
            ],
        ));
    }
    let (dx, dy) = (dx as i64, -(dy as i64));
    let (sx, sy) = (
        if a.x < b.x { 1 } else { -1 },
        if a.y < b.y { 1 } else { -1 },
    );
    let (mut x, mut y, mut err) = (a.x, a.y, dx + dy);
    let mut out = Vec::with_capacity(len as usize);
    loop {
        out.push(Point { x, y });
        if x == b.x && y == b.y {
            return Ok(out);
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pts(v: &[(i64, i64)]) -> Vec<Point> {
        v.iter().map(|&(x, y)| Point { x, y }).collect()
    }

    // @spec: pkg-grid.line.length pkg-grid.line.setup pkg-grid.line.step
    #[test]
    fn line_follows_bresenham_in_every_direction() {
        let p = |x, y| Point { x, y };
        assert_eq!(
            line("t", p(0, 0), p(4, 2)).unwrap(),
            pts(&[(0, 0), (1, 1), (2, 1), (3, 2), (4, 2)])
        );
        assert_eq!(
            line("t", p(0, 0), p(-2, -4)).unwrap(),
            pts(&[(0, 0), (-1, -1), (-1, -2), (-2, -3), (-2, -4)])
        );
        assert_eq!(line("t", p(3, 3), p(3, 3)).unwrap(), pts(&[(3, 3)]));
        assert_eq!(
            line("t", p(i64::MIN, 0), p(i64::MAX, 0))
                .unwrap_err()
                .code(),
            "grid.line_too_long"
        );
    }

    // @spec: pkg-grid.board-checked
    #[test]
    fn new_checks_shape_size_and_fill() {
        assert_eq!(new(2, 3, 1).unwrap().cells, vec![1; 6]);
        assert_eq!(new(0, 3, 1).unwrap_err().code(), "grid.bad_shape");
        assert_eq!(new(1 << 20, 2, 1).unwrap_err().code(), "grid.too_large");
        assert_eq!(new(i64::MAX, 2, 1).unwrap_err().code(), "grid.too_large");
        assert_eq!(new(2, 2, -1).unwrap_err().code(), "grid.negative_cell");
    }
}
