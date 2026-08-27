# ground-storage

Save and share Resonite items and records from your own machine.
- Everything is stored locally on your machine 
- No external servers are involved.

## Install

Download the program from the [latest release](https://github.com/Spaceey1/ground-storage/releases/latest).

### Running on Windows

1. Open Command Prompt: press `Win + R`, type `cmd`, press `Enter`.
2. Go to the folder where you downloaded the program:
   ```
   cd C:\path\to\the\folder
   ```
3. Start it with:
   ```
   ground-storage.exe
   ```
4. You should see a line like `External connection: 12.34.56.78:8000`. That means it's working.

Leave the `cmd` window open while you use the app — closing it stops the program. If the window closes immediately or nothing prints, run it in `cmd` as above so any error message stays visible.

## Usage

1. Run the binary.
2. A public address is printed — that's the URL Resonite will use to load your items.
3. Drop a `.resonitepackage` file into the upload folder (your Documents/`ground-storage upload`). Items will go into the folder you are currently viewing, just how vanilla saving works. You can also export directly into this folder.
4. Load saved items in Resonite using the in-game item.

Leave the app running while you use it — saved items are only reachable while it's up.

## Notes
- The app needs outbound internet so Resonite can reach your machine. If you're behind a router, it will try to set up port forwarding automatically when it starts. If this fails the app will shut down and you'll need to forward port 8000 yourself.

## Building

Requires cargo. Build with:

```
cargo build --release
```

The binary is at `target/release/ground-storage`. Nix users can also run `nix build`.
