/* Copyright (c) d-SEAMS developers */
#[test]
fn hydrogen_bond_lifetime_through_the_c_api() {
    let mut accumulator = std::ptr::null_mut();
    let status = unsafe { seams_sys::seams_hbond_tcf_create(1, 1, 0.5, 1, &mut accumulator) };
    assert_eq!(status, seams_sys::SEAMS_OK);
    assert!(!accumulator.is_null());

    let donors = [0];
    let acceptors = [1];
    let mut time = [f64::NAN; 2];
    let mut intermittent = [f64::NAN; 2];
    let mut continuous = [f64::NAN; 2];
    let mut origins = [0; 2];
    let mut lags = 0;
    // The input edges and output buffers live through each synchronous C call.
    let (first, second, curve) = unsafe {
        let first =
            seams_sys::seams_hbond_tcf_push(accumulator, donors.as_ptr(), acceptors.as_ptr(), 1);
        let second =
            seams_sys::seams_hbond_tcf_push(accumulator, donors.as_ptr(), acceptors.as_ptr(), 1);
        let curve = seams_sys::seams_hbond_tcf_curve(
            accumulator,
            time.as_mut_ptr(),
            intermittent.as_mut_ptr(),
            continuous.as_mut_ptr(),
            origins.as_mut_ptr(),
            time.len(),
            &mut lags,
        );
        seams_sys::seams_hbond_tcf_destroy(accumulator);
        (first, second, curve)
    };
    assert_eq!([first, second, curve], [seams_sys::SEAMS_OK; 3]);
    assert_eq!(lags, 2);
    assert_eq!(time, [0.0, 0.5]);
    assert_eq!(intermittent, [1.0, 1.0]);
    assert_eq!(continuous, [1.0, 1.0]);
    assert_eq!(origins, [2, 1]);
}

fn diamond(nrep: usize) -> (Vec<f64>, f64) {
    let a = 2.75 * 4.0 / 3.0_f64.sqrt();
    let fcc = [
        [0.0, 0.0, 0.0],
        [0.5, 0.5, 0.0],
        [0.5, 0.0, 0.5],
        [0.0, 0.5, 0.5],
    ];
    let basis = [[0.0, 0.0, 0.0], [0.25, 0.25, 0.25]];
    let mut xyz = Vec::new();
    for i in 0..nrep {
        for j in 0..nrep {
            for k in 0..nrep {
                for shift in fcc {
                    for site in basis {
                        xyz.push((i as f64 + shift[0] + site[0]) * a);
                        xyz.push((j as f64 + shift[1] + site[1]) * a);
                        xyz.push((k as f64 + shift[2] + site[2]) * a);
                    }
                }
            }
        }
    }
    (xyz, nrep as f64 * a)
}

#[test]
fn cubic_ice_through_the_c_api() {
    seams::set_num_threads(1).unwrap();
    assert_eq!(seams::num_threads(), 1);
    assert!(!seams::version().is_empty());
    let (xyz, length) = diamond(2);
    let mut sys = seams::System::new().unwrap();
    sys.set_ortho(&xyz, length, length, length).unwrap();
    let ice = sys.chill_plus(&seams::ChillOptions::default()).unwrap();
    assert!(ice.labels.iter().all(|label| *label == 0));
    assert_eq!(ice.counts[0] as usize, ice.labels.len());
    assert_eq!(sys.count() as usize, ice.labels.len());
    let mutual = sys
        .chill_plus(&seams::ChillOptions {
            graph: seams::Graph::Mutual,
            rule: seams::ChillRule::Ovito,
            ..seams::ChillOptions::default()
        })
        .unwrap();
    assert_eq!(mutual.counts[0] as usize, ice.labels.len());
    let orders = sys.q4q6(3.5).unwrap();
    let mean = orders.q6.iter().sum::<f64>() / orders.q6.len() as f64;
    assert!(mean > 0.3);
    assert!(orders.q4.iter().all(|v| v.is_finite()));
    let degree = sys.neighbour_degree(3.5).unwrap();
    assert!(degree.iter().all(|d| *d == 4));
    let (six, fraction) = sys.six_ring_fraction(3.5).unwrap();
    assert!(six > 0);
    assert!(fraction > 0.5);
    let mut tilted = [0.0; 9];
    tilted[3] = length;
    tilted[4] = length;
    tilted[5] = length;
    tilted[6] = 0.3;
    sys.set_frame(&xyz, &tilted).unwrap();
    sys.chill_plus(&seams::ChillOptions::default()).unwrap();
}

const OZAKI_SUBPROCESS_ENV: &str = "DSEAMS_OZAKI_SUBPROCESS";
const OZAKI_MARKER: &str = "SEAMS_CHILL_PLUS_LABELS=";

fn chill_plus_probe_labels() -> Vec<i32> {
    seams::set_num_threads(1).unwrap();
    let (xyz, length) = diamond(2);
    let mut sys = seams::System::new().unwrap();
    sys.set_ortho(&xyz, length, length, length).unwrap();
    let mut labels = sys
        .chill_plus(&seams::ChillOptions::default())
        .unwrap()
        .labels;

    let mut tilted = [0.0; 9];
    tilted[3] = length;
    tilted[4] = length;
    tilted[5] = length;
    tilted[6] = 0.3;
    sys.set_frame(&xyz, &tilted).unwrap();
    labels.extend(
        sys.chill_plus(&seams::ChillOptions::default())
            .unwrap()
            .labels,
    );

    let ice1h = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/ice1h.lammpstrj");
    sys.read(ice1h, 1, 1).unwrap();
    labels.extend(
        sys.chill_plus(&seams::ChillOptions::default())
            .unwrap()
            .labels,
    );

    let s1 = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/genice_sI.lammpstrj"
    );
    sys.read(s1, 1, 1).unwrap();
    labels.extend(
        sys.chill_plus(&seams::ChillOptions::default())
            .unwrap()
            .labels,
    );

    labels
}

fn run_chill_plus_subprocess(product: Option<&str>, sum: Option<&str>) -> Vec<i32> {
    let exe = std::env::current_exe().unwrap();
    let mut cmd = std::process::Command::new(exe);
    cmd.args([
        "--exact",
        "chill_plus_ozaki_ii_matches_fp64_left",
        "--nocapture",
        "--test-threads=1",
    ]);
    cmd.env(OZAKI_SUBPROCESS_ENV, "1");
    cmd.env_remove("SEAMS_PRODUCT");
    cmd.env_remove("SEAMS_SUM");
    if let Some(value) = product {
        cmd.env("SEAMS_PRODUCT", value);
    }
    if let Some(value) = sum {
        cmd.env("SEAMS_SUM", value);
    }
    let output = cmd.output().unwrap();
    assert!(
        output.status.success(),
        "subprocess failed ({:?}):\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let line = stdout
        .lines()
        .find_map(|line| line.split_once(OZAKI_MARKER).map(|(_, rest)| rest))
        .unwrap_or_else(|| panic!("missing {OZAKI_MARKER} line in subprocess output:\n{stdout}"));
    line.split(',')
        .map(|item| item.parse::<i32>().unwrap())
        .collect()
}

#[test]
fn chill_plus_ozaki_ii_matches_fp64_left() {
    if std::env::var_os(OZAKI_SUBPROCESS_ENV).is_some() {
        let labels = chill_plus_probe_labels();
        let encoded = labels
            .iter()
            .map(i32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        println!("\n{OZAKI_MARKER}{encoded}");
        return;
    }

    let baseline = run_chill_plus_subprocess(None, None);
    let ozaki_repro = run_chill_plus_subprocess(Some("ozaki-ii"), Some("repro"));
    assert_eq!(baseline.len(), 64 + 64 + 128 + 46);
    assert!(baseline[..64].iter().all(|&label| label == 0));
    assert!(baseline[128..256].iter().all(|&label| label == 1));
    assert_eq!(ozaki_repro, baseline);
}
