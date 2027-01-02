/* Copyright (c) d-SEAMS developers */
//! The same analyses on a frame and on its quenched structure.

use std::any::Any;
use std::ffi::{c_int, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};

use crate::{BondOptions, Error, Graph, System, check, ffi};

/// Settings of [`System::quenched_analysis`].
///
/// ```
/// assert_eq!(seams::QuenchOptions::default().max_size, 6);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QuenchOptions {
    /// Distance up to which two atoms are neighbours, angstroms.
    pub cutoff: f64,
    /// Species of the labels and the rings. Zero takes every atom.
    pub species: i32,
    /// Graph of the labels and the rings.
    pub graph: Graph,
    /// Members of the largest ring, from 3 to 12.
    pub max_size: i32,
    /// Species of the heavy atoms in hydrogen bonds. Zero takes every atom
    /// that is not a hydrogen.
    pub oxygen: i32,
    /// Species of the hydrogens, positive.
    pub hydrogen: i32,
    /// Distance from the acceptor to the hydrogen, angstroms.
    pub distance: f64,
    /// Angle at the acceptor, degrees.
    pub angle: f64,
}

impl Default for QuenchOptions {
    fn default() -> Self {
        let bonds = BondOptions::default();
        Self {
            cutoff: bonds.cutoff,
            species: 0,
            graph: Graph::Cutoff,
            max_size: 6,
            oxygen: bonds.oxygen,
            hydrogen: bonds.hydrogen,
            distance: bonds.distance,
            angle: bonds.angle,
        }
    }
}

/// What the analyses found in one of the two frames.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameCensus {
    /// CHILL+ label of each atom.
    pub labels: Vec<i32>,
    /// Atoms with each label.
    pub counts: [i32; 9],
    /// Rings of each size. The place in the list is the size.
    pub rings: Vec<i32>,
    /// Number of hydrogen bonds.
    pub hbonds: i32,
}

/// A frame and its quenched structure side by side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuenchReport {
    /// The frame as it was stored.
    pub raw: FrameCensus,
    /// The same atoms after the quench.
    pub quenched: FrameCensus,
    /// Hydrogen bonds that only one of the two frames has.
    pub hbond_changes: i32,
    /// Sum over the ring sizes of the difference in their number.
    pub ring_changes: i32,
    /// Atoms whose CHILL+ label changed.
    pub label_changes: i32,
}

/// What the C library hands back to the trampoline, and what it leaves there.
struct Quench<F> {
    call: F,
    failure: Option<Error>,
    panic: Option<Box<dyn Any + Send>>,
}

unsafe extern "C" fn trampoline<F>(
    xyz: *const f64,
    n: usize,
    cell: *const f64,
    _cell_len: usize,
    xyz_out: *mut f64,
    _xyz_out_len: usize,
    cell_out: *mut f64,
    _cell_out_len: usize,
    user_data: *mut c_void,
) -> c_int
where
    F: FnMut(&[[f64; 3]], &[f64; 9], &mut [[f64; 3]]) -> Result<Option<[f64; 9]>, Error>,
{
    // Safety: the library passes the pointer of `quenched_analysis` back, n
    // points to read, n points to write, and cells of nine numbers.
    let (state, from, to, cell) = unsafe {
        (
            &mut *user_data.cast::<Quench<F>>(),
            std::slice::from_raw_parts(xyz.cast::<[f64; 3]>(), n),
            std::slice::from_raw_parts_mut(xyz_out.cast::<[f64; 3]>(), n),
            &*cell.cast::<[f64; 9]>(),
        )
    };
    to.copy_from_slice(from);
    let call = &mut state.call;
    match catch_unwind(AssertUnwindSafe(|| call(from, cell, to))) {
        Ok(Ok(new_cell)) => {
            if !cell_out.is_null() {
                // Safety: a cell that is not null has room for nine numbers.
                unsafe { *cell_out.cast::<[f64; 9]>() = new_cell.unwrap_or(*cell) };
            }
            ffi::SEAMS_OK
        }
        Ok(Err(failure)) => {
            state.failure = Some(failure);
            ffi::SEAMS_ERR_ARG
        }
        Err(panic) => {
            state.panic = Some(panic);
            ffi::SEAMS_ERR_INTERNAL
        }
    }
}

impl System {
    /// Label, ring and bond census before and after a quench.
    ///
    /// Thermal motion blurs the bonds of a hot frame. `quench` gets the
    /// positions and the cell, and moves the atoms of its last argument, which
    /// starts as a copy of them, into their inherent structure. It returns a
    /// new cell or `None` to keep the old one. An error of `quench` ends the
    /// call and comes back as it is.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// let report = system.quenched_analysis(&seams::QuenchOptions::default(), |_, _, atoms| {
    ///     atoms[0][0] += 0.01;
    ///     Ok(None)
    /// })?;
    /// assert_eq!(report.raw.labels.len(), 8);
    /// assert_eq!(report.label_changes, 0);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn quenched_analysis<F>(
        &mut self,
        options: &QuenchOptions,
        quench: F,
    ) -> Result<QuenchReport, Error>
    where
        F: FnMut(&[[f64; 3]], &[f64; 9], &mut [[f64; 3]]) -> Result<Option<[f64; 9]>, Error>,
    {
        let n = self.len();
        let sizes = usize::try_from(options.max_size)
            .map_err(|_| Error::argument("the largest ring has a negative size"))?
            + 1;
        let empty = || FrameCensus {
            labels: vec![0; n],
            counts: [0; 9],
            rings: vec![0; sizes],
            hbonds: 0,
        };
        let (mut raw, mut quenched) = (empty(), empty());
        let (mut hbond_changes, mut ring_changes, mut label_changes) = (0, 0, 0);
        let mut state = Quench {
            call: quench,
            failure: None,
            panic: None,
        };
        let code = unsafe {
            ffi::seams_quenched_analysis(
                self.ptr,
                Some(trampoline::<F>),
                (&raw mut state).cast::<c_void>(),
                options.cutoff,
                options.species,
                options.graph as c_int,
                options.max_size,
                options.oxygen,
                options.hydrogen,
                options.distance,
                options.angle,
                raw.labels.as_mut_ptr(),
                n,
                quenched.labels.as_mut_ptr(),
                n,
                raw.counts.as_mut_ptr(),
                quenched.counts.as_mut_ptr(),
                raw.rings.as_mut_ptr(),
                quenched.rings.as_mut_ptr(),
                sizes,
                &mut raw.hbonds,
                &mut quenched.hbonds,
                &mut hbond_changes,
                &mut ring_changes,
                &mut label_changes,
            )
        };
        if let Some(panic) = state.panic {
            resume_unwind(panic);
        }
        if let Some(failure) = state.failure {
            return Err(failure);
        }
        check(code, self.handle())?;
        Ok(QuenchReport {
            raw,
            quenched,
            hbond_changes,
            ring_changes,
            label_changes,
        })
    }
}
