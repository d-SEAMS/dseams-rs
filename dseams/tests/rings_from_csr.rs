/* Copyright (c) d-SEAMS developers */

use seams::{Rings, Status};

#[test]
fn symmetrizes_the_graph_and_keeps_primitive_cycles() -> Result<(), seams::Error> {
    let square = Rings::from_csr(&[0, 4, 4, 5, 6, 6], &[0, 1, 1, 3, 1, 2], 4)?;
    assert_eq!(
        square.iter().collect::<Result<Vec<_>, _>>()?,
        [[0, 1, 2, 3]]
    );
    assert_eq!(square.fraction(4)?, 0.8);

    let triangles = Rings::from_csr(&[0, 3, 4, 5, 5], &[1, 2, 3, 2, 3], 4)?;
    assert_eq!(
        triangles.iter().collect::<Result<Vec<_>, _>>()?,
        [[0, 1, 2], [0, 2, 3]]
    );
    assert_eq!(Rings::from_csr(&[0], &[], 4)?.size(), 0);
    Ok(())
}

#[test]
fn rejects_out_of_range_adjacency() {
    let Err(error) = Rings::from_csr(&[0, 1], &[1], 6) else {
        panic!("an out-of-range column must be rejected");
    };
    assert_eq!(error.status(), Some(Status::Argument));
}
