//! `yomi store schema`: the SQL that makes the tables of `[store.tables]` fit their types (section 6.24).

use std::io::Write;

use lingokit::Localizer;

use crate::commands::schema::{ProjectOptions, load};

/// Writes the SQL to `out`. Returns the exit code.
pub fn schema<O: Write, E: Write>(
    loc: &Localizer,
    options: &ProjectOptions,
    out: &mut O,
    err: &mut E,
) -> i32 {
    let Some((_, _, program, _)) = load(loc, options, err) else {
        return 1;
    };
    match crate::store::schema_sql(loc, program.types()) {
        Ok(sql) => {
            let _ = write!(out, "{sql}");
            0
        }
        Err((sql, problems)) => {
            let _ = write!(out, "{sql}");
            for p in problems {
                let file = crate::project::current().map_or_else(
                    || "yomi.toml".to_string(),
                    |p| crate::modules::shown(&p.file),
                );
                let _ = writeln!(err, "{}", crate::diag::error_line(loc, &file, &p));
            }
            1
        }
    }
}
