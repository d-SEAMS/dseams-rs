/* Copyright (c) d-SEAMS developers */
//! Loading a frame, and reading back what it holds.

use std::ffi::CString;
use std::path::Path;

use crate::points::{optional, point_count};
use crate::{Error, Points, System, check, ffi};

/// A path as the C API reads it.
pub(crate) fn c_path(path: &Path) -> Result<CString, Error> {
    #[cfg(unix)]
    let bytes = std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str());
    #[cfg(not(unix))]
    let bytes = path
        .to_str()
        .ok_or_else(|| Error::argument("the path is not valid Unicode"))?
        .as_bytes();
    CString::new(bytes).map_err(|_| Error::argument("text contains a nul"))
}

/// Atoms of one kind for [`System::set_hydrogen_frame`].
///
/// ```
/// let oxygen = [[0.0, 0.0, 0.0]];
/// let cloud = seams::AtomCloud::new(&oxygen, &[1]).with_molecules(&[7]);
/// assert_eq!(cloud.len(), 1);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AtomCloud<'a> {
    xyz: &'a [f64],
    types: &'a [i32],
    ids: Option<&'a [i32]>,
    molecules: Option<&'a [i32]>,
}

impl<'a> AtomCloud<'a> {
    /// Atoms at `xyz`, in angstroms, with one species each.
    #[must_use]
    pub fn new(xyz: &'a (impl Points + ?Sized), types: &'a [i32]) -> Self {
        Self {
            xyz: xyz.flat(),
            types,
            ids: None,
            molecules: None,
        }
    }

    /// Give every atom an id of its own. Atoms without ids are numbered
    /// through the frame from one.
    #[must_use]
    pub fn with_ids(mut self, ids: &'a [i32]) -> Self {
        self.ids = Some(ids);
        self
    }

    /// Name the molecule of every atom. Hydrogens without molecule ids pair
    /// with the heavy atoms by their places.
    #[must_use]
    pub fn with_molecules(mut self, molecules: &'a [i32]) -> Self {
        self.molecules = Some(molecules);
        self
    }

    /// Number of atoms.
    #[must_use]
    pub fn len(&self) -> usize {
        self.types.len()
    }

    /// Whether the cloud has no atom.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.types.is_empty()
    }

    /// The atom count, once every array agrees on it.
    fn checked(&self, what: &str) -> Result<usize, Error> {
        let n = point_count(self.xyz)?;
        let lengths = [
            Some(self.types.len()),
            self.ids.map(<[i32]>::len),
            self.molecules.map(<[i32]>::len),
        ];
        if lengths.into_iter().flatten().all(|length| length == n) {
            Ok(n)
        } else {
            Err(Error::argument(format!(
                "the {what} atoms need one species, id and molecule each"
            )))
        }
    }
}

impl System {
    /// Read one frame of a trajectory into a new system.
    ///
    /// `frame` counts from one. A negative `species` keeps every atom, zero
    /// keeps the oxygens, and a positive one keeps that type.
    ///
    /// ```
    /// let err = seams::System::from_file("missing.lammpstrj", 1, -1).unwrap_err();
    /// assert!(!err.message().is_empty());
    /// ```
    pub fn from_file(path: impl AsRef<Path>, frame: i32, species: i32) -> Result<Self, Error> {
        let mut system = Self::new()?;
        system.read(path, frame, species)?;
        Ok(system)
    }

    /// Number of atoms in the frame, zero before one is stored.
    ///
    /// ```
    /// assert_eq!(seams::System::new()?.len(), 0);
    /// # Ok::<(), seams::Error>(())
    /// ```
    #[must_use]
    pub fn len(&self) -> usize {
        usize::try_from(self.count()).unwrap_or(0)
    }

    /// Whether the system holds no atom.
    ///
    /// ```
    /// assert!(seams::System::new()?.is_empty());
    /// # Ok::<(), seams::Error>(())
    /// ```
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Coordinates of the frame in angstroms, in stored order.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// assert_eq!(system.positions()?.as_flattened(), xyz);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn positions(&self) -> Result<Vec<[f64; 3]>, Error> {
        let mut xyz = vec![[0.0; 3]; self.len()];
        let flat = xyz.as_flattened_mut();
        check(
            unsafe { ffi::seams_system_positions(self.ptr, flat.as_mut_ptr(), flat.len()) },
            self.handle(),
        )?;
        Ok(xyz)
    }

    /// The cell as `ox, oy, oz, lx, ly, lz, xy, xz, yz`.
    ///
    /// A cell that was passed in comes back with the same values. For a
    /// LAMMPS dump they are the origin and the edges that its bounds define.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// assert_eq!(system.cell()?, [0.0, 0.0, 0.0, edge, edge, edge, 0.0, 0.0, 0.0]);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn cell(&self) -> Result<[f64; 9], Error> {
        let mut cell = [0.0; 9];
        check(
            unsafe { ffi::seams_system_box(self.ptr, cell.as_mut_ptr(), cell.len()) },
            self.handle(),
        )?;
        Ok(cell)
    }

    fn integers(
        &self,
        call: unsafe extern "C" fn(*const ffi::seams_system, *mut i32, usize) -> i32,
    ) -> Result<Vec<i32>, Error> {
        let mut out = vec![0; self.len()];
        check(
            unsafe { call(self.ptr, out.as_mut_ptr(), out.len()) },
            self.handle(),
        )?;
        Ok(out)
    }

    /// Atom types, in stored order.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let cell = [0.0, 0.0, 0.0, edge, edge, edge, 0.0, 0.0, 0.0];
    /// let mut system = seams::System::new()?;
    /// system.set_atoms(&xyz, &cell, &[4; 8], &[])?;
    /// assert_eq!(system.types()?, [4; 8]);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn types(&self) -> Result<Vec<i32>, Error> {
        self.integers(ffi::seams_system_types)
    }

    /// Atom ids, in stored order.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// assert_eq!(system.ids()?, [1, 2, 3, 4, 5, 6, 7, 8]);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn ids(&self) -> Result<Vec<i32>, Error> {
        self.integers(ffi::seams_system_ids)
    }

    /// Molecule ids, in stored order. See [`System::set_molecules`].
    pub fn molecules(&self) -> Result<Vec<i32>, Error> {
        self.integers(ffi::seams_mols)
    }

    /// Replace the molecule id of every atom.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// system.set_molecules(&[1, 1, 2, 2, 3, 3, 4, 4])?;
    /// assert_eq!(system.molecules()?[6..], [4, 4]);
    /// assert!(system.set_molecules(&[1]).is_err());
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn set_molecules(&mut self, ids: &[i32]) -> Result<(), Error> {
        check(
            unsafe { ffi::seams_set_mols(self.ptr, ids.as_ptr(), ids.len()) },
            self.handle(),
        )
    }

    /// Move the atoms of the stored frame, and change its cell on request.
    ///
    /// Types and ids stay. The labels of a former CHILL or CHILL+ call are
    /// reset. A failed call leaves the frame as it was. This is the quickest
    /// way through a trajectory whose atoms do not change.
    ///
    /// ```
    /// let (mut xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// xyz[0] = 0.25;
    /// system.set_positions(&xyz, None)?;
    /// assert_eq!(system.positions()?[0], [0.25, 0.0, 0.0]);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn set_positions(
        &mut self,
        xyz: &(impl Points + ?Sized),
        cell: Option<&[f64; 9]>,
    ) -> Result<(), Error> {
        let flat = xyz.flat();
        let n = point_count(flat)?;
        let (cell, cell_len) = optional(cell.map(<[f64; 9]>::as_slice));
        check(
            unsafe { ffi::seams_system_set_positions(self.ptr, flat.as_ptr(), n, cell, cell_len) },
            self.handle(),
        )
    }

    /// Keep a second copy of the atoms so that [`System::set_positions`]
    /// reads its input once.
    ///
    /// The copy takes about 72 bytes for each atom. `false` frees it.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.stage_positions(true)?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// system.set_positions(&xyz, None)?;
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn stage_positions(&mut self, enable: bool) -> Result<(), Error> {
        check(
            unsafe { ffi::seams_system_stage_positions(self.ptr, i32::from(enable)) },
            self.handle(),
        )
    }

    /// Store heavy atoms and hydrogens that come as two arrays.
    ///
    /// The heavy atoms take the first places of the frame and the hydrogens
    /// follow in their order, so hydrogen `h` is atom `heavy.len() + h`.
    /// `cell` is `ox, oy, oz, lx, ly, lz, xy, xz, yz`.
    ///
    /// ```
    /// use seams::AtomCloud;
    /// let oxygen = [[5.0, 5.0, 5.0], [7.8, 5.0, 5.0]];
    /// let hydrogen = [[5.96, 5.0, 5.0], [4.7, 5.9, 5.0], [8.1, 5.9, 5.0], [8.1, 4.1, 5.0]];
    /// let cell = [0.0, 0.0, 0.0, 20.0, 20.0, 20.0, 0.0, 0.0, 0.0];
    /// let mut system = seams::System::new()?;
    /// system.set_hydrogen_frame(
    ///     &AtomCloud::new(&oxygen, &[1, 1]).with_molecules(&[1, 2]),
    ///     &AtomCloud::new(&hydrogen, &[2; 4]).with_molecules(&[1, 1, 2, 2]),
    ///     &cell,
    /// )?;
    /// assert_eq!(system.types()?, [1, 1, 2, 2, 2, 2]);
    /// assert_eq!(system.hbonds(&seams::BondOptions::default())?, 1);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn set_hydrogen_frame(
        &mut self,
        heavy: &AtomCloud<'_>,
        hydrogen: &AtomCloud<'_>,
        cell: &[f64; 9],
    ) -> Result<(), Error> {
        let n_heavy = heavy.checked("heavy")?;
        let n_hydrogen = hydrogen.checked("hydrogen")?;
        let null_if_empty = |p: *const i32| {
            if n_hydrogen == 0 { std::ptr::null() } else { p }
        };
        check(
            unsafe {
                ffi::seams_system_set_hydrogen_frame(
                    self.ptr,
                    heavy.xyz.as_ptr(),
                    n_heavy,
                    heavy.types.as_ptr(),
                    optional(heavy.ids).0,
                    optional(heavy.molecules).0,
                    if n_hydrogen == 0 {
                        std::ptr::null()
                    } else {
                        hydrogen.xyz.as_ptr()
                    },
                    n_hydrogen,
                    null_if_empty(hydrogen.types.as_ptr()),
                    null_if_empty(optional(hydrogen.ids).0),
                    null_if_empty(optional(hydrogen.molecules).0),
                    cell.as_ptr(),
                    cell.len(),
                )
            },
            self.handle(),
        )
    }
}
