# Count hydrogen-bonded water pairs

Use the Rust interface to [d-SEAMS][software-paper] to count bonded
water pairs in a periodic frame. The example has two water molecules
with oxygens 2.8 Å apart. One hydrogen points from the first oxygen
towards the second. The dump uses LAMMPS type 2 for oxygen and type 1
for hydrogen. Its coordinates are in angstroms.

Set up a Cargo project as in [Getting started](../getting-started.md).
Download the frame into the directory where you run `cargo run`.

```bash
curl -fsSLO https://raw.githubusercontent.com/d-SEAMS/dseams-rs/main/dseams/tests/data/water-dimer.lammpstrj
```

## Keep the oxygen and hydrogen coordinates

`System::read` takes a 1-based frame number. Pass `-1` as the type
filter to keep both species and their molecule IDs. `BondOptions`
then identifies the oxygen and hydrogen types for the geometry test.
Its defaults use 3.5 Å for the oxygen neighbour cutoff, 2.42 Å for
the hydrogen-to-acceptor distance and 30° for the angle at the
acceptor oxygen.

Save the program as `src/main.rs`. It counts pairs with the default
geometry and repeats the count with an oxygen cutoff shorter than the
2.8 Å separation in this frame.

```rust
use seams::{BondOptions, System};

fn main() -> Result<(), seams::Error> {
    let mut frame = System::new()?;
    frame.read("water-dimer.lammpstrj", 1, -1)?;

    let geometry = BondOptions {
        oxygen: 2,
        hydrogen: 1,
        ..BondOptions::default()
    };
    println!("Water pairs at 3.5 Å: {}", frame.hbonds(&geometry)?);

    let shorter = BondOptions {
        cutoff: 2.7,
        ..geometry
    };
    println!("Water pairs at 2.7 Å: {}", frame.hbonds(&shorter)?);
    Ok(())
}
```

```text
Water pairs at 3.5 Å: 1
Water pairs at 2.7 Å: 0
```

`hbonds` counts each bonded pair once in this frame. A zero can also occur when
the input has no hydrogen sites, so check the species selection
before comparing trajectories. Use the same geometry for every frame.
To measure lifetimes, follow the [Python hydrogen-bond tutorial][lifetime],
which tracks pair identities across frames and writes the fractions
of starting bonds that survive at each lag.

## Reference

Goswami, R., Goswami, A., and Singh, J. K. (2020). [d-SEAMS: Deferred
Structural Elucidation Analysis for Molecular Simulations][software-paper].
*Journal of Chemical Information and Modeling*, 60, 2169–2177.

[software-paper]: https://doi.org/10.1021/acs.jcim.0c00031
[lifetime]: https://python.dseams.info/tutorials/hydrogen-bonds.html
