/* Copyright (c) d-SEAMS developers */
//! SOAP power spectra with the backend of the linked libseams.
use seams::{SoapOptions, SoapRoute, Status, System};
use std::f64::consts::PI;

const OPTIONS: SoapOptions = SoapOptions {
    n_max: 3,
    l_max: 2,
    cutoff: 2.9,
    sigma: 0.5,
    jacobian: false,
    route: SoapRoute::Process,
};
/// Entries of one atom for three radial channels and the degrees 0 to 2.
const ONE_SET: usize = 6 * 3;
/// The same for three channels of each of two atom types.
const TWO_SETS: usize = 21 * 3;

struct Frame {
    xyz: Vec<f64>,
    cell: [f64; 9],
    types: Vec<i32>,
}

impl Frame {
    /// Eight atoms of two types without symmetry. The smallest width of the
    /// tilted cell is 6 angstroms.
    fn tilted() -> Self {
        const PLACES: [[f64; 3]; 8] = [
            [0.07, 0.11, 0.05],
            [0.52, 0.18, 0.31],
            [0.23, 0.61, 0.44],
            [0.81, 0.47, 0.73],
            [0.35, 0.83, 0.88],
            [0.66, 0.92, 0.15],
            [0.12, 0.29, 0.69],
            [0.44, 0.38, 0.97],
        ];
        let mut frame = Self {
            xyz: Vec::new(),
            cell: [-0.3, 0.4, 0.2, 7.0, 6.5, 6.0, 1.5, -0.8, 1.1],
            types: vec![1, 2, 1, 2, 2, 1, 1, 2],
        };
        for place in PLACES {
            let at = frame.along(place);
            frame.xyz.extend((0..3).map(|k| frame.cell[k] + at[k]));
        }
        frame
    }

    /// The vector with these parts of the three lattice vectors.
    fn along(&self, parts: [f64; 3]) -> [f64; 3] {
        let [_, _, _, lx, ly, lz, xy, xz, yz] = self.cell;
        let rows = [[lx, 0.0, 0.0], [xy, ly, 0.0], [xz, yz, lz]];
        std::array::from_fn(|k| (0..3).map(|row| parts[row] * rows[row][k]).sum())
    }

    fn system(&self) -> System {
        let mut system = System::new().unwrap();
        system
            .set_atoms(&self.xyz, &self.cell, &self.types, &[])
            .unwrap();
        system
    }

    /// Distance and direction of every image of an atom within the cutoff.
    fn shell(&self, atom: usize, cutoff: f64) -> Vec<(f64, [f64; 3])> {
        let mut found = Vec::new();
        for other in self.xyz.chunks_exact(3) {
            for image in 0..27 {
                let parts = [image / 9, image / 3 % 3, image % 3].map(|k| f64::from(k) - 1.0);
                let shift = self.along(parts);
                let apart: [f64; 3] =
                    std::array::from_fn(|k| other[k] + shift[k] - self.xyz[3 * atom + k]);
                let r = apart.iter().map(|x| x * x).sum::<f64>().sqrt();
                if r > 0.0 && r < cutoff {
                    found.push((r, apart.map(|x| x / r)));
                }
            }
        }
        found
    }
}

/// The Legendre polynomials of the degrees 0 to 2.
fn legendre(x: f64) -> [f64; 3] {
    [1.0, x, 1.5 * x * x - 0.5]
}

/// The built-in spectrum of one atom by the addition theorem: the products of
/// spherical harmonics become a sum over pairs of neighbours.
fn pair_sum(frame: &Frame, atom: usize) -> Vec<f64> {
    let shell = frame.shell(atom, OPTIONS.cutoff);
    let radial = |k: usize, r: f64| {
        let centre = (k as f64 + 0.5) * OPTIONS.cutoff / f64::from(OPTIONS.n_max);
        (-((r - centre) / OPTIONS.sigma).powi(2)).exp()
    };
    let mut out = Vec::new();
    for (k, other) in [(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)] {
        for degree in 0..3 {
            let mut sum = 0.0;
            for (r, u) in &shell {
                for (s, v) in &shell {
                    let cosine = u.iter().zip(v).map(|(a, b)| a * b).sum();
                    sum += radial(k, *r) * radial(other, *s) * legendre(cosine)[degree];
                }
            }
            out.push((2 * degree + 1) as f64 / (4.0 * PI) * sum);
        }
    }
    out
}

/// Every number is within `part` of the largest one.
fn assert_alike(got: &[f64], want: &[f64], part: f64) {
    let largest = want.iter().fold(0.0_f64, |most, x| most.max(x.abs()));
    assert!(largest > 0.0);
    assert_eq!(got.len(), want.len());
    for (place, (a, b)) in got.iter().zip(want).enumerate() {
        assert!((a - b).abs() <= part * largest, "{a} != {b} at {place}");
    }
}

#[test]
fn spectra_are_sums_over_pairs_of_neighbours() {
    let mut frame = Frame::tilted();
    let atoms = frame.types.len();
    let soap = frame.system().soap(&OPTIONS).unwrap();
    assert_eq!(soap.values.len(), atoms * soap.width);
    assert!(soap.jacobian.is_none());
    if soap.width == ONE_SET {
        let want: Vec<f64> = (0..atoms).flat_map(|i| pair_sum(&frame, i)).collect();
        assert_alike(&soap.values, &want, 1e-10);
    } else {
        // rgdesc has channels for each type and radial functions of its own.
        assert_eq!(soap.width, TWO_SETS);
    }

    let step = frame.along([1.0, 0.0, -1.0]);
    for (x, by) in frame.xyz.iter_mut().zip(step) {
        *x += by;
    }
    let moved = frame.system().soap(&OPTIONS).unwrap();
    assert_alike(&moved.values, &soap.values, 1e-10);
}

#[test]
fn routes_agree_to_rounding() {
    let mut system = Frame::tilted().system();
    let mut on = |route| system.soap(&SoapOptions { route, ..OPTIONS });
    let own = on(SoapRoute::Process).unwrap();
    for route in [SoapRoute::Component, SoapRoute::Angle] {
        if own.width == TWO_SETS {
            // rgdesc has a route of its own.
            let refusal = on(route).expect_err("a refusal");
            assert_eq!(refusal.status(), Some(Status::Argument));
        } else {
            assert_alike(&on(route).unwrap().values, &own.values, 1e-14);
        }
    }
}

#[test]
fn derivatives_come_from_rgdesc_alone() {
    let mut frame = Frame::tilted();
    let mut system = frame.system();
    let asked = system.soap(&SoapOptions {
        jacobian: true,
        ..OPTIONS
    });
    let plain = system.soap(&OPTIONS).unwrap();
    let soap = match asked {
        Ok(soap) => soap,
        Err(error) => {
            assert_eq!(error.status(), Some(Status::Argument));
            assert_eq!(plain.width, ONE_SET);
            return;
        }
    };
    assert_alike(&soap.values, &plain.values, 1e-13);
    let coordinates = frame.xyz.len();
    let mut want = vec![0.0; plain.values.len() * coordinates];
    for x in 0..coordinates {
        let at = frame.xyz[x];
        let mut side = |by: f64| {
            frame.xyz[x] = at + by;
            frame.system().soap(&OPTIONS).unwrap().values
        };
        let (above, below) = (side(1e-5), side(-1e-5));
        frame.xyz[x] = at;
        for (entry, (a, b)) in above.iter().zip(&below).enumerate() {
            want[entry * coordinates + x] = (a - b) / 2e-5;
        }
    }
    assert_alike(&soap.jacobian.unwrap(), &want, 1e-6);
}

#[test]
fn refused_spectra_name_the_reason() {
    let status = |system: &mut System, options: SoapOptions| {
        system.soap(&options).expect_err("a refusal").status()
    };
    let mut empty = System::new().unwrap();
    assert_eq!(status(&mut empty, OPTIONS), Some(Status::State));

    let mut system = Frame::tilted().system();
    let none = SoapOptions {
        n_max: 0,
        ..OPTIONS
    };
    assert_eq!(status(&mut system, none), Some(Status::Argument));
    // The width is a number, and no memory holds the array for eight atoms.
    let wide = SoapOptions {
        n_max: 10_000_000,
        l_max: 1000,
        ..OPTIONS
    };
    assert_eq!(status(&mut system, wide), Some(Status::Memory));
    assert!(system.soap(&OPTIONS).is_ok());
}
