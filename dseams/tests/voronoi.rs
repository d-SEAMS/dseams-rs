/* Copyright (c) d-SEAMS developers */

use seams::{Status, System};

#[test]
fn single_site_owns_six_periodic_faces() -> Result<(), seams::Error> {
    let mut system = System::new()?;
    system.set_ortho(&[1.0, 1.0, 1.0], 3.0, 3.0, 3.0)?;
    let cells = system.voronoi(None)?;
    drop(system);

    let view = cells.view()?;
    assert!((view.volumes[0] - 27.0).abs() < 1e-12);
    assert!((view.surface_areas[0] - 54.0).abs() < 1e-12);
    let faces = view.cell_faces(0).expect("one cell");
    assert_eq!(faces.len(), 6);
    let mut shifts = Vec::new();
    for index in faces {
        let face = view.face(index).expect("face in the cell");
        assert_eq!(face.neighbour, 0);
        assert!((face.area - 9.0).abs() < 1e-12);
        assert_eq!(face.vertices.len(), 4);
        shifts.push(face.shift);
    }
    shifts.sort_unstable();
    assert_eq!(
        shifts,
        [
            [-1, 0, 0],
            [0, -1, 0],
            [0, 0, -1],
            [0, 0, 1],
            [0, 1, 0],
            [1, 0, 0]
        ]
    );
    assert!(view.cell_faces(1).is_none());
    assert!(view.face(6).is_none());
    Ok(())
}

#[test]
fn rejects_invalid_voronoi_inputs() -> Result<(), seams::Error> {
    let mut system = System::new()?;
    let Err(error) = system.voronoi(None) else {
        panic!("a frame is required");
    };
    assert_eq!(error.status(), Some(Status::State));
    system.set_ortho(&[1.0, 1.0, 1.0], 3.0, 3.0, 3.0)?;
    let Err(error) = system.voronoi(Some(f64::NAN)) else {
        panic!("a finite seed radius is required");
    };
    assert_eq!(error.status(), Some(Status::Range));
    Ok(())
}
