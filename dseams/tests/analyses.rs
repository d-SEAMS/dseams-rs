/* Copyright (c) d-SEAMS developers */
//! The analyses of trajectories, molecules, pores and collective variables,
//! each against a direct calculation in this file.

use seams::{
    AtomCloud, Axis, BondOptions, Clause, CollectiveVariable, CollectiveVariables,
    DensityProfileOptions, GyrationWeight, HostGuestOptions, Line, MoleculeOptions, MsdAccumulator,
    MsdOptions, NeighbourOptions, PoreAxis, PoreOptions, PoreProfileOptions, QuenchOptions,
    RationalSwitch, RebuildOptions, ReorientationAccumulator, ReorientationOptions, RingOptions,
    Selection, System, TetrahedralShell, unwrap_centres, unwrap_positions,
};

const ICE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/ice1h.lammpstrj");
const DIMER: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/data/water-dimer.lammpstrj"
);

/// Numbers from zero to one that are the same in every run.
struct Draw(u64);

impl Draw {
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn point(&mut self, scale: f64) -> [f64; 3] {
        [
            scale * self.next(),
            scale * self.next(),
            scale * self.next(),
        ]
    }
}

fn close(got: f64, want: f64) {
    let scale = got.abs().max(want.abs()).max(1.0);
    assert!((got - want).abs() <= 1e-10 * scale, "{got} is not {want}");
}

fn ortho(edge: f64) -> [f64; 9] {
    [0.0, 0.0, 0.0, edge, edge, edge, 0.0, 0.0, 0.0]
}

fn square(v: [f64; 3]) -> f64 {
    v.iter().map(|x| x * x).sum()
}

fn minus(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// A walk of `n` atoms through `frames` frames, unwrapped.
fn walk(draw: &mut Draw, n: usize, frames: usize) -> Vec<Vec<[f64; 3]>> {
    let mut path = vec![(0..n).map(|_| draw.point(10.0)).collect::<Vec<_>>()];
    for _ in 1..frames {
        let last = path[path.len() - 1].clone();
        path.push(
            last.iter()
                .map(|p| {
                    let step = draw.point(2.0);
                    [
                        p[0] + step[0] - 1.0,
                        p[1] + step[1] - 1.0,
                        p[2] + step[2] - 1.0,
                    ]
                })
                .collect(),
        );
    }
    path
}

fn wrapped(frame: &[[f64; 3]], edge: f64) -> Vec<[f64; 3]> {
    frame
        .iter()
        .map(|p| p.map(|x| x.rem_euclid(edge)))
        .collect()
}

#[test]
fn a_frame_comes_back_as_it_went_in() {
    let mut draw = Draw(7);
    let atoms: Vec<[f64; 3]> = (0..12).map(|_| draw.point(9.0)).collect();
    let cell = [0.5, -1.0, 0.0, 9.0, 10.0, 11.0, 1.5, -0.5, 2.0];
    let types: Vec<i32> = (0..12).map(|i| i % 3 + 1).collect();
    let ids: Vec<i32> = (0..12).map(|i| 100 - i).collect();
    let mut system = System::new().unwrap();
    assert!(system.positions().is_err(), "no frame is stored yet");
    system.set_atoms(&atoms, &cell, &types, &ids).unwrap();
    assert_eq!(system.len(), 12);
    assert!(!system.is_empty());
    assert_eq!(system.positions().unwrap(), atoms);
    assert_eq!(system.types().unwrap(), types);
    assert_eq!(system.ids().unwrap(), ids);
    assert_eq!(system.cell().unwrap(), cell);

    let moved: Vec<[f64; 3]> = (0..12).map(|_| draw.point(9.0)).collect();
    system.set_positions(&moved, Some(&ortho(12.0))).unwrap();
    assert_eq!(system.positions().unwrap(), moved);
    assert_eq!(system.cell().unwrap(), ortho(12.0));
    assert_eq!(system.ids().unwrap(), ids);
    assert!(system.set_positions(&moved[..3], None).is_err());
    assert_eq!(
        system.positions().unwrap(),
        moved,
        "a failed call changes nothing"
    );
}

#[test]
fn a_moved_frame_has_the_labels_of_a_fresh_one() {
    let ice = System::from_file(ICE, 1, -1).unwrap();
    let mut draw = Draw(11);
    let shaken: Vec<[f64; 3]> = ice
        .positions()
        .unwrap()
        .iter()
        .map(|p| {
            let d = draw.point(0.4);
            [p[0] + d[0], p[1] + d[1], p[2] + d[2]]
        })
        .collect();
    let cell = ice.cell().unwrap();
    let options = seams::ChillOptions::default();
    let mut fresh = System::new().unwrap();
    fresh.set_frame(&shaken, &cell).unwrap();
    let want = fresh.chill_plus(&options).unwrap();
    for staged in [false, true] {
        let mut kept = System::new().unwrap();
        kept.stage_positions(staged).unwrap();
        kept.set_frame(&ice.positions().unwrap(), &cell).unwrap();
        kept.chill_plus(&options).unwrap();
        kept.set_positions(&shaken, None).unwrap();
        assert_eq!(kept.chill_plus(&options).unwrap(), want);
    }
}

#[test]
fn two_clouds_make_one_frame() {
    let heavy = [[1.0, 1.0, 1.0], [4.0, 1.0, 1.0]];
    let light = [[1.9, 1.0, 1.0]];
    let mut system = System::new().unwrap();
    let heavies = AtomCloud::new(&heavy, &[3, 3]).with_ids(&[10, 20]);
    system
        .set_hydrogen_frame(
            &heavies,
            &AtomCloud::new(&light, &[1]).with_ids(&[30]),
            &ortho(20.0),
        )
        .unwrap();
    assert_eq!(system.ids().unwrap(), [10, 20, 30]);
    assert_eq!(system.types().unwrap(), [3, 3, 1]);
    let none: [[f64; 3]; 0] = [];
    system
        .set_hydrogen_frame(&heavies, &AtomCloud::new(&none, &[]), &ortho(20.0))
        .unwrap();
    assert_eq!(system.len(), 2);
    let short = AtomCloud::new(&light, &[1]).with_molecules(&[1, 2]);
    assert!(
        system
            .set_hydrogen_frame(&heavies, &short, &ortho(20.0))
            .is_err()
    );
}

#[test]
fn displacement_matches_a_double_loop() {
    let (n, frames, stride) = (5, 24, 2);
    let path = walk(&mut Draw(3), n, frames);
    let axis = [1.0, 2.0, 2.0];
    let unit = axis.map(|x| x / 3.0);
    let options = MsdOptions {
        max_lag: 9,
        origin_stride: stride,
        dt: 0.5,
        axis,
    };
    let mut plain = MsdAccumulator::new(n, &options).unwrap();
    let mut periodic = MsdAccumulator::new(n, &options).unwrap();
    for frame in &path {
        plain.push(frame, None).unwrap();
        periodic
            .push(&wrapped(frame, 10.0), Some(&ortho(10.0)))
            .unwrap();
    }
    let curve = plain.curve().unwrap();
    let other = periodic.curve().unwrap();
    assert_eq!(curve.lag_time.len(), 10);
    for lag in 0..10 {
        let origins: Vec<usize> = (0..frames - lag).step_by(stride).collect();
        let (mut total, mut axial) = (0.0, 0.0);
        for &start in &origins {
            for atom in 0..n {
                let d = minus(path[start + lag][atom], path[start][atom]);
                let along = d[0] * unit[0] + d[1] * unit[1] + d[2] * unit[2];
                total += square(d);
                axial += along * along;
            }
        }
        let weight = (origins.len() * n) as f64;
        close(curve.lag_time[lag], lag as f64 * 0.5);
        close(curve.total[lag], total / weight);
        close(curve.axial[lag], axial / weight);
        close(curve.lateral[lag], (total - axial) / weight);
        close(other.total[lag], total / weight);
        assert_eq!(curve.n_origins[lag], origins.len());
    }
    let fit = plain.fit(None).unwrap();
    assert!(fit.total > 0.0 && fit.exponent.is_some());
    assert!(plain.fit(Some(3.0..1.0)).is_err());
    assert!(plain.push(&path[0][..2], None).is_err());
}

#[test]
fn turning_matches_a_double_loop() {
    let (n, frames) = (4, 15);
    let mut draw = Draw(5);
    let path: Vec<Vec<[f64; 3]>> = (0..frames)
        .map(|_| {
            (0..n)
                .map(|_| draw.point(2.0).map(|x| x - 1.0))
                .collect::<Vec<_>>()
        })
        .collect();
    let mut turn = ReorientationAccumulator::new(n, &ReorientationOptions::default()).unwrap();
    for frame in &path {
        turn.push(frame).unwrap();
    }
    let curve = turn.curve().unwrap();
    assert_eq!(curve.lag_time.len(), frames);
    for lag in 0..frames {
        let (mut c1, mut c2) = (0.0, 0.0);
        for start in 0..frames - lag {
            for atom in 0..n {
                let (a, b) = (path[start][atom], path[start + lag][atom]);
                let dot: f64 = (0..3).map(|k| a[k] * b[k]).sum();
                let cos = dot / (square(a) * square(b)).sqrt();
                c1 += cos;
                c2 += 0.5 * (3.0 * cos * cos - 1.0);
            }
        }
        let weight = ((frames - lag) * n) as f64;
        close(curve.c1[lag], c1 / weight);
        close(curve.c2[lag], c2 / weight);
    }
}

#[test]
fn a_wrapped_walk_unwraps() {
    let (n, frames, edge) = (6, 30, 10.0);
    let path = walk(&mut Draw(13), n, frames);
    let flat: Vec<[f64; 3]> = path.iter().flat_map(|frame| wrapped(frame, edge)).collect();
    let found = unwrap_positions(&flat, n, &[ortho(edge)]).unwrap();
    let many = unwrap_positions(&flat, n, &vec![ortho(edge); frames]).unwrap();
    assert_eq!(found, many);
    for (frame, chunk) in path.iter().zip(found.chunks(n)) {
        for (atom, (want, got)) in frame.iter().zip(chunk).enumerate() {
            // The walk starts inside the cell, so both paths share the start.
            let shift = minus(path[0][atom], wrapped(&path[0], edge)[atom]);
            for k in 0..3 {
                close(got[k], want[k] - shift[k]);
            }
        }
    }
    assert!(unwrap_positions(&flat[1..], n, &[ortho(edge)]).is_err());
    assert!(unwrap_positions(&flat, n, &[]).is_err());
}

#[test]
fn centres_of_a_wrapped_walk_follow_their_atoms() {
    let (frames, edge) = (20, 12.0);
    let molecules = [7, 7, 7, 2, 2, 2];
    let masses = [16.0, 1.0, 1.0, 16.0, 1.0, 1.0];
    let heads = walk(&mut Draw(17), 2, frames);
    let arms = [[0.0, 0.0, 0.0], [0.9, 0.3, 0.0], [-0.3, 0.9, 0.1]];
    let whole: Vec<Vec<[f64; 3]>> = heads
        .iter()
        .map(|pair| {
            pair.iter()
                .flat_map(|head| {
                    arms.map(|arm| [head[0] + arm[0], head[1] + arm[1], head[2] + arm[2]])
                })
                .collect()
        })
        .collect();
    let flat: Vec<[f64; 3]> = whole
        .iter()
        .flat_map(|frame| wrapped(frame, edge))
        .collect();
    let found = unwrap_centres(&flat, &molecules, Some(&masses), &[ortho(edge)]).unwrap();
    assert_eq!(found.molecules.len(), 2);
    assert_eq!(found.frames().len(), frames);
    for (place, id) in found.molecules.iter().enumerate() {
        let first = molecules.iter().position(|m| m == id).unwrap();
        let centre = |frame: &[[f64; 3]]| {
            let mut sum = [0.0; 3];
            for atom in first..first + 3 {
                for k in 0..3 {
                    sum[k] += masses[atom] * frame[atom][k] / 18.0;
                }
            }
            sum
        };
        let start = found.frames().next().unwrap()[place];
        for (frame, got) in whole.iter().zip(found.frames()) {
            let want = minus(centre(frame), centre(&whole[0]));
            let moved = minus(got[place], start);
            for k in 0..3 {
                close(moved[k], want[k]);
            }
        }
    }
}

#[test]
fn local_orders_of_ice() {
    let mut ice = System::from_file(ICE, 1, 0).unwrap();
    let every = Selection::default();
    let q = ice
        .tetrahedral_order(TetrahedralShell::NearestFour, &every)
        .unwrap();
    assert_eq!(q.len(), ice.len());
    assert!(q.iter().all(|value| *value > 0.9));
    let some = [4, 1, 9];
    let picked = Selection {
        centres: Some(&some),
        partners: None,
    };
    let part = ice
        .tetrahedral_order(TetrahedralShell::NearestFour, &picked)
        .unwrap();
    assert_eq!(part, some.map(|i| q[i as usize]));
    assert_eq!(
        ice.tetrahedral_order(TetrahedralShell::Within(3.3), &every)
            .unwrap(),
        q,
        "the first shell of ice is the four nearest"
    );
    let index = ice.local_structure_index(3.7, &every).unwrap();
    assert!(index.iter().all(|value| value.is_finite()));

    let nobody = Selection {
        centres: Some(&[]),
        partners: None,
    };
    assert!(ice.local_structure_index(3.7, &nobody).unwrap().is_empty());
    let alone = Selection {
        centres: None,
        partners: Some(&[]),
    };
    assert!(
        ice.tetrahedral_order(TetrahedralShell::NearestFour, &alone)
            .is_err()
    );
}

#[test]
fn every_counted_hydrogen_bond_is_listed() {
    let mut water = System::from_file(DIMER, 1, -1).unwrap();
    let types = water.types().unwrap();
    let hydrogen = if types.iter().filter(|t| **t == 1).count() * 2 == types.len() * 4 / 3 {
        1
    } else {
        2
    };
    let options = BondOptions {
        oxygen: 3 - hydrogen,
        hydrogen,
        ..Default::default()
    };
    let count = water.hbonds(&options).unwrap();
    let bonds = water.hbond_edges(&options).unwrap();
    assert_eq!(bonds.len(), usize::try_from(count).unwrap());
    for bond in &bonds {
        assert_eq!(types[bond.hydrogen as usize], hydrogen);
        assert!(bond.distance < 3.5 && bond.angle < 30.0);
        assert_ne!(bond.donor, bond.acceptor);
    }
}

#[test]
fn rings_of_ice_close_and_wind() {
    let mut ice = System::from_file(ICE, 1, 0).unwrap();
    let options = RingOptions {
        graph: seams::Graph::Mutual,
        ..Default::default()
    };
    let rings = ice.rings(&options).unwrap();
    let labels = rings.labels().unwrap();
    let n = usize::try_from(rings.size()).unwrap();
    assert!(n > 0);
    assert_eq!((labels.sizes.len(), labels.symmetry.len()), (n, n));
    for (ring, size) in rings.iter().zip(&labels.sizes) {
        assert_eq!(ring.unwrap().len(), usize::try_from(*size).unwrap());
    }
    for axis in [Axis::X, Axis::Y, Axis::Z] {
        let turns = rings.winding(axis).unwrap();
        for (winding, contractible) in turns.winding.iter().zip(&turns.contractible) {
            assert!(!contractible || *winding == 0);
        }
    }
    let bonds = ice
        .neighbours(&NeighbourOptions {
            graph: seams::Graph::Mutual,
            ..Default::default()
        })
        .unwrap();
    let hexagons = bonds.chordless_cycles(6).unwrap();
    let six = labels.sizes.iter().filter(|size| **size == 6).count();
    assert!(hexagons.len() >= six, "every primitive ring is chordless");
    let members: i32 = hexagons.per_atom.iter().sum();
    assert_eq!(usize::try_from(members).unwrap(), 6 * hexagons.len());
    assert!(
        hexagons
            .iter()
            .all(|cycle| cycle.iter().min() == cycle.first())
    );
    assert!(bonds.chordless_cycles(2).is_err());

    // Rings without geometry have no winding.
    let bare = seams::Rings::from_csr(&[0, 2, 4, 6], &[1, 2, 0, 2, 0, 1], 3).unwrap();
    assert!(bare.winding(Axis::X).is_err());
}

#[test]
fn profiles_count_every_atom() {
    let mut ice = System::from_file(ICE, 1, 0).unwrap();
    let n = ice.len() as f64;
    let masses = vec![18.0; ice.len()];
    for line in [Line::Edge(Axis::X), Line::Direction([0.0, 2.0, 0.0])] {
        let profile = ice
            .density_profile(&DensityProfileOptions {
                bins: 17,
                line,
                origin: 0.3,
                masses: Some(&masses),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(profile.coordinate.len(), 17);
        let counted = |density: &[f64]| -> f64 {
            density
                .iter()
                .zip(&profile.volume)
                .map(|(rho, v)| rho * v)
                .sum()
        };
        close(counted(&profile.number), n);
        close(counted(&profile.mass), 18.0 * n);
    }
    let found = ice
        .pore_profiles(&PoreProfileOptions {
            pore: PoreOptions {
                axis: PoreAxis::Edge(Axis::Z),
                centre: Some([0.5, 0.5, 0.0]),
                framework: 0,
            },
            ..Default::default()
        })
        .unwrap();
    for (profile, bins) in [
        (&found.radial, 50),
        (&found.azimuthal, 36),
        (&found.axial, 50),
    ] {
        assert_eq!(profile.number.len(), bins);
        let counted: f64 = profile
            .number
            .iter()
            .zip(&profile.volume)
            .map(|(rho, v)| rho * v)
            .sum();
        close(counted, n);
    }
    let along = PoreOptions {
        axis: PoreAxis::Direction([0.0, 3.0, 0.0]),
        ..Default::default()
    };
    assert_eq!(ice.pore_frame(&along).unwrap().edge, Axis::Y);
}

#[test]
fn contacts_match_a_double_loop() {
    let (n, edge, cutoff) = (60, 14.0, 4.0);
    let mut draw = Draw(23);
    let atoms: Vec<[f64; 3]> = (0..n).map(|_| draw.point(edge)).collect();
    let types: Vec<i32> = (0..n).map(|i| i as i32 % 4 + 1).collect();
    let mut system = System::new().unwrap();
    system.set_atoms(&atoms, &ortho(edge), &types, &[]).unwrap();
    let found = system
        .host_guest(&HostGuestOptions {
            guest: 2,
            framework: 0,
            cutoff,
        })
        .unwrap();
    assert_eq!(found.species, [1, 3, 4]);
    let image = |a: [f64; 3], b: [f64; 3]| {
        square(minus(a, b).map(|d| d - edge * (d / edge).round())).sqrt()
    };
    for (place, guest) in found.guests.iter().enumerate() {
        let guest = *guest as usize;
        assert_eq!(types[guest], 2);
        let mut best = (f64::INFINITY, 0);
        let mut counts = [0; 3];
        for other in (0..n).filter(|i| types[*i] != 2) {
            let d = image(atoms[guest], atoms[other]);
            if d < best.0 {
                best = (d, other);
            }
            if d <= cutoff {
                let column = found.species.iter().position(|t| *t == types[other]);
                counts[column.unwrap()] += 1;
            }
        }
        let nearest = found.nearest[place].unwrap();
        close(nearest.distance, best.0);
        assert_eq!(nearest.atom as usize, best.1);
        assert_eq!(nearest.species, types[best.1]);
        assert_eq!(found.contacts(place), Some(&counts[..]));
    }
    assert_eq!(found.contacts(found.guests.len()), None);
}

#[test]
fn gradients_match_finite_differences() {
    let mut draw = Draw(29);
    let side = 2.8;
    let mut atoms: Vec<[f64; 3]> = (0..6)
        .map(|i| {
            let angle = f64::from(i) * std::f64::consts::FRAC_PI_3;
            [10.0 + side * angle.cos(), 10.0 + side * angle.sin(), 10.0]
        })
        .collect();
    atoms.extend((0..3).map(|_| draw.point(5.0).map(|x| x + 9.0)));
    for atom in &mut atoms {
        let d = draw.point(0.4);
        for k in 0..3 {
            atom[k] += d[k];
        }
    }
    let bond = RationalSwitch {
        r0: 0.8,
        d0: 2.6,
        d_on: 3.4,
        d_max: 4.2,
        ..Default::default()
    };
    let mut cv = CollectiveVariables::new(&bond, 6).unwrap();
    let six = CollectiveVariable::RingCount(6);
    let first = cv.add_state(&[Clause::above(six, 0.4, 0.3)]).unwrap();
    let second = cv
        .add_state(&[
            Clause::outside(first),
            Clause::below(
                CollectiveVariable::GyrationRadius2(GyrationWeight::Uniform),
                9.0,
                2.0,
            ),
        ])
        .unwrap();
    assert_eq!((first, second, cv.state_count()), (0, 1, 2));
    let mut system = System::new().unwrap();
    system.set_frame(&atoms, &ortho(20.0)).unwrap();
    assert!(cv.needs_rebuild(&system).unwrap());
    cv.rebuild(&system, &RebuildOptions::default()).unwrap();
    assert!(!cv.needs_rebuild(&system).unwrap());
    assert!(cv.topology().unwrap().bonds > 0);

    let variables = [
        six,
        CollectiveVariable::RingCount(0),
        CollectiveVariable::RingAtoms(6),
        CollectiveVariable::GyrationRadius2(GyrationWeight::Uniform),
        CollectiveVariable::GyrationE2(GyrationWeight::RingMembers(0)),
        CollectiveVariable::State(second),
    ];
    let step = 1e-5;
    for variable in variables {
        let (value, gradient) = cv.gradient(&system, variable).unwrap();
        close(cv.value(&system, variable).unwrap(), value);
        for atom in 0..atoms.len() {
            for k in 0..3 {
                let mut at = |shift: f64| {
                    let mut moved = atoms.clone();
                    moved[atom][k] += shift;
                    system.set_positions(&moved, None).unwrap();
                    cv.value(&system, variable).unwrap()
                };
                let slope = (at(step) - at(-step)) / (2.0 * step);
                let scale = slope.abs().max(1.0);
                assert!(
                    (gradient[atom][k] - slope).abs() < 1e-5 * scale,
                    "{variable:?} atom {atom} axis {k}: {} is not {slope}",
                    gradient[atom][k]
                );
            }
        }
        system.set_positions(&atoms, None).unwrap();
    }
    let found = cv.state_gradients(&system).unwrap();
    for state in [first, second] {
        let (value, gradient) = cv
            .gradient(&system, CollectiveVariable::State(state))
            .unwrap();
        close(found.values[state], value);
        assert_eq!(found.gradient(state), Some(&gradient[..]));
    }
}

#[test]
fn a_switch_has_the_slope_of_its_value() {
    let bond = RationalSwitch::default();
    for r in [2.0, 3.1, 3.3, 3.6, 3.9] {
        let (value, slope) = bond.value_and_slope(r).unwrap();
        close(bond.value(r).unwrap(), value);
        let step = 1e-6;
        let want = (bond.value(r + step).unwrap() - bond.value(r - step).unwrap()) / (2.0 * step);
        assert!((slope - want).abs() < 1e-6, "{r}: {slope} is not {want}");
    }
    assert!(bond.value(-1.0).is_err());
}

#[test]
fn a_quench_reports_both_frames() {
    let mut ice = System::from_file(ICE, 1, 0).unwrap();
    let perfect = ice.positions().unwrap();
    let mut draw = Draw(31);
    let hot: Vec<[f64; 3]> = perfect
        .iter()
        .map(|p| {
            let d = draw.point(1.6);
            [p[0] + d[0] - 0.8, p[1] + d[1] - 0.8, p[2] + d[2] - 0.8]
        })
        .collect();
    ice.set_positions(&hot, None).unwrap();
    let options = QuenchOptions::default();
    let report = ice
        .quenched_analysis(&options, |from, _, to| {
            assert_eq!(from, hot);
            assert_eq!(to, hot);
            to.copy_from_slice(&perfect);
            Ok(None)
        })
        .unwrap();
    let want = ice.chill_plus(&seams::ChillOptions::default()).unwrap();
    assert_eq!(report.raw.labels, want.labels);
    let changed = report
        .raw
        .labels
        .iter()
        .zip(&report.quenched.labels)
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(usize::try_from(report.label_changes).unwrap(), changed);
    assert_eq!(report.quenched.rings.len(), 7);
    assert!(report.quenched.rings[6] > 0);

    let refused = ice.quenched_analysis(&options, |_, _, _| {
        Err(seams::Error::Argument {
            message: "no minimum".into(),
        })
    });
    assert_eq!(refused.unwrap_err().message(), "no minimum");
    let broken = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        ice.quenched_analysis(&options, |_, _, _| panic!("a bug in the minimiser"))
    }));
    assert!(broken.is_err(), "a panic of the closure reaches its caller");
    assert_eq!(ice.len(), perfect.len(), "the system is still usable");
}

#[test]
fn molecules_cross_the_boundary_whole() {
    let edge = 10.0;
    let atoms = [
        [9.8, 5.0, 5.0],
        [0.6, 5.5, 5.0],
        [9.6, 5.9, 5.0],
        [3.0, 0.1, 5.0],
        [3.8, 9.6, 5.0],
        [2.2, 9.6, 5.0],
    ];
    let molecules = [5, 5, 5, 6, 6, 6];
    let masses = [16.0, 1.0, 1.0, 16.0, 1.0, 1.0];
    let mut system = System::new().unwrap();
    system
        .set_atoms(&atoms, &ortho(edge), &[1, 2, 2, 1, 2, 2], &[])
        .unwrap();
    system.set_molecules(&molecules).unwrap();
    let options = MoleculeOptions {
        masses: Some(&masses),
        ..Default::default()
    };
    let stored = system.molecule_centres(&options).unwrap();
    assert_eq!(stored.molecules, [5, 6]);
    close(stored.centres[0][0], (16.0 * 9.8 + 10.6 + 9.6) / 18.0);
    close(stored.centres[1][1], (16.0 * 0.1 - 0.4 - 0.4) / 18.0);
    let named = system
        .molecule_centres(&MoleculeOptions {
            molecules: Some(&molecules),
            ..options
        })
        .unwrap();
    assert_eq!(named, stored);

    let water = system.water_vectors(1, 2).unwrap();
    assert_eq!(water.molecules, [5, 6]);
    close(water.oh_mid[0][0], 0.5 * (0.8 - 0.2));
    close(water.oh_mid[1][1], -0.5);
    close(water.hh[1][0], -1.6);
    for unit in water.bisector.iter().chain(&water.hh_unit) {
        close(square(*unit), 1.0);
    }
    let charges = [-0.8, 0.4, 0.4, -0.8, 0.4, 0.4];
    let dipoles = system.molecule_dipoles(None, Some(&charges)).unwrap();
    for (dipole, arm) in dipoles.dipoles.iter().zip(&water.oh_mid) {
        for k in 0..3 {
            close(dipole[k], 0.8 * arm[k]);
        }
    }
}
