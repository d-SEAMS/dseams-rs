# Count hydrogen bonds and follow their lifetimes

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

## Preserve donor and acceptor identities

`System::directed_hbonds` returns each donor–hydrogen–acceptor edge,
including its distances and angle. Pass the donor and acceptor species
sets separately. The returned indices are zero-based positions in the
full frame; keep atom order and selection unchanged across frames.

The dimer's donor is at index 0, its hydrogen at index 1 and its
acceptor at index 3. To follow a water pair, pass just the donor and
acceptor indices to `HbondLifetimeAccumulator`. Several hydrogens on
the same ordered pair count once.

```rust
use seams::{DirectedBondOptions, HbondLifetimeAccumulator, System};

fn main() -> Result<(), seams::Error> {
    let mut frame = System::new()?;
    frame.read("water-dimer.lammpstrj", 1, -1)?;
    let geometry = DirectedBondOptions {
        hydrogen: 1,
        ..DirectedBondOptions::default()
    };
    let bonds = frame.directed_hbonds(&[2], &[2], &geometry)?;
    let pairs: Vec<_> = bonds.iter().map(|b| (b.donor, b.acceptor)).collect();
    assert_eq!(pairs, vec![(0, 3)]);

    // Three saved frames: the pair forms, breaks, and forms again.
    let mut lifetime = HbondLifetimeAccumulator::new(2, 1, 0.5, true)?;
    lifetime.push(&pairs)?;
    lifetime.push(&[])?;
    lifetime.push(&pairs)?;
    let curve = lifetime.curve()?;
    println!("Lag: {:?}", curve.lag_time);
    println!("Intermittent: {:?}", curve.intermittent);
    println!("Continuous: {:?}", curve.continuous);
    Ok(())
}
```

```text
Lag: [0.0, 0.5, 1.0]
Intermittent: [1.0, 0.0, 1.0]
Continuous: [1.0, 0.0, 0.0]
```

![Intermittent correlation returns to one while continuous survival stays at zero after the bond breaks.](../assets/hbond-break-return.svg)

For a real trajectory, read each saved frame in order, construct its
directed pairs using the same geometry, and call `push` once per frame
(including frames with no bonds). The first constructor argument is the
largest lag in saved frames, the second is the spacing between time
origins in frames, and the third is the time between saved frames.
Use `false` for the final argument to treat either donor orientation as
the same pair. `curve()` also returns the number of eligible starting
frames at each lag. A value is NaN where no starting bonds contribute.

The intermittent curve admits breaking and reforming between endpoints;
the continuous curve requires presence at every saved frame. Neither
detects breaks between saved frames. `fit(0.0, 0.0)` reports the native
correlation integrals and a single-exponential fit over the full positive
decay range. These integrals are bounded by the observed lag window and
are not the mean duration of newly formed bond episodes.

## Reference

Goswami, R., Goswami, A., and Singh, J. K. (2020). [d-SEAMS: Deferred
Structural Elucidation Analysis for Molecular Simulations][software-paper].
*Journal of Chemical Information and Modeling*, 60, 2169–2177.

[software-paper]: https://doi.org/10.1021/acs.jcim.0c00031
