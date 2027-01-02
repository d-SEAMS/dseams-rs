/* Copyright (c) d-SEAMS developers */
//! Coordinates and vectors in the two shapes that Rust programs keep them in.

use crate::Error;

/// Three numbers for each atom, molecule or vector.
///
/// Calls that take coordinates accept a flat `[f64]` in x, y, z order and
/// `[[f64; 3]]`, as a slice, an array or a `Vec`. Implement the trait for a
/// type of your own that stores its points without gaps.
///
/// ```
/// use seams::Points;
/// let rows = vec![[0.0, 0.5, 1.0], [1.5, 2.0, 2.5]];
/// assert_eq!(rows.flat(), [0.0, 0.5, 1.0, 1.5, 2.0, 2.5]);
///
/// let (_, edge) = seams::diamond8();
/// let mut system = seams::System::new()?;
/// system.set_ortho(&rows, edge, edge, edge)?;
/// assert_eq!(system.len(), 2);
/// # Ok::<(), seams::Error>(())
/// ```
pub trait Points {
    /// Every number in order: x, y and z of one point, then of the next.
    fn flat(&self) -> &[f64];
}

impl Points for [f64] {
    fn flat(&self) -> &[f64] {
        self
    }
}

impl Points for [[f64; 3]] {
    fn flat(&self) -> &[f64] {
        self.as_flattened()
    }
}

impl<const N: usize> Points for [f64; N] {
    fn flat(&self) -> &[f64] {
        self
    }
}

impl<const N: usize> Points for [[f64; 3]; N] {
    fn flat(&self) -> &[f64] {
        self.as_flattened()
    }
}

impl<T> Points for Vec<T>
where
    [T]: Points,
{
    fn flat(&self) -> &[f64] {
        self.as_slice().flat()
    }
}

impl<P: Points + ?Sized> Points for &P {
    fn flat(&self) -> &[f64] {
        (**self).flat()
    }
}

/// The number of points in `flat`, which has to hold three numbers for each.
pub(crate) fn point_count(flat: &[f64]) -> Result<usize, Error> {
    if flat.len() % 3 == 0 {
        Ok(flat.len() / 3)
    } else {
        Err(Error::argument("coordinates are not a multiple of 3"))
    }
}

/// The pointer that the C API takes for an optional array: null stands for none.
pub(crate) fn optional<T>(values: Option<&[T]>) -> (*const T, usize) {
    values.map_or((std::ptr::null(), 0), |v| (v.as_ptr(), v.len()))
}
