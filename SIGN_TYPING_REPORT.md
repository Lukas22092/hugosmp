# Sign typing and order flow investigation

## TL;DR

The bot can type into the sign. It does **not** use keyboard input or Azalea's
built-in sign editor UI. Azalea's `open_sign_editor` handler is still empty
([source](https://github.com/azalea-rs/azalea/blob/d3f0ed613c07c9dcf6046271a6b721553ac39034/azalea-client/src/plugins/packet/game/mod.rs#L1275)),
so the bot has to send the sign-update packet itself.

**Current state:** the project now uses Azalea commit `d3f0ed6`, whose built-in
`ServerboundSignUpdate` already has the correct 26.3 wire format. The bot sends
that built-in packet, and the temporary custom serializer (`src/sign.rs`) has
been deleted.

Two separate problems originally had to be fixed:

1. **The sign packet was using the wrong wire format.** The older pinned Azalea
   revision still defined the old sign-update layout. ViaVersion rejected every
   sign update and disconnected the bot.
2. **The order flow could deadlock on the ECS lock.** This is why some runs
   stalled silently after opening a menu instead of timing out.

After fixing both, the complete flow works:

- `/order packed ice`
- open order menu
- click the buy-order tab
- click the search button
- receive `OpenSignEditor`
- send the search text
- receive the results menu containing `PackedIce`
- click result slot 0
- send the order amount (`64`) in the next sign
- send the price per item (`1`) in the next sign
- receive the final order confirmation menu
- click `Order aufgeben` in slot 6
- receive `[HugoSMP] Order erstellt.`

Final evidence is in
[`order_confirmation_success.log`](order_confirmation_success.log). Earlier runs
are preserved as [`order_flow_success.log`](order_flow_success.log),
[`sign_flow_update_success.log`](sign_flow_update_success.log), and
[`sign_flow_success.log`](sign_flow_success.log).

---

## 1. How the bot "types" into the sign

Azalea opens the sign editor client-side, but its packet handler does not expose
a typed-text API. The text is controlled entirely by the four-line array sent to
the server.

In [`src/main.rs`](src/main.rs), the sign handler builds the lines:

```rust
let lines = [
    state.order.item().to_string(),
    "^^^^^^^^^^^^^^^".to_string(),
    "Item suchen".to_string(),
    String::new(),
];
```

So to change what the bot types, change that array. Line 0 is the actual search
query in this GUI. The other lines are the sign's decorative/instruction text.

The packet is now sent directly from [`src/main.rs`](src/main.rs) with Azalea's
built-in `ServerboundSignUpdate`:

```rust
bot.write_packet(ServerboundSignUpdate {
    pos: sign.pos,
    lines,
    slot: sign.slot,
});
```

### Why a custom packet implementation was needed historically

The sign-update packet layout changed in 26.3.

Old layout used by the previously pinned Azalea revision:

```text
BlockPos, Boolean (front), String x4
```

Actual 26.3 layout:

```text
BlockPos, String x4, VarInt (0 = back, 1 = front)
```

The old Azalea revision's generated `ServerboundSignUpdate` used the old format.
Sending it through the normal `bot.write_packet(...)` made ViaVersion fail to
decode the packet and kick the bot with:

```text
Packet Type: SIGN_UPDATE, Client Protocol: 26.3, Server Protocol: 1.21.7-1.21.8,
Index: 4, Type: StringType
```

At the time, the custom `SignUpdate26_3` packet in `src/sign.rs` wrote the
correct 26.3 layout directly through `RawConnection`:

```rust
self.pos.azalea_write(buf)?;
for line in &self.lines {
    line.azalea_write(buf)?;
}
self.sign_text_slot.azalea_write_var(buf)
```

`sign_text_slot` is `1` for the front of the sign and `0` for the back.

### What "sending a custom packet" meant

This section documents the temporary workaround. The project no longer uses it.

"Custom packet" did **not** mean inventing a new network protocol or bypassing
Azalea's connection layer. It meant defining a Rust type that implements
Azalea's packet traits, so Azalea knows how to serialize it.

The relevant traits are
[`ProtocolPacket` and `Packet`](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-protocol/src/packets/mod.rs#L41-L61):

```rust
pub trait ProtocolPacket {
    fn id(&self) -> u32;
    fn name(&self) -> &'static str;
    fn read(id: u32, buf: &mut Cursor<&[u8]>) -> Result<Self, Box<ReadPacketError>>;
    fn write(&self, buf: &mut impl Write) -> io::Result<()>;
}

pub trait Packet<Protocol> {
    fn into_variant(self) -> Protocol;
}
```

`SignUpdate26_3` implemented those traits in the now-deleted `src/sign.rs`. The
important part was `write`, which wrote only the packet **payload**. Azalea still
did all the network work:

1. [`RawConnection::write`](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-client/src/plugins/connection.rs#L269-L284)
   forwards to `NetworkConnection::write`.
2. [`NetworkConnection::write`](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-client/src/plugins/connection.rs#L348-L357)
   calls `serialize_packet`.
3. [`serialize_packet`](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-protocol/src/write.rs#L32-L46)
   writes the packet ID as a VarInt, then calls the packet's `write` method.
4. [`encode_to_network_packet`](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-protocol/src/write.rs#L81-L97)
   adds the length prefix, compression, and encryption.

So the serialized 26.3 sign-update packet (before the outer length framing,
compression, and encryption) is:

```text
VarInt packet id (62)
BlockPos (packed i64)
Line 0: VarInt length + UTF-8 bytes
Line 1: VarInt length + UTF-8 bytes
Line 2: VarInt length + UTF-8 bytes
Line 3: VarInt length + UTF-8 bytes
VarInt sign slot (0 = back, 1 = front)
```

This is why the old packet was accepted by the TCP layer but rejected by
ViaVersion: the bytes were well-formed, just in the wrong field order. The old
bool byte got interpreted as the first string's length, then the actual first
string's length byte got interpreted as the second string's length, and so on.
By the fourth string the parser was reading nonsense lengths, which matches the
`Index: 4, Type: StringType` error in the disconnect.

The 26.3 regression test in Azalea's PR shows the exact expected bytes for the
packet `BlockPos(1, 2, 3)` with the first line `"17799000"`:

```text
3e                         packet id 62
00 00 00 40 00 00 30 02   BlockPos(1, 2, 3), packed as one i64
08 31 37 37 39 39 30 30 30   line 0: length 8 + "17799000"
00                         line 1: empty
00                         line 2: empty
00                         line 3: empty
01                         slot = Front
```

Source:
[`azalea-protocol/tests/sign_update.rs`](https://github.com/azalea-rs/azalea/blob/202db34d44dcf532e828e7869aacf3ba9a03b16b/azalea-protocol/tests/sign_update.rs#L8-L32).

### How I knew what the packet needed to look like

I did not guess the layout. There were three independent sources:

1. **Azalea's pinned source shows the old layout.** The struct at
   [`azalea-protocol/src/packets/game/s_sign_update.rs`](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-protocol/src/packets/game/s_sign_update.rs#L5-L10)
   is:

   ```rust
   pub struct ServerboundSignUpdate {
       pub pos: BlockPos,
       pub is_front_text: bool,
       pub lines: [String; 4],
   }
   ```

   The same revision still declares itself as protocol 26.3 in
   [`packets/mod.rs`](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-protocol/src/packets/mod.rs#L14-L15).

2. **ViaVersion explicitly performs the 26.3-to-old-server conversion.** Its
   [`BlockItemPacketRewriter26_3.java`](https://github.com/ViaVersion/ViaVersion/blob/a753197b3a923f290b2a87c5f731d84b94fc113a/common/src/main/java/com/viaversion/viaversion/protocols/v26_2to26_3/rewriter/BlockItemPacketRewriter26_3.java#L138-L151)
   handler is effectively a specification of the 26.3 field order:

   ```java
   protocol.registerServerbound(ServerboundPackets26_3.SIGN_UPDATE, wrapper -> {
       wrapper.passthrough(Types.BLOCK_POSITION1_14);
       wrapper.write(Types.BOOLEAN, true); // Front text - replace below if needed
       for (int i = 0; i < 4; i++) {
           wrapper.passthrough(Types.STRING); // Line
       }
       final int signTextSlot = wrapper.read(Types.VAR_INT);
       if (signTextSlot == 0) {
           wrapper.set(Types.BOOLEAN, 0, false);
       }
   });
   ```

   Read it as: the incoming 26.3 client packet has `BlockPos`, four strings,
   then a VarInt slot. ViaVersion rewrites that into the older server's
   `BlockPos`, Boolean, four strings format.

3. **Azalea upstream already fixed exactly this bug.** Commit
   [`a54a8bf` "fixed ServerboundSignUpdate"](https://github.com/azalea-rs/azalea/commit/a54a8bf86914914d35a57021c0b7d46406394a58)
   (2026-11-29) changes the struct to:

   ```rust
   pub struct ServerboundSignUpdate {
       pub pos: BlockPos,
       pub lines: [String; 4],
       pub slot: SignTextSlot,
   }

   pub enum SignTextSlot {
       Back = 0,
       Front = 1,
   }
   ```

   See the fixed file
   [`s_sign_update.rs`](https://github.com/azalea-rs/azalea/blob/a54a8bf86914914d35a57021c0b7d46406394a58/azalea-protocol/src/packets/game/s_sign_update.rs#L5-L16).

   The timing explains why this felt like "current Azalea": this project's first
   commit is `2026-11-28 17:59 +0100`, the pinned Azalea commit is
   `2026-11-20`, and the sign fix landed `2026-11-29 22:13 UTC` — less than two
   days after the project started. The fix did not exist yet when the dependency
   was pinned.

   The dependency is also frozen on that exact commit:

   ```toml
   azalea = { git = "...", rev = "4e1b325e089efe137e23cf13522c335ea7907531" }
   ```

   `rev = "..."` pins an exact commit. Cargo's lockfile keeps it there, and
   `cargo update` will not move it to a newer upstream commit. The `rev` has to
   be changed manually (or replaced with a branch/tag) to get the fix.

   There is also [PR #405](https://github.com/azalea-rs/azalea/pull/405),
   which documents the same layout. The PR was closed unmerged, but its
   description and regression test are still useful: it says the test uses
   "Mojang's official 26.3 server report and `javap` output as the source of
   truth."

### What the actual ground truth is

The ultimate source is the Mojang 26.3 server jar: decompile/inspect
`ServerboundSignUpdatePacket` and its `STREAM_CODEC`. That tells you the field
order and codec types directly. The PR above used `javap` on the official server
jar for exactly that.

For practical protocol work, ViaVersion is usually the next-best source because
its rewriters have to spell out every field in order. That is what made the bug
obvious here: Azalea said `pos, bool, lines`, while ViaVersion said
`pos, lines, varint slot`.

So no, the packet was not magic. It was:

- packet ID from Azalea's generated enum,
- field order from ViaVersion and the upstream Azalea fix,
- byte encoding from Azalea's `AzBuf` implementations (`BlockPos` = packed
  `i64`, `String` = VarInt length + UTF-8, `VarInt` = 7-bit continuation
  encoding).

### Updating Azalea (applied to this project)

Upstream fixed the packet in
[`a54a8bf`](https://github.com/azalea-rs/azalea/commit/a54a8bf86914914d35a57021c0b7d46406394a58),
and a later commit,
[`276effe`](https://github.com/azalea-rs/azalea/commit/276effe48d562c3cdee3a9196b9ed3494a4f3318),
also changed `ClientboundOpenSignEditor` to use `SignTextSlot`.

This project is now on Azalea
[`d3f0ed6`](https://github.com/azalea-rs/azalea/commit/d3f0ed613c07c9dcf6046271a6b721553ac39034).
The update was more than a one-line `rev` change:

1. Removed the `serde` feature from the `azalea` dependency; current Azalea no
   longer exposes that feature.
2. Removed the local `azalea-chat` patch/vendor. Current `azalea-chat` already
   understands the `sprite`/`object` components that the vendor patch was
   working around.
3. Deleted `src/sign.rs` and `mod sign;`, then switched to the built-in packet:

   ```rust
   bot.write_packet(ServerboundSignUpdate {
       pos: sign.pos,
       lines,
       slot: sign.slot,
   });
   ```

4. Changed `sign.is_front_text` to `sign.slot`.
5. Moved `ItemStack` imports to `azalea::registry::item::ItemStack`; the old
   `azalea::inventory::ItemStack` path still works but is deprecated.

The live test connected successfully, opened the sign editor with
`slot: Front`, submitted `"packed ice"`, and received the results menu with
`PackedIce`. No custom sign serializer was used. Evidence:
[`sign_flow_update_success.log`](sign_flow_update_success.log).

---

## 2. How the deadlock was found

This was the part that was not obvious from the logs alone, because a deadlock
does not produce an error. It produces a silent stall.

### The clue: the timeout never happened

`click_and_wait_for_menu` is supposed to wait at most 100 ticks after clicking
the search button. If the server does nothing, it logs:

```text
could not open the search menu
```

But in the repeated run, the bot stopped after the second menu and never logged
that warning. It also did not panic, disconnect, or report a connection failure.
It just stopped making progress.

That was the important signal:

- A normal "waiting for the server" case would eventually hit the 100-tick
  timeout.
- A server error or bad packet would produce a disconnect or decode error.
- A stuck task with no timeout and no error points at a **blocking operation**
  inside the task, not at an async wait.

So I stopped looking at the server and looked at where the task could block
without ever yielding.

### The suspicious code path

Inside the loop, the order task was reading ECS state more than once:

```rust
// Approximate shape of the old code:
let ecs = client.ecs.read();          // read guard #1
let inventory = ecs.get::<Inventory>(client.entity);

// ... later, while guard #1 is still alive ...
let still_waiting = client.ecs.read() // read guard #2: this can block
    .get::<WaitingForInventoryOpen>(client.entity)
    .is_some();
```

That is a recursive read lock on the same `parking_lot::RwLock`.

`parking_lot` read locks are not recursive. Taking a second read lock while
already holding one can deadlock if a writer is waiting, because
`parking_lot` gives waiting writers priority. The game loop is constantly trying
to write to the ECS, so this is not a rare theoretical case.

The cycle was:

1. The order task takes a read guard.
2. The game loop asks for a write guard.
3. The order task tries to take a second read guard.
4. The second read guard waits behind the waiting writer.
5. The writer waits for the first read guard to be released.
6. The first read guard cannot be released until the second read guard
   acquisition returns.

No one can make progress.

### Why the timeout did not save it

The 100-tick timeout was based on this loop:

```rust
ticks.recv().await;
elapsed += 1;
if elapsed >= timeout_ticks {
    return None;
}
```

But the task was blocked inside the ECS read-lock acquisition, not waiting on
`ticks.recv().await`. A blocked thread/task cannot increment `elapsed`, so the
timeout is never reached. This is why the failure looked like a freeze rather
than a timeout.

### How it was confirmed

The fix was to take one ECS read guard, copy out everything needed, and release
the guard before doing anything else:

```rust
let (inventory_id, still_waiting, new_contents) = {
    let ecs = client.ecs.read();
    let Some(inventory) = ecs.get::<Inventory>(client.entity) else {
        continue;
    };
    (
        inventory.id,
        ecs.get::<WaitingForInventoryOpen>(client.entity).is_some(),
        inventory
            .container_menu
            .as_ref()
            .map(|menu| menu.contents())
            .unwrap_or_default(),
    )
};
```

After that change, the same flow that previously stalled started progressing
through the menu transition. That is the practical confirmation: the hang was
reproducible and removing the nested lock acquisition removed it.

### Does this mean everything should be lock-free?

No. The problem was not "locks are bad"; the problem was **holding a lock while
taking the same lock again**.

Using lock-free data structures everywhere would add a lot of complexity and
would not automatically fix this class of bug. The safer rules are:

- Take at most one ECS lock at a time.
- Read what you need, clone it, then drop the guard.
- Never hold an ECS guard across `.await`.
- If a helper needs ECS access, do not call it while already holding an ECS
  guard.
- For debugging, `try_read()` or `tokio::time::timeout` around async waits can
  turn a silent stall into a visible error.

The current code follows those rules in `click_and_wait_for_menu`.

---

## 3. Other fixes needed for a stable run

### Only start the order flow once

`Event::Spawn` can fire more than once. The flow is now guarded by
`order_started: Arc<AtomicBool>` so a second spawn does not start a second
order flow.

### Let login packets settle before `/order`

The server sends a final login `ContainerClose` around the same time the first
`/order` response arrives. If that close is processed after the new menu opens,
it closes the menu again. The bot now waits 2 seconds after spawn before sending
`/order`.

This was a separate timing issue from the ECS deadlock.

---

## 4. Amount and price signs

After the search returns `PackedIce`, clicking result slot 0 opens two more sign
editors:

1. **Amount sign** — the number of items to order (`64`).
2. **Price sign** — the price to pay per item (`1`).

The bot tracks which sign is expected with `sign_stage: Arc<AtomicU8>`:

```rust
enum SignStage {
    Search,
    Amount,
    Price,
    Done,
}
```

The order task sets the stage to `Amount` before clicking result slot 0. The
sign handler submits `64`, sets the stage to `Price`, submits `1`, then sets the
stage to `Done`. This keeps the handler from having to guess which sign it is
looking at.

The order amount and price are configured in `src/main.rs`:

```rust
let order: Order = Order::new("packed ice", 64).with_price_per_item(1);
```

One subtle bug was fixed here too: the order flow used to create a new local
`Order` with amount `64`, while the sign handler read `state.order` with amount
`32`. That would have submitted the wrong amount. The flow now uses
`state.order` everywhere.

After the price sign, the server opens a confirmation menu. It shows:

- item: `PackedIce`
- amount: `64`
- price per item: `$1`
- deposit: `$64`
- creation fee: `$1`
- total: `$65`
- confirm button: `Order aufgeben` in slot 6

The bot then clicks slot 6 and waits for the server to close the menu. This uses
`click_and_wait_for_menu_close` in [`src/orders.rs`](src/orders.rs), which also
accepts a move to a different menu as success. In the live run the server sent
`Order erstellt.` and moved from menu 4 to menu 5.

This click is real: every successful run creates an order and spends money. The
test run created an order for 64 packed ice at $1 per item.

---

## 5. Verification

The final confirmation run is retained as `order_confirmation_success.log`:

```text
14:54:39.785  server opened menu id 1
14:54:39.896  server opened menu id 2
14:54:39.977  sign editor opened ... (stage: Search)
14:54:40.229  submitting search sign text: "packed ice"
14:54:40.477  clicking result slot 0 to start amount/price signs
14:54:40.588  sign editor opened ... (stage: Amount)
14:54:40.842  submitting amount sign text: "64"
14:54:41.318  sign editor opened ... (stage: Price)
14:54:41.572  submitting price per item sign text: "1"
14:54:41.698  server opened menu id 4
14:54:41.698  Checking slot 4: Present(... kind: PackedIce ...)
14:54:41.699  Checking slot 6: Present(... CustomName: "Order aufgeben" ...)
14:54:41.700  clicking final confirmation slot 6
14:54:41.865  server closed container id 4
14:54:41.865  server moved from menu 4 to menu 5 after clicking slot 6
14:54:41.865  order confirmed; order flow complete
14:54:41.865  chat: [HugoSMP] Order erstellt.
```

The earlier amount/price-only run is retained as `order_flow_success.log`:

```text
14:43:14.261  sign editor opened ... (stage: Search)
14:43:14.513  submitting search sign text: "packed ice"
14:43:14.743  clicking result slot 0 to start amount/price signs
14:43:14.862  sign editor opened ... (stage: Amount)
14:43:15.115  submitting amount sign text: "64"
14:43:15.490  sign editor opened ... (stage: Price)
14:43:15.745  submitting price per item sign text: "1"
14:43:15.940  server opened menu id 4
14:43:15.941  Checking slot 4: Present(... kind: PackedIce ... "Anzahl: 64", "Preis pro Stück: $1" ...)
14:43:15.943  Checking slot 6: Present(... CustomName: "Order aufgeben" ...)
14:43:15.944  order flow complete
```

The previous sign-only run is retained as `sign_flow_update_success.log`:

```text
14:18:54.459  server opened menu id 1
14:18:54.670  server opened menu id 2
14:18:54.814  server closed container id 2
14:18:54.814  sign editor opened ... (slot: Front)
14:18:55.066  submitted sign text: "packed ice"
14:18:55.199  server opened menu id 3
14:18:55.219  Checking slot 0: Present(ItemStackData { kind: PackedIce, ... })
```

The original workaround run is retained as `sign_flow_success.log`:

```text
12:21:52.247  server opened menu id 1
12:21:52.347  server opened menu id 2
12:21:52.448  server closed container id 2
12:21:52.448  sign editor opened ... (front: true)
12:21:52.701  submitted sign text: "packed ice"
12:21:52.811  server opened menu id 3
12:21:52.846  Checking slot 0: Present(ItemStackData { kind: PackedIce, ... })
```

These runs prove:

- the server accepted all three sign texts,
- the bot was not kicked by ViaVersion,
- the server opened the results menu and then the amount/price signs,
- the final confirmation menu contains the requested item, amount, and price,
- clicking `Order aufgeben` creates the order and the server confirms it.

After the run, temporary heartbeat logging was downgraded from `info!` to
`trace!`, and the project still builds with `cargo build`.

---

## 6. Files involved

- [`src/main.rs`](src/main.rs) — sign stages, built-in sign packet, event handling, order flow, final confirmation click
- [`src/orders.rs`](src/orders.rs) — order amount/price, menu waiting, click handling, close detection, deadlock fix
- [`order_confirmation_success.log`](order_confirmation_success.log) — complete run through `Order erstellt.`
- [`order_flow_success.log`](order_flow_success.log) — amount/price flow up to the confirmation menu
- [`sign_flow_update_success.log`](sign_flow_update_success.log) — earlier sign-only run on updated Azalea
- [`sign_flow_success.log`](sign_flow_success.log) — original sign-only run with the custom packet

`src/sign.rs` and `vendor/azalea-chat/` were removed after updating Azalea.
`log.log` did not contain sign-editor or sign-update records, so it was
inconclusive for this feature. The live runs were necessary to prove the actual
packet behavior.

---

## 7. Current caveats

- The project now pins Azalea commit
  [`d3f0ed6`](https://github.com/azalea-rs/azalea/commit/d3f0ed613c07c9dcf6046271a6b721553ac39034),
  whose `ServerboundSignUpdate` and `ClientboundOpenSignEditor` already use the
  26.3 layout. The custom workaround has been deleted.
- The `rev = "..."` dependency is still an exact commit pin. It will not move
  on its own; update it manually when needed.
- The server's menu timing is variable, so the 2-second login delay and the
  40/100-tick waits are still somewhat environment-dependent.
- The final `Order aufgeben` confirmation **is** clicked automatically. Each
  successful run spends money and creates a real order.
- After the order was created, the server sent `set_player_team` packets that
  this Azalea revision could not decode. Those errors appeared after
  `Order erstellt.` and are not part of the sign or order flow.
- `cargo build` is clean after the amount/price and confirmation changes.

---

## 8. Sources

Protocol and Azalea sources:

- [Azalea pinned `ServerboundSignUpdate`](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-protocol/src/packets/game/s_sign_update.rs#L5-L10)
  — shows `pos, is_front_text, lines` in the pinned revision.
- [Azalea pinned protocol version](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-protocol/src/packets/mod.rs#L14-L15)
  — confirms the pinned revision identifies as 26.3.
- [Azalea's empty `open_sign_editor` handler](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-client/src/plugins/packet/game/mod.rs#L1279)
  — why the bot must send the update itself.
- [ViaVersion 26.2→26.3 sign rewriter](https://github.com/ViaVersion/ViaVersion/blob/a753197b3a923f290b2a87c5f731d84b94fc113a/common/src/main/java/com/viaversion/viaversion/protocols/v26_2to26_3/rewriter/BlockItemPacketRewriter26_3.java#L138-L151)
  — explicit field order for the 26.3 serverbound sign packet.
- [Azalea commit `a54a8bf`](https://github.com/azalea-rs/azalea/commit/a54a8bf86914914d35a57021c0b7d46406394a58)
  — actual upstream fix, titled "fixed ServerboundSignUpdate".
- [Azalea fixed `ServerboundSignUpdate`](https://github.com/azalea-rs/azalea/blob/a54a8bf86914914d35a57021c0b7d46406394a58/azalea-protocol/src/packets/game/s_sign_update.rs#L5-L16)
  — `lines` before `slot`, and `SignTextSlot::{Back = 0, Front = 1}`.
- [Azalea current `ServerboundSignUpdate`](https://github.com/azalea-rs/azalea/blob/d3f0ed613c07c9dcf6046271a6b721553ac39034/azalea-protocol/src/packets/game/s_sign_update.rs#L5-L12)
  — the built-in packet the project now uses.
- [Azalea current `ClientboundOpenSignEditor`](https://github.com/azalea-rs/azalea/blob/d3f0ed613c07c9dcf6046271a6b721553ac39034/azalea-protocol/src/packets/game/c_open_sign_editor.rs#L5-L11)
  — also uses `SignTextSlot`.
- [Azalea PR #405](https://github.com/azalea-rs/azalea/pull/405)
  — detailed writeup and regression test. It was closed unmerged, but its body
  says the test is based on Mojang's official 26.3 server report and `javap`.
- [Azalea PR #405 regression test](https://github.com/azalea-rs/azalea/blob/202db34d44dcf532e828e7869aacf3ba9a03b16b/azalea-protocol/tests/sign_update.rs#L8-L32)
  — expected serialized bytes and packet ID 62.
- [Azalea commit `276effe`](https://github.com/azalea-rs/azalea/commit/276effe48d562c3cdee3a9196b9ed3494a4f3318)
  — later fix that also changes `ClientboundOpenSignEditor` to `SignTextSlot`.

How Azalea serializes packets:

- [`ProtocolPacket` / `Packet` traits](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-protocol/src/packets/mod.rs#L41-L61)
- [`RawConnection::write`](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-client/src/plugins/connection.rs#L269-L284)
- [`NetworkConnection::write` / `write_raw`](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-client/src/plugins/connection.rs#L348-L367)
- [`serialize_packet`](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-protocol/src/write.rs#L32-L46)
- [`encode_to_network_packet`](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-protocol/src/write.rs#L81-L97)
- [`BlockPos` `AzBuf` implementation](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-core/src/position.rs#L1010-L1024)
- [`String` `AzBuf` implementation](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-buf/src/impls/extra.rs#L163-L169)
- [`VarInt` encoding](https://github.com/azalea-rs/azalea/blob/4e1b325e089efe137e23cf13522c335ea7907531/azalea-buf/src/impls/primitives.rs#L26-L50)

Official ground truth:

- Mojang's 26.3 server jar, specifically `ServerboundSignUpdatePacket` and its
  `STREAM_CODEC` (`javap`/decompiler output). The PR body above confirms this is
  what the upstream regression test used.
