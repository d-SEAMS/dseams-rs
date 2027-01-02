/* Copyright (c) d-SEAMS developers */
//! Smooth collective variables with gradients, for biased simulations and
//! rare events.

use std::ffi::c_int;
use std::fmt;
use std::ptr::{NonNull, null, null_mut};

use crate::points::optional;
use crate::{CageLabel, Error, System, check, ffi};

/// A bond weight that falls smoothly from one to zero.
///
/// With `x = (r - d0) / r0` the weight is `(1 - x^n) / (1 - x^m)` past `d0`
/// and one before it. Between `d_on` and `d_max` a factor takes it to zero, so
/// that the weight and its first two derivatives vanish at `d_max`.
///
/// ```
/// let bond = seams::RationalSwitch::default();
/// assert_eq!(bond.value(2.75)?, 1.0);
/// assert_eq!(bond.value(bond.d_max)?, 0.0);
/// let (weight, slope) = bond.value_and_slope(3.4)?;
/// assert!(weight < 1.0 && slope < 0.0);
/// # Ok::<(), seams::Error>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RationalSwitch {
    /// Length over which the weight falls, angstroms.
    pub r0: f64,
    /// Distance up to which the weight is one, angstroms.
    pub d0: f64,
    /// Exponent of the numerator, from 1 to 4096.
    pub n: i32,
    /// Exponent of the denominator, larger than `n`. Zero stands for `2 n`.
    pub m: i32,
    /// Distance at which the last factor starts, angstroms.
    pub d_on: f64,
    /// Distance at which the weight reaches zero, angstroms.
    pub d_max: f64,
}

/// Bonds between the oxygens of water.
impl Default for RationalSwitch {
    fn default() -> Self {
        Self {
            r0: 0.5,
            d0: 3.0,
            n: 6,
            m: 12,
            d_on: 3.5,
            d_max: 4.0,
        }
    }
}

impl RationalSwitch {
    fn evaluate(&self, r: f64, slope: *mut f64) -> Result<f64, Error> {
        let mut value = 0.0;
        check(
            unsafe {
                ffi::seams_switch_rational(
                    r, self.r0, self.d0, self.n, self.m, self.d_on, self.d_max, &mut value, slope,
                )
            },
            null(),
        )?;
        Ok(value)
    }

    /// The weight at distance `r`, in angstroms.
    pub fn value(&self, r: f64) -> Result<f64, Error> {
        self.evaluate(r, null_mut())
    }

    /// The weight at distance `r` and its derivative, per angstrom.
    pub fn value_and_slope(&self, r: f64) -> Result<(f64, f64), Error> {
        let mut slope = 0.0;
        let value = self.evaluate(r, &mut slope)?;
        Ok((value, slope))
    }
}

/// The weight of an atom in a gyration variable.
///
/// ```
/// assert_eq!(seams::GyrationWeight::default(), seams::GyrationWeight::Uniform);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GyrationWeight {
    /// One for every selected atom.
    #[default]
    Uniform,
    /// How far the atom belongs to rings of this size. Zero takes every size.
    RingMembers(i32),
}

/// A collective variable of the selected atoms.
///
/// Ring sizes run from three to the largest size of the workspace. Zero takes
/// every size.
///
/// ```
/// use seams::{CollectiveVariable, GyrationWeight};
/// let size = CollectiveVariable::GyrationRadius2(GyrationWeight::Uniform);
/// assert_ne!(size, CollectiveVariable::RingCount(6));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CollectiveVariable {
    /// Number of rings of this size.
    RingCount(i32),
    /// Number of atoms on a ring of this size.
    RingAtoms(i32),
    /// Pairs of hexagons that face each other as in a hexagonal cage.
    HexagonPairs,
    /// Pairs of equal rings of this size that stack into a prism.
    PrismStacks(i32),
    /// Number of atoms with this cage label.
    CageAtoms(CageLabel),
    /// Hexagons around the waist of a double-diamond cage.
    EquatorHexagons,
    /// Squared radius of gyration, square angstroms.
    GyrationRadius2(GyrationWeight),
    /// Volume of the ellipsoid with the same gyration tensor, cubic angstroms.
    GyrationVolume(GyrationWeight),
    /// Sum of the pairwise products of the eigenvalues of that tensor. It
    /// stays smooth where the cluster is flat.
    GyrationE2(GyrationWeight),
    /// A state of [`CollectiveVariables::add_state`], by its index.
    State(usize),
}

impl CollectiveVariable {
    fn code(self) -> Result<(c_int, c_int), Error> {
        let weight = |weight: GyrationWeight| match weight {
            GyrationWeight::Uniform => -1,
            GyrationWeight::RingMembers(size) => size,
        };
        Ok(match self {
            Self::RingCount(size) => (ffi::SEAMS_CV_RING_COUNT, size),
            Self::RingAtoms(size) => (ffi::SEAMS_CV_RING_ATOMS, size),
            Self::HexagonPairs => (ffi::SEAMS_CV_HEX_BASAL_PAIRS, 0),
            Self::PrismStacks(size) => (ffi::SEAMS_CV_PRISM_STACKS, size),
            Self::CageAtoms(label) => (ffi::SEAMS_CV_CAGE_LABEL, label as c_int),
            Self::EquatorHexagons => (ffi::SEAMS_CV_EQUATOR_COUNT, 0),
            Self::GyrationRadius2(w) => (ffi::SEAMS_CV_GYRATION_RG2, weight(w)),
            Self::GyrationVolume(w) => (ffi::SEAMS_CV_GYRATION_VOLUME, weight(w)),
            Self::GyrationE2(w) => (ffi::SEAMS_CV_GYRATION_E2, weight(w)),
            Self::State(index) => (
                ffi::SEAMS_CV_STATE,
                c_int::try_from(index).map_err(|_| Error::argument("no state has this index"))?,
            ),
        })
    }
}

/// One condition of a state. A state is the product of its conditions.
///
/// ```
/// use seams::{Clause, CollectiveVariable};
/// // More than about twenty hexagons, give or take two.
/// let frozen = Clause::above(CollectiveVariable::RingCount(6), 20.0, 2.0);
/// assert_ne!(frozen, Clause::below(CollectiveVariable::RingCount(6), 20.0, 2.0));
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Clause {
    variable: CollectiveVariable,
    threshold: f64,
    width: f64,
    above: bool,
}

impl Clause {
    /// Rises from zero to one as the variable passes `threshold`, over about
    /// `width`.
    #[must_use]
    pub fn above(variable: CollectiveVariable, threshold: f64, width: f64) -> Self {
        Self {
            variable,
            threshold,
            width,
            above: true,
        }
    }

    /// Falls from one to zero as the variable passes `threshold`, over about
    /// `width`.
    #[must_use]
    pub fn below(variable: CollectiveVariable, threshold: f64, width: f64) -> Self {
        Self {
            above: false,
            ..Self::above(variable, threshold, width)
        }
    }

    /// The value of an earlier state.
    #[must_use]
    pub fn within(state: usize) -> Self {
        Self::above(CollectiveVariable::State(state), 0.0, 0.0)
    }

    /// One minus the value of an earlier state.
    #[must_use]
    pub fn outside(state: usize) -> Self {
        Self::below(CollectiveVariable::State(state), 0.0, 0.0)
    }
}

/// The atoms and the margin of [`CollectiveVariables::rebuild`].
///
/// ```
/// assert_eq!(seams::RebuildOptions::default().skin, 0.5);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RebuildOptions<'a> {
    /// Species to take. Zero takes every atom.
    pub species: i32,
    /// Places in the frame to take. `None` takes every atom of the species.
    pub atoms: Option<&'a [i32]>,
    /// Margin in angstroms. The lists stay right until an atom has moved by
    /// half of it.
    pub skin: f64,
}

impl Default for RebuildOptions<'_> {
    fn default() -> Self {
        Self {
            species: 0,
            atoms: None,
            skin: 0.5,
        }
    }
}

/// Sizes of the lists that [`CollectiveVariables::rebuild`] made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CvTopology {
    /// Listed bonds.
    pub bonds: usize,
    /// Candidate rings. Zero when the rings were summed and not stored.
    pub rings: usize,
    /// Candidate pairs of hexagons. Zero when the rings were not stored.
    pub hexagon_pairs: usize,
}

/// A value of each state, with its gradient.
#[derive(Debug, Clone, PartialEq)]
pub struct StateGradients {
    /// How far the frame lies in each state, from zero to one.
    pub values: Vec<f64>,
    gradients: Vec<[f64; 3]>,
    atoms: usize,
}

impl StateGradients {
    /// The derivative of one state by the coordinates of every atom, per
    /// angstrom.
    #[must_use]
    pub fn gradient(&self, state: usize) -> Option<&[[f64; 3]]> {
        (state < self.values.len())
            .then(|| &self.gradients[state * self.atoms..(state + 1) * self.atoms])
    }
}

/// Collective variables of one selection, kept from frame to frame.
///
/// Call [`rebuild`](Self::rebuild) for the first frame and whenever
/// [`needs_rebuild`](Self::needs_rebuild) says so. The values in between are
/// those of a fresh rebuild.
///
/// ```
/// use seams::{Clause, CollectiveVariable, CollectiveVariables, RationalSwitch, RebuildOptions};
/// // One hexagon with edges of 2.75 angstroms.
/// let hexagon: Vec<[f64; 3]> = (0..6)
///     .map(|i| {
///         let (sin, cos) = (f64::from(i) * std::f64::consts::FRAC_PI_3).sin_cos();
///         [15.0 + 2.75 * cos, 15.0 + 2.75 * sin, 15.0]
///     })
///     .collect();
/// let mut system = seams::System::new()?;
/// system.set_ortho(&hexagon, 30.0, 30.0, 30.0)?;
///
/// let mut cv = CollectiveVariables::new(&RationalSwitch::default(), 6)?;
/// let ringed = cv.add_state(&[Clause::above(CollectiveVariable::RingCount(6), 0.5, 0.1)])?;
/// cv.rebuild(&system, &RebuildOptions::default())?;
/// assert_eq!(cv.value(&system, CollectiveVariable::RingCount(6))?, 1.0);
/// assert!(cv.states(&system)?[ringed] > 0.99);
///
/// let (size, gradient) = cv.gradient(&system, CollectiveVariable::GyrationRadius2(Default::default()))?;
/// assert!((size - 2.75_f64.powi(2)).abs() < 1e-9);
/// assert_eq!(gradient.len(), 6);
/// # Ok::<(), seams::Error>(())
/// ```
pub struct CollectiveVariables {
    ptr: NonNull<ffi::seams_cv>,
    states: usize,
}

// The handle owns its state and can move between threads, but not be shared.
unsafe impl Send for CollectiveVariables {}

impl Drop for CollectiveVariables {
    fn drop(&mut self) {
        unsafe { ffi::seams_cv_destroy(self.ptr.as_ptr()) };
    }
}

impl fmt::Debug for CollectiveVariables {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CollectiveVariables")
            .field("states", &self.states)
            .finish_non_exhaustive()
    }
}

impl CollectiveVariables {
    /// A workspace for rings of up to `max_ring` members, from 3 to 10.
    pub fn new(bond: &RationalSwitch, max_ring: i32) -> Result<Self, Error> {
        let mut raw = null_mut();
        check(
            unsafe {
                ffi::seams_cv_create(
                    bond.r0, bond.d0, bond.n, bond.m, bond.d_on, bond.d_max, max_ring, &mut raw,
                )
            },
            null(),
        )?;
        let ptr = NonNull::new(raw).ok_or_else(|| {
            Error::from_status(ffi::SEAMS_ERR_INTERNAL, "the workspace is null".into())
        })?;
        Ok(Self { ptr, states: 0 })
    }

    /// Define a state as the product of `clauses` and return its index.
    ///
    /// States combine: [`Clause::within`] and [`Clause::outside`] read a state
    /// that exists already. "a or b" is "not (not a and not b)".
    ///
    /// ```
    /// use seams::{Clause, CollectiveVariable, CollectiveVariables, RationalSwitch};
    /// let mut cv = CollectiveVariables::new(&RationalSwitch::default(), 6)?;
    /// let hexagons = cv.add_state(&[Clause::above(CollectiveVariable::RingCount(6), 10.0, 1.0)])?;
    /// let pentagons = cv.add_state(&[Clause::above(CollectiveVariable::RingCount(5), 10.0, 1.0)])?;
    /// let neither = cv.add_state(&[Clause::outside(hexagons), Clause::outside(pentagons)])?;
    /// let either = cv.add_state(&[Clause::outside(neither)])?;
    /// assert_eq!(either, 3);
    /// assert!(cv.add_state(&[]).is_err());
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn add_state(&mut self, clauses: &[Clause]) -> Result<usize, Error> {
        if clauses.is_empty() {
            return Err(Error::argument("a state needs at least one clause"));
        }
        let codes = clauses
            .iter()
            .map(|clause| clause.variable.code())
            .collect::<Result<Vec<_>, _>>()?;
        let state = self.states;
        let index = c_int::try_from(state).map_err(|_| Error::argument("too many states"))?;
        for (clause, (kind, arg)) in clauses.iter().zip(codes) {
            check(
                unsafe {
                    ffi::seams_cv_state_clause(
                        self.ptr.as_ptr(),
                        index,
                        kind,
                        arg,
                        clause.threshold,
                        clause.width,
                        c_int::from(clause.above),
                    )
                },
                self.ptr.as_ptr() as *const _,
            )?;
            // The first clause opens the state, also when a later one fails.
            self.states = state + 1;
        }
        Ok(state)
    }

    /// Number of states.
    #[must_use]
    pub fn state_count(&self) -> usize {
        self.states
    }

    /// List the bonds and candidate rings of a frame.
    pub fn rebuild(&mut self, system: &System, options: &RebuildOptions<'_>) -> Result<(), Error> {
        if options.atoms.is_some_and(<[i32]>::is_empty) {
            return Err(Error::argument("the selection has no atom"));
        }
        let (atoms, n_atoms) = optional(options.atoms);
        check(
            unsafe {
                ffi::seams_cv_rebuild(
                    self.ptr.as_ptr(),
                    system.ptr,
                    options.species,
                    atoms,
                    n_atoms,
                    options.skin,
                )
            },
            self.ptr.as_ptr() as *const _,
        )
    }

    /// Whether the lists no longer fit a frame: an atom moved by more than
    /// half the skin, or the cell, a type or the number of atoms changed.
    ///
    /// ```
    /// use seams::{CollectiveVariables, RationalSwitch};
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&[[1.0, 1.0, 1.0]], 20.0, 20.0, 20.0)?;
    /// let cv = CollectiveVariables::new(&RationalSwitch::default(), 6)?;
    /// assert!(cv.needs_rebuild(&system)?);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn needs_rebuild(&self, system: &System) -> Result<bool, Error> {
        let mut stale = 0;
        check(
            unsafe { ffi::seams_cv_needs_rebuild(self.ptr.as_ptr(), system.ptr, &mut stale) },
            self.ptr.as_ptr() as *const _,
        )?;
        Ok(stale != 0)
    }

    /// Sizes of the lists.
    pub fn topology(&self) -> Result<CvTopology, Error> {
        let mut found = CvTopology::default();
        check(
            unsafe {
                ffi::seams_cv_topology(
                    self.ptr.as_ptr(),
                    &mut found.bonds,
                    &mut found.rings,
                    &mut found.hexagon_pairs,
                )
            },
            self.ptr.as_ptr() as *const _,
        )?;
        Ok(found)
    }

    fn evaluate(
        &mut self,
        system: &System,
        variable: CollectiveVariable,
        gradient: &mut [[f64; 3]],
    ) -> Result<f64, Error> {
        let (kind, arg) = variable.code()?;
        let flat = gradient.as_flattened_mut();
        let mut value = 0.0;
        check(
            unsafe {
                ffi::seams_cv_value(
                    self.ptr.as_ptr(),
                    system.ptr,
                    kind,
                    arg,
                    &mut value,
                    if flat.is_empty() {
                        null_mut()
                    } else {
                        flat.as_mut_ptr()
                    },
                    flat.len(),
                )
            },
            self.ptr.as_ptr() as *const _,
        )?;
        Ok(value)
    }

    /// The value of one variable.
    pub fn value(&mut self, system: &System, variable: CollectiveVariable) -> Result<f64, Error> {
        self.evaluate(system, variable, &mut [])
    }

    /// The value of one variable and its derivative by the coordinates of
    /// every atom of the frame.
    pub fn gradient(
        &mut self,
        system: &System,
        variable: CollectiveVariable,
    ) -> Result<(f64, Vec<[f64; 3]>), Error> {
        let mut gradient = vec![[0.0; 3]; system.len()];
        let value = self.evaluate(system, variable, &mut gradient)?;
        Ok((value, gradient))
    }

    fn evaluate_states(
        &mut self,
        system: &System,
        gradients: &mut [[f64; 3]],
    ) -> Result<Vec<f64>, Error> {
        let mut values = vec![0.0; self.states];
        let flat = gradients.as_flattened_mut();
        let mut n = 0;
        check(
            unsafe {
                ffi::seams_cv_states(
                    self.ptr.as_ptr(),
                    system.ptr,
                    values.as_mut_ptr(),
                    values.len(),
                    &mut n,
                    if flat.is_empty() {
                        null_mut()
                    } else {
                        flat.as_mut_ptr()
                    },
                    flat.len(),
                )
            },
            self.ptr.as_ptr() as *const _,
        )?;
        values.truncate(n);
        Ok(values)
    }

    /// How far the frame lies in each state, from zero to one.
    pub fn states(&mut self, system: &System) -> Result<Vec<f64>, Error> {
        self.evaluate_states(system, &mut [])
    }

    /// The states with their derivatives by the coordinates of every atom.
    ///
    /// ```
    /// use seams::{Clause, CollectiveVariable, CollectiveVariables, RationalSwitch, RebuildOptions};
    /// let triangle = [[5.0, 5.0, 5.0], [7.7, 5.0, 5.0], [6.3, 7.4, 5.0]];
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&triangle, 20.0, 20.0, 20.0)?;
    /// let mut cv = CollectiveVariables::new(&RationalSwitch::default(), 3)?;
    /// let small = cv.add_state(&[Clause::below(
    ///     CollectiveVariable::GyrationRadius2(Default::default()), 3.0, 0.5,
    /// )])?;
    /// cv.rebuild(&system, &RebuildOptions::default())?;
    /// let found = cv.state_gradients(&system)?;
    /// assert!(found.values[small] > 0.5);
    /// assert_eq!(found.gradient(small).map(<[_]>::len), Some(3));
    /// assert!(found.gradient(1).is_none());
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn state_gradients(&mut self, system: &System) -> Result<StateGradients, Error> {
        let atoms = system.len();
        let mut gradients = vec![[0.0; 3]; self.states * atoms];
        let values = self.evaluate_states(system, &mut gradients)?;
        Ok(StateGradients {
            values,
            gradients,
            atoms,
        })
    }
}
