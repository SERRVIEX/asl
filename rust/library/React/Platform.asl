// React Native's device APIs: Platform, Dimensions, PixelRatio, Appearance (useColorScheme) and AppState, as
// React Native has them. The host tells them what the device is and when it changes (a simulated phone is
// that phone: `-- --device=iphone-17` is iOS here):
//
//     Platform.OS                                   // "ios", "android", "windows", "macos", "linux", "web"
//     Platform.select({ ios: 12, android: 16, default: 14 })
//     Platform.constants.model                      // "iPhone17,1", "Pixel 10"
//     const { width, height } = Dimensions.get("window");    // or useWindowDimensions(); "screen": the whole display
//     PixelRatio.roundToNearestPixel(10.3)
//     const scheme = useColorScheme();               // "light" or "dark"
//     AppState.addEventListener("change", state => ...);     // "active", "inactive", "background"
module React.Native
{
    import { Store } from React;
    import { useStore } from React.Hooks;
    import { SafeArea } from React.SafeArea;
    import { Tailwind } from Tailwind;
    import { List } from System.Collections;
    import { Math } from System;

    /** What `addEventListener` and `addChangeListener` give back: `remove()` stops the listener. */
    public class EventSubscription
    {
        private undo: () => void;

        /**
         * @param undo What removing it does.
         */
        public EventSubscription(undo: () => void) { self.undo = undo; }

        /** Stops the listener (once; again does nothing). */
        public function remove() { if (self.undo != null) { const undo = self.undo; self.undo = null; undo(); } }
    }

    /** What the device is, as the host said. */
    public class DeviceFacts
    {
        /** "ios", "android", "windows", "macos", "linux" or "web". */
        public os: string = "windows";

        /** The system's version. */
        public version: string = "";

        /** The device's model: "iPhone17,1", "Pixel 10". */
        public model: string = "";

        /** A tablet. */
        public isPad: bool;

        /** A TV. */
        public isTV: bool;

        /** Device pixels per CSS pixel. */
        public pixelRatio: double = 1.0;

        /** How much bigger the person asked text to be. */
        public fontScale: double = 1.0;

        /** "light" or "dark": the app's choice, else the system's. */
        public colorScheme: string = "light";

        /** "active", "inactive" or "background". */
        public appState: string = "active";

        /**
         * The whole display in CSS pixels (Dimensions.get("screen")): 0 until the host says, then the window stands in.
         */
        public screenWidth: double;

        /** The whole display's height in CSS pixels. */
        public screenHeight: double;
    }

    /**
     * What the device is, kept as the host says. Apps read it through Platform, Dimensions, PixelRatio, Appearance and
     * AppState.
     */
    public static class Device
    {
        /** The facts now: `useStore(Device.facts, f => f.fontScale)` renders again when one changes. */
        public static facts: Store<DeviceFacts> = new Store<DeviceFacts>(new DeviceFacts());

        /**
         * From the host, without the model. Not for apps.
         *
         * @param os The system.
         * @param version Its version.
         * @param isPad A tablet.
         * @param isTV A TV.
         * @param pixelRatio Device pixels per CSS pixel.
         * @param fontScale The text scale.
         * @param colorScheme "light" or "dark".
         */
        public static function set(os: string, version: string, isPad: bool, isTV: bool, pixelRatio: double, fontScale: double, colorScheme: string)
        {
            Device.set(os, version, "", isPad, isTV, pixelRatio, fontScale, colorScheme);
        }

        /**
         * From the host: at start, and whenever one of them changes. Not for apps.
         *
         * @param os The system.
         * @param version Its version.
         * @param model The device's model.
         * @param isPad A tablet.
         * @param isTV A TV.
         * @param pixelRatio Device pixels per CSS pixel.
         * @param fontScale The text scale.
         * @param colorScheme "light" or "dark".
         */
        public static function set(os: string, version: string, model: string, isPad: bool, isTV: bool, pixelRatio: double, fontScale: double, colorScheme: string)
        {
            const was = Device.facts.get();
            const made = Device.copy(was);
            made.os = os;
            made.version = version;
            made.model = model;
            made.isPad = isPad;
            made.isTV = isTV;
            made.pixelRatio = pixelRatio;
            made.fontScale = fontScale;
            made.colorScheme = Appearance.chosen != "" ? Appearance.chosen : colorScheme;
            Appearance.system = colorScheme;
            const schemeChanged = made.colorScheme != was.colorScheme;
            Device.facts.set(made);
            Tailwind.setDevice(made.os, made.colorScheme);
            if (schemeChanged) { Appearance.tell(made.colorScheme); }
        }

        /**
         * The whole display's size in CSS pixels, from the host when it changes.
         *
         * Not for apps.
         *
         * @param width Its width.
         * @param height Its height.
         */
        public static function setScreen(width: double, height: double)
        {
            const was = Device.facts.get();
            if (was.screenWidth == width && was.screenHeight == height) { return; }
            const made = Device.copy(was);
            made.screenWidth = width;
            made.screenHeight = height;
            Device.facts.set(made);
            Tailwind.setDevice(made.os, made.colorScheme);
        }

        /**
         * From the host when the app goes to the back or comes to the front. Not for apps.
         *
         * @param state "active", "inactive" or "background".
         */
        public static function setAppState(state: string)
        {
            const was = Device.facts.get();
            if (was.appState == state) { return; }
            const made = Device.copy(was);
            made.appState = state;
            Device.facts.set(made);
            Tailwind.setDevice(made.os, made.colorScheme);
            AppState.tell(state);
        }

        /**
         * A copy to change and set. Not for apps.
         *
         * @param facts The facts.
         * @returns Their copy.
         */
        public static function copy(facts: DeviceFacts): DeviceFacts
        {
            const made = new DeviceFacts();
            made.os = facts.os;
            made.version = facts.version;
            made.model = facts.model;
            made.isPad = facts.isPad;
            made.isTV = facts.isTV;
            made.pixelRatio = facts.pixelRatio;
            made.fontScale = facts.fontScale;
            made.colorScheme = facts.colorScheme;
            made.appState = facts.appState;
            made.screenWidth = facts.screenWidth;
            made.screenHeight = facts.screenHeight;
            return made;
        }
    }

    // ---- Platform -------------------------------------------------------------------------------------

    /** One value a platform: `Platform.select({ ios: a, android: b, default: c })`; `native` is iOS's and Android's. */
    public type PlatformSelect<T> = {
        /** On iOS. */
        ios?: T,
        /** On Android. */
        android?: T,
        /** On Windows. */
        windows?: T,
        /** On macOS. */
        macos?: T,
        /** On Linux. */
        linux?: T,
        /** On the web. */
        web?: T,
        /** On a phone (iOS or Android), when it has no value of its own. */
        native?: T,
        /** Anywhere else. */
        default?: T,
    };

    /**
     * What React Native's Platform.constants has, the same on every platform here: the device's model ("iPhone17,1",
     * "Pixel 10", a PC's "GenericDevice"), the system's name and version, and what kind of device it is ("phone",
     * "pad", "tv", "desktop": iOS's interfaceIdiom, Android's uiMode).
     */
    public class PlatformConstants
    {
        /** The device's model: "iPhone17,1", "Pixel 10", a PC's "GenericDevice". */
        public model: string;

        /** The system's name: "iOS", "Android", "Windows", "macOS", "Linux". */
        public systemName: string;

        /** The system's version. */
        public osVersion: string;

        /** "phone", "pad", "tv" or "desktop". */
        public interfaceIdiom: string;

        /** Running under tests (false). */
        public isTesting: bool;

        /**
         * @param model The device's model.
         * @param systemName The system's name.
         * @param osVersion Its version.
         * @param interfaceIdiom The kind of device.
         */
        public PlatformConstants(model: string, systemName: string, osVersion: string, interfaceIdiom: string)
        {
            self.model = model;
            self.systemName = systemName;
            self.osVersion = osVersion;
            self.interfaceIdiom = interfaceIdiom;
        }
    }

    /**
     * Which system the app runs on, and a value for each.
     *
     * @example
     * const pad = Platform.select({ ios: 12, android: 16, default: 14 });
     * if (Platform.OS == "android") { ... }
     */
    public static class Platform
    {
        /** "ios", "android", "windows", "macos", "linux", "web". */
        public static OS: string { get { return Device.facts.get().os; } }

        /** The system's version: iOS's "18.2", Android's API level as text, a desktop's own. */
        public static version: string { get { return Device.facts.get().version; } }

        /** Whether it is a tablet (an iPad, an Android tablet). */
        public static isPad: bool { get { return Device.facts.get().isPad; } }

        /** Whether it is a TV. */
        public static isTV: bool { get { return Device.facts.get().isTV; } }

        /** The device's model, the system's name and version, the kind of device. */
        public static constants: PlatformConstants
        {
            get
            {
                const facts = Device.facts.get();
                const phone = facts.os == "ios" || facts.os == "android";
                const idiom = facts.isTV ? "tv" : facts.isPad ? "pad" : phone ? "phone" : "desktop";
                return new PlatformConstants(facts.model, facts.os, facts.version, idiom);
            }
        }

        /**
         * The value given for this platform, else for `native` on a phone, else `default`
         *
         * @param options A value for each platform: `{ ios, android, windows, macos, linux, web, native, default }`.
         * @returns This platform's.
         */
        public static function select<T>(options: PlatformSelect<T>): T
        {
            const os = Platform.OS;
            if (os == "ios" && options.ios != null) { return options.ios; }
            if (os == "android" && options.android != null) { return options.android; }
            if (os == "windows" && options.windows != null) { return options.windows; }
            if (os == "macos" && options.macos != null) { return options.macos; }
            if (os == "linux" && options.linux != null) { return options.linux; }
            if (os == "web" && options.web != null) { return options.web; }
            if ((os == "ios" || os == "android") && options.native != null) { return options.native; }
            return options.default;
        }
    }

    // ---- Dimensions and PixelRatio ----------------------------------------------------------------------

    /** A size in CSS pixels (React Native's dp), with the pixel ratio and the text scale. */
    public class ScaledSize
    {
        /** Its width, in CSS pixels. */
        public width: double;

        /** Its height, in CSS pixels. */
        public height: double;

        /** Device pixels per CSS pixel. */
        public scale: double;

        /** How much bigger the person asked text to be. */
        public fontScale: double;

        /**
         * @param width Its width.
         * @param height Its height.
         * @param scale The pixel ratio.
         * @param fontScale The text scale.
         */
        public ScaledSize(width: double, height: double, scale: double, fontScale: double)
        {
            self.width = width;
            self.height = height;
            self.scale = scale;
            self.fontScale = fontScale;
        }
    }

    /**
     * The window's and the display's size. In a component, useWindowDimensions renders again when it changes.
     *
     * @example
     * const { width, height } = Dimensions.get("window");
     */
    public static class Dimensions
    {
        private static listeners = new List<() => void>();

        /**
         * "window": the game's window (on a phone, the screen); "screen": the whole display it is on.
         *
         * @param dimension "window" or "screen".
         * @returns Its size, the pixel ratio and the text scale.
         */
        public static function get(dimension: string): ScaledSize
        {
            const window = SafeArea.window.get();
            const facts = Device.facts.get();
            if (dimension == "screen" && facts.screenWidth > 0.0)
            {
                return new ScaledSize(facts.screenWidth, facts.screenHeight, facts.pixelRatio, facts.fontScale);
            }
            return new ScaledSize(window.width, window.height, facts.pixelRatio, facts.fontScale);
        }

        /**
         * "change": told when the window turns or is resized, or the display changes.
         *
         * @param type "change".
         * @param handler Called when it changes.
         * @returns What removes it.
         */
        public static function addEventListener(type: string, handler: () => void): EventSubscription
        {
            Dimensions.listeners.add(handler);
            const unwatch = SafeArea.window.subscribe(() => { handler(); });
            let screen = Dimensions.get("screen");
            const unwatchScreen = Device.facts.subscribe(() => {
                const now = Dimensions.get("screen");
                if (now.width != screen.width || now.height != screen.height) { screen = now; handler(); }
            });
            return new EventSubscription(() => { Dimensions.listeners.remove(handler); unwatch(); unwatchScreen(); });
        }
    }

    /** Device pixels and CSS pixels. */
    public static class PixelRatio
    {
        /**
         * Device pixels per CSS pixel: 3 on an iPhone Pro, about 2.6 on a Pixel, the display scale on a PC.
         *
         * @returns The ratio.
         */
        public static function get(): double { return Device.facts.get().pixelRatio; }

        /**
         * How much bigger the person asked text to be.
         *
         * @returns The text scale (1 when not changed).
         */
        public static function getFontScale(): double { return Device.facts.get().fontScale; }

        /**
         * A size in CSS pixels as whole device pixels.
         *
         * @param layoutSize CSS pixels.
         * @returns Device pixels.
         */
        public static function getPixelSizeForLayoutSize(layoutSize: double): int { return Math.roundToInt((float)(layoutSize * PixelRatio.get())); }

        /**
         * A size moved to the nearest whole device pixel, back in CSS pixels.
         *
         * @param layoutSize CSS pixels.
         * @returns CSS pixels on a whole device pixel.
         */
        public static function roundToNearestPixel(layoutSize: double): double
        {
            const ratio = PixelRatio.get();
            return Math.round(layoutSize * ratio) / ratio;
        }
    }

    // ---- Appearance and useColorScheme ----------------------------------------------------------------

    /** What an Appearance listener hears. */
    public class AppearancePreferences
    {
        /** "light" or "dark". */
        public colorScheme: string;

        /**
         * @param colorScheme "light" or "dark".
         */
        public AppearancePreferences(colorScheme: string) { self.colorScheme = colorScheme; }
    }

    /** Light or dark: the system's, or the app's own choice over it. */
    public static class Appearance
    {
        /** What the system says: "light" or "dark". */
        public static system: string = "light";

        /** What the app chose instead: "light", "dark", or "" to follow the system. */
        public static chosen: string = "";
        private static listeners = new List<(preferences: AppearancePreferences) => void>();

        /**
         * "light" or "dark".
         *
         * @returns The scheme now.
         */
        public static function getColorScheme(): string { return Device.facts.get().colorScheme; }

        /**
         * The app's own choice over the system's: "light", "dark", or "unspecified" to follow the system again.
         *
         * @param scheme "light", "dark" or "unspecified".
         */
        public static function setColorScheme(scheme: string)
        {
            Appearance.chosen = scheme == "unspecified" || scheme == null ? "" : scheme;
            const facts = Device.copy(Device.facts.get());
            const now = Appearance.chosen != "" ? Appearance.chosen : Appearance.system;
            if (facts.colorScheme == now) { return; }
            facts.colorScheme = now;
            Device.facts.set(facts);
            Tailwind.setDevice(facts.os, facts.colorScheme);
            Appearance.tell(now);
        }

        /**
         * Hears the scheme change.
         *
         * @param listener Hears `{ colorScheme }`.
         * @returns What removes it.
         */
        public static function addChangeListener(listener: (preferences: AppearancePreferences) => void): EventSubscription
        {
            Appearance.listeners.add(listener);
            return new EventSubscription(() => { Appearance.listeners.remove(listener); });
        }

        /**
         * From the host when the system's scheme changes. Not for apps.
         *
         * @param scheme "light" or "dark".
         */
        public static function tell(scheme: string)
        {
            const preferences = new AppearancePreferences(scheme);
            foreach (const listener in Appearance.listeners.toList()) { listener(preferences); }
        }
    }

    /**
     * "light" or "dark", now: renders again when it changes.
     *
     * @returns The scheme.
     * @example
     * const dark = useColorScheme() == "dark";
     */
    public function useColorScheme(): string { return useStore(Device.facts, f => f.colorScheme); }

    // ---- AppState -------------------------------------------------------------------------------------

    /**
     * Whether the app is in front, and when that changes: pause a game in the background.
     *
     * @example
     * useEffect(() => {
     *     const sub = AppState.addEventListener("change", s => { if (s != "active") { pause(); } });
     *     return () => { sub.remove(); };
     * }, []);
     */
    public static class AppState
    {
        private static listeners = new List<(state: string) => void>();

        /** "active" (in front, focused), "inactive" (shown, not focused), "background". */
        public static currentState: string { get { return Device.facts.get().appState; } }

        /** Whether the app state is known (always). */
        public static isAvailable: bool { get { return true; } }

        /**
         * "change": told the new state each time it moves.
         *
         * @param type "change".
         * @param listener Hears the new state.
         * @returns What removes it.
         */
        public static function addEventListener(type: string, listener: (state: string) => void): EventSubscription
        {
            AppState.listeners.add(listener);
            return new EventSubscription(() => { AppState.listeners.remove(listener); });
        }

        /**
         * From the host. Not for apps.
         *
         * @param state The new state.
         */
        public static function tell(state: string)
        {
            foreach (const listener in AppState.listeners.toList()) { listener(state); }
        }
    }
}
