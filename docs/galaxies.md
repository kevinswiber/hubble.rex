# The kinds of galaxy

Each big galaxy in `hubble-hd` is painted when it comes. There are 17 kinds, and each picture here shows three examples from LuaJIT. The [Rust field](rust-field.md) accepts the same names. It uses its own random sequence, so a seed produces different galaxies in the two programs.

The `only` setting keeps the big galaxies to the kinds it names, with commas between. Try a pair or ring with either program.

```fish
./rust/target/release/hubble-hd scene=field only=pair,ring
luajit hubble-hd.lua only=pair,ring
```

## Spirals

About half of the big galaxies are spirals. `only=spiral` is any of these seven, and one of their names is that kind alone.

### `grand`

Two long, even arms that can be followed most of the way round. The most common.

![Three grand spirals](galaxies/grand.jpg)

### `pinwheel`

Three to five loose, ragged arms round a small middle, full of new stars and glowing clouds. Often heavier on one side.

![Three pinwheel spirals](galaxies/pinwheel.jpg)

### `barred`

A bar of old stars across the middle, and two arms that start from its ends.

![Three barred spirals](galaxies/barred.jpg)

### `woolly`

Arms that are mostly short scraps, with a lot of dust between them.

![Three woolly spirals](galaxies/woolly.jpg)

### `golden`

Two thin, tightly wound arms round a large bright middle of old stars, with few new ones.

![Three golden spirals](galaxies/golden.jpg)

### `ringed`

Two or three arms, with a ring of new stars over them a little more than halfway out.

![Three ringed spirals](galaxies/ringed.jpg)

### `pale`

One that has all but stopped making stars: wide, faint arms and hardly any glowing clouds.

![Three pale spirals](galaxies/pale.jpg)

## The rest

### `pair`

Two galaxies that have come close. Each draws the near side of the other out toward itself and flings the far side off in a long tail, and stars are born in a rush where their gas collides. Some have only begun to pull at each other, and some have all but merged.

![Three pairs of galaxies](galaxies/pair.jpg)

### `edge`

A disk seen from its edge, with a band of dust along it. There are three sorts, in this order: a spiral, a disk with no arms, whose dust is one thin clean line, and one so full of new stars that they blow its gas out above and below it.

![Three galaxies seen from the edge](galaxies/edge.jpg)

### `lenticular`

A disk of old stars with no arms: a great ball in the middle, a smooth lens of light round it, and often rings of dust close in.

![Three lenticular galaxies](galaxies/lenticular.jpg)

### `giant`

A giant ball of old stars, of the kind that sits in the middle of a cluster of galaxies, with thousands of clusters of stars about it. Some have shells round them, which are what is left of a galaxy that fell in. Some have swallowed a spiral, whose dust is still there, and some bend the light of what is far behind them into arcs.

![Three giant galaxies](galaxies/giant.jpg)

### `irregular`

A small ragged galaxy with no arms, whose stars can be told apart, and with bubbles of glowing gas where new ones are forming.

![Three irregular galaxies](galaxies/irregular.jpg)

### `sombrero`

A great ball of old stars with a ring of dust round it, seen from a little above the ring, as the Sombrero is.

![Three galaxies like the Sombrero](galaxies/sombrero.jpg)

### `ring`

What a small galaxy leaves when it goes straight through the middle of a large one: a ring of new stars spreading outward, like a ripple on a pond. In some the middle is left clear. In others there is a second ring close round the middle, and spokes between the two.

![Three ring galaxies](galaxies/ring.jpg)

### `cluster`

Not a galaxy: a ball of a few hundred thousand old stars. Most of them are yellow, the brightest are red, and a few are blue.

![Three clusters of stars](galaxies/cluster.jpg)

### `dwarf`

A thin scatter of stars with hardly any shape to it, that the sky shows through.

![Three dwarf galaxies](galaxies/dwarf.jpg)

### `stripped`

A spiral falling into a cluster of galaxies. The hot gas there blows its own gas out behind it, where it goes on making stars in long streamers.

![Three stripped spirals](galaxies/stripped.jpg)

## Making the pictures again

[galaxies/gallery.lua](galaxies/gallery.lua) makes them from the saver, so they can follow a change to how the galaxies look. It needs LuaJIT and `ffmpeg` on macOS or Linux, and takes about a quarter of a minute:

```sh
luajit docs/galaxies/gallery.lua
```

Give it a kind's name to make that one alone. A picture is a frame of the saver with one big galaxy put in the middle, about as large as it gets before the view goes through it, and tilted no further than its kind can be told at. The seeds at the top of the script choose which three are shown.
