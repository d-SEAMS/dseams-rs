/* Copyright (c) d-SEAMS developers */
//! Trajectories: unwrapped paths, mean-squared displacement and the decay of
//! molecular directions.

use std::fmt;
use std::ops::Range;
use std::ptr::{NonNull, null, null_mut};

use crate::points::{optional, point_count};
use crate::{Error, Points, check, ffi};

/// The bounds that the C API takes for a fit: two zeros select its own window.
fn bounds(window: Option<Range<f64>>) -> (f64, f64) {
    window.map_or((0.0, 0.0), |w| (w.start, w.end))
}

/// A value, unless the engine marks it as undefined.
fn defined(value: f64) -> Option<f64> {
    (!value.is_nan()).then_some(value)
}

fn owned<T>(ptr: *mut T, what: &str) -> Result<NonNull<T>, Error> {
    NonNull::new(ptr)
        .ok_or_else(|| Error::from_status(ffi::SEAMS_ERR_INTERNAL, format!("{what} is null")))
}

/// Settings of an [`MsdAccumulator`].
///
/// ```
/// let options = seams::MsdOptions { dt: 0.5, ..Default::default() };
/// assert_eq!(options.axis, [0.0, 0.0, 1.0]);
/// assert_eq!(options.origin_stride, 1);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MsdOptions {
    /// Longest lag in frames. Zero keeps every lag.
    pub max_lag: usize,
    /// Frames from one time origin to the next, at least one.
    pub origin_stride: usize,
    /// Time from one frame to the next, in a unit of your choice.
    pub dt: f64,
    /// Direction of the axial part. It need not have length one.
    pub axis: [f64; 3],
}

impl Default for MsdOptions {
    fn default() -> Self {
        Self {
            max_lag: 0,
            origin_stride: 1,
            dt: 1.0,
            axis: [0.0, 0.0, 1.0],
        }
    }
}

/// Mean-squared displacement against lag time.
#[derive(Debug, Clone, PartialEq)]
pub struct MsdCurve {
    /// Lag times in the unit of [`MsdOptions::dt`].
    pub lag_time: Vec<f64>,
    /// Displacement in three dimensions, square angstroms.
    pub total: Vec<f64>,
    /// Displacement along [`MsdOptions::axis`], square angstroms.
    pub axial: Vec<f64>,
    /// Displacement across [`MsdOptions::axis`], square angstroms.
    pub lateral: Vec<f64>,
    /// Time origins that each lag averages.
    pub n_origins: Vec<usize>,
}

/// Diffusion coefficients from a straight line through the displacement.
///
/// The slopes stand for 6 D t in three dimensions, 2 D t along the axis and
/// 4 D t across it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MsdFit {
    /// Diffusion coefficient in three dimensions, square angstroms per time.
    pub total: f64,
    /// Diffusion coefficient along the axis.
    pub axial: f64,
    /// Diffusion coefficient across the axis.
    pub lateral: f64,
    /// Exponent of the power law through the same window. `None` when fewer
    /// than two lags of the window have a displacement to take a logarithm of.
    pub exponent: Option<f64>,
}

/// Mean-squared displacement of a trajectory that is pushed frame by frame.
///
/// ```
/// use seams::{MsdAccumulator, MsdOptions};
/// // Two atoms that move by one angstrom along x in every frame.
/// let mut msd = MsdAccumulator::new(2, &MsdOptions::default())?;
/// for step in 0..5 {
///     let x = f64::from(step);
///     msd.push(&[[x, 0.0, 0.0], [x, 3.0, 0.0]], None)?;
/// }
/// let curve = msd.curve()?;
/// assert_eq!(curve.total[..3], [0.0, 1.0, 4.0]);
/// assert_eq!(curve.axial[2], 0.0);
/// assert_eq!(curve.n_origins[0], 5);
/// # Ok::<(), seams::Error>(())
/// ```
pub struct MsdAccumulator {
    ptr: NonNull<ffi::seams_msd>,
}

// The handle owns its state and can move between threads, but not be shared.
unsafe impl Send for MsdAccumulator {}

impl Drop for MsdAccumulator {
    fn drop(&mut self) {
        unsafe { ffi::seams_msd_destroy(self.ptr.as_ptr()) };
    }
}

impl fmt::Debug for MsdAccumulator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MsdAccumulator").finish_non_exhaustive()
    }
}

impl MsdAccumulator {
    /// An accumulator for frames of `n` particles.
    pub fn new(n: usize, options: &MsdOptions) -> Result<Self, Error> {
        let mut raw = null_mut();
        check(
            unsafe {
                ffi::seams_msd_create(
                    n,
                    options.max_lag,
                    options.origin_stride,
                    options.dt,
                    options.axis.as_ptr(),
                    &mut raw,
                )
            },
            null(),
        )?;
        Ok(Self {
            ptr: owned(raw, "the displacement accumulator")?,
        })
    }

    /// Add the next frame.
    ///
    /// With a cell, `ox, oy, oz, lx, ly, lz, xy, xz, yz`, the positions may be
    /// wrapped: each step is the nearest image of the one before. Without a
    /// cell they have to be unwrapped already.
    ///
    /// ```
    /// use seams::{MsdAccumulator, MsdOptions};
    /// let cell = [0.0, 0.0, 0.0, 10.0, 10.0, 10.0, 0.0, 0.0, 0.0];
    /// let mut msd = MsdAccumulator::new(1, &MsdOptions::default())?;
    /// msd.push(&[[9.5, 0.0, 0.0]], Some(&cell))?;
    /// msd.push(&[[0.5, 0.0, 0.0]], Some(&cell))?;
    /// assert_eq!(msd.curve()?.total, [0.0, 1.0]);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn push(
        &mut self,
        xyz: &(impl Points + ?Sized),
        cell: Option<&[f64; 9]>,
    ) -> Result<(), Error> {
        let flat = xyz.flat();
        let n = point_count(flat)?;
        let (cell, cell_len) = optional(cell.map(<[f64; 9]>::as_slice));
        let ptr = self.ptr.as_ptr();
        check(
            unsafe { ffi::seams_msd_push(ptr, flat.as_ptr(), n, cell, cell_len) },
            ptr.cast(),
        )
    }

    /// The curves of the frames so far.
    pub fn curve(&self) -> Result<MsdCurve, Error> {
        let ptr = self.ptr.as_ptr();
        let mut n = 0;
        check(
            unsafe {
                ffi::seams_msd_curve(
                    ptr,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    0,
                    &mut n,
                )
            },
            ptr.cast(),
        )?;
        let mut curve = MsdCurve {
            lag_time: vec![0.0; n],
            total: vec![0.0; n],
            axial: vec![0.0; n],
            lateral: vec![0.0; n],
            n_origins: vec![0; n],
        };
        if n > 0 {
            check(
                unsafe {
                    ffi::seams_msd_curve(
                        ptr,
                        curve.lag_time.as_mut_ptr(),
                        curve.total.as_mut_ptr(),
                        curve.axial.as_mut_ptr(),
                        curve.lateral.as_mut_ptr(),
                        curve.n_origins.as_mut_ptr(),
                        n,
                        &mut n,
                    )
                },
                ptr.cast(),
            )?;
        }
        Ok(curve)
    }

    /// Diffusion coefficients from the lags in `window`.
    ///
    /// Without a window the fit takes the lags from a tenth to a half of the
    /// longest one.
    ///
    /// ```
    /// use seams::{MsdAccumulator, MsdOptions};
    /// let mut msd = MsdAccumulator::new(1, &MsdOptions::default())?;
    /// for step in 0..11 {
    ///     msd.push(&[[f64::from(step), 0.0, 0.0]], None)?;
    /// }
    /// let fit = msd.fit(Some(1.0..6.0))?;
    /// // Steady motion: the displacement grows with the square of the time.
    /// assert!((fit.exponent.expect("the atom moves") - 2.0).abs() < 1e-12);
    /// assert_eq!(fit.axial, 0.0);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn fit(&self, window: Option<Range<f64>>) -> Result<MsdFit, Error> {
        let ptr = self.ptr.as_ptr();
        let (start, end) = bounds(window);
        let (mut total, mut axial, mut lateral, mut exponent) = (0.0, 0.0, 0.0, 0.0);
        check(
            unsafe {
                ffi::seams_msd_fit(
                    ptr,
                    start,
                    end,
                    &mut total,
                    &mut axial,
                    &mut lateral,
                    &mut exponent,
                )
            },
            ptr.cast(),
        )?;
        Ok(MsdFit {
            total,
            axial,
            lateral,
            exponent: defined(exponent),
        })
    }
}

/// Settings of a [`ReorientationAccumulator`].
///
/// ```
/// assert_eq!(seams::ReorientationOptions::default().dt, 1.0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReorientationOptions {
    /// Longest lag in frames. Zero keeps every lag.
    pub max_lag: usize,
    /// Frames from one time origin to the next, at least one.
    pub origin_stride: usize,
    /// Time from one frame to the next, in a unit of your choice.
    pub dt: f64,
}

impl Default for ReorientationOptions {
    fn default() -> Self {
        Self {
            max_lag: 0,
            origin_stride: 1,
            dt: 1.0,
        }
    }
}

/// Correlation of molecular directions against lag time.
#[derive(Debug, Clone, PartialEq)]
pub struct ReorientationCurve {
    /// Lag times in the unit of [`ReorientationOptions::dt`].
    pub lag_time: Vec<f64>,
    /// Mean cosine of the angle that a direction turned by.
    pub c1: Vec<f64>,
    /// Mean second Legendre polynomial of that cosine.
    pub c2: Vec<f64>,
    /// Time origins that each lag averages.
    pub n_origins: Vec<usize>,
}

/// Reorientation times.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReorientationFit {
    /// Integral of the first correlation, up to where it first reaches zero.
    pub c1_integral: f64,
    /// Decay time of one exponential through the first correlation, `None`
    /// when it does not decay.
    pub c1_exponential: Option<f64>,
    /// Integral of the second correlation, up to where it first reaches zero.
    pub c2_integral: f64,
    /// Decay time of one exponential through the second correlation, `None`
    /// when it does not decay.
    pub c2_exponential: Option<f64>,
}

/// Decay of molecular directions in a trajectory that is pushed frame by
/// frame.
///
/// [`System::water_vectors`](crate::System::water_vectors) and
/// [`System::molecule_dipoles`](crate::System::molecule_dipoles) give
/// directions to push.
///
/// ```
/// use seams::{ReorientationAccumulator, ReorientationOptions};
/// let mut turn = ReorientationAccumulator::new(1, &ReorientationOptions::default())?;
/// turn.push(&[[2.0, 0.0, 0.0]])?;
/// turn.push(&[[0.0, 1.0, 0.0]])?;
/// let curve = turn.curve()?;
/// assert_eq!(curve.c1, [1.0, 0.0]);
/// assert_eq!(curve.c2, [1.0, -0.5]);
/// # Ok::<(), seams::Error>(())
/// ```
pub struct ReorientationAccumulator {
    ptr: NonNull<ffi::seams_reorient>,
}

// The handle owns its state and can move between threads, but not be shared.
unsafe impl Send for ReorientationAccumulator {}

impl Drop for ReorientationAccumulator {
    fn drop(&mut self) {
        unsafe { ffi::seams_reorient_destroy(self.ptr.as_ptr()) };
    }
}

impl fmt::Debug for ReorientationAccumulator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReorientationAccumulator")
            .finish_non_exhaustive()
    }
}

impl ReorientationAccumulator {
    /// An accumulator for frames of `n` directions.
    pub fn new(n: usize, options: &ReorientationOptions) -> Result<Self, Error> {
        let mut raw = null_mut();
        check(
            unsafe {
                ffi::seams_reorient_create(
                    n,
                    options.max_lag,
                    options.origin_stride,
                    options.dt,
                    &mut raw,
                )
            },
            null(),
        )?;
        Ok(Self {
            ptr: owned(raw, "the reorientation accumulator")?,
        })
    }

    /// Add the directions of the next frame.
    ///
    /// Each one is brought to length one. A vector of length zero takes no
    /// part in the averages.
    pub fn push(&mut self, vectors: &(impl Points + ?Sized)) -> Result<(), Error> {
        let flat = vectors.flat();
        let n = point_count(flat)?;
        let ptr = self.ptr.as_ptr();
        check(
            unsafe { ffi::seams_reorient_push(ptr, flat.as_ptr(), n) },
            ptr.cast(),
        )
    }

    /// The curves of the frames so far.
    pub fn curve(&self) -> Result<ReorientationCurve, Error> {
        let ptr = self.ptr.as_ptr();
        let mut n = 0;
        check(
            unsafe {
                ffi::seams_reorient_curve(
                    ptr,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    0,
                    &mut n,
                )
            },
            ptr.cast(),
        )?;
        let mut curve = ReorientationCurve {
            lag_time: vec![0.0; n],
            c1: vec![0.0; n],
            c2: vec![0.0; n],
            n_origins: vec![0; n],
        };
        if n > 0 {
            check(
                unsafe {
                    ffi::seams_reorient_curve(
                        ptr,
                        curve.lag_time.as_mut_ptr(),
                        curve.c1.as_mut_ptr(),
                        curve.c2.as_mut_ptr(),
                        curve.n_origins.as_mut_ptr(),
                        n,
                        &mut n,
                    )
                },
                ptr.cast(),
            )?;
        }
        Ok(curve)
    }

    /// Reorientation times from the lags in `window`, or from all of them.
    ///
    /// ```
    /// use seams::{ReorientationAccumulator, ReorientationOptions};
    /// let mut turn = ReorientationAccumulator::new(1, &ReorientationOptions::default())?;
    /// for _ in 0..4 {
    ///     turn.push(&[[0.0, 0.0, 1.0]])?;
    /// }
    /// // A direction that never turns has no decay time.
    /// assert_eq!(turn.fit(None)?.c1_exponential, None);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn fit(&self, window: Option<Range<f64>>) -> Result<ReorientationFit, Error> {
        let ptr = self.ptr.as_ptr();
        let (start, end) = bounds(window);
        let (mut i1, mut e1, mut i2, mut e2) = (0.0, 0.0, 0.0, 0.0);
        check(
            unsafe { ffi::seams_reorient_fit(ptr, start, end, &mut i1, &mut e1, &mut i2, &mut e2) },
            ptr.cast(),
        )?;
        Ok(ReorientationFit {
            c1_integral: i1,
            c1_exponential: defined(e1),
            c2_integral: i2,
            c2_exponential: defined(e2),
        })
    }
}

/// Frames in `flat`, which holds `n` points for each of them.
fn frame_count(flat: &[f64], n: usize) -> Result<usize, Error> {
    let points = point_count(flat)?;
    if n == 0 || points == 0 || points % n != 0 {
        return Err(Error::argument(
            "the coordinates are not a whole number of frames",
        ));
    }
    Ok(points / n)
}

/// Unwrap a trajectory: every step becomes the nearest image of the one before.
///
/// `frames` holds the `n` atoms of the first frame, then of the second. Give
/// one cell, or one for each frame, as `ox, oy, oz, lx, ly, lz, xy, xz, yz`.
/// The result has the order of the input.
///
/// ```
/// let cell = [0.0, 0.0, 0.0, 10.0, 10.0, 10.0, 0.0, 0.0, 0.0];
/// let path = seams::unwrap_positions(&[[9.5, 1.0, 1.0], [0.5, 1.0, 1.0]], 1, &[cell])?;
/// assert_eq!(path, [[9.5, 1.0, 1.0], [10.5, 1.0, 1.0]]);
/// # Ok::<(), seams::Error>(())
/// ```
pub fn unwrap_positions(
    frames: &(impl Points + ?Sized),
    n: usize,
    cells: &[[f64; 9]],
) -> Result<Vec<[f64; 3]>, Error> {
    let flat = frames.flat();
    let n_frames = frame_count(flat, n)?;
    let mut out = vec![[0.0; 3]; flat.len() / 3];
    let target = out.as_flattened_mut();
    check(
        unsafe {
            ffi::seams_traj_unwrap_positions(
                flat.as_ptr(),
                n_frames,
                n,
                cells.as_flattened().as_ptr(),
                cells.len(),
                target.as_mut_ptr(),
                target.len(),
            )
        },
        null(),
    )?;
    Ok(out)
}

/// Centres of molecules along a trajectory, unwrapped.
#[derive(Debug, Clone, PartialEq)]
pub struct UnwrappedCentres {
    /// The molecule ids, one for each centre of a frame.
    pub molecules: Vec<i32>,
    /// The centres of the first frame, then of the second, in angstroms.
    pub centres: Vec<[f64; 3]>,
}

impl UnwrappedCentres {
    /// The centres frame by frame, each in the order of `molecules`.
    pub fn frames(&self) -> impl ExactSizeIterator<Item = &[[f64; 3]]> {
        self.centres.chunks_exact(self.molecules.len().max(1))
    }
}

/// Put molecules together and unwrap their centres along a trajectory.
///
/// `molecules` names the molecule of every atom of a frame. `masses` weights
/// the atoms, and `None` gives them equal weights. `frames` and `cells` are as
/// for [`unwrap_positions`].
///
/// ```
/// let cell = [0.0, 0.0, 0.0, 10.0, 10.0, 10.0, 0.0, 0.0, 0.0];
/// // One molecule of two atoms that crosses the boundary.
/// let frames = [[9.0, 0.0, 0.0], [9.5, 0.0, 0.0], [9.75, 0.0, 0.0], [0.25, 0.0, 0.0]];
/// let path = seams::unwrap_centres(&frames, &[3, 3], None, &[cell])?;
/// assert_eq!(path.molecules, [3]);
/// assert_eq!(path.centres, [[9.25, 0.0, 0.0], [10.0, 0.0, 0.0]]);
/// assert_eq!(path.frames().len(), 2);
/// # Ok::<(), seams::Error>(())
/// ```
pub fn unwrap_centres(
    frames: &(impl Points + ?Sized),
    molecules: &[i32],
    masses: Option<&[f64]>,
    cells: &[[f64; 9]],
) -> Result<UnwrappedCentres, Error> {
    let flat = frames.flat();
    let n = molecules.len();
    let n_frames = frame_count(flat, n)?;
    let (masses, masses_len) = optional(masses);
    let mut count = 0;
    let call = |ids: &mut [i32], centres: &mut [f64], count: &mut usize| {
        let (ids_ptr, centres_ptr) = if ids.is_empty() {
            (null_mut(), null_mut())
        } else {
            (ids.as_mut_ptr(), centres.as_mut_ptr())
        };
        check(
            unsafe {
                ffi::seams_traj_unwrap_centres(
                    flat.as_ptr(),
                    n_frames,
                    n,
                    cells.as_flattened().as_ptr(),
                    cells.len(),
                    molecules.as_ptr(),
                    n,
                    masses,
                    masses_len,
                    ids_ptr,
                    ids.len(),
                    centres_ptr,
                    centres.len(),
                    count,
                )
            },
            null(),
        )
    };
    call(&mut [], &mut [], &mut count)?;
    let mut ids = vec![0; count];
    let mut centres = vec![[0.0; 3]; count * n_frames];
    if count > 0 {
        call(&mut ids, centres.as_flattened_mut(), &mut count)?;
    }
    Ok(UnwrappedCentres {
        molecules: ids,
        centres,
    })
}
