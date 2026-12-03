# Measure a radial distribution and coordination number

Use the [d-SEAMS Rust interface][software-paper] to count anions
around cations in a periodic cube. Build the four-site frame in
memory. The type labels are `1` for cations and `2` for anions.
Positions are consecutive Cartesian triples in angstroms.

Set up the Cargo project described in [Getting started](../getting-started.md)
and save the program below as `src/main.rs`.

## Choose the species and shell boundary

`type_i` selects the central sites and `type_j` selects their neighbours.
The radial distribution function `g` compares observed pair counts
with those expected at the box-average anion density. It reports the
bin centres in `radius`. The running coordination gives the cumulative
number of anions per cation at each bin's outer edge.

Use eight bins out to 4 Å. The third bin ends at 1.5 Å. Each cation
has one anion inside that boundary, at a distance of √2 Å. Rust starts
array indices at zero, so that cumulative count is at index two.

```rust
use seams::{DistributionOptions, System};

fn main() -> Result<(), seams::Error> {
    let positions = [1., 0., 1., 2., 0., 2., 7., 0., 7., 8., 0., 8.];
    let cell = [0., 0., 0., 10., 10., 10., 0., 0., 0.];
    let types = [1, 2, 2, 1];
    let mut frame = System::new()?;
    frame.set_atoms(&positions, &cell, &types, &[])?;

    let options = DistributionOptions {
        rmax: 4.0,
        bins: 8,
        type_i: 1,
        type_j: 2,
    };
    let rdf = frame.rdf(&options)?;
    println!("RDF bins: {}", rdf.g.len());

    let shell_bin = 3;
    let edge = f64::from(shell_bin) * options.rmax / f64::from(options.bins);
    let running = frame.running_cn(&options)?;
    let first_shell = running.coordination[(shell_bin - 1) as usize];
    println!("Anions within {edge:.1} Å per cation: {first_shell:.2}");

    let direct = frame.coordination(&DistributionOptions {
        rmax: edge,
        bins: shell_bin,
        ..options
    })?;
    println!("Direct coordination at the same edge: {direct:.2}");
    Ok(())
}
```

```text
RDF bins: 8
Anions within 1.5 Å per cation: 1.00
Direct coordination at the same edge: 1.00
```

For a trajectory, use the first minimum of the RDF to choose the
first-shell boundary. Keep the sampled shell radii within the
minimum-image range of the cell.

[software-paper]: https://doi.org/10.1021/acs.jcim.0c00031
