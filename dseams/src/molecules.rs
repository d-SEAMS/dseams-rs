/* Copyright (c) d-SEAMS developers */
//! Molecules put together across the cell: centres, dipoles and directions.

use std::ptr::{null, null_mut};

use crate::points::{optional, point_count};
use crate::{Error, Points, System, check, ffi};

/// Which atoms make a molecule, and how they count.
///
/// ```
/// let options = seams::MoleculeOptions { masses: Some(&[16.0, 1.0, 1.0]), ..Default::default() };
/// assert!(options.molecules.is_none());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MoleculeOptions<'a> {
    /// One molecule id for each atom. `None` takes the stored ids.
    pub molecules: Option<&'a [i32]>,
    /// One positive weight for each atom. `None` weights them alike.
    pub masses: Option<&'a [f64]>,
}

/// One centre for each molecule.
#[derive(Debug, Clone, PartialEq)]
pub struct MoleculeCentres {
    /// Molecule ids.
    pub molecules: Vec<i32>,
    /// Centres in angstroms, in the order of `molecules`.
    pub centres: Vec<[f64; 3]>,
}

/// One dipole or direction for each molecule.
#[derive(Debug, Clone, PartialEq)]
pub struct MoleculeDipoles {
    /// Molecule ids.
    pub molecules: Vec<i32>,
    /// Dipoles in elementary charges times angstroms. Without charges, the
    /// mean vector from the first atom of a molecule to its other atoms.
    pub dipoles: Vec<[f64; 3]>,
    /// The same vectors with length one.
    pub directions: Vec<[f64; 3]>,
}

/// Directions of water molecules.
#[derive(Debug, Clone, PartialEq)]
pub struct WaterVectors {
    /// Molecule ids.
    pub molecules: Vec<i32>,
    /// From the oxygen to the middle of its hydrogens, angstroms.
    pub oh_mid: Vec<[f64; 3]>,
    /// The same vector with length one.
    pub bisector: Vec<[f64; 3]>,
    /// From the first hydrogen to the second, angstroms.
    pub hh: Vec<[f64; 3]>,
    /// The same vector with length one.
    pub hh_unit: Vec<[f64; 3]>,
}

/// Alignment of vectors with an axis.
#[derive(Debug, Clone, PartialEq)]
pub struct OrientationOrder {
    /// Cosine of the angle between each vector and the axis. NaN for a vector
    /// of length zero.
    pub cos_theta: Vec<f64>,
    /// Second Legendre polynomial of that cosine. NaN for a vector of length
    /// zero.
    pub p2: Vec<f64>,
    /// Mean cosine.
    pub mean_p1: f64,
    /// Mean second Legendre polynomial.
    pub mean_p2: f64,
}

/// Measure how well `vectors` align with `axis`.
///
/// The averages leave out vectors of length zero. The axis need not have
/// length one.
///
/// ```
/// let order = seams::orientation_order(&[[0.0, 0.0, 2.0], [3.0, 0.0, 0.0]], [0.0, 0.0, 1.0])?;
/// assert_eq!(order.cos_theta, [1.0, 0.0]);
/// assert_eq!(order.p2, [1.0, -0.5]);
/// assert_eq!(order.mean_p2, 0.25);
/// # Ok::<(), seams::Error>(())
/// ```
pub fn orientation_order(
    vectors: &(impl Points + ?Sized),
    axis: [f64; 3],
) -> Result<OrientationOrder, Error> {
    let flat = vectors.flat();
    let n = point_count(flat)?;
    let mut order = OrientationOrder {
        cos_theta: vec![0.0; n],
        p2: vec![0.0; n],
        mean_p1: 0.0,
        mean_p2: 0.0,
    };
    check(
        unsafe {
            ffi::seams_orientation_order(
                flat.as_ptr(),
                n,
                axis.as_ptr(),
                order.cos_theta.as_mut_ptr(),
                order.p2.as_mut_ptr(),
                n,
                &mut order.mean_p1,
                &mut order.mean_p2,
            )
        },
        null(),
    )?;
    Ok(order)
}

impl System {
    /// Centre of every molecule, with its atoms put together first.
    ///
    /// The atoms join the first atom of their molecule through the nearest
    /// image, so a molecule across the boundary of the cell has one centre.
    ///
    /// ```
    /// let cell = [0.0, 0.0, 0.0, 10.0, 10.0, 10.0, 0.0, 0.0, 0.0];
    /// let mut system = seams::System::new()?;
    /// system.set_frame(&[[9.5, 0.0, 0.0], [0.5, 0.0, 0.0]], &cell)?;
    /// system.set_molecules(&[4, 4])?;
    /// let found = system.molecule_centres(&seams::MoleculeOptions::default())?;
    /// assert_eq!(found.molecules, [4]);
    /// assert_eq!(found.centres, [[10.0, 0.0, 0.0]]);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn molecule_centres(
        &self,
        options: &MoleculeOptions<'_>,
    ) -> Result<MoleculeCentres, Error> {
        let (ids, ids_len) = optional(options.molecules);
        let (masses, masses_len) = optional(options.masses);
        let call = |molecules: *mut i32, centres: *mut f64, cap: usize, n: &mut usize| {
            check(
                unsafe {
                    ffi::seams_molecule_centres(
                        self.ptr, ids, ids_len, masses, masses_len, molecules, centres, cap, n,
                    )
                },
                self.handle(),
            )
        };
        let mut n = 0;
        call(null_mut(), null_mut(), 0, &mut n)?;
        let mut found = MoleculeCentres {
            molecules: vec![0; n],
            centres: vec![[0.0; 3]; n],
        };
        if n > 0 {
            call(
                found.molecules.as_mut_ptr(),
                found.centres.as_flattened_mut().as_mut_ptr(),
                n,
                &mut n,
            )?;
        }
        Ok(found)
    }

    /// Dipole of every molecule from the charges of its atoms.
    ///
    /// A neutral molecule has one dipole wherever its origin lies. A charged
    /// one takes it from its centre of geometry. Without charges the call
    /// gives the mean vector from the first atom to the others, which is a
    /// direction and not a dipole. `molecules` is as in [`MoleculeOptions`].
    ///
    /// ```
    /// let cell = [0.0, 0.0, 0.0, 20.0, 20.0, 20.0, 0.0, 0.0, 0.0];
    /// let mut system = seams::System::new()?;
    /// system.set_frame(&[[1.0, 1.0, 1.0], [3.0, 1.0, 1.0]], &cell)?;
    /// system.set_molecules(&[1, 1])?;
    /// let found = system.molecule_dipoles(None, Some(&[-0.5, 0.5]))?;
    /// assert_eq!(found.dipoles, [[1.0, 0.0, 0.0]]);
    /// assert_eq!(found.directions, [[1.0, 0.0, 0.0]]);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn molecule_dipoles(
        &self,
        molecules: Option<&[i32]>,
        charges: Option<&[f64]>,
    ) -> Result<MoleculeDipoles, Error> {
        let (ids, ids_len) = optional(molecules);
        let (charges, charges_len) = optional(charges);
        let call = |molecules: *mut i32,
                    dipoles: *mut f64,
                    directions: *mut f64,
                    cap: usize,
                    n: &mut usize| {
            check(
                unsafe {
                    ffi::seams_molecule_dipoles(
                        self.ptr,
                        ids,
                        ids_len,
                        charges,
                        charges_len,
                        molecules,
                        dipoles,
                        directions,
                        cap,
                        n,
                    )
                },
                self.handle(),
            )
        };
        let mut n = 0;
        call(null_mut(), null_mut(), null_mut(), 0, &mut n)?;
        let mut found = MoleculeDipoles {
            molecules: vec![0; n],
            dipoles: vec![[0.0; 3]; n],
            directions: vec![[0.0; 3]; n],
        };
        if n > 0 {
            call(
                found.molecules.as_mut_ptr(),
                found.dipoles.as_flattened_mut().as_mut_ptr(),
                found.directions.as_flattened_mut().as_mut_ptr(),
                n,
                &mut n,
            )?;
        }
        Ok(found)
    }

    /// Directions of every water molecule.
    ///
    /// A water is one atom of type `oxygen` with two of type `hydrogen`. They
    /// belong together by their molecule ids, or by distance where a frame has
    /// none. Push [`WaterVectors::bisector`] into a
    /// [`ReorientationAccumulator`](crate::ReorientationAccumulator) for the
    /// reorientation of the dipoles.
    ///
    /// ```
    /// let cell = [0.0, 0.0, 0.0, 20.0, 20.0, 20.0, 0.0, 0.0, 0.0];
    /// let atoms = [[5.0, 5.0, 5.0], [5.6, 5.8, 5.0], [4.4, 5.8, 5.0]];
    /// let mut system = seams::System::new()?;
    /// system.set_atoms(&atoms, &cell, &[1, 2, 2], &[])?;
    /// system.set_molecules(&[1, 1, 1])?;
    /// let water = system.water_vectors(1, 2)?;
    /// assert_eq!(water.molecules, [1]);
    /// assert!((water.oh_mid[0][1] - 0.8).abs() < 1e-12);
    /// assert!((water.bisector[0][1] - 1.0).abs() < 1e-12);
    /// assert!((water.hh[0][0] + 1.2).abs() < 1e-12);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn water_vectors(&self, oxygen: i32, hydrogen: i32) -> Result<WaterVectors, Error> {
        let mut n = 0;
        check(
            unsafe {
                ffi::seams_water_vectors(
                    self.ptr,
                    oxygen,
                    hydrogen,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    0,
                    &mut n,
                )
            },
            self.handle(),
        )?;
        let mut water = WaterVectors {
            molecules: vec![0; n],
            oh_mid: vec![[0.0; 3]; n],
            bisector: vec![[0.0; 3]; n],
            hh: vec![[0.0; 3]; n],
            hh_unit: vec![[0.0; 3]; n],
        };
        if n > 0 {
            check(
                unsafe {
                    ffi::seams_water_vectors(
                        self.ptr,
                        oxygen,
                        hydrogen,
                        water.molecules.as_mut_ptr(),
                        water.oh_mid.as_flattened_mut().as_mut_ptr(),
                        water.bisector.as_flattened_mut().as_mut_ptr(),
                        water.hh.as_flattened_mut().as_mut_ptr(),
                        water.hh_unit.as_flattened_mut().as_mut_ptr(),
                        n,
                        &mut n,
                    )
                },
                self.handle(),
            )?;
        }
        Ok(water)
    }
}
