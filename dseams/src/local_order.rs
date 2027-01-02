/* Copyright (c) d-SEAMS developers */
//! Order of the nearest partners of selected atoms.

use crate::{Error, System, check, ffi};

/// The atoms that a local order is taken of, and the ones it looks at.
///
/// Both are zero-based places in the frame, and `None` stands for every atom.
/// An atom is never its own partner.
///
/// ```
/// let oxygens = [0, 3, 6];
/// let water = seams::Selection { centres: Some(&oxygens), partners: Some(&oxygens) };
/// assert!(seams::Selection::default().centres.is_none());
/// # let _ = water;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Selection<'a> {
    /// Atoms that receive a value.
    pub centres: Option<&'a [i32]>,
    /// Atoms that count as their partners.
    pub partners: Option<&'a [i32]>,
}

/// The partners that make the shell of a tetrahedral order.
///
/// ```
/// assert_eq!(seams::TetrahedralShell::default(), seams::TetrahedralShell::NearestFour);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum TetrahedralShell {
    /// The four nearest partners, however far they are.
    #[default]
    NearestFour,
    /// Every partner up to this distance in angstroms.
    Within(f64),
}

impl Selection<'_> {
    /// The number of values to expect. An empty list of partners is an error:
    /// the C API would read it as every atom.
    fn checked(&self, atoms: usize) -> Result<usize, Error> {
        if self.partners.is_some_and(<[i32]>::is_empty) {
            return Err(Error::argument("the selection has no partner atom"));
        }
        Ok(self.centres.map_or(atoms, <[i32]>::len))
    }

    fn array(atoms: Option<&[i32]>) -> (*const i32, usize) {
        crate::points::optional(atoms)
    }
}

impl System {
    /// Tetrahedral order of Errington and Debenedetti, one value for each
    /// centre.
    ///
    /// A perfect tetrahedron has the value one, and the average over an ideal
    /// gas is zero. A centre with fewer than four partners has NaN. Distances
    /// go to the nearest image, also in a tilted cell.
    ///
    /// ```
    /// use seams::{Selection, TetrahedralShell};
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// let q = system.tetrahedral_order(TetrahedralShell::NearestFour, &Selection::default())?;
    /// assert!(q.iter().all(|value| (value - 1.0).abs() < 1e-12));
    /// let one = Selection { centres: Some(&[2]), ..Default::default() };
    /// assert_eq!(system.tetrahedral_order(TetrahedralShell::Within(3.5), &one)?.len(), 1);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn tetrahedral_order(
        &mut self,
        shell: TetrahedralShell,
        selection: &Selection<'_>,
    ) -> Result<Vec<f64>, Error> {
        let n = selection.checked(self.len())?;
        if n == 0 && selection.centres.is_some() {
            return Ok(Vec::new());
        }
        let (convention, cutoff) = match shell {
            TetrahedralShell::NearestFour => (ffi::SEAMS_TETRAHEDRAL_NEAREST_FOUR, 0.0),
            TetrahedralShell::Within(cutoff) => (ffi::SEAMS_TETRAHEDRAL_WITHIN_CUTOFF, cutoff),
        };
        let (centres, n_centres) = Selection::array(selection.centres);
        let (partners, n_partners) = Selection::array(selection.partners);
        let mut order = vec![0.0; n];
        check(
            unsafe {
                ffi::seams_tetrahedral_order(
                    self.ptr,
                    centres,
                    n_centres,
                    partners,
                    n_partners,
                    convention,
                    cutoff,
                    order.as_mut_ptr(),
                    n,
                )
            },
            self.handle(),
        )?;
        Ok(order)
    }

    /// Local structure index of Shiratani and Sasai, one value for each centre.
    ///
    /// The index is the variance of the gaps between one partner and the next
    /// inside `cutoff`, with the gap to the first partner past it. It is large
    /// where a shell stands apart from the next one. A centre without a
    /// partner inside, or without one outside, has NaN. Distances go to the
    /// nearest image, also in a tilted cell.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// let index = system.local_structure_index(3.7, &seams::Selection::default())?;
    /// // Four partners at one distance, then a wide gap: every atom agrees.
    /// assert!(index.iter().all(|value| *value > 0.0));
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn local_structure_index(
        &mut self,
        cutoff: f64,
        selection: &Selection<'_>,
    ) -> Result<Vec<f64>, Error> {
        let n = selection.checked(self.len())?;
        if n == 0 && selection.centres.is_some() {
            return Ok(Vec::new());
        }
        let (centres, n_centres) = Selection::array(selection.centres);
        let (partners, n_partners) = Selection::array(selection.partners);
        let mut index = vec![0.0; n];
        check(
            unsafe {
                ffi::seams_lsi(
                    self.ptr,
                    centres,
                    n_centres,
                    partners,
                    n_partners,
                    cutoff,
                    index.as_mut_ptr(),
                    n,
                )
            },
            self.handle(),
        )?;
        Ok(index)
    }
}
