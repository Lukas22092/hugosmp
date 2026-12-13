# Azalea local test server — Minecraft 26.3 / Paper

This directory is a self-contained Paper server for testing the Azalea bot in the
repository root. It does not modify the Rust project.

## Why this exact version?

The Azalea revision pinned in `../Cargo.toml` is
`d3f0ed613c07c9dcf6046271a6b721553ac39034`. In that revision:

- `azalea-protocol/src/packets/mod.rs` has `PROTOCOL_VERSION = 777`
- `VERSION_NAME = "26.3"`
- `Cargo.lock` resolves the Azalea crates to `0.16.0+mc26.3`

Mojang's official 26.3 version metadata also reports protocol **777** and Java
**25**. Paper 26.3 is available, so this setup uses Paper (not vanilla).

| Item | Value |
| --- | --- |
| Minecraft | 26.3 (release) |
| Protocol | 777 |
| Server | Paper 26.3 build 273 (stable) |
| Java | Temurin/OpenJDK 25+ |
| OS used here | macOS 27, arm64 (Apple Silicon) |
| Bind address | `127.0.0.1:25565` |

## Files

```
test-server/
├── download.sh          # downloads + verifies the Paper jar
├── start.sh             # accepts EULA, starts Paper with -Xms2G -Xmx2G
├── reset.sh             # /stop, delete world, restart
├── log-packets.sh       # runs the packet-logger proxy and tees a log file
├── server.properties    # online-mode=false, port 25565, peaceful, spawn-protection=0
├── testarea.txt         # commands that build the spawn test area
├── build-plugin.sh      # builds the FakeMenu plugin
├── plugin/              # Paper plugin source (Maven project)
├── packet-logger/       # Rust TCP proxy that decodes/logs 26.3 packets
├── plugins/             # FakeMenu.jar is installed here after building
└── logs/                # Paper logs and captured packet logs
```

## 1. Install Java 25

Minecraft 26.3 requires Java 25 or newer. The macOS machine this was prepared on
already has Eclipse Temurin 25. To install/update it from the official Adoptium
distribution:

```bash
brew install --cask temurin@25
/usr/libexec/java_home -v 25
```

The second command must print a Java 25 home directory. `start.sh` finds that JDK
automatically even if your shell's default `java` is Java 21.

Official source: <https://adoptium.net/> (Eclipse Adoptium / Temurin), installed
through the Homebrew cask that points at Adoptium's release artifacts.

If you prefer a direct download, the official Adoptium API endpoint used for this
machine is:

```
https://api.adoptium.net/v3/assets/latest/25/hotspot?architecture=aarch64&image_type=jdk&os=mac&vendor=eclipse
```

For this Mac the current package is Temurin `25.0.5.1+2` (aarch64 macOS).

## 2. Download Paper 26.3 build 273

### Option A — script (recommended)

```bash
cd test-server
./download.sh
```

`download.sh` downloads and verifies the SHA-256 before keeping the jar.

### Option B — manual commands

From the official PaperMC Fill API:

```bash
cd test-server
curl -fL -o paper-26.3-273.jar \
  'https://fill-data.papermc.io/v1/objects/2279e4e07120679c8847eee24565b37494b8189b7fd9f33767a3757f2f041364/paper-26.3-273.jar'

shasum -a 256 paper-26.3-273.jar
# Must print:
# 2279e4e07120679c8847eee24565b37494b8189b7fd9f33767a3757f2f041364
```

Official source pages:

- Build metadata: <https://fill.papermc.io/v3/projects/paper/versions/26.3/builds/273>
- Download host: `fill-data.papermc.io` (PaperMC's official Fill storage)
- Paper project: <https://papermc.io/downloads/paper>

For reference, vanilla 26.3 is also official and available from Mojang if Paper
ever lacks a build:

- Version manifest: <https://piston-meta.mojang.com/mc/game/version_manifest_v2.json>
- 26.3 metadata: <https://piston-meta.mojang.com/v1/packages/a49f7d618fe9028d0a983d6dc24c8194b0e5dfb7/26.3.json>
- Server jar: `https://piston-data.mojang.com/v1/objects/33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c/server.jar`
- SHA-1: `33680f5f2ac32864d6d7cf5e56a705fdb3e05f4c`

This setup uses Paper because build 273 exists for 26.3.

## 3. Start, stop, reset

Start (foreground inside a detached `screen` session):

```bash
cd test-server
./start.sh
```

The script:

- writes `eula=true` (running it means you accept <https://aka.ms/MinecraftEULA>)
- checks that Java is 25+
- launches with `-Xms2G -Xmx2G`
- binds to `127.0.0.1:25565`
- uses screen session name `azalea-test`

Attach to the console:

```bash
screen -r azalea-test
# detach again: Ctrl-A, then D
```

If you want a plain foreground process instead of screen:

```bash
MC_FOREGROUND=1 ./start.sh
```

Reset (stop, delete the world, restart):

```bash
./reset.sh
```

`reset.sh` sends `/stop` through the screen console, waits up to 60 seconds,
deletes `world/`, `world_nether/`, and `world_the_end/`, then starts again and
waits for port 25565.

To stop without resetting, either run `/stop` in the attached console or:

```bash
screen -S azalea-test -p 0 -X stuff $'stop\n'
```

## 4. server.properties

The included file contains the required settings:

```properties
online-mode=false
server-port=25565
server-ip=127.0.0.1
difficulty=peaceful
spawn-protection=0
```

It also sets `gamemode=creative`, `force-gamemode=true`, `allow-flight=true`, and
`enforce-secure-profile=false` to make manual testing and offline bots easier.
`server-ip=127.0.0.1` prevents an offline-mode server from listening on the LAN.
Change `gamemode` to `survival` if your test needs survival behavior.

## 5. Build the test area at spawn

Join the server, stand at spawn, and make yourself an operator first. In the
server console (attached screen) run:

```
op <your_username>
```

Then run the lines in `testarea.txt` as the player, or paste them one-by-one into
the server console. The short version:

```mcfunction
execute at @p run fill ~-4 ~-1 ~-4 ~4 ~-1 ~4 minecraft:smooth_stone
execute at @p run fill ~-4 ~ ~-4 ~4 ~4 ~4 minecraft:air

execute at @p run setblock ~1 ~ ~ minecraft:chest
execute at @p run item replace block ~1 ~ ~ container.0 with minecraft:diamond 16
execute at @p run item replace block ~1 ~ ~ container.1 with minecraft:bread 8
execute at @p run item replace block ~1 ~ ~ container.2 with minecraft:iron_sword 1
execute at @p run item replace block ~1 ~ ~ container.3 with minecraft:ender_pearl 3
execute at @p run item replace block ~1 ~ ~ container.4 with minecraft:oak_planks 32

execute at @p run setblock ~-1 ~ ~ minecraft:anvil

execute at @p run setblock ~2 ~ ~ minecraft:oak_sign
execute at @p run data merge block ~2 ~ ~ {front_text:{messages:["Azalea test area","Chest is +X","Fake menu: /fakemenu",""]}}
```

The chest is one block east (`+X`), the anvil one block west (`-X`), and the sign
two blocks east. The sign format was tested on Paper 26.3.

## 6. Fake GUI test plugin

The plugin is a Maven project in `plugin/`:

- `api-version: '26.3'`
- Compiles against `io.papermc.paper:paper-api:26.3.build.273-stable`
- Registers `/fakemenu`, `/fakeanvil`, and `/opensign`
- `/fakemenu` opens a 27-slot chest inventory titled **Fake Menu**
  - slot 1 is a stone button that opens a second 27-slot container (**Fake Menu 2**)
  - slot 1 in the second menu is a barrier that returns to the first menu
  - the new container is opened on the next server tick, so the click handling
    and packet sequence stay clean and reproducible
- `/fakeanvil` opens an anvil GUI with a named input item
- `/opensign` opens the sign editor for the sign the player is looking at
  (within 6 blocks) — this sends the same open-sign-editor packet a real
  right-click would
- Cancels every click and drag, and logs clicks to the server console

All three commands accept a target:

```text
/fakemenu            # you
/fakemenu @a         # everyone online
/fakemenu *          # everyone online
/fakemenu <name>     # one player
```

From the server console there is no "you", so pass a target:

```text
fakemenu @a
fakeanvil @a
opensign @a
```

`/opensign` requires each target to be looking at a sign, so place one first
(see the test-area commands above) and have the player aim at it.

Build and install it:

```bash
cd test-server
./build-plugin.sh
```

That copies the built jar to `plugins/FakeMenu.jar`. If the server was already
running, restart it so the new version loads:

```bash
cd test-server
./reset.sh
```

To rebuild from source manually with Maven:

```bash
cd test-server/plugin
mvn package
cp target/FakeMenu.jar ../plugins/
```

The only build dependency is the official Paper API from
<https://repo.papermc.io/repository/maven-public/>.

### What the second menu looks like on the wire

When slot 1 is clicked, the client sends `ServerboundContainerClick` for
container 1, slot 1. On the next server tick Paper sends a new `OpenScreen` for
a 9x3 generic container (27 slots) titled `Fake Menu 2`, followed by
`ContainerSetContent`. Paper does **not** send a separate `ContainerClose`
packet when the plugin opens a new inventory; the client simply replaces the
current screen. The back button does the same thing with a new container ID and
the title `Fake Menu`.

Observed with slot 1 in both menus (IDs are assigned by Paper per open):

```text
C->S game 10B chat_command   ChatCommand { command: "fakemenu" }
S->C game 42B open_screen    OpenScreen { container_id: 1, menu_type: Generic9x3, title: "Fake Menu" }
S->C game 877B container_set_content ...
C->S game  9B container_click ContainerClick { container_id: 1, slot_num: 1, ... }
S->C game 45B open_screen    OpenScreen { container_id: 2, menu_type: Generic9x3, title: "Fake Menu 2" }
C->S game  9B container_click ContainerClick { container_id: 2, slot_num: 1, ... }
S->C game 42B open_screen    OpenScreen { container_id: 3, menu_type: Generic9x3, title: "Fake Menu" }
C->S game  2B container_close ContainerClose { container_id: 3 }
C->S game 11B chat_command   ChatCommand { command: "fakeanvil" }
S->C game 43B open_screen    OpenScreen { container_id: 4, menu_type: Anvil, title: "Fake Anvil" }
```

This is the shortest way to reproduce menu→menu navigation for packet parsing
work.

## 7. Packet logging

`packet-logger/` is a small Rust TCP proxy that sits between a client and the
local Paper server. It decodes every packet in both directions with the same
pinned Azalea protocol revision as the bot (`d3f0ed6`, protocol 777), prints the
packet name and decoded fields, and forwards the original bytes unchanged.

### Quick start

Start the Paper server first (if it is not already running), then start the
logger:

```bash
cd test-server
./start.sh          # only if the server is not running
./log-packets.sh
```

`log-packets.sh` builds the proxy, listens on `127.0.0.1:25566`, forwards to
Paper on `127.0.0.1:25565`, and tees everything to
`logs/packets-YYYYMMDD-HHMMSS.log`.

Connect your Minecraft client to **`127.0.0.1:25566`** (not 25565) while the
logger is running. Then do the actions you want to capture:

```text
/fakemenu      # click slot 1, then click the back button in Fake Menu 2
/fakeanvil
/opensign      # while looking at a sign
```

Press Ctrl-C in the logger terminal when done; the log file stays in `logs/`.

The automated smoke-test client does the whole sequence by itself:

```bash
cd test-server/packet-logger
cargo run --bin test_client    # connects to 25566, so log-packets.sh must be running
```

It joins as `PacketTest`, runs `/fakemenu`, clicks slot 1 in both menus
(`Fake Menu` → `Fake Menu 2` → `Fake Menu`), closes the menu, and runs
`/fakeanvil`.

### What the output looks like

```text
[17:00:03.974 + 11.887s] C->S   game       10B chat_command   ChatCommand(ServerboundChatCommand { command: "fakemenu" })
[17:00:03.981 + 11.894s] S->C   game       42B open_screen    OpenScreen(ClientboundOpenScreen { container_id: 1, menu_type: Generic9x3, title: ... "Fake Menu" ... })
[17:00:03.983 + 11.896s] S->C   game      877B container_set_content ...
[17:00:03.984 + 11.896s] C->S   game        9B container_click ContainerClick(ServerboundContainerClick { container_id: 1, state_id: 1, slot_num: 1, button_num: 0, click_type: Pickup, ... })
[17:00:04.025 + 11.938s] S->C   game       45B open_screen    OpenScreen(ClientboundOpenScreen { container_id: 2, menu_type: Generic9x3, title: ... "Fake Menu 2" ... })
```

Columns are time, direction (`C->S` client to server / `S->C` server to
client), protocol state (`handshake`, `login`, `config`, `status`, `game`),
raw packet length, packet name, and decoded fields.

A few seconds of gameplay also produces thousands of entity movement lines.
Filter the capture to the packets you care about:

```bash
rg 'chat_command|open_screen|container_|open_sign_editor' logs/packets-*.log
```

### Configuration

| Variable | Default | Meaning |
| --- | --- | --- |
| `MC_LOG_LISTEN` | `127.0.0.1:25566` | address the proxy listens on |
| `MC_LOG_TARGET` | `127.0.0.1:25565` | Paper server address to forward to |
| `PACKET_LOG_MAX` | `1200` | maximum decoded characters printed per packet |
| `PACKET_LOG_DEBUG_LIMIT` | `8192` | packets larger than this print only their name |
| `PACKET_LOG_VERBOSE` | unset | `1`/`true` prints decoded fields for large packets too |

Large configuration-phase packets (`registry_data`, `update_tags`, …) are
normally shown by name only. Set `PACKET_LOG_VERBOSE=1` if you need their full
contents.

The proxy feeds configuration-phase registry data into the game-phase decoder,
so packets containing item stacks, block states, and other registry-backed
values decode correctly. If a packet still cannot be decoded, or a decoder
panics, the proxy prints a warning and forwards the raw bytes instead of
dropping the connection.

### Limitation: online-mode servers

The proxy cannot inspect an encrypted connection. It works with this local
Paper server because `online-mode=false`; if the target server sends an
encryption request (`online-mode=true`), the logger prints a message and cannot
decode the traffic. This means it cannot be pointed directly at Hugo SMP.

For an online-mode server such as Hugo SMP, capture on the bot side instead.
Azalea already traces protocol traffic:

```bash
RUST_LOG=azalea_protocol=trace \
AZALEA_DO_NOT_CUT_OFF_PACKET_LOGS=1 \
  cargo run --release 2> hugo-packets.log
```

That logs outgoing packets as decoded structs (`Sending packet: ...`) and
incoming packets as raw bytes (`Reading packet with bytes: ...`). Add
`azalea_client::plugins::packet=trace` for more decoded incoming packet fields.
The rest of the bot is unchanged; only the environment variables are set.

## Source summary

| File/artifact | Where it comes from |
| --- | --- |
| `paper-26.3-273.jar` | PaperMC Fill API / `fill-data.papermc.io` (official Paper download) |
| Paper API Maven dependency | `repo.papermc.io` (official PaperMC Maven) |
| Minecraft 26.3 version metadata | `piston-meta.mojang.com` (official Mojang) |
| Vanilla server jar (fallback only) | `piston-data.mojang.com` (official Mojang) |
| Java 25 | Eclipse Adoptium Temurin via `adoptium.net` / `temurin@25` cask |
| `plugins/FakeMenu.jar` | Built locally from the included source against the official Paper API |
| `packet-logger/` | Local Rust proxy using the Azalea revision pinned in `../Cargo.toml` |
| Minecraft EULA | <https://aka.ms/MinecraftEULA> |

## Notes for Azalea

- Connect the bot to `127.0.0.1:25565` with `online-mode=false`.
- The bot does not need a Microsoft account on this server.
- `allow-flight=true` avoids false kicks if a test bot moves unusually.
- `enforce-secure-profile=false` avoids chat-signing problems with offline clients.
- The server is bound to loopback only; do not expose it to the internet.
