<div align="center">

<img width="200" src="assets/icon/icon_macos.png" alt="PolarCAD">

# PolarCAD

**Friendly CAD for 3D printing, with Bambu Lab built in.**

</div>

## Features

| | |
|---|---|
| Shapes | Box (with rounded edges), cylinder, sphere, cone, ring, wedge, tube and 3D text, all sized in millimetres |
| Editing | Drag objects across the plate, double-click a shape to resize it with handles, exact position, rotation and scale, colours, undo and redo |
| Files | Projects save as `.polarcad` files. Import STL, export 3MF or STL |
| Bambu Lab | Live printer status, pause, resume, stop and chamber light over your local network |
| Printing | Open the plate in Bambu Studio to slice, or upload a sliced `.gcode.3mf` and start it from PolarCAD |
| Appearance | Light, dark or automatic, nine accent colours. Nuk the polar bear wears the one you pick |

## Bambu Lab printers

PolarCAD talks to the printer directly on your network. It never goes through the Bambu cloud.

1. On the printer, open **Settings → Network** (WLAN on the A1 series). Note the IP address and the access code.
2. Note the serial number under **Settings → Device**.
3. Starting prints from PolarCAD needs **LAN Only Mode** with **Developer Mode** turned on with newer firmware.
4. Enter the details during setup or later under **Settings** in PolarCAD.

Status and commands use MQTT on port 8883 and uploads use FTPS on port 990. The access code is stored only in PolarCAD's settings file on your computer.

PolarCAD does not slice. It hands the plate to Bambu Studio, which you can [download from Bambu Lab](https://bambulab.com/en/download/studio).

Supported models: X1 Carbon, X1E, P1S, P1P, P2S, A1, A1 mini, H2D and H2S.

## Building

PolarCAD is written in Rust. Install a current Rust toolchain, then:

```sh
cargo run --release
```

On macOS, `scripts/bundle-macos.sh` builds `target/release/PolarCAD.app` with the app icon.

The icon PNGs in `assets/icon` come from the same drawing as the in-app mascot. Regenerate them with:

```sh
cargo run --bin make_icon
```

Run the tests with `cargo test`.

The interface uses the [Nunito](https://github.com/googlefonts/nunito) font under the SIL Open Font License (`assets/fonts/OFL.txt`).

<div align="center">
<br>
<sub>Made by <a href="https://codeberg.org/LikeCapitalism">LikeCapitalism</a></sub>
</div>
