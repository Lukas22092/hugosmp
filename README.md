# mc

Azalea bot + local offline SkyBlock RL environment.

- Full comparison and setup notes: [SERVERS.md](SERVERS.md)
- Primary server: Swofty HypixelRecreation, offline Velocity on `127.0.0.1:25566`
  (host 25565 is used by a separate local server; override with `SWOFTY_PORT`)
- Backup source snapshots: Exortions `skyblock-2.0` (Spigot 1.8.8) and Sweattypalms
  `skyblock-remake` (Spigot 1.17.1); see [SERVERS.md](SERVERS.md#backup-build-status)
- Bot binaries:
  - `src/bin/local.rs` — one offline bot (`AZALEA_USER`, `AZALEA_HOST`)
  - `src/bin/swarm.rs` — one-process swarm (`BOT_COUNT`, `AZALEA_PREFIX`, `AZALEA_HOST`)

## Quick start

```bash
# 1. start the offline server stack
./scripts/swofty-start.sh

# 2. check Azalea still compiles against the pinned MC 26.3 revision
cargo check --message-format short

# 3. connect one bot
AZALEA_USER=rlbot0 AZALEA_HOST=127.0.0.1:25566 cargo run --bin local

# 4. or connect a swarm
BOT_COUNT=8 ./scripts/rl-swarm.sh

# 5. reset state between episodes
./scripts/swofty-reset.sh
```

The default `cargo run` binary (`src/main.rs`) is the original Microsoft-account bot for
`hugosmp.net`; it was kept because the inventory-reading fix was verified there.
