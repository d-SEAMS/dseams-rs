/* Copyright (c) d-SEAMS developers */
//! Conversions between the integers of the engine and the enumerations.

use std::fmt;

use crate::{
    CageLabel, Classification, Error, Label, RingSymmetry, SiteKind, label_name, ring_symmetry_name,
};

macro_rules! from_code {
    ($kind:ident, $what:literal, [$($name:ident),+ $(,)?]) => {
        impl $kind {
            /// Every value, in the order of the engine's integers.
            pub const ALL: &'static [Self] = &[$(Self::$name),+];
        }

        impl TryFrom<i32> for $kind {
            type Error = Error;

            fn try_from(code: i32) -> Result<Self, Error> {
                Self::ALL
                    .iter()
                    .copied()
                    .find(|kind| *kind as i32 == code)
                    .ok_or_else(|| Error::argument(format!("{code} is not a {}", $what)))
            }
        }

        impl From<$kind> for i32 {
            fn from(kind: $kind) -> Self {
                kind as i32
            }
        }
    };
}

from_code!(
    Label,
    "CHILL label",
    [
        Cubic,
        Hexagonal,
        Water,
        Interfacial,
        Clathrate,
        Interclathrate,
        Unclassified,
        Recubic,
        Rehex,
    ]
);

from_code!(
    RingSymmetry,
    "ring symmetry",
    [
        Unclassified,
        Ddc,
        HcBasal,
        HcPrismatic,
        BothBasal,
        BothPrismatic,
        Prism,
        DeformedPrism,
        MixedPrism,
        Pentagon,
        Hexagon,
        Other,
    ]
);

from_code!(CageLabel, "cage label", [Water, Hex, Cubic, Both]);

from_code!(
    SiteKind,
    "site kind",
    [
        Unspecified,
        Cation,
        Anion,
        Tail,
        DonorH,
        Acceptor,
        Polar,
        Apolar,
        WaterO,
        WaterH,
        Solvent,
    ]
);

/// The name that the engine prints for a label.
///
/// ```
/// assert_eq!(seams::Label::Hexagonal.to_string(), "hexagonal");
/// ```
impl fmt::Display for Label {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&label_name(*self))
    }
}

/// The name that the engine prints for a ring.
///
/// ```
/// assert_eq!(seams::RingSymmetry::Pentagon.to_string(), "pentagon");
/// ```
impl fmt::Display for RingSymmetry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(&ring_symmetry_name(*self))
    }
}

impl Classification {
    /// The label of one atom, or `None` past the last one.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// let ice = system.chill_plus(&seams::ChillOptions::default())?;
    /// assert_eq!(ice.label(0), Some(seams::Label::Cubic));
    /// assert_eq!(ice.label(8), None);
    /// # Ok::<(), seams::Error>(())
    /// ```
    #[must_use]
    pub fn label(&self, atom: usize) -> Option<Label> {
        self.labels
            .get(atom)
            .and_then(|code| Label::try_from(*code).ok())
    }

    /// The number of atoms with one label.
    ///
    /// ```
    /// let (xyz, edge) = seams::diamond8();
    /// let mut system = seams::System::new()?;
    /// system.set_ortho(&xyz, edge, edge, edge)?;
    /// let ice = system.chill_plus(&seams::ChillOptions::default())?;
    /// assert_eq!(ice.count(seams::Label::Cubic), 8);
    /// assert_eq!(ice.count(seams::Label::Water), 0);
    /// # Ok::<(), seams::Error>(())
    /// ```
    #[must_use]
    pub fn count(&self, label: Label) -> i32 {
        self.counts[label as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_code_comes_back_as_its_own_value() {
        for label in Label::ALL {
            assert_eq!(Label::try_from(i32::from(*label)), Ok(*label));
        }
        for ring in RingSymmetry::ALL {
            assert_eq!(RingSymmetry::try_from(i32::from(*ring)), Ok(*ring));
        }
        for cage in CageLabel::ALL {
            assert_eq!(CageLabel::try_from(i32::from(*cage)), Ok(*cage));
        }
        for site in SiteKind::ALL {
            assert_eq!(SiteKind::try_from(i32::from(*site)), Ok(*site));
        }
    }

    #[test]
    fn an_unknown_code_is_an_error() {
        let err = Label::try_from(9).expect_err("nine labels end at eight");
        assert_eq!(err.message(), "9 is not a CHILL label");
        assert!(CageLabel::try_from(-1).is_err());
    }

    #[test]
    fn a_width_pads_the_name() {
        assert_eq!(format!("{:>12}", Label::Water), "       water");
    }
}
