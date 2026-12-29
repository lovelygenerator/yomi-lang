//! With the feature `angle-table`, writes the table of `geom::Angle`'s sine for a quarter turn (`src/geom/fx.rs`). A
//! test checks that it equals the computation it replaces.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_FEATURE_ANGLE_TABLE").is_none() {
        return;
    }
    const QUARTER: u32 = 16384;
    let step = std::f64::consts::TAU / 65536.0;
    let mut out = String::from("[");
    for r in 0..=QUARTER {
        let v = match r {
            0 => 0,
            QUARTER => 65536,
            _ => libm::rint(libm::sin(f64::from(r) * step) * 65536.0) as u32,
        };
        out.push_str(&v.to_string());
        out.push(',');
    }
    out.push(']');
    let path = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("quarter_sin.rs");
    std::fs::write(path, out).unwrap();
}
