// React Native's other components and APIs, built from the native ones as React Native builds most of its own:
// ActivityIndicator, ImageBackground, TouchableHighlight, TouchableWithoutFeedback, SectionList, RefreshControl,
// KeyboardAvoidingView, StatusBar; Alert, Keyboard, Linking, Vibration, Clipboard, Share, BackHandler, PanResponder,
// LayoutAnimation, AccessibilityInfo. What needs the device goes to the host as a request (Screens.request) and comes
// back through the host's glue (ASLUI).
module React.Native
{
    import { Tag, Screens, Events, Store, Element, Components, GestureResponderEvent } from React;
    import { useState, useCallback, useStore } from React.Hooks;
    import { SafeArea } from React.SafeArea;
    import { Tailwind } from Tailwind;
    import { List } from System.Collections;
    import { Math, Promise, setTimeout, clearTimeout } from System;

    // ---- ActivityIndicator --------------------------------------------------------------------------------

    /** What an ActivityIndicator takes. */
    public type ActivityIndicatorProps = {
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** Tailwind classes (`"p-4 bg-white rounded-lg"`); `style` wins over them. */
        className?: string,
        /** Turning (true); stopped it is hidden, unless `hidesWhenStopped` is false. */
        animating?: bool,
        /** The colour of its turning part (#999999). */
        color?: string,
        /** "small" (20), "large" (36), or a size in pixels. */
        size?: any,
        /** Hidden while not `animating` (true). */
        hidesWhenStopped?: bool,
    };

    /**
     * A spinner: "small" (20), "large" (36) or a size in pixels.
     *
     * @example
     * <ActivityIndicator size="large" color="#fff" />
     */
    public function ActivityIndicator({ style = null, className = "", animating = true, color = "#999999", size = "small", hidesWhenStopped = true }: ActivityIndicatorProps): Tag
    {
        let side = 20.0;
        if (size is string named) { side = named == "large" ? 36.0 : 20.0; }
        else { const given: double = size; side = given; }
        const box: any = { width: side, height: side, alignItems: "center", justifyContent: "center" };
        if (!animating && hidesWhenStopped) { return View({ style: [box, style], className }); }
        // As React Native for the web draws it: a faint ring, a quarter of it in the colour turning round it
        const faint = color.length == 7 && color.startsWith("#") ? color + "33" : color;
        const arc = Svg([
            { circle: [12, 12, 10.5], stroke: faint, strokeWidth: 3, fill: "none" },
            { d: "M12 1.5 A10.5 10.5 0 0 1 22.5 12", stroke: color, strokeWidth: 3, fill: "none" },
        ], { style: { width: side, height: side } });
        const spin: any = animating ? { rotate: 360, duration: 0.8, loop: true, easing: "linear" } : null;
        return View({ style: [box, style], className, animate: spin, children: [arc] });
    }

    // ---- ImageBackground ----------------------------------------------------------------------------------

    /** What an ImageBackground takes. */
    public type ImageBackgroundProps = {
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** Tailwind classes (`"p-4 bg-white rounded-lg"`); `style` wins over them. */
        className?: string,
        /** The picture's own style (its opacity, its corners). */
        imageStyle?,
        /** The picture: a texture's path or a sprite ("ui/hud::panel"). */
        source?: string,
        /** How the picture fills the box: "cover" (the default), "contain", "stretch", "center". */
        resizeMode?: string,
        /** What is inside it. */
        children?: any[],
    };

    /**
     * A picture behind its children, filling the box.
     *
     * @example
     * <ImageBackground source="ui/menu::sky" style={{ flex: 1 }}><Title /></ImageBackground>
     */
    public function ImageBackground({ style = null, className = "", imageStyle = null, source = "", resizeMode = "cover", children = null }: ImageBackgroundProps): Tag
    {
        const fill: any = { position: "absolute", left: 0, top: 0, right: 0, bottom: 0 };
        const picture = Image({ source, resizeMode, style: [fill, imageStyle] });
        return View({ style: [{ position: "relative" }, style], className, children: [picture, children] });
    }

    // ---- touchables ---------------------------------------------------------------------------------------

    /** What a TouchableWithoutFeedback takes: React Native's (a View's, and its press props). */
    public type TouchableWithoutFeedbackProps = ViewProps & {
        /** How long, in milliseconds, a press is held to be a long press (500). */
        delayLongPress?: int,
        /** How long, in milliseconds, before `onPressIn`. */
        delayPressIn?: int,
        /** How long, in milliseconds, before `onPressOut`. */
        delayPressOut?: int,
        /** Greyed out, and pressing it does nothing. */
        disabled?: bool,
        /** Held for `delayLongPress` milliseconds (and then no `onPress`). */
        onLongPress?: Events.GestureHandler,
        /** Pressed: a tap, a click, or Enter / a gamepad's A while it has the focus: `e.nativeEvent.locationX`. */
        onPress?: Events.GestureHandler,
        /** A press starts on it. */
        onPressIn?: Events.GestureHandler,
        /** The press lets go (on it or not). */
        onPressOut?: Events.GestureHandler,
        /** How far a held press may leave it and still be one: `10`, or `{ top: 20, bottom: 20 }`. */
        pressRetentionOffset?: any,
        /** iOS: a scroll view cannot take its press. */
        rejectResponderTermination?: bool,
        /** Android: no sound on a press. */
        touchSoundDisabled?: bool,
    };

    /** Presses with nothing shown for them. */
    public function TouchableWithoutFeedback({
        disabled = false, delayLongPress = 500, onPress = null, onLongPress = null, onPressIn = null, onPressOut = null,
        onFocus = null, onBlur = null, onLayout = null, children = null,
    }: TouchableWithoutFeedbackProps): Tag
    {
        return Pressable({ disabled, delayLongPress, onPress, onLongPress, onPressIn, onPressOut, onFocus, onBlur, onLayout, children });
    }

    /** What a TouchableHighlight takes: React Native's (a View's, its press props, and its underlay). */
    public type TouchableHighlightProps = ViewProps & {
        /** How long, in milliseconds, a press is held to be a long press (500). */
        delayLongPress?: int,
        /** How long, in milliseconds, before `onPressIn`. */
        delayPressIn?: int,
        /** How long, in milliseconds, before `onPressOut`. */
        delayPressOut?: int,
        /** Greyed out, and pressing it does nothing. */
        disabled?: bool,
        /** Held for `delayLongPress` milliseconds (and then no `onPress`). */
        onLongPress?: Events.GestureHandler,
        /** Pressed: a tap, a click, or Enter / a gamepad's A while it has the focus: `e.nativeEvent.locationX`. */
        onPress?: Events.GestureHandler,
        /** A press starts on it. */
        onPressIn?: Events.GestureHandler,
        /** The press lets go (on it or not). */
        onPressOut?: Events.GestureHandler,
        /** How far a held press may leave it and still be one: `10`, or `{ top: 20, bottom: 20 }`. */
        pressRetentionOffset?: any,
        /** iOS: a scroll view cannot take its press. */
        rejectResponderTermination?: bool,
        /** Android: no sound on a press. */
        touchSoundDisabled?: bool,
        /** How see-through its content is while held (0.85). */
        activeOpacity?: double,
        /** The underlay goes: the press let go. */
        onHideUnderlay?: Events.Handler,
        /** The underlay shows: a press began. */
        onShowUnderlay?: Events.Handler,
        /** The colour that shows through while it is held (black). */
        underlayColor?: string,
    };

    /**
     * While held, the underlay color shows through its content, dimmed to `activeOpacity`. A component with state of
     * its own: made through Components.use (React.Native's functions are otherwise made as plain tags).
     */
    public function TouchableHighlight({
        key = "", style = null, className = "", underlayColor = "black", activeOpacity = 0.85, disabled = false, delayLongPress = 500,
        onPress = null, onLongPress = null, onPressIn = null, onPressOut = null, onShowUnderlay = null, onHideUnderlay = null,
        children = null,
    }: TouchableHighlightProps): Tag
    {
        const styled = classed(style, className);
        return Components.use("TouchableHighlight", key, () => TouchableHighlightBody(styled, underlayColor, activeOpacity, disabled,
            delayLongPress, onPress, onLongPress, onPressIn, onPressOut, onShowUnderlay, onHideUnderlay, children));
    }

    private function TouchableHighlightBody(style, underlayColor: string, activeOpacity: double, disabled: bool, delayLongPress: int,
        onPress: Events.GestureHandler, onLongPress: Events.GestureHandler, onPressIn: Events.GestureHandler, onPressOut: Events.GestureHandler,
        onShowUnderlay: Events.Handler, onHideUnderlay: Events.Handler, children: any[]): Tag
    {
        const pressed = useState(false);
        const pressIn = useCallback((e: GestureResponderEvent) => {
            pressed.set(true);
            if (onShowUnderlay != null) { onShowUnderlay(); }
            if (onPressIn != null) { onPressIn(e); }
        }, [onPressIn, onShowUnderlay]);
        const pressOut = useCallback((e: GestureResponderEvent) => {
            pressed.set(false);
            if (onHideUnderlay != null) { onHideUnderlay(); }
            if (onPressOut != null) { onPressOut(e); }
        }, [onPressOut, onHideUnderlay]);
        const under: any = pressed.value ? { backgroundColor: underlayColor } : null;
        const dim: any = { opacity: pressed.value ? activeOpacity : 1.0 };
        return Pressable({ style: [style, under], disabled, delayLongPress, onPress, onLongPress, onPressIn: pressIn, onPressOut: pressOut,
            children: [View({ style: dim, children })] });
    }

    // ---- SectionList --------------------------------------------------------------------------------------

    /** What a SectionList takes. */
    public type SectionListProps = {
        /** The sections: `{ title, data: [...] }` (any other fields too; `key` keys the section). */
        sections: any[],
        /** Makes a row: `info => <Row item={info.item} />` with `{ item, index, section }`. */
        renderItem: (info: any) => Tag,
        /** Makes a section's header from `{ section }`. */
        renderSectionHeader?: (info: any) => Tag,
        /** Makes a section's footer from `{ section }`. */
        renderSectionFooter?: (info: any) => Tag,
        /** A row's key from its item and index; otherwise the item's `key`, its `id`, or its index. */
        keyExtractor?: (item: any, index: int) => string,
        /** Drawn between the rows of a section. */
        ItemSeparatorComponent?: () => Tag,
        /** Drawn between sections. */
        SectionSeparatorComponent?: () => Tag,
        /** Drawn above everything. */
        ListHeaderComponent?: Tag,
        /** Drawn below everything. */
        ListFooterComponent?: Tag,
        /** Drawn when no section has a row. */
        ListEmptyComponent?: Tag,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** Tailwind classes (`"p-4 bg-white rounded-lg"`); `style` wins over them. */
        className?: string,
        /** The style of the content inside, not of the box around it. */
        contentContainerStyle?,
        /** Lays out (and scrolls) left to right instead of top to bottom. */
        horizontal?: bool,
        /** A RefreshControl shown above the rows. */
        refreshControl?: Tag,
    };

    /**
     * Sections of rows, each with its header and footer: `sections` are { title, data: [...] } (any fields),
     * `renderItem({ item, index, section })`, `renderSectionHeader({ section })`
     *
     * @example
     * <SectionList sections={[{ title: "Tools", data: tools }]} renderItem={info => <Row item={info.item} />}
     *     renderSectionHeader={info => <Text>{info.section.title}</Text>} />
     */
    public function SectionList({
        sections, renderItem, renderSectionHeader = null, renderSectionFooter = null, keyExtractor = null,
        ItemSeparatorComponent = null, SectionSeparatorComponent = null, ListHeaderComponent = null, ListFooterComponent = null,
        ListEmptyComponent = null, style = null, className = "", contentContainerStyle = null, horizontal = false, refreshControl = null,
    }: SectionListProps): Tag
    {
        const rows = new List<Tag>();
        if (refreshControl != null) { rows.add(refreshControl); }
        if (ListHeaderComponent != null) { rows.add(ListHeaderComponent); }
        let hasRows = false;
        for (let s = 0; s < sections.length; s++)
        {
            const section: any = sections[s];
            const sectionKey: string = section.key != null ? "" + section.key : "" + s;
            if (s > 0 && SectionSeparatorComponent != null) { rows.add(Program.keyed(SectionSeparatorComponent(), sectionKey + ":separator")); }
            if (renderSectionHeader != null) { rows.add(Program.keyed(renderSectionHeader({ section }), sectionKey + ":header")); }
            const data: any = section.data;
            const count: int = data.length;
            for (let i = 0; i < count; i++)
            {
                hasRows = true;
                const item = data[i];
                let key = "";
                if (keyExtractor != null) { key = keyExtractor(item, i); }
                else if (item != null && item.key != null) { key = "" + item.key; }
                else if (item != null && item.id != null) { key = "" + item.id; }
                else { key = "" + i; }
                if (i > 0 && ItemSeparatorComponent != null) { rows.add(Program.keyed(ItemSeparatorComponent(), sectionKey + ":" + key + ":separator")); }
                rows.add(Program.keyed(renderItem({ item, index: i, section }), sectionKey + ":" + key));
            }
            if (renderSectionFooter != null) { rows.add(Program.keyed(renderSectionFooter({ section }), sectionKey + ":footer")); }
        }
        if (!hasRows && ListEmptyComponent != null) { rows.add(ListEmptyComponent); }
        if (ListFooterComponent != null) { rows.add(ListFooterComponent); }
        return ScrollView({ style, className, contentContainerStyle, horizontal, children: [rows] });
    }

    /** Helpers of the lists. Not for apps. */
    public static class Program
    {
        /**
         * Keys a tag that has none.
         *
         * @param tag The tag.
         * @param key Its key.
         * @returns The tag.
         */
        public static function keyed(tag: Tag, key: string): Tag
        {
            if (tag != null && tag.key.length == 0) { tag.key = key; }
            return tag;
        }
    }

    // ---- RefreshControl -----------------------------------------------------------------------------------

    /** What a RefreshControl takes. */
    public type RefreshControlProps = {
        /** Whether it is refreshing now: the spinner shows while true. */
        refreshing: bool,
        /** Refresh: the app's to call (pulling to refresh is not a gesture the host has). */
        onRefresh?: Events.Handler,
        /** The spinner's colour (iOS's name). */
        tintColor?: string,
        /** The spinner's colours (Android's name): the first is used. */
        colors?: string[],
        /** Shown under the spinner. */
        title?: string,
        /** The title's colour. */
        titleColor?: string,
    };

    /**
     * What a list shows while it refreshes: a spinner (and a title). Given to a ScrollView or a SectionList as
     * `refreshControl`; pulling to refresh is not a gesture the host has, so `onRefresh` is the app's to call.
     *
     * @example
     * <SectionList refreshControl={<RefreshControl refreshing={loading.value} />} ... />
     */
    public function RefreshControl({ refreshing, onRefresh = null, tintColor = "#999999", colors = null, title = "", titleColor = "#999999" }: RefreshControlProps): Tag
    {
        if (!refreshing) { return null; }
        const color = colors != null && colors.length > 0 ? colors[0] : tintColor;
        const parts = new List<Tag>();
        parts.add(ActivityIndicator({ color }));
        if (title.length > 0) { parts.add(Text({ style: { color: titleColor, fontSize: 12, marginTop: 4 }, children: [title] })); }
        return View({ style: { alignItems: "center", paddingTop: 12, paddingBottom: 12 }, children: [parts] });
    }

    // ---- Keyboard and KeyboardAvoidingView ----------------------------------------------------------------

    /** Where the on-screen keyboard is, in CSS pixels. */
    public class KeyboardMetrics
    {
        /** Its left edge (0). */
        public screenX: double;

        /** Its top edge: the window's height less the keyboard's. */
        public screenY: double;

        /** Its width: the window's. */
        public width: double;

        /** Its height. */
        public height: double;

        /**
         * @param screenX Its left edge.
         * @param screenY Its top edge.
         * @param width Its width.
         * @param height Its height.
         */
        public KeyboardMetrics(screenX: double, screenY: double, width: double, height: double)
        {
            self.screenX = screenX;
            self.screenY = screenY;
            self.width = width;
            self.height = height;
        }
    }

    /** What a keyboard listener hears. */
    public class KeyboardEvent
    {
        /** Where the keyboard ends up. */
        public endCoordinates: KeyboardMetrics;

        /** How long its animation takes, in milliseconds. */
        public duration: double = 250.0;

        /** Its animation's easing ("keyboard"). */
        public easing: string = "keyboard";

        /**
         * @param endCoordinates Where the keyboard ends up.
         */
        public KeyboardEvent(endCoordinates: KeyboardMetrics) { self.endCoordinates = endCoordinates; }
    }

    /**
     * The on-screen keyboard: where it is, and when it comes and goes.
     *
     * @example
     * useEffect(() => {
     *     const sub = Keyboard.addListener("keyboardDidShow", e => lift.set(e.endCoordinates.height));
     *     return () => { sub.remove(); };
     * }, []);
     */
    public static class Keyboard
    {
        /** The on-screen keyboard's height in CSS pixels, as the host reports it (0 when hidden). */
        public static height: Store<double> = new Store<double>(0.0);
        private static names = new List<string>();
        private static listeners = new List<(event: KeyboardEvent) => void>();

        /**
         * Hears the keyboard come and go.
         *
         * @param eventName "keyboardWillShow", "keyboardDidShow", "keyboardWillHide", "keyboardDidHide",
         * "keyboardWillChangeFrame" or "keyboardDidChangeFrame".
         * @param callback Hears where the keyboard ends up.
         * @returns What removes it.
         */
        public static function addListener(eventName: string, callback: (event: KeyboardEvent) => void): EventSubscription
        {
            Keyboard.names.add(eventName);
            Keyboard.listeners.add(callback);
            return new EventSubscription(() => {
                const at = Keyboard.listeners.indexOf(callback);
                if (at >= 0) { Keyboard.listeners.removeAt(at); Keyboard.names.removeAt(at); }
            });
        }

        /**
         * Removes every listener of an event.
         *
         * @param eventName The event.
         */
        public static function removeAllListeners(eventName: string)
        {
            for (let i = Keyboard.names.count() - 1; i >= 0; i--)
            {
                if (Keyboard.names.get(i) == eventName) { Keyboard.names.removeAt(i); Keyboard.listeners.removeAt(i); }
            }
        }

        /** Puts the keyboard away: whatever is being typed into loses the focus. */
        public static function dismiss() { Screens.request({ op: "keyboard.dismiss" }); }

        /**
         * @returns Whether the keyboard is up.
         */
        public static function isVisible(): bool { return Keyboard.height.get() > 0.0; }

        /**
         * @returns Where the keyboard is, or null when it is down.
         */
        public static function metrics(): KeyboardMetrics
        {
            const h = Keyboard.height.get();
            if (h <= 0.0) { return null; }
            const window = SafeArea.window.get();
            return new KeyboardMetrics(0.0, window.height - h, window.width, h);
        }

        /**
         * From the host when the keyboard's height changes.
         *
         * Not for apps.
         *
         * @param height Its height now.
         */
        public static function set(height: double)
        {
            const was = Keyboard.height.get();
            if (was == height) { return; }
            Keyboard.height.set(height);
            const window = SafeArea.window.get();
            const event = new KeyboardEvent(new KeyboardMetrics(0.0, window.height - height, window.width, height));
            const showing = height > 0.0;
            Keyboard.tell(showing ? "keyboardWillShow" : "keyboardWillHide", event);
            Keyboard.tell("keyboardWillChangeFrame", event);
            Keyboard.tell(showing ? "keyboardDidShow" : "keyboardDidHide", event);
            Keyboard.tell("keyboardDidChangeFrame", event);
        }

        private static function tell(name: string, event: KeyboardEvent)
        {
            const names = Keyboard.names.toList();
            const listeners = Keyboard.listeners.toList();
            for (let i = 0; i < listeners.count(); i++) { if (names.get(i) == name) { listeners.get(i)(event); } }
        }
    }

    /** What a KeyboardAvoidingView takes. */
    public type KeyboardAvoidingViewProps = {
        /** Tells it apart from its siblings in a list, so it keeps its state when they move. */
        key?: string,
        /**
         * How it keeps out of the keyboard's way: "padding" (the default: padded at the bottom), "height" (made
         * shorter), "position" (its content moved up).
         */
        behavior?: string,
        /** Pixels of the keyboard already out of its way (a bar under it). */
        keyboardVerticalOffset?: double,
        /** Keeps out of the way (true); false does nothing. */
        enabled?: bool,
        /**
         * Its style: `{ padding: 8, backgroundColor: "#223" }`, or a list of them, later ones winning (`[styles.card,
         * chosen ? styles.chosen : null]`).
         */
        style?,
        /** Tailwind classes (`"p-4 bg-white rounded-lg"`); `style` wins over them. */
        className?: string,
        /** The style of the content inside, not of the box around it. */
        contentContainerStyle?,
        /** What is inside it. */
        children?: any[],
    };

    /**
     * Its content moved out of the keyboard's way: "padding" (padded at the bottom), "height" (made shorter by the
     * keyboard), "position" (its content moved up).
     */
    public function KeyboardAvoidingView({
        key = "", behavior = "padding", keyboardVerticalOffset = 0.0, enabled = true, style = null, className = "", contentContainerStyle = null, children = null,
    }: KeyboardAvoidingViewProps): Tag
    {
        const styled = classed(style, className);
        return Components.use("KeyboardAvoidingView", key, () => KeyboardAvoidingViewBody(behavior, keyboardVerticalOffset, enabled, styled, contentContainerStyle, children));
    }

    private function KeyboardAvoidingViewBody(behavior: string, keyboardVerticalOffset: double, enabled: bool, style, contentContainerStyle, children: any[]): Tag
    {
        const keyboard = useStore(Keyboard.height);
        const lift = enabled ? Math.max(0.0, keyboard - keyboardVerticalOffset) : 0.0;
        if (behavior == "position")
        {
            return View({ style, children: [View({ style: [contentContainerStyle, { bottom: lift }], children })] });
        }
        const room: any = behavior == "height" ? { marginBottom: lift } : { paddingBottom: lift };
        return View({ style: [style, room], children });
    }

    // ---- StatusBar ----------------------------------------------------------------------------------------

    /** What `<StatusBar.Bar>` takes, and what the StatusBar functions set. */
    public type StatusBarProps = {
        /** The status bar hidden. */
        hidden?: bool,
        /** Its text and icons: "default", "light-content" (white, on a dark game) or "dark-content". */
        barStyle?: string,
        /** Its background on Android. */
        backgroundColor?: string,
        /** The app drawn under it on Android. */
        translucent?: bool,
        /** Changes animated (taken, not used: they are instant). */
        animated?: bool,
    };

    /**
     * The phone's status bar as the app wants it, kept for the host (a game's window has none of its own to change).
     * Set it with its functions, or render `<StatusBar.Bar barStyle="light-content" />`.
     */
    public static class StatusBar
    {
        /** Whether it is hidden. */
        public static hidden: bool = false;

        /** Its text and icons: "default", "light-content", "dark-content". */
        public static barStyle: string = "default";

        /** Its background on Android. */
        public static backgroundColor: string = "";

        /** Whether the app is drawn under it on Android. */
        public static translucent: bool = false;

        /** The status bar's height on Android (its share of the safe area), null elsewhere. */
        public static currentHeight: double? { get { return Platform.OS == "android" ? SafeArea.insets.get().top : null; } }

        /**
         * Hides or shows it.
         *
         * @param hidden Hidden.
         */
        public static function setHidden(hidden: bool) { StatusBar.hidden = hidden; StatusBar.tell(); }

        /**
         * Its text and icons.
         *
         * @param style "default", "light-content" or "dark-content".
         */
        public static function setBarStyle(style: string) { StatusBar.barStyle = style; StatusBar.tell(); }

        /**
         * Its background on Android.
         *
         * @param color The colour.
         */
        public static function setBackgroundColor(color: string) { StatusBar.backgroundColor = color; StatusBar.tell(); }

        /**
         * The app drawn under it on Android, or not.
         *
         * @param translucent Whether.
         */
        public static function setTranslucent(translucent: bool) { StatusBar.translucent = translucent; StatusBar.tell(); }

        private static function tell()
        {
            Screens.request({ op: "statusBar", hidden: StatusBar.hidden, barStyle: StatusBar.barStyle, backgroundColor: StatusBar.backgroundColor, translucent: StatusBar.translucent });
        }

        /**
         * <StatusBar barStyle="light-content" />: its props applied when it renders.
         *
         * @example
         * <StatusBar.Bar barStyle="light-content" hidden={playing} />
         */
        public static function Bar({ hidden = false, barStyle = "default", backgroundColor = "", translucent = false }: StatusBarProps): Tag
        {
            if (hidden != StatusBar.hidden || barStyle != StatusBar.barStyle || backgroundColor != StatusBar.backgroundColor || translucent != StatusBar.translucent)
            {
                StatusBar.hidden = hidden;
                StatusBar.barStyle = barStyle;
                StatusBar.backgroundColor = backgroundColor;
                StatusBar.translucent = translucent;
                StatusBar.tell();
            }
            return null;
        }
    }

    // ---- Alert --------------------------------------------------------------------------------------------

    /** A button of an Alert. */
    public type AlertButton = {
        /** What it says ("OK" when none). */
        text?: string,
        /** Pressed (the dialog closes too). */
        onPress?: Events.Handler,
        /** "default", "cancel" (bold, and what tapping outside means) or "destructive" (red). */
        style?: string,
    };

    /** How an Alert behaves. */
    public type AlertOptions = {
        /** Tapping outside it or the back key closes it (false). */
        cancelable?: bool,
        /** Closed without a button. */
        onDismiss?: Events.Handler,
    };

    /**
     * A dialog over everything: a title, a message and buttons; OK when none.
     *
     * @example
     * Alert.alert("Delete world?", "It cannot be undone.", [
     *     { text: "Cancel", style: "cancel" },
     *     { text: "Delete", style: "destructive", onPress: remove },
     * ]);
     */
    public static class Alert
    {
        private static shown: int = 0;

        /**
         * Shows a title and OK.
         *
         * @param title The title.
         */
        public static function alert(title: string) { Alert.alert(title, "", null, null); }

        /**
         * Shows a title, a message and OK.
         *
         * @param title The title.
         * @param message The message.
         */
        public static function alert(title: string, message: string) { Alert.alert(title, message, null, null); }

        /**
         * Shows a title, a message and its buttons.
         *
         * @param title The title.
         * @param message The message.
         * @param buttons Its buttons, side by side when two, one under another when more.
         */
        public static function alert(title: string, message: string, buttons: AlertButton[]) { Alert.alert(title, message, buttons, null); }

        /**
         * Shows a title, a message and its buttons.
         *
         * @param title The title.
         * @param message The message.
         * @param buttons Its buttons.
         * @param options Whether tapping outside closes it, and what hears that.
         */
        public static function alert(title: string, message: string, buttons: AlertButton[], options: AlertOptions)
        {
            Alert.shown = Alert.shown + 1;
            const name = "React.Native.Alert:" + Alert.shown;
            let given = buttons;
            if (given == null || given.length == 0) { given = [{ text: "OK" }]; }
            const cancelable = options != null && (options.cancelable ?? false);
            const onDismiss: Events.Handler = options != null ? options.onDismiss : null;
            Screens.present(name, AlertDialog(name, title, message, given, cancelable, onDismiss), { layer: "alert", transition: "zoom" });
        }

        /**
         * Closes an alert by its screen's name. Not for apps: its buttons close it.
         *
         * @param name Its screen's name.
         */
        public static function close(name: string) { Screens.dismiss(name, { transition: "fade" }); }
    }

    /**
     * The dialog an Alert shows. Not for apps: Alert.alert presents it.
     *
     * @param name Its screen's name.
     * @param title The title.
     * @param message The message.
     * @param buttons Its buttons.
     * @param cancelable Whether tapping outside closes it.
     * @param onDismiss Hears it closed without a button.
     * @returns The dialog.
     */
    public function AlertDialog(name: string, title: string, message: string, buttons: AlertButton[], cancelable: bool, onDismiss: Events.Handler): Tag
    {
        const parts = new List<Tag>();
        parts.add(Text({ style: { fontSize: 17, fontWeight: "600", color: "#f2f2f7", textAlign: "center" }, children: [title] }));
        if (message != null && message.length > 0)
        {
            parts.add(Text({ style: { fontSize: 13, color: "#c7c7cc", textAlign: "center", marginTop: 6 }, children: [message] }));
        }
        const row = buttons.length <= 2;
        const actions = new List<Tag>();
        for (let i = 0; i < buttons.length; i++)
        {
            const button = buttons[i];
            const press: Events.Handler = () => {
                Alert.close(name);
                if (button.onPress != null) { button.onPress(); }
            };
            const kind = button.style ?? "default";
            const color = kind == "destructive" ? "#ff453a" : "#0a84ff";
            const weight = kind == "cancel" ? "600" : "400";
            actions.add(Pressable({ key: "b" + i, onPress: press, autoFocus: i == buttons.length - 1,
                style: { flexGrow: row ? 1 : 0, minHeight: 44, alignItems: "center", justifyContent: "center", paddingLeft: 12, paddingRight: 12 },
                pressedStyle: { backgroundColor: "rgba(255, 255, 255, 0.08)" },
                children: [Text({ style: { fontSize: 17, color, fontWeight: weight }, children: [button.text ?? "OK"] })] }));
        }
        const cancel: Events.Handler = cancelable ? () => { Alert.close(name); if (onDismiss != null) { onDismiss(); } } : null;
        return View({ style: { position: "absolute", left: 0, top: 0, right: 0, bottom: 0, alignItems: "center", justifyContent: "center", backgroundColor: "rgba(0, 0, 0, 0.4)" },
            focusScope: true, onCancel: cancel,
            children: [View({ style: { width: 270, backgroundColor: "#2c2c2e", borderRadius: 14, overflow: "hidden" }, children: [
                View({ style: { padding: 16 }, children: [parts] }),
                View({ style: { flexDirection: row ? "row" : "column", borderTopWidth: 1, borderColor: "#3a3a3c" }, children: [actions] }),
            ] })] });
    }

    // ---- Linking, Vibration, Clipboard, Share -------------------------------------------------------------

    /**
     * Opens links in the system's own apps: a web screen, a mail, a phone number.
     *
     * @example
     * Linking.openURL("https://example.com");
     */
    public static class Linking
    {
        /**
         * A web screen, a mail or a phone number in the system's own app (http, https, mailto, tel).
         *
         * @param url The link.
         * @returns true once asked; rejected for any other kind of link.
         */
        public static function openURL(url: string): Promise<bool>
        {
            if (!Linking.allowed(url)) { return Promise.reject<bool>(new ArgumentException("Unable to open URL: " + url)); }
            Screens.request({ op: "linking.open", url });
            return Promise.resolve(true);
        }

        /**
         * Whether a link could be opened: http, https, mailto and tel can.
         *
         * @param url The link.
         * @returns Whether.
         */
        public static function canOpenURL(url: string): Promise<bool> { return Promise.resolve(Linking.allowed(url)); }

        /**
         * The URL the app was opened with: none here.
         *
         * @returns null.
         */
        public static function getInitialURL(): Promise<string> { return Promise.resolve<string>(null); }

        /**
         * The app's settings in the system's settings: iOS opens them (Godot has no way to on other systems, so it
         * rejects).
         *
         * @returns true once asked; rejected elsewhere.
         */
        public static function openSettings(): Promise<bool>
        {
            if (Platform.OS != "ios") { return Promise.reject<bool>(new InvalidOperationException("Unable to open the app's settings on " + Platform.OS)); }
            Screens.request({ op: "linking.settings" });
            return Promise.resolve(true);
        }

        /**
         * Hears links the app is opened with while it runs: none come here.
         *
         * @param type "url".
         * @param handler Would hear `{ url }`.
         * @returns What removes it.
         */
        public static function addEventListener(type: string, handler: (event: any) => void): EventSubscription { return new EventSubscription(null); }

        private static function allowed(url: string): bool
        {
            const lower = url.toLower();
            return lower.startsWith("https://") || lower.startsWith("http://") || lower.startsWith("mailto:") || lower.startsWith("tel:");
        }
    }

    /**
     * Buzzes the phone (nothing on a computer). For taps and feedback, Expo.Haptics is finer.
     *
     * @example
     * Vibration.vibrate([0, 100, 50, 100], false);
     */
    public static class Vibration
    {
        private static timer: int = -1;

        /** A buzz of 400 ms. */
        public static function vibrate() { Vibration.vibrate(400); }

        /**
         * A buzz.
         *
         * @param duration Milliseconds.
         */
        public static function vibrate(duration: int) { Vibration.cancel(); Screens.request({ op: "vibrate", milliseconds: duration }); }

        /**
         * [wait, buzz, wait, buzz...] in ms, again and again when `repeat`
         *
         * @param pattern Milliseconds: wait, buzz, wait, buzz...
         * @param repeat Again and again, until `cancel`.
         */
        public static function vibrate(pattern: int[], repeat: bool)
        {
            Vibration.cancel();
            Vibration.step(pattern, 0, repeat);
        }

        /** Stops a buzz or a pattern. */
        public static function cancel()
        {
            if (Vibration.timer >= 0) { clearTimeout(Vibration.timer); Vibration.timer = -1; }
            Screens.request({ op: "vibrate", milliseconds: 0 });
        }

        private static function step(pattern: int[], at: int, repeat: bool)
        {
            if (at >= pattern.length)
            {
                if (repeat && pattern.length > 0) { Vibration.step(pattern, 0, repeat); }
                return;
            }
            const wait = pattern[at];
            Vibration.timer = setTimeout(() => {
                if (at + 1 < pattern.length) { Screens.request({ op: "vibrate", milliseconds: pattern[at + 1] }); }
                Vibration.timer = setTimeout(() => { Vibration.step(pattern, at + 2, repeat); }, at + 1 < pattern.length ? pattern[at + 1] : 0);
            }, wait);
        }
    }

    /**
     * The system's clipboard.
     *
     * @example
     * Clipboard.setString(code);
     * const pasted = await Clipboard.getString();
     */
    public static class Clipboard
    {
        private static waiting = new List<(text: string) => void>();

        /**
         * Copies text.
         *
         * @param text The text.
         */
        public static function setString(text: string) { Screens.request({ op: "clipboard.set", text }); }

        /**
         * @returns What the clipboard holds, as text.
         */
        public static function getString(): Promise<string>
        {
            return new Promise<string>((resolve, reject) => {
                Clipboard.waiting.add(resolve);
                Screens.request({ op: "clipboard.get" });
            });
        }

        /**
         * From the host, answering clipboard.get.
         *
         * Not for apps.
         *
         * @param text What the clipboard holds.
         */
        public static function answer(text: string)
        {
            const due = Clipboard.waiting;
            Clipboard.waiting = new List<(text: string) => void>();
            foreach (const resolve in due) { resolve(text); }
        }
    }

    /** What is shared. */
    public type ShareContent = {
        /** The text shared. */
        message?: string,
        /** A link shared. */
        url?: string,
        /** The share sheet's title. */
        title?: string,
    };

    /** What the person did with the share sheet. */
    public type ShareAction = {
        /** `Share.sharedAction` or `Share.dismissedAction`. */
        action: string,
        /** Where it was shared to (iOS), or null. */
        activityType?: string,
    };

    /** The system's share sheet: none the host has, so `share` rejects. */
    public static class Share
    {
        /** Shared. */
        public static sharedAction: string = "sharedAction";

        /** The sheet closed without sharing (iOS). */
        public static dismissedAction: string = "dismissedAction";

        /**
         * The system's share sheet: not one the host has, so it rejects (as React Native does where there is none).
         *
         * @param content What would be shared.
         * @returns Rejected.
         */
        public static function share(content: ShareContent): Promise<ShareAction>
        {
            return Promise.reject<ShareAction>(new InvalidOperationException("Share is not supported on this platform"));
        }
    }

    // ---- BackHandler --------------------------------------------------------------------------------------

    /**
     * The back button (Android's, Escape, a gamepad's B): the newest handler hears it first; one that answers true
     * takes it, otherwise the screen goes back as it would.
     */
    public static class BackHandler
    {
        private static handlers = new List<() => bool>();

        /**
         * Hears the back button. The newest handler hears it first; returning true takes it.
         *
         * @param eventName "hardwareBackPress".
         * @param handler Returns whether it took it.
         * @returns What removes it.
         * @example
         * useEffect(() => {
         *     const sub = BackHandler.addEventListener("hardwareBackPress", () => { close(); return true; });
         *     return () => { sub.remove(); };
         * }, []);
         */
        public static function addEventListener(eventName: string, handler: () => bool): EventSubscription
        {
            BackHandler.handlers.add(handler);
            return new EventSubscription(() => { BackHandler.handlers.remove(handler); });
        }

        /** Leaves the app: the host's to do. */
        public static function exitApp() { Screens.request({ op: "exitApp" }); }

        /**
         * From the keys (Escape, GamepadB): whether a handler took it.
         *
         * Not for apps.
         *
         * @returns Whether a handler took it.
         */
        public static function fire(): bool
        {
            const now = BackHandler.handlers.toList();
            for (let i = now.count() - 1; i >= 0; i--) { if (now.get(i)()) { return true; } }
            return false;
        }
    }

    // ---- PanResponder -------------------------------------------------------------------------------------

    /**
     * A gesture so far: dx/dy since it started, where it is (moveX/moveY), where it started (x0/y0), its speed in
     * px/ms (vx/vy).
     */
    public class GestureState
    {
        /** The gesture's number. */
        public stateID: double;

        /** Where the pointer is now, across. */
        public moveX: double;

        /** Where the pointer is now, down. */
        public moveY: double;

        /** Where it started, across. */
        public x0: double;

        /** Where it started, down. */
        public y0: double;

        /** How far it has moved across since it started. */
        public dx: double;

        /** How far it has moved down since it started. */
        public dy: double;

        /** Its speed across, in pixels per millisecond. */
        public vx: double;

        /** Its speed down, in pixels per millisecond. */
        public vy: double;

        /** Fingers down (1 while it goes, 0 after). */
        public numberActiveTouches: int;
    }

    /** What a PanResponder does at each step of a gesture. Each handler gets the event and the GestureState so far. */
    public type PanResponderConfig = {
        /** `(e, gesture) => bool`: whether a press that starts here becomes the gesture. */
        onStartShouldSetPanResponder?: any,
        /** `(e, gesture) => bool`: whether a move becomes the gesture, if the start did not. */
        onMoveShouldSetPanResponder?: any,
        /** `(e, gesture)`: the gesture is this one's. */
        onPanResponderGrant?: any,
        /** `(e, gesture)` as it moves: a function, or `Animated.event([null, { dx: pan.x, dy: pan.y }])`. */
        onPanResponderMove?: any,
        /** `(e, gesture)`: let go. */
        onPanResponderRelease?: any,
        /** `(e, gesture)`: another has the gesture and keeps it. */
        onPanResponderReject?: any,
        /** `(e, gesture)`: taken away by another (one above it that asked for it, a scroll view). */
        onPanResponderTerminate?: any,
        /** `(e, gesture) => bool`: whether it lets another take it (yes when not given). */
        onPanResponderTerminationRequest?: any,
    };

    /**
     * What a View takes from a PanResponder: React Native's responder props (`<View {...pan.panHandlers} />`).
     */
    public type PanHandlers = {
        /** A touch starts on it: whether the gesture is its from the start. */
        onStartShouldSetResponder: Events.GestureQuestion,
        /** The touch moves: whether the gesture becomes its. */
        onMoveShouldSetResponder: Events.GestureQuestion,
        /** The gesture is its. */
        onResponderGrant: Events.GestureHandler,
        /** Another has the gesture and keeps it. */
        onResponderReject: Events.GestureHandler,
        /** The gesture moves. */
        onResponderMove: Events.GestureHandler,
        /** Let go. */
        onResponderRelease: Events.GestureHandler,
        /** Taken away by another. */
        onResponderTerminate: Events.GestureHandler,
        /** Whether it lets another take the gesture. */
        onResponderTerminationRequest: Events.GestureQuestion,
    };

    /**
     * A PanResponder made: give its `panHandlers` to a View (`<View {...pan.panHandlers} />`). As React Native's, the
     * gesture's x0/y0 are where it was granted, its dx/dy how far it has moved since.
     */
    public class PanResponderInstance
    {
        /** What the View it moves takes. */
        public panHandlers: PanHandlers;
        private config: PanResponderConfig;
        private state: GestureState = new GestureState();
        private lastTime: double;
        private static gestures: double = 0.0;

        /**
         * @param config What it does at each step.
         */
        public PanResponderInstance(config: PanResponderConfig)
        {
            self.config = config;
            self.panHandlers = {
                onStartShouldSetResponder: (e: GestureResponderEvent) => self.start(e),
                onMoveShouldSetResponder: (e: GestureResponderEvent) => self.moveAsks(e),
                onResponderGrant: (e: GestureResponderEvent) => { self.grant(e); },
                onResponderReject: (e: GestureResponderEvent) => { PanResponderInstance.call(self.config.onPanResponderReject, e, self.state); },
                onResponderMove: (e: GestureResponderEvent) => { self.move(e); },
                onResponderRelease: (e: GestureResponderEvent) => { self.end(e, self.config.onPanResponderRelease); },
                onResponderTerminate: (e: GestureResponderEvent) => { self.end(e, self.config.onPanResponderTerminate); },
                onResponderTerminationRequest: (e: GestureResponderEvent) => self.config.onPanResponderTerminationRequest == null
                    || PanResponderInstance.asks(self.config.onPanResponderTerminationRequest, e, self.state),
            };
        }

        // A touch starts: a new gesture, from where it is
        private function start(e: GestureResponderEvent): bool
        {
            const x = e.nativeEvent.pageX, y = e.nativeEvent.pageY;
            self.state = new GestureState();
            PanResponderInstance.gestures = PanResponderInstance.gestures + 1.0;
            self.state.stateID = PanResponderInstance.gestures;
            self.state.x0 = x;
            self.state.y0 = y;
            self.state.moveX = x;
            self.state.moveY = y;
            self.state.numberActiveTouches = 1;
            self.lastTime = e.nativeEvent.timestamp;
            return PanResponderInstance.asks(self.config.onStartShouldSetPanResponder, e, self.state);
        }

        private function moveAsks(e: GestureResponderEvent): bool
        {
            self.follow(e);
            return PanResponderInstance.asks(self.config.onMoveShouldSetPanResponder, e, self.state);
        }

        private function grant(e: GestureResponderEvent)
        {
            self.state.x0 = e.nativeEvent.pageX;
            self.state.y0 = e.nativeEvent.pageY;
            self.state.moveX = self.state.x0;
            self.state.moveY = self.state.y0;
            self.state.dx = 0.0;
            self.state.dy = 0.0;
            PanResponderInstance.call(self.config.onPanResponderGrant, e, self.state);
        }

        private function move(e: GestureResponderEvent)
        {
            self.follow(e);
            PanResponderInstance.call(self.config.onPanResponderMove, e, self.state);
        }

        // Where the touch is now, how far from x0/y0 and how fast
        private function follow(e: GestureResponderEvent)
        {
            const x = e.nativeEvent.pageX, y = e.nativeEvent.pageY;
            const now = e.nativeEvent.timestamp;
            const elapsed = Math.max(1.0, now - self.lastTime);
            self.state.vx = (x - self.state.moveX) / elapsed;
            self.state.vy = (y - self.state.moveY) / elapsed;
            self.lastTime = now;
            self.state.moveX = x;
            self.state.moveY = y;
            self.state.dx = x - self.state.x0;
            self.state.dy = y - self.state.y0;
        }

        private function end(e: GestureResponderEvent, handler: any)
        {
            self.state.numberActiveTouches = 0;
            PanResponderInstance.call(handler, e, self.state);
        }

        // A handler of (event, gestureState): a function, or Animated.event([null, { dx: pan.x, dy: pan.y }])
        private static function call(handler: any, e: any, state: GestureState)
        {
            if (handler != null) { handler(e, state); }
        }

        private static function asks(handler: any, e: any, state: GestureState): bool
        {
            if (handler == null) { return false; }
            const answer = handler(e, state);
            return answer == true;
        }
    }

    /**
     * Turns a touch into a gesture: where it started, how far it has moved, how fast. Its `panHandlers` are React Native's
     * responder props.
     *
     * @example
     * const pan = useRef(PanResponder.create({
     *     onMoveShouldSetPanResponder: (e, g) => Math.abs(g.dy) > Math.abs(g.dx),
     *     onPanResponderMove: (e, g) => { offset.set(g.dy); },
     *     onPanResponderRelease: (e, g) => { offset.set(0); },
     * })).value;
     * <View {...pan.panHandlers} />
     */
    public static class PanResponder
    {
        /**
         * @param config What it does at each step.
         * @returns The responder.
         */
        public static function create(config: PanResponderConfig): PanResponderInstance { return new PanResponderInstance(config); }
    }

    // ---- LayoutAnimation ----------------------------------------------------------------------------------

    /** How one kind of change is animated. */
    public type LayoutAnimationAnim = {
        /** Its own length in milliseconds. */
        duration?: double,
        /** Milliseconds before it starts. */
        delay?: double,
        /** A spring's damping, 0 to 1. */
        springDamping?: double,
        /** A spring's starting speed. */
        initialVelocity?: double,
        /** "spring", "linear", "easeInEaseOut", "easeIn", "easeOut", "keyboard". */
        type?: string,
        /** What fades or grows: "opacity", "scaleX", "scaleY", "scaleXY". */
        property?: string,
    };

    /** How the next layout change is animated. */
    public type LayoutAnimationConfig = {
        /** How long, in milliseconds. */
        duration: double,
        /** How views that appear come in. */
        create?: LayoutAnimationAnim,
        /** How views that move or change size go. */
        update?: LayoutAnimationAnim,
        /** How views that leave go. */
        delete?: LayoutAnimationAnim,
    };

    /**
     * The next layout change animated: the host lays out at once, so the change shows straight away and
     * `onAnimationDidEnd` is called when the animation would have ended.
     */
    public static class LayoutAnimation
    {
        /**
         * Animates the next layout change (it shows straight away here).
         *
         * @param config How.
         */
        public static function configureNext(config: LayoutAnimationConfig) { LayoutAnimation.configureNext(config, null); }

        /**
         * Animates the next layout change, and says when it would have ended.
         *
         * @param config How.
         * @param onAnimationDidEnd Called after `config.duration`.
         */
        public static function configureNext(config: LayoutAnimationConfig, onAnimationDidEnd: () => void)
        {
            if (onAnimationDidEnd != null) { AnimationFrames.after(config.duration, onAnimationDidEnd); }
        }

        /**
         * A config of one type for appearing, moving and leaving.
         *
         * @param duration Milliseconds.
         * @param type "linear", "easeInEaseOut", "spring"...
         * @param property What appearing and leaving fade or grow: "opacity", "scaleXY".
         * @returns The config.
         */
        public static function create(duration: double, type: string, property: string): LayoutAnimationConfig
        {
            return { duration, create: { type, property }, update: { type }, delete: { type, property } };
        }

        /** The next change eased in and out over 300 ms. */
        public static function easeInEaseOut() { LayoutAnimation.configureNext(LayoutAnimation.create(300.0, "easeInEaseOut", "opacity")); }

        /** The next change at an even pace over 500 ms. */
        public static function linear() { LayoutAnimation.configureNext(LayoutAnimation.create(500.0, "linear", "opacity")); }

        /** The next change sprung over 700 ms. */
        public static function spring() { LayoutAnimation.configureNext({ duration: 700.0, create: { type: "linear", property: "opacity" }, update: { type: "spring", springDamping: 0.4 }, delete: { type: "linear", property: "opacity" } }); }
    }

    // ---- AccessibilityInfo --------------------------------------------------------------------------------

    /** What the system's accessibility settings say, as Godot reads them (looked at again every second). */
    public class AccessibilityFacts
    {
        /** A screen reader is on (VoiceOver, TalkBack, Narrator, Orca). */
        public screenReader: bool;

        /** Motion is to be reduced: keep animations short or out. */
        public reduceMotion: bool;

        /** See-through things are to be solid: no blur. */
        public reduceTransparency: bool;

        /** High contrast is on. */
        public highContrast: bool;
    }

    /**
     * The system's accessibility settings: a screen reader on (VoiceOver, TalkBack, Narrator, Orca), motion and
     * transparency reduced, high contrast. Bold text, grayscale and inverted colors the system does not tell Godot,
     * so those answer false.
     *
     * const reduce = await AccessibilityInfo.isReduceMotionEnabled();
     * AccessibilityInfo.addEventListener("reduceMotionChanged", on => ...);
     * AccessibilityInfo.announceForAccessibility("Saved");.
     */
    public static class AccessibilityInfo
    {
        /** The settings now: read with useStore(AccessibilityInfo.facts) to render again when one changes. */
        public static facts: Store<AccessibilityFacts> = new Store<AccessibilityFacts>(new AccessibilityFacts());
        private static names = new List<string>();
        private static listeners = new List<(enabled: bool) => void>();

        /**
         * @returns Whether a screen reader is on.
         */
        public static function isScreenReaderEnabled(): Promise<bool> { return Promise.resolve(AccessibilityInfo.facts.get().screenReader); }

        /**
         * @returns Whether motion is to be reduced.
         */
        public static function isReduceMotionEnabled(): Promise<bool> { return Promise.resolve(AccessibilityInfo.facts.get().reduceMotion); }

        /**
         * @returns Whether see-through things are to be solid.
         */
        public static function isReduceTransparencyEnabled(): Promise<bool> { return Promise.resolve(AccessibilityInfo.facts.get().reduceTransparency); }

        /**
         * @returns Whether high contrast is on.
         */
        public static function isHighTextContrastEnabled(): Promise<bool> { return Promise.resolve(AccessibilityInfo.facts.get().highContrast); }

        /**
         * The system does not tell Godot.
         *
         * @returns false.
         */
        public static function isBoldTextEnabled(): Promise<bool> { return Promise.resolve(false); }

        /**
         * The system does not tell Godot.
         *
         * @returns false.
         */
        public static function isGrayscaleEnabled(): Promise<bool> { return Promise.resolve(false); }

        /**
         * The system does not tell Godot.
         *
         * @returns false.
         */
        public static function isInvertColorsEnabled(): Promise<bool> { return Promise.resolve(false); }

        /**
         * "screenReaderChanged", "reduceMotionChanged", "reduceTransparencyChanged", "highTextContrastChanged".
         *
         * @param eventName The setting: "screenReaderChanged", "reduceMotionChanged", "reduceTransparencyChanged" or
         * "highTextContrastChanged".
         * @param handler Hears it on or off.
         * @returns What removes it.
         */
        public static function addEventListener(eventName: string, handler: (enabled: bool) => void): EventSubscription
        {
            AccessibilityInfo.names.add(eventName);
            AccessibilityInfo.listeners.add(handler);
            return new EventSubscription(() => {
                const at = AccessibilityInfo.listeners.indexOf(handler);
                if (at >= 0) { AccessibilityInfo.listeners.removeAt(at); AccessibilityInfo.names.removeAt(at); }
            });
        }

        /**
         * Said aloud by the system's voice while a screen reader is on.
         *
         * @param announcement What is said.
         */
        public static function announceForAccessibility(announcement: string) { Screens.request({ op: "announce", text: announcement }); }

        /**
         * From the host when one of them changes.
         *
         * Not for apps.
         *
         * @param screenReader A screen reader is on.
         * @param reduceMotion Motion is to be reduced.
         * @param reduceTransparency See-through things are to be solid.
         * @param highContrast High contrast is on.
         */
        public static function set(screenReader: bool, reduceMotion: bool, reduceTransparency: bool, highContrast: bool)
        {
            const was = AccessibilityInfo.facts.get();
            const made = new AccessibilityFacts();
            made.screenReader = screenReader;
            made.reduceMotion = reduceMotion;
            made.reduceTransparency = reduceTransparency;
            made.highContrast = highContrast;
            AccessibilityInfo.facts.set(made);
            Tailwind.setReduceMotion(reduceMotion);
            if (was.screenReader != screenReader) { AccessibilityInfo.tell("screenReaderChanged", screenReader); }
            if (was.reduceMotion != reduceMotion) { AccessibilityInfo.tell("reduceMotionChanged", reduceMotion); }
            if (was.reduceTransparency != reduceTransparency) { AccessibilityInfo.tell("reduceTransparencyChanged", reduceTransparency); }
            if (was.highContrast != highContrast) { AccessibilityInfo.tell("highTextContrastChanged", highContrast); }
        }

        private static function tell(name: string, enabled: bool)
        {
            const names = AccessibilityInfo.names.toList();
            const listeners = AccessibilityInfo.listeners.toList();
            for (let i = 0; i < listeners.count(); i++) { if (names.get(i) == name) { listeners.get(i)(enabled); } }
        }
    }
}
