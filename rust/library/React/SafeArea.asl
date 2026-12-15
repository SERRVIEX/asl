// The screen's safe area: what a phone's notch, rounded corners and home bar
// cover at each edge (CSS pixels; nothing on a PC), and the window's size. Frame finds both and sends them as they change
// (the phone turned, the window resized), so every component reads them live:
//
//     <SafeAreaProvider><App /></SafeAreaProvider>   // at the root (the insets need nothing else)
//     <SafeAreaView>...</SafeAreaView>               // content kept out of the notch (React.Native); held
//                                                    // sideways its left and right, upright its top and bottom
//     <SafeAreaView edges={["left", "right", "bottom"]}>   // the edges asked for (the home bar's bottom too)
//     const insets = useSafeAreaInsets();            // insets.top, right, bottom, left
//     const window = useWindowDimensions();          // window.width, height, landscape(): the screen in CSS pixels
//
// A screen's background fills the whole screen, under the notch; its content goes in a SafeAreaView. Always, a PC game
// too: built for a phone, it is right there already. See it as a phone with `-- --device=iphone-x`.
module React.SafeArea
{
    import { Tag, Store, Element } from React;
    import { useStore } from React.Hooks;
    import { Tailwind } from Tailwind;
    import { List } from System.Collections;

    /** What the notch, the corners and the home bar cover at each edge, in CSS pixels (0 on a PC). */
    public class SafeInsets
    {
        /** Covered at the left. */
        public left: double;

        /** Covered at the top. */
        public top: double;

        /** Covered at the right. */
        public right: double;

        /** Covered at the bottom. */
        public bottom: double;

        /**
         * @param left At the left.
         * @param top At the top.
         * @param right At the right.
         * @param bottom At the bottom.
         */
        public SafeInsets(left: double, top: double, right: double, bottom: double)
        {
            self.left = left;
            self.top = top;
            self.right = right;
            self.bottom = bottom;
        }
    }

    /** The window (on a phone, the screen) in CSS pixels. */
    public class WindowSize
    {
        /** Its width. */
        public width: double;

        /** Its height. */
        public height: double;

        /**
         * @param width Its width.
         * @param height Its height.
         */
        public WindowSize(width: double, height: double)
        {
            self.width = width;
            self.height = height;
        }

        /**
         * Held sideways: wider than tall.
         *
         * @returns Whether.
         */
        public function landscape(): bool { return self.width > self.height; }
    }

    /** The safe area and the window's size, as Frame sends them. */
    public static class SafeArea
    {
        /** The insets now: useSafeAreaInsets reads them in a component. */
        public static insets: Store<SafeInsets> = new Store<SafeInsets>(new SafeInsets(0.0, 0.0, 0.0, 0.0));

        /** The window's size now: useWindowDimensions reads it in a component. */
        public static window: Store<WindowSize> = new Store<WindowSize>(new WindowSize(1280.0, 720.0));

        /**
         * From the host, whenever they change.
         *
         * Not for apps.
         *
         * @param left Covered at the left.
         * @param top At the top.
         * @param right At the right.
         * @param bottom At the bottom.
         * @param width The window's width.
         * @param height Its height.
         */
        public static function set(left: double, top: double, right: double, bottom: double, width: double, height: double)
        {
            const was = SafeArea.insets.get();
            if (was.left != left || was.top != top || was.right != right || was.bottom != bottom)
            {
                SafeArea.insets.set(new SafeInsets(left, top, right, bottom));
            }
            const size = SafeArea.window.get();
            if (size.width != width || size.height != height) { SafeArea.window.set(new WindowSize(width, height)); }
            Tailwind.setWindow(width, height);
        }
    }

    /**
     * What the notch, the corners and the home bar cover at each edge, now.
     *
     * @returns The insets; the component renders again when they change.
     * @example
     * const insets = useSafeAreaInsets();
     * <View style={{ paddingTop: insets.top }} />
     */
    public function useSafeAreaInsets(): SafeInsets { return useStore(SafeArea.insets); }

    /**
     * The window (the screen) in CSS pixels, now.
     *
     * @returns Its size; the component renders again when it changes.
     * @example
     * const window = useWindowDimensions();
     * const wide = window.landscape();
     */
    public function useWindowDimensions(): WindowSize { return useStore(SafeArea.window); }

    /** What a SafeAreaProvider takes. */
    public type SafeAreaProviderProps = {
        /** The app. */
        children?: any[],
    };

    /**
     * The root of the safe area: here Frame gives the insets to everything, so it only holds its children.
     *
     * @example
     * <SafeAreaProvider><App /></SafeAreaProvider>
     */
    public function SafeAreaProvider({ children = null }: SafeAreaProviderProps): Tag
    {
        return Element.group(Element.kids(children));
    }
}
