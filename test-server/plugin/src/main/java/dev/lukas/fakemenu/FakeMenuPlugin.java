package dev.lukas.fakemenu;

import java.util.List;
import net.kyori.adventure.text.Component;
import net.kyori.adventure.text.format.NamedTextColor;
import net.kyori.adventure.text.format.TextDecoration;
import org.bukkit.Bukkit;
import org.bukkit.Material;
import org.bukkit.block.Block;
import org.bukkit.block.Sign;
import org.bukkit.command.Command;
import org.bukkit.command.CommandSender;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.Listener;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.event.inventory.InventoryDragEvent;
import org.bukkit.event.inventory.InventoryType;
import org.bukkit.inventory.Inventory;
import org.bukkit.inventory.InventoryHolder;
import org.bukkit.inventory.ItemStack;
import org.bukkit.inventory.meta.ItemMeta;
import org.bukkit.plugin.java.JavaPlugin;

/**
 * Small GUI test plugin:
 * - /fakemenu   -> 9x3 chest GUI with named items; slot 1 opens a second GUI
 * - /fakeanvil  -> anvil GUI (all clicks cancelled)
 * - /opensign   -> opens the sign editor for the sign the player is looking at
 *
 * All commands accept a player name, @a, or *.
 */
public final class FakeMenuPlugin extends JavaPlugin implements Listener {

    @Override
    public void onEnable() {
        getServer().getPluginManager().registerEvents(this, this);
        for (String name : List.of("fakemenu", "fakeanvil", "opensign")) {
            if (getCommand(name) != null) {
                getCommand(name).setExecutor(this);
            }
        }
        getLogger().info("GUI test plugin enabled: /fakemenu, /fakeanvil, /opensign");
    }

    @Override
    public boolean onCommand(CommandSender sender, Command command, String label, String[] args) {
        return switch (command.getName()) {
            case "fakeanvil" -> handleAnvil(sender, args);
            case "opensign" -> handleSign(sender, args);
            default -> handleMenu(sender, args);
        };
    }

    private boolean handleMenu(CommandSender sender, String[] args) {
        List<Player> targets = targetsOrUsage(sender, args, "/fakemenu [player|@a|*]");
        if (targets.isEmpty()) {
            return true;
        }
        for (Player player : targets) {
            openMenu(player);
        }
        report(sender, targets, "Opened fake menu for ");
        return true;
    }

    private boolean handleAnvil(CommandSender sender, String[] args) {
        List<Player> targets = targetsOrUsage(sender, args, "/fakeanvil [player|@a|*]");
        if (targets.isEmpty()) {
            return true;
        }
        for (Player player : targets) {
            openAnvil(player);
        }
        report(sender, targets, "Opened fake anvil for ");
        return true;
    }

    private boolean handleSign(CommandSender sender, String[] args) {
        List<Player> targets = targetsOrUsage(sender, args, "/opensign [player|@a|*]");
        if (targets.isEmpty()) {
            return true;
        }
        int opened = 0;
        for (Player player : targets) {
            if (openSignEditor(player)) {
                opened++;
            }
        }
        if (opened > 0) {
            sender.sendMessage(Component.text(
                    "Opened sign editor for " + opened + " player(s).",
                    NamedTextColor.GREEN
            ));
        }
        return true;
    }

    private List<Player> targetsOrUsage(CommandSender sender, String[] args, String usage) {
        if (args.length == 0) {
            if (sender instanceof Player player) {
                return List.of(player);
            }
            sender.sendMessage(Component.text("Usage: " + usage, NamedTextColor.RED));
            return List.of();
        }
        List<Player> targets = resolvePlayers(sender, args[0]);
        if (targets.isEmpty()) {
            sender.sendMessage(Component.text(
                    "No matching online players for: " + args[0],
                    NamedTextColor.RED
            ));
        }
        return targets;
    }

    private void report(CommandSender sender, List<Player> targets, String prefix) {
        if (sender instanceof Player player
                && targets.size() == 1
                && targets.get(0).equals(player)) {
            return;
        }
        sender.sendMessage(Component.text(
                prefix + targets.size() + " player(s).",
                NamedTextColor.GREEN
        ));
    }

    private void openMenu(Player player) {
        player.openInventory(createMenu());
        getLogger().info("Opened fake menu for " + player.getName());
    }

    private void openSecondMenu(Player player) {
        player.openInventory(createSecondMenu());
        getLogger().info("Opened fake menu #2 for " + player.getName());
    }

    private void openAnvil(Player player) {
        player.openInventory(createAnvil());
        getLogger().info("Opened fake anvil for " + player.getName());
    }

    private boolean openSignEditor(Player player) {
        Block target = player.getTargetBlockExact(6);
        if (target == null || !(target.getState() instanceof Sign sign)) {
            player.sendMessage(Component.text(
                    "Look at a sign within 6 blocks, then run /opensign.",
                    NamedTextColor.RED
            ));
            return false;
        }
        player.openSign(sign);
        getLogger().info("Opened sign editor for " + player.getName() + " at " + target.getLocation());
        return true;
    }

    private List<Player> resolvePlayers(CommandSender sender, String selector) {
        if (selector.equals("*") || selector.equalsIgnoreCase("all")) {
            return List.copyOf(Bukkit.getOnlinePlayers());
        }
        try {
            List<Player> selected = Bukkit.selectEntities(sender, selector).stream()
                    .filter(entity -> entity instanceof Player)
                    .map(entity -> (Player) entity)
                    .toList();
            if (!selected.isEmpty()) {
                return selected;
            }
        } catch (IllegalArgumentException ignored) {
            // Not a selector; fall back to exact player name.
        }
        Player exact = Bukkit.getPlayerExact(selector);
        return exact == null ? List.of() : List.of(exact);
    }

    private Inventory createMenu() {
        FakeMenuHolder holder = new FakeMenuHolder();
        Inventory inventory = Bukkit.createInventory(
                holder,
                27,
                Component.text("Fake Menu", NamedTextColor.DARK_GRAY)
        );
        holder.setInventory(inventory);

        // Interactable button: slot 1 opens a second container.
        inventory.setItem(1, item(Material.STONE_BUTTON, 1, "Open Second Menu", NamedTextColor.GOLD,
                "Click to open a second container."));

        inventory.setItem(10, item(Material.DIAMOND, 16, "Diamonds", NamedTextColor.AQUA,
                "A normal stack in a fake menu."));
        inventory.setItem(11, item(Material.EMERALD, 8, "Emeralds", NamedTextColor.GREEN,
                "Clicking this must not move it."));
        inventory.setItem(12, item(Material.GOLD_INGOT, 4, "Gold", NamedTextColor.GOLD,
                "The server cancels every click."));
        inventory.setItem(14, item(Material.IRON_SWORD, 1, "Test Sword", NamedTextColor.RED,
                "Named item, no enchantments."));
        inventory.setItem(15, item(Material.BREAD, 12, "Bread", NamedTextColor.YELLOW,
                "Stack size 12."));
        inventory.setItem(16, item(Material.ENDER_PEARL, 3, "Ender Pearls", NamedTextColor.LIGHT_PURPLE,
                "Right-click should do nothing."));

        return inventory;
    }

    private Inventory createSecondMenu() {
        FakeMenu2Holder holder = new FakeMenu2Holder();
        Inventory inventory = Bukkit.createInventory(
                holder,
                27,
                Component.text("Fake Menu 2", NamedTextColor.DARK_GREEN)
        );
        holder.setInventory(inventory);

        // Slot 1 goes back to the first menu, mirroring the forward button.
        inventory.setItem(1, item(Material.BARRIER, 1, "Back to Menu 1", NamedTextColor.RED,
                "Click to reopen the first container."));

        inventory.setItem(10, item(Material.NETHERITE_INGOT, 2, "Second Menu Item", NamedTextColor.AQUA,
                "This is a different container title."));
        inventory.setItem(11, item(Material.SHIELD, 1, "Shield", NamedTextColor.BLUE,
                "Second-menu item."));
        inventory.setItem(15, item(Material.ENDER_EYE, 4, "Ender Eyes", NamedTextColor.LIGHT_PURPLE,
                "Second-menu item."));

        return inventory;
    }

    private Inventory createAnvil() {
        FakeAnvilHolder holder = new FakeAnvilHolder();
        Inventory inventory = Bukkit.createInventory(
                holder,
                InventoryType.ANVIL,
                Component.text("Fake Anvil", NamedTextColor.DARK_GRAY)
        );
        holder.setInventory(inventory);
        inventory.setItem(0, item(Material.IRON_SWORD, 1, "Anvil Input", NamedTextColor.YELLOW,
                "Fake anvil: clicks are cancelled."));
        return inventory;
    }

    private ItemStack item(Material material, int amount, String name, NamedTextColor color, String... lore) {
        ItemStack stack = new ItemStack(material, amount);
        ItemMeta meta = stack.getItemMeta();
        meta.customName(Component.text(name, color).decoration(TextDecoration.ITALIC, false));
        meta.lore(List.of(lore).stream()
                .map(line -> Component.text(line, NamedTextColor.GRAY)
                        .decoration(TextDecoration.ITALIC, false))
                .toList());
        stack.setItemMeta(meta);
        return stack;
    }

    @EventHandler
    public void onInventoryClick(InventoryClickEvent event) {
        if (event.getView().getTopInventory().getHolder() instanceof BaseFakeHolder holder) {
            event.setCancelled(true);
            if (!(event.getWhoClicked() instanceof Player player)) {
                return;
            }

            // Button slots: open the other container on the next tick. This makes
            // the click -> open-screen packet sequence easy to observe in a logger.
            if (holder instanceof FakeMenuHolder && event.getRawSlot() == 1) {
                getLogger().info(player.getName() + " clicked menu button -> fake menu #2");
                player.sendActionBar(Component.text("Opening second menu...", NamedTextColor.GOLD));
                getServer().getScheduler().runTask(this, () -> openSecondMenu(player));
                return;
            }
            if (holder instanceof FakeMenu2Holder && event.getRawSlot() == 1) {
                getLogger().info(player.getName() + " clicked back button -> fake menu #1");
                player.sendActionBar(Component.text("Returning to first menu...", NamedTextColor.RED));
                getServer().getScheduler().runTask(this, () -> openMenu(player));
                return;
            }

            getLogger().info(player.getName() + " clicked " + holder.kind()
                    + " slot " + event.getRawSlot());
            player.sendActionBar(Component.text(
                    holder.kind() + ": click ignored",
                    NamedTextColor.GRAY
            ));
        }
    }

    @EventHandler
    public void onInventoryDrag(InventoryDragEvent event) {
        if (event.getView().getTopInventory().getHolder() instanceof BaseFakeHolder) {
            event.setCancelled(true);
        }
    }

    private abstract static class BaseFakeHolder implements InventoryHolder {
        private Inventory inventory;

        void setInventory(Inventory inventory) {
            this.inventory = inventory;
        }

        abstract String kind();

        @Override
        public Inventory getInventory() {
            return inventory;
        }
    }

    private static final class FakeMenuHolder extends BaseFakeHolder {
        @Override
        String kind() {
            return "fake-menu";
        }
    }

    private static final class FakeMenu2Holder extends BaseFakeHolder {
        @Override
        String kind() {
            return "fake-menu-2";
        }
    }

    private static final class FakeAnvilHolder extends BaseFakeHolder {
        @Override
        String kind() {
            return "fake-anvil";
        }
    }
}
