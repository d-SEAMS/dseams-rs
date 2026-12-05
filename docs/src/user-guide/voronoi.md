# Measure a periodic Voronoi cell

The cell of a site contains the points closest to it, including in a
periodic box. The [d-SEAMS][software-paper] Rust interface returns the
volume, surface area, and image-resolved face geometry of each cell.
The [Voro++ paper][voropp] describes the periodic construction used as
a reference for comparison.

## Tessellate a one-site cube

From a Cargo project, add the published crate with its bundled-engine
feature.

```bash
cargo add dseams --features bundled
```

Put one site in a periodic cube with 3 Å edges. Its Voronoi cell fills the
box. The six faces touch copies of the same site in neighbouring cells,
so the face records distinguish the copies by lattice shift.

![A cubic cell centred on one periodic site, with six translated images supporting its faces.](../assets/voronoi-one-site.svg)

Save the program as `src/main.rs` and run `cargo run`.

```rust
use seams::System;

fn main() -> Result<(), seams::Error> {
    let edge = 3.0;
    let mut frame = System::new()?;
    frame.set_ortho(&[1.0, 1.0, 1.0], edge, edge, edge)?;

    let cells = frame.voronoi(None)?;
    let view = cells.view()?;
    let faces = view.cell_faces(0).expect("the frame has one site");
    println!("Volume: {:.1} Å³", view.volumes[0]);
    println!("Surface area: {:.1} Å²", view.surface_areas[0]);
    println!("Periodic faces: {}", faces.len());

    let mut shifts: Vec<_> = faces
        .map(|index| view.face(index).expect("valid face").shift)
        .collect();
    shifts.sort_unstable();
    println!("Image shifts: {shifts:?}");
    Ok(())
}
```

```text
Volume: 27.0 Å³
Surface area: 54.0 Å²
Periodic faces: 6
Image shifts: [[-1, 0, 0], [0, -1, 0], [0, 0, -1], [0, 0, 1], [0, 1, 0], [1, 0, 0]]
```

The default search radius is estimated from the site density. For a
trajectory, load each frame with its periodic cell and tessellate the
sites you want to analyse. Cell volumes are in frame order. For each
face, the neighbour index is zero-based and the vertex coordinates are
Cartesian displacements from the site that owns the face. The result
owns its geometry, and the view borrows it without copying.

[software-paper]: https://doi.org/10.1021/acs.jcim.0c00031
[voropp]: https://doi.org/10.1063/1.3215722
