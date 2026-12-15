// Keyboard, mouse and gamepad input shared by the app. A focused control gets first choice.
// useKey(Key.GamepadY, openInventory, 2) binds player two. Omitting the player binds all players.
module React.Input
{
    import { Store, Screens, Events } from React;
    import { Ref, useRef, useEffect, useStore } from React.Hooks;
    import { Map } from System.Collections;

    /** One shortcut in a doubly linked list. The newest binding is the head and previous points to older bindings. */
    public class KeyBinding
    {
        public code: int;
        public table: KeyTable;
        public handler: Ref<Events.Handler>;
        public previous: KeyBinding?;
        public next: KeyBinding?;

        public KeyBinding(code: int, table: KeyTable, handler: Ref<Events.Handler>)
        {
            self.code = code;
            self.table = table;
            self.handler = handler;
        }
    }

    /** Shortcut heads and held states indexed by key code. Player zero owns the shared table. */
    public class KeyTable
    {
        public heads: KeyBinding[] = new KeyBinding[KeyCode.count()];
        public down: bool[] = new bool[KeyCode.count()];
        public bindings: int = 0;
        public heldCount: int = 0;
        public player: int;

        public KeyTable(player: int) { self.player = player; }
    }

    /** Host entry points for useKey and isKeyHeld. */
    public static class Keys
    {
        private static shared = new KeyTable(0);
        private static players = new Map<int, KeyTable>();
        // Count players holding each button so a shared query never has to scan the player tables.
        private static heldBy = new int[KeyCode.count()];

        private static bindings = new Map<int, KeyBinding>();
        private static next: int = 0;

        private static function forPlayer(player: int): KeyTable
        {
            const found = Keys.players.getOr(player, null);
            if (found != null) { return found; }
            const table = new KeyTable(player);
            Keys.players.set(player, table);
            return table;
        }

        @Inline
        private static function valid(code: int, player: int): bool
        {
            return player == 0 ? code > 0 && code < KeyCode.count()
                : player > 0 && code >= KeyCode.gamepadFirst() && code <= KeyCode.gamepadLast();
        }

        /** Register a key. Zero selects the shared table. */
        public static function add(key: Key, handler: Ref<Events.Handler>, player: int = 0): int
        {
            const code = (int)key;
            if (!Keys.valid(code, player)) { return 0; }
            const table = player == 0 ? Keys.shared : Keys.forPlayer(player);
            const binding = new KeyBinding(code, table, handler);
            binding.previous = table.heads[code];
            if (binding.previous != null) { binding.previous.next = binding; }
            table.heads[code] = binding;
            table.bindings++;
            const id = ++Keys.next;
            Keys.bindings.set(id, binding);
            return id;
        }

        /** Unlink a handler in constant time even when a newer screen hides it. */
        public static function remove(id: int)
        {
            const binding = Keys.bindings.getOr(id, null);
            if (binding == null) { return; }
            Keys.bindings.removeKey(id);
            const table = binding.table;
            table.bindings--;
            if (binding.next == null) { table.heads[binding.code] = binding.previous; }
            else { binding.next.previous = binding.previous; }
            if (binding.previous != null) { binding.previous.next = binding.next; }
            if (table.player > 0 && table.bindings == 0 && table.heldCount == 0) { Keys.players.removeKey(table.player); }
        }

        private static function invoke(head: KeyBinding?): bool
        {
            let binding = head;
            while (binding != null)
            {
                if (binding.handler.value != null)
                {
                    binding.handler.value();
                    return true;
                }
                binding = binding.previous;
            }
            return false;
        }

        private static function fireShared(code: int): bool
        {
            if ((code == (int)Key.Escape || code == (int)Key.GamepadB) && React.Native.BackHandler.fire()) { return true; }
            return Keys.invoke(Keys.shared.heads[code]);
        }

        // Ignore duplicate transitions so one release balances one press even after key repeats.
        private static function setPlayer(table: KeyTable, code: int, down: bool)
        {
            if (table.down[code] == down) { return; }
            table.down[code] = down;
            const change = down ? 1 : -1;
            table.heldCount = table.heldCount + change;
            Keys.heldBy[code] = Keys.heldBy[code] + change;
        }

        /**
         * Track held state even when the focused control consumed the input. For an allowed press,
         * try the player's binding first, then the shared back handler and shortcuts.
         */
        public static function dispatch(id: int, player: int, down: bool, repeat: bool, allow: bool): bool
        {
            if (!Keys.valid(id, player)) { return false; }
            if (player == 0)
            {
                if (!repeat) { Keys.shared.down[id] = down; }
            }
            else
            {
                const table = down && !repeat ? Keys.forPlayer(player) : Keys.players.getOr(player, null);
                if (table != null)
                {
                    if (!repeat) { Keys.setPlayer(table, id, down); }
                    if (down && allow && Keys.invoke(table.heads[id])) { return true; }
                }
            }
            return down && allow && Keys.fireShared(id);
        }

        /** Forget the device's holds on disconnect. Bindings survive reconnection. */
        public static function releasePlayer(player: int)
        {
            const table = Keys.players.getOr(player, null);
            if (table == null) { return; }
            for (let i = KeyCode.gamepadFirst(); i <= KeyCode.gamepadLast() && table.heldCount > 0; i++)
            {
                if (table.down[i]) { Keys.setPlayer(table, i, false); }
            }
            if (table.bindings == 0) { Keys.players.removeKey(player); }
        }

        /** Fire a shared shortcut without changing holds, for example a system back request. */
        public static function fire(key: Key): bool
        {
            const code = (int)key;
            return Keys.valid(code, 0) && Keys.fireShared(code);
        }

        /** Read one player's state or the combined state of all devices. */
        public static function isHeld(key: Key, player: int): bool
        {
            const code = (int)key;
            if (!Keys.valid(code, player)) { return false; }
            if (player == 0) { return Keys.shared.down[code] || Keys.heldBy[code] > 0; }
            const table = Keys.players.getOr(player, null);
            return table != null && table.down[code];
        }
    }

    /** Read a held key. Omit player to query all devices. */
    public function isKeyHeld(key: Key, player: int = 0): bool { return Keys.isHeld(key, player); }

    /**
     * Bind a shortcut while mounted. The newest active handler for this player gets the first chance.
     * @param key A keyboard key, mouse button, wheel direction or gamepad control.
     * @param handler The latest render's callback.
     * @param player Gamepad player number starting at one. Zero listens to all devices.
     * @example
     * useKey(Key.GamepadA, confirmPlayerTwo, 2);
     * useKey(Key.I, openInventory);
     * useKey(Key.Mouse4, goBack);
     */
    public function useKey(key: Key, handler: Events.Handler, player: int = 0)
    {
        // A new callback must keep its place in the shortcut list across renders.
        const latest = useRef<Events.Handler>(handler);
        latest.value = handler;
        useEffect(() => {
            const id = Keys.add(key, latest, player);
            return () => { Keys.remove(id); };
        }, [key, player]);
    }

    /** Input device, connected gamepads and the preferred prompt style. */
    public static class Devices
    {
        /** The most recently used device, reported by the host. */
        public static current: Store<string> = new Store<string>("mouse");

        /** Number of connected gamepads. */
        public static gamepads: Store<int> = new Store<int>(0);

        /** The prompt override selected by the user. "auto" follows the active device. */
        public static mode: Store<string> = new Store<string>("auto");

        /** Gamepad button labels for Xbox, PlayStation or Nintendo. */
        public static padLayout: Store<string> = new Store<string>("xbox");

        /**
         * Update the active input device from the host.
         * @param device "mouse", "touch", "keyboard" or "gamepad".
         */
        public static function use(device: string)
        {
            if (Devices.current.get() != device) { Devices.current.set(device); }
        }

        /**
         * Update gamepad availability from the host.
         * @param count Number of connected gamepads.
         * @param layout Button layout, or an empty string to keep the previous layout.
         */
        public static function connected(count: int, layout: string)
        {
            if (Devices.gamepads.get() != count) { Devices.gamepads.set(count); }
            if (layout.length > 0 && Devices.padLayout.get() != layout) { Devices.padLayout.set(layout); }
        }

        /**
         * A settings screen's choice: "auto", or "keyboard", "mouse", "touch", "gamepad" to hold the UI to it (a player
         * who chose keyboard keeps its prompts with a gamepad plugged in).
         *
         * @param mode "auto", "keyboard", "mouse", "touch" or "gamepad".
         */
        public static function force(mode: string)
        {
            Devices.mode.set(mode);
            Screens.request({ op: "input", mode: mode });
        }
    }

    /**
     * The ring drawn round what has the focus while keys or a gamepad steer (every control, every component). A
     * Pressable with a `focusedStyle` shows its focus its own way.
     */
    public static class FocusRing
    {
        /**
         * @param color The colour: "#4af".
         */
        public static function color(color: string) { Screens.request({ op: "focusRing", color: color }); }
    }

    /**
     * What the person drives the UI with now; the component renders again when it changes.
     *
     * @returns "mouse", "touch", "keyboard" or "gamepad".
     * @example
     * const pad = useInputDevice() == "gamepad";
     */
    public function useInputDevice(): string { return useStore(Devices.current); }

    /**
     * Whether a gamepad is connected.
     *
     * @returns Whether.
     */
    public function useGamepadConnected(): bool { return useStore(Devices.gamepads, n => n > 0); }

    /**
     * What the gamepad's buttons look like ("xbox", "playstation", "nintendo"), from the one connected.
     *
     * @returns "xbox", "playstation" or "nintendo".
     */
    public function useGamepadLayout(): string { return useStore(Devices.padLayout); }

    /**
     * "auto", or the device the UI is held to (Devices.force).
     *
     * @returns The mode.
     */
    public function useInputMode(): string { return useStore(Devices.mode); }
}
