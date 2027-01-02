/* Copyright (c) d-SEAMS developers */
//! Standard traits of the handles: how they print and how they iterate.

use std::fmt;
use std::iter::FusedIterator;

use crate::{
    Brine, Cages, Error, Fingerprint, HbondLifetimeAccumulator, NeighbourPair, NeighbourPairs,
    Neighbours, RingIter, Rings, System, VoronoiCells,
};

macro_rules! opaque {
    ($($handle:ident),+ $(,)?) => {
        $(
            impl fmt::Debug for $handle {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    f.debug_struct(stringify!($handle)).finish_non_exhaustive()
                }
            }
        )+
    };
}

opaque!(
    Brine,
    Cages,
    Fingerprint,
    HbondLifetimeAccumulator,
    VoronoiCells
);

/// Shows the number of atoms.
///
/// ```
/// let system = seams::System::new()?;
/// assert_eq!(format!("{system:?}"), "System { atoms: 0, .. }");
/// # Ok::<(), seams::Error>(())
/// ```
impl fmt::Debug for System {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("System")
            .field("atoms", &self.len())
            .finish_non_exhaustive()
    }
}

/// Shows the number of rings.
impl fmt::Debug for Rings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Rings")
            .field("rings", &self.size())
            .finish_non_exhaustive()
    }
}

/// Shows the number of atoms and of pairs.
impl fmt::Debug for Neighbours {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Neighbours")
            .field("atoms", &self.offsets.len().saturating_sub(1))
            .field("pairs", &self.pairs().count())
            .finish_non_exhaustive()
    }
}

/// ```
/// let (xyz, edge) = seams::diamond8();
/// let mut system = seams::System::new()?;
/// system.set_ortho(&xyz, edge, edge, edge)?;
/// let rings = system.rings(&seams::RingOptions::default())?;
/// for ring in &rings {
///     assert!(ring?.len() >= 3);
/// }
/// # Ok::<(), seams::Error>(())
/// ```
impl<'a> IntoIterator for &'a Rings {
    type Item = Result<Vec<i32>, Error>;
    type IntoIter = RingIter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl ExactSizeIterator for RingIter<'_> {}
impl FusedIterator for RingIter<'_> {}

/// ```
/// let (xyz, edge) = seams::diamond8();
/// let mut system = seams::System::new()?;
/// system.set_ortho(&xyz, edge, edge, edge)?;
/// let bonds = system.neighbours(&seams::NeighbourOptions::default())?;
/// for pair in &bonds {
///     assert_ne!(pair.atom, pair.neighbour);
/// }
/// # Ok::<(), seams::Error>(())
/// ```
impl<'a> IntoIterator for &'a Neighbours {
    type Item = NeighbourPair;
    type IntoIter = NeighbourPairs<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.pairs()
    }
}

impl FusedIterator for NeighbourPairs<'_> {}
