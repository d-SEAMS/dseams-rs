/* Copyright (c) d-SEAMS developers */
//! Densities in cells and pores, and guests in a framework.

use std::ffi::c_int;
use std::ptr::{null, null_mut};

use crate::points::optional;
use crate::{Axis, Error, System, check, ffi};

/// A line through the cell, for a density along it or a pore around it.
///
/// ```
/// assert_eq!(seams::Line::default(), seams::Line::Edge(seams::Axis::Z));
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Line {
    /// An edge of the cell.
    Edge(Axis),
    /// A direction as x, y and z. It need not have length one.
    Direction([f64; 3]),
}

impl Default for Line {
    fn default() -> Self {
        Self::Edge(Axis::Z)
    }
}

impl Line {
    fn parts(&self) -> (c_int, *const f64, usize) {
        match self {
            Self::Edge(axis) => (*axis as c_int, null(), 0),
            Self::Direction(d) => (0, d.as_ptr(), d.len()),
        }
    }
}

/// Settings of [`System::density_profile`].
///
/// ```
/// assert_eq!(seams::DensityProfileOptions::default().bins, 100);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DensityProfileOptions<'a> {
    /// Species to count. Zero counts every atom.
    pub species: i32,
    /// Number of bins.
    pub bins: i32,
    /// The direction of the profile.
    pub line: Line,
    /// Fractional coordinate at which the first bin starts.
    pub origin: f64,
    /// One mass for each atom of the frame. `None` gives every atom mass one.
    pub masses: Option<&'a [f64]>,
}

impl Default for DensityProfileOptions<'_> {
    fn default() -> Self {
        Self {
            species: 0,
            bins: 100,
            line: Line::default(),
            origin: 0.0,
            masses: None,
        }
    }
}

/// Where the axis of a pore runs.
///
/// ```
/// assert_eq!(seams::PoreAxis::default(), seams::PoreAxis::Longest);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum PoreAxis {
    /// Along the longest edge of the cell.
    #[default]
    Longest,
    /// Along this edge of the cell.
    Edge(Axis),
    /// Along a direction that is parallel to an edge of the cell.
    Direction([f64; 3]),
}

impl PoreAxis {
    fn parts(&self) -> (c_int, *const f64, usize) {
        match self {
            Self::Longest => (-1, null(), 0),
            Self::Edge(axis) => (*axis as c_int, null(), 0),
            Self::Direction(d) => (-1, d.as_ptr(), d.len()),
        }
    }
}

/// How to place a pore in the cell.
///
/// ```
/// assert!(seams::PoreOptions::default().centre.is_none());
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PoreOptions {
    /// Direction of the pore.
    pub axis: PoreAxis,
    /// Fractional coordinates of a point on the axis. `None` takes the
    /// periodic centroid of the framework.
    pub centre: Option<[f64; 3]>,
    /// Species of the framework for that centroid. Zero takes every atom.
    pub framework: i32,
}

impl PoreOptions {
    fn centre_parts(&self) -> (*const f64, usize) {
        optional(self.centre.as_ref().map(<[f64; 3]>::as_slice))
    }
}

/// Axis and centre of a pore.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoreFrame {
    /// Direction of the axis, of length one.
    pub axis: [f64; 3],
    /// A point on the axis, angstroms.
    pub centre: [f64; 3],
    /// The same point in fractional coordinates.
    pub fractional_centre: [f64; 3],
    /// The edge of the cell that the axis follows.
    pub edge: Axis,
}

/// Settings of [`System::pore_profiles`].
///
/// ```
/// let options = seams::PoreProfileOptions { radial_bins: 20, ..Default::default() };
/// assert!(options.r_max.is_none());
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoreProfileOptions<'a> {
    /// The pore.
    pub pore: PoreOptions,
    /// Species to count. Zero counts every atom.
    pub species: i32,
    /// Number of bins from the axis outwards.
    pub radial_bins: i32,
    /// Number of bins around the axis.
    pub azimuthal_bins: i32,
    /// Number of bins along the axis.
    pub axial_bins: i32,
    /// Outer radius in angstroms. `None` covers the whole face of the cell.
    pub r_max: Option<f64>,
    /// Fractional coordinate at which the first axial bin starts.
    pub origin: f64,
    /// One mass for each atom of the frame. `None` gives every atom mass one.
    pub masses: Option<&'a [f64]>,
}

impl Default for PoreProfileOptions<'_> {
    fn default() -> Self {
        Self {
            pore: PoreOptions::default(),
            species: 0,
            radial_bins: 50,
            azimuthal_bins: 36,
            axial_bins: 50,
            r_max: None,
            origin: 0.0,
            masses: None,
        }
    }
}

/// Density in the bins of one coordinate.
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// Middle of each bin.
    pub coordinate: Vec<f64>,
    /// Atoms per cubic angstrom.
    pub number: Vec<f64>,
    /// Mass per cubic angstrom, in the unit of the masses. Atomic mass units
    /// times 1.66054 are grams per cubic centimetre.
    pub mass: Vec<f64>,
    /// Volume of each bin, cubic angstroms.
    pub volume: Vec<f64>,
}

impl Profile {
    fn zeros(n: usize) -> Self {
        Self {
            coordinate: vec![0.0; n],
            number: vec![0.0; n],
            mass: vec![0.0; n],
            volume: vec![0.0; n],
        }
    }

    /// The four columns, each as long as the profile.
    fn columns(&mut self) -> [*mut f64; 4] {
        [
            self.coordinate.as_mut_ptr(),
            self.number.as_mut_ptr(),
            self.mass.as_mut_ptr(),
            self.volume.as_mut_ptr(),
        ]
    }
}

/// Densities around and along a pore.
#[derive(Debug, Clone, PartialEq)]
pub struct PoreProfiles {
    /// Against the distance from the axis, in angstroms.
    pub radial: Profile,
    /// Against the angle about the axis, from minus pi to pi.
    pub azimuthal: Profile,
    /// Against the fractional coordinate along the axis.
    pub axial: Profile,
}

/// Settings of [`System::host_guest`].
///
/// ```
/// assert_eq!(seams::HostGuestOptions::default().framework, 0);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HostGuestOptions {
    /// Species of the guests, positive.
    pub guest: i32,
    /// Species of the framework. Zero takes every species but the guest's.
    pub framework: i32,
    /// Distance up to which a framework atom is a contact, angstroms.
    pub cutoff: f64,
}

impl Default for HostGuestOptions {
    fn default() -> Self {
        Self {
            guest: 1,
            framework: 0,
            cutoff: 5.0,
        }
    }
}

/// The framework atom next to a guest.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NearestSite {
    /// Place of the framework atom in the frame, from zero.
    pub atom: i32,
    /// Species of that atom.
    pub species: i32,
    /// Distance in angstroms to its nearest image.
    pub distance: f64,
}

/// Every guest with its surroundings.
#[derive(Debug, Clone, PartialEq)]
pub struct HostGuest {
    /// Places of the guests in the frame, from zero.
    pub guests: Vec<i32>,
    /// The framework atom next to each guest, or `None` in a frame without a
    /// framework.
    pub nearest: Vec<Option<NearestSite>>,
    /// Species of the framework, in rising order.
    pub species: Vec<i32>,
    contacts: Vec<i32>,
}

impl HostGuest {
    /// Contacts of one guest with each species of [`HostGuest::species`].
    #[must_use]
    pub fn contacts(&self, guest: usize) -> Option<&[i32]> {
        let width = self.species.len();
        (guest < self.guests.len()).then(|| &self.contacts[guest * width..(guest + 1) * width])
    }
}

impl System {
    /// Number and mass density along an edge of the cell or a direction.
    ///
    /// The coordinate is fractional, from zero to one. The bins are parts of
    /// the cell, so they follow a cell that changes its size.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// let profile = system.density_profile(&seams::DensityProfileOptions {
    ///     bins: 4,
    ///     ..Default::default()
    /// })?;
    /// let atoms: f64 = profile.number.iter().zip(&profile.volume).map(|(rho, v)| rho * v).sum();
    /// assert!((atoms - 8.0).abs() < 1e-9);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn density_profile(
        &mut self,
        options: &DensityProfileOptions<'_>,
    ) -> Result<Profile, Error> {
        let (axis, direction, direction_len) = options.line.parts();
        let (masses, masses_len) = optional(options.masses);
        // Each of the four columns has `cap` numbers.
        let call = |columns: [*mut f64; 4], cap: usize, n: &mut usize| {
            check(
                unsafe {
                    ffi::seams_density_fractional(
                        self.ptr,
                        options.species,
                        options.bins,
                        axis,
                        direction,
                        direction_len,
                        options.origin,
                        masses,
                        masses_len,
                        columns[0],
                        columns[1],
                        columns[2],
                        columns[3],
                        cap,
                        n,
                    )
                },
                self.handle(),
            )
        };
        let mut n = 0;
        call([null_mut(); 4], 0, &mut n)?;
        let mut profile = Profile::zeros(n);
        call(profile.columns(), n, &mut n)?;
        Ok(profile)
    }

    /// Axis and centre of a pore.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, 2.0 * edge)?;
    /// let pore = system.pore_frame(&seams::PoreOptions::default())?;
    /// assert_eq!(pore.edge, seams::Axis::Z);
    /// assert_eq!(pore.axis, [0.0, 0.0, 1.0]);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn pore_frame(&mut self, options: &PoreOptions) -> Result<PoreFrame, Error> {
        let (axis, direction, direction_len) = options.axis.parts();
        let (centre, centre_len) = options.centre_parts();
        let mut pore = PoreFrame {
            axis: [0.0; 3],
            centre: [0.0; 3],
            fractional_centre: [0.0; 3],
            edge: Axis::Z,
        };
        let mut edge = 0;
        check(
            unsafe {
                ffi::seams_pore_frame(
                    self.ptr,
                    options.framework,
                    axis,
                    direction,
                    direction_len,
                    centre,
                    centre_len,
                    pore.axis.as_mut_ptr(),
                    pore.centre.as_mut_ptr(),
                    pore.fractional_centre.as_mut_ptr(),
                    &mut edge,
                )
            },
            self.handle(),
        )?;
        pore.edge = match edge {
            0 => Axis::X,
            1 => Axis::Y,
            _ => Axis::Z,
        };
        Ok(pore)
    }

    /// Density against the distance from a pore axis, the angle about it and
    /// the place along it.
    ///
    /// The volume of a bin is the part of it that lies inside the cell, so the
    /// density stays right where a ring passes the walls.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// let found = system.pore_profiles(&seams::PoreProfileOptions {
    ///     radial_bins: 5,
    ///     azimuthal_bins: 4,
    ///     axial_bins: 2,
    ///     ..Default::default()
    /// })?;
    /// let room: f64 = found.radial.volume.iter().sum();
    /// assert!((room - edge.powi(3)).abs() < 1e-6);
    /// assert_eq!(found.azimuthal.coordinate.len(), 4);
    /// assert_eq!(found.axial.number.len(), 2);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn pore_profiles(
        &mut self,
        options: &PoreProfileOptions<'_>,
    ) -> Result<PoreProfiles, Error> {
        let (axis, direction, direction_len) = options.pore.axis.parts();
        let (centre, centre_len) = options.pore.centre_parts();
        let (masses, masses_len) = optional(options.masses);
        let call = |columns: [[*mut f64; 4]; 3], n: &mut [usize; 3]| {
            let caps = *n;
            let [n_radial, n_azimuthal, n_axial] = n;
            check(
                unsafe {
                    ffi::seams_pore_profiles(
                        self.ptr,
                        options.species,
                        options.radial_bins,
                        options.azimuthal_bins,
                        options.axial_bins,
                        options.r_max.unwrap_or(0.0),
                        axis,
                        direction,
                        direction_len,
                        centre,
                        centre_len,
                        options.pore.framework,
                        options.origin,
                        masses,
                        masses_len,
                        columns[0][0],
                        columns[0][1],
                        columns[0][2],
                        columns[0][3],
                        caps[0],
                        n_radial,
                        columns[1][0],
                        columns[1][1],
                        columns[1][2],
                        columns[1][3],
                        caps[1],
                        n_azimuthal,
                        columns[2][0],
                        columns[2][1],
                        columns[2][2],
                        columns[2][3],
                        caps[2],
                        n_axial,
                    )
                },
                self.handle(),
            )
        };
        let mut n = [0; 3];
        call([[null_mut(); 4]; 3], &mut n)?;
        let mut out = PoreProfiles {
            radial: Profile::zeros(n[0]),
            azimuthal: Profile::zeros(n[1]),
            axial: Profile::zeros(n[2]),
        };
        let columns = [
            out.radial.columns(),
            out.azimuthal.columns(),
            out.axial.columns(),
        ];
        call(columns, &mut n)?;
        Ok(out)
    }

    /// The framework atom next to every guest, and its contacts by species.
    ///
    /// ```
    /// let cell = [0.0, 0.0, 0.0, 20.0, 20.0, 20.0, 0.0, 0.0, 0.0];
    /// let atoms = [[1.0, 1.0, 1.0], [3.0, 1.0, 1.0], [1.0, 19.0, 1.0]];
    /// let mut system = seams::System::new()?;
    /// system.set_atoms(&atoms, &cell, &[9, 4, 5], &[])?;
    /// let found = system.host_guest(&seams::HostGuestOptions {
    ///     guest: 9,
    ///     cutoff: 2.5,
    ///     ..Default::default()
    /// })?;
    /// assert_eq!(found.guests, [0]);
    /// assert_eq!(found.species, [4, 5]);
    /// assert_eq!(found.contacts(0), Some(&[1, 1][..]));
    /// assert_eq!(found.nearest[0].map(|site| site.distance), Some(2.0));
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn host_guest(&mut self, options: &HostGuestOptions) -> Result<HostGuest, Error> {
        let mut n_guest = 0;
        let mut n_types = 0;
        check(
            unsafe {
                ffi::seams_host_guest(
                    self.ptr,
                    options.guest,
                    options.framework,
                    options.cutoff,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    0,
                    &mut n_guest,
                    null_mut(),
                    0,
                    &mut n_types,
                    null_mut(),
                    0,
                )
            },
            self.handle(),
        )?;
        let mut guests = vec![0; n_guest];
        let mut atom = vec![0; n_guest];
        let mut kind = vec![0; n_guest];
        let mut distance = vec![0.0; n_guest];
        let mut species = vec![0; n_types];
        let mut contacts = vec![0; n_guest * n_types];
        check(
            unsafe {
                ffi::seams_host_guest(
                    self.ptr,
                    options.guest,
                    options.framework,
                    options.cutoff,
                    guests.as_mut_ptr(),
                    atom.as_mut_ptr(),
                    kind.as_mut_ptr(),
                    distance.as_mut_ptr(),
                    n_guest,
                    &mut n_guest,
                    species.as_mut_ptr(),
                    n_types,
                    &mut n_types,
                    contacts.as_mut_ptr(),
                    contacts.len(),
                )
            },
            self.handle(),
        )?;
        let nearest = atom
            .into_iter()
            .zip(kind)
            .zip(distance)
            .map(|((atom, species), distance)| {
                (atom >= 0).then_some(NearestSite {
                    atom,
                    species,
                    distance,
                })
            })
            .collect();
        Ok(HostGuest {
            guests,
            nearest,
            species,
            contacts,
        })
    }
}
