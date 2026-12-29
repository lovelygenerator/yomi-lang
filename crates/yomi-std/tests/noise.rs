//! Tests of the `fixed` functions of `noise` through scripts.

use yomi_core::{Registry, Source, Value, Vm, VmConfig, VmErrorKind, Yield};

fn shown(expr: &str) -> Result<String, VmErrorKind> {
    let src = format!("use std::noise\nlabel start {{\n    @ui::show(\"${{{expr}}}\")\n}}\n");
    let mut reg = Registry::new();
    reg.stop::<(String,), ()>("ui::show").unwrap();
    yomi_std::register_all(&mut reg).unwrap();
    let prog = yomi_core::compile(&[Source::core("main", &src)], &reg, &Default::default())
        .unwrap_or_else(|e| panic!("{e:?}"))
        .0;
    let mut vm = Vm::new(&prog, &reg, VmConfig::default()).unwrap();
    match vm.run().map_err(|e| e.kind)? {
        Yield::Stop { args, .. } => match &args[..] {
            [Value::Str(s)] => Ok(s.to_string()),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

fn code(r: Result<String, VmErrorKind>) -> String {
    match r {
        Err(VmErrorKind::CommandFailed { code, .. }) => code,
        other => panic!("{other:?}"),
    }
}

// @spec: pkg-noise.fixed.lattice pkg-noise.fixed.value
#[test]
fn fixed_noise_is_zero_at_lattice_points_and_pinned_elsewhere() {
    assert_eq!(
        shown("noise::perlin2(3.0fx, -2.0fx, seed: 5)").unwrap(),
        "0.0"
    );
    assert_eq!(
        shown("noise::perlin(0.5fx, seed: 3)").unwrap(),
        "0.145843505859375"
    );
}

// @spec: pkg-noise.fixed.fbm
#[test]
fn fixed_fbm_is_the_amplitude_weighted_mean() {
    // One octave is the noise itself
    assert_eq!(
        shown("noise::fbm2(0.5fx, 0.25fx, octaves: 1, seed: 3) == noise::perlin2(0.5fx, 0.25fx, seed: 3)").unwrap(),
        "true"
    );
    let v = shown("noise::fbm3(1.3fx, -0.7fx, 2.2fx)").unwrap();
    let v: f64 = v.parse().unwrap();
    assert!((-1.0..=1.0).contains(&v));
}

// @spec: pkg-noise.fbm.octaves-limit
#[test]
fn fixed_fbm_checks_its_arguments() {
    assert_eq!(
        code(shown("noise::fbm(0.5fx, octaves: 0)")),
        "noise.bad_octaves"
    );
    assert_eq!(
        code(shown("noise::fbm(0.5fx, lacunarity: 0.0)")),
        "noise.out_of_range"
    );
    assert_eq!(
        code(shown("noise::fbm(0.5fx, gain: -0.5)")),
        "noise.out_of_range"
    );
    assert_eq!(
        shown("noise::fbm(100000000000000.0fx, octaves: 3)"),
        Err(VmErrorKind::FixedOverflow)
    );
}

#[test]
fn the_type_of_the_coordinates_chooses_the_float_or_fixed_noise() {
    assert_eq!(
        shown("noise::perlin(0.5, seed: 3)").unwrap(),
        "0.1458428604087454"
    );
    assert_eq!(
        shown("noise::fbm(0.5fx, gain: 0.25) == noise::fbm(0.5fx, gain: 0.25fx)").unwrap(),
        "true"
    );
    assert_eq!(
        code(shown("noise::fbm(0.5, octaves: 0)")),
        "noise.bad_octaves"
    );
}

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn fade(t: f64) -> f64 {
    t * t * t * (t * (6.0 * t - 15.0) + 10.0)
}

fn lerp(a: f64, b: f64, w: f64) -> f64 {
    a + (b - a) * w
}

fn cell(x: f64) -> (i64, f64) {
    let i = x.floor();
    (i as i64, x - i)
}

/// The 1-dimensional noise, computed as the specification writes it.
fn perlin1(x: f64, seed: i64) -> f64 {
    let (i, f) = cell(x);
    let grad = |i: i64| {
        let h = mix(mix(seed as u64) ^ i as u64);
        (h >> 11) as f64 * (2.0f64).powi(-53) * 2.0 - 1.0
    };
    lerp(grad(i) * f, grad(i.wrapping_add(1)) * (f - 1.0), fade(f)) * 2.0
}

/// The 2-dimensional noise, computed as the specification writes it.
fn perlin2(x: f64, y: f64, seed: i64) -> f64 {
    // 0.7071067811865476, as the specification writes it
    const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
    const DIRS: [(f64, f64); 8] = [
        (1.0, 0.0),
        (D, D),
        (0.0, 1.0),
        (-D, D),
        (-1.0, 0.0),
        (-D, -D),
        (0.0, -1.0),
        (D, -D),
    ];
    let ((i, fx), (j, fy)) = (cell(x), cell(y));
    let dot = |di: i64, dj: i64| {
        let h = mix(mix(mix(seed as u64) ^ i.wrapping_add(di) as u64) ^ j.wrapping_add(dj) as u64);
        let (gx, gy) = DIRS[(h >> 61) as usize];
        gx * (fx - di as f64) + gy * (fy - dj as f64)
    };
    let (u, v) = (fade(fx), fade(fy));
    lerp(
        lerp(dot(0, 0), dot(1, 0), u),
        lerp(dot(0, 1), dot(1, 1), u),
        v,
    ) * std::f64::consts::SQRT_2
}

/// The 3-dimensional noise, computed as the specification writes it.
fn perlin3(x: f64, y: f64, z: f64, seed: i64) -> f64 {
    const DIRS: [(f64, f64, f64); 12] = [
        (1.0, 1.0, 0.0),
        (-1.0, 1.0, 0.0),
        (1.0, -1.0, 0.0),
        (-1.0, -1.0, 0.0),
        (1.0, 0.0, 1.0),
        (-1.0, 0.0, 1.0),
        (1.0, 0.0, -1.0),
        (-1.0, 0.0, -1.0),
        (0.0, 1.0, 1.0),
        (0.0, -1.0, 1.0),
        (0.0, 1.0, -1.0),
        (0.0, -1.0, -1.0),
    ];
    let ((i, fx), (j, fy), (k, fz)) = (cell(x), cell(y), cell(z));
    let dot = |di: i64, dj: i64, dk: i64| {
        let h = mix(mix(
            mix(mix(seed as u64) ^ i.wrapping_add(di) as u64) ^ j.wrapping_add(dj) as u64
        ) ^ k.wrapping_add(dk) as u64);
        let (gx, gy, gz) = DIRS[((h >> 32) % 12) as usize];
        gx * (fx - di as f64) + gy * (fy - dj as f64) + gz * (fz - dk as f64)
    };
    let (u, v, w) = (fade(fx), fade(fy), fade(fz));
    let plane = |dk: i64| {
        lerp(
            lerp(dot(0, 0, dk), dot(1, 0, dk), u),
            lerp(dot(0, 1, dk), dot(1, 1, dk), u),
            v,
        )
    };
    lerp(plane(0), plane(1), w) * 0.816496580927726
}

fn number(expr: &str) -> f64 {
    shown(expr).unwrap().parse().unwrap()
}

fn close(got: f64, want: f64, what: &str) {
    assert!((got - want).abs() < 1e-12, "{what}: {got} != {want}");
}

// @spec: pkg-noise.float.lattice pkg-noise.float.gradient-1d pkg-noise.float.gradient-2d pkg-noise.float.gradient-3d
#[test]
fn float_noise_follows_the_written_steps() {
    for (x, y, z, seed) in [
        (0.25, 0.5, 0.75, 0),
        (-0.25, 3.5, -7.125, 5),
        (12.9, -0.01, 100.3, -3),
        (-1000.4, 77.7, 0.999, 123456789),
    ] {
        close(
            number(&format!("noise::perlin({x:?}, seed: {seed})")),
            perlin1(x, seed),
            "perlin",
        );
        close(
            number(&format!("noise::perlin2({x:?}, {y:?}, seed: {seed})")),
            perlin2(x, y, seed),
            "perlin2",
        );
        close(
            number(&format!(
                "noise::perlin3({x:?}, {y:?}, {z:?}, seed: {seed})"
            )),
            perlin3(x, y, z, seed),
            "perlin3",
        );
    }
    assert_eq!(number("noise::perlin(-4.0, seed: 9)"), 0.0);
    assert_eq!(number("noise::perlin(1e300)"), 0.0);
}

// @spec: pkg-noise.fbm.octave pkg-noise.fbm.range
#[test]
fn fbm_adds_the_octaves_by_their_amplitudes() {
    let want =
        (perlin1(0.3, 7) + 0.5 * perlin1(0.3 * 3.0, 8) + 0.25 * perlin1(0.3 * 9.0, 9)) / 1.75;
    close(
        number("noise::fbm(0.3, octaves: 3, lacunarity: 3.0, gain: 0.5, seed: 7)"),
        want,
        "fbm",
    );
    close(
        number("noise::fbm(0.3, octaves: 5, gain: 0.0, seed: 7)"),
        perlin1(0.3, 7),
        "gain 0",
    );
    for i in 0..40 {
        let v = number(&format!(
            "noise::fbm2({}.37, 0.61, octaves: 6, gain: 1.0)",
            i
        ));
        assert!((-1.0..=1.0).contains(&v), "{v}");
    }
}

// @spec: pkg-noise.fbm.non-finite
#[test]
fn fbm_fails_when_a_scaled_coordinate_is_not_finite() {
    assert_eq!(
        shown("noise::fbm(1e300, octaves: 3, lacunarity: 1e300)"),
        Err(VmErrorKind::NonFiniteFloat)
    );
}

// @spec: pkg-noise.const-expr
#[test]
fn noise_is_not_called_in_a_constant_expression() {
    let mut reg = Registry::new();
    yomi_std::register_all(&mut reg).unwrap();
    let errors = |src: &str| -> Vec<&'static str> {
        match yomi_core::compile(&[Source::core("main", src)], &reg, &Default::default()) {
            Ok(_) => Vec::new(),
            Err(d) => d.iter().map(|d| d.code.as_str()).collect(),
        }
    };
    assert_eq!(
        errors("use std::noise\nconst N: float = noise::perlin(0.5)\n"),
        ["not_constant"]
    );
    assert_eq!(
        errors("use std::noise\nsave var n: float = noise::perlin2(0.5, 0.5)\n"),
        ["not_constant"]
    );
    assert_eq!(
        errors("use std::noise\nfn at(x: float) -> float {\n    noise::perlin(x)\n}\n"),
        [] as [&str; 0]
    );
}
