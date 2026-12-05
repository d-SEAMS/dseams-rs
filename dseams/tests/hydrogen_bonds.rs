/* Copyright (c) d-SEAMS developers */
use seams::{DirectedBondOptions, HbondLifetimeAccumulator, System};

#[test]
fn directed_dimer_and_break_return() -> Result<(), seams::Error> {
    let mut frame = System::new()?;
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/water-dimer.lammpstrj"
    );
    frame.read(path, 1, -1)?;
    let options = DirectedBondOptions {
        hydrogen: 1,
        ..Default::default()
    };
    let edges = frame.directed_hbonds(&[2], &[2], &options)?;
    assert_eq!(edges.len(), 1);
    let bond = edges[0];
    assert_eq!((bond.donor, bond.hydrogen, bond.acceptor), (0, 1, 3));
    assert!((bond.donor_acceptor_distance - 2.8).abs() < 1e-12);
    assert!((bond.acceptor_hydrogen_distance - 1.8).abs() < 1e-12);
    assert!(bond.angle.abs() < 1e-10);
    let pair = (bond.donor, bond.acceptor);
    let mut lifetime = HbondLifetimeAccumulator::new(2, 1, 0.5, true)?;
    lifetime.push(&[pair, pair])?;
    lifetime.push(&[])?;
    lifetime.push(&[pair])?;
    let curve = lifetime.curve()?;
    assert_eq!(curve.lag_time, vec![0.0, 0.5, 1.0]);
    assert_eq!(curve.intermittent, vec![1.0, 0.0, 1.0]);
    assert_eq!(curve.continuous, vec![1.0, 0.0, 0.0]);
    assert_eq!(curve.n_origins, vec![3, 2, 1]);
    Ok(())
}

#[test]
fn reversal_and_origin_stride() -> Result<(), seams::Error> {
    for directed in [true, false] {
        let mut lifetime = HbondLifetimeAccumulator::new(1, 1, 1.0, directed)?;
        lifetime.push(&[(10, 20)])?;
        lifetime.push(&[(20, 10)])?;
        let curve = lifetime.curve()?;
        let expected = if directed { 0.0 } else { 1.0 };
        assert_eq!(curve.intermittent, vec![1.0, expected]);
        assert_eq!(curve.continuous, vec![1.0, expected]);
    }
    let mut lifetime = HbondLifetimeAccumulator::new(2, 2, 0.5, true)?;
    for edges in [
        &[(1, 2)][..],
        &[][..],
        &[(1, 2)][..],
        &[][..],
        &[(1, 2)][..],
    ] {
        lifetime.push(edges)?;
    }
    let curve = lifetime.curve()?;
    assert_eq!(curve.n_origins, vec![3, 2, 2]);
    assert_eq!(curve.intermittent, vec![1.0, 0.0, 1.0]);
    assert_eq!(curve.continuous, vec![1.0, 0.0, 0.0]);
    Ok(())
}

#[test]
fn empty_origins_and_invalid_parameters() -> Result<(), seams::Error> {
    assert!(HbondLifetimeAccumulator::new(2, 0, 0.5, true).is_err());
    assert!(HbondLifetimeAccumulator::new(2, 1, 0.0, true).is_err());
    let mut lifetime = HbondLifetimeAccumulator::new(2, 1, 0.5, true)?;
    lifetime.push(&[])?;
    lifetime.push(&[])?;
    let curve = lifetime.curve()?;
    assert_eq!(curve.n_origins, vec![2, 1]);
    assert!(curve.intermittent.iter().all(|x| x.is_nan()));
    assert!(curve.continuous.iter().all(|x| x.is_nan()));
    Ok(())
}

#[test]
fn lifetime_fit_uses_the_native_decay() -> Result<(), seams::Error> {
    let mut lifetime = HbondLifetimeAccumulator::new(1, 1, 0.5, true)?;
    lifetime.push(&[(1, 2), (3, 4)])?;
    lifetime.push(&[(1, 2)])?;
    let fit = lifetime.fit(0.0, 0.0)?;
    assert!((fit.intermittent_integral - 0.375).abs() < 1e-12);
    assert!((fit.continuous_integral - 0.375).abs() < 1e-12);
    let exponential = 0.5 / 2.0_f64.ln();
    assert!((fit.intermittent_exponential - exponential).abs() < 1e-12);
    assert!((fit.continuous_exponential - exponential).abs() < 1e-12);
    Ok(())
}
