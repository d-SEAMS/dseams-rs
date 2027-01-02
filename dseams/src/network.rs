/* Copyright (c) d-SEAMS developers */
//! Bonds and rings in more detail: single hydrogen bonds, chordless cycles,
//! ring labels and rings that wind through the cell.

use std::ffi::c_int;
use std::fmt;
use std::ptr::{NonNull, null_mut};

use crate::{
    Axis, BondOptions, Error, Neighbours, RingSymmetry, Rings, SignatureMatch, SignatureOptions,
    System, VoronoiCells, c_text, check, ffi,
};

/// One hydrogen bond, as zero-based places in the frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HbondEdge {
    /// The heavy atom that gives the hydrogen.
    pub donor: u32,
    /// The heavy atom that takes it.
    pub acceptor: u32,
    /// The hydrogen.
    pub hydrogen: u32,
    /// Distance from donor to acceptor, angstroms.
    pub distance: f64,
    /// Angle at the acceptor between the donor and the hydrogen, degrees.
    pub angle: f64,
}

/// Cycles of one size in which no bond joins two members that are not next to
/// each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChordlessCycles {
    size: usize,
    atoms: Vec<i32>,
    /// Number of cycles through each atom.
    pub per_atom: Vec<i32>,
}

impl ChordlessCycles {
    /// Number of cycles.
    #[must_use]
    pub fn len(&self) -> usize {
        self.atoms.len() / self.size
    }

    /// Whether the graph has no cycle of this size.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.atoms.is_empty()
    }

    /// The atoms of each cycle. A cycle starts at its lowest atom.
    pub fn iter(&self) -> std::slice::ChunksExact<'_, i32> {
        self.atoms.chunks_exact(self.size)
    }
}

impl<'a> IntoIterator for &'a ChordlessCycles {
    type Item = &'a [i32];
    type IntoIter = std::slice::ChunksExact<'a, i32>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// How each ring runs through the periodic cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RingWinding {
    /// Cells that the ring crosses along the axis, with the sign of its sense.
    pub winding: Vec<i32>,
    /// Whether the ring closes without crossing the cell along any axis.
    pub contractible: Vec<bool>,
}

/// Size and symmetry of each ring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RingLabels {
    /// Members of each ring.
    pub sizes: Vec<i32>,
    /// Where each ring lies: the face of a cage or a prism, or its size only.
    pub symmetry: Vec<RingSymmetry>,
}

/// The lengths that the face edges of a signature cage may have.
///
/// A census such as `"512"` uses them. The named cages `"hc"` and `"ddc"` are
/// found by their shape alone.
///
/// ```
/// assert_eq!(seams::EdgeWindow::default(), seams::EdgeWindow::Water);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum EdgeWindow {
    /// From 2.65 to 3.15, for water in angstroms.
    #[default]
    Water,
    /// Any length. The faces alone decide.
    Any,
    /// From the first length to the second, in the unit of the coordinates.
    Between(f64, f64),
}

impl fmt::Display for EdgeWindow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Water => Ok(()),
            Self::Any => f.write_str("none"),
            Self::Between(low, high) => write!(f, "{low},{high}"),
        }
    }
}

/// Area that the rings cover on each face of the cell, square angstroms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RingCoverage {
    /// On the plane of x and y.
    pub xy: f64,
    /// On the plane of x and z.
    pub xz: f64,
    /// On the plane of y and z.
    pub yz: f64,
}

impl Neighbours {
    /// Chordless cycles of `size` members, from 3 to 12.
    ///
    /// Every primitive ring is chordless. A chordless cycle can have a
    /// shortcut through an atom outside it and is then not primitive. The
    /// order of the cycles does not depend on the number of threads.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// let bonds = system.neighbours(&seams::NeighbourOptions { cutoff: 3.0, ..Default::default() })?;
    /// let squares = bonds.chordless_cycles(4)?;
    /// assert_eq!(squares.per_atom.len(), 8);
    /// assert!(squares.iter().all(|cycle| cycle.len() == 4));
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn chordless_cycles(&self, size: usize) -> Result<ChordlessCycles, Error> {
        let code = c_int::try_from(size).map_err(|_| Error::argument("the cycle is too long"))?;
        let atoms = self.degrees()?.len();
        let handle = self.ptr as *const _;
        let mut count = 0;
        let mut per_atom = vec![0; atoms];
        check(
            unsafe {
                ffi::seams_rings_chordless(
                    self.ptr,
                    code,
                    null_mut(),
                    0,
                    &mut count,
                    per_atom.as_mut_ptr(),
                    per_atom.len(),
                )
            },
            handle,
        )?;
        let mut cycles = vec![0; count * size];
        if count > 0 {
            check(
                unsafe {
                    ffi::seams_rings_chordless(
                        self.ptr,
                        code,
                        cycles.as_mut_ptr(),
                        cycles.len(),
                        &mut count,
                        null_mut(),
                        0,
                    )
                },
                handle,
            )?;
        }
        Ok(ChordlessCycles {
            size,
            atoms: cycles,
            per_atom,
        })
    }
}

impl Rings {
    /// Size and symmetry of every ring.
    ///
    /// ```
    /// let mut system = seams::System::new()?;
    /// let (xyz, edge) = seams::diamond8();
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// let rings = system.rings(&seams::RingOptions { cutoff: 3.0, ..Default::default() })?;
    /// let labels = rings.labels()?;
    /// assert_eq!(labels.sizes.len(), rings.iter().count());
    /// assert_eq!(labels.symmetry.len(), labels.sizes.len());
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn labels(&self) -> Result<RingLabels, Error> {
        let n = usize::try_from(self.size()).unwrap_or(0);
        let mut sizes = vec![0; n];
        let mut codes = vec![0; n];
        check(
            unsafe {
                ffi::seams_rings_labels_n(self.ptr, sizes.as_mut_ptr(), n, codes.as_mut_ptr(), n)
            },
            self.ptr as *const _,
        )?;
        let symmetry = codes
            .into_iter()
            .map(RingSymmetry::try_from)
            .collect::<Result<_, _>>()?;
        Ok(RingLabels { sizes, symmetry })
    }

    /// How every ring winds through the cell along `axis`.
    ///
    /// The winding sums the bonds in the order of [`Rings::vertices`]. A ring
    /// that leaves the cell on the far side of `axis` and comes back on the
    /// near side has one, and minus one in the other sense.
    ///
    /// ```
    /// let mut system = seams::System::new()?;
    /// let (xyz, edge) = seams::diamond8();
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// let rings = system.rings(&seams::RingOptions { cutoff: 3.0, ..Default::default() })?;
    /// let turns = rings.winding(seams::Axis::Z)?;
    /// assert_eq!(turns.winding.len(), turns.contractible.len());
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn winding(&self, axis: Axis) -> Result<RingWinding, Error> {
        let n = usize::try_from(self.size()).unwrap_or(0);
        let mut winding = vec![0; n];
        let mut closed = vec![0; n];
        check(
            unsafe {
                ffi::seams_rings_winding(
                    self.ptr,
                    axis as c_int,
                    winding.as_mut_ptr(),
                    n,
                    closed.as_mut_ptr(),
                    n,
                )
            },
            self.ptr as *const _,
        )?;
        Ok(RingWinding {
            winding,
            contractible: closed.into_iter().map(|code| code != 0).collect(),
        })
    }
}

impl System {
    /// Every hydrogen bond of the frame.
    ///
    /// The bonds are those that [`System::hbonds`] counts, ordered by donor,
    /// then acceptor, then hydrogen.
    ///
    /// ```
    /// let atoms = [[5.0, 5.0, 5.0], [7.8, 5.0, 5.0], [5.96, 5.0, 5.0], [4.7, 5.9, 5.0]];
    /// let cell = [0.0, 0.0, 0.0, 20.0, 20.0, 20.0, 0.0, 0.0, 0.0];
    /// let mut system = seams::System::new()?;
    /// system.set_atoms(&atoms, &cell, &[1, 1, 2, 2], &[])?;
    /// system.set_molecules(&[1, 2, 1, 1])?;
    /// let bonds = system.hbond_edges(&seams::BondOptions::default())?;
    /// assert_eq!(bonds.len(), 1);
    /// assert_eq!((bonds[0].donor, bonds[0].acceptor, bonds[0].hydrogen), (0, 1, 2));
    /// assert!((bonds[0].distance - 2.8).abs() < 1e-12);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn hbond_edges(&mut self, options: &BondOptions) -> Result<Vec<HbondEdge>, Error> {
        let fields = ffi::SEAMS_HBOND_EDGE_WITH_H | ffi::SEAMS_HBOND_EDGE_WITH_GEOMETRY;
        let call = |edges: *mut ffi::seams_hbond_edge, cap: usize, count: &mut usize| {
            check(
                unsafe {
                    ffi::seams_hbond_edges(
                        self.ptr,
                        options.cutoff,
                        options.oxygen,
                        options.hydrogen,
                        options.distance,
                        options.angle,
                        fields,
                        edges,
                        cap,
                        count,
                    )
                },
                self.handle(),
            )
        };
        let mut count = 0;
        call(null_mut(), 0, &mut count)?;
        if count == 0 {
            return Ok(Vec::new());
        }
        let size = u32::try_from(std::mem::size_of::<ffi::seams_hbond_edge>()).unwrap_or(0);
        let mut raw: Vec<ffi::seams_hbond_edge> = (0..count)
            .map(|_| ffi::seams_hbond_edge {
                size,
                donor: 0,
                acceptor: 0,
                hydrogen: 0,
                d_DA: 0.0,
                angle: 0.0,
            })
            .collect();
        call(raw.as_mut_ptr(), raw.len(), &mut count)?;
        Ok(raw
            .iter()
            .take(count)
            .map(|edge| HbondEdge {
                donor: edge.donor,
                acceptor: edge.acceptor,
                hydrogen: edge.hydrogen,
                distance: edge.d_DA,
                angle: edge.angle,
            })
            .collect())
    }

    /// [`System::signature_cages`] with a window for the lengths of the face
    /// edges.
    ///
    /// ```
    /// use seams::{EdgeWindow, SignatureOptions};
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// let options = SignatureOptions { cutoff: 3.0, ..Default::default() };
    /// let found = system.signature_cages_within(&options, EdgeWindow::Any)?;
    /// assert_eq!(found.cages, 0);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn signature_cages_within(
        &mut self,
        options: &SignatureOptions,
        edges: EdgeWindow,
    ) -> Result<SignatureMatch, Error> {
        let spec = c_text(&options.spec)?;
        let window = c_text(&edges.to_string())?;
        let mut found = SignatureMatch::default();
        check(
            unsafe {
                ffi::seams_signature_cages_edge(
                    self.ptr,
                    options.cutoff,
                    options.species,
                    options.graph as c_int,
                    spec.as_ptr(),
                    window.as_ptr(),
                    &mut found.cages,
                    &mut found.atoms,
                )
            },
            self.handle(),
        )?;
        Ok(found)
    }

    /// Area that the primitive rings cover on each face of the cell.
    ///
    /// The rings have from 3 to `max_size` members, and `max_size` is at most
    /// six.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// let area = system.ring_coverage(3.0, 0, 6)?;
    /// assert!(area.xy >= 0.0);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn ring_coverage(
        &mut self,
        cutoff: f64,
        species: i32,
        max_size: i32,
    ) -> Result<RingCoverage, Error> {
        let mut area = RingCoverage {
            xy: 0.0,
            xz: 0.0,
            yz: 0.0,
        };
        check(
            unsafe {
                ffi::seams_coverage(
                    self.ptr,
                    cutoff,
                    species,
                    max_size,
                    &mut area.xy,
                    &mut area.xz,
                    &mut area.yz,
                )
            },
            self.handle(),
        )?;
        Ok(area)
    }

    /// Radical cells: a Voronoi tessellation in which every site has a radius.
    ///
    /// A point belongs to the site for which the squared distance less the
    /// squared radius is least, so a large site takes more room than a small
    /// neighbour. Equal radii give the cells of [`System::voronoi`]. A small
    /// site between large ones can have no cell, with volume zero and no face.
    /// `seed_radius` sets the reach of the first search and does not change
    /// the cells.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// let cells = system.voronoi_radical(&[1.2, 0.8, 1.2, 0.8, 1.2, 0.8, 1.2, 0.8], None)?;
    /// let view = cells.view()?;
    /// assert!(view.volumes[0] > view.volumes[1]);
    /// let total: f64 = view.volumes.iter().sum();
    /// assert!((total - edge.powi(3)).abs() < 1e-9);
    /// # Ok::<(), seams::Error>(())
    /// ```
    pub fn voronoi_radical(
        &mut self,
        radii: &[f64],
        seed_radius: Option<f64>,
    ) -> Result<VoronoiCells, Error> {
        let mut out = null_mut();
        check(
            unsafe {
                ffi::seams_voronoi_find_radical(
                    self.ptr,
                    radii.as_ptr(),
                    radii.len(),
                    seed_radius.unwrap_or(0.0),
                    &mut out,
                )
            },
            self.handle(),
        )?;
        NonNull::new(out)
            .map(|ptr| VoronoiCells { ptr })
            .ok_or_else(|| {
                Error::from_status(ffi::SEAMS_ERR_INTERNAL, "the radical cells are null".into())
            })
    }
}
